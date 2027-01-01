use crate::engine::NodeStatus;
use crate::{files, formats, nodes, process, projects, runtimes, text};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
    /// Identity of the pipeline to call. Its name in older or imported files.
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
    /// Settings of the kinds of nodes that have their own. See `nodes::Field`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub config: BTreeMap<String, serde_json::Value>,
    /// Given instead of doing the work, in the runs that ask for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<Sample>,
    pub position: Position,
}

/// A result kept to try the rest of a pipeline.
#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
pub struct Sample {
    pub output: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub results: BTreeMap<String, String>,
}

impl PipelineNode {
    /// Every text that may mention a variable, a result or a secret.
    pub fn texts(&self) -> Vec<&str> {
        let mut texts = vec![self.instructions.as_str()];
        self.config.values().for_each(|v| texts_in(v, &mut texts));
        texts
    }
}

fn texts_in<'a>(value: &'a serde_json::Value, texts: &mut Vec<&'a str>) {
    match value {
        serde_json::Value::String(text) => texts.push(text),
        serde_json::Value::Array(list) => list.iter().for_each(|v| texts_in(v, texts)),
        serde_json::Value::Object(map) => map.values().for_each(|v| texts_in(v, texts)),
        _ => {}
    }
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct PipelineEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// Way out of `from` that it starts at, when there are several. See `NodeKind::exits`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct Pipeline {
    /// Stable identity: survives renames. Older files get one on their next save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Rules the file was written with, see `formats`. Absent from older files.
    #[serde(default)]
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default, serialize_with = "sorted")]
    pub variables: HashMap<String, String>,
    /// What it gives to a pipeline that calls it: names, and texts that mention its results.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub returns: BTreeMap<String, String>,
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
    /// What other pipelines call it by. None: an older file, not saved since.
    pub id: Option<String>,
    pub name: String,
    pub path: String,
    pub description: String,
    pub node_count: usize,
    /// What a pipeline that calls it can give to it, with the usual values.
    pub variables: BTreeMap<String, String>,
    /// What it gives back.
    pub returns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SavedPipeline {
    pub path: String,
    pub pipeline: Pipeline,
}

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

pub fn list_pipelines(project_path: String) -> Result<Vec<PipelineInfo>, String> {
    projects::check(&project_path)?;
    let mut pipelines: Vec<PipelineInfo> = pipeline_files(&project_path)?
        .into_iter()
        .map(|(path, val)| PipelineInfo {
            id: val["id"].as_str().map(str::to_string),
            name: val["name"].as_str().unwrap_or("").to_string(),
            path: path.to_string_lossy().to_string(),
            description: val["description"].as_str().unwrap_or("").to_string(),
            node_count: val["nodes"].as_array().map_or(0, |a| a.len()),
            variables: entries(&val["variables"]).map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect(),
            returns: entries(&val["returns"]).map(|(k, _)| k.clone()).collect(),
        })
        .collect();
    pipelines.sort_by_key(|p| p.name.to_lowercase());
    Ok(pipelines)
}

fn entries(object: &serde_json::Value) -> impl Iterator<Item = (&String, &serde_json::Value)> {
    object.as_object().into_iter().flatten()
}

/// Older files are brought up to date, except for what the user must decide.
pub fn read_pipeline(path: String) -> Result<Pipeline, String> {
    projects::check_file(Path::new(&path), "pipelines", FILE_SUFFIX)?;
    let content =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read pipeline: {}", e))?;
    let pipeline = serde_json::from_str(&content).map_err(|e| {
        let hint = files::backup_path(Path::new(&path))
            .filter(|b| b.exists())
            .map(|b| format!(". The previous version is in {}", b.display()))
            .unwrap_or_default();
        format!("Failed to parse pipeline: {}{}", e, hint)
    })?;
    Ok(formats::upgrade(pipeline, None).pipeline)
}

