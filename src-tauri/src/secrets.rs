//! Commands of the interface about secrets. See `agentflow_core::secrets`.

use agentflow_core::secrets;

#[tauri::command]
pub fn list_secrets(project_path: String) -> Result<Vec<String>, String> {
    secrets::list_secrets(project_path)
}

#[tauri::command]
pub async fn set_secret(project_path: String, key: String, value: String) -> Result<(), String> {
    secrets::set_secret(project_path, key, value).await
}

#[tauri::command]
pub async fn delete_secret(project_path: String, key: String) -> Result<(), String> {
    secrets::delete_secret(project_path, key).await
}
