//! Finds and follows the newest Roblox client log.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The tray icon writes its own player log; skip it until a game joins in it.
const TRAY_MARK: &[u8] = b"AppState/TrayMode";
const GAME_MARK: &[u8] = b"! Joining game";
/// A newer log only replaces the current one once the current one is this quiet
/// (two clients' write times can flip-flop).
const STUB_QUIET: Duration = Duration::from_secs(10);
const RELIST_EVERY: Duration = Duration::from_secs(2);
/// How much of an existing log to read back for the current state on start.
const BACKFILL: u64 = 512 * 1024;

pub fn log_dirs() -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return vec![];
    };
    let mut dirs = vec![local.join("Roblox").join("logs")];
    // Microsoft Store Roblox
    if let Ok(entries) = fs::read_dir(local.join("Packages")) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("ROBLOXCORPORATION.ROBLOX") {
                dirs.push(e.path().join("LocalState").join("logs"));
            }
        }
    }
    dirs.into_iter().filter(|d| d.is_dir()).collect()
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn ctime(p: &Path) -> SystemTime {
    fs::metadata(p).and_then(|m| m.created()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A tray-only log with no game in it.
fn is_tray_log(p: &Path) -> bool {
    let Ok(mut f) = File::open(p) else { return false };
    let mut head = vec![0; 8192];
    let n = f.read(&mut head).unwrap_or(0);
    if !contains(&head[..n], TRAY_MARK) {
        return false;
    }
    let mut rest = Vec::new();
    let _ = f.read_to_end(&mut rest);
    head.truncate(n);
    head.extend(rest);
    !contains(&head, GAME_MARK)
}

/// Player logs (not crash-handler ones), newest first.
pub fn player_logs() -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = log_dirs()
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.ends_with(".log") && n.contains("_Player_") && !n.contains("CrashHandler")
        })
        .map(|e| (mtime(&e.path()), e.path()))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Switch from `current` to `latest`?
fn moved_on(latest: &Path, current: Option<&Path>) -> bool {
    let Some(current) = current else { return true };
    if latest == current {
        return false;
    }
    if !current.exists() || ctime(latest) > ctime(current) {
        return true;
    }
    mtime(current).elapsed().unwrap_or_default() > STUB_QUIET
}

pub enum Chunk {
    /// Switched to a new log. `backfill` holds lines from before we started
    /// following it, for working out the current state without alerting.
    NewLog { path: PathBuf, backfill: Vec<String> },
    Lines(Vec<String>),
}

pub struct Follower {
    path: Option<PathBuf>,
    pos: u64,
    partial: String,
    listed: Option<Instant>,
    started: SystemTime,
    /// Logs known to hold a game (not tray-only), so they aren't re-read.
    game_logs: HashSet<PathBuf>,
}

impl Follower {
    pub fn new() -> Self {
        Self { path: None, pos: 0, partial: String::new(), listed: None, started: SystemTime::now(), game_logs: HashSet::new() }
    }

    /// New complete lines since the last poll.
    pub fn poll(&mut self) -> Vec<Chunk> {
        let mut out = Vec::new();
        if self.listed.is_none_or(|t| t.elapsed() >= RELIST_EVERY) {
            self.listed = Some(Instant::now());
            if let Some(latest) = self.newest_log() {
                if moved_on(&latest, self.path.as_deref()) {
                    out.push(self.switch(latest));
                }
            }
        }
        let lines = self.read_new();
        if !lines.is_empty() {
            out.push(Chunk::Lines(lines));
        }
        out
    }

    fn newest_log(&mut self) -> Option<PathBuf> {
        for p in player_logs() {
            if self.game_logs.contains(&p) || !is_tray_log(&p) {
                self.game_logs.insert(p.clone());
                return Some(p);
            }
        }
        None
    }

    fn switch(&mut self, path: PathBuf) -> Chunk {
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        // A log created after we started is read from the top so nothing is missed;
        // an older one is caught up silently.
        let fresh = ctime(&path) >= self.started;
        let backfill = if fresh { vec![] } else { read_tail(&path, size) };
        self.pos = if fresh { 0 } else { size };
        self.partial.clear();
        self.path = Some(path.clone());
        Chunk::NewLog { path, backfill }
    }

    fn read_new(&mut self) -> Vec<String> {
        let Some(path) = &self.path else { return vec![] };
        let Ok(mut f) = File::open(path) else { return vec![] };
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        if size < self.pos {
            self.pos = 0; // truncated
            self.partial.clear();
        }
        if size == self.pos || f.seek(SeekFrom::Start(self.pos)).is_err() {
            return vec![];
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return vec![];
        }
        self.pos += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        split_complete(&mut self.partial)
    }
}

/// Takes the complete lines out of `buf`, leaving a half-written last line.
fn split_complete(buf: &mut String) -> Vec<String> {
    let Some(end) = buf.rfind('\n') else { return vec![] };
    let rest = buf.split_off(end + 1);
    let lines = buf.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
    *buf = rest;
    lines
}

fn read_tail(path: &Path, size: u64) -> Vec<String> {
    let Ok(mut f) = File::open(path) else { return vec![] };
    let start = size.saturating_sub(BACKFILL);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return vec![];
    }
    let mut buf = Vec::new();
    let _ = f.take(size - start).read_to_end(&mut buf);
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = split_complete(&mut text);
    if start > 0 && !lines.is_empty() {
        lines.remove(0); // probably cut mid-line
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_partial_line() {
        let mut b = String::from("one\r\ntwo\nthr");
        assert_eq!(split_complete(&mut b), vec!["one", "two"]);
        assert_eq!(b, "thr");
        b.push_str("ee\n");
        assert_eq!(split_complete(&mut b), vec!["three"]);
        assert_eq!(b, "");
    }

    #[test]
    fn follows_appends() {
        let dir = std::env::temp_dir().join(format!("stellar-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("x_Player_1.log");
        fs::write(&p, "old line\n").unwrap();
        let mut f = Follower::new();
        match f.switch(p.clone()) {
            Chunk::NewLog { backfill, .. } => assert_eq!(backfill, vec!["old line"]),
            _ => unreachable!(),
        }
        assert!(f.read_new().is_empty());
        use std::io::Write;
        let mut h = fs::OpenOptions::new().append(true).open(&p).unwrap();
        write!(h, "new one\nhalf").unwrap();
        assert_eq!(f.read_new(), vec!["new one"]);
        write!(h, " done\n").unwrap();
        assert_eq!(f.read_new(), vec!["half done"]);
        fs::remove_dir_all(&dir).ok();
    }
}
