//! New versions of the app: looked for, downloaded, then installed, each time the user says so.
//!
//! The window has no right on the updater: it only asks here. What is downloaded must be signed
//! with the key whose public part is in `tauri.conf.json`, for the version that was announced.

use crate::executor;
use agentflow_core::process;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::utils::{config::BundleType, platform::bundle_type};
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

/// Nothing received for so long: the download is given up.
const SILENCE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Updates(Mutex<Progress>);

#[derive(Default)]
enum Progress {
    #[default]
    Nothing,
    Found(Update),
    Ready(Update, Arc<Vec<u8>>),
    /// Only a restart is missing.
    Installed,
}

#[derive(Serialize)]
pub struct NewVersion {
    version: String,
    notes: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Check {
    /// This copy of the app cannot be updated from here.
    Off { why: String },
    Latest,
    Found(NewVersion),
}

/// The list of versions to read. Betas have their own, next to the one of the config, where
/// final versions are added too: a beta is followed by what comes after it.
fn list_for(version: &str, list: &Url) -> Url {
    let is_beta = version.split('+').next().is_some_and(|v| v.contains('-'));
    if !is_beta {
        return list.clone();
    }
    list.join("beta.json").unwrap_or_else(|_| list.clone())
}

fn why_off(key: &str, bundle: Option<BundleType>, in_image: bool) -> Option<&'static str> {
    match bundle {
        // Without an installer, the updater would write over the program itself
        None => Some("This copy was built from the source: update it with git."),
        Some(BundleType::AppImage) if !in_image => Some("This AppImage was extracted: download the new one."),
        _ if key.trim().is_empty() => Some("This copy was built without a key to check updates."),
        _ => None,
    }
}

/// Tauri only knows about AppImages on Linux.
#[cfg(target_os = "linux")]
fn in_image(app: &AppHandle) -> bool {
    app.env().appimage.is_some()
}

#[cfg(not(target_os = "linux"))]
fn in_image(_: &AppHandle) -> bool {
    false
}

/// One of the settings of the updater, in `tauri.conf.json`.
fn setting<'a>(app: &'a AppHandle, name: &str) -> Option<&'a serde_json::Value> {
    app.config().plugins.0.get("updater")?.get(name)
}

#[tauri::command]
pub async fn check_update(app: AppHandle, updates: State<'_, Updates>) -> Result<Check, String> {
    let key = setting(&app, "pubkey").and_then(|k| k.as_str()).unwrap_or_default();
    if let Some(why) = why_off(key, bundle_type(), in_image(&app)) {
        return Ok(Check::Off { why: why.into() });
    }
    let Ok(mut progress) = updates.0.try_lock() else {
        return Err("An update is already in progress".into());
    };
    if matches!(*progress, Progress::Installed) {
        return Err("An update is installed: restart the app".into());
    }
    let list = setting(&app, "endpoints")
        .and_then(|e| e.get(0)?.as_str())
        .and_then(|e| Url::parse(e).ok())
        .ok_or("There is no address to look for updates")?;
    let version = app.package_info().version.to_string();
    let closing = app.clone();
    let found = app
        .updater_builder()
        .endpoints(vec![list_for(&version, &list)])
        .map_err(told)?
        .timeout(Duration::from_secs(20))
        .configure_client(|client| client.connect_timeout(Duration::from_secs(15)).read_timeout(SILENCE))
        // Windows leaves without `RunEvent::Exit`
        .on_before_exit(move || {
            tauri::async_runtime::block_on(executor::interrupt(&closing));
            process::stop_all();
            closing.cleanup_before_exit();
        })
        .build()
        .map_err(told)?
        .check()
        .await
        .map_err(told)?;
    let Some(update) = found else {
        *progress = Progress::Nothing;
        return Ok(Check::Latest);
    };
    let new = NewVersion { version: update.version.clone(), notes: update.body.clone() };
    // What is downloaded is kept, unless there is something else
    if !matches!(&*progress, Progress::Ready(ready, _) if ready.signature == update.signature) {
        *progress = Progress::Found(update);
    }
    Ok(Check::Found(new))
}

