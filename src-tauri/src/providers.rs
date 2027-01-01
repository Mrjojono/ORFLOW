//! Commands of the interface about what this computer can use. See `agentflow_core::providers`.

use crate::settings;
use agentflow_core::providers::{AgentView, Draft, Providers, View};
use agentflow_core::runtimes::{self, Found};
use tauri::{AppHandle, State};

#[tauri::command]
pub fn list_providers(providers: State<'_, Providers>) -> Result<Vec<View>, String> {
    providers.list()
}

/// Returns its id.
#[tauri::command]
pub async fn save_provider(providers: State<'_, Providers>, draft: Draft) -> Result<String, String> {
    providers.save(draft).await
}

#[tauri::command]
pub async fn remove_provider(providers: State<'_, Providers>, id: String) -> Result<(), String> {
    providers.remove(id).await
}

/// Returns its models.
#[tauri::command]
pub async fn test_provider(providers: State<'_, Providers>, id: String) -> Result<Vec<String>, String> {
    providers.test(&id).await
}

/// A service or an agent.
#[tauri::command]
pub fn turn_integration(providers: State<'_, Providers>, id: String, on: bool) -> Result<(), String> {
    providers.turn(&id, on)
}

#[tauri::command]
pub fn list_runtimes(providers: State<'_, Providers>) -> Result<Vec<AgentView>, String> {
    providers.agents()
}

/// With the path of the settings, or the one that is found.
#[tauri::command]
pub async fn test_runtime(app: AppHandle, id: String) -> Result<Found, String> {
    runtimes::test(&id, &settings::get_settings(app)?.claude_cli_path.unwrap_or_default()).await
}
