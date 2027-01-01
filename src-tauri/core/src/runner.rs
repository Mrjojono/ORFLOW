//! Runs a pipeline: one code path for steps, groups, loops, sub-pipelines and retries.

use crate::brief::Brief;
use crate::db::{self, NewStep};
use crate::engine::{
    hash_instructions, parse_structured_outputs, to_env_var_name, ActiveRunHandle, NodeResult, NodeStatus, Order, Orders, RunStateDelta,
};
use crate::graph::{self, Link, Plan};
use crate::how::{Extent, How, Part};
use crate::journal::Journal;
use crate::models::{add, share};
use crate::nodes::{self, Manifest, NodeKind, Role};
use crate::pipelines::{Pipeline, PipelineNode, Sample};
use crate::process::{cancelled, Outcome, Tokens, Used};
use crate::providers::Providers;
use crate::secrets::Secrets;
use crate::step::Step;
use crate::text;
use crate::work::{Progress, Work};
use sqlx::SqlitePool;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinSet;

/// Times a step can be run again through a link that goes back to it.
const MAX_RETRIES_BY_LINK: u32 = 3;

/// One run, from start to end.
pub struct Run {
    pub journal: Arc<Journal>,
    pub pool: SqlitePool,
    pub id: String,
    pub cli_path: String,
    pub project_path: String,
    pub active: ActiveRunHandle,
    pub cancel: watch::Receiver<bool>,
    /// True: no other step starts for now.
    pub pause: watch::Receiver<bool>,
    /// Time spent like that, and since when.
    pub paused: Arc<Mutex<(Duration, Option<Instant>)>>,
    pub how: How,
    /// Successful steps of the run being resumed, by step key.
    pub prior: HashMap<String, PriorStep>,
    /// Steps of the run whose results are used by the part that is run.
    pub recorded: HashMap<String, PriorStep>,
    pub secrets: Secrets,
    /// Services and agents of this computer.
    pub providers: Providers,
    /// What AI steps are told about the project, as it was when the run started.
    pub brief: Result<Brief, String>,
    /// Commands the user has already agreed to during this run.
    pub confirmed: Mutex<HashSet<String>>,
    /// Steps that several turns of a loop run at once: how many, and the last failure.
    pub lanes: Mutex<HashMap<String, (u32, Option<NodeResult>)>>,
    /// What the AI steps do, by id.
    pub works: Mutex<HashMap<String, Work>>,
    /// To reach the steps that are running.
    pub orders: Orders,
}

pub struct PriorStep {
    pub status: NodeStatus,
    pub hash: String,
    pub output: String,
    pub results: BTreeMap<String, String>,
}

/// A pipeline being executed: the main one, or one called by a `sub-pipeline` step.
pub(crate) struct Scope {
    pub(crate) pipeline: Pipeline,
    pub(crate) nodes: HashMap<String, PipelineNode>,
    pub(crate) parents: HashMap<String, String>,
    pub(crate) inputs: HashMap<String, String>,
    /// Pipelines being executed, from the main one to this one.
    pub(crate) chain: Vec<String>,
    /// Tells apart the steps of two pipelines that use the same ids.
    pub(crate) prefix: String,
    pub(crate) spent: Mutex<f64>,
    pub(crate) parent: Option<Arc<Scope>>,
    /// What the user asked to run, if it is not everything.
    pub(crate) part: Option<Part>,
    /// Steps outside of that part: they give what they gave before.
    pub(crate) recorded: HashSet<String>,
}

impl Scope {
    pub(crate) fn new(pipeline: Pipeline, inputs: HashMap<String, String>) -> Result<Self, String> {
        Ok(Self {
            nodes: pipeline.nodes.iter().map(|n| (n.id.clone(), n.clone())).collect(),
            parents: graph::group_parents(&pipeline)?,
            chain: vec![pipeline.name.clone()],
            pipeline,
            inputs,
            prefix: String::new(),
            spent: Mutex::new(0.0),
            parent: None,
            part: None,
            recorded: HashSet::new(),
        })
    }

