//! Runs a pipeline: one code path for steps, groups, loops, sub-pipelines and retries.

use crate::db::{self, NewStep};
use crate::engine::{
    hash_instructions, parse_structured_outputs, to_env_var_name, ActiveRunHandle, Events, NodeResult, NodeStatus,
    RunStateDelta,
};
use crate::graph::{self, Link, Plan};
use crate::pipelines::{load_pipeline_by_name, safe_name_of, Pipeline, PipelineNode};
use crate::policy::Action;
use crate::process::{self, cancelled, Outcome};
use crate::projects;
use crate::secrets::{self, Secrets};
use crate::shell::{self, Place, Reference};
use crate::text;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::watch;
use tokio::task::JoinSet;

/// Times a step can be run again through a link that goes back to it.
const MAX_RETRIES_BY_LINK: u32 = 3;
/// Share of each previous result given to an AI step.
const MAX_CONTEXT: usize = 4096;
const DEFAULT_LOOP_ITEMS: u32 = 100;
const MAX_LOOP_ITEMS: u32 = 1000;
/// Linux refuses a variable of the environment over 128 KB, and 2 MB for all of them.
const MAX_VALUE: usize = 120_000;
const MAX_ENVIRONMENT: usize = 1_000_000;
/// Command shown when asking for a confirmation.
const MAX_PREVIEW: usize = 20_000;
/// Would change how commands are found or started.
const RESERVED: &[&str] = &[
    "PATH", "HOME", "SHELL", "USER", "PWD", "IFS", "ENV", "BASH_ENV", "PS4", "LD_PRELOAD", "LD_LIBRARY_PATH", "NODE_OPTIONS",
];

/// One run, from start to end.
pub struct Run {
    pub events: Arc<dyn Events>,
    pub pool: SqlitePool,
    pub id: String,
    pub cli_path: String,
    pub project_path: String,
    pub active: ActiveRunHandle,
    pub cancel: watch::Receiver<bool>,
    /// Successful steps of the run being resumed, by step key.
    pub prior: HashMap<String, PriorStep>,
    pub secrets: Secrets,
    /// Commands the user has already agreed to during this run.
    pub confirmed: Mutex<HashSet<String>>,
}

/// A command ready to run: its data is in the environment, not in its text.
struct Script {
    text: String,
    environment: Vec<(String, String)>,
}

pub struct PriorStep {
    pub hash: String,
    pub output: String,
}

/// A pipeline being executed: the main one, or one called by a `sub-pipeline` step.
struct Scope {
    pipeline: Pipeline,
    nodes: HashMap<String, PipelineNode>,
    parents: HashMap<String, String>,
    inputs: HashMap<String, String>,
    /// Pipelines being executed, from the main one to this one.
    chain: Vec<String>,
    /// Tells apart the steps of two pipelines that use the same ids.
    prefix: String,
    spent: Mutex<f64>,
    parent: Option<Arc<Scope>>,
}

impl Scope {
    fn new(pipeline: Pipeline, inputs: HashMap<String, String>) -> Result<Self, String> {
        Ok(Self {
            nodes: pipeline.nodes.iter().map(|n| (n.id.clone(), n.clone())).collect(),
            parents: graph::group_parents(&pipeline)?,
            chain: vec![pipeline.name.clone()],
            pipeline,
            inputs,
            prefix: String::new(),
            spent: Mutex::new(0.0),
            parent: None,
        })
    }

    fn children(&self, group: &PipelineNode) -> Vec<String> {
        let ids = group.children.iter().flatten();
        ids.filter(|id| self.parents.get(*id) == Some(&group.id)).cloned().collect()
    }

    /// Id of the step in the interface.
    fn shown_id(&self, node: &PipelineNode) -> String {
        format!("{}{}", self.prefix, node.id)
    }
}

/// What a step can see and use at the moment it starts.
#[derive(Clone, Default)]
struct Context {
    variables: HashMap<String, String>,
    outputs: HashMap<String, String>,
    default_model: Option<String>,
    key_prefix: String,
    /// Loop being executed, and its current iteration.
    iteration: Option<(String, u32)>,
    deadline: Option<Instant>,
    /// Nothing before this step has changed since the run being resumed.
    reuse: bool,
}

/// A Claude conversation, and the steps whose results it already contains.
#[derive(Clone)]
struct Session {
    id: String,
    agent: Option<String>,
    steps: Vec<String>,
}

/// What a step, or several, leave behind.
#[derive(Default)]
struct Done {
    results: HashMap<String, NodeResult>,
    outputs: HashMap<String, String>,
    session: Option<Session>,
    /// Something was really executed, as opposed to reused from the previous run.
    fresh: bool,
    cost: f64,
}

impl Done {
    fn failed(&self) -> bool {
        self.results.values().any(|r| r.status == NodeStatus::Failed)
    }

    fn step(id: &str, result: NodeResult) -> Self {
        Self { results: HashMap::from([(id.to_string(), result)]), fresh: true, ..Default::default() }
    }
}

pub async fn run_pipeline(run: Arc<Run>, mut pipeline: Pipeline, inputs: HashMap<String, String>) -> String {
    // What the user typed when starting the run replaces the default values.
    for (key, value) in &mut pipeline.variables {
        if let Some(input) = inputs.get(key) {
            value.clone_from(input);
        }
    }
    let scope = match Scope::new(pipeline, inputs) {
        Ok(scope) => Arc::new(scope),
        Err(e) => {
            log::error!("Run {}: {}", run.id, e);
            return "failed".into();
        }
    };
    let context = Context {
        variables: scope.pipeline.variables.clone(),
        default_model: scope.pipeline.default_model.clone(),
        reuse: !run.prior.is_empty(),
        ..Default::default()
    };
    let members = graph::top_level(&scope.pipeline, &scope.parents);
    let done = run_graph(&run, &scope, &members, context, false).await;

    let active = run.active.lock().await;
    let decided = active.as_ref().map(|a| a.state.status.clone()).filter(|s| s != "running");
    if let Some(status) = decided {
        status // budget exceeded, or the app is quitting
    } else if run.is_cancelled() {
        "cancelled".into()
    } else if done.failed() {
        "failed".into()
    } else {
        "success".into()
    }
}

