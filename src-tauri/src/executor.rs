//! Commands of the interface: start, resume, stop and look at runs. See `runner` for the engine.

use crate::pipeline_engine::{read_project_pipelines, Pipeline, PipelineNode};
use crate::runner::{self, PriorStep, Run};
use crate::{db, graph, project_manager as projects, secrets};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;

/// Tests drive the engine without a window, through Tauri's mock runtime.
#[cfg(not(test))]
pub type AppHandle = tauri::AppHandle;
#[cfg(test)]
pub type AppHandle = tauri::AppHandle<tauri::test::MockRuntime>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum NodeStatus {
    Pending,
    Running,
    Success,
    Failed,
    Skipped,
    Cancelled,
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunState {
    pub run_id: String,
    pub pipeline_name: String,
    pub status: String,
    pub node_results: HashMap<String, NodeResult>,
    pub current_node: Option<String>,
    pub total_cost_usd: f64,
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

pub struct ActiveRun {
    pub state: RunState,
    /// Questions waiting for an answer, by request id.
    pub approvals: HashMap<String, tokio::sync::oneshot::Sender<bool>>,
    pub cancel_tx: tokio::sync::watch::Sender<bool>,
}

pub type ActiveRunHandle = Arc<Mutex<Option<ActiveRun>>>;

pub struct ExecutorState {
    pub active_run: ActiveRunHandle,
}

impl Default for ExecutorState {
    fn default() -> Self {
        Self {
            active_run: Arc::new(Mutex::new(None)),
        }
    }
}

impl ExecutorState {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Debug, Deserialize)]
struct McpConfig {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: HashMap<String, serde_json::Value>,
}

fn read_available_mcp_tools(project_path: &str) -> HashSet<String> {
    let mut tools = HashSet::new();

    // Read global ~/.claude/mcp.json
    if let Ok(home) = std::env::var("HOME") {
        let global_path = std::path::Path::new(&home).join(".claude").join("mcp.json");
        if let Ok(content) = std::fs::read_to_string(&global_path) {
            if let Ok(config) = serde_json::from_str::<McpConfig>(&content) {
                tools.extend(config.mcp_servers.keys().cloned());
            }
        }
    }

    // Read project-level .mcp.json
    let project_mcp = std::path::Path::new(project_path).join(".mcp.json");
    if let Ok(content) = std::fs::read_to_string(&project_mcp) {
        if let Ok(config) = serde_json::from_str::<McpConfig>(&content) {
            tools.extend(config.mcp_servers.keys().cloned());
        }
    }

    tools
}

fn validate_sub_pipeline_refs(pipeline: &Pipeline) -> Result<(), String> {
    let mut errors: Vec<String> = Vec::new();
    for node in &pipeline.nodes {
        if node.node_type == "sub-pipeline" {
            match &node.pipeline_ref {
                None => {
                    errors.push(format!(
                        "  Node \"{}\": no pipeline selected",
                        node.name
                    ));
                }
                Some(r) if r.is_empty() => {
                    errors.push(format!(
                        "  Node \"{}\": no pipeline selected",
                        node.name
                    ));
                }
                _ => {}
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Unconfigured sub-pipeline nodes:\n{}",
            errors.join("\n")
        ))
    }
}

fn validate_required_tools(pipeline: &Pipeline, project_path: &str) -> Result<(), String> {
    // Collect all requires_tools from ai-task nodes only
    let requirements: Vec<(&str, &str)> = pipeline
        .nodes
        .iter()
        .filter(|n| n.node_type == "ai-task" && !n.requires_tools.is_empty())
        .flat_map(|n| {
            n.requires_tools
                .iter()
                .map(move |t| (n.name.as_str(), t.as_str()))
        })
        .collect();

    // Short-circuit if no requirements exist (no file reads)
    if requirements.is_empty() {
        return Ok(());
    }

    let available = read_available_mcp_tools(project_path);

    let mut missing: Vec<String> = Vec::new();
    for (node_name, tool) in &requirements {
        if !available.contains(*tool) {
            missing.push(format!("  Node \"{}\": missing [{}]", node_name, tool));
        }
    }

    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Missing MCP tools detected. Pipeline cannot run until these are configured:\n{}",
            missing.join("\n")
        ))
    }
}

fn emit_run_update(app: &AppHandle, state: &RunState) {
    let _ = app.emit("run-update", state.clone());
}

pub fn emit_run_delta(app: &AppHandle, delta: RunStateDelta) {
    let _ = app.emit("run-update-delta", delta);
}

pub fn emit_node_log(app: &AppHandle, run_id: &str, node_id: &str, line: &str) {
    let _ = app.emit(
        "node-log",
        serde_json::json!({ "run_id": run_id, "node_id": node_id, "line": line }),
    );
}

pub fn emit_node_log_batch(app: &AppHandle, run_id: &str, node_id: &str, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    let _ = app.emit(
        "node-log-batch",
        serde_json::json!({ "run_id": run_id, "node_id": node_id, "lines": lines }),
    );
}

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

