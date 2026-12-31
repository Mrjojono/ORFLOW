use crate::executor::NodeStatus;
use crate::shell::{self, Place, Reference};
use crate::{files, process, project_manager as projects, text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::process::Command;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RetryPolicy {
    #[serde(default, alias = "max_attempts", alias = "retries", alias = "max_retries")]
    pub max: u32,
    #[serde(default, alias = "delay_seconds", alias = "delay_sec", alias = "delay_ms")]
    pub delay: u32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PipelineNode {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_tools: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub cache: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_separator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_model: Option<String>,
    pub position: Position,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PipelineEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Pipeline {
    /// Stable identity: survives renames. Older files get one on their next save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Rules the file was written with, see `FORMAT`. Absent from older files.
    #[serde(default)]
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, serialize_with = "sorted")]
    pub variables: HashMap<String, String>,
    pub nodes: Vec<PipelineNode>,
    pub edges: Vec<PipelineEdge>,
    /// Consecutive AI steps continue the same Claude conversation.
    #[serde(default)]
    pub shared_session: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
}

/// Same content, same bytes: no noise in git, and files can be compared.
fn sorted<S: serde::Serializer>(map: &HashMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
    map.iter().collect::<BTreeMap<_, _>>().serialize(s)
}

fn default_version() -> String {
    "1.0.0".to_string()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PipelineInfo {
    pub name: String,
    pub path: String,
    pub description: String,
    pub node_count: usize,
}

#[derive(Debug, Serialize)]
pub struct SavedPipeline {
    pub path: String,
    pub pipeline: Pipeline,
}

/// 1: a link without a condition means "on success". It used to mean "always".
/// 2: scripts read their data from the environment. It used to be pasted in their text.
const FORMAT: u32 = 2;
const FILE_SUFFIX: &str = ".pipeline.json";
/// File systems stop at 255 bytes; leave room for prefixes and suffixes.
const MAX_STEM_BYTES: usize = 120;

fn pipelines_dir(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".claude").join("pipelines")
}

fn agents_dir(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".claude").join("agents")
}

/// `deploy` for `…/deploy.pipeline.json`.
fn stem(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(FILE_SUFFIX)
}