/// Why a step does not run.
struct Skipped {
    /// The failures that hold it back. Empty when its branch was simply not taken.
    because: HashSet<String>,
}

/// Decide whether a step runs. It needs at least one link that lets it, and no link held
/// back by a failure, unless the user drew another way here for that failure.
fn check_links(
    plan: &Plan,
    scope: &Scope,
    id: &str,
    results: &HashMap<String, NodeResult>,
    skipped: &HashMap<String, Skipped>,
) -> Result<(), Skipped> {
    let mut incoming = plan.links.iter().filter(|l| !l.back && l.target == id).peekable();
    if incoming.peek().is_none() {
        return Ok(());
    }
    let mut open = false;
    let mut because = HashSet::new();
    for link in incoming {
        if let Some(skipped) = skipped.get(&link.source) {
            because.extend(skipped.because.iter().cloned());
            continue;
        }
        match status_of(scope, link, results) {
            Some(status) if graph::should_execute_edge(&link.condition, &status) => open = true,
            Some(NodeStatus::Failed) => drop(because.insert(link.from.clone())),
            _ => {}
        }
    }
    let held_back = because.iter().any(|failed| !plan.is_rescued(failed, id));
    if open && !held_back {
        Ok(())
    } else {
        Err(Skipped { because })
    }
}

fn status_of(scope: &Scope, link: &Link, results: &HashMap<String, NodeResult>) -> Option<NodeStatus> {
    let is_comment = |id: &str| scope.nodes.get(id).is_some_and(|n| n.node_type == "comment");
    let status = results.get(&link.from).map(|r| r.status.clone());
    match status {
        // A comment does nothing: the flow goes through it.
        Some(NodeStatus::Skipped) if is_comment(&link.from) => Some(NodeStatus::Success),
        // A child that had nothing to do speaks through its group.
        Some(NodeStatus::Skipped) | None => results.get(&link.source).map(|r| r.status.clone()),
        status => status,
    }
}

/// Run `members`, each as soon as what it needs is over. `in_sequence`: one at a time, in
/// order, stopping at the first failure that no link takes care of.
async fn run_graph(
    run: &Arc<Run>,
    scope: &Arc<Scope>,
    members: &[String],
    context: Context,
    in_sequence: bool,
) -> Done {
    let mut plan = graph::plan(&scope.pipeline, members, &scope.parents);
    if !in_sequence {
        plan.wait_for_mentions(&scope.pipeline, &scope.parents);
    }
    // What a step needs always comes before it here.
    let order: Vec<String> = plan.levels.iter().flatten().cloned().collect();
    let mut pending: HashSet<String> = order.iter().cloned().collect();
    let mut running: HashMap<tokio::task::Id, String> = HashMap::new();
    let mut tasks = JoinSet::new();
    let mut skipped: HashMap<String, Skipped> = HashMap::new();
    let mut fresh: HashSet<String> = HashSet::new();
    let mut sessions: HashMap<String, Session> = HashMap::new();
    // What each step gave, in the order in which they ended.
    let mut given: Vec<(String, HashMap<String, String>)> = Vec::new();
    // Links that went back: their targets start again once nothing after them is running.
    let mut again: HashSet<String> = HashSet::new();
    let mut held: HashSet<String> = HashSet::new();
    let mut retries: HashMap<String, u32> = HashMap::new();
    let mut stopped = false;
    let mut done = Done::default();

    loop {
        if !again.is_empty() && !running.values().any(|id| held.contains(id)) {
            for id in held.drain() {
                // Children of a group go with it.
                done.results.retain(|step, _| !is_inside(scope, step, &id));
                skipped.remove(&id);
                fresh.insert(id.clone());
                pending.insert(id);
            }
            again.clear();
        }

        for id in &order {
            if stopped || run.is_cancelled() || (in_sequence && !running.is_empty()) {
                break;
            }
            let is_over = |id: &str| !pending.contains(id) && !held.contains(id) && !running.values().any(|r| r == id);
            if !pending.contains(id) || held.contains(id) || !plan.needs(id).iter().all(|n| is_over(n)) {
                continue;
            }
            pending.remove(id);
            let Some(node) = scope.nodes.get(id).cloned() else { continue };
            if let Err(why) = check_links(&plan, scope, id, &done.results, &skipped) {
                let result = NodeResult::new(&node, NodeStatus::Skipped, "Skipped");
                run.show(scope, &node, &result, false).await;
                done.results.insert(id.clone(), result);
                skipped.insert(id.clone(), why);
                continue;
            }
            let mut context = context.clone();
            let sees = plan.sees(id);
            for (_, outputs) in given.iter().filter(|(from, _)| in_sequence || sees.contains(from)) {
                context.outputs.extend(outputs.clone());
            }
            context.reuse &= if in_sequence {
                fresh.is_empty()
            } else {
                !fresh.contains(id) && !plan.needs(id).iter().any(|source| fresh.contains(source))
            };
            let incoming = plan.links.iter().filter(|l| !l.back && l.target == *id);
            let session = single_session(incoming.filter_map(|l| sessions.get(&l.source)));
            let task = tasks.spawn(run_node(run.clone(), scope.clone(), node, context, session));
            running.insert(task.id(), id.clone());
        }

        let Some(joined) = tasks.join_next_with_id().await else {
            break; // nothing is running, and nothing more can start
        };
        let (task, step) = match joined {
            Ok((task, step)) => (task, Ok(step)),
            Err(e) => (e.id(), Err(e)),
        };
        let Some(id) = running.remove(&task) else { continue };
        let step = match step {
            Ok(step) => step,
            Err(e) => run.crashed(scope, &context, &id, e).await,
        };
        if step.fresh {
            fresh.insert(id.clone());
        }
        match step.session {
            Some(session) => drop(sessions.insert(id.clone(), session)),
            None => drop(sessions.remove(&id)),
        }
        done.outputs.extend(step.outputs.clone());
        if !step.outputs.is_empty() {
            given.retain(|(from, _)| *from != id);
            given.push((id.clone(), step.outputs));
        }
        done.results.extend(step.results);
        done.cost += step.cost;
        if run.is_cancelled() {
            continue; // only wait for the others to stop
        }

        // Links that go back: run their target again, with everything that follows it.
        let mut asked = false;
        for link in plan.links.iter().filter(|l| l.back && l.source == id) {
            let status = status_of(scope, link, &done.results);
            if !status.is_some_and(|s| graph::should_execute_edge(&link.condition, &s)) || again.contains(&link.target) {
                continue;
            }
            let shown = format!("{}{}", scope.prefix, link.target);
            let count = retries.entry(link.target.clone()).or_default();
            if *count == MAX_RETRIES_BY_LINK {
                run.log(&shown, format!("Already run again {} times: not once more", MAX_RETRIES_BY_LINK));
                continue;
            }
            *count += 1;
            run.log(&shown, format!("Running again ({}/{})", count, MAX_RETRIES_BY_LINK));
            held.extend(plan.reachable([link.target.as_str()]));
            again.insert(link.target.clone());
            asked = true;
        }
        let handled = asked
            || done.results.get(&id).map_or(true, |r| r.status != NodeStatus::Failed)
            || plan.links.iter().any(|l| l.from == id && matches!(l.condition.as_deref(), Some("failure" | "always")));
        stopped = in_sequence && !handled;
    }
    done.fresh = !fresh.is_empty();
    done
}

