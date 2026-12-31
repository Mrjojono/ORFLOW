//! Projects: which ones are open, what they are allowed to do.

use crate::policy::Policy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager};

// --- Access ---

/// What the user decided about a project. Kept with the app and not in the project, which
/// could otherwise give itself every right.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Access {
    /// None: never asked.
    #[serde(default)]
    trusted: Option<bool>,
    #[serde(default)]
    policy: Policy,
}

/// Projects opened since the app started, by real path. The interface can touch no other.
static OPEN: Mutex<BTreeMap<PathBuf, Access>> = Mutex::new(BTreeMap::new());

fn open() -> MutexGuard<'static, BTreeMap<PathBuf, Access>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn access(project_path: &str) -> Result<Access, String> {
    let real = fs::canonicalize(project_path).map_err(|e| format!("{}: {}", project_path, e))?;
    open().get(&real).cloned().ok_or_else(|| format!("{} is not an open project", project_path))
}

/// The project must have been opened by the user.
pub fn check(project_path: &str) -> Result<(), String> {
    access(project_path).map(drop)
}

/// The project must also be allowed to run commands.
pub fn check_trusted(project_path: &str) -> Result<(), String> {
    match access(project_path)?.trusted {
        Some(true) => Ok(()),
        _ => Err("This project is open for reading only. Trust it to run anything in it".into()),
    }
}

pub fn policy(project_path: &str) -> Result<Policy, String> {
    access(project_path).map(|a| a.policy)
}

/// A project that is not trusted may contain a link to a file elsewhere on the computer.
pub fn inside(project_path: &str, path: &Path) -> Result<(), String> {
    if access(project_path)?.trusted == Some(true) {
        return Ok(());
    }
    let outside = || format!("{} leads out of the project", path.display());
    let project = fs::canonicalize(project_path).map_err(|e| e.to_string())?;
    for path in path.ancestors() {
        match fs::canonicalize(path) {
            Ok(real) => return real.starts_with(&project).then_some(()).ok_or_else(outside),
            // A link to nothing: writing would create its target.
            Err(_) if fs::symlink_metadata(path).is_ok() => return Err(outside()),
            Err(_) => {}
        }
    }
    Err(outside())
}

/// `path` must be a file of `.claude/<folder>` in an open project.
pub fn check_file(path: &Path, folder: &str, suffix: &str) -> Result<(), String> {
    let refused = || format!("{} is not a file of an open project", path.display());
    let is_named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n == name);
    let file = path.file_name().and_then(|n| n.to_str()).ok_or_else(refused)?;
    let dir = path.parent().filter(|d| is_named(d, folder)).ok_or_else(refused)?;
    let claude = dir.parent().filter(|d| is_named(d, ".claude")).ok_or_else(refused)?;
    let project = claude.parent().and_then(Path::to_str).ok_or_else(refused)?;
    if !file.ends_with(suffix) {
        return Err(refused());
    }
    check(project)?;
    inside(project, path)
}

fn access_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join("project_access.json")
}

fn read_access(app: &AppHandle) -> BTreeMap<PathBuf, Access> {
    let Ok(json) = fs::read_to_string(access_path(app)) else { return BTreeMap::new() };
    serde_json::from_str(&json).unwrap_or_else(|e| {
        log::error!("Rights of the projects are unreadable, they will be asked again: {}", e);
        BTreeMap::new()
    })
}

fn change_access(app: &AppHandle, project_path: &str, change: impl FnOnce(&mut Access)) -> Result<(), String> {
    let real = fs::canonicalize(project_path).map_err(|e| e.to_string())?;
    let mut open = open();
    let access = open.get_mut(&real).ok_or("This project is not open")?;
    let mut changed = access.clone();
    change(&mut changed);
    let mut all = read_access(app);
    all.insert(real, changed.clone());
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&access_path(app), json).map_err(|e| format!("Your choice was not saved: {}", e))?;
    *access = changed;
    Ok(())
}