/// Every pipeline file of the project. An unreadable one is skipped, not fatal.
fn pipeline_files(project_path: &str) -> Result<Vec<(PathBuf, serde_json::Value)>, String> {
    let dir = pipelines_dir(project_path);
    if !dir.exists() {
        return Ok(vec![]);
    }
    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed to read pipelines dir: {}", e))?;
    let mut files = Vec::new();
    for path in entries.flatten().map(|e| e.path()).filter(|p| stem(p).is_some()) {
        let parsed = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|c| serde_json::from_str(&c).map_err(|e| e.to_string()));
        match parsed {
            Ok(value) => files.push((path, value)),
            Err(e) => log::warn!("Skipped unreadable pipeline {}: {}", path.display(), e),
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Every readable pipeline of the project.
pub fn read_project_pipelines(project_path: &str) -> Vec<Pipeline> {
    let files = pipeline_files(project_path).unwrap_or_default();
    files.into_iter().filter_map(|(_, value)| serde_json::from_value(value).ok()).collect()
}

/// First file for this name that no other pipeline uses, whatever the letter case.
fn free_path(project_path: &str, name: &str) -> PathBuf {
    let dir = pipelines_dir(project_path);
    let taken: Vec<String> = fs::read_dir(&dir)
        .map(|entries| {
            entries.flatten().filter_map(|e| stem(&e.path()).map(str::to_lowercase)).collect()
        })
        .unwrap_or_default();
    let base = sanitize_name(name);
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = format!("{}-{}", base, n);
        n += 1;
    }
    dir.join(format!("{}{}", candidate, FILE_SUFFIX))
}

/// Guards against writing one project's pipeline into another.
fn check_in_project(project_path: &str, path: &Path) -> Result<(), String> {
    if path.parent() == Some(pipelines_dir(project_path).as_path()) && stem(path).is_some() {
        Ok(())
    } else {
        Err(format!("{} is not a pipeline of this project", path.display()))
    }
}

#[tauri::command]
pub fn list_pipelines(project_path: String) -> Result<Vec<PipelineInfo>, String> {
    projects::check(&project_path)?;
    let mut pipelines: Vec<PipelineInfo> = pipeline_files(&project_path)?
        .into_iter()
        .map(|(path, val)| PipelineInfo {
            name: val["name"].as_str().unwrap_or("").to_string(),
            path: path.to_string_lossy().to_string(),
            description: val["description"].as_str().unwrap_or("").to_string(),
            node_count: val["nodes"].as_array().map_or(0, |a| a.len()),
        })
        .collect();
    pipelines.sort_by_key(|p| p.name.to_lowercase());
    Ok(pipelines)
}

#[tauri::command]
pub fn read_pipeline(path: String) -> Result<Pipeline, String> {
    projects::check_file(Path::new(&path), "pipelines", FILE_SUFFIX)?;
    let content =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read pipeline: {}", e))?;
    serde_json::from_str(&content).map_err(|e| {
        let hint = files::backup_path(Path::new(&path))
            .filter(|b| b.exists())
            .map(|b| format!(". The previous version is in {}", b.display()))
            .unwrap_or_default();
        format!("Failed to parse pipeline: {}{}", e, hint)
    })
}

/// Save a pipeline and return it as written, with the file it now lives in.
///
/// `path` is the file it was opened from. Without one the pipeline is new: it gets
/// its own identity, and a numbered name if that name is already used.
#[tauri::command]
pub fn save_pipeline(
    project_path: String,
    mut pipeline: Pipeline,
    path: Option<String>,
) -> Result<SavedPipeline, String> {
    if pipeline.name.trim().is_empty() {
        return Err("The pipeline needs a name".to_string());
    }
    let dir = pipelines_dir(&project_path);
    projects::inside(&project_path, &dir)?;
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create pipelines dir: {}", e))?;

    let current = path.map(PathBuf::from);
    if let Some(current) = &current {
        check_in_project(&project_path, current)?;
    }
    let existing = pipeline_files(&project_path)?;
    let taken = |name: &str| {
        existing.iter().any(|(p, v)| Some(p) != current.as_ref() && v["name"].as_str() == Some(name))
    };

    let target = match &current {
        None => {
            let base = pipeline.name.clone();
            let mut n = 2;
            while taken(&pipeline.name) {
                pipeline.name = format!("{} ({})", base, n);
                n += 1;
            }
            pipeline.id = None;
            free_path(&project_path, &pipeline.name)
        }
        Some(current) => {
            let old_name =
                existing.iter().find(|(p, _)| p == current).and_then(|(_, v)| v["name"].as_str());
            if old_name.map_or(true, |old| old == pipeline.name) {
                current.clone()
            } else if taken(&pipeline.name) {
                return Err(format!("Another pipeline is already named '{}'", pipeline.name));
            } else if stem(current).map(str::to_lowercase)
                == Some(sanitize_name(&pipeline.name).to_lowercase())
            {
                current.clone()
            } else {
                free_path(&project_path, &pipeline.name)
            }
        }
    };
    let agents = agents_dir(&project_path);
    let md_path = agents.join(format!("_pipeline--{}.md", stem(&target).unwrap_or_default()));
    for written in [Some(&target), Some(&md_path), files::backup_path(&target).as_ref()].into_iter().flatten() {
        projects::inside(&project_path, written)?;
    }
    pipeline.format = FORMAT;
    pipeline.id.get_or_insert_with(|| uuid::Uuid::new_v4().to_string());

    let json = serde_json::to_string_pretty(&pipeline)
        .map_err(|e| format!("Failed to serialize pipeline: {}", e))?;
    if let Some(current) = &current {
        files::backup(current).map_err(|e| format!("Failed to back up pipeline: {}", e))?;
    }
    files::write_atomic(&target, &json)
        .map_err(|e| format!("Failed to write pipeline file: {}", e))?;

    // The new file is safely written: the old name can go.
    if let Some(current) = current.filter(|c| *c != target) {
        fs::remove_file(&current)
            .map_err(|e| format!("Saved as {}, but the old file remains: {}", target.display(), e))?;
        remove_agent_markdown(&project_path, &current);
    }

    fs::create_dir_all(&agents).ok();
    migrate_legacy_agent_md(&agents, stem(&target).unwrap_or_default());
    if let Err(e) = files::write_atomic(&md_path, generate_agent_markdown(&pipeline)) {
        log::warn!("Failed to write {}: {}", md_path.display(), e);
    }

    Ok(SavedPipeline { path: target.to_string_lossy().to_string(), pipeline })
}

/// Delete a pipeline. Its last version stays in the backup folder.
#[tauri::command]
pub fn delete_pipeline(project_path: String, path: String) -> Result<(), String> {
    let file = Path::new(&path);
    check_in_project(&project_path, file)?;
    projects::check_file(file, "pipelines", FILE_SUFFIX)?;
    if let Some(copy) = files::backup_path(file) {
        projects::inside(&project_path, &copy)?;
    }
    files::backup(file).map_err(|e| format!("Failed to back up pipeline: {}", e))?;
    fs::remove_file(file).map_err(|e| format!("Failed to delete pipeline: {}", e))?;
    remove_agent_markdown(&project_path, file);
    Ok(())
}

/// Remove the agent file generated for this pipeline file.
fn remove_agent_markdown(project_path: &str, pipeline_file: &Path) {
    if let Some(name) = stem(pipeline_file) {
        let agents = agents_dir(project_path);
        fs::remove_file(agents.join(format!("_pipeline--{}.md", name))).ok();
        migrate_legacy_agent_md(&agents, name);
    }
}

/// If a legacy `{safe_name}.md` exists in the agents dir and contains the
/// auto-generation marker, delete it so it can be replaced by the prefixed version.
/// User-created agents with the same name are left untouched.
fn migrate_legacy_agent_md(agents_dir: &Path, safe_name: &str) {
    let legacy_path = agents_dir.join(format!("{}.md", safe_name));
    if legacy_path.exists() {
        if let Ok(content) = fs::read_to_string(&legacy_path) {
            if content.contains("auto-generated by AgentFlow") {
                fs::remove_file(&legacy_path).ok();
            }
        }
    }
}

/// File holding the pipeline with this name. Two names can share a sanitized form,
/// so the name inside the file decides.
fn find_by_name(project_path: &str, name: &str) -> Option<PathBuf> {
    let files = pipeline_files(project_path).ok()?;
    files.into_iter().find(|(_, v)| v["name"].as_str() == Some(name)).map(|(p, _)| p)
}

/// Load a pipeline by name from a project path.
pub fn load_pipeline_by_name(project_path: &str, name: &str) -> Result<Pipeline, String> {
    // Older references may hold the file name instead of the pipeline name.
    let path = find_by_name(project_path, name).unwrap_or_else(|| {
        pipelines_dir(project_path).join(format!("{}{}", sanitize_name(name), FILE_SUFFIX))
    });
    let content = fs::read_to_string(&path)
        .map_err(|_| format!("Pipeline '{}' not found at {}", name, path.display()))?;
    serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse pipeline '{}': {}", name, e))
}

/// Base name shared by a pipeline's file and its generated agent.
pub fn safe_name_of(project_path: &str, name: &str) -> String {
    find_by_name(project_path, name)
        .and_then(|p| stem(&p).map(str::to_string))
        .unwrap_or_else(|| sanitize_name(name))
}

/// File-safe version of a name. Accents are kept.
fn sanitize_name(name: &str) -> String {
    let mut safe = String::new();
    for c in name.trim().chars() {
        let c = if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' };
        if safe.len() + c.len_utf8() > MAX_STEM_BYTES {
            break;
        }
        safe.push(c);
    }
    if safe.chars().any(char::is_alphanumeric) {
        safe
    } else {
        "pipeline".to_string()
    }
}

const PIPELINE_SCHEMA_PROMPT: &str = r#"You are a pipeline generator. Given a user description, produce a JSON pipeline object. Respond with ONLY valid JSON — no markdown fences, no explanation, no extra text.

The JSON must match this exact schema:

{
  "name": "string — short pipeline name",
  "description": "string — one-line description",
  "version": "1.0.0",
  "variables": { "key": "default_value" },
  "default_model": null,
  "max_cost_usd": null,
  "nodes": [
    {
      "id": "node-1",
      "name": "string — human-readable step name",
      "type": "ai-task | shell | git | parallel | approval-gate | sub-pipeline",
      "instructions": "string — what this node should do (shell command for shell/git, prompt for ai-task)",
      "agent": null,
      "inputs": [],
      "outputs": [],
      "retry": null,
      "timeout": null,
      "children": null,
      "pipeline_ref": null,
      "requires_tools": [],
      "model": null,
      "cache": false,
      "position": { "x": 300, "y": 100 }
    }
  ],
  "edges": [
    {
      "id": "edge-1",
      "from": "node-1",
      "to": "node-2",
      "condition": "success | failure | always | null"
    }
  ]
}

Field details:
- "retry": null OR {"max": 3, "delay": 5} — max is max retry attempts (integer), delay is seconds between retries (integer). Use EXACTLY these field names (not "retries", not "delay_seconds", not "max_attempts").
- "timeout": null OR integer (seconds) — max time before the node is killed.
- "children": null OR ["node-2", "node-3"] — only used for "parallel" type nodes, lists IDs of child nodes.
- "pipeline_ref": null OR "pipeline-name" — only used for "sub-pipeline" type nodes.
- "agent": null OR "agent-name" — only used for "ai-task" nodes, specifies a custom Claude agent.
- "requires_tools": [] — MCP tools required by ai-task nodes.
- "model": null OR "claude-sonnet-4-6" | "claude-opus-4-6" | "claude-haiku-4-5-20251001" — per-node model override for ai-task nodes.
- "cache": false — when true, reuse cached output if instructions haven't changed (ai-task only).
- "default_model": null OR model string — pipeline-level default model for all AI nodes.
- "max_cost_usd": null OR number — budget limit; pipeline stops if total cost exceeds this.

Node types:
- "shell": Run a shell command. Put the command in "instructions".
- "ai-task": Ask Claude to perform a task. Put the prompt in "instructions".
- "git": Run a git command. Put the command in "instructions" (e.g., "git add . && git commit -m 'message'").
- "parallel": A group node whose "children" array lists node IDs that run concurrently.
- "approval-gate": Pauses for human approval before continuing.
- "sub-pipeline": Calls another pipeline by name via "pipeline_ref".

Rules:
- Node IDs: "node-1", "node-2", etc.
- Edge IDs: "edge-1", "edge-2", etc.
- Lay out nodes top-to-bottom: first node at {x: 300, y: 100}, increment y by 150 for each subsequent node.
- Connect sequential nodes with edges. Without a "condition" the target only runs on success; use "failure" for recovery steps and "always" for cleanup.
- For parallel tasks, create a "parallel" node with children, then connect the parallel node to the next step.
- Keep the pipeline practical and minimal — don't over-engineer.
- In shell and git steps, variables and results are given by the environment: always quote them ("$name", "{output.node-1}"). To run a variable that holds a whole command, write: eval "$name".
- Use "shell" type for running commands, linters, tests, builds, deployments.
- Use "ai-task" type when the step requires Claude to think, analyze, or generate content.
- The "variables" object should include any values the user might want to customize (e.g., branch names, environment names).

User's description:
"#;

#[tauri::command]
pub async fn generate_pipeline(
    prompt: String,
    cli_path: String,
    project_path: String,
) -> Result<Pipeline, String> {
    if prompt.trim().is_empty() {
        return Err("Prompt cannot be empty".to_string());
    }
    // Claude reads the settings of the folder it works in, hooks included.
    projects::check_trusted(&project_path)?;

    let full_prompt = format!("{}{}\"\n\nRespond with ONLY the JSON object.", PIPELINE_SCHEMA_PROMPT, prompt);

    let mut command = Command::new(&cli_path);
    command.arg("--print").args(projects::policy(&project_path)?.claude_args()).current_dir(&project_path);
    let messages = Arc::new(Mutex::new(Vec::new()));
    let heard = messages.clone();
    let log = move |lines: Vec<String>| heard.lock().unwrap_or_else(|e| e.into_inner()).extend(lines);
    let (_keep, never) = tokio::sync::watch::channel(false);
    let limit = Some(std::time::Duration::from_secs(120));
    let outcome = process::run(command, Some(full_prompt), false, limit, &never, log).await;
    if outcome.status != NodeStatus::Success {
        let messages = messages.lock().unwrap_or_else(|e| e.into_inner()).join("\n");
        let end = text::tail(&messages, 1000);
        log::error!("Claude CLI generation error: {}", end);
        return Err(format!("Claude CLI failed: {}", end));
    }
    let stdout = outcome.output.trim();

    // Try parsing directly first
    let pipeline: Pipeline = serde_json::from_str(stdout).or_else(|_| {
        // Fallback: extract JSON from markdown fences
        extract_json_from_fences(stdout)
            .ok_or_else(|| "No JSON block found".to_string())
            .and_then(|json| {
                serde_json::from_str(&json)
                    .map_err(|e| format!("Failed to parse extracted JSON: {}", e))
            })
    }).map_err(|e| format!("Failed to parse Claude's response as a pipeline: {}. Raw output starts with: {}", e, text::head(stdout, 200)))?;

    // Validate edge references
    let node_ids: Vec<&str> = pipeline.nodes.iter().map(|n| n.id.as_str()).collect();
    for edge in &pipeline.edges {
        if !node_ids.contains(&edge.from.as_str()) {
            return Err(format!("Edge '{}' references non-existent source node '{}'", edge.id, edge.from));
        }
        if !node_ids.contains(&edge.to.as_str()) {
            return Err(format!("Edge '{}' references non-existent target node '{}'", edge.id, edge.to));
        }
    }

    // If name is empty, generate from prompt
    let mut pipeline = pipeline;
    pipeline.format = FORMAT;
    if pipeline.name.is_empty() {
        let name: String = prompt
            .chars()
            .take(30)
            .collect::<String>()
            .trim()
            .to_string();
        pipeline.name = if name.is_empty() {
            "Generated Pipeline".to_string()
        } else {
            name
        };
    }

    Ok(pipeline)
}

#[derive(Debug, Serialize)]
pub struct Modernized {
    pipeline: Pipeline,
    /// Steps that were rewritten.
    converted: Vec<String>,
    /// Steps whose meaning may have changed, without a sure way to rewrite them.
    to_check: Vec<String>,
}

/// Names between `start` and `}`: every `x` of `{output.x}`.
fn names_after<'a>(text: &'a str, start: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    text.match_indices(start).filter_map(move |(i, _)| text[i + start.len()..].split_once('}').map(|(name, _)| name))
}