/// Occupies the only run slot, then runs in the background.
#[allow(clippy::too_many_arguments)]
async fn launch(
    app: AppHandle,
    pipeline: Pipeline,
    inputs: HashMap<String, String>,
    cli_path: String,
    project_path: String,
    prior: HashMap<String, PriorStep>,
    resumed_from: Option<String>,
) -> Result<String, String> {
    projects::check_trusted(&project_path)?;
    validate_sub_pipeline_refs(&pipeline)?;
    validate_required_tools(&pipeline, &project_path)?;
    graph::group_parents(&pipeline)?;

    let pool = database(&app)?;
    let active_run = app.state::<Mutex<ExecutorState>>().lock().await.active_run.clone();
    let run_id = format!("run-{}", chrono::Utc::now().timestamp_millis());
    let (cancel_tx, cancel) = tokio::sync::watch::channel(false);
    let state = RunState {
        run_id: run_id.clone(),
        pipeline_name: pipeline.name.clone(),
        status: "running".into(),
        node_results: HashMap::new(),
        current_node: None,
        total_cost_usd: 0.0,
    };
    {
        let mut slot = active_run.lock().await;
        if slot.is_some() {
            return Err("A run is already in progress".into());
        }
        *slot = Some(ActiveRun { state: state.clone(), approvals: HashMap::new(), cancel_tx });
    }

    let recorded = db::insert_run(
        &pool,
        &db::NewRun {
            id: &run_id,
            pipeline_name: &pipeline.name,
            inputs: serde_json::to_string(&inputs).ok(),
            resumed_from: resumed_from.as_deref(),
            pipeline_hash: &hash_pipeline(&pipeline),
            pipeline_json: serde_json::to_string(&pipeline).ok(),
            project_path: &project_path,
        },
    )
    .await;
    if let Err(e) = recorded {
        *active_run.lock().await = None;
        return Err(e);
    }
    emit_run_update(&app, &state);

    let mut run = Run {
        app,
        pool,
        id: run_id.clone(),
        cli_path: if cli_path.is_empty() { "claude".into() } else { cli_path },
        project_path,
        active: active_run,
        cancel,
        prior,
        secrets: Default::default(),
        confirmed: Default::default(),
    };
    tokio::spawn(async move {
        // The system may ask to unlock the keychain: only when it is needed.
        let uses_secrets = |n: &PipelineNode| n.node_type == "sub-pipeline" || !secrets::used_in(&n.instructions).is_empty();
        if pipeline.nodes.iter().any(uses_secrets) {
            let loading = secrets::Secrets::load(run.project_path.clone());
            tokio::select! {
                secrets = loading => run.secrets = secrets,
                _ = crate::process::cancelled(&run.cancel) => {}
            }
        }
        let run = Arc::new(run);
        // In its own task: whatever happens inside, the slot below is freed.
        let status = tokio::spawn(runner::run_pipeline(run.clone(), pipeline, inputs)).await;
        let status = status.unwrap_or_else(|e| {
            log::error!("Run {} crashed: {}", run.id, e);
            "failed".into()
        });
        finish_run(&run, status).await;
    });
    Ok(run_id)
}

async fn finish_run(run: &Run, status: String) {
    let mut slot = run.active.lock().await;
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
    if let Err(e) = db::update_run_status(&run.pool, &run.id, &active.state.status, failed).await {
        log::error!("{}", e);
    }
    db::invalidate_usage_stats_cache();
    emit_run_update(&run.app, &active.state);
}

/// The app is quitting: start nothing more, and record that the run did not end by itself.
pub async fn interrupt(app: &AppHandle) {
    let active_run = app.state::<Mutex<ExecutorState>>().lock().await.active_run.clone();
    let mut slot = active_run.lock().await;
    if let Some(run) = slot.as_mut() {
        run.state.status = "interrupted".into();
        run.cancel_tx.send_replace(true);
    }
}

fn database(app: &AppHandle) -> Result<SqlitePool, String> {
    app.try_state::<SqlitePool>()
        .map(|s| s.inner().clone())
        .ok_or_else(|| "Database not available".to_string())
}

#[tauri::command]
pub async fn start_run(
    app: AppHandle,
    pipeline: Pipeline,
    inputs: HashMap<String, String>,
    claude_cli_path: String,
    project_path: String,
) -> Result<String, String> {
    launch(app, pipeline, inputs, claude_cli_path, project_path, HashMap::new(), None).await
}

