//! Projects: which ones are open, what they are allowed to do.

use crate::policy::Policy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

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

fn opened() -> MutexGuard<'static, BTreeMap<PathBuf, Access>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn access(project_path: &str) -> Result<Access, String> {
    let real = fs::canonicalize(project_path).map_err(|e| format!("{}: {}", project_path, e))?;
    opened().get(&real).cloned().ok_or_else(|| format!("{} is not an open project", project_path))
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

fn access_path(data_dir: &Path) -> PathBuf {
    data_dir.join("project_access.json")
}

fn read_access(data_dir: &Path) -> BTreeMap<PathBuf, Access> {
    let Ok(json) = fs::read_to_string(access_path(data_dir)) else { return BTreeMap::new() };
    serde_json::from_str(&json).unwrap_or_else(|e| {
        log::error!("Rights of the projects are unreadable, they will be asked again: {}", e);
        BTreeMap::new()
    })
}

fn change_access(data_dir: &Path, project_path: &str, change: impl FnOnce(&mut Access)) -> Result<(), String> {
    let real = fs::canonicalize(project_path).map_err(|e| e.to_string())?;
    let mut open = opened();
    let access = open.get_mut(&real).ok_or("This project is not open")?;
    let mut changed = access.clone();
    change(&mut changed);
    let mut all = read_access(data_dir);
    all.insert(real, changed.clone());
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    crate::files::write_atomic(&access_path(data_dir), json).map_err(|e| format!("Your choice was not saved: {}", e))?;
    *access = changed;
    Ok(())
}

/// The user opens this project. Returns what they said of it before, if they were asked.
pub fn open(data_dir: &Path, project_path: &str) -> Result<Option<bool>, String> {
    let real = fs::canonicalize(project_path).map_err(|e| e.to_string())?;
    let access = read_access(data_dir).remove(&real).unwrap_or_default();
    let trusted = access.trusted;
    opened().insert(real, access);
    Ok(trusted)
}

pub fn trust(data_dir: &Path, project_path: &str, trusted: bool) -> Result<(), String> {
    change_access(data_dir, project_path, |a| a.trusted = Some(trusted))
}

pub fn set_policy(data_dir: &Path, project_path: &str, policy: Policy) -> Result<(), String> {
    policy.validate()?;
    change_access(data_dir, project_path, |a| a.policy = policy)
}

#[cfg(test)]
pub fn open_for_tests(project_path: &str, trusted: bool, policy: Policy) {
    opened().insert(fs::canonicalize(project_path).unwrap(), Access { trusted: Some(trusted), policy });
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