/// Scripts of format 1 had their data pasted in their text. Propose what keeps their meaning.
#[tauri::command]
pub fn modernize_pipeline(mut pipeline: Pipeline) -> Modernized {
    let (mut converted, mut to_check) = (Vec::new(), Vec::new());
    let mut variables: Vec<Reference> = Vec::new();
    for (key, value) in &pipeline.variables {
        for text in [format!("${}", key), format!("${{{}}}", key)] {
            variables.push(Reference { text, var: key.clone(), value: value.clone(), is_data: false });
        }
    }
    for node in pipeline.nodes.iter_mut().filter(|n| matches!(n.node_type.as_str(), "shell" | "git")) {
        let mut references = variables.clone();
        for start in ["{output.", "{input."] {
            references.extend(names_after(&node.instructions, start).map(|name| Reference {
                text: format!("{}{}}}", start, name),
                var: "data".into(),
                value: String::new(),
                is_data: true,
            }));
        }
        if let Some(script) = shell::convert(&node.instructions, &references) {
            converted.push(node.name.clone());
            node.instructions = script;
        }
        let doubtful = match shell::prepare(&node.instructions, &references) {
            Ok((_, used)) => used.iter().any(|f| f.place != Place::Quoted && shell::has_syntax(&f.reference.value)),
            Err(_) => true,
        };
        if doubtful {
            to_check.push(node.name.clone());
        }
    }
    Modernized { pipeline, converted, to_check }
}

