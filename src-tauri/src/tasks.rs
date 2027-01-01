//! Commands of the interface about tasks. See `agentflow_core::tasks`.

use crate::executor::engine;
use agentflow_core::{db::RunRow, engine::Engine};
use agentflow_core::projects::check;
use agentflow_core::tasks::{self, Activity, Feedback, State, Task};
use tauri::{AppHandle, State as Managed};

/// The database, for a project that is open.
fn open<'a>(app: &'a AppHandle, project_path: &str) -> Result<Managed<'a, Engine>, String> {
    check(project_path)?;
    engine(app)
}

#[tauri::command]
pub async fn list_tasks(app: AppHandle, project_path: String) -> Result<Vec<Task>, String> {
    tasks::list(&open(&app, &project_path)?.pool, &project_path).await
}

#[tauri::command]
pub async fn add_task(app: AppHandle, project_path: String, title: String, details: String) -> Result<i64, String> {
    tasks::add(&open(&app, &project_path)?.pool, &project_path, &title, &details).await
}

#[tauri::command]
pub async fn edit_task(app: AppHandle, project_path: String, id: i64, title: Option<String>, details: Option<String>) -> Result<(), String> {
    tasks::edit(&open(&app, &project_path)?.pool, &project_path, id, title.as_deref(), details.as_deref()).await
}

#[tauri::command]
pub async fn move_task(app: AppHandle, project_path: String, id: i64, to: State, before: Option<i64>) -> Result<(), String> {
    tasks::place(&open(&app, &project_path)?.pool, &project_path, id, to, before).await
}

#[tauri::command]
pub async fn remove_task(app: AppHandle, project_path: String, id: i64) -> Result<(), String> {
    tasks::remove(&open(&app, &project_path)?.pool, &project_path, id).await
}

#[tauri::command]
pub async fn list_task_runs(app: AppHandle, project_path: String, id: i64) -> Result<Vec<RunRow>, String> {
    tasks::runs(&open(&app, &project_path)?.pool, &project_path, id).await
}

#[tauri::command]
pub async fn list_feedback(app: AppHandle, project_path: String) -> Result<Vec<Feedback>, String> {
    tasks::list_feedback(&open(&app, &project_path)?.pool, &project_path).await
}

#[tauri::command]
pub async fn add_feedback(app: AppHandle, project_path: String, text: String, source: String) -> Result<i64, String> {
    tasks::add_feedback(&open(&app, &project_path)?.pool, &project_path, &text, &source).await
}

#[tauri::command]
pub async fn sort_feedback(app: AppHandle, project_path: String, id: i64, task: Option<i64>, aside: bool) -> Result<(), String> {
    tasks::sort_feedback(&open(&app, &project_path)?.pool, &project_path, id, task, aside).await
}

/// Make a task of it.
#[tauri::command]
pub async fn plan_feedback(app: AppHandle, project_path: String, id: i64) -> Result<i64, String> {
    tasks::plan(&open(&app, &project_path)?.pool, &project_path, id).await
}

#[tauri::command]
pub async fn remove_feedback(app: AppHandle, project_path: String, id: i64) -> Result<(), String> {
    tasks::remove_feedback(&open(&app, &project_path)?.pool, &project_path, id).await
}

#[tauri::command]
pub async fn list_activity(app: AppHandle, project_path: String, limit: u32) -> Result<Vec<Activity>, String> {
    tasks::activity(&open(&app, &project_path)?.pool, &project_path, limit).await
}