fn is_inside(scope: &Scope, step: &str, ancestor: &str) -> bool {
    let mut at = Some(step);
    while let Some(id) = at {
        if id == ancestor {
            return true;
        }
        at = scope.parents.get(id).map(String::as_str);
    }
    false
}

/// The conversation to continue, unless several lead here.
fn single_session<'a>(mut sessions: impl Iterator<Item = &'a Session>) -> Option<Session> {
    let first = sessions.next()?;
    sessions.all(|s| s.id == first.id).then(|| first.clone())
}

type Task = Pin<Box<dyn Future<Output = Done> + Send>>;

fn run_node(
    run: Arc<Run>,
    scope: Arc<Scope>,
    node: PipelineNode,
    context: Context,
    session: Option<Session>,
) -> Task {
    Box::pin(async move {
        let mut done = match node.node_type.as_str() {
            "parallel" => run_parallel(&run, &scope, &node, context).await,
            "loop" => run_loop(&run, &scope, &node, context).await,
            "sub-pipeline" => run_sub_pipeline(&run, &scope, &node, context).await,
            _ => return run_step(&run, &scope, &node, context, session).await,
        };
        done.session = session;
        done
    })
}

async fn run_parallel(run: &Arc<Run>, scope: &Arc<Scope>, node: &PipelineNode, context: Context) -> Done {
    let started = run.start(scope, node, "").await;
    let mut done = run_graph(run, scope, &scope.children(node), context.clone(), false).await;
    let (status, output) = if done.failed() {
        (NodeStatus::Failed, "Parallel group failed")
    } else {
        (NodeStatus::Success, "Parallel group completed")
    };
    run.finish_group(scope, node, &context, started, status, output, &mut done).await;
    done
}

async fn run_loop(run: &Arc<Run>, scope: &Arc<Scope>, node: &PipelineNode, context: Context) -> Done {
    let shown = scope.shown_id(node);
    let source = substitute(&node.instructions, scope, &context);
    let all = split_items(&source, node.loop_separator.as_deref());
    let max = node.max_iterations.unwrap_or(DEFAULT_LOOP_ITEMS).min(MAX_LOOP_ITEMS) as usize;
    let count = all.len().min(max);
    let started = run.start(scope, node, &format!("Loop: {} items", count)).await;
    if all.len() > count {
        run.log(&shown, format!("Only the first {} of {} items will run (limit of this loop)", count, all.len()));
    }
    let children = scope.children(node);
    log_loop_estimate(run, scope, &children, &shown, count).await;

    let limit = |secs: Option<u64>| secs.map(|s| Instant::now() + Duration::from_secs(s));
    let loop_deadline = limit(node.loop_timeout);
    let mut done = Done::default();
    let mut current = Context {
        default_model: node.loop_model.clone().or(context.default_model.clone()),
        ..context.clone()
    };
    let mut failed_at = None;
    for (i, item) in all.iter().take(count).enumerate() {
        if run.is_cancelled() {
            break;
        }
        run.log(&shown, format!("--- Loop iteration {}/{}: {} ---", i + 1, count, item));
        current.variables.insert("LOOP_ITEM".into(), item.clone());
        current.variables.insert("LOOP_INDEX".into(), i.to_string());
        current.variables.insert("LOOP_COUNT".into(), count.to_string());
        current.key_prefix = format!("{}{}[{}]/", context.key_prefix, node.id, i);
        current.iteration = Some((node.id.clone(), i as u32));
        current.deadline = [context.deadline, loop_deadline, limit(node.timeout)].into_iter().flatten().min();

        let iteration = run_graph(run, scope, &children, current.clone(), true).await;
        let failed = iteration.failed();
        done.cost += iteration.cost;
        done.fresh |= iteration.fresh;
        current.reuse &= !iteration.fresh;
        done.outputs.extend(iteration.outputs);
        for (id, result) in &iteration.results {
            if result.status == NodeStatus::Success && !result.output.is_empty() {
                let gathered = done.outputs.entry(format!("{}_all", id)).or_default();
                if !gathered.is_empty() {
                    gathered.push('\n');
                }
                gathered.push_str(&result.output);
            }
        }
        done.results.extend(iteration.results);
        current.outputs.extend(done.outputs.clone());
        if failed {
            failed_at = Some(i + 1);
            break;
        }
    }
    let (status, output) = match failed_at {
        Some(i) => (NodeStatus::Failed, format!("Loop stopped by a failure at item {}/{}", i, count)),
        None => (NodeStatus::Success, format!("Loop completed: {} items", count)),
    };
    run.finish_group(scope, node, &context, started, status, &output, &mut done).await;
    done
}