    pub(crate) fn children(&self, group: &PipelineNode) -> Vec<String> {
        let ids = group.children.iter().flatten();
        ids.filter(|id| self.parents.get(*id) == Some(&group.id)).cloned().collect()
    }

    /// Did the user ask for this very step?
    fn is_asked(&self, id: &str) -> bool {
        self.part.as_ref().is_some_and(|p| p.step == id)
    }

    /// Can a step of this pipeline have a result with this name?
    pub(crate) fn gives(&self, name: &str) -> bool {
        let step = name.split_once('.').map_or(name, |(step, _)| step);
        self.nodes.values().any(|n| {
            let names = graph::names_given(n);
            names.iter().any(|n| n == name || n == step)
        })
    }

    /// Id of the step in the interface.
    pub(crate) fn shown_id(&self, node: &PipelineNode) -> String {
        format!("{}{}", self.prefix, node.id)
    }
}

/// What a step can see and use at the moment it starts.
#[derive(Clone, Default)]
pub(crate) struct Context {
    pub(crate) variables: HashMap<String, String>,
    pub(crate) outputs: HashMap<String, String>,
    pub(crate) default_model: Option<String>,
    pub(crate) key_prefix: String,
    /// Variables whose value comes from the pipeline that called this one: it may hold anything.
    pub(crate) given: HashSet<String>,
    /// Start of each line of the log, when several turns of a loop run at once.
    pub(crate) lane: String,
    /// Loop being executed, and its current iteration.
    pub(crate) iteration: Option<(String, u32)>,
    pub(crate) deadline: Option<Instant>,
    /// Nothing before this step has changed since the run being resumed.
    pub(crate) reuse: bool,
    /// Outside of the part to run: give what was given before, or nothing.
    pub(crate) recorded: bool,
}

/// A Claude conversation, and the steps whose results it already contains.
#[derive(Clone)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) agent: Option<String>,
    pub(crate) steps: Vec<String>,
}

/// What a step, or several, leave behind.
#[derive(Default)]
pub(crate) struct Done {
    pub(crate) results: HashMap<String, NodeResult>,
    pub(crate) outputs: HashMap<String, String>,
    pub(crate) session: Option<Session>,
    /// Something was really executed, as opposed to reused from the previous run.
    pub(crate) fresh: bool,
    pub(crate) cost: f64,
}

impl Done {
    /// How this ends, if a step failed or was stopped.
    pub(crate) fn problem(&self) -> Option<NodeStatus> {
        let problems = || self.results.values().map(|r| &r.status).filter(|s| s.is_problem());
        problems().find(|s| **s == NodeStatus::Failed).or_else(|| problems().next()).cloned()
    }

    fn step(id: &str, result: NodeResult) -> Self {
        Self { results: HashMap::from([(id.to_string(), result)]), fresh: true, ..Default::default() }
    }
}

