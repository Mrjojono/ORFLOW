//! Starts, resumes, stops and shows runs. See `runner` for what happens inside one.

use crate::work::Work;
use crate::how::How;
use crate::providers::Providers;
use crate::pipelines::{read_project_pipelines, Pipeline, PipelineNode};
use crate::runner::{self, PriorStep, Run};
use crate::nodes::{self, Role};
use crate::journal::{self, Journal};
use crate::process::Tokens;
use crate::watch::Picture;
use crate::{db, graph, projects, secrets, tasks};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Receives what happens during a run, to show it.
pub trait Events: Send + Sync + 'static {
    fn send(&self, name: &str, payload: serde_json::Value);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum NodeStatus {
    Pending,
    Running,
    Success,
    Failed,
    Skipped,
    Cancelled,
}

impl NodeStatus {
    /// It did not do what it had to: nothing that needs it can go on.
    pub fn is_problem(&self) -> bool {
        matches!(self, NodeStatus::Failed | NodeStatus::Cancelled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeResult {
    pub node_id: String,
    pub node_name: String,
    pub status: NodeStatus,
    pub exit_code: Option<i32>,
    pub output: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub attempt: u32,
    /// Every attempt included. For a group: everything it contains.
    pub cost_usd: Option<f64>,
    /// The same for what a model read and wrote.
    #[serde(default)]
    pub tokens: Option<Tokens>,
}

impl NodeResult {
    pub fn new(node: &PipelineNode, status: NodeStatus, output: &str) -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            node_id: node.id.clone(),
            node_name: node.name.clone(),
            exit_code: match status {
                NodeStatus::Success => Some(0),
                NodeStatus::Failed => Some(1),
                _ => None,
            },
            status,
            output: output.to_string(),
            started_at: Some(now.clone()),
            finished_at: Some(now),
            attempt: 1,
            cost_usd: None,
            tokens: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunState {
    pub run_id: String,
    pub pipeline_name: String,
    pub pipeline_id: Option<String>,
    pub project_path: Option<String>,
    /// When it was asked for, then when it started.
    pub started_at: String,
    /// `queued`, `running`, `paused`, or how it ended.
    pub status: String,
    pub node_results: HashMap<String, NodeResult>,
    pub current_node: Option<String>,
    pub total_cost_usd: f64,
    #[serde(default)]
    pub how: How,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunStateDelta {
    pub run_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_node: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_result: Option<NodeResult>,
}

/// A question waiting for the user.
pub struct Question {
    pub answer: tokio::sync::oneshot::Sender<Answer>,
    /// As it was sent to the interface.
    pub asked: serde_json::Value,
}

#[derive(Debug)]
pub struct Answer {
    pub approved: bool,
    pub comment: String,
}

pub struct ActiveRun {
    pub state: RunState,
    /// By request id.
    pub questions: HashMap<String, Question>,
    pub cancel_tx: tokio::sync::watch::Sender<bool>,
    pub pause_tx: tokio::sync::watch::Sender<bool>,
    /// Time spent paused, and since when.
    pub paused: Arc<std::sync::Mutex<(Duration, Option<Instant>)>>,
    pub orders: Orders,
}

/// What the user asked of the steps that are running, by id. Several turns of a loop may run
/// the same one.
pub type Orders = Arc<std::sync::Mutex<HashMap<String, Vec<Arc<Order>>>>>;

/// How to reach one step that is running.
pub struct Order {
    pub stop: tokio::sync::watch::Sender<bool>,
    /// Stopped to start over, not for good.
    pub again: std::sync::atomic::AtomicBool,
}

pub type ActiveRunHandle = Arc<Mutex<Option<ActiveRun>>>;

/// Everything the interface needs to show a run it knows nothing of.
#[derive(Debug, Serialize)]
pub struct RunView {
    pub state: RunState,
    /// The last lines of each step.
    pub logs: HashMap<String, std::collections::VecDeque<String>>,
    /// What each AI step did.
    pub agents: HashMap<String, Work>,
    pub questions: Vec<serde_json::Value>,
    /// Number of the last event it contains.
    pub seq: u64,
}

/// Runs pipelines, several at once. The others wait for their turn.
#[derive(Clone)]
pub struct Engine {
    pub pool: SqlitePool,
    events: Arc<dyn Events>,
    /// Folder of the journals. None: they are not kept.
    logs: Option<PathBuf>,
    providers: Providers,
    line: Arc<Mutex<Line>>,
}

/// Runs in progress or waiting, in the order in which they were asked for.
struct Line {
    entries: Vec<Entry>,
    /// How many can run at once.
    limit: usize,
    /// The app is quitting: nothing starts any more.
    closing: bool,
    /// Runs asked for in each project since the app started.
    asked: HashMap<String, u64>,
}

struct Entry {
    id: String,
    /// Project and pipeline: the same one never runs twice at once.
    target: (String, String),
    active: ActiveRunHandle,
    journal: Arc<Journal>,
    /// None once it has started.
    waiting: Option<Ready>,
}

/// A run with all it needs to start.
struct Ready {
    run: Run,
    pipeline: Pipeline,
    inputs: HashMap<String, String>,
}

/// Runs at once, unless the user decides otherwise.
pub const DEFAULT_LIMIT: usize = 3;

pub fn hash_instructions(instructions: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(instructions.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Fingerprint of what a pipeline does. Moving a step on the canvas does not change it.
pub fn hash_pipeline(pipeline: &Pipeline) -> String {
    let mut content = serde_json::to_value(pipeline).unwrap_or_default();
    for node in content["nodes"].as_array_mut().into_iter().flatten() {
        node["position"].take();
    }
    hash_instructions(&content.to_string())
}

/// Convert camelCase or kebab-case to SCREAMING_SNAKE_CASE for env vars.
/// e.g. "branchName" → "BRANCH_NAME", "worktree-path" → "WORKTREE_PATH"
pub fn to_env_var_name(s: &str) -> String {
    let mut result = String::new();
    for (i, c) in s.chars().enumerate() {
        if c == '-' || c == '.' {
            result.push('_');
        } else if c.is_uppercase() && i > 0 {
            let prev = s.chars().nth(i - 1).unwrap_or('_');
            if prev != '_' && prev != '-' && !prev.is_uppercase() {
                result.push('_');
            }
            result.push(c);
        } else {
            result.push(c.to_ascii_uppercase());
        }
    }
    result
}

/// Parse structured outputs from AI node output.
/// Looks for a `--- OUTPUTS ---` marker followed by a JSON object.
pub fn parse_structured_outputs(output: &str) -> Option<HashMap<String, String>> {
    let marker = "--- OUTPUTS ---";
    let idx = output.rfind(marker)?;
    let after = output[idx + marker.len()..].trim();

    // Find the JSON object boundaries
    let start = after.find('{')?;
    let end = after.rfind('}')?;
    if end <= start {
        return None;
    }

    let json_str = &after[start..=end];
    let json: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let obj = json.as_object()?;

    let mut map = HashMap::new();
    for (k, v) in obj {
        let val = match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Null => String::new(),
            other => other.to_string(),
        };
        map.insert(k.clone(), val);
    }
    Some(map)
}

pub fn parse_cost_from_stderr(lines: &[String]) -> Option<f64> {
    for line in lines.iter().rev() {
        let lower = line.to_lowercase();

        // Match patterns like "Total cost: $0.0042" or "total cost: $1.23" (case-insensitive)
        if let Some(pos) = lower.find("total cost:") {
            let after = &line[pos + "total cost:".len()..];
            // Find the dollar amount after the colon
            if let Some(dollar_pos) = after.find('$') {
                let num_str = after[dollar_pos + 1..]
                    .trim()
                    .split(|c: char| !c.is_ascii_digit() && c != '.')
                    .next()
                    .unwrap_or("");
                if let Ok(cost) = num_str.parse::<f64>() {
                    return Some(cost);
                }
            }
        }

        // Match "cost: $X.XX" (without "Total" prefix, case-insensitive)
        if lower.contains("cost:") && !lower.contains("total cost:") {
            if let Some(pos) = lower.find("cost:") {
                let after = &line[pos + "cost:".len()..];
                if let Some(dollar_pos) = after.find('$') {
                    let num_str = after[dollar_pos + 1..]
                        .trim()
                        .split(|c: char| !c.is_ascii_digit() && c != '.')
                        .next()
                        .unwrap_or("");
                    if let Ok(cost) = num_str.parse::<f64>() {
                        return Some(cost);
                    }
                }
            }
        }

        // Match any $X.XX pattern on lines containing "cost" (case-insensitive fallback)
        if lower.contains("cost") {
            let mut search_from = 0;
            while let Some(dollar_pos) = line[search_from..].find('$') {
                let abs_pos = search_from + dollar_pos + 1;
                if abs_pos < line.len() {
                    let num_str: String = line[abs_pos..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if !num_str.is_empty() {
                        if let Ok(cost) = num_str.parse::<f64>() {
                            return Some(cost);
                        }
                    }
                }
                search_from = abs_pos;
            }
        }

        // Check for total_cost_usd in JSON-like output
        if line.contains("total_cost_usd") {
            if let Some(start) = line.find("total_cost_usd") {
                let after = &line[start..];
                // Extract number after colon
                if let Some(colon_pos) = after.find(':') {
                    let num_str = after[colon_pos + 1..]
                        .trim()
                        .trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
                    if let Ok(cost) = num_str.parse::<f64>() {
                        return Some(cost);
                    }
                }
            }
        }
    }
    None
}

/// What to run, and where.
pub struct Request {
    pub pipeline: Pipeline,
    pub inputs: HashMap<String, String>,
    /// Empty: the usual agent, wherever the system finds it.
    pub cli_path: String,
    pub project_path: String,
    pub how: How,
}

impl Engine {
    pub fn new(pool: SqlitePool, events: Arc<dyn Events>, logs: Option<PathBuf>) -> Self {
        let line = Line { entries: Vec::new(), limit: DEFAULT_LIMIT, closing: false, asked: HashMap::new() };
        Self { pool, events, logs, providers: Providers::default(), line: Arc::new(Mutex::new(line)) }
    }

    /// What this computer can use.
    pub fn with_providers(self, providers: Providers) -> Self {
        Self { providers, ..self }
    }

    pub async fn start(&self, request: Request) -> Result<String, String> {
        if let Some(task) = request.how.task {
            if !tasks::exists(&self.pool, &request.project_path, task).await? {
                return Err("This task no longer exists".into());
            }
        }
        self.launch(request, HashMap::new(), None).await
    }

    /// Start again a run that did not succeed, without repeating what did.
    ///
    /// `on_screen` is the pipeline being edited. It is used if it is the one that ran, so that
    /// a correction applies even before it is saved.
    pub async fn resume(
        &self,
        run_id: &str,
        on_screen: Option<Pipeline>,
        cli_path: String,
        project_path: String,
    ) -> Result<String, String> {
        let source = db::get_run_source(&self.pool, run_id).await?.ok_or("Run not found")?;
        let original: Pipeline = source
            .pipeline_json
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok())
            .ok_or("This run was made by an older version and cannot be resumed. Run the pipeline again.")?;
        if let Some(other) = source.project_path.filter(|p| *p != project_path) {
            return Err(format!("This run belongs to another project: {}. Open it first.", other));
        }
        let pipeline = pipeline_to_resume(original, on_screen, &project_path);
        let inputs = source.inputs.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
        let mut steps = db::get_run_steps(&self.pool, run_id).await?;
        // It never got its turn: what it would have reused is in the run before it.
        let mut before = db::get_run(&self.pool, run_id).await?.and_then(|r| r.resumed_from);
        while let Some(id) = before.filter(|_| steps.is_empty()) {
            steps = db::get_run_steps(&self.pool, &id).await?;
            before = db::get_run(&self.pool, &id).await?.and_then(|r| r.resumed_from);
        }
        let prior = runner::prior_steps(steps);
        self.launch(Request { pipeline, inputs, cli_path, project_path, how: source.how }, prior, Some(run_id)).await
    }

    /// Put the run in line. It starts at once if nothing prevents it.
    async fn launch(
        &self,
        request: Request,
        prior: HashMap<String, PriorStep>,
        resumed_from: Option<&str>,
    ) -> Result<String, String> {
        let Request { pipeline, inputs, cli_path, project_path, how } = request;
        projects::check_trusted(&project_path)?;
        nodes::check(&pipeline, &project_path)?;
        graph::group_parents(&pipeline)?;
        let recorded = match how.after.as_deref().filter(|_| how.part.is_some()) {
            Some(id) => runner::recorded_steps(db::get_run_steps(&self.pool, id).await?),
            None => HashMap::new(),
        };
        runner::check_part(&pipeline, &how, &recorded)?;

        // Two runs can start in the same millisecond.
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let mut line = self.line.lock().await;
        if line.closing {
            return Err("The app is closing".into());
        }
        let run_id = format!("run-{}-{}", chrono::Utc::now().timestamp_millis(), &unique[..6]);
        db::insert_run(
            &self.pool,
            &db::NewRun {
                id: &run_id,
                pipeline_name: &pipeline.name,
                inputs: serde_json::to_string(&inputs).ok(),
                resumed_from,
                pipeline_hash: &hash_pipeline(&pipeline),
                pipeline_json: &serde_json::to_string(&pipeline).map_err(|e| e.to_string())?,
                project_path: &project_path,
                how: how.clone(),
            },
        )
        .await?;
        tasks::run_asked(&self.pool, &how).await;
        *line.asked.entry(project_path.clone()).or_default() += 1;

        let (cancel_tx, cancel) = tokio::sync::watch::channel(false);
        let (pause_tx, pause) = tokio::sync::watch::channel(false);
        let state = RunState {
            run_id: run_id.clone(),
            pipeline_name: pipeline.name.clone(),
            pipeline_id: pipeline.id.clone(),
            project_path: Some(project_path.clone()),
            started_at: chrono::Utc::now().to_rfc3339(),
            status: "queued".into(),
            node_results: HashMap::new(),
            current_node: None,
            total_cost_usd: 0.0,
            how: how.clone(),
        };
        let file = self.logs.as_deref().map(|folder| journal::path(folder, &run_id));
        let journal = Arc::new(Journal::new(self.events.clone(), file.as_deref()));
        let target = target(&project_path, &pipeline);
        let active = Arc::new(Mutex::new(Some(ActiveRun { state, questions: HashMap::new(), cancel_tx, pause_tx, paused: Default::default(), orders: Default::default() })));
        let (paused, orders) = active.lock().await.as_ref().map(|a| (a.paused.clone(), a.orders.clone())).unwrap_or_default();
        let run = Run {
            journal: journal.clone(),
            pool: self.pool.clone(),
            id: run_id.clone(),
            cli_path: if cli_path.is_empty() { crate::runtimes::usual().program().into() } else { cli_path },
            project_path,
            active: active.clone(),
            cancel,
            pause,
            paused,
            how,
            prior,
            recorded,
            secrets: Default::default(),
            providers: self.providers.clone(),
            brief: Ok(Default::default()),
            confirmed: Default::default(),
            lanes: Default::default(),
            works: Default::default(),
            orders,
        };
        let waiting = Some(Ready { run, pipeline, inputs });
        line.entries.push(Entry { id: run_id.clone(), target, active: active.clone(), journal: journal.clone(), waiting });
        self.advance(&mut line).await;
        if line.entries.iter().any(|e| e.id == run_id && e.waiting.is_some()) {
            if let Some(active) = active.lock().await.as_ref() {
                show_run(&journal, &active.state);
            }
        }
        Ok(run_id)
    }

    /// Start those whose turn has come.
    async fn advance(&self, line: &mut Line) {
        while !line.closing && line.entries.iter().filter(|e| e.waiting.is_none()).count() < line.limit {
            let busy: HashSet<_> = line.entries.iter().filter(|e| e.waiting.is_none()).map(|e| e.target.clone()).collect();
            let next = line.entries.iter_mut().find(|e| e.waiting.is_some() && !busy.contains(&e.target));
            let Some((entry, ready)) = next.and_then(|e| e.waiting.take().map(|ready| (e, ready))) else { return };
            // Before anyone can see it as started: cancelling or quitting now must be noticed.
            if let Some(active) = entry.active.lock().await.as_mut() {
                active.state.status = "running".into();
                match db::start_run(&self.pool, &entry.id).await {
                    Ok(now) => active.state.started_at = now,
                    Err(e) => log::error!("{}", e),
                }
                show_run(&entry.journal, &active.state);
            }
            tokio::spawn(self.clone().execute(ready));
        }
    }

    // Not an `async fn`: `advance` starts it, and it calls `advance` when it is over.
    fn execute(self, ready: Ready) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let Ready { mut run, pipeline, inputs } = ready;
            run.brief = crate::brief::read(&run.project_path);
            // The system may ask to unlock the keychain: only when it is needed.
            let uses_secrets = |n: &PipelineNode| {
                // Another pipeline: what it uses is only known once it is read.
                let is_other = nodes::is(n, Role::Group) && n.children.is_none();
                is_other || n.texts().iter().any(|text| !secrets::used_in(text).is_empty())
            };
            if pipeline.nodes.iter().any(uses_secrets) {
                let loading = secrets::Secrets::load(run.project_path.clone());
                tokio::select! {
                    secrets = loading => run.secrets = secrets,
                    _ = crate::process::cancelled(&run.cancel) => {}
                }
            }
            let run = Arc::new(run);
            let before = picture(&run.project_path).await;
            // In its own task: whatever happens inside, its place in line is freed.
            let status = tokio::spawn(runner::run_pipeline(run.clone(), pipeline, inputs)).await;
            let status = status.unwrap_or_else(|e| {
                log::error!("Run {} crashed: {}", run.id, e);
                "failed".into()
            });
            finish_run(&self.pool, &run.journal, &run.active, status).await;
            // After its end is recorded: the app may be quitting.
            if let (Some(before), Some(after)) = (before, picture(&run.project_path).await) {
                match db::set_run_files(&self.pool, &run.id, &before.changes_until(&after)).await {
                    Ok(()) => self.events.send("run-files", serde_json::json!({"run_id": run.id})),
                    Err(e) => log::error!("{}", e),
                }
            }
            let mut line = self.line.lock().await;
            line.entries.retain(|e| e.id != run.id);
            self.advance(&mut line).await;
        })
    }

    /// Is this pipeline running, or waiting to?
    pub async fn is_busy(&self, project_path: &str, pipeline: &Pipeline) -> bool {
        let target = target(project_path, pipeline);
        self.line.lock().await.entries.iter().any(|e| e.target == target)
    }

    /// Runs asked for in this project since the app started, and whether one is not over.
    pub async fn activity(&self, project_path: &str) -> (u64, bool) {
        let line = self.line.lock().await;
        let asked = line.asked.get(project_path).copied().unwrap_or(0);
        (asked, line.entries.iter().any(|e| e.target.0 == project_path))
    }

    /// Paused: the steps that are running go on to their end, no other one starts.
    pub async fn pause(&self, run_id: &str, paused: bool) -> Result<(), String> {
        let line = self.line.lock().await;
        let entry = line.entries.iter().find(|e| e.id == run_id).ok_or("This run is over")?;
        let mut active = entry.active.lock().await;
        let active = active.as_mut().ok_or("This run is over")?;
        let (from, to) = if paused { ("running", "paused") } else { ("paused", "running") };
        if active.state.status == to {
            return Ok(());
        }
        if active.state.status != from {
            return Err("Only a run in progress can be paused".into());
        }
        {
            let mut clock = active.paused.lock().unwrap_or_else(|e| e.into_inner());
            match clock.1.take() {
                Some(since) => clock.0 += since.elapsed(),
                None => clock.1 = Some(Instant::now()),
            }
        }
        active.state.status = to.into();
        active.pause_tx.send_replace(paused);
        show_run(&entry.journal, &active.state);
        Ok(())
    }

    /// Stop one step that is running, and nothing else. `again`: to start it over.
    pub async fn stop_step(&self, run_id: &str, node_id: &str, again: bool) -> Result<(), String> {
        let active = self.active(run_id).await.ok_or("This run is over")?;
        let active = active.lock().await;
        let orders = active.as_ref().ok_or("This run is over")?.orders.lock().unwrap_or_else(|e| e.into_inner());
        let running = orders.get(node_id).filter(|all| !all.is_empty()).ok_or("This step is not running")?;
        for order in running {
            order.again.store(again, std::sync::atomic::Ordering::SeqCst);
            order.stop.send_replace(true);
        }
        Ok(())
    }

    pub async fn set_limit(&self, limit: usize) {
        let mut line = self.line.lock().await;
        line.limit = limit.max(1);
        self.advance(&mut line).await;
    }

    pub async fn cancel(&self, run_id: &str) -> Result<(), String> {
        let mut line = self.line.lock().await;
        let i = line.entries.iter().position(|e| e.id == run_id).ok_or("This run is over")?;
        if line.entries[i].waiting.is_some() {
            let entry = line.entries.remove(i);
            finish_run(&self.pool, &entry.journal, &entry.active, "cancelled".into()).await;
        } else if let Some(active) = line.entries[i].active.lock().await.as_ref() {
            active.cancel_tx.send_replace(true);
        }
        Ok(())
    }

    /// The app is quitting: start nothing more, and record that the runs did not end by
    /// themselves. Those that wait are found at the next start.
    pub async fn interrupt(&self) {
        let mut line = self.line.lock().await;
        line.closing = true;
        for entry in line.entries.iter().filter(|e| e.waiting.is_none()) {
            if let Some(active) = entry.active.lock().await.as_mut() {
                active.state.status = "interrupted".into();
                active.cancel_tx.send_replace(true);
            }
        }
    }

    async fn active(&self, run_id: &str) -> Option<ActiveRunHandle> {
        self.line.lock().await.entries.iter().find(|e| e.id == run_id).map(|e| e.active.clone())
    }

    /// Give the user's answer to a question of the run.
    pub async fn answer(&self, run_id: &str, request_id: &str, answer: Answer) -> Result<(), String> {
        let active = self.active(run_id).await.ok_or("This run is over")?;
        let mut active = active.lock().await;
        let run = active.as_mut().ok_or("This run is over")?;
        let question = run.questions.remove(request_id).ok_or("This approval is no longer waiting")?;
        question.answer.send(answer).map_err(|_| "This approval is no longer waiting".to_string())
    }

    fn journal_of(&self, run_id: &str) -> Option<PathBuf> {
        // The id becomes the name of a file.
        let is_safe = !run_id.is_empty() && run_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        self.logs.as_deref().filter(|_| is_safe).map(|folder| journal::path(folder, run_id))
    }

    /// Runs in progress or waiting, with all that happened in them.
    pub async fn live(&self) -> Vec<RunView> {
        let line = self.line.lock().await;
        let mut views = Vec::new();
        for entry in &line.entries {
            let active = entry.active.lock().await;
            let Some(active) = active.as_ref() else { continue };
            let questions = active.questions.values().map(|q| q.asked.clone()).collect();
            // Its state only changes along with an event, under the same lock.
            views.push(RunView { state: active.state.clone(), logs: HashMap::new(), agents: HashMap::new(), questions, seq: entry.journal.position() });
        }
        drop(line);
        for view in &mut views {
            let told = self.told(&view.state.run_id, view.seq).await;
            (view.logs, view.agents) = (told.logs, told.agents);
        }
        views
    }

    async fn told(&self, run_id: &str, until: u64) -> journal::Told {
        let Some(path) = self.journal_of(run_id) else { return Default::default() };
        tokio::task::spawn_blocking(move || journal::read(&path, until)).await.unwrap_or_default()
    }

    /// A run of the history, as it was at its end.
    pub async fn past(&self, run_id: &str) -> Result<RunView, String> {
        let row = db::get_run(&self.pool, run_id).await?.ok_or("Run not found")?;
        let source = db::get_run_source(&self.pool, run_id).await?.ok_or("Run not found")?;
        let told = self.told(run_id, u64::MAX).await;
        let mut node_results = HashMap::new();
        for step in db::get_run_steps(&self.pool, run_id).await? {
            let result = NodeResult {
                node_name: step.node_name.unwrap_or_else(|| step.node_id.clone()),
                status: serde_json::from_value(step.status.into()).unwrap_or(NodeStatus::Failed),
                exit_code: step.exit_code,
                output: step.log_output.unwrap_or_default(),
                started_at: step.started_at,
                finished_at: step.finished_at,
                attempt: step.attempt.max(1) as u32,
                cost_usd: step.cost_usd,
                tokens: step.tokens,
                node_id: step.node_id.clone(),
            };
            node_results.insert(step.node_id, result);
        }
        // Cut short with the app: nothing was recorded at their end.
        for (node_id, (node_name, started_at)) in told.unfinished {
            let output = "Interrupted when the app stopped".to_string();
            let result = NodeResult {
                node_id: node_id.clone(), node_name, status: NodeStatus::Cancelled, exit_code: None, output,
                started_at, finished_at: None, attempt: 1, cost_usd: None, tokens: None,
            };
            node_results.insert(node_id, result);
        }
        let pipeline: Option<Pipeline> = source.pipeline_json.and_then(|json| serde_json::from_str(&json).ok());
        let state = RunState {
            run_id: row.id,
            pipeline_name: row.pipeline_name,
            pipeline_id: pipeline.and_then(|p| p.id),
            project_path: source.project_path,
            started_at: row.started_at,
            status: row.status,
            node_results,
            current_node: None,
            total_cost_usd: row.cost_usd,
            how: row.how,
        };
        Ok(RunView { state, logs: told.logs, agents: told.agents, questions: Vec::new(), seq: u64::MAX >> 11 })
    }

    /// To call once, when the app starts: runs it left unfinished are recorded as interrupted,
    /// and what they were running is stopped.
    pub async fn recover(&self) -> Result<(), String> {
        let ids = db::mark_interrupted_runs(&self.pool).await?;
        if ids.is_empty() {
            return Ok(());
        }
        log::warn!("{} run(s) were interrupted when the app last stopped", ids.len());
        let mut marks = HashSet::new();
        for id in &ids {
            marks.extend(self.told(id, u64::MAX).await.unfinished.keys().map(|step| crate::process::mark(id, step)));
        }
        let stopped = tokio::task::spawn_blocking(move || crate::process::stop_left_over(&marks)).await.unwrap_or(0);
        if stopped > 0 {
            log::warn!("{} program(s) they had left behind were stopped", stopped);
        }
        Ok(())
    }

    /// Forget the results and the logs of the runs older than this.
    pub async fn clean(&self, days: u32) -> Result<(), String> {
        let before = (chrono::Utc::now() - chrono::Duration::days(days.into())).to_rfc3339();
        let old = db::forget_results(&self.pool, &before).await?;
        for path in old.iter().filter_map(|id| self.journal_of(id)) {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => log::warn!("{}: {}", path.display(), e),
                _ => {}
            }
        }
        // Held, so that no run starts meanwhile.
        let line = self.line.lock().await;
        if line.entries.is_empty() {
            db::compact(&self.pool).await?;
        }
        Ok(())
    }

    /// Room taken by the logs, in bytes.
    pub fn logs_size(&self) -> u64 {
        let files = self.logs.as_deref().and_then(|folder| std::fs::read_dir(folder).ok());
        files.into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
    }
}

async fn picture(project_path: &str) -> Option<Picture> {
    let project = PathBuf::from(project_path);
    tokio::task::spawn_blocking(move || Picture::take(&project)).await.ok().flatten()
}

/// What never runs twice at once.
fn target(project_path: &str, pipeline: &Pipeline) -> (String, String) {
    (project_path.to_string(), pipeline.id.clone().unwrap_or_else(|| pipeline.name.clone()))
}

fn show_run(journal: &Journal, state: &RunState) {
    journal.send("run-update", serde_json::json!(state));
}

async fn finish_run(pool: &SqlitePool, journal: &Journal, active: &ActiveRunHandle, status: String) {
    let mut slot = active.lock().await;
    let Some(mut active) = slot.take() else { return };
    active.state.status = status;
    active.state.current_node = None;
    // The first to fail: a group fails after the step that made it fail.
    let failed = active
        .state
        .node_results
        .values()
        .filter(|r| active.state.status == "failed" && r.status == NodeStatus::Failed)
        .min_by_key(|r| r.finished_at.clone())
        .map(|r| r.node_id.as_str());
    if let Err(e) = db::update_run_status(pool, &active.state.run_id, &active.state.status, failed).await {
        log::error!("{}", e);
    }
    tasks::run_ended(pool, &active.state.how, &active.state.status).await;
    show_run(journal, &active.state);
}

/// The current version of the pipeline that ran. If it no longer exists: as it was.
fn pipeline_to_resume(original: Pipeline, on_screen: Option<Pipeline>, project_path: &str) -> Pipeline {
    let is_same = |p: &Pipeline| match (&p.id, &original.id) {
        (Some(a), Some(b)) => a == b,
        _ => p.name == original.name,
    };
    on_screen
        .filter(is_same)
        .or_else(|| read_project_pipelines(project_path).into_iter().find(is_same))
        .unwrap_or(original)
}

#[derive(Debug, Serialize)]
pub struct RunEstimate {
    pub ai_node_count: usize,
    pub shell_node_count: usize,
    pub other_node_count: usize,
    pub avg_ai_cost: Option<f64>,
    pub estimated_low: Option<f64>,
    pub estimated_high: Option<f64>,
    pub max_cost_usd: Option<f64>,
    /// Steps that could give their test data instead of doing their work.
    pub sample_count: usize,
}

pub async fn estimate_run(pool: &SqlitePool, pipeline: &Pipeline, how: &How, project_path: &str) -> Result<RunEstimate, String> {
    let parents = graph::group_parents(pipeline)?;
    let selection = how.part.as_ref().map(|part| graph::select(pipeline, &parents, part)).transpose()?;
    let top = |node: &PipelineNode| {
        let mut at = &node.id;
        while let Some(parent) = parents.get(at) {
            at = parent;
        }
        at.clone()
    };
    let concerned: Vec<&PipelineNode> = pipeline.nodes.iter().filter(|n| selection.as_ref().is_none_or(|s| s.members.contains(&top(n)))).collect();
    let has_sample = |n: &PipelineNode| {
        let asked = how.part.as_ref().is_some_and(|p| p.step == n.id);
        n.sample.is_some() && !asked && nodes::find(&n.node_type).is_some_and(|k| k.manifest().takes_sample())
    };
    let sample_count = concerned.iter().filter(|n| has_sample(n)).count();
    let works = |n: &&&PipelineNode| !(how.samples && has_sample(n) || selection.as_ref().is_some_and(|s| s.recorded.contains(&top(n))));
    let working: Vec<&PipelineNode> = concerned.iter().filter(works).copied().collect();

    // Build a map of loop-child node IDs to their estimated iteration count
    let mut loop_multipliers: HashMap<String, usize> = HashMap::new(); // child_id -> estimated iterations
    for node in &pipeline.nodes {
        if nodes::find(&node.node_type).is_some_and(|k| k.manifest().repeats) {
            let iterations = node.max_iterations.unwrap_or(10) as usize; // default 10 if unknown
            if let Some(children) = &node.children {
                for cid in children {
                    loop_multipliers.insert(cid.clone(), iterations);
                }
            }
        }
    }

    // Count AI tasks with loop multiplier: children of loop nodes count as N iterations
    let mut effective_ai_count: usize = 0;
    let mut ai_count: usize = 0;
    let mut shell_count: usize = 0;
    for node in &working {
        let Some(kind) = nodes::find(&node.node_type).map(|k| k.manifest()) else { continue };
        if kind.ai {
            ai_count += 1;
            effective_ai_count += loop_multipliers.get(&node.id).copied().unwrap_or(1);
        } else if kind.commands {
            shell_count += 1;
        }
    }
    let other_count = working.len() - ai_count - shell_count;

    let avg = db::get_avg_ai_step_cost(pool, project_path).await?;

    let (low, high) = if let Some(avg_cost) = avg {
        if effective_ai_count > 0 {
            (
                Some(avg_cost * effective_ai_count as f64 * 0.5),
                Some(avg_cost * effective_ai_count as f64 * 1.5),
            )
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Ok(RunEstimate {
        ai_node_count: ai_count,
        shell_node_count: shell_count,
        other_node_count: other_count,
        avg_ai_cost: avg,
        estimated_low: low,
        estimated_high: high,
        max_cost_usd: pipeline.max_cost_usd,
        sample_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use crate::graph::{build_execution_order, find_back_edges, should_execute_edge};
    use crate::nodes::split_items;
    use crate::pipelines::{Pipeline, PipelineEdge, PipelineNode, Position};

    fn make_node(id: &str, name: &str) -> PipelineNode {
        PipelineNode {
            id: id.into(),
            name: name.into(),
            node_type: "shell".into(),
            instructions: format!("echo {}", id),
            agent: None,
            inputs: vec![],
            outputs: vec![],
            retry: None,
            timeout: None,
            children: None,
            pipeline_ref: None,
            requires_tools: vec![],
            model: None,
            cache: false,
            loop_separator: None,
            max_iterations: None,
            loop_timeout: None,
            loop_model: None, config: Default::default(), sample: None,
            position: Position { x: 0.0, y: 0.0 },
        }
    }

    fn make_edge(from: &str, to: &str, condition: Option<&str>) -> PipelineEdge {
        PipelineEdge {
            id: format!("{}->{}", from, to),
            from: from.into(),
            to: to.into(),
            condition: condition.map(|s| s.to_string()),
            output: None,
        }
    }

    // --- parse_cost_from_stderr ---

    #[test]
    fn parse_cost_total_cost_line() {
        let lines = vec![
            "Some output".into(),
            "Total cost: $0.0042".into(),
        ];
        assert_eq!(parse_cost_from_stderr(&lines), Some(0.0042));
    }

    #[test]
    fn parse_cost_no_cost() {
        let lines = vec!["No cost info here".into()];
        assert_eq!(parse_cost_from_stderr(&lines), None);
    }

    #[test]
    fn parse_cost_empty() {
        let lines: Vec<String> = vec![];
        assert_eq!(parse_cost_from_stderr(&lines), None);
    }

    #[test]
    fn parse_cost_json_format() {
        let lines = vec![r#"{"total_cost_usd": 1.23}"#.into()];
        assert_eq!(parse_cost_from_stderr(&lines), Some(1.23));
    }

    #[test]
    fn parse_cost_picks_last_match() {
        let lines = vec![
            "Total cost: $0.01".into(),
            "Total cost: $0.05".into(),
        ];
        // iter().rev() finds the last one first
        assert_eq!(parse_cost_from_stderr(&lines), Some(0.05));
    }

    // --- hash_instructions ---

    #[test]
    fn hash_instructions_deterministic() {
        let h1 = hash_instructions("echo hello");
        let h2 = hash_instructions("echo hello");
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_instructions_different_inputs() {
        let h1 = hash_instructions("echo hello");
        let h2 = hash_instructions("echo world");
        assert_ne!(h1, h2);
    }

    // --- hash_pipeline ---

    #[test]
    fn hash_pipeline_deterministic() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), make_node("b", "B")],
            edges: vec![make_edge("a", "b", None)],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let h1 = hash_pipeline(&p);
        let h2 = hash_pipeline(&p);
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_pipeline_changes_with_instructions() {
        let mut p1 = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A")],
            edges: vec![],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let h1 = hash_pipeline(&p1);
        p1.nodes[0].instructions = "echo changed".into();
        let h2 = hash_pipeline(&p1);
        assert_ne!(h1, h2);
    }

    // --- should_execute_edge ---

    #[test]
    fn edge_without_condition_means_success() {
        assert!(should_execute_edge(&None, &NodeStatus::Success));
        assert!(!should_execute_edge(&None, &NodeStatus::Failed));
        assert!(!should_execute_edge(&None, &NodeStatus::Cancelled));
    }

    #[test]
    fn edge_success_condition() {
        assert!(should_execute_edge(&Some("success".into()), &NodeStatus::Success));
        assert!(!should_execute_edge(&Some("success".into()), &NodeStatus::Failed));
    }

    #[test]
    fn edge_failure_condition() {
        assert!(!should_execute_edge(&Some("failure".into()), &NodeStatus::Success));
        assert!(should_execute_edge(&Some("failure".into()), &NodeStatus::Failed));
    }

    #[test]
    fn edge_always_condition() {
        assert!(should_execute_edge(&Some("always".into()), &NodeStatus::Success));
        assert!(should_execute_edge(&Some("always".into()), &NodeStatus::Failed));
    }

    // --- build_execution_order ---

    #[test]
    fn exec_order_linear_chain() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), make_node("b", "B"), make_node("c", "C")],
            edges: vec![make_edge("a", "b", None), make_edge("b", "c", None)],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert_eq!(order.len(), 3);
        assert_eq!(order[0], vec!["a"]);
        assert_eq!(order[1], vec!["b"]);
        assert_eq!(order[2], vec!["c"]);
        assert!(back_edges.is_empty());
    }

    #[test]
    fn exec_order_parallel_roots() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), make_node("b", "B")],
            edges: vec![],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert_eq!(order.len(), 1);
        assert_eq!(order[0].len(), 2);
        assert!(back_edges.is_empty());
    }

