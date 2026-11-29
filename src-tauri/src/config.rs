//! Settings, stored as JSON in %APPDATA%\StellarMacro\config.json.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Notify {
    Off,
    Message,
    /// Mentions the user; a plain message without a user id.
    Ping,
    /// @everyone. Only the `EVERYONE` biomes use it, and they always do.
    Everyone,
}

pub struct Biome {
    pub name: &'static str,
    pub color: u32,
    pub default: Notify,
}

const fn b(name: &'static str, color: u32, default: Notify) -> Biome {
    Biome { name, color, default }
}

/// Known biomes, in display order. Anything else the game reports uses
/// `UNKNOWN_COLOR` and the Message default.
pub const BIOMES: &[Biome] = &[
    b("NORMAL", 0xB5BAC1, Notify::Off),
    b("WINDY", 0x91F7FF, Notify::Message),
    b("RAINY", 0x4385FF, Notify::Message),
    b("SNOWY", 0xC4F5F6, Notify::Message),
    b("SAND STORM", 0xF4C27C, Notify::Message),
    b("HELL", 0x8B1A1A, Notify::Message),
    b("STARFALL", 0x6784E0, Notify::Message),
    b("HEAVEN", 0xE8C49E, Notify::Message),
    b("CORRUPTION", 0x9042FF, Notify::Message),
    b("NULL", 0x4A4A4A, Notify::Message),
    b("GLITCHED", 0x65FF65, Notify::Everyone),
    b("DREAMSPACE", 0xFF7DFF, Notify::Everyone),
    b("CYBERSPACE", 0x2C53A7, Notify::Everyone),
    b("SINGULARITY", 0xFFA375, Notify::Ping),
    b("LOST FOREST", 0x2E8B57, Notify::Message),
    b("THE RADIANT FOREST", 0xFFF1A8, Notify::Ping),
];
pub const UNKNOWN_COLOR: u32 = 0xFF69B4;

/// Biome images, hosted on GitHub Pages as `<NAME_WITH_UNDERSCORES>.png`.
const THUMB_HOST: &str = "https://purestellenium.github.io/biome_thumb/";
/// The biomes that have an image there.
const THUMBS: &[&str] = &[
    "NORMAL", "WINDY", "RAINY", "SNOWY", "SAND STORM", "HELL", "STARFALL", "HEAVEN", "CORRUPTION", "NULL",
    "GLITCHED", "DREAMSPACE", "CYBERSPACE", "BLAZING SUN",
];

pub fn thumbnail(name: &str) -> Option<String> {
    THUMBS
        .iter()
        .find(|t| t.eq_ignore_ascii_case(name))
        .map(|t| format!("{THUMB_HOST}{}.png", t.replace(' ', "_")))
}

/// Too rare to miss: these always ping @everyone and can't be changed.
/// Nothing else may ping @everyone.
pub const EVERYONE: [&str; 3] = ["GLITCHED", "DREAMSPACE", "CYBERSPACE"];

pub fn pings_everyone(name: &str) -> bool {
    EVERYONE.iter().any(|b| b.eq_ignore_ascii_case(name))
}

/// What a non-locked alert may be set to: @everyone becomes Ping.
fn limit(n: Notify) -> Notify {
    if n == Notify::Everyone { Notify::Ping } else { n }
}

pub fn biome(name: &str) -> Option<&'static Biome> {
    BIOMES.iter().find(|b| b.name.eq_ignore_ascii_case(name))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub webhook_url: String,
    pub discord_user_id: String,
    pub private_server: String,
    /// Per-biome setting, keyed by the game's upper-case name.
    pub biomes: BTreeMap<String, Notify>,
    pub biome_ended: bool,
    pub aura: Notify,
    pub connection: Notify,
    /// Per-merchant setting, keyed by merchant name. Anything not Off is tracked.
    pub merchants: BTreeMap<String, Notify>,
    /// The first-launch wizard has been finished.
    pub setup_done: bool,
    /// Fishing: walk to Captain Flarg and sell when the bag is full.
    pub fish_sell: bool,
    /// Fishing: the VIP gamepass walks faster, so use the VIP routes.
    pub fish_vip: bool,
    /// Fishing: sell when the bag is full (on), or every `fish_sell_every` catches (off).
    pub fish_sell_full: bool,
    /// Fishing: with `fish_sell_full` off, sell after this many catches.
    pub fish_sell_every: u32,
    /// Fishing: use a Strange Controller whenever its cooldown is up.
    pub strange_controller: bool,
    /// Fishing: use a Biome Randomizer whenever its cooldown is up.
    pub biome_randomizer: bool,
    /// Rejoin the private server after a disconnect, Roblox closing, or fishing getting stuck.
    pub auto_rejoin: bool,
    /// Jump every 10 minutes while the macro runs and isn't fishing, so Roblox doesn't kick for idling.
    pub anti_afk: bool,
    /// Claim daily rewards after midnight UK time and after joining.
    pub daily_rewards: bool,
    /// When a biome starts, use the potions listed for it.
    pub auto_pop: bool,
    /// Never touch the keyboard or mouse: no fishing, rejoining, anti-AFK, daily rewards,
    /// auto pop or auto merchant. Alerts still work.
    pub clickless: bool,
    /// When a merchant arrives, teleport to it and buy what's listed for it.
    pub auto_merchant: bool,
    /// Merchant name -> items to buy from them.
    pub buy: BTreeMap<String, Vec<BuyItem>>,
    /// Use the Biome Selector whenever it's recharged, while the biome is Normal.
    pub biome_selector: bool,
    /// The biome it selects (one with a Drive).
    pub selector_biome: String,
    /// Biome (the game's upper-case name) -> potions to use when it starts.
    pub pop: BTreeMap<String, Vec<PopPotion>>,
}

