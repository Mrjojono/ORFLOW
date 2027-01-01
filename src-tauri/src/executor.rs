//! Commands of the interface about runs. See `agentflow_core::engine`.

use agentflow_core::db;
use agentflow_core::engine::{estimate_run as estimate, Answer, Engine, Events, Request, RunEstimate, RunView};
use crate::settings::AppSettings;
use agentflow_core::how::How;
use agentflow_core::pipelines::{Pipeline, Sample};
use agentflow_core::triggers::{TriggerView, Triggers};
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager, State};

/// Shows the events of the engine in the window.
pub struct Window(pub AppHandle);

impl Events for Window {
    fn send(&self, name: &str, payload: serde_json::Value) {
        let _ = self.0.emit(name, payload);
    }
}

/// Why there is no engine.
pub struct NoEngine(pub String);

fn engine(app: &AppHandle) -> Result<State<'_, Engine>, String> {
    app.try_state::<Engine>().ok_or_else(|| {
        app.try_state::<NoEngine>().map_or_else(|| "Database not available".into(), |why| why.0.clone())
    })
}

#[tauri::command]
pub async fn start_run(
    app: AppHandle,
    pipeline: Pipeline,
    inputs: HashMap<String, String>,
    claude_cli_path: String,
    project_path: String,
    how: Option<How>,
) -> Result<String, String> {
    let how = how.unwrap_or_default();
    engine(&app)?.start(Request { pipeline, inputs, cli_path: claude_cli_path, project_path, how }).await
}

#[tauri::command]
pub async fn resume_run(
    app: AppHandle,
    original_run_id: String,
    on_screen: Option<Pipeline>,
    claude_cli_path: String,
    project_path: String,
) -> Result<String, String> {
    engine(&app)?.resume(&original_run_id, on_screen, claude_cli_path, project_path).await
}

#[tauri::command]
pub async fn cancel_run(app: AppHandle, run_id: String) -> Result<(), String> {
    engine(&app)?.cancel(&run_id).await
}

#[tauri::command]
pub async fn pause_run(app: AppHandle, run_id: String, paused: bool) -> Result<(), String> {
    engine(&app)?.pause(&run_id, paused).await
}

/// Stop one step, and nothing else. `again`: to start it over.
#[tauri::command]
pub async fn stop_step(app: AppHandle, run_id: String, node_id: String, again: bool) -> Result<(), String> {
    engine(&app)?.stop_step(&run_id, &node_id, again).await
}

/// What a step gave in a run, to keep it as test data.
#[tauri::command]
pub async fn get_step_result(app: AppHandle, run_id: String, node_id: String) -> Result<Sample, String> {
    db::get_step_result(&engine(&app)?.pool, &run_id, &node_id).await
}

fn triggers(app: &AppHandle) -> Result<State<'_, Triggers>, String> {
    engine(app)?; // says why there is none
    app.try_state::<Triggers>().ok_or_else(|| "The app is still starting".into())
}

/// Pipelines that may start by themselves, in every project.
#[tauri::command]
pub fn list_triggers(app: AppHandle) -> Result<Vec<TriggerView>, String> {
    Ok(triggers(&app)?.list())
}

#[tauri::command]
pub async fn set_trigger(app: AppHandle, project_path: String, pipeline_id: String, on: bool) -> Result<(), String> {
    triggers(&app)?.set(&project_path, &pipeline_id, on).await
}

/// What the settings change here. Results are cleaned aside: it can take a while.
pub async fn apply(app: &AppHandle, settings: &AppSettings) {
    let Ok(engine) = engine(app) else { return };
    engine.set_limit(settings.max_runs).await;
    if let Some(triggers) = app.try_state::<Triggers>() {
        triggers.set_cli_path(settings.claude_cli_path.as_deref());
    }
    if let Some(days) = settings.keep_days {
        let engine = Engine::clone(&engine);
        tauri::async_runtime::spawn(async move {
            if let Err(e) = engine.clean(days).await {
                log::error!("Old results were not deleted: {}", e);
            }
        });
    }
}

pub async fn interrupt(app: &AppHandle) {
    if let Ok(engine) = engine(app) {
        engine.interrupt().await;
    }
}

#[tauri::command]
pub async fn respond_to_approval(
    app: AppHandle,
    run_id: String,
    request_id: String,
    approved: bool,
    comment: Option<String>,
) -> Result<(), String> {
    engine(&app)?.answer(&run_id, &request_id, Answer { approved, comment: comment.unwrap_or_default() }).await
}

#[tauri::command]
pub async fn list_live_runs(app: AppHandle) -> Result<Vec<RunView>, String> {
    Ok(engine(&app)?.live().await)
}

#[tauri::command]
pub async fn get_past_run(app: AppHandle, run_id: String) -> Result<RunView, String> {
    engine(&app)?.past(&run_id).await
}

#[tauri::command]
pub async fn get_logs_size(app: AppHandle) -> Result<u64, String> {
    Ok(engine(&app)?.logs_size())
}

#[tauri::command]
pub async fn list_run_history(app: AppHandle, project_path: Option<String>, limit: Option<u32>) -> Result<Vec<db::RunRow>, String> {
    db::list_runs(&engine(&app)?.pool, project_path.as_deref(), limit.unwrap_or(50)).await
}

#[tauri::command]
pub async fn get_run_details(
    app: AppHandle,
    run_id: String,
) -> Result<(db::RunRow, Vec<db::RunStepRow>, Vec<db::ApprovalRow>), String> {
    let engine = engine(&app)?;
    let run = db::get_run(&engine.pool, &run_id).await?.ok_or("Run not found")?;
    let steps = db::get_run_steps(&engine.pool, &run_id).await?;
    let approvals = db::get_approvals(&engine.pool, &run_id).await?;
    Ok((run, steps, approvals))
}

#[tauri::command]
pub async fn get_usage_stats(app: AppHandle, project_path: Option<String>) -> Result<db::UsageStats, String> {
    db::get_usage_stats(&engine(&app)?.pool, project_path.as_deref()).await
}

#[tauri::command]
pub async fn estimate_run(app: AppHandle, pipeline: Pipeline, project_path: String, how: Option<How>) -> Result<RunEstimate, String> {
    estimate(&engine(&app)?.pool, &pipeline, &how.unwrap_or_default(), &project_path).await
}
