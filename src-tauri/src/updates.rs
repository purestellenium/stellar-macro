//! Updating from GitHub Releases (Tauri's updater plugin).
//!
//! Release builds check a little after launch and then every few hours. When a newer
//! version is published, the window shows an Update button. Installing downloads it,
//! checks its signature against the public key in tauri.conf.json, runs the installer
//! and restarts. The manifest (latest.json) and signed installer come from the release
//! workflow (.github/workflows/release.yml); drafts are never offered.

use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

/// The newer version found, if any (e.g. "0.2.0").
#[derive(Default)]
pub struct Available(pub Mutex<Option<String>>);

/// Starts the background checks (release builds only: a dev build has nothing to compare).
pub fn spawn(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
                eprintln!("update check failed: {e}");
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

async fn check(app: &AppHandle) -> Result<Option<String>, String> {
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let version = update.map(|u| u.version);
    *app.state::<Available>().0.lock().unwrap() = version.clone();
    let _ = app.emit("update", &version);
    Ok(version)
}

/// Check now (the Credits tab's button): the newer version, or None if up to date.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    check(&app).await.map_err(|e| format!("Couldn't check for updates: {e}"))
}

#[tauri::command]
pub fn update_available(app: AppHandle) -> Option<String> {
    app.state::<Available>().0.lock().unwrap().clone()
}

/// Download, verify and install the latest version, then restart.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("stellar macro is already up to date.")?;
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| format!("Couldn't download the update: {e}"))?;
    // say "Macro stopped" and let go of the game before the installer closes the app
    let engine = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || engine.state::<crate::engine::Engine>().farewell()).await;
    update.install(bytes).map_err(|e| format!("Couldn't install the update: {e}"))?;
    // Windows closes the app itself to run the installer; restart in case it didn't.
    app.restart();
}