const DEFAULT_SELECTOR_BIOME: &str = "STARFALL";

/// An item to buy from a merchant, and how many (None = as many as possible).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BuyItem {
    pub name: String,
    pub amount: Option<u32>,
}

/// A potion to use when a picked biome starts, and how many.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PopPotion {
    pub name: String,
    pub amount: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            webhook_url: String::new(),
            discord_user_id: String::new(),
            private_server: String::new(),
            biomes: BIOMES.iter().map(|b| (b.name.to_string(), b.default)).collect(),
            biome_ended: false,
            aura: Notify::Message,
            connection: Notify::Message,
            merchants: default_merchants(),
            setup_done: false,
            fish_sell: false,
            fish_vip: false,
            fish_sell_full: true,
            fish_sell_every: 10,
            strange_controller: false,
            biome_randomizer: false,
            auto_rejoin: true,
            anti_afk: true,
            daily_rewards: true,
            auto_pop: false,
            clickless: false,
            auto_merchant: false,
            buy: BTreeMap::new(),
            biome_selector: false,
            selector_biome: DEFAULT_SELECTOR_BIOME.to_string(),
            pop: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn biome_notify(&self, name: &str) -> Notify {
        if pings_everyone(name) {
            return Notify::Everyone;
        }
        let n = self
            .biomes
            .get(&name.to_ascii_uppercase())
            .copied()
            .or_else(|| biome(name).map(|b| b.default))
            .unwrap_or(Notify::Message);
        limit(n)
    }

    /// Fills in biomes added since the file was written and trims pasted fields.
    fn tidy(mut self) -> Self {
        for b in BIOMES {
            self.biomes.entry(b.name.to_string()).or_insert(b.default);
        }
        // Drop biomes that left the list (e.g. Halloween ones).
        self.biomes.retain(|name, _| biome(name).is_some());
        for (name, n) in self.biomes.iter_mut() {
            *n = if pings_everyone(name) { Notify::Everyone } else { limit(*n) };
        }
        self.aura = limit(self.aura);
        self.connection = limit(self.connection);
        self.fish_sell_every = self.fish_sell_every.max(1);
        self.pop.retain(|b, _| biome(b).is_some());
        for potions in self.pop.values_mut() {
            potions.retain(|p| !p.name.trim().is_empty());
            for p in potions.iter_mut() {
                p.name = p.name.trim().to_string();
                p.amount = p.amount.clamp(1, crate::fishing::MAX_POP);
            }
        }
        self.buy.retain(|m, _| crate::merchant::merchant(m).is_some_and(|m| m.auto_buy));
        for items in self.buy.values_mut() {
            items.retain(|i| !i.name.trim().is_empty());
            for i in items.iter_mut() {
                i.name = i.name.trim().to_string();
                i.amount = i.amount.map(|n| n.clamp(1, crate::fishing::MAX_BUY));
            }
        }
        self.buy.retain(|_, items| !items.is_empty());
        if !crate::fishing::DRIVES.iter().any(|(b, ..)| *b == self.selector_biome) {
            self.selector_biome = DEFAULT_SELECTOR_BIOME.to_string();
        }
        for (name, n) in default_merchants() {
            self.merchants.entry(name).or_insert(n);
        }
        self.merchants.retain(|name, _| crate::merchant::merchant(name).is_some());
        for n in self.merchants.values_mut() {
            *n = limit(*n);
        }
        self.webhook_url = self.webhook_url.split_whitespace().collect();
        self.discord_user_id.retain(|c| c.is_ascii_digit());
        self.private_server = self.private_server.split_whitespace().collect();
        self
    }
}

fn default_merchants() -> BTreeMap<String, Notify> {
    crate::merchant::MERCHANTS
        .iter()
        .map(|m| (m.name.to_string(), if m.name == "Jester" { Notify::Ping } else { Notify::Message }))
        .collect()
}

impl Config {
    /// Merchants being tracked (not set to Off).
    /// Auto merchant will visit this merchant: it's on and there's something to buy.
    pub fn buys_from(&self, merchant: &str) -> bool {
        self.auto_merchant
            && !self.clickless
            && crate::merchant::merchant(merchant).is_some_and(|m| m.auto_buy)
            && self.buy.get(merchant).is_some_and(|l| !l.is_empty())
    }