async fn log_loop_estimate(run: &Run, scope: &Scope, children: &[String], shown: &str, items: usize) {
    let is_ai = |id: &&String| scope.nodes.get(*id).is_some_and(|n| n.node_type == "ai-task");
    let ai_children = children.iter().filter(is_ai).count();
    if ai_children == 0 || items == 0 {
        return;
    }
    let Ok(Some(average)) = db::get_avg_ai_step_cost(&run.pool).await else { return };
    let estimate = average * (items * ai_children) as f64;
    run.log(
        shown,
        format!(
            "Estimated loop cost: ${:.2} ({} items x {} AI children x ${:.4} avg/step)",
            estimate, items, ai_children, average
        ),
    );
    if let Some(limit) = scope.pipeline.max_cost_usd.filter(|limit| estimate > *limit) {
        run.log(shown, format!("Estimated cost ${:.2} exceeds budget limit ${:.2}", estimate, limit));
    }
}

async fn run_sub_pipeline(run: &Arc<Run>, scope: &Arc<Scope>, node: &PipelineNode, context: Context) -> Done {
    let started = run.start(scope, node, "").await;
    let mut done = Done::default();
    let (status, output) = match open_sub_pipeline(run, scope, node) {
        Err(e) => {
            run.log(&scope.shown_id(node), e.clone());
            done.fresh = true;
            (NodeStatus::Failed, e)
        }
        Ok(sub) => {
            let inner = Context {
                variables: sub.pipeline.variables.clone(),
                default_model: sub.pipeline.default_model.clone(),
                key_prefix: format!("{}{}/", context.key_prefix, node.id),
                deadline: context.deadline,
                reuse: context.reuse,
                ..Default::default()
            };
            let members = graph::top_level(&sub.pipeline, &sub.parents);
            let inside = run_graph(run, &sub, &members, inner, false).await;
            done.cost = inside.cost;
            done.fresh = inside.fresh;
            let name = &sub.pipeline.name;
            if inside.failed() {
                (NodeStatus::Failed, format!("Sub-pipeline '{}' failed", name))
            } else {
                (NodeStatus::Success, format!("Sub-pipeline '{}' completed", name))
            }
        }
    };
    run.finish_group(scope, node, &context, started, status, &output, &mut done).await;
    done
}

fn open_sub_pipeline(run: &Run, scope: &Arc<Scope>, node: &PipelineNode) -> Result<Arc<Scope>, String> {
    let name = node
        .pipeline_ref
        .as_deref()
        .filter(|r| !r.is_empty())
        .ok_or_else(|| format!("No pipeline selected for sub-pipeline node '{}'", node.name))?;
    let pipeline = load_pipeline_by_name(&run.project_path, name)?;
    let mut chain = scope.chain.clone();
    chain.push(pipeline.name.clone());
    if scope.chain.contains(&pipeline.name) {
        return Err(format!("Circular pipeline reference detected: {}", chain.join(" -> ")));
    }
    let mut sub = Scope::new(pipeline, scope.inputs.clone())?;
    sub.chain = chain;
    sub.prefix = format!("{}/", scope.shown_id(node));
    sub.parent = Some(scope.clone());
    Ok(Arc::new(sub))
}

/// Run a step that does something by itself: a command, an AI task, an approval…
async fn run_step(
    run: &Arc<Run>,
    scope: &Arc<Scope>,
    node: &PipelineNode,
    context: Context,
    session: Option<Session>,
) -> Done {
    let shown = scope.shown_id(node);
    let is_ai = node.node_type == "ai-task";
    let model = node.model.clone().or(context.default_model.clone());
    // Independent of the conversation, which another run does not have.
    let task = instructions(scope, node, &context, None);
    let parts = [&node.node_type, &task, model.as_deref().unwrap_or(""), node.agent.as_deref().unwrap_or(""), &run.project_path];
    let hash = hash_instructions(&parts.map(|p: &str| format!("{}:{}", p.len(), p)).concat());

    let prior = run.prior.get(&format!("{}{}", context.key_prefix, node.id));
    let known = if let Some(prior) = prior.filter(|p| context.reuse && p.hash == hash) {
        run.log(&shown, "--- Reusing previous result (resumed) ---");
        Some((prior.output.clone(), false))
    } else if node.cache && is_ai {
        let cached = db::find_cached_step(&run.pool, &hash).await.ok().flatten();
        cached.map(|output| {
            run.log(&shown, "--- Using cached result ---");
            (output, true)
        })
    } else {
        None
    };
    if let Some((output, fresh)) = known {
        // Paid when it was first run: it costs nothing here.
        let result = NodeResult::new(node, NodeStatus::Success, &output);
        run.finish(scope, node, &context, &result, &hash, None).await;
        return Done { fresh, outputs: outputs_of(node, &output), ..Done::step(&node.id, result) };
    }

    if node.node_type == "comment" {
        let result = NodeResult::new(node, NodeStatus::Skipped, "");
        run.show(scope, node, &result, false).await;
        return Done { fresh: false, session, ..Done::step(&node.id, result) };
    }

    let started = run.start(scope, node, "").await;
    let session_to_continue = session
        .as_ref()
        .filter(|s| is_ai && scope.pipeline.shared_session && !node.cache && s.agent == node.agent);
    let retries = matches!(node.node_type.as_str(), "shell" | "git" | "ai-task");
    let attempts = node.retry.as_ref().filter(|_| retries).map_or(1, |r| r.max.max(1));
    let delay = Duration::from_secs(node.retry.as_ref().map_or(0, |r| r.delay as u64));

    let (script, refused) = if matches!(node.node_type.as_str(), "shell" | "git") {
        match allowed_script(run, scope, node, &context).await {
            Ok(script) => (Some(script), None),
            Err(outcome) => (None, Some(outcome)),
        }
    } else {
        (None, None)
    };

    let mut cost: Option<f64> = None;
    let mut attempt = 1;
    let outcome = loop {
        if let Some(outcome) = refused {
            break outcome;
        }
        if run.is_cancelled() {
            break Outcome::new(NodeStatus::Cancelled, "Cancelled");
        }
        run.log(&shown, format!("--- {} (attempt {}/{}) ---", node.name, attempt, attempts));
        let outcome =
            attempt_step(run, scope, node, &context, script.as_ref(), model.as_deref(), session_to_continue).await;
        // Every attempt is paid for, the failed ones too.
        if let Some(spent) = outcome.cost_usd {
            cost = Some(cost.unwrap_or(0.0) + spent);
            run.spend(scope, &shown, spent).await;
        }
        if outcome.status != NodeStatus::Failed || attempt == attempts {
            break outcome;
        }
        if !delay.is_zero() {
            run.log(&shown, format!("Retrying in {}s...", delay.as_secs()));
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = cancelled(&run.cancel) => {}
            }
        }
        attempt += 1;
    };

    let result = NodeResult {
        exit_code: outcome.exit_code,
        started_at: started,
        attempt,
        cost_usd: cost,
        ..NodeResult::new(node, outcome.status, &outcome.output)
    };
    let model = is_ai.then(|| model.as_deref().unwrap_or("claude"));
    run.finish(scope, node, &context, &result, &hash, model).await;

    let succeeded = result.status == NodeStatus::Success;
    let next_session = match outcome.session_id.filter(|_| is_ai && succeeded) {
        Some(id) => {
            let mut steps = session_to_continue.map(|s| s.steps.clone()).unwrap_or_default();
            steps.push(node.id.clone());
            Some(Session { id, agent: node.agent.clone(), steps })
        }
        None if is_ai => None,
        None => session,
    };
    Done {
        outputs: if succeeded { outputs_of(node, &result.output) } else { HashMap::new() },
        session: next_session,
        cost: cost.unwrap_or(0.0),
        ..Done::step(&node.id, result)
    }
}