/// Save a pipeline and return it as written, with the file it now lives in.
///
/// `path` is the file it was opened from. Without one the pipeline is new: it gets
/// its own identity, and a numbered name if that name is already used.
pub fn save_pipeline(
    project_path: String,
    mut pipeline: Pipeline,
    path: Option<String>,
) -> Result<SavedPipeline, String> {
    if pipeline.name.trim().is_empty() {
        return Err("The pipeline needs a name".to_string());
    }
    formats::check(&pipeline)?;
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

    let is_other = |p: &PathBuf| Some(p) != current.as_ref();
    let old_name = existing.iter().find(|(p, _)| !is_other(p)).and_then(|(_, v)| v["name"].as_str());
    // A file copied by hand has the identity of the first one: this one gets its own.
    if pipeline.id.is_some() && existing.iter().any(|(p, v)| is_other(p) && v["id"].as_str() == pipeline.id.as_deref()) {
        pipeline.id = None;
    }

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
            if old_name.is_none_or(|old| old == pipeline.name) {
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
    // As long as a question about an older file has no answer, it must be asked again.
    let mut pipeline = formats::upgrade(pipeline, None).pipeline;
    let id = pipeline.id.get_or_insert_with(|| uuid::Uuid::new_v4().to_string()).clone();
    for node in &mut pipeline.nodes {
        let called = node.pipeline_ref.as_deref().and_then(|r| find_called(&existing, r).ok());
        if let Some(id) = called.and_then(|(_, v)| v["id"].as_str()) {
            node.pipeline_ref = Some(id.to_string());
        }
    }

    let json = serde_json::to_string_pretty(&pipeline)
        .map_err(|e| format!("Failed to serialize pipeline: {}", e))?;
    if let Some(current) = &current {
        files::backup(current).map_err(|e| format!("Failed to back up pipeline: {}", e))?;
    }
    files::write_atomic(&target, &json)
        .map_err(|e| format!("Failed to write pipeline file: {}", e))?;

    if let Some(old) = old_name.filter(|old| *old != pipeline.name) {
        call_by_id(&project_path, &existing, current.as_deref(), old, &id);
    }

    // The new file is safely written: the old name can go.
    if let Some(current) = current.filter(|c| *c != target) {
        fs::remove_file(&current)
            .map_err(|e| format!("Saved as {}, but the old file remains: {}", target.display(), e))?;
        remove_agent_markdown(&project_path, &current);
    }

    fs::create_dir_all(&agents).ok();
    migrate_legacy_agent_md(&agents, stem(&target).unwrap_or_default());
    if let Err(e) = files::write_atomic(&md_path, generate_agent_markdown(&with_names(&existing, pipeline.clone()))) {
        log::warn!("Failed to write {}: {}", md_path.display(), e);
    }

    Ok(SavedPipeline { path: target.to_string_lossy().to_string(), pipeline })
}

/// Delete a pipeline. Its last version stays in the backup folder.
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
            // The app was called AgentFlow before
            if ["Worknest", "AgentFlow"].iter().any(|name| content.contains(&format!("auto-generated by {name}"))) {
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

type File = (PathBuf, serde_json::Value);

/// The pipeline a step calls: by identity, or by name in older files, some of which hold the
/// name of the file.
fn find_called<'a>(files: &'a [File], reference: &str) -> Result<&'a File, String> {
    let by = |key: &str| files.iter().filter(|(_, v)| v[key].as_str() == Some(reference)).collect::<Vec<_>>();
    match by("id")[..] {
        [] => {}
        [found] => return Ok(found),
        [(a, _), (b, _), ..] => {
            return Err(format!(
                "{} and {} are copies of the same pipeline. Save the copy once from the app to tell them apart",
                a.display(),
                b.display()
            ))
        }
    }
    let name = sanitize_name(reference);
    let by_file = || files.iter().find(|(p, _)| stem(p) == Some(&name));
    by("name").first().copied().or_else(by_file).ok_or_else(|| {
        let what = if uuid::Uuid::parse_str(reference).is_ok() { "".into() } else { format!(" ('{}')", reference) };
        format!("The pipeline it calls{} no longer exists in this project", what)
    })
}