/// Start again a run that did not succeed, without repeating what did.
///
/// `on_screen` is the pipeline being edited. It is used if it is the one that ran, so that
/// a correction applies even before it is saved.
#[tauri::command]
pub async fn resume_run(
    app: AppHandle,
    original_run_id: String,
    on_screen: Option<Pipeline>,
    claude_cli_path: String,
    project_path: String,
) -> Result<String, String> {
    let pool = database(&app)?;
    let source = db::get_run_source(&pool, &original_run_id).await?.ok_or("Run not found")?;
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
    let prior = runner::prior_steps(db::get_run_steps(&pool, &original_run_id).await?);
    launch(app, pipeline, inputs, claude_cli_path, project_path, prior, Some(original_run_id)).await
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

#[tauri::command]
pub async fn cancel_run(app: AppHandle) -> Result<(), String> {
    let es = app.state::<tokio::sync::Mutex<ExecutorState>>();
    let es_guard = es.lock().await;
    let mut guard = es_guard.active_run.lock().await;
    if let Some(run) = guard.as_mut() {
        run.cancel_tx.send_replace(true);
        Ok(())
    } else {
        Err("No active run".into())
    }
}

#[tauri::command]
pub async fn respond_to_approval(
    app: AppHandle,
    run_id: String,
    request_id: String,
    approved: bool,
) -> Result<(), String> {
    let active_run = app.state::<Mutex<ExecutorState>>().lock().await.active_run.clone();
    let mut slot = active_run.lock().await;
    let run = slot.as_mut().filter(|run| run.state.run_id == run_id).ok_or("This run is over")?;
    let answer = run.approvals.remove(&request_id).ok_or("This approval is no longer waiting")?;
    answer.send(approved).map_err(|_| "This approval is no longer waiting".to_string())
}

#[tauri::command]
pub async fn get_run_state(app: AppHandle) -> Result<Option<RunState>, String> {
    let es = app.state::<tokio::sync::Mutex<ExecutorState>>();
    let es_guard = es.lock().await;
    let guard: tokio::sync::MutexGuard<'_, Option<ActiveRun>> =
        es_guard.active_run.lock().await;
    Ok(guard.as_ref().map(|r| r.state.clone()))
}

#[tauri::command]
pub async fn list_run_history(
    app: AppHandle,
    limit: Option<u32>,
) -> Result<Vec<db::RunRow>, String> {
    let pool = database(&app)?;
    db::list_runs(&pool, limit.unwrap_or(50)).await
}

#[tauri::command]
pub async fn get_run_details(
    app: AppHandle,
    run_id: String,
) -> Result<(db::RunRow, Vec<db::RunStepRow>), String> {
    let pool = database(&app)?;
    let run = db::get_run(&pool, &run_id)
        .await?
        .ok_or_else(|| "Run not found".to_string())?;
    let steps = db::get_run_steps(&pool, &run_id).await?;
    Ok((run, steps))
}

#[tauri::command]
pub async fn get_cost_summary(app: AppHandle) -> Result<db::CostSummary, String> {
    let pool = database(&app)?;
    db::get_cost_summary(&pool).await
}

#[tauri::command]
pub async fn get_usage_stats(app: AppHandle) -> Result<db::UsageStats, String> {
    let pool = database(&app)?;
    db::get_usage_stats(&pool).await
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
}

#[tauri::command]
pub async fn estimate_run(
    app: AppHandle,
    pipeline: Pipeline,
) -> Result<RunEstimate, String> {
    let pool = database(&app)?;

    // Build a map of loop-child node IDs to their estimated iteration count
    let mut loop_multipliers: HashMap<String, usize> = HashMap::new(); // child_id -> estimated iterations
    for node in &pipeline.nodes {
        if node.node_type == "loop" {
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
    for node in &pipeline.nodes {
        match node.node_type.as_str() {
            "ai-task" => {
                ai_count += 1;
                let multiplier = loop_multipliers.get(&node.id).copied().unwrap_or(1);
                effective_ai_count += multiplier;
            }
            "shell" | "git" => {
                shell_count += 1;
            }
            _ => {}
        }
    }
    let other_count = pipeline.nodes.len() - ai_count - shell_count;

    let avg = db::get_avg_ai_step_cost(&pool).await?;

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
    })
}

#[tauri::command]
pub async fn get_avg_ai_cost(app: AppHandle) -> Result<Option<f64>, String> {
    let pool = database(&app)?;
    db::get_avg_ai_step_cost(&pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{build_execution_order, find_back_edges, should_execute_edge};
    use crate::runner::split_items;
    use crate::pipeline_engine::{Pipeline, PipelineEdge, PipelineNode, Position};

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
            loop_model: None,
            position: Position { x: 0.0, y: 0.0 },
        }
    }

    fn make_edge(from: &str, to: &str, condition: Option<&str>) -> PipelineEdge {
        PipelineEdge {
            id: format!("{}->{}", from, to),
            from: from.into(),
            to: to.into(),
            condition: condition.map(|s| s.to_string()),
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
    fn validate_sub_pipeline_refs_ok() {
        let mut node = make_node("a", "Sub");
        node.node_type = "sub-pipeline".into();
        node.pipeline_ref = Some("other-pipeline".into());
        let p = Pipeline {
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
        assert!(validate_sub_pipeline_refs(&p).is_ok());
    }

    #[test]
    fn validate_sub_pipeline_refs_missing() {
        let mut node = make_node("a", "Sub");
        node.node_type = "sub-pipeline".into();
        let p = Pipeline {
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
        assert!(validate_sub_pipeline_refs(&p).is_err());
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