/// Files outside the projects are only reached through a window of the system: the
/// interface never gives their path.
#[cfg(not(test))]
#[tauri::command]
pub async fn import_pipeline_file(app: tauri::AppHandle) -> Result<Option<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(file) = app.dialog().file().add_filter("Pipeline JSON", &["json"]).blocking_pick_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let content = fs::read_to_string(&path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    let pipeline: serde_json::Value = serde_json::from_str(&content).map_err(|e| format!("Not a valid file: {}", e))?;
    if pipeline["name"].is_string() && pipeline["nodes"].is_array() {
        Ok(Some(pipeline))
    } else {
        Err("This file is not a pipeline: it has no name or no steps".into())
    }
}

/// Returns false if the user changed their mind.
#[cfg(not(test))]
#[tauri::command]
pub async fn export_pipeline_file(app: tauri::AppHandle, pipeline: Pipeline) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().file().add_filter("Pipeline JSON", &["json"]);
    let Some(file) = dialog.set_file_name(format!("{}{}", sanitize_name(&pipeline.name), FILE_SUFFIX)).blocking_save_file()
    else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&pipeline).map_err(|e| e.to_string())?;
    files::write_atomic(&path, json).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    Ok(true)
}

/// Extract JSON from markdown code fences (```json ... ``` or ``` ... ```)
fn extract_json_from_fences(text: &str) -> Option<String> {
    // Try ```json ... ```
    if let Some(start) = text.find("```json") {
        let json_start = start + 7; // length of "```json"
        if let Some(end) = text[json_start..].find("```") {
            return Some(text[json_start..json_start + end].trim().to_string());
        }
    }
    // Try ``` ... ```
    if let Some(start) = text.find("```") {
        let json_start = start + 3;
        if let Some(end) = text[json_start..].find("```") {
            return Some(text[json_start..json_start + end].trim().to_string());
        }
    }
    // Try finding raw JSON object
    if let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) {
        if start < end {
            return Some(text[start..=end].to_string());
        }
    }
    None
}