pub async fn run_pipeline(run: Arc<Run>, mut pipeline: Pipeline, inputs: HashMap<String, String>) -> String {
    // What the user typed when starting the run replaces the default values. For a task, it
    // may be what someone else wrote: nothing in it may be run as a command.
    let mut given = HashSet::new();
    for (key, value) in &mut pipeline.variables {
        if let Some(input) = inputs.get(key).filter(|input| *input != value) {
            value.clone_from(input);
            if run.how.task.is_some() {
                given.insert(key.clone());
            }
        }
    }
    let scope = Scope::new(pipeline, inputs).and_then(|mut scope| {
        let mut members = graph::top_level(&scope.pipeline, &scope.parents);
        if let Some(part) = &run.how.part {
            let selection = graph::select(&scope.pipeline, &scope.parents, part)?;
            (members, scope.recorded) = (selection.members, selection.recorded);
            scope.part = Some(part.clone());
        }
        Ok((scope, members))
    });
    let (scope, members) = match scope {
        Ok((scope, members)) => (Arc::new(scope), members),
        Err(e) => {
            log::error!("Run {}: {}", run.id, e);
            return "failed".into();
        }
    };
    let context = Context {
        variables: scope.pipeline.variables.clone(),
        default_model: scope.pipeline.default_model.clone(),
        given,
        reuse: !run.prior.is_empty(),
        ..Default::default()
    };
    let done = run_graph(&run, &scope, &members, context, false).await;

    let active = run.active.lock().await;
    let decided = active.as_ref().map(|a| a.state.status.clone()).filter(|s| s != "running" && s != "paused");
    if let Some(status) = decided {
        status // budget exceeded, or the app is quitting
    } else if run.is_cancelled() {
        "cancelled".into()
    } else {
        match done.problem() {
            Some(NodeStatus::Failed) => "failed".into(),
            Some(_) => "cancelled".into(), // a step was stopped, not the others
            None => "success".into(),
        }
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
            Some(status) if lets_through(scope, link, &status, results) => open = true,
            Some(status) if status.is_problem() => drop(because.insert(link.from.clone())),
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

/// Does the result at the start of this link let its target run?
fn lets_through(scope: &Scope, link: &Link, status: &NodeStatus, results: &HashMap<String, NodeResult>) -> bool {
    let Some(output) = &link.output else {
        return graph::should_execute_edge(&link.condition, status);
    };
    let way = scope.nodes.get(&link.from).and_then(|n| nodes::exit_name(n, output));
    *status == NodeStatus::Success && way.is_some_and(|name| results.get(&link.from).is_some_and(|r| r.output == name))
}

/// What a step that did not run gives: nothing, under all its names. Without it, the next
/// steps would read what it gave the last time, or its name between braces.
fn nothing_from(scope: &Scope, id: &str) -> HashMap<String, String> {
    let mut names = Vec::new();
    for node in scope.nodes.values().filter(|n| is_inside(scope, &n.id, id)) {
        names.extend(graph::names_given(node));
        let named = nodes::find(&node.node_type).is_some_and(|k| k.manifest().names_results());
        if node.pipeline_ref.is_some() || named {
            // Only the texts of the others tell which ones are expected
            let start = format!("{}.", node.id);
            names.extend(scope.nodes.values().flat_map(graph::names_used).filter(|n| n.starts_with(&start)));
        }
    }
    names.into_iter().map(|name| (name, String::new())).collect()
}

fn status_of(scope: &Scope, link: &Link, results: &HashMap<String, NodeResult>) -> Option<NodeStatus> {
    let is_note = |id: &str| scope.nodes.get(id).is_some_and(|n| nodes::is(n, Role::Note));
    let status = results.get(&link.from).map(|r| r.status.clone());
    match status {
        // A note does nothing: the flow goes through it.
        Some(NodeStatus::Skipped) if is_note(&link.from) => Some(NodeStatus::Success),
        // A child that had nothing to do speaks through its group.
        Some(NodeStatus::Skipped) | None => results.get(&link.source).map(|r| r.status.clone()),
        status => status,
    }
}

/// Run `members`, each as soon as what it needs is over. `in_sequence`: one at a time, in
/// order, stopping at the first failure that no link takes care of.
pub(crate) async fn run_graph(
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
    let mut nothing: HashMap<String, HashMap<String, String>> = HashMap::new();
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
                nothing.remove(&id);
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
            let is_recorded = scope.recorded.contains(id);
            // The user asked for it, whatever the steps before it said
            let is_wanted = scope.is_asked(id) && scope.part.as_ref().is_some_and(|p| p.extent != Extent::Until);
            let checked = if is_wanted || nodes::is(&node, Role::Note) && is_recorded {
                Ok(())
            } else if !is_recorded {
                check_links(&plan, scope, id, &done.results, &skipped)
            } else if run.recorded.contains_key(id) || run.sample_of(scope, &node).is_some() {
                Ok(())
            } else {
                Err(Skipped { because: HashSet::new() })
            };
            if let Err(why) = checked {
                let result = NodeResult::new(&node, NodeStatus::Skipped, "Skipped");
                run.show(scope, &node, &result, false).await;
                done.results.insert(id.clone(), result);
                skipped.insert(id.clone(), why);
                given.retain(|(from, _)| from != id);
                nothing.insert(id.clone(), nothing_from(scope, id));
                continue;
            }
            let mut context = context.clone();
            let sees = plan.sees(id);
            // First: another branch may have a result with the same name
            for (_, outputs) in nothing.iter().filter(|(from, _)| in_sequence || sees.contains(*from)) {
                context.outputs.extend(outputs.clone());
            }
            for (_, outputs) in given.iter().filter(|(from, _)| in_sequence || sees.contains(from)) {
                context.outputs.extend(outputs.clone());
            }
            context.recorded |= is_recorded;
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
            if !status.is_some_and(|s| lets_through(scope, link, &s, &done.results)) || again.contains(&link.target) {
                continue;
            }
            let shown = format!("{}{}", scope.prefix, link.target);
            if scope.recorded.contains(&link.target) {
                run.log(&shown, "Not run again: only the steps after it are part of this run");
                continue;
            }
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
            || done.results.get(&id).is_none_or(|r| !r.status.is_problem())
            || plan.links.iter().any(|l| l.from == id && matches!(l.condition.as_deref(), Some("failure" | "always")));
        stopped = in_sequence && !handled;
    }
    for (name, empty) in nothing.into_values().flatten() {
        done.outputs.entry(name).or_insert(empty);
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
        let Some(kind) = nodes::find(&node.node_type) else {
            let message = nodes::unknown(&node.node_type);
            run.log(&scope.shown_id(&node), &message);
            let result = NodeResult::new(&node, NodeStatus::Failed, &message);
            run.enter(&scope, &node, &context);
            run.finish(&scope, &node, &context, &result, Details::default()).await;
            return Done::step(&node.id, result);
        };
        if run.wait_while_paused().await && run.is_cancelled() {
            return Done::default(); // it never started
        }
        let step = Step::new(run, scope, node, context, session);
        match kind.manifest().role {
            Role::Note => {
                let result = NodeResult::new(&step.node, NodeStatus::Skipped, "");
                step.run.show(&step.scope, &step.node, &result, false).await;
                Done { fresh: false, session: step.session, ..Done::step(&step.node.id, result) }
            }
            Role::Group => run_group(kind, step).await,
            Role::Step => run_step(kind, step).await,
        }
    })
}

