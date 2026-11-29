//! Stats history: biomes seen and fish caught, totalled per day (on the PC's clock) and
//! kept in %APPDATA%\StellarMacro\stats.json, so the Stats tab can show any span.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Day {
    /// Biome starts, by the game's name.
    pub biomes: BTreeMap<String, u32>,
    pub caught: u32,
    /// Got away or failed.
    pub away: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct History {
    /// Days since 1970-01-01 (local time) -> that day's totals.
    pub days: BTreeMap<i64, Day>,
}

/// What the Stats tab gets: every day, and which one is today.
#[derive(Serialize, Clone, Debug)]
pub struct Stats {
    pub today: i64,
    pub days: BTreeMap<i64, Day>,
}

static HISTORY: Mutex<Option<History>> = Mutex::new(None);

fn path() -> PathBuf {
    crate::config::path().with_file_name("stats.json")
}

fn load() -> History {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Change today's totals and save. Never fails loudly: stats are nice to have.
fn update(change: impl FnOnce(&mut Day)) {
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let h = guard.get_or_insert_with(load);
    change(h.days.entry(crate::clock::local_day()).or_default());
    if let Ok(json) = serde_json::to_string(h) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

pub fn biome(name: &str) {
    let name = crate::webhook::pretty_biome(name);
    update(|d| *d.biomes.entry(name).or_default() += 1);
}

pub fn caught() {
    update(|d| d.caught += 1);
}

pub fn got_away() {
    update(|d| d.away += 1);
}

pub fn get() -> Stats {
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    let h = guard.get_or_insert_with(load);
    Stats { today: crate::clock::local_day(), days: h.days.clone() }
}