/// Prepare a command and make sure that it may run: rules of the project, then the user.
async fn allowed_script(run: &Run, scope: &Scope, node: &PipelineNode, context: &Context) -> Result<Script, Outcome> {
    let shown = scope.shown_id(node);
    let fail = |message: String| {
        run.log(&shown, &message);
        Outcome::new(NodeStatus::Failed, message)
    };
    let references = references(run, scope, node, context).map_err(fail)?;
    let script = prepare_script(scope, node, context, &references).map_err(fail)?;

    let policy = projects::policy(&run.project_path).map_err(fail)?;
    // As it will run, except for data: it is never read as a command, whatever it contains.
    let mut written = node.instructions.clone();
    let mut author: Vec<&Reference> = references.iter().filter(|r| !r.is_data && !r.var.starts_with("AF_SECRET_")).collect();
    author.sort_by_key(|r| std::cmp::Reverse(r.text.len()));
    for reference in author {
        written = written.replace(&reference.text, &reference.value);
    }
    let (mut action, mut why) = policy.check(&written);
    if action == Action::Allow {
        let mut data = references;
        for name in given_names(scope, context).into_keys() {
            for text in [format!("${}", name), format!("${{{}}}", name)] {
                data.push(Reference { text, var: String::new(), value: String::new(), is_data: true });
            }
        }
        if shell::runs_data(&node.instructions, &data) {
            action = Action::Ask;
            why = "runs text that comes from a previous step or an input".into();
        }
    }
    if action == Action::Block {
        return Err(fail(format!("Blocked by the rules of this project: {}", why)));
    }
    if action == Action::Ask {
        let command = run.secrets.hide(&substitute(&node.instructions, scope, context));
        let known = |command: &str| run.confirmed.lock().unwrap_or_else(|e| e.into_inner()).contains(command);
        if !known(&command) {
            let remaining = context.deadline.map(|d| d.saturating_duration_since(Instant::now()));
            let preview = text::head(&command, MAX_PREVIEW);
            let cut = if preview.len() < command.len() { "\n[…] The end is not shown" } else { "" };
            let question = serde_json::json!({ "reason": why, "command": format!("{}{}", preview, cut) });
            let outcome = ask_approval(run, scope, node, context, remaining, question).await;
            if outcome.status != NodeStatus::Success {
                return Err(outcome);
            }
            run.confirmed.lock().unwrap_or_else(|e| e.into_inner()).insert(command);
        }
    }
    Ok(script)
}