async fn run_group(kind: &dyn NodeKind, step: Step) -> Done {
    let started = step.run.start(&step.scope, &step.node, &step.context).await;
    let outcome = kind.run(&step).await;
    let Step { run, scope, node, context, session, inside, .. } = step;
    let mut done = inside.into_inner().unwrap_or_else(|e| e.into_inner());
    // It did not even start what it contains: nothing to reuse from it.
    done.fresh |= outcome.status == NodeStatus::Failed;
    // Cancelled before its end: a group has not succeeded because nothing in it failed.
    let (status, output) = match outcome.status {
        NodeStatus::Success if run.is_cancelled() => (NodeStatus::Cancelled, "Cancelled"),
        status => (status, outcome.output.as_str()),
    };
    let result = NodeResult {
        started_at: started,
        cost_usd: Some(done.cost).filter(|c| *c > 0.0),
        ..NodeResult::new(&node, status, output)
    };
    run.finish(&scope, &node, &context, &result, Details::default()).await;
    done.results.insert(node.id.clone(), result);
    done.session = session;
    done
}

/// Run a step that does something by itself: a command, an AI task, an approval…
async fn run_step(kind: &dyn NodeKind, mut step: Step) -> Done {
    let Manifest { ai, talks, retries, .. } = *kind.manifest();
    let (run, scope, node) = (step.run.clone(), step.scope.clone(), step.node.clone());
    let context = step.context.clone();
    let shown = scope.shown_id(&node);
    let model = step.model();
    // Independent of the conversation, which another run does not have.
    let session = step.session.take();
    let task = kind.task(&step);
    let settings = step.settings();
    let mut parts = vec![&node.node_type, &task, model.as_deref().unwrap_or(""), node.agent.as_deref().unwrap_or(""), &run.project_path];
    if !settings.is_empty() {
        parts.push(&settings);
    }
    let hash = hash_instructions(&parts.iter().map(|p| format!("{}:{}", p.len(), p)).collect::<String>());

    let key = format!("{}{}", context.key_prefix, node.id);
    let given = if let Some(sample) = run.sample_of(&scope, &node) {
        step.log("--- Test data: this step does nothing in this run ---");
        // Without a fingerprint: nothing must take it for a real result
        Some((NodeStatus::Success, sample.output.clone(), sample.results.clone(), ""))
    } else if context.recorded {
        let Some(before) = run.recorded.get(&key) else {
            let result = NodeResult::new(&node, NodeStatus::Skipped, "Skipped");
            run.show(&scope, &node, &result, false).await;
            return Done { fresh: false, ..Done::step(&node.id, result) };
        };
        step.log("--- Result of an earlier run ---");
        Some((before.status.clone(), before.output.clone(), before.results.clone(), before.hash.as_str()))
    } else {
        None
    };
    if let Some((status, output, results, hash)) = given {
        let outputs = if status == NodeStatus::Success || kind.manifest().asks { outputs_of(&node, &output, &results) } else { HashMap::new() };
        let result = NodeResult::new(&node, status, &output);
        run.enter(&scope, &node, &context);
        run.finish(&scope, &node, &context, &result, Details { results, hash, ..Default::default() }).await;
        return Done { fresh: false, outputs, ..Done::step(&node.id, result) };
    }
    let known = if let Some(prior) = run.prior.get(&key).filter(|p| context.reuse && p.hash == hash) {
        step.log("--- Reusing previous result (resumed) ---");
        Some(((prior.output.clone(), prior.results.clone()), false))
    } else if node.cache && ai {
        let cached = db::find_cached_step(&run.pool, &hash).await.ok().flatten();
        cached.map(|given| {
            step.log("--- Using cached result ---");
            (given, true)
        })
    } else {
        None
    };
    if let Some(((output, results), fresh)) = known {
        // Paid when it was first run: it costs nothing here.
        let result = NodeResult::new(&node, NodeStatus::Success, &output);
        run.enter(&scope, &node, &context);
        run.finish(&scope, &node, &context, &result, Details { results: results.clone(), hash: &hash, ..Default::default() }).await;
        return Done { fresh, outputs: outputs_of(&node, &output, &results), ..Done::step(&node.id, result) };
    }

    let started = run.start(&scope, &node, &context).await;
    let continues = |s: &&Session| talks && scope.pipeline.shared_session && !node.cache && s.agent == node.agent;
    step.session = session.as_ref().filter(continues).cloned();
    let attempts = node.retry.as_ref().filter(|_| retries).map_or(1, |r| r.max.max(1));
    let delay = Duration::from_secs(node.retry.as_ref().map_or(0, |r| r.delay as u64));

    if ai {
        let task = text::head(&run.secrets.hide(&step.text()), MAX_TASK).to_string();
        step.progress(vec![Progress::Task { agent: node.agent.clone(), model: model.clone(), task }]);
    }

    let orders = Listening::new(&run, &shown);
    step.cancel = orders.order.stop.subscribe();
    let mut cost: Option<f64> = None;
    let mut tokens: Option<Tokens> = None;
    let mut models = Vec::new();
    let mut attempt = 1;
    let outcome = loop {
        if orders.starts_over() {
            step.log("--- Started over ---");
            attempt = 1;
        }
        tokio::select! {
            _ = run.wait_while_paused() => {}
            _ = cancelled(&step.cancel) => {}
        }
        if orders.must_start_over() {
            continue;
        }
        if step.is_cancelled() {
            break Outcome::new(NodeStatus::Cancelled, "Cancelled");
        }
        step.log(format!("--- {} (attempt {}/{}) ---", node.name, attempt, attempts));
        let outcome = if step.limit().is_some_and(|l| l.is_zero()) {
            step.refuse("The time allowed to this step is over")
        } else {
            orders.obeyed(kind.run(&step)).await
        };
        // Every attempt is paid for, the failed ones too.
        if let Some(spent) = outcome.cost_usd {
            cost = Some(cost.unwrap_or(0.0) + spent);
            run.spend(&scope, &shown, spent).await;
        }
        if let Some(used) = outcome.tokens {
            *tokens.get_or_insert_default() += used;
        }
        for used in share(outcome.cost_usd, outcome.tokens, outcome.models.clone(), model.as_deref().unwrap_or("")) {
            add(&mut models, used);
        }
        if outcome.status != NodeStatus::Success && orders.must_start_over() {
            continue;
        }
        if outcome.status != NodeStatus::Failed || outcome.is_final || attempt == attempts {
            break outcome;
        }
        if !delay.is_zero() {
            step.log(format!("Retrying in {}s...", delay.as_secs()));
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = cancelled(&step.cancel) => {}
                _ = cancelled(&run.cancel) => {}
            }
        }
        attempt += 1;
    };
    drop(orders);
    if outcome.status == NodeStatus::Cancelled && !run.is_cancelled() {
        step.log("Stopped by you. What needs its result does not run.");
    }

    let output = run.secrets.hide(&outcome.output);
    let results = outcome.results.into_iter().map(|(name, value)| (name, run.secrets.hide(&value))).collect::<BTreeMap<_, _>>();
    let result = NodeResult {
        exit_code: outcome.exit_code,
        started_at: started,
        attempt,
        cost_usd: cost,
        tokens,
        ..NodeResult::new(&node, outcome.status, &output)
    };
    let model = ai.then(|| model.as_deref().unwrap_or("claude"));
    run.finish(&scope, &node, &context, &result, Details { results: results.clone(), hash: &hash, model, models: &models }).await;

    let succeeded = result.status == NodeStatus::Success;
    let next_session = match outcome.session_id.filter(|_| talks && succeeded) {
        Some(id) => {
            let mut steps = step.session.map(|s| s.steps).unwrap_or_default();
            steps.push(node.id.clone());
            Some(Session { id, agent: node.agent.clone(), steps })
        }
        None if talks => None,
        None => session,
    };
    Done {
        // The reason of a rejection is what the next attempt needs.
        outputs: if succeeded || kind.manifest().asks { outputs_of(&node, &result.output, &results) } else { HashMap::new() },
        session: next_session,
        cost: cost.unwrap_or(0.0),
        ..Done::step(&node.id, result)
    }
}