fn generate_agent_markdown(pipeline: &Pipeline) -> String {
    let mut md = String::with_capacity(4096); // Pre-allocate 4KB

    md.push_str(&format!("# {}\n\n", pipeline.name));

    if !pipeline.description.is_empty() {
        md.push_str(&format!("{}\n\n", pipeline.description));
    }

    md.push_str("## Pipeline Steps\n\n");
    md.push_str("This agent was auto-generated by AgentFlow from a pipeline definition.\n\n");

    // Build execution order from edges
    for (i, node) in pipeline.nodes.iter().enumerate() {
        let type_label = match node.node_type.as_str() {
            "ai-task" => "AI Task",
            "shell" => "Shell Command",
            "git" => "Git Operation",
            "parallel" => "Parallel Group",
            "approval-gate" => "Approval Gate",
            "sub-pipeline" => "Sub-pipeline",
            _ => &node.node_type,
        };

        md.push_str(&format!(
            "### Step {}: {} ({})\n\n",
            i + 1,
            node.name,
            type_label
        ));

        if let Some(ref pref) = node.pipeline_ref {
            md.push_str(&format!("**References pipeline**: {}\n\n", pref));
        }

        if !node.instructions.is_empty() {
            md.push_str(&format!("{}\n\n", node.instructions));
        }

        if !node.inputs.is_empty() {
            md.push_str(&format!("**Inputs**: {}\n\n", node.inputs.join(", ")));
        }

        if !node.outputs.is_empty() {
            md.push_str(&format!("**Outputs**: {}\n\n", node.outputs.join(", ")));
        }

        if !node.requires_tools.is_empty() {
            md.push_str(&format!(
                "**Required MCP Tools**: {}\n\n",
                node.requires_tools.join(", ")
            ));
        }

        if let Some(retry) = &node.retry {
            md.push_str(&format!(
                "**Retry**: up to {} attempts, {}s delay\n\n",
                retry.max, retry.delay
            ));
        }
    }

    if !pipeline.variables.is_empty() {
        md.push_str("## Variables\n\n");
        for (key, value) in pipeline.variables.iter().collect::<BTreeMap<_, _>>() {
            md.push_str(&format!("- `{}`: {}\n", key, value));
        }
        md.push('\n');
    }

    md
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod tests;