    #[test]
    fn exec_order_diamond() {
        // a -> b, a -> c, b -> d, c -> d
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![
                make_node("a", "A"),
                make_node("b", "B"),
                make_node("c", "C"),
                make_node("d", "D"),
            ],
            edges: vec![
                make_edge("a", "b", None),
                make_edge("a", "c", None),
                make_edge("b", "d", None),
                make_edge("c", "d", None),
            ],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert_eq!(order.len(), 3);
        assert_eq!(order[0], vec!["a"]);
        assert_eq!(order[1].len(), 2); // b and c in parallel
        assert_eq!(order[2], vec!["d"]);
        assert!(back_edges.is_empty());
    }

    #[test]
    fn exec_order_empty_pipeline() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![],
            edges: vec![],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert!(order.is_empty());
        assert!(back_edges.is_empty());
    }

    // --- back edges ---

    #[test]
    fn exec_order_with_back_edge_includes_all_nodes() {
        // Pipeline: a -> b -> c -> a (back edge on failure)
        // Without back-edge handling, Kahn's algorithm would drop b and c.
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), make_node("b", "B"), make_node("c", "C")],
            edges: vec![
                make_edge("a", "b", None),
                make_edge("b", "c", None),
                make_edge("c", "a", Some("failure")), // back edge
            ],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        // All 3 nodes should be in the execution order (back edge excluded from in-degree)
        let all_nodes: HashSet<String> = order.iter().flat_map(|level| level.iter().cloned()).collect();
        assert!(all_nodes.contains("a"), "node 'a' should be in execution order");
        assert!(all_nodes.contains("b"), "node 'b' should be in execution order");
        assert!(all_nodes.contains("c"), "node 'c' should be in execution order");
        assert_eq!(order.len(), 3); // a, then b, then c
        // The c->a edge should be detected as a back edge
        assert!(back_edges.contains(&("c".to_string(), "a".to_string())));
        assert_eq!(back_edges.len(), 1);
    }

    #[test]
    fn exec_order_complex_with_back_edge() {
        // a -> b -> c -> d, d -> b (back edge on failure)
        // Should produce: [a], [b], [c], [d] with d->b as back edge
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![
                make_node("a", "A"),
                make_node("b", "B"),
                make_node("c", "C"),
                make_node("d", "D"),
            ],
            edges: vec![
                make_edge("a", "b", None),
                make_edge("b", "c", None),
                make_edge("c", "d", None),
                make_edge("d", "b", Some("failure")),
            ],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        let all_nodes: HashSet<String> = order.iter().flat_map(|level| level.iter().cloned()).collect();
        assert_eq!(all_nodes.len(), 4);
        assert!(back_edges.contains(&("d".to_string(), "b".to_string())));
        assert_eq!(back_edges.len(), 1);
    }

    #[test]
    fn find_back_edges_no_cycle() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), make_node("b", "B")],
            edges: vec![make_edge("a", "b", None)],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        assert!(find_back_edges(&p).is_empty());
    }

    #[test]
    fn find_back_edges_self_loop() {
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A")],
            edges: vec![make_edge("a", "a", Some("failure"))],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let back = find_back_edges(&p);
        assert_eq!(back.len(), 1);
        assert!(back.contains(&("a".to_string(), "a".to_string())));
    }

    // --- cost parsing (broadened) ---

    #[test]
    fn parse_cost_case_insensitive() {
        let lines = vec!["total cost: $0.0078".into()];
        assert_eq!(parse_cost_from_stderr(&lines), Some(0.0078));
    }

    #[test]
    fn parse_cost_uppercase() {
        let lines = vec!["TOTAL COST: $2.50".into()];
        assert_eq!(parse_cost_from_stderr(&lines), Some(2.50));
    }

    #[test]
    fn parse_cost_without_total_prefix() {
        let lines = vec!["Session cost: $0.15".into()];
        assert_eq!(parse_cost_from_stderr(&lines), Some(0.15));
    }

    #[test]
    fn parse_cost_dollar_on_cost_line() {
        let lines = vec!["API cost was $3.42 for this run".into()];
        assert_eq!(parse_cost_from_stderr(&lines), Some(3.42));
    }

    // --- validate_sub_pipeline_refs ---

    #[test]
    fn validate_sub_pipeline_refs_missing() {
        let mut node = make_node("a", "Sub");
        node.node_type = "sub-pipeline".into();
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![node],
            edges: vec![],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        assert!(nodes::check(&p, "").is_err());
    }

    // --- shared_session deserialization ---

    #[test]
    fn shared_session_is_off_by_default() {
        let json = r#"{
            "name": "test",
            "description": "",
            "version": "1.0",
            "variables": {},
            "nodes": [],
            "edges": []
        }"#;
        let p: Pipeline = serde_json::from_str(json).unwrap();
        assert!(!p.shared_session);
    }

    #[test]
    fn shared_session_can_be_enabled() {
        let json = r#"{
            "name": "test",
            "description": "",
            "version": "1.0",
            "variables": {},
            "nodes": [],
            "edges": [],
            "shared_session": true
        }"#;
        let p: Pipeline = serde_json::from_str(json).unwrap();
        assert!(p.shared_session);
    }

    // --- loop node: execution order ---

    #[test]
    fn exec_order_loop_with_children() {
        let mut loop_node = make_node("loop1", "Loop");
        loop_node.node_type = "loop".into();
        loop_node.children = Some(vec!["c1".into(), "c2".into()]);
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![
                make_node("a", "A"),
                loop_node,
                make_node("c1", "Child 1"),
                make_node("c2", "Child 2"),
                make_node("b", "B"),
            ],
            edges: vec![make_edge("a", "loop1", None), make_edge("loop1", "b", None)],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert!(back_edges.is_empty());
        // The loop runs its children itself: they have no place of their own.
        assert_eq!(order, [["a"], ["loop1"], ["b"]]);
    }

    #[test]
    fn exec_order_loop_no_children() {
        let mut loop_node = make_node("loop1", "Loop");
        loop_node.node_type = "loop".into();
        // No children set
        let p = Pipeline {
            returns: Default::default(),
            id: None,
            format: 1,
            name: "test".into(),
            description: "".into(),
            version: "1.0".into(),
            variables: HashMap::new(),
            nodes: vec![make_node("a", "A"), loop_node, make_node("b", "B")],
            edges: vec![make_edge("a", "loop1", None), make_edge("loop1", "b", None)],
            shared_session: true,
            default_model: None,
            max_cost_usd: None,
        };
        let (order, back_edges) = build_execution_order(&p);
        assert!(back_edges.is_empty());
        let all_nodes: HashSet<String> = order.iter().flat_map(|level| level.iter().cloned()).collect();
        assert_eq!(all_nodes.len(), 3);
    }

    // --- split_items ---

    #[test]
    fn loop_variable_substitution() {
        let items = split_items("a\nb\nc", None);
        assert_eq!(items, vec!["a", "b", "c"]);
    }

    #[test]
    fn loop_separator_comma() {
        // Named separator from frontend dropdown
        let items = split_items("x,y,z", Some("comma"));
        assert_eq!(items, vec!["x", "y", "z"]);
        // Literal comma also works (backward compat)
        let items = split_items("x,y,z", Some(","));
        assert_eq!(items, vec!["x", "y", "z"]);
    }

    #[test]
    fn loop_empty_items() {
        let items = split_items("", None);
        assert!(items.is_empty());

        let items = split_items("   \n  \n  ", None);
        assert!(items.is_empty());
    }

    #[test]
    fn loop_items_trim_whitespace() {
        let items = split_items(" a \n b \n ", None);
        assert_eq!(items, vec!["a", "b"]);
    }

    // --- resolve_separator safety ---

    #[test]
    fn loop_resolve_named_separators() {
        // All named separators from frontend dropdown
        let items = split_items("a\nb\nc", Some("newline"));
        assert_eq!(items, vec!["a", "b", "c"]);
        let items = split_items("a,b,c", Some("comma"));
        assert_eq!(items, vec!["a", "b", "c"]);
        let items = split_items("a b c", Some("space"));
        assert_eq!(items, vec!["a", "b", "c"]);
        let items = split_items("a\tb\tc", Some("tab"));
        assert_eq!(items, vec!["a", "b", "c"]);
    }

    #[test]
    fn loop_empty_separator_defaults_to_newline() {
        // Empty separator string must not cause split-on-every-byte
        let items = split_items("a\nb\nc", Some(""));
        assert_eq!(items, vec!["a", "b", "c"]);
    }

    #[test]
    fn loop_custom_separator_passthrough() {
        // Custom literal separator (e.g., "||")
        let items = split_items("a||b||c", Some("||"));
        assert_eq!(items, vec!["a", "b", "c"]);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "engine_tests.rs"]
mod engine_tests;