#[allow(clippy::too_many_arguments)]
async fn attempt_step(
    run: &Arc<Run>,
    scope: &Scope,
    node: &PipelineNode,
    context: &Context,
    script: Option<&Script>,
    model: Option<&str>,
    session: Option<&Session>,
) -> Outcome {
    let shown = scope.shown_id(node);
    let remaining = context.deadline.map(|d| d.saturating_duration_since(Instant::now()));
    let limit = [node.timeout.map(Duration::from_secs), remaining].into_iter().flatten().min();
    let fail = |message: String| {
        run.log(&shown, message.clone());
        Outcome::new(NodeStatus::Failed, message)
    };
    if limit.is_some_and(|l| l.is_zero()) {
        return fail("The time allowed to this step is over".into());
    }

    let (mut command, input) = match node.node_type.as_str() {
        "shell" | "git" => {
            let Some(script) = script else { return fail("This command was not prepared".into()) };
            let mut command = Command::new("bash");
            command.arg("-c").arg(&script.text).envs(script.environment.iter().cloned());
            (command, None)
        }
        "ai-task" => {
            if let Some(agent) = &node.agent {
                let own = safe_name_of(&run.project_path, &scope.pipeline.name);
                if *agent == own || *agent == format!("_pipeline--{}", own) {
                    return fail(format!(
                        "Self-reference detected: node '{}' references agent '{}' which belongs to the current pipeline '{}'. This would cause an infinite loop.",
                        node.name, agent, scope.pipeline.name
                    ));
                }
            }
            let mut command = Command::new(&run.cli_path);
            if let Some(agent) = &node.agent {
                command.arg("--agent").arg(agent);
            }
            if let Some(model) = model {
                command.arg("--model").arg(model);
            }
            if let Some(session) = session {
                // By its id, never "the latest one": that could be the user's own conversation.
                // A copy, so that two steps can start from the same point.
                command.args(["--resume", &session.id, "--fork-session"]);
            }
            command.args(["--print", "--output-format", "stream-json", "--verbose"]);
            match projects::policy(&run.project_path) {
                Ok(policy) => command.args(policy.claude_args()),
                Err(e) => return fail(e),
            };
            for name in secrets::used_in(&node.instructions) {
                match run.secrets.get(&name) {
                    Ok(value) => command.env(secrets::var_of(&name), value),
                    Err(e) => return fail(e),
                };
            }
            (command, Some(instructions(scope, node, context, session)))
        }
        #[cfg(test)]
        "crash" => panic!("test of a bug in the engine"),
        "approval-gate" => return ask_approval(run, scope, node, context, limit, serde_json::json!({})).await,
        other => return fail(format!("Unknown step type '{}'", other)),
    };
    command.current_dir(&run.project_path);

    let speaker = run.clone();
    let log = move |lines: Vec<String>| {
        let lines = lines.iter().map(|l| speaker.secrets.hide(l)).collect();
        speaker.show_lines(&shown, lines);
    };
    let outcome = process::run(command, input, node.node_type == "ai-task", limit, &run.cancel, log).await;
    Outcome { output: run.secrets.hide(&outcome.output), ..outcome }
}

async fn ask_approval(
    run: &Run,
    scope: &Scope,
    node: &PipelineNode,
    context: &Context,
    limit: Option<Duration>,
    mut question: serde_json::Value,
) -> Outcome {
    let shown = scope.shown_id(node);
    let request = format!("{}{}", context.key_prefix, node.id);
    run.log(&shown, format!("Waiting for approval: {}", node.name));
    let (answer, answered) = tokio::sync::oneshot::channel::<bool>();
    if let Some(active) = run.active.lock().await.as_mut() {
        active.approvals.insert(request.clone(), answer);
    }
    question["run_id"] = run.id.clone().into();
    question["request_id"] = request.clone().into();
    question["node_id"] = shown.clone().into();
    question["name"] = node.name.clone().into();
    run.events.send("approval-requested", question);
    let time_is_up = async {
        match limit {
            Some(limit) => tokio::time::sleep(limit).await,
            None => std::future::pending().await,
        }
    };
    let outcome = tokio::select! {
        answer = answered => match answer {
            Ok(true) => Outcome::new(NodeStatus::Success, "Approved"),
            _ => Outcome::new(NodeStatus::Failed, "Rejected"),
        },
        _ = time_is_up => Outcome::new(NodeStatus::Failed, "No answer in time"),
        _ = cancelled(&run.cancel) => Outcome::new(NodeStatus::Cancelled, "Cancelled"),
    };
    if let Some(active) = run.active.lock().await.as_mut() {
        active.approvals.remove(&request);
    }
    run.log(&shown, outcome.output.clone());
    // The answer is not data for the next steps.
    Outcome { output: String::new(), ..outcome }
}

// --- Text given to steps ---

/// Longest names first, so that `$KEY` does not eat the start of `$KEY_2`.
fn by_length(map: &HashMap<String, String>) -> Vec<(&String, &String)> {
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
    entries
}

fn substitute(source: &str, scope: &Scope, context: &Context) -> String {
    let mut result = source.to_string();
    for (k, v) in by_length(&context.variables) {
        result = result.replace(&format!("${}", k), v).replace(&format!("${{{}}}", k), v);
    }
    for (k, v) in by_length(&scope.inputs) {
        result = result.replace(&format!("{{input.{}}}", k), v).replace(&format!("{{{}}}", k), v);
    }
    for (k, v) in by_length(&context.outputs) {
        result = result.replace(&format!("{{output.{}}}", k), v);
    }
    result
}

/// What the step is asked to do, everything included.
fn instructions(scope: &Scope, node: &PipelineNode, context: &Context, session: Option<&Session>) -> String {
    if node.node_type != "ai-task" {
        return substitute(&node.instructions, scope, context);
    }
    // Before data is added: what a previous step wrote cannot ask for a secret.
    let mut own = node.instructions.clone();
    let secrets = secrets::used_in(&own);
    for name in &secrets {
        let var = format!("${}", secrets::var_of(name));
        own = own.replace(&format!("${{secret.{}}}", name), &var);
    }
    let mut longest_first: Vec<&String> = secrets.iter().collect();
    longest_first.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in longest_first {
        own = own.replace(&format!("$secret.{}", name), &format!("${}", secrets::var_of(name)));
    }
    let mut result = substitute(&own, scope, context);
    if !secrets.is_empty() {
        let vars: Vec<String> = secrets.iter().map(|name| secrets::var_of(name)).collect();
        result.push_str(&format!(
            "\n\n--- Secrets ---\nThese variables of the environment hold secrets: {}. Use them by name in commands. Never display their value.",
            vars.join(", ")
        ));
    }
    let inputs: Vec<String> = node
        .inputs
        .iter()
        .filter_map(|key| {
            let value = scope
                .inputs
                .get(key)
                .or_else(|| context.outputs.get(key))
                .or_else(|| context.variables.get(key))?;
            (!value.is_empty()).then(|| format!("{}: {}", key, value))
        })
        .collect();
    if !inputs.is_empty() {
        result.push_str("\n\n--- Pipeline Inputs ---\n");
        result.push_str(&inputs.join("\n"));
    }

    let mut seen = HashSet::new();
    let previous: Vec<String> = scope
        .pipeline
        .edges
        .iter()
        // A continued conversation already holds the results of its own steps, not the others.
        .filter(|e| e.to == node.id && !session.is_some_and(|s| s.steps.contains(&e.from)))
        .filter(|e| seen.insert(&e.from))
        .filter_map(|e| {
            let output = context.outputs.get(&e.from).filter(|o| !o.is_empty())?;
            let kept = text::tail(output, MAX_CONTEXT);
            let mark = if kept.len() < output.len() { "[truncated]\n" } else { "" };
            Some(format!("[{}]:\n{}{}", e.from, mark, kept))
        })
        .collect();
    if !previous.is_empty() {
        result.push_str("\n\n--- Previous Step Results ---\n");
        result.push_str(&previous.join("\n\n"));
    }

    if !node.outputs.is_empty() {
        let fields: Vec<String> = node.outputs.iter().map(|k| format!("\"{}\": \"...\"", k)).collect();
        result.push_str(&format!("\n\nAt the end, output:\n--- OUTPUTS ---\n{{{}}}", fields.join(", ")));
    }
    result
}

