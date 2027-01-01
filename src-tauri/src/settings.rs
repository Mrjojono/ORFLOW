use agentflow_core::runtimes;
use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, Manager};

fn default_true() -> bool {
    true
}

fn default_limit() -> usize {
    agentflow_core::engine::DEFAULT_LIMIT
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppSettings {
    pub claude_cli_path: Option<String>,
    pub theme: String,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    /// Look for a new version when the app starts, then each day.
    #[serde(default = "default_true")]
    pub check_updates: bool,
    /// Runs at the same time. The others wait.
    #[serde(default = "default_limit")]
    pub max_runs: usize,
    /// Days during which results and logs are kept. None: for ever.
    #[serde(default)]
    pub keep_days: Option<u32>,
    /// A warning is shown near this amount, for all projects together. None: no limit.
    #[serde(default)]
    pub month_budget_usd: Option<f64>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            claude_cli_path: None,
            theme: "dark".to_string(),
            notifications_enabled: true,
            check_updates: true,
            max_runs: default_limit(),
            keep_days: None,
            month_budget_usd: None,
        }
    }
}

fn settings_path(app: &AppHandle) -> std::path::PathBuf {
    let data_dir = app
        .path()
        .app_data_dir()
        .expect("Failed to get app data dir");
    fs::create_dir_all(&data_dir).ok();
    data_dir.join("settings.json")
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    let path = settings_path(&app);
    if !path.exists() {
        return Ok(AppSettings::default());
    }

    let data = fs::read_to_string(&path).map_err(|e| format!("Failed to read settings: {}", e))?;
    serde_json::from_str(&data).map_err(|e| format!("Failed to parse settings: {}", e))
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    let path = settings_path(&app);
    let json = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Failed to serialize settings: {}", e))?;
    agentflow_core::files::write_atomic(&path, json).map_err(|e| format!("Failed to save settings: {}", e))?;
    crate::executor::apply(&app, &settings).await;
    Ok(())
}

#[derive(Debug, Serialize, Clone)]
pub struct CliDetectResult {
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: Option<String>,
}

/// Identify which install source a path belongs to.
fn identify_source(path: &str) -> String {
    if path.contains(".nvm/") {
        "nvm (Node.js)".to_string()
    } else if path.contains("fnm") {
        "fnm (Node.js)".to_string()
    } else if path.contains(".bun/") {
        "bun".to_string()
    } else if path.contains(".claude/local") {
        "Claude Desktop".to_string()
    } else if path.contains("homebrew") || path.contains("linuxbrew") {
        "Homebrew".to_string()
    } else if path.contains(".npm-global") {
        "npm global".to_string()
    } else if path.contains("/snap/") {
        "snap".to_string()
    } else if path.starts_with("/usr/local") || path.starts_with("/usr/bin") {
        "system PATH".to_string()
    } else {
        "PATH".to_string()
    }
}

#[tauri::command]
pub async fn detect_claude_cli_detailed() -> Result<CliDetectResult, String> {
    let agent = runtimes::usual();
    let Some(path) = runtimes::locate(agent.program()) else {
        log::warn!("{} was not found", agent.name());
        return Ok(CliDetectResult { path: None, version: None, source: None });
    };
    let path = path.to_string_lossy().into_owned();
    let version = runtimes::version(&path).await.ok();
    Ok(CliDetectResult { version, source: Some(identify_source(&path)), path: Some(path) })
}

#[tauri::command]
pub fn detect_claude_cli() -> Option<String> {
    runtimes::locate(runtimes::usual().program()).map(|path| path.to_string_lossy().into_owned())
}