/// The pipeline that has this identity, with its file, as it is when opened in the app.
pub fn load_by_id(project_path: &str, id: &str) -> Result<(PathBuf, Pipeline), String> {
    projects::check(project_path)?;
    let files = pipeline_files(project_path)?;
    let (path, _) = files.iter().find(|(_, v)| v["id"].as_str() == Some(id)).ok_or("This pipeline no longer exists")?;
    let pipeline = read_pipeline(path.to_string_lossy().to_string())?;
    formats::check(&pipeline)?;
    if formats::upgrade(pipeline.clone(), None).question.is_some() {
        return Err("It was made with an older version: open it once in the app to check it".into());
    }
    Ok((path.clone(), pipeline))
}

/// The pipeline that a step calls.
pub fn load_called(project_path: &str, reference: &str) -> Result<Pipeline, String> {
    let files = pipeline_files(project_path)?;
    let (path, content) = find_called(&files, reference)?;
    serde_json::from_value(content.clone()).map_err(|e| format!("Failed to parse {}: {}", path.display(), e))
}

/// The same pipeline, calling others by name: to be read, or used in another project.
fn with_names(files: &[File], mut pipeline: Pipeline) -> Pipeline {
    for node in &mut pipeline.nodes {
        let called = node.pipeline_ref.as_deref().and_then(|r| find_called(files, r).ok());
        if let Some(name) = called.and_then(|(_, v)| v["name"].as_str()) {
            node.pipeline_ref = Some(name.to_string());
        }
    }
    pipeline
}

pub fn for_export(project_path: &str, pipeline: Pipeline) -> Result<Pipeline, String> {
    projects::check(project_path)?;
    Ok(with_names(&pipeline_files(project_path)?, pipeline))
}