#[tauri::command]
pub fn open_project(app: AppHandle, project_path: String) -> Result<ProjectInfo, String> {
    let info = scan(&project_path)?;
    let real = fs::canonicalize(&project_path).map_err(|e| e.to_string())?;
    let access = read_access(&app).remove(&real).unwrap_or_default();
    let trusted = access.trusted;
    open().insert(real, access);
    Ok(ProjectInfo { trusted, ..info })
}

#[tauri::command]
pub fn trust_project(app: AppHandle, project_path: String, trusted: bool) -> Result<(), String> {
    change_access(&app, &project_path, |a| a.trusted = Some(trusted))
}

#[tauri::command]
pub fn get_policy(project_path: String) -> Result<Policy, String> {
    policy(&project_path)
}

#[tauri::command]
pub fn set_policy(app: AppHandle, project_path: String, policy: Policy) -> Result<(), String> {
    policy.validate()?;
    change_access(&app, &project_path, |a| a.policy = policy)
}

#[cfg(test)]
pub fn open_for_tests(project_path: &str, trusted: bool, policy: Policy) {
    open().insert(fs::canonicalize(project_path).unwrap(), Access { trusted: Some(trusted), policy });
}

// --- Folders ---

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
    crate::files::write_atomic(&file_path, json).map_err(|e| format!("Failed to save recent projects: {}", e))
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
    crate::files::write_atomic(&file_path, json).map_err(|e| format!("Failed to save recent projects: {}", e))
}

#[tauri::command]
pub fn detect_project_from_cwd() -> Result<Option<String>, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("Failed to get cwd: {}", e))?;
    let mut dir = cwd.as_path();
    // Started from a menu, the app is in the home folder. Its `.claude` holds Claude's own
    // settings: it is not a project.
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);

    loop {
        if home.as_deref() != Some(dir) && dir.join(".claude").exists() {
            return Ok(Some(dir.to_string_lossy().to_string()));
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(trusted: bool) -> (PathBuf, String) {
        let root = std::env::temp_dir().join(format!("agentflow-access-{}", uuid::Uuid::new_v4()));
        let project = root.join("project");
        fs::create_dir_all(project.join(".claude/agents")).unwrap();
        fs::write(root.join("private"), "private").unwrap();
        let path = project.to_string_lossy().to_string();
        open_for_tests(&path, trusted, Policy::default());
        (root, path)
    }

    #[test]
    fn only_the_files_of_open_projects_can_be_reached() {
        let (root, path) = project(true);
        let allowed = |p: &str| check_file(Path::new(&p.replace("P", &path)), "agents", ".md").is_ok();
        assert!(allowed("P/.claude/agents/new.md"));
        for refused in [
            "/etc/passwd", "P/x.md", "P/.claude/agents/x.sh", "P/.claude/x.md", "P/.claude/agents/../../x.md",
            "P/.claude/agents/sub/x.md", "P/../.claude/agents/x.md", "/tmp/.claude/agents/x.md", "x.md", "",
        ] {
            assert!(!allowed(refused), "{refused}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_out_of_a_project_need_trust() {
        use std::os::unix::fs::symlink;
        for trusted in [true, false] {
            let (root, path) = project(trusted);
            let agents = Path::new(&path).join(".claude/agents");
            symlink(root.join("private"), agents.join("x.md")).unwrap();
            symlink(root.join("missing"), agents.join("y.md")).unwrap();
            fs::write(agents.join("own.md"), "").unwrap();
            for name in ["x.md", "y.md"] {
                assert_eq!(check_file(&agents.join(name), "agents", ".md").is_ok(), trusted, "{name}");
            }
            assert!(check_file(&agents.join("own.md"), "agents", ".md").is_ok());
            assert!(check_file(&agents.join("new.md"), "agents", ".md").is_ok());
            assert_eq!(check_trusted(&path).is_ok(), trusted);
            fs::remove_dir_all(root).unwrap();
        }
    }
}
