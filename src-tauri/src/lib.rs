mod clock;
mod config;
mod engine;
mod fishing;
mod logs;
mod merchant;
mod parse;
mod rejoin;
mod stats;
mod updates;
mod webhook;

use config::Config;
use engine::{Engine, Status};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

/// The app-wide hotkeys (F1, F2), held for as long as the app runs.
struct HotKeys(#[allow(dead_code)] Vec<fishing::screen::HotKey>);

#[derive(Serialize)]
struct BiomeInfo {
    name: &'static str,
    color: String,
    default: config::Notify,
    /// Always @everyone; not changeable.
    locked: bool,
}

#[tauri::command]
fn biomes() -> Vec<BiomeInfo> {
    config::BIOMES
        .iter()
        .map(|b| BiomeInfo { name: b.name, color: format!("#{:06x}", b.color), default: b.default, locked: config::pings_everyone(b.name) })
        .collect()
}

#[derive(Serialize)]
struct MerchantInfo {
    name: &'static str,
    title: &'static str,
    color: String,
    auto_buy: bool,
}

#[tauri::command]
fn merchants() -> Vec<MerchantInfo> {
    merchant::MERCHANTS
        .iter()
        .map(|m| MerchantInfo { name: m.name, title: m.title, color: format!("#{:06x}", m.color), auto_buy: m.auto_buy })
        .collect()
}

/// The biomes the Biome Selector can pick: (biome, its Drive).
#[tauri::command]
fn drives() -> Vec<(&'static str, &'static str)> {
    fishing::DRIVES.iter().map(|(b, d, _)| (*b, *d)).collect()
}

/// What auto merchant can buy, as named in the shop.
#[tauri::command]
fn merchant_items() -> &'static [&'static str] {
    fishing::MERCHANT_ITEMS
}

#[tauri::command]
fn get_config(engine: State<Engine>) -> Config {
    engine.shared.lock().unwrap().config.clone()
}

#[tauri::command]
fn save_config(engine: State<Engine>, app: AppHandle, config: Config) -> Result<Config, String> {
    let saved = config::save(config)?;
    if saved.clickless {
        // clickless from now on: fishing stops and anything queued is dropped
        engine.set_fishing(&app, false)?;
    }
    let mut s = engine.shared.lock().unwrap();
    if saved.clickless {
        s.rejoin = None;
        s.chores.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    s.config = saved.clone();
    // a cleared webhook can't keep running
    if s.status.running
        && (!config::valid_webhook(&saved.webhook_url) || config::valid_private_server(&saved.private_server).is_err())
    {
        s.status.running = false;
        s.status.started_at = None;
        let _ = app.emit("status", &s.status);
    }
    Ok(saved)
}

/// Why a private server link is invalid, or None if it's fine.
#[tauri::command]
fn check_private_server(url: String) -> Option<String> {
    let url: String = url.split_whitespace().collect();
    config::valid_private_server(&url).err().map(String::from)
}

#[tauri::command]
fn get_stats() -> stats::Stats {
    stats::get()
}

#[tauri::command]
fn get_status(engine: State<Engine>) -> Status {
    engine.snapshot()
}

#[tauri::command]
fn set_running(engine: State<Engine>, app: AppHandle, on: bool) -> Result<Status, String> {
    engine.set_running(&app, on)
}

#[tauri::command]
fn set_fishing(engine: State<Engine>, app: AppHandle, on: bool) -> Result<Status, String> {
    engine.set_fishing(&app, on)
}

/// Opens the walking routes folder in Explorer, writing out any missing route first.
#[tauri::command]
fn open_routes() -> Result<(), String> {
    fishing::route::ensure_files().map_err(|e| e.to_string())?;
    std::process::Command::new("explorer").arg(fishing::route::dir()).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens a web page (the Credits links) in the default browser. Only https links.
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("Not a web link".into());
    }
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The Stop button: post "Macro stopped" if running, then close the app.
#[tauri::command]
async fn quit(app: AppHandle) -> Result<(), String> {
    // waits for Discord (a few seconds at most), so keep it off the async runtime
    tauri::async_runtime::spawn_blocking(move || app.state::<Engine>().quit(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn test_webhook(engine: State<'_, Engine>, url: String, user_id: String) -> Result<(), String> {
    let url: String = url.split_whitespace().collect();
    if !config::valid_webhook(&url) {
        return Err("That doesn't look like a Discord webhook URL.".into());
    }
    let user_id: String = user_id.chars().filter(|c| c.is_ascii_digit()).collect();
    let server = engine.shared.lock().unwrap().config.private_server.clone();
    let mut post = webhook::Post::new(&url, "Test", "Webhook test", webhook::AURA)
        .description("stellar macro alerts will be posted here.")
        .join("Join server", &server);
    if !user_id.is_empty() {
        post = post.ping(webhook::mention(&user_id));
    }
    let webhooks = engine.webhooks.clone();
    tauri::async_runtime::spawn_blocking(move || webhooks.send_wait(post))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = Engine::new(config::load());
    let shared = engine.shared.clone();
    let webhooks = engine.webhooks.clone();
    tauri::Builder::default()
        .manage(engine)
        .manage(updates::Available::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            // The window starts hidden and the page shows it once drawn (no blank flash).
            // In case the page never does, show it anyway after a moment.
            let fallback = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                if let Some(w) = fallback.get_webview_window("main") {
                    let _ = w.show();
                }
            });
            let (s, w, h) = (shared.clone(), webhooks.clone(), handle.clone());
            std::thread::Builder::new()
                .name("watcher".into())
                .spawn(move || Engine::watch(s, w, h))?;
            // F1 starts the macro and F2 pauses it, from any window
            let (h_start, h_pause) = (handle.clone(), handle.clone());
            let keys: Vec<fishing::screen::HotKey> = [
                fishing::screen::hotkey(0x70, move || {
                    let engine = h_start.state::<Engine>();
                    if let Err(e) = engine.set_running(&h_start, true) {
                        engine.note(&h_start, "macro", format!("F1 couldn't start: {e}"));
                    }
                }),
                fishing::screen::hotkey(0x71, move || {
                    let _ = h_pause.state::<Engine>().set_running(&h_pause, false);
                }),
            ]
            .into_iter()
            .flatten()
            .collect();
            app.manage(HotKeys(keys));
            let (s3, w3, h3) = (shared.clone(), webhooks.clone(), handle.clone());
            std::thread::Builder::new()
                .name("chores".into())
                .spawn(move || engine::watch_chores(s3, w3, h3))?;
            updates::spawn(handle.clone());
            let (s2, w2, h2) = (shared.clone(), webhooks.clone(), handle.clone());
            std::thread::Builder::new()
                .name("rejoin".into())
                .spawn(move || engine::watch_rejoin(s2, w2, h2))?;
            std::thread::Builder::new()
                .name("merchants".into())
                .spawn(move || engine::watch_merchants(shared, webhooks, handle))?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            biomes, merchants, merchant_items, drives, get_config, save_config, check_private_server, get_status, set_running, set_fishing, quit, open_routes,
            test_webhook, get_stats, open_link, updates::update_available, updates::check_update, updates::install_update
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // "Macro stopped" if it was running, let go of any key fishing holds,
                // and give Roblox its merchant animations back.
                app.state::<Engine>().farewell();
                if let Some(path) = merchant::db_path() {
                    let _ = merchant::unblock(&path);
                }
            }
        });
}
