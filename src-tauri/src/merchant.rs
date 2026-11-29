//! Merchant detection through Roblox's asset cache (`rbx-storage.db`).
//!
//! A merchant arriving plays its animation, so its cache rows get used. Two signals:
//! - the animation's download record (category 11, with the CDN address) gets a newer
//!   `atime` when Roblox fetches it;
//! - the animation file itself (category 10, keyed by a file hash) gets a newer `atime`
//!   when Roblox reads it.
//!
//! Roblox keeps a loaded animation in memory, so after the first visit neither changes.
//! To see every visit, the merchant animation files are swapped for a small record
//! that is a valid cache entry but not an animation: it never loads, so Roblox reads
//! the cache again on each visit. The block is removed when tracking stops, and
//! Roblox downloads the real animations again.
//!
//! Approach and learned hashes from MMacro (github.com/ManasAarohi1/MMacro, GPL-3.0).

use rusqlite::{params_from_iter, Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Name, colour, animation CDN addresses, animation file keys.
pub struct Merchant {
    pub name: &'static str,
    pub title: &'static str,
    pub color: u32,
    /// The alert's title when they turn up.
    pub arrival: &'static str,
    /// Portrait for Discord alerts, hosted with the biome thumbnails.
    pub portrait: &'static str,
    /// Auto merchant can buy from them.
    pub auto_buy: bool,
    addresses: &'static [&'static str],
    files: &'static [&'static str],
}

pub const MERCHANTS: &[Merchant] = &[
    Merchant {
        name: "Mari",
        title: "Mari",
        color: 0xFFD700,
        arrival: "Mari has arrived...",
        portrait: "https://purestellenium.github.io/merchant_thumb/MARI.png?v=2",
        auto_buy: true,
        addresses: &["e19e08c3454fe2d8fac8d447434a7c16"],
        files: &["3322c570efc137a477a1e2f04bb39fe7"],
    },
    Merchant {
        name: "Jester",
        title: "Jester",
        color: 0x9B59B6,
        arrival: "Jester has arrived!!",
        portrait: "https://purestellenium.github.io/merchant_thumb/JESTER.png?v=2",
        auto_buy: true,
        addresses: &["7a41a0002e8294562cd0ac3048386152"],
        files: &["1fc3405b9963491cf03fd7b5f89b801b"],
    },
    Merchant {
        name: "Rin",
        title: "Rin",
        color: 0xFF8C00,
        arrival: "Rin has arrived!!",
        portrait: "https://purestellenium.github.io/merchant_thumb/RIN.png?v=2",
        auto_buy: false,
        addresses: &["6a3e15a8e4d909486bc445bdb8fe4996"],
        files: &["25f70ebc3654f26af69047a7d941c859"],
    },
];

/// Animation files of merchants no longer tracked (Sinister S., Halloween).
/// Never blocked again, but still unblocked in case an older run left a block.
const RETIRED_FILES: &[&str] = &["741269bab3f96bb43876567e4cd50ac1", "a8e0b2c3883e429349fa4130714abf8c"];

pub fn merchant(name: &str) -> Option<&'static Merchant> {
    MERCHANTS.iter().find(|m| m.name.eq_ignore_ascii_case(name))
}

fn file_keys<'a>(names: impl IntoIterator<Item = &'a str>) -> HashSet<&'static str> {
    names
        .into_iter()
        .filter_map(merchant)
        .flat_map(|m| m.files.iter().copied())
        .collect()
}

const ANIMATION: &[u8] = b"roblox-assettypeid: 24";
const BLOCK_BODY: &[u8] = b"Stellar Macro: this merchant animation is blocked so every visit is seen\n";

/// The block record, laid out the way Roblox writes a download, with a valid checksum.
fn blocked_record() -> Vec<u8> {
    let mut r = b"RBXH".to_vec();
    r.extend(2u32.to_le_bytes());
    r.extend(0u32.to_le_bytes());
    r.push(0);
    for v in [200, 0, 0, BLOCK_BODY.len() as u32, xxh32(BLOCK_BODY, 0x00C4_E564), 0] {
        r.extend(v.to_le_bytes());
    }
    r.extend(BLOCK_BODY);
    r
}