/// Start of the task of an AI step, shown while it works.
const MAX_TASK: usize = 2000;

/// A step that can be stopped alone, for as long as this exists.
struct Listening<'a> {
    run: &'a Run,
    shown_id: &'a str,
    order: Arc<Order>,
}

impl<'a> Listening<'a> {
    fn new(run: &'a Run, shown_id: &'a str) -> Self {
        let order = Arc::new(Order { stop: watch::channel(false).0, again: Default::default() });
        run.orders.lock().unwrap_or_else(|e| e.into_inner()).entry(shown_id.into()).or_default().push(order.clone());
        Self { run, shown_id, order }
    }

    /// Do some work, which stops when the whole run does too.
    async fn obeyed<T>(&self, work: impl Future<Output = T>) -> T {
        tokio::pin!(work);
        tokio::select! {
            biased;
            done = &mut work => return done,
            _ = cancelled(&self.run.cancel) => {}
        }
        self.order.stop.send_replace(true);
        work.await
    }

    fn must_start_over(&self) -> bool {
        self.order.again.load(Ordering::SeqCst) && !self.run.is_cancelled()
    }

    /// The order is carried out: the next one is another.
    fn starts_over(&self) -> bool {
        let again = self.must_start_over();
        if again {
            self.order.again.store(false, Ordering::SeqCst);
            self.order.stop.send_replace(false);
        }
        again
    }
}

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        let mut orders = self.run.orders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(all) = orders.get_mut(self.shown_id) {
            all.retain(|o| !Arc::ptr_eq(o, &self.order));
        }
    }
}

