mod agent_manager;
mod error_log;
mod executor;
mod git_watcher;
mod pipeline_engine;
mod project_manager;
mod providers;
mod secrets;
mod settings;
mod tasks;
mod updates;

use agentflow_core::{db, engine::Engine, process, providers::Providers, triggers::Triggers};
use std::sync::{Arc, Mutex};
use tauri::Manager;
use tauri_plugin_log::{Target, TargetKind};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .manage(Mutex::new(git_watcher::WatcherState { _watcher: None }))
        .invoke_handler(tauri::generate_handler![
            // Agent CRUD
            agent_manager::list_agents,
            agent_manager::read_agent,
            agent_manager::write_agent,
            agent_manager::delete_agent,
            agent_manager::create_agent,
            // Pipeline CRUD
            pipeline_engine::list_node_types,
            pipeline_engine::list_pipelines,
            pipeline_engine::read_pipeline,
            pipeline_engine::save_pipeline,
            pipeline_engine::delete_pipeline,
            pipeline_engine::generate_pipeline,
            pipeline_engine::upgrade_pipeline,
            pipeline_engine::import_pipeline_file,
            pipeline_engine::export_pipeline_file,
            // Executor
            executor::start_run,
            executor::cancel_run,
            executor::pause_run,
            executor::stop_step,
            executor::get_step_result,
            executor::list_triggers,
            executor::set_trigger,
            executor::respond_to_approval,
            executor::list_live_runs,
            executor::get_past_run,
            executor::get_logs_size,
            executor::list_run_history,
            executor::search_runs,
            executor::list_budgets,
            executor::set_project_budget,
            executor::get_run_details,
            executor::resume_run,
            executor::get_usage_stats,
            executor::estimate_run,
            // Project management
            project_manager::open_project,
            project_manager::trust_project,
            project_manager::get_policy,
            project_manager::set_policy,
            project_manager::get_brief,
            project_manager::set_brief,
            project_manager::init_project,
            project_manager::get_recent_projects,
            project_manager::add_recent_project,
            project_manager::remove_recent_project,
            project_manager::detect_project_from_cwd,
            // Tasks
            tasks::list_tasks,
            tasks::add_task,
            tasks::edit_task,
            tasks::move_task,
            tasks::remove_task,
            tasks::list_task_runs,
            tasks::list_feedback,
            tasks::add_feedback,
            tasks::sort_feedback,
            tasks::plan_feedback,
            tasks::remove_feedback,
            tasks::list_activity,
            // Settings
            settings::get_settings,
            settings::save_settings,
            settings::detect_claude_cli,
            settings::detect_claude_cli_detailed,
            // What this computer can use
            providers::list_providers,
            providers::save_provider,
            providers::remove_provider,
            providers::test_provider,
            providers::turn_integration,
            providers::list_runtimes,
            providers::test_runtime,
            // File watcher
            git_watcher::start_watching,
            git_watcher::stop_watching,
            // New versions of the app
            updates::check_update,
            updates::download_update,
            updates::install_update,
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
            let data_dir = app.path().app_data_dir()?;
            let providers = Providers::new(data_dir.clone());
            app.manage(providers.clone());
            tauri::async_runtime::block_on(async move {
                match db::open(&data_dir).await {
                    Ok(pool) => {
                        let window = Arc::new(executor::Window(handle.clone()));
                        let engine = Engine::new(pool, window.clone(), Some(data_dir.join("runs"))).with_providers(providers);
                        if let Err(e) = engine.recover().await {
                            log::error!("{}", e);
                        }
                        let triggers = Triggers::new(engine.clone(), window, data_dir);
                        if let Err(e) = triggers.load().await {
                            log::error!("{}", e);
                        }
                        handle.manage(engine);
                        handle.manage(triggers.clone());
                        match settings::get_settings(handle.clone()) {
                            Ok(settings) => executor::apply(&handle, &settings).await,
                            Err(e) => log::error!("{}", e),
                        }
                        // Once the settings are known: they say where the CLI is
                        tauri::async_runtime::spawn(triggers.watch_over());
                    }
                    Err(e) => {
                        log::error!("Failed to initialize database: {}", e);
                        handle.manage(executor::NoEngine(e));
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