    pub fn tracked_merchants(&self) -> Vec<&'static str> {
        crate::merchant::MERCHANTS
            .iter()
            .filter(|m| self.merchants.get(m.name).is_some_and(|n| *n != Notify::Off) || self.buys_from(m.name))
            .map(|m| m.name)
            .collect()
    }
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("StellarMacro").join("config.json")
}

pub fn load() -> Config {
    fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str::<Config>(&s).ok())
        .unwrap_or_default()
        .tidy()
}

pub fn save(cfg: Config) -> Result<Config, String> {
    let cfg = cfg.tidy();
    let p = path();
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&cfg).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(cfg)
}

pub fn valid_webhook(url: &str) -> bool {
    ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/",
     "https://ptb.discord.com/api/webhooks/", "https://canary.discord.com/api/webhooks/"]
        .iter()
        .any(|p| url.starts_with(p) && url.len() > p.len() + 10)
}

/// Sol's RNG's place id.
pub const PLACE_ID: &str = "15532962292";

/// A Sol's RNG private server link: either a share link
/// (`roblox.com/share?code=<32 hex>&type=Server`) or an old-style
/// `roblox.com/games/15532962292/...?privateServerLinkCode=<digits>`.
pub fn valid_private_server(url: &str) -> Result<(), &'static str> {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or("Paste the full link, starting with https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host != "roblox.com" && host != "www.roblox.com" && host != "web.roblox.com" {
        return Err("That isn't a roblox.com link");
    }
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let param = |name: &str| {
        query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v))
    };
    if path.trim_end_matches('/') == "share" {
        let code = param("code").unwrap_or("");
        if code.len() == 32 && code.chars().all(|c| c.is_ascii_hexdigit()) && param("type") == Some("server") {
            return Ok(());
        }
        return Err("That share link isn't for a private server");
    }
    if let Some(game) = path.strip_prefix("games/") {
        if game.split('/').next() != Some(PLACE_ID) {
            return Err("That link is for a different game");
        }
        return match param("privateserverlinkcode") {
            Some(code) if !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric()) => Ok(()),
            _ => Err("That's the game page, not a private server link"),
        };
    }
    Err("That isn't a private server link")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_gets_defaults() {
        let c: Config = serde_json::from_str(r#"{"webhook_url":" https://x \n","biomes":{"WINDY":"off"}}"#).unwrap();
        let c = c.tidy();
        assert_eq!(c.webhook_url, "https://x");
        assert_eq!(c.biome_notify("windy"), Notify::Off);
        assert_eq!(c.biome_notify("GLITCHED"), Notify::Everyone);
        assert_eq!(c.biome_notify("SINGULARITY"), Notify::Ping);
        assert_eq!(c.biome_notify("SOME NEW EVENT"), Notify::Message);
    }

    #[test]
    fn private_server_check() {
        assert!(valid_private_server("https://www.roblox.com/share?code=0123456789abcdef0123456789ABCDEF&type=Server").is_ok());
        assert!(valid_private_server("https://www.roblox.com/games/15532962292/Sols-RNG?privateServerLinkCode=12345678901234").is_ok());
        assert!(valid_private_server("https://www.roblox.com/games/15532962292/Sols-RNG").is_err());
        assert!(valid_private_server("https://www.roblox.com/games/1/Other?privateServerLinkCode=1").is_err());
        assert!(valid_private_server("https://www.roblox.com/share?code=abc&type=Server").is_err());
        assert!(valid_private_server("https://evil.com/share?code=0123456789abcdef0123456789abcdef&type=Server").is_err());
        assert!(valid_private_server("roblox.com/share").is_err());
    }

    #[test]
    fn everyone_is_locked() {
        let c: Config = serde_json::from_str(
            r#"{"biomes":{"GLITCHED":"off","CYBERSPACE":"message","WINDY":"everyone"},"aura":"everyone"}"#,
        )
        .unwrap();
        let c = c.tidy();
        assert_eq!(c.biome_notify("glitched"), Notify::Everyone); // can't be turned down
        assert_eq!(c.biome_notify("CYBERSPACE"), Notify::Everyone);
        assert_eq!(c.biome_notify("WINDY"), Notify::Ping); // can't be raised to @everyone
        assert_eq!(c.aura, Notify::Ping);
    }

    #[test]
    fn thumbnails() {
        assert_eq!(
            thumbnail("sand storm").as_deref(),
            Some("https://purestellenium.github.io/biome_thumb/SAND_STORM.png")
        );
        assert_eq!(thumbnail("SINGULARITY"), None);
    }

    #[test]
    fn webhook_check() {
        assert!(valid_webhook("https://discord.com/api/webhooks/123456/abcdefg"));
        assert!(!valid_webhook("https://example.com/api/webhooks/123/abc"));
        assert!(!valid_webhook("discord.com/api/webhooks/123/abc"));
    }
}