/// Download and check what was found. Nothing is installed: runs go on.
#[tauri::command]
pub async fn download_update(app: AppHandle, updates: State<'_, Updates>) -> Result<(), String> {
    let Ok(mut progress) = updates.0.try_lock() else {
        return Err("An update is already in progress".into());
    };
    let update = match &*progress {
        Progress::Found(update) => update.clone(),
        Progress::Ready(..) | Progress::Installed => return Ok(()),
        Progress::Nothing => return Err("Look for updates first".into()),
    };
    let (mut received, mut shown) = (0usize, None);
    let bytes = update
        .download(
            |size, total| {
                received += size;
                let percent = total.filter(|t| *t > 0).map(|t| (received as u64 * 100 / t).min(100));
                if percent.is_some() && percent != shown {
                    shown = percent;
                    let _ = app.emit("update-progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(told)?;
    *progress = Progress::Ready(update, Arc::new(bytes));
    Ok(())
}

/// Install what was downloaded, then restart. `stop_runs`: the user knows that it stops them.
/// Returns false if it is installed but a run started meanwhile: ask again to restart.
#[tauri::command]
pub async fn install_update(app: AppHandle, updates: State<'_, Updates>, stop_runs: bool) -> Result<bool, String> {
    let Ok(mut progress) = updates.0.try_lock() else {
        return Err("An update is already in progress".into());
    };
    let may_stop = |app: AppHandle| async move { stop_runs || !executor::has_runs(&app).await };
    if !may_stop(app.clone()).await {
        return Err("A run is in progress: it would be stopped".into());
    }
    match &*progress {
        Progress::Ready(update, bytes) => {
            log::info!("Installing version {}", update.version);
            let (update, bytes) = (update.clone(), bytes.clone());
            // It can wait for a password, and on Windows it ends the app
            tauri::async_runtime::spawn_blocking(move || update.install(bytes.as_slice())).await.map_err(|e| e.to_string())?.map_err(told)?;
            *progress = Progress::Installed;
        }
        Progress::Installed => {}
        _ => return Err("Download the update first".into()),
    }
    if !may_stop(app.clone()).await {
        return Ok(false);
    }
    app.request_restart();
    Ok(true)
}

fn told(error: tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error;
    log::warn!("Update: {error}");
    match error {
        Error::ReleaseNotFound => "The list of versions could not be read".into(),
        Error::Reqwest(_) | Error::Network(_) => "The server of updates could not be reached".into(),
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => "The new version does not exist for this computer".into(),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            "The signature of the update is not right: nothing was installed".into()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(version: &str) -> String {
        list_for(version, &Url::parse("https://example.com/updates/stable.json").unwrap()).to_string()
    }

    #[test]
    fn a_beta_follows_betas_and_a_final_version_does_not() {
        assert_eq!(list("0.3.0"), "https://example.com/updates/stable.json");
        assert_eq!(list("0.3.0-beta.1"), "https://example.com/updates/beta.json");
        // A build number is not a beta
        assert_eq!(list("0.3.0+linux-x64"), "https://example.com/updates/stable.json");
    }

    #[test]
    fn only_an_installed_copy_with_a_key_can_be_updated() {
        assert!(why_off("key", None, false).unwrap().contains("source"));
        assert!(why_off("key", Some(BundleType::AppImage), false).unwrap().contains("extracted"));
        assert!(why_off(" ", Some(BundleType::Deb), false).unwrap().contains("key"));
        assert!(why_off("key", Some(BundleType::AppImage), true).is_none());
        assert!(why_off("key", Some(BundleType::Deb), false).is_none());
    }

    /// The real config: a key or nothing, never something that only looks like one.
    #[test]
    fn the_config_reads_lists_of_the_fork_and_asks_for_signed_versions() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["endpoints"][0], "https://github.com/Mrjojono/agent-flow/releases/download/updates/stable.json");
        assert_eq!(updater["requireSignedVersion"], true);
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
        assert!(updater["pubkey"].is_string());
    }
}