/// XXH32, which Roblox's cache uses with its own seed.
fn xxh32(data: &[u8], seed: u32) -> u32 {
    const P1: u32 = 0x9E37_79B1;
    const P2: u32 = 0x85EB_CA77;
    const P3: u32 = 0xC2B2_AE3D;
    const P4: u32 = 0x27D4_EB2F;
    const P5: u32 = 0x1656_67B1;
    let lane = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mut i = 0;
    let mut h = if data.len() >= 16 {
        let mut v = [seed.wrapping_add(P1).wrapping_add(P2), seed.wrapping_add(P2), seed, seed.wrapping_sub(P1)];
        while i + 16 <= data.len() {
            for (k, v) in v.iter_mut().enumerate() {
                *v = v.wrapping_add(lane(&data[i + 4 * k..]).wrapping_mul(P2)).rotate_left(13).wrapping_mul(P1);
            }
            i += 16;
        }
        v[0].rotate_left(1).wrapping_add(v[1].rotate_left(7)).wrapping_add(v[2].rotate_left(12)).wrapping_add(v[3].rotate_left(18))
    } else {
        seed.wrapping_add(P5)
    };
    h = h.wrapping_add(data.len() as u32);
    while i + 4 <= data.len() {
        h = h.wrapping_add(lane(&data[i..]).wrapping_mul(P3)).rotate_left(17).wrapping_mul(P4);
        i += 4;
    }
    while i < data.len() {
        h = h.wrapping_add((data[i] as u32).wrapping_mul(P5)).rotate_left(11).wrapping_mul(P1);
        i += 1;
    }
    h ^= h >> 15;
    h = h.wrapping_mul(P2);
    h ^= h >> 13;
    h = h.wrapping_mul(P3);
    h ^ (h >> 16)
}

fn modified(p: &Path) -> SystemTime {
    let wal = p.with_extension("db-wal");
    [p, wal.as_path()]
        .iter()
        .filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())
        .max()
        .unwrap_or(UNIX_EPOCH)
}

/// The cache database (normal or Microsoft Store Roblox), the most recently used if several.
pub fn db_path() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let mut found = vec![local.join("Roblox").join("rbx-storage.db")];
    if let Ok(entries) = std::fs::read_dir(local.join("Packages")) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("ROBLOXCORPORATION.ROBLOX") {
                found.push(e.path().join("LocalCache").join("Local").join("Roblox").join("rbx-storage.db"));
                found.push(e.path().join("LocalState").join("rbx-storage.db"));
            }
        }
    }
    found.into_iter().filter(|p| p.is_file()).max_by_key(|p| modified(p))
}

fn open(path: &Path, write: bool) -> rusqlite::Result<Connection> {
    // Never create a database: only open Roblox's own.
    let flags = if write { OpenFlags::SQLITE_OPEN_READ_WRITE } else { OpenFlags::SQLITE_OPEN_READ_ONLY };
    let con = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    con.busy_timeout(Duration::from_secs(if write { 5 } else { 2 }))?;
    Ok(con)
}

fn ids(keys: &HashSet<&str>) -> Vec<Vec<u8>> {
    let mut v: Vec<&str> = keys.iter().copied().collect();
    v.sort();
    v.iter().filter_map(|k| hex(k)).collect()
}

fn hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Animation download records used after `since_ms`: (address, atime).
fn touched(con: &Connection, since_ms: i64) -> rusqlite::Result<Vec<(String, i64)>> {
    // "+category" makes SQLite use the atime index.
    let mut st = con.prepare("SELECT content, atime FROM files WHERE +category = 11 AND atime > ?1")?;
    let rows = st.query_map([since_ms], |r| Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = vec![];
    for row in rows {
        let (content, atime) = row?;
        if let Some(c) = content.filter(|c| c.windows(ANIMATION.len()).any(|w| w == ANIMATION)) {
            if let Some(a) = cdn_address(&c) {
                out.push((a, atime));
            }
        }
    }
    Ok(out)
}

/// The 32-hex asset address in a CDN URL like `.../v2/sc7/<address>?...`.
fn cdn_address(content: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(content);
    let mut rest = text.as_ref();
    while let Some(at) = rest.find("/sc") {
        rest = &rest[at + 3..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with('/') {
            let cand = &rest[digits + 1..];
            let addr: String = cand.chars().take(32).collect();
            if addr.len() == 32 && addr.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) {
                return Some(addr);
            }
        }
    }
    None
}

/// {file key: (atime, holds our block)} for the given keys.
fn reads(con: &Connection, keys: &HashSet<&str>) -> rusqlite::Result<HashMap<String, (i64, bool)>> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let ids = ids(keys);
    let sql = format!("SELECT id, atime, content = ?1 FROM files WHERE id IN ({})", {
        (2..ids.len() + 2).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",")
    });
    let mut st = con.prepare(&sql)?;
    let mut args: Vec<Vec<u8>> = vec![blocked_record()];
    args.extend(ids);
    let rows = st.query_map(params_from_iter(args.iter()), |r| {
        Ok((to_hex(&r.get::<_, Vec<u8>>(0)?), r.get::<_, i64>(1)?, r.get::<_, Option<bool>>(2)?.unwrap_or(false)))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, atime, ours) = row?;
        out.insert(k, (atime, ours));
    }
    Ok(out)
}

