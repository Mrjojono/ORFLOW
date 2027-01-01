//! Commands of the interface about projects. Rights are kept by `agentflow_core::projects`.

use agentflow_core::{brief, policy::Policy, projects::{self, check_trusted}};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn open_project(app: AppHandle, project_path: String) -> Result<ProjectInfo, String> {
    let info = scan(&project_path)?;
    Ok(ProjectInfo { trusted: projects::open(&data_dir(&app), &project_path)?, ..info })
}

#[tauri::command]
pub fn trust_project(app: AppHandle, project_path: String, trusted: bool) -> Result<(), String> {
    projects::trust(&data_dir(&app), &project_path, trusted)
}

#[tauri::command]
pub fn get_policy(project_path: String) -> Result<Policy, String> {
    projects::policy(&project_path)
}

#[tauri::command]
pub fn set_policy(app: AppHandle, project_path: String, policy: Policy) -> Result<(), String> {
    projects::set_policy(&data_dir(&app), &project_path, policy)
}

#[tauri::command]
pub fn get_brief(project_path: String) -> Result<brief::Shown, String> {
    brief::show(&project_path)
}

/// Returns what was saved: documents are written from the folder of the project.
#[tauri::command]
pub fn set_brief(project_path: String, brief: brief::Brief) -> Result<brief::Shown, String> {
    brief::save(&project_path, brief)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProjectInfo {
    pub path: String,
    pub name: String,
    pub has_claude_dir: bool,
    pub agent_count: usize,
    /// None: the user has never been asked.
    pub trusted: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct RecentProjects {
    pub projects: Vec<RecentProject>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RecentProject {
    pub path: String,
    pub name: String,
    pub last_opened: u64,
}

fn data_dir(app: &AppHandle) -> PathBuf {
    let data_dir = app
        .path()
        .app_data_dir()
        .expect("Failed to get app data dir");
    fs::create_dir_all(&data_dir).ok();
    data_dir
}

fn recent_projects_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join("recent_projects.json")
}

fn scan(project_path: &str) -> Result<ProjectInfo, String> {
    let path = Path::new(project_path);
    if !path.exists() || !path.is_dir() {
        return Err(format!("Directory does not exist: {}", project_path));
    }

    let claude_dir = path.join(".claude");
    let agents_dir = claude_dir.join("agents");
    let has_claude_dir = claude_dir.exists();

    let agent_count = if agents_dir.exists() {
        fs::read_dir(&agents_dir)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().extension().and_then(|ext| ext.to_str()) == Some("md"))
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    Ok(ProjectInfo {
        path: project_path.to_string(),
        name,
        has_claude_dir,
        agent_count,
        trusted: None,
    })
}

#[tauri::command]
pub fn init_project(project_path: String) -> Result<(), String> {
    check_trusted(&project_path)?;
    let agents_dir = Path::new(&project_path).join(".claude").join("agents");
    fs::create_dir_all(&agents_dir)
        .map_err(|e| format!("Failed to create .claude/agents: {}", e))?;

    let pipelines_dir = Path::new(&project_path).join(".claude").join("pipelines");
    fs::create_dir_all(&pipelines_dir)
        .map_err(|e| format!("Failed to create .claude/pipelines: {}", e))?;

    Ok(())
}

#[tauri::command]
pub fn get_recent_projects(app: AppHandle) -> Result<RecentProjects, String> {
    let path = recent_projects_path(&app);
    if !path.exists() {
        return Ok(RecentProjects::default());
    }

    let data =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read recent projects: {}", e))?;
    serde_json::from_str(&data).map_err(|e| format!("Failed to parse recent projects: {}", e))
}

#[tauri::command]
pub fn add_recent_project(app: AppHandle, project_path: String) -> Result<(), String> {
    let file_path = recent_projects_path(&app);
    let mut recent = if file_path.exists() {
        let data = fs::read_to_string(&file_path).unwrap_or_default();
        serde_json::from_str::<RecentProjects>(&data).unwrap_or_default()
    } else {
        RecentProjects::default()
    };

    // Remove existing entry for this path
    recent.projects.retain(|p| p.path != project_path);

    let name = Path::new(&project_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Insert at front
    recent.projects.insert(
        0,
        RecentProject {
            path: project_path,
            name,
            last_opened: now,
        },
    );

    // Keep max 10
    recent.projects.truncate(10);

    let json =
        serde_json::to_string_pretty(&recent).map_err(|e| format!("Failed to serialize: {}", e))?;
    agentflow_core::files::write_atomic(&file_path, json).map_err(|e| format!("Failed to save recent projects: {}", e))
}

#[tauri::command]
pub fn remove_recent_project(app: AppHandle, project_path: String) -> Result<(), String> {
    let file_path = recent_projects_path(&app);
    if !file_path.exists() {
        return Ok(());
    }

    let data = fs::read_to_string(&file_path).unwrap_or_default();
    let mut recent = serde_json::from_str::<RecentProjects>(&data).unwrap_or_default();
    recent.projects.retain(|p| p.path != project_path);

    let json =
        serde_json::to_string_pretty(&recent).map_err(|e| format!("Failed to serialize: {}", e))?;
    agentflow_core::files::write_atomic(&file_path, json).map_err(|e| format!("Failed to save recent projects: {}", e))
}

#[tauri::command]
pub fn detect_project_from_cwd() -> Result<Option<String>, String> {
    let cwd = started_in().map_err(|e| format!("Failed to get cwd: {}", e))?;
    Ok(project_around(&cwd))
}

/// The folder from which the user started the app. An AppImage moves to its own content, and
/// leaves the real one in `OWD`. A terminal can be an AppImage too, and passes its own on.
fn started_in() -> std::io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    if let (true, Some(image), Some(before)) = (cfg!(target_os = "linux"), var("APPDIR"), var("OWD")) {
        if std::env::current_exe()?.starts_with(image) {
            return Ok(before);
        }
    }
    std::env::current_dir()
}

fn project_around(start: &Path) -> Option<String> {
    let mut dir = start;
    // Started from a menu, the app is in the home folder. Its `.claude` holds Claude's own
    // settings: it is not a project.
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);

    loop {
        if home.as_deref() != Some(dir) && dir.join(".claude").exists() {
            return Some(dir.to_string_lossy().to_string());
        }
        dir = dir.parent()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_found_from_one_of_its_folders() {
        let root = std::env::temp_dir().join(format!("agentflow-around-{}", std::process::id()));
        fs::create_dir_all(root.join("shop/src/cart")).unwrap();
        fs::create_dir_all(root.join("shop/.claude")).unwrap();
        let found = project_around(&root.join("shop/src/cart"));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, Some(root.join("shop").to_string_lossy().to_string()));
    }
}
