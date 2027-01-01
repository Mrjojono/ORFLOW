//! Commands of the interface about pipelines. See `agentflow_core::pipelines`.

use agentflow_core::nodes::{self, Manifest};
use agentflow_core::formats::{self, Upgrade};
use agentflow_core::pipelines::{self, Pipeline, PipelineInfo, SavedPipeline};
use agentflow_core::providers::Providers;
use agentflow_core::runtimes;
use tauri_plugin_dialog::DialogExt;

/// Everything the interface needs to show the kinds of steps, and to let the user set them up.
#[tauri::command]
pub fn list_node_types() -> Vec<&'static Manifest> {
    nodes::all().iter().map(|kind| kind.manifest()).collect()
}

#[tauri::command]
pub fn list_pipelines(project_path: String) -> Result<Vec<PipelineInfo>, String> {
    pipelines::list_pipelines(project_path)
}

#[tauri::command]
pub fn read_pipeline(path: String) -> Result<Pipeline, String> {
    pipelines::read_pipeline(path)
}

#[tauri::command]
pub fn save_pipeline(project_path: String, pipeline: Pipeline, path: Option<String>) -> Result<SavedPipeline, String> {
    pipelines::save_pipeline(project_path, pipeline, path)
}

#[tauri::command]
pub fn delete_pipeline(project_path: String, path: String) -> Result<(), String> {
    pipelines::delete_pipeline(project_path, path)
}

#[tauri::command]
pub async fn generate_pipeline(
    providers: tauri::State<'_, Providers>,
    prompt: String,
    cli_path: String,
    project_path: String,
) -> Result<Pipeline, String> {
    let agent = runtimes::usual();
    providers.check_on(agent.id(), agent.name())?;
    pipelines::generate_pipeline(prompt, cli_path, project_path).await
}

#[tauri::command]
pub fn upgrade_pipeline(pipeline: Pipeline, answer: Option<String>) -> Upgrade {
    formats::upgrade(pipeline, answer.as_deref())
}

/// Files outside the projects are only reached through a window of the system: the
/// interface never gives their path.
#[tauri::command]
pub async fn import_pipeline_file(app: tauri::AppHandle) -> Result<Option<serde_json::Value>, String> {
    let Some(file) = app.dialog().file().add_filter("Pipeline JSON", &["json"]).blocking_pick_file() else {
        return Ok(None);
    };
    pipelines::read_outside(&file.into_path().map_err(|e| e.to_string())?).map(Some)
}

/// Returns false if the user changed their mind.
#[tauri::command]
pub async fn export_pipeline_file(app: tauri::AppHandle, project_path: String, pipeline: Pipeline) -> Result<bool, String> {
    let pipeline = pipelines::for_export(&project_path, pipeline)?;
    let dialog = app.dialog().file().add_filter("Pipeline JSON", &["json"]);
    let Some(file) = dialog.set_file_name(pipelines::file_name_for(&pipeline)).blocking_save_file() else {
        return Ok(false);
    };
    pipelines::write_outside(&file.into_path().map_err(|e| e.to_string())?, &pipeline)?;
    Ok(true)
}
