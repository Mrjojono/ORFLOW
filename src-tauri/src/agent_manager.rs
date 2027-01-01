use agentflow_core::{files, projects, text};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgentInfo {
    pub name: String,
    pub display_name: String,
    pub path: String,
    pub description: String,
    pub origin: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgentContent {
    pub name: String,
    pub path: String,
    pub content: String,
}

fn agents_dir(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".claude").join("agents")
}

/// The header of an agent made for Claude Code (between two `---`), and what comes after.
fn split_header(content: &str) -> (&str, &str) {
    let text = content.trim_start_matches('\u{feff}').trim_start();
    let Some(rest) = text.strip_prefix("---").filter(|rest| rest.starts_with(['\n', '\r'])) else { return ("", content) };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (&rest[..at], &rest[at + line.len()..]);
        }
        at += line.len();
    }
    ("", content)
}

/// The `description` of a header, on one line or on the indented ones that follow.
fn header_description(header: &str) -> Option<String> {
    let mut lines = header.lines();
    let first = lines.find_map(|line| line.strip_prefix("description:"))?.trim();
    let first = if first.starts_with(['>', '|']) { "" } else { first };
    let more = lines.take_while(|line| line.starts_with([' ', '\t'])).map(str::trim);
    let whole = std::iter::once(first).chain(more).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let bare = ['"', '\''].iter().find_map(|q| whole.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(&whole).to_string();
    (!bare.is_empty()).then_some(bare)
}

fn extract_description(content: &str) -> String {
    let (header, content) = split_header(content);
    let mut description = header_description(header).unwrap_or_default();
    // Without one: skip leading blank lines and headings, grab the first meaningful paragraph
    let mut lines = if description.is_empty() { content } else { "" }.lines().peekable();

    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        // Skip empty lines and markdown headings at the top
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Found first content line — collect until blank line
        description.push_str(trimmed);
        while let Some(next) = lines.peek() {
            if next.trim().is_empty() {
                break;
            }
            description.push(' ');
            description.push_str(next.trim());
            lines.next();
        }
        break;
    }

    // Truncate to ~120 chars
    if description.len() > 120 {
        let truncated = text::head(&description, 120);
        // Try to break at a word boundary
        if let Some(pos) = truncated.rfind(' ') {
            return format!("{}...", &truncated[..pos]);
        }
        return format!("{}...", truncated);
    }

    description
}

fn name_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unnamed")
        .to_string()
}

#[tauri::command]
pub fn list_agents(project_path: String) -> Result<Vec<AgentInfo>, String> {
    projects::check(&project_path)?;
    let dir = agents_dir(&project_path);
    if !dir.exists() {
        return Ok(vec![]);
    }

    let mut agents = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed to read agents dir: {}", e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("md") {
            if projects::inside(&project_path, &path).is_err() {
                continue;
            }
            let content =
                fs::read_to_string(&path).map_err(|e| format!("Failed to read file: {}", e))?;
            let raw_name = name_from_path(&path);
            let (display_name, origin) = if raw_name.starts_with("_pipeline--") {
                (
                    raw_name.strip_prefix("_pipeline--").unwrap().to_string(),
                    "pipeline".to_string(),
                )
            } else {
                (raw_name.clone(), "manual".to_string())
            };
            agents.push(AgentInfo {
                name: raw_name,
                display_name,
                path: path.to_string_lossy().to_string(),
                description: extract_description(&content),
                origin,
            });
        }
    }

    agents.sort_by_key(|a| a.name.to_lowercase());
    Ok(agents)
}

#[tauri::command]
pub fn read_agent(path: String) -> Result<AgentContent, String> {
    let file_path = Path::new(&path);
    projects::check_file(file_path, "agents", ".md")?;
    if !file_path.exists() {
        return Err(format!("Agent file not found: {}", path));
    }

    let content =
        fs::read_to_string(file_path).map_err(|e| format!("Failed to read agent: {}", e))?;

    Ok(AgentContent {
        name: name_from_path(file_path),
        path,
        content,
    })
}

#[tauri::command]
pub fn write_agent(path: String, content: String) -> Result<(), String> {
    projects::check_file(Path::new(&path), "agents", ".md")?;
    files::write_atomic(Path::new(&path), &content).map_err(|e| format!("Failed to write agent: {}", e))
}

#[tauri::command]
pub fn delete_agent(path: String) -> Result<(), String> {
    projects::check_file(Path::new(&path), "agents", ".md")?;
    fs::remove_file(&path).map_err(|e| format!("Failed to delete agent: {}", e))
}

#[tauri::command]
pub fn create_agent(project_path: String, name: String, content: String) -> Result<String, String> {
    projects::check(&project_path)?;
    let dir = agents_dir(&project_path);
    projects::inside(&project_path, &dir)?;
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create agents dir: {}", e))?;

    // Sanitize name for filename
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();

    if safe_name.starts_with("_pipeline--") {
        return Err("Names starting with '_pipeline--' are reserved for pipeline-generated agents".into());
    }

    let file_path = dir.join(format!("{}.md", safe_name));
    projects::inside(&project_path, &file_path)?;
    if file_path.exists() {
        return Err(format!("Agent '{}' already exists", safe_name));
    }

    files::write_atomic(&file_path, &content).map_err(|e| format!("Failed to create agent file: {}", e))?;

    Ok(file_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_description_is_read_from_the_header_or_from_the_text() {
        for (content, expected) in [
            ("---\nname: x\ndescription: Finds mistakes\nmodel: opus\n---\n\nYou review.\n", "Finds mistakes"),
            ("---\r\ndescription: \"Finds: mistakes\"\r\n---\r\nYou review.\r\n", "Finds: mistakes"),
            ("---\ndescription: >\n  Finds\n  mistakes\nname: x\n---\nYou review.\n", "Finds mistakes"),
            ("---\nname: x\n---\n# Title\n\nYou review.\n", "You review."),
            ("# Title\n\nYou review\neverything.\n\nMore.\n", "You review everything."),
            ("---\nnever closed\n", "--- never closed"),
        ] {
            assert_eq!(super::extract_description(content), expected, "{content:?}");
        }
    }

    #[test]
    fn agents_with_accented_descriptions_are_listed() {
        let dir = std::env::temp_dir().join(format!("agentflow-agents-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".claude/agents")).unwrap();
        std::fs::write(dir.join(".claude/agents/x.md"), format!("a{}", "é".repeat(100))).unwrap();
        let path = dir.to_string_lossy().to_string();
        agentflow_core::projects::open(&dir, &path).unwrap();
        let listed = std::panic::catch_unwind(|| super::list_agents(path));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(listed.expect("BUG M3: listing agents panicked").unwrap().len(), 1);
    }
}