/// Everything a script can refer to.
fn references(run: &Run, scope: &Scope, node: &PipelineNode, context: &Context) -> Result<Vec<Reference>, String> {
    let is_name = |s: &str| {
        !s.starts_with(|c: char| c.is_ascii_digit()) && !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let mut taken = HashSet::new();
    let mut var_for = |kind: &str, key: &str| {
        let slug: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let mut var = format!("AF_{}_{}", kind, slug);
        while !taken.insert(var.clone()) {
            var.push('_');
        }
        var
    };
    let mut references = Vec::new();
    let mut add = |texts: Vec<String>, var: String, value: &str, is_data: bool| {
        let value = value.replace('\0', "");
        references.extend(texts.into_iter().map(|text| Reference { text, var: var.clone(), value: value.clone(), is_data }));
    };
    for (key, value) in by_length(&context.variables) {
        let var = if is_name(key) { key.clone() } else { var_for("VAR", key) };
        let is_item = key == "LOOP_ITEM" && context.iteration.is_some();
        add(vec![format!("${}", key), format!("${{{}}}", key)], var, value, is_item);
    }
    for (key, value) in by_length(&scope.inputs) {
        let mut texts = vec![format!("{{input.{}}}", key), format!("{{{}}}", key)];
        if !context.variables.contains_key(key) {
            texts.push(format!("${{{}}}", key));
        }
        add(texts, var_for("INPUT", key), value, true);
    }
    for (key, value) in by_length(&context.outputs) {
        add(vec![format!("{{output.{}}}", key)], var_for("OUTPUT", key), value, true);
    }
    for name in secrets::used_in(&node.instructions) {
        let value = run.secrets.get(&name)?;
        add(vec![format!("$secret.{}", name), format!("${{secret.{}}}", name)], secrets::var_of(&name), value, false);
    }
    Ok(references)
}

fn prepare_script(scope: &Scope, node: &PipelineNode, context: &Context, references: &[Reference]) -> Result<Script, String> {
    let (text, used) = shell::prepare(&node.instructions, references)?;
    if let Some(found) = used.iter().find(|f| f.place == Place::Command && shell::has_syntax(&f.reference.value)) {
        let name = &found.reference.text;
        return Err(format!("{} holds a whole command line. To run it, write: eval \"{}\"", name, name));
    }
    // For the programs that the script starts. What it uses itself comes after, and wins.
    let mut environment = Vec::new();
    let mut size = 0;
    let variables = context.variables.iter().filter(|(k, _)| !k.is_empty() && !k.contains(['=', '\0']));
    let variables = variables.map(|(k, v)| (k.clone(), v.replace('\0', "")));
    for (name, value) in variables.chain(given_names(scope, context)) {
        if value.len() <= MAX_VALUE && size + value.len() <= MAX_ENVIRONMENT {
            size += value.len();
            environment.push((name, value));
        }
    }
    for found in used {
        let Reference { text, var, value, .. } = found.reference;
        if value.len() > MAX_VALUE {
            return Err(format!(
                "{} is too large to be given to a command ({} KB). Write it to a file in the step that produces it",
                text, value.len() / 1024
            ));
        }
        environment.push((var.clone(), value.clone()));
    }
    Ok(Script { text, environment })
}

/// Inputs and previous results, for scripts: `$BRANCH_NAME`, `$WORKTREE_PATH`… Only under
/// names chosen in the pipeline: a result must not be able to replace `$PATH`.
fn given_names(scope: &Scope, context: &Context) -> HashMap<String, String> {
    let mut chosen: HashSet<String> = HashSet::new();
    for node in &scope.pipeline.nodes {
        chosen.extend(graph::names_given(node));
    }
    let outputs = context.outputs.iter().filter(|(k, _)| chosen.contains(*k));
    let all = scope.inputs.iter().chain(outputs);
    all.map(|(k, v)| (to_env_var_name(k), v.replace('\0', "")))
        .filter(|(k, _)| !k.is_empty() && !k.contains(['=', '\0']) && !RESERVED.contains(&k.as_str()))
        .collect()
}

/// Names under which the next steps find this output.
fn outputs_of(node: &PipelineNode, output: &str) -> HashMap<String, String> {
    if output.is_empty() {
        return HashMap::new();
    }
    let mut outputs = HashMap::from([
        (graph::slug(&node.name), output.to_string()),
        (node.id.clone(), output.to_string()),
    ]);
    outputs.extend(parse_structured_outputs(output).unwrap_or_default());
    outputs
}

fn separator(name: &str) -> &str {
    match name {
        "" | "newline" => "\n",
        "comma" => ",",
        "space" => " ",
        "tab" => "\t",
        custom => custom,
    }
}

/// Items of a loop, trimmed, without the empty ones.
pub fn split_items(source: &str, separator_name: Option<&str>) -> Vec<String> {
    source
        .split(separator(separator_name.unwrap_or("newline")))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

// --- Reporting ---

impl Run {
    fn is_cancelled(&self) -> bool {
        *self.cancel.borrow() || self.cancel.has_changed().is_err()
    }

    fn log(&self, shown_id: &str, line: impl AsRef<str>) {
        let line = self.secrets.hide(line.as_ref());
        self.events.send("node-log", serde_json::json!({ "run_id": self.id, "node_id": shown_id, "line": line }));
    }

    fn show_lines(&self, shown_id: &str, lines: Vec<String>) {
        if !lines.is_empty() {
            self.events.send("node-log-batch", serde_json::json!({ "run_id": self.id, "node_id": shown_id, "lines": lines }));
        }
    }

    /// Update the state of a step in the interface.
    async fn show(&self, scope: &Scope, node: &PipelineNode, result: &NodeResult, current: bool) {
        let shown = scope.shown_id(node);
        let mut result = result.clone();
        result.node_id = shown.clone();
        if scope.parent.is_some() {
            result.node_name = format!("{} › {}", scope.pipeline.name, node.name);
        }
        let mut active = self.active.lock().await;
        let Some(active) = active.as_mut() else { return };
        if current {
            active.state.current_node = Some(shown.clone());
        }
        active.state.node_results.insert(shown.clone(), result.clone());
        let delta = RunStateDelta {
            run_id: self.id.clone(),
            status: None,
            current_node: current.then_some(Some(shown)),
            total_cost_usd: Some(active.state.total_cost_usd),
            node_result: Some(result),
        };
        self.events.send("run-update-delta", serde_json::json!(delta));
    }

    /// Returns the start time.
    async fn start(&self, scope: &Scope, node: &PipelineNode, output: &str) -> Option<String> {
        let result = NodeResult { finished_at: None, ..NodeResult::new(node, NodeStatus::Running, output) };
        self.show(scope, node, &result, true).await;
        result.started_at
    }

    /// Record the end of a step, then show it.
    async fn finish(
        &self,
        scope: &Scope,
        node: &PipelineNode,
        context: &Context,
        result: &NodeResult,
        hash: &str,
        model: Option<&str>,
    ) {
        let is_group = matches!(node.node_type.as_str(), "parallel" | "loop" | "sub-pipeline");
        let step = NewStep {
            run_id: &self.id,
            step_key: &format!("{}{}", context.key_prefix, node.id),
            node_id: &scope.shown_id(node),
            node_name: &node.name,
            started_at: result.started_at.as_deref(),
            finished_at: result.finished_at.as_deref(),
            status: &format!("{:?}", result.status),
            attempt: result.attempt,
            instructions_hash: hash,
            exit_code: result.exit_code,
            output: &result.output,
            cost_usd: result.cost_usd.filter(|_| !is_group),
            model,
            approval_state: (node.node_type == "approval-gate").then_some(match result.status {
                NodeStatus::Success => "approved",
                NodeStatus::Failed => "rejected",
                _ => "unanswered",
            }),
            iteration_index: context.iteration.as_ref().map(|(_, i)| *i),
            loop_parent_id: context.iteration.as_ref().map(|(id, _)| id.as_str()),
        };
        if let Err(e) = db::insert_step(&self.pool, &step).await {
            log::error!("Step {} is missing from the history: {}", step.step_key, e);
        }
        self.show(scope, node, result, false).await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn finish_group(
        &self,
        scope: &Scope,
        node: &PipelineNode,
        context: &Context,
        started: Option<String>,
        status: NodeStatus,
        output: &str,
        done: &mut Done,
    ) {
        // Cancelled before its end: a group has not succeeded because nothing in it failed.
        let (status, output) = match status {
            NodeStatus::Success if self.is_cancelled() => (NodeStatus::Cancelled, "Cancelled"),
            status => (status, output),
        };
        let result = NodeResult {
            started_at: started,
            cost_usd: Some(done.cost).filter(|c| *c > 0.0),
            ..NodeResult::new(node, status, output)
        };
        self.finish(scope, node, context, &result, "", None).await;
        done.results.insert(node.id.clone(), result);
    }

    /// A bug in the engine stopped this step. The run must not look successful.
    async fn crashed(&self, scope: &Scope, context: &Context, id: &str, e: tokio::task::JoinError) -> Done {
        log::error!("Step {} crashed: {}", id, e);
        let Some(node) = scope.nodes.get(id) else { return Done::default() };
        let message = "Internal error in AgentFlow: this step was stopped. See the error log.";
        self.log(&scope.shown_id(node), message);
        let result = NodeResult::new(node, NodeStatus::Failed, message);
        self.finish(scope, node, context, &result, "", None).await;
        Done::step(id, result)
    }

    /// Count a cost once, in this pipeline and in those that called it.
    async fn spend(&self, scope: &Arc<Scope>, shown_id: &str, cost: f64) {
        let mut exceeded = None;
        let mut at = Some(scope);
        while let Some(scope) = at {
            let mut spent = scope.spent.lock().unwrap_or_else(|e| e.into_inner());
            *spent += cost;
            if let Some(limit) = scope.pipeline.max_cost_usd.filter(|limit| *spent > *limit) {
                exceeded = Some((*spent, limit));
            }
            at = scope.parent.as_ref();
        }
        let mut active = self.active.lock().await;
        let Some(active) = active.as_mut() else { return };
        active.state.total_cost_usd += cost;
        if let Some((spent, limit)) = exceeded {
            self.log(shown_id, format!("Budget limit exceeded: ${:.4} > ${:.2}", spent, limit));
            active.state.status = "budget_exceeded".into();
            active.cancel_tx.send_replace(true);
        }
    }
}

/// Successful steps of a finished run. A step that was run again counts by its last result.
pub fn prior_steps(steps: Vec<db::RunStepRow>) -> HashMap<String, PriorStep> {
    let mut prior = HashMap::new();
    for step in steps {
        let (Some(key), Some(hash)) = (step.step_key, step.instructions_hash) else { continue };
        if step.status == "Success" && !hash.is_empty() {
            prior.insert(key, PriorStep { hash, output: step.log_output.unwrap_or_default() });
        } else {
            prior.remove(&key);
        }
    }
    prior
}