/// Swaps these animation files for the block record. Returns the keys written.
fn block(path: &Path, keys: &HashSet<&str>) -> rusqlite::Result<Vec<String>> {
    let now_read = reads(&open(path, false)?, keys)?;
    let todo: Vec<&str> = keys.iter().copied().filter(|k| !now_read.get(*k).is_some_and(|r| r.1)).collect();
    if todo.is_empty() {
        return Ok(vec![]);
    }
    let rec = blocked_record();
    let con = open(path, true)?;
    let mut wrote = vec![];
    for key in todo {
        let Some(id) = hex(key) else { continue };
        // Keep its atime, so a later stamp means Roblox read it.
        let n = con.execute(
            "UPDATE files SET content = ?1, size = ?2 WHERE id = ?3 AND category = 10",
            (&rec, rec.len() as i64, &id),
        )?;
        if n == 0 {
            if now_read.contains_key(key) {
                continue; // some other kind of row under this key: leave it
            }
            let now = now_ms();
            con.execute(
                "INSERT INTO files (id, content, size, hits, atime, category, score, ttl) VALUES (?1, ?2, ?3, 0, ?4, 10, ?4, 0)",
                (&id, &rec, rec.len() as i64, now),
            )?;
        }
        // The row holds the content now; drop the real file Roblox kept on disk.
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_file(dir.join("rbx-storage").join(&key[..2]).join(key));
        }
        wrote.push(key.to_string());
    }
    Ok(wrote)
}

/// Removes all our block records so Roblox downloads the real animations again.
pub fn unblock(path: &Path) -> rusqlite::Result<usize> {
    let mut keys = file_keys(MERCHANTS.iter().map(|m| m.name));
    keys.extend(RETIRED_FILES.iter().copied());
    unblock_keys(path, &keys)
}

fn unblock_keys(path: &Path, keys: &HashSet<&str>) -> rusqlite::Result<usize> {
    if keys.is_empty() {
        return Ok(0);
    }
    let ids = ids(keys);
    let sql = format!("DELETE FROM files WHERE content = ?1 AND id IN ({})", {
        (2..ids.len() + 2).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",")
    });
    let mut args: Vec<Vec<u8>> = vec![blocked_record()];
    args.extend(ids);
    open(path, true)?.execute(&sql, params_from_iter(args.iter()))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Watches the cache for merchants that just came.
pub struct Tracker {
    since: i64,
    /// Blocked file key -> when Roblox last read it.
    file_read: HashMap<String, i64>,
    /// Database we blocked in, for unblocking.
    pub blocked_in: Option<PathBuf>,
}

pub struct Poll {
    /// Merchants seen since the last poll.
    pub came: Vec<&'static Merchant>,
    /// Newly blocked this poll.
    pub blocked: usize,
}

impl Tracker {
    pub fn new() -> Self {
        Self { since: now_ms(), file_read: HashMap::new(), blocked_in: None }
    }

