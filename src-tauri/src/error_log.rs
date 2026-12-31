use serde::Serialize;
use std::fs;
use std::io::Write;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogInfo {
    pub path: String,
    pub size_bytes: u64,
    pub entries: Vec<LogEntry>,
}

/// Name of the log file, without its extension. Shared with the logger set up in `lib.rs`.
pub const LOG_FILE: &str = "agentflow";
const LEVELS: [&str; 5] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"];

fn log_file_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|e| format!("Failed to get log dir: {}", e))?;
    Ok(log_dir.join(format!("{}.log", LOG_FILE)))
}

fn parse_log_line(line: &str) -> Option<LogEntry> {
    // Format: [2024-01-01][12:00:00][target][LEVEL] message
    // or: 2024-01-01T12:00:00.000 [LEVEL] message
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.starts_with('[') {
        let mut parts = Vec::new();
        let mut rest = trimmed;
        while rest.starts_with('[') && !parts.last().is_some_and(|p| LEVELS.contains(p)) {
            if let Some(end) = rest.find(']') {
                parts.push(&rest[1..end]);
                rest = &rest[end + 1..];
            } else {
                break;
            }
        }
        if let [date, time, .., level] = parts[..] {
            return Some(LogEntry {
                timestamp: format!("{} {}", date, time),
                level: level.to_string(),
                message: rest.trim().to_string(),
            });
        }
    }

    // Try ISO format: 2024-01-01T12:00:00 [LEVEL] message
    if trimmed.len() > 20 && trimmed.chars().nth(4) == Some('-') {
        if let Some(bracket_start) = trimmed.find('[') {
            if let Some(bracket_end) = trimmed[bracket_start..].find(']') {
                let timestamp = trimmed[..bracket_start].trim().to_string();
                let level = trimmed[bracket_start + 1..bracket_start + bracket_end].to_string();
                let message = trimmed[bracket_start + bracket_end + 1..].trim().to_string();
                return Some(LogEntry {
                    timestamp,
                    level,
                    message,
                });
            }
        }
    }

    // Fallback: treat entire line as message
    Some(LogEntry {
        timestamp: String::new(),
        level: "INFO".to_string(),
        message: trimmed.to_string(),
    })
}

#[tauri::command]
pub fn get_error_log(app: AppHandle, limit: Option<u32>) -> Result<LogInfo, String> {
    let path = log_file_path(&app)?;
    let path_str = path.to_string_lossy().to_string();

    if !path.exists() {
        return Ok(LogInfo {
            path: path_str,
            size_bytes: 0,
            entries: vec![],
        });
    }

    let metadata = fs::metadata(&path).map_err(|e| format!("Failed to read log metadata: {}", e))?;
    let size_bytes = metadata.len();

    let content = fs::read_to_string(&path).map_err(|e| format!("Failed to read log file: {}", e))?;
    let max = limit.unwrap_or(200) as usize;

    let entries: Vec<LogEntry> = content
        .lines()
        .rev()
        .filter_map(|line| {
            let entry = parse_log_line(line)?;
            let level_upper = entry.level.to_uppercase();
            if level_upper.contains("ERROR") || level_upper.contains("WARN") {
                Some(entry)
            } else {
                None
            }
        })
        .take(max)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    Ok(LogInfo {
        path: path_str,
        size_bytes,
        entries,
    })
}

#[tauri::command]
pub fn get_full_log(app: AppHandle) -> Result<String, String> {
    let path = log_file_path(&app)?;
    if !path.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(&path).map_err(|e| format!("Failed to read log file: {}", e))
}

#[tauri::command]
pub fn get_log_path(app: AppHandle) -> Result<String, String> {
    let path = log_file_path(&app)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn clear_error_log(app: AppHandle) -> Result<(), String> {
    let path = log_file_path(&app)?;
    if path.exists() {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)
            .map_err(|e| format!("Failed to truncate log: {}", e))?;
        file.flush().map_err(|e| format!("Failed to flush: {}", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_level_written_by_the_logger() {
        let entry = parse_log_line("[2026-01-02][10:20:30][app_lib::db][ERROR] [x] broken").unwrap();
        assert_eq!((entry.level.as_str(), entry.message.as_str()), ("ERROR", "[x] broken"));
        assert_eq!(entry.timestamp, "2026-01-02 10:20:30");
    }
}