/// A pipeline changes name: those that still call it by the old one now use its identity.
/// Nothing else changes in their files.
fn call_by_id(project_path: &str, files: &[File], renamed: Option<&Path>, old_name: &str, id: &str) {
    for (path, content) in files.iter().filter(|(p, _)| Some(p.as_path()) != renamed) {
        let mut content = content.clone();
        let mut calls = 0;
        for node in content["nodes"].as_array_mut().into_iter().flatten() {
            if node["pipeline_ref"].as_str() == Some(old_name) {
                node["pipeline_ref"] = id.into();
                calls += 1;
            }
        }
        if calls == 0 {
            continue;
        }
        let written = projects::inside(project_path, path)
            .and_then(|_| files::backup(path).map_err(|e| e.to_string()))
            .and_then(|_| serde_json::to_string_pretty(&content).map_err(|e| e.to_string()))
            .and_then(|json| files::write_atomic(path, json).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::warn!("{} still calls '{}' by its old name: {}", path.display(), old_name, e);
        }
    }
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
      "type": "TYPES",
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
      "config": {},
      "position": { "x": 300, "y": 100 }
    }
  ],
  "edges": [
    {
      "id": "edge-1",
      "from": "node-1",
      "to": "node-2",
      "condition": "success | failure | always | null",
      "output": null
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
- "model": null OR "claude-opus-5-6" | "claude-sonnet-5-6" | "claude-haiku-5-5" | "claude-fable-5-2" — per-node model override for ai-task and llm nodes.
- "config": {} — settings of the node types that have their own, described below.
- "output" of an edge: null, except when it leaves a "condition" node.
- "cache": false — when true, reuse cached output if instructions haven't changed (ai-task only).
- "default_model": null OR model string — pipeline-level default model for all AI nodes.
- "max_cost_usd": null OR number — budget limit; pipeline stops if total cost exceeds this.

Node types:
KINDS
Rules:
- Node IDs: "node-1", "node-2", etc.
- Edge IDs: "edge-1", "edge-2", etc.
- Lay out nodes top-to-bottom: first node at {x: 300, y: 100}, increment y by 150 for each subsequent node.
- Connect sequential nodes with edges. Without a "condition" the target only runs on success; use "failure" for recovery steps and "always" for cleanup.
- When the next step depends on a result, use a "condition" node, then a "merge" node where the branches meet again.
- For parallel tasks, create a "parallel" node with children, then connect the parallel node to the next step.
- Keep the pipeline practical and minimal — don't over-engineer.
- In shell and git steps, variables and results are given by the environment: always quote them ("$name", "{output.node-1}"). To run a variable that holds a whole command, write: eval "$name".
- Use "shell" type for running commands, linters, tests, builds, deployments.
- Use "ai-task" type when the step requires Claude to think, analyze, or generate content.
- The "variables" object should include any values the user might want to customize (e.g., branch names, environment names).

User's description:
"#;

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

    let known: Vec<_> = nodes::all().iter().map(|k| k.manifest()).filter(|m| !m.how_to_use.is_empty()).collect();
    let types: Vec<_> = known.iter().map(|m| m.kind).collect();
    let kinds: String = known.iter().map(|m| format!("- \"{}\": {}\n", m.kind, m.how_to_use)).collect();
    let schema = PIPELINE_SCHEMA_PROMPT.replace("TYPES", &types.join(" | ")).replace("KINDS\n", &kinds);
    let full_prompt = format!("{}{}\"\n\nRespond with ONLY the JSON object.", schema, prompt);

    let runtime = runtimes::usual();
    let mut command = runtime.command(&runtimes::to_start(&cli_path), &runtimes::Work::default(), &projects::policy(&project_path)?);
    command.current_dir(&project_path);
    let messages = Arc::new(Mutex::new(Vec::new()));
    let heard = messages.clone();
    let log = move |said: Vec<process::Said>| {
        let lines = said.into_iter().filter_map(|s| if let process::Said::Line(line) = s { Some(line) } else { None });
        heard.lock().unwrap_or_else(|e| e.into_inner()).extend(lines);
    };
    let (_keep, never) = tokio::sync::watch::channel(false);
    let limit = Some(std::time::Duration::from_secs(120));
    let outcome = process::run(command, Some(full_prompt), Some(runtime.reader()), limit, &never, log).await;
    if outcome.status != NodeStatus::Success {
        let messages = messages.lock().unwrap_or_else(|e| e.into_inner()).join("\n");
        // Its own explanation, when it has one
        let end = text::tail(if outcome.output.is_empty() { &messages } else { &outcome.output }, 1000);
        log::error!("Pipeline generation: {}", end);
        return Err(format!("{} failed: {}", runtime.name(), end));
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
    }).map_err(|e| format!("The answer is not a pipeline: {}. Raw output starts with: {}", e, text::head(stdout, 200)))?;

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
    pipeline.format = formats::LATEST;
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

/// Check that a file chosen by the user looks like a pipeline.
pub fn read_outside(path: &Path) -> Result<serde_json::Value, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    let pipeline: serde_json::Value = serde_json::from_str(&content).map_err(|e| format!("Not a valid file: {}", e))?;
    if pipeline["name"].is_string() && pipeline["nodes"].is_array() {
        Ok(pipeline)
    } else {
        Err("This file is not a pipeline: it has no name or no steps".into())
    }
}

pub fn write_outside(path: &Path, pipeline: &Pipeline) -> Result<(), String> {
    formats::check(pipeline)?;
    let json = serde_json::to_string_pretty(pipeline).map_err(|e| e.to_string())?;
    files::write_atomic(path, json).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
}

/// Name proposed for the file of a pipeline.
pub fn file_name_for(pipeline: &Pipeline) -> String {
    format!("{}{}", sanitize_name(&pipeline.name), FILE_SUFFIX)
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
    md.push_str("This agent was auto-generated by Worknest from a pipeline definition.\n\n");

    // Build execution order from edges
    for (i, node) in pipeline.nodes.iter().enumerate() {
        let type_label = nodes::find(&node.node_type).map_or(node.node_type.as_str(), |k| k.manifest().label);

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
