//! Turns Roblox client log lines into game events.
//!
//! Sol's RNG reports Discord-style rich presence through Roblox's BloxstrapRPC
//! channel, which the client writes to its log:
//!   [BloxstrapRPC] {"command":"SetRichPresence","data":{"state":"Equipped \"Hades\"",
//!     "largeImage":{"hoverText":"CYBERSPACE",...},...}}
//! `largeImage.hoverText` is the biome, `state` is the equipped aura or "In Main Menu".

use serde::Deserialize;

const RPC_MARKER: &str = "[BloxstrapRPC]";
const LOST: [&str; 4] = [
    "Lost connection with reason",
    "Client has been disconnected with reason",
    "Disconnection Notification",
    "ID_CONNECTION_LOST",
];
const JOINED: [&str; 2] = ["Connection accepted from", "Replicator created for player"];
/// The game's own script output: never connection events, whatever it says.
const GAME_OUTPUT: &str = "[FLog::Creator";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Rich presence update. `aura` is `Some(None)` for "Equipped _None_".
    Presence {
        biome: Option<String>,
        aura: Option<Option<String>>,
        main_menu: bool,
    },
    Joined,
    /// The player left on purpose (Roblox reason 285).
    Left,
    Lost(String),
}

#[derive(Deserialize)]
struct Rpc {
    command: String,
    #[serde(default)]
    data: Data,
}

#[derive(Deserialize, Default)]
struct Data {
    state: Option<String>,
    #[serde(rename = "largeImage")]
    large_image: Option<Image>,
}

#[derive(Deserialize)]
struct Image {
    #[serde(rename = "hoverText")]
    hover_text: Option<String>,
}

pub fn parse(line: &str) -> Option<Line> {
    if let Some(at) = line.find(RPC_MARKER) {
        return presence(&line[at + RPC_MARKER.len()..]);
    }
    if line.contains(GAME_OUTPUT) {
        return None;
    }
    if LOST.iter().any(|k| line.contains(k)) {
        let reason = lost_reason(line);
        if reason == "285" {
            return Some(Line::Left);
        }
        return Some(Line::Lost(describe(reason)));
    }
    if JOINED.iter().any(|k| line.contains(k)) {
        return Some(Line::Joined);
    }
    None
}

fn presence(rest: &str) -> Option<Line> {
    let json = rest.trim();
    // The JSON object runs to the end of the line; tolerate trailing junk.
    let rpc: Rpc = serde_json::Deserializer::from_str(json)
        .into_iter::<Rpc>()
        .next()?
        .ok()?;
    if rpc.command != "SetRichPresence" {
        return None;
    }
    let biome = rpc
        .data
        .large_image
        .and_then(|i| i.hover_text)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let state = rpc.data.state.unwrap_or_default();
    let state = state.trim();
    let main_menu = state == "In Main Menu";
    let aura = equipped(state);
    Some(Line::Presence { biome, aura, main_menu })
}

/// `Equipped "X"` -> Some(Some(X)); `Equipped _None_` -> Some(None).
fn equipped(state: &str) -> Option<Option<String>> {
    let rest = state.strip_prefix("Equipped")?.trim();
    if let Some(name) = rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return Some(Some(name.to_string()));
    }
    if rest == "_None_" || rest.is_empty() {
        return Some(None);
    }
    Some(Some(rest.to_string()))
}

fn lost_reason(line: &str) -> String {
    let line = line.trim();
    let lower = line.to_ascii_lowercase();
    let reason = match lower.rfind("reason") {
        Some(i) => line[i + "reason".len()..].trim_start_matches([':', ' ', '.']).trim(),
        None => line,
    };
    let chars: Vec<char> = reason.chars().collect();
    let start = chars.len().saturating_sub(120);
    chars[start..].iter().collect()
}

/// Readable text for Roblox's numeric disconnect reasons.
fn describe(reason: String) -> String {
    let text = match reason.as_str() {
        "267" => "Kicked from the game",
        "273" => "Logged in from another device",
        "277" => "Lost connection to the server",
        "278" => "Kicked for being idle 20 minutes",
        "279" => "Failed to connect",
        _ => return reason,
    };
    format!("{text} (code {reason})")
}

/// Aura names in the log use underscores for spaces: "Aquatic_Flame".
pub fn pretty_aura(name: &str) -> String {
    name.replace('_', " ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"2026-11-10T00:30:01.123Z,1.2,6830,6 [FLog::Output] [BloxstrapRPC] {"command":"SetRichPresence","data":{"state":"Equipped \"Aquatic_Flame\"","smallImage":{"hoverText":"Sol's RNG","assetId":97210505255963},"largeImage":{"hoverText":"CYBERSPACE","assetId":95158391779933}}}"#;

    #[test]
    fn biome_and_aura() {
        assert_eq!(
            parse(LINE),
            Some(Line::Presence {
                biome: Some("CYBERSPACE".into()),
                aura: Some(Some("Aquatic_Flame".into())),
                main_menu: false,
            })
        );
    }

    #[test]
    fn no_aura_and_menu() {
        let none = LINE.replace(r#"Equipped \"Aquatic_Flame\""#, "Equipped _None_");
        assert!(matches!(parse(&none), Some(Line::Presence { aura: Some(None), .. })));
        let menu = LINE.replace(r#"Equipped \"Aquatic_Flame\""#, "In Main Menu");
        assert!(matches!(parse(&menu), Some(Line::Presence { aura: None, main_menu: true, .. })));
    }

    #[test]
    fn connection() {
        assert_eq!(parse("... Connection accepted from 128.116.32.33|60603"), Some(Line::Joined));
        assert_eq!(
            parse("... Lost connection with reason : Lost connection to the game server, please reconnect"),
            Some(Line::Lost("Lost connection to the game server, please reconnect".into()))
        );
        assert_eq!(parse("[FLog::CreatorOutput] Lost connection with reason x"), None);
        assert_eq!(parse("[FLog::Network] Disconnection Notification. Reason: 285"), Some(Line::Left));
        assert_eq!(
            parse("[FLog::Network] Disconnection Notification. Reason: 278"),
            Some(Line::Lost("Kicked for being idle 20 minutes (code 278)".into()))
        );
        assert_eq!(parse("random line"), None);
    }

    #[test]
    fn junk_rpc() {
        assert_eq!(parse("[BloxstrapRPC] {not json"), None);
        assert_eq!(parse(r#"[BloxstrapRPC] {"command":"SetLaunchData","data":{}}"#), None);
    }

    #[test]
    fn pretty() {
        assert_eq!(pretty_aura("Aquatic_Flame"), "Aquatic Flame");
    }
}
