//! Walking routes, kept as small text files you can edit by hand:
//! `%APPDATA%\StellarMacro\paths\*.path`.
//!
//! Each line is one stretch of walking: the keys held together, then for how many
//! seconds. `wait` holds nothing; `#` starts a note.
//!
//! ```text
//! w a     4.5     # forward-left
//! wait    0.1
//! w space 1.2     # jump up the steps
//! e       0.3     # talk
//! ```
//!
//! The defaults come from MMacro's timings (GPL-3.0). A missing file is written out
//! again with its default, so deleting one resets it.

use std::path::PathBuf;

/// A key a route can hold, by its physical position (so any keyboard layout works).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    W,
    A,
    S,
    D,
    Space,
    E,
    Shift,
}

impl Key {
    fn parse(s: &str) -> Option<Key> {
        Some(match s.to_ascii_lowercase().as_str() {
            "w" => Key::W,
            "a" => Key::A,
            "s" => Key::S,
            "d" => Key::D,
            "space" => Key::Space,
            "e" => Key::E,
            "shift" => Key::Shift,
            _ => return None,
        })
    }

    /// Set 1 scan code: where the key sits on a US keyboard.
    pub fn scan(self) -> u16 {
        match self {
            Key::W => 0x11,
            Key::A => 0x1E,
            Key::S => 0x1F,
            Key::D => 0x20,
            Key::Space => 0x39,
            Key::E => 0x12,
            Key::Shift => 0x2A,
        }
    }
}

/// Hold `keys` (none for a wait) for `secs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub keys: Vec<Key>,
    pub secs: f64,
}

/// Longest single step: anything longer is almost certainly a typo.
const MAX_STEP_S: f64 = 60.0;

/// Reads a route. Errors name the line, so a hand edit is easy to fix.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = vec![];
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |msg: String| format!("line {}: {msg} (\"{}\")", i + 1, raw.trim());
        let words: Vec<&str> = line.split_whitespace().collect();
        let (last, keys) = words.split_last().unwrap();
        let secs: f64 = last
            .trim_end_matches('s')
            .parse()
            .map_err(|_| at(format!("\"{last}\" isn't a number of seconds")))?;
        if !(0.0..=MAX_STEP_S).contains(&secs) {
            return Err(at(format!("{secs} seconds is out of range (0 to {MAX_STEP_S})")));
        }
        let keys = match keys {
            [] => return Err(at("no keys before the seconds; use \"wait\" to stand still".into())),
            [w] if w.eq_ignore_ascii_case("wait") => vec![],
            _ => keys
                .iter()
                .map(|k| Key::parse(k).ok_or_else(|| at(format!("unknown key \"{k}\" (use w a s d space e shift)"))))
                .collect::<Result<Vec<_>, _>>()?,
        };
        steps.push(Step { keys, secs });
    }
    if steps.is_empty() {
        return Err("the route is empty".into());
    }
    Ok(steps)
}

/// The routes, with their defaults.
pub const TO_SHOP_VIP: (&str, &str) = ("to-shop-vip.path", include_str!("routes/to-shop-vip.path"));
pub const TO_SHOP: (&str, &str) = ("to-shop.path", include_str!("routes/to-shop.path"));
pub const TO_SPOT_VIP: (&str, &str) = ("to-spot-vip.path", include_str!("routes/to-spot-vip.path"));
pub const TO_SPOT: (&str, &str) = ("to-spot.path", include_str!("routes/to-spot.path"));
const ALL: [(&str, &str); 4] = [TO_SHOP_VIP, TO_SHOP, TO_SPOT_VIP, TO_SPOT];

/// `%APPDATA%\StellarMacro\paths`.
pub fn dir() -> PathBuf {
    crate::config::path().with_file_name("paths")
}

/// Writes out any route file that's missing.
pub fn ensure_files() -> std::io::Result<()> {
    let dir = dir();
    std::fs::create_dir_all(&dir)?;
    for (name, default) in ALL {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(p, default)?;
        }
    }
    Ok(())
}

/// Loads a route from its file (written out first if missing), so edits apply on the next trip.
pub fn load(route: (&str, &str)) -> Result<Vec<Step>, String> {
    let _ = ensure_files();
    let (name, default) = route;
    let text = std::fs::read_to_string(dir().join(name)).unwrap_or_else(|_| default.to_string());
    parse(&text).map_err(|e| format!("{name}, {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse() {
        for (name, text) in ALL {
            let steps = parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(steps.iter().map(|s| s.secs).sum::<f64>() > 1.0, "{name}");
        }
        // the shop routes end by talking to Flarg
        assert_eq!(parse(TO_SHOP.1).unwrap().last().unwrap().keys, vec![Key::E]);
    }

    #[test]
    fn reads_hand_written_lines() {
        let steps = parse("# note\nW a 4.5  # forward-left\n\nwait 0.1s\nw space 1.2\n").unwrap();
        assert_eq!(
            steps,
            vec![
                Step { keys: vec![Key::W, Key::A], secs: 4.5 },
                Step { keys: vec![], secs: 0.1 },
                Step { keys: vec![Key::W, Key::Space], secs: 1.2 },
            ]
        );
    }

    #[test]
    fn errors_name_the_line() {
        let e = parse("w 1\nq 2\n").unwrap_err();
        assert!(e.starts_with("line 2:") && e.contains("unknown key \"q\""), "{e}");
        assert!(parse("w fast").unwrap_err().contains("isn't a number"));
        assert!(parse("2").unwrap_err().contains("no keys"));
        assert!(parse("w 600").unwrap_err().contains("out of range"));
        assert!(parse("# only notes").is_err());
    }
}