/// What the history keeps of a step, and nothing else needs.
#[derive(Default)]
struct Details<'a> {
    results: BTreeMap<String, String>,
    hash: &'a str,
    model: Option<&'a str>,
    models: &'a [Used],
}

/// What a step gives to the others: its output, and `step.name` for each result that has a name.
pub(crate) fn outputs_of(node: &PipelineNode, output: &str, results: &BTreeMap<String, String>) -> HashMap<String, String> {
    let mut outputs = HashMap::new();
    for step in [graph::slug(&node.name), node.id.clone()] {
        outputs.extend(results.iter().map(|(name, value)| (format!("{}.{}", step, name), value.clone())));
        outputs.insert(step, output.to_string());
    }
    outputs.extend(parse_structured_outputs(output).unwrap_or_default());
    outputs
}

// --- Reporting ---

impl Run {
    pub(crate) fn is_cancelled(&self) -> bool {
        *self.cancel.borrow() || self.cancel.has_changed().is_err()
    }

    /// True if there was something to wait for.
    async fn wait_while_paused(&self) -> bool {
        let mut pause = self.pause.clone();
        if !*pause.borrow() {
            return false;
        }
        tokio::select! {
            _ = pause.wait_for(|paused| !paused) => {}
            _ = cancelled(&self.cancel) => {}
        }
        true
    }