    /// One look at the cache. `tracked` are the merchant names to block and report.
    pub fn poll(&mut self, path: &Path, tracked: &[&str]) -> rusqlite::Result<Poll> {
        let keys = file_keys(tracked.iter().copied());
        // Merchants switched off get their real animation back.
        let untracked: HashSet<&str> =
            file_keys(MERCHANTS.iter().map(|m| m.name)).difference(&keys).copied().collect();
        let ours: HashSet<&str> = reads(&open(path, false)?, &untracked)?
            .into_iter()
            .filter(|(_, (_, ours))| *ours)
            .filter_map(|(k, _)| untracked.iter().copied().find(|u| *u == k))
            .collect();
        unblock_keys(path, &ours)?;
        let wrote = block(path, &keys)?;
        if !wrote.is_empty() {
            self.blocked_in = Some(path.to_path_buf());
            for k in &wrote {
                self.file_read.remove(k); // its next stamp is a baseline, not a visit
            }
        }

        let con = open(path, false)?;
        let mut came: HashSet<&'static str> = HashSet::new();
        for (address, atime) in touched(&con, self.since)? {
            self.since = self.since.max(atime);
            for m in MERCHANTS.iter().filter(|m| tracked.contains(&m.name)) {
                if m.addresses.contains(&address.as_str()) {
                    came.insert(m.name);
                }
            }
        }
        for (key, (atime, _)) in reads(&con, &keys)? {
            if self.file_read.get(&key).is_some_and(|&last| atime > last) {
                if let Some(m) = MERCHANTS.iter().find(|m| m.files.contains(&key.as_str())) {
                    came.insert(m.name);
                }
            }
            self.file_read.insert(key, atime);
        }
        Ok(Poll { came: MERCHANTS.iter().filter(|m| came.contains(m.name)).collect(), blocked: wrote.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xxh32_known_values() {
        // Reference values from the xxHash spec implementation.
        assert_eq!(xxh32(b"", 0), 0x02CC_5D05);
        assert_eq!(xxh32(b"a", 0), 0x550D_7456);
        assert_eq!(xxh32(b"Nobody inspects the spammish repetition", 0), 0xE229_3B2F);
    }

    #[test]
    fn xxh32_matches_reference() {
        // Checked against a Python xxh32 with Roblox's seed.
        assert_eq!(xxh32(BLOCK_BODY, 0x00C4_E564), 0xBBE7_71E4);
    }

    #[test]
    fn address_from_cdn_url() {
        let c = b"RBXH....https://fts.rbxcdn.com/v2/sc7/e19e08c3454fe2d8fac8d447434a7c16?encoding=gzip\x00roblox-assettypeid: 24";
        assert_eq!(cdn_address(c).as_deref(), Some("e19e08c3454fe2d8fac8d447434a7c16"));
        assert_eq!(cdn_address(b"https://x/sc7/short"), None);
    }

    fn temp_db() -> (PathBuf, Connection) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("stellar-merchant-{}-{}-{n}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rbx-storage.db");
        let con = Connection::open(&path).unwrap();
        con.execute_batch(
            "CREATE TABLE files (id BLOB PRIMARY KEY NOT NULL, content BLOB, size INTEGER DEFAULT 0 NOT NULL,
             hits INTEGER DEFAULT 0 NOT NULL, atime INTEGER DEFAULT 0 NOT NULL, category INTEGER DEFAULT 0 NOT NULL,
             score INTEGER DEFAULT 0 NOT NULL, ttl INTEGER DEFAULT 0 NOT NULL)",
        )
        .unwrap();
        (path, con)
    }

    #[test]
    fn every_visit_is_seen_and_unblock_restores() {
        let (path, con) = temp_db();
        let mari = hex("3322c570efc137a477a1e2f04bb39fe7").unwrap();
        con.execute("INSERT INTO files (id, content, size, atime, category) VALUES (?1, NULL, 35829, 1000, 10)", [&mari])
            .unwrap();
        let blob_dir = path.parent().unwrap().join("rbx-storage").join("33");
        std::fs::create_dir_all(&blob_dir).unwrap();
        std::fs::write(blob_dir.join("3322c570efc137a477a1e2f04bb39fe7"), b"RBXH real").unwrap();

        let mut t = Tracker::new();
        let first = t.poll(&path, &["Mari", "Rin"]).unwrap();
        assert!(first.came.is_empty(), "blocking isn't a visit");
        assert_eq!(first.blocked, 2); // Mari replaced, Rin inserted
        assert!(!blob_dir.join("3322c570efc137a477a1e2f04bb39fe7").exists());
        assert_eq!(t.poll(&path, &["Mari", "Rin"]).unwrap().blocked, 0); // already ours

        for _ in 0..3 {
            con.execute("UPDATE files SET atime = atime + 5000 WHERE id = ?1", [&mari]).unwrap();
            let p = t.poll(&path, &["Mari", "Rin"]).unwrap();
            assert_eq!(p.came.iter().map(|m| m.name).collect::<Vec<_>>(), vec!["Mari"]);
            assert!(t.poll(&path, &["Mari", "Rin"]).unwrap().came.is_empty());
        }

        // switching Rin off unblocks just Rin
        t.poll(&path, &["Mari"]).unwrap();
        let rin = hex("25f70ebc3654f26af69047a7d941c859").unwrap();
        let rin_left: i64 = con.query_row("SELECT count(*) FROM files WHERE id = ?1", [&rin], |r| r.get(0)).unwrap();
        assert_eq!(rin_left, 0);

        assert_eq!(unblock(&path).unwrap(), 1);
        let left: i64 = con.query_row("SELECT count(*) FROM files", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        drop(con);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn download_record_counts_as_visit() {
        let (path, con) = temp_db();
        let mut t = Tracker::new();
        t.poll(&path, &["Jester"]).unwrap();
        let content = b"RBXH https://fts.rbxcdn.com/v2/sc7/7a41a0002e8294562cd0ac3048386152?x\x00roblox-assettypeid: 24\r\n";
        con.execute(
            "INSERT INTO files (id, content, atime, category) VALUES (?1, ?2, ?3, 11)",
            (b"k".to_vec(), content.to_vec(), now_ms() + 10),
        )
        .unwrap();
        let p = t.poll(&path, &["Jester"]).unwrap();
        assert_eq!(p.came.iter().map(|m| m.name).collect::<Vec<_>>(), vec!["Jester"]);
        drop(con);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn missing_db_is_never_created() {
        let p = std::env::temp_dir().join("stellar-does-not-exist").join("rbx-storage.db");
        assert!(open(&p, true).is_err());
        assert!(!p.exists());
    }
}
