//! Auto-rejoin: close Roblox, open the private server again, press Play.
//! (After MMacro's game.rejoin / deeplink, GPL-3.0.) The engine decides when;
//! this file knows how.

use std::process::Command;
use std::time::Duration;

/// The `roblox://` link that opens a private server straight in the Roblox app, or
/// None if the link isn't a private server link we understand.
///
/// - `https://www.roblox.com/share?code=<32 hex>&type=Server`
/// - `https://www.roblox.com/games/<place>/...?privateServerLinkCode=<code>`
pub fn deeplink(link: &str) -> Option<String> {
    let link = link.trim();
    let rest = link.strip_prefix("https://").or_else(|| link.strip_prefix("http://"))?;
    let (host, path_query) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    if host != "roblox.com" && !host.ends_with(".roblox.com") {
        return None;
    }
    let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
    let param = |name: &str| {
        query
            .split(['&', '#'])
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.to_string())
    };
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segs.first().is_some_and(|s| s.eq_ignore_ascii_case("share")) {
        let code = param("code")?;
        let server = param("type").is_some_and(|t| t.eq_ignore_ascii_case("server"));
        let hex = code.len() == 32 && code.chars().all(|c| c.is_ascii_hexdigit());
        return (server && hex).then(|| format!("roblox://navigation/share_links?code={code}&type=Server"));
    }
    let i = segs.iter().take(2).position(|s| s.eq_ignore_ascii_case("games") || s.eq_ignore_ascii_case("game-places"))?;
    let place = segs.get(i + 1).filter(|p| p.chars().all(|c| c.is_ascii_digit()))?;
    let code = param("privateServerLinkCode")?; // never fall back to a public server
    code.chars().all(|c| c.is_ascii_alphanumeric()).then(|| format!("roblox://placeId={place}&linkCode={code}"))
}

/// Close every Roblox client. True once none are left.
pub fn close_roblox() -> bool {
    for _ in 0..10 {
        let mut any = false;
        for exe in ["RobloxPlayerBeta.exe", "Windows10Universal.exe"] {
            if let Ok(out) = Command::new("taskkill").args(["/F", "/IM", exe]).output() {
                any |= out.status.success();
            }
        }
        if !any {
            return true; // nothing was running
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

/// Open a `roblox://` link with the Roblox app.
pub fn open(target: &str) -> Result<(), String> {
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", target])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't open Roblox: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_links() {
        let code = "0123456789abcdef0123456789ABCDEF";
        assert_eq!(
            deeplink(&format!("https://www.roblox.com/share?code={code}&type=Server")),
            Some(format!("roblox://navigation/share_links?code={code}&type=Server"))
        );
        assert_eq!(deeplink(&format!("https://www.roblox.com/share?code={code}&type=ExperienceDetails")), None);
        assert_eq!(deeplink("https://www.roblox.com/share?code=short&type=Server"), None);
    }

    #[test]
    fn game_links() {
        assert_eq!(
            deeplink("https://www.roblox.com/games/15532962292/Sols-RNG?privateServerLinkCode=1234567890"),
            Some("roblox://placeId=15532962292&linkCode=1234567890".into())
        );
        // a public game link never becomes a rejoin target
        assert_eq!(deeplink("https://www.roblox.com/games/15532962292/Sols-RNG"), None);
        assert_eq!(deeplink("https://evil.example/games/1?privateServerLinkCode=1"), None);
    }
}