    /// A clock that stops while the run is paused, for the time limits.
    pub(crate) fn now(&self) -> Instant {
        let (before, since) = *self.paused.lock().unwrap_or_else(|e| e.into_inner());
        since.unwrap_or_else(Instant::now) - before
    }

    pub(crate) fn sample_of<'a>(&self, scope: &Scope, node: &'a PipelineNode) -> Option<&'a Sample> {
        // Those of a pipeline that this one calls are for its own tests
        let wanted = self.how.samples && scope.parent.is_none() && !scope.is_asked(&node.id);
        let can = nodes::find(&node.node_type).is_some_and(|k| k.manifest().takes_sample());
        node.sample.as_ref().filter(|_| wanted && can)
    }

    pub(crate) fn log(&self, shown_id: &str, line: impl AsRef<str>) {
        let line = self.secrets.hide(line.as_ref());
        self.journal.send("node-log", serde_json::json!({ "run_id": self.id, "node_id": shown_id, "line": line }));
    }

    pub(crate) fn show_lines(&self, shown_id: &str, lines: Vec<String>) {
        if !lines.is_empty() {
            self.journal.send("node-log-batch", serde_json::json!({ "run_id": self.id, "node_id": shown_id, "lines": lines }));
        }
    }

    /// What an AI step does, for the one who watches it.
    pub(crate) fn progress(&self, shown_id: &str, progress: Vec<Progress>) {
        if progress.is_empty() {
            return;
        }
        // Held while sending, so that the last one sent is the last one that happened.
        let mut works = self.works.lock().unwrap_or_else(|e| e.into_inner());
        let work = works.entry(shown_id.into()).or_default();
        progress.iter().cloned().for_each(|p| work.add(p));
        self.journal.send("agent-update", serde_json::json!({ "run_id": self.id, "node_id": shown_id, "work": work, "progress": progress }));
    }

    /// Update the state of a step in the interface.
    pub(crate) async fn show(&self, scope: &Scope, node: &PipelineNode, result: &NodeResult, current: bool) {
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
        self.journal.send("run-update-delta", serde_json::json!(delta));
    }

    /// A loop starts, maybe for the second time.
    pub(crate) fn forget_lanes(&self, scope: &Scope, group: &str) {
        let inside = |id: &String| id.strip_prefix(&scope.prefix).is_some_and(|id| {
            is_inside(scope, id.split_once('/').map_or(id, |(called, _)| called), group)
        });
        self.lanes.lock().unwrap_or_else(|e| e.into_inner()).retain(|id, _| !inside(id));
    }

    /// Several turns of a loop may run the same step at once: count them.
    fn enter(&self, scope: &Scope, node: &PipelineNode, context: &Context) {
        if !context.lane.is_empty() {
            self.lanes.lock().unwrap_or_else(|e| e.into_inner()).entry(scope.shown_id(node)).or_default().0 += 1;
        }
    }

    /// The step is over for one turn. What to show: it still runs as long as another turn is
    /// busy with it, and a failure is not covered by the success of the others.
    fn leave(&self, scope: &Scope, node: &PipelineNode, context: &Context, result: &NodeResult) -> NodeResult {
        if context.lane.is_empty() {
            return result.clone();
        }
        let mut lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        let (busy, failure) = lanes.entry(scope.shown_id(node)).or_default();
        *busy = busy.saturating_sub(1);
        if result.status.is_problem() {
            *failure = Some(result.clone());
        }
        match failure {
            Some(failure) => failure.clone(),
            None if *busy > 0 => NodeResult { status: NodeStatus::Running, finished_at: None, exit_code: None, ..result.clone() },
            None => result.clone(),
        }
    }

    /// Returns the start time.
    async fn start(&self, scope: &Scope, node: &PipelineNode, context: &Context) -> Option<String> {
        self.enter(scope, node, context);
        let result = NodeResult { finished_at: None, ..NodeResult::new(node, NodeStatus::Running, "") };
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
        Details { results, hash, model, models }: Details<'_>,
    ) {
        let kind = nodes::find(&node.node_type).map(|k| k.manifest());
        let is_group = kind.is_some_and(|k| k.role == Role::Group);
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
            tokens: result.tokens,
            results: Some(&results),
            model,
            models,
            approval_state: kind.is_some_and(|k| k.asks).then_some(match result.status {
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
        let shown = self.leave(scope, node, context, result);
        self.show(scope, node, &shown, false).await;
    }

    /// A bug in the engine stopped this step. The run must not look successful.
    async fn crashed(&self, scope: &Scope, context: &Context, id: &str, e: tokio::task::JoinError) -> Done {
        log::error!("Step {} crashed: {}", id, e);
        let Some(node) = scope.nodes.get(id) else { return Done::default() };
        let message = "Internal error in AgentFlow: this step was stopped. See the error log.";
        self.log(&scope.shown_id(node), message);
        let result = NodeResult::new(node, NodeStatus::Failed, message);
        self.finish(scope, node, context, &result, Details::default()).await;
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
        // Without its output, cleaned since, it must run again.
        match step.log_output.filter(|_| step.status == "Success" && !hash.is_empty()) {
            Some(output) => drop(prior.insert(key, PriorStep { status: NodeStatus::Success, hash, output, results: step.results })),
            None => drop(prior.remove(&key)),
        }
    }
    prior
}

/// How every step ended, to use it in place of running it.
pub fn recorded_steps(steps: Vec<db::RunStepRow>) -> HashMap<String, PriorStep> {
    let recorded = steps.into_iter().filter_map(|step| {
        let status = serde_json::from_value(step.status.into()).ok().filter(|s| *s != NodeStatus::Cancelled)?;
        let hash = step.instructions_hash.unwrap_or_default();
        Some((step.step_key?, PriorStep { status, hash, output: step.log_output?, results: step.results }))
    });
    recorded.collect()
}

/// The steps of a part need the results they mention: without them they would act on nothing.
pub(crate) fn check_part(pipeline: &Pipeline, how: &How, recorded: &HashMap<String, PriorStep>) -> Result<(), String> {
    let Some(part) = &how.part else { return Ok(()) };
    let parents = graph::group_parents(pipeline)?;
    let selection = graph::select(pipeline, &parents, part)?;
    let find = |id: &str| pipeline.nodes.iter().find(|n| n.id == id);
    let top = |id: &str| {
        let mut at = id.to_string();
        while let Some(parent) = parents.get(&at) {
            at.clone_from(parent);
        }
        at
    };
    let gives = |id: &String| recorded.contains_key(id) || how.samples && find(id).is_some_and(|n| n.sample.is_some());
    let missing: Vec<&PipelineNode> = pipeline
        .nodes
        .iter()
        .filter(|n| selection.recorded.contains(&top(&n.id)) && !gives(&top(&n.id)))
        .collect();
    for node in pipeline.nodes.iter().filter(|n| selection.members.contains(&top(&n.id)) && !selection.recorded.contains(&top(&n.id))) {
        let used = graph::names_used(node);
        let is_used = |giver: &&&PipelineNode| {
            graph::names_given(giver).iter().any(|name| used.contains(name) || used.contains(&format!("${}", to_env_var_name(name))))
        };
        if let Some(giver) = missing.iter().find(is_used) {
            return Err(format!(
                "\"{}\" uses the result of \"{}\", which has none yet. Run the pipeline up to this step first",
                node.name, giver.name
            ));
        }
    }
    Ok(())
}
