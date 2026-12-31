// `run` is compiled out of tests (see `AppHandle` in executor.rs), which leaves its commands unused.
#![cfg_attr(test, allow(dead_code, unused_imports))]

mod agent_manager;
mod db;
mod error_log;
pub mod executor;
mod files;
mod git_watcher;
pub mod graph;
pub mod pipeline_engine;
mod policy;
mod process;
mod project_manager;
pub mod runner;
mod secrets;
mod settings;
mod shell;
mod text;

use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_log::{Target, TargetKind};
use tokio::sync::Mutex as TokioMutex;

#[cfg(not(test))]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Mutex::new(git_watcher::WatcherState { _watcher: None }))
        .manage(TokioMutex::new(executor::ExecutorState::new()))
        .invoke_handler(tauri::generate_handler![
            // Agent CRUD
            agent_manager::list_agents,
            agent_manager::read_agent,
            agent_manager::write_agent,
            agent_manager::delete_agent,
            agent_manager::create_agent,
            // Pipeline CRUD
            pipeline_engine::list_pipelines,
            pipeline_engine::read_pipeline,
            pipeline_engine::save_pipeline,
            pipeline_engine::delete_pipeline,
            pipeline_engine::generate_pipeline,
            pipeline_engine::modernize_pipeline,
            pipeline_engine::import_pipeline_file,
            pipeline_engine::export_pipeline_file,
            // Executor
            executor::start_run,
            executor::cancel_run,
            executor::respond_to_approval,
            executor::get_run_state,
            executor::list_run_history,
            executor::get_run_details,
            executor::resume_run,
            executor::get_cost_summary,
            executor::get_usage_stats,
            executor::get_avg_ai_cost,
            executor::estimate_run,
            // Project management
            project_manager::open_project,
            project_manager::trust_project,
            project_manager::get_policy,
            project_manager::set_policy,
            project_manager::init_project,
            project_manager::get_recent_projects,
            project_manager::add_recent_project,
            project_manager::remove_recent_project,
            project_manager::detect_project_from_cwd,
            // Settings
            settings::get_settings,
            settings::save_settings,
            settings::detect_claude_cli,
            settings::detect_claude_cli_detailed,
            // File watcher
            git_watcher::start_watching,
            git_watcher::stop_watching,
            // Secrets
            secrets::list_secrets,
            secrets::set_secret,
            secrets::delete_secret,
            // Error log
            error_log::get_error_log,
            error_log::get_full_log,
            error_log::get_log_path,
            error_log::clear_error_log,
        ])
        .setup(|app| {
            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log::LevelFilter::Info)
                    .targets([
                        Target::new(TargetKind::Stdout),
                        Target::new(TargetKind::LogDir { file_name: Some(error_log::LOG_FILE.into()) }),
                    ])
                    .build(),
            )?;

            // Initialize SQLite pool
            let handle = app.handle().clone();
            tauri::async_runtime::block_on(async move {
                match db::init_pool(&handle).await {
                    Ok(pool) => {
                        handle.manage(pool);
                    }
                    Err(e) => {
                        log::error!("Failed to initialize database: {}", e);
                    }
                }
            });

            quit_on_signal(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(executor::interrupt(app));
                process::stop_all();
            }
        });
}

/// Logging out or Ctrl+C in a terminal must also stop the commands of a run.
#[cfg(not(test))]
fn quit_on_signal(app: tauri::AppHandle) {
    #[cfg(unix)]
    tauri::async_runtime::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};
        let kinds = [SignalKind::interrupt(), SignalKind::terminate(), SignalKind::hangup()];
        let [Ok(mut int), Ok(mut term), Ok(mut hup)] = kinds.map(signal) else { return };
        tokio::select! {
            _ = int.recv() => {}
            _ = term.recv() => {}
            _ = hup.recv() => {}
        }
        app.exit(0);
    });
    #[cfg(not(unix))]
    let _ = app;
}
