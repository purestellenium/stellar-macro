//! Discord webhook posts, sent in order from one background thread.
//!
//! Messages use Discord's Components V2 layout: a container with an accent
//! colour, a heading, details and a Join server button. If Discord refuses
//! that (400), the same alert is sent again as a classic embed.

use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const GOOD: u32 = 0x57F287;
pub const BAD: u32 = 0xED4245;
pub const INFO: u32 = 0x8A8F98;
pub const PAUSED: u32 = 0xFEE75C;
pub const FISH: u32 = 0x4FB3D9;
pub const AURA: u32 = 0xAA8ED6;

const FOOTER: &str = concat!("stellar macro v", env!("CARGO_PKG_VERSION"));
/// The app icon, as hosted on stelle.codes.
const ICON: &str = "https://stelle.codes/stelle-dizzy.png";
/// Discord's "this message is built from components" flag.
const IS_COMPONENTS_V2: u32 = 1 << 15;

#[derive(Clone, Debug)]
pub struct Post {
    pub url: String,
    /// Mention text (a user, @everyone, or empty).
    pub mention: String,
    /// Small label above the heading, e.g. "Biome started".
    pub kind: String,
    pub title: String,
    pub description: String,
    pub color: u32,
    pub fields: Vec<(String, String)>,
    /// Link button: (label, url).
    pub button: Option<(String, String)>,
    /// Image shown beside the heading.
    pub thumbnail: Option<String>,
    /// Title as plain bold text instead of a heading, for quiet notices.
    pub small: bool,
    /// Lines of our own markdown (timestamps etc.), shown after the fields, not escaped.
    pub lines: Vec<String>,
    /// Screenshots uploaded with the post: (file name, JPEG bytes), shown under the details.
    pub images: Vec<(String, Vec<u8>)>,
}

impl Post {
    pub fn new(url: &str, kind: &str, title: impl Into<String>, color: u32) -> Self {
        Self {
            url: url.to_string(),
            mention: String::new(),
            kind: kind.to_string(),
            title: title.into(),
            description: String::new(),
            color,
            fields: vec![],
            button: None,
            thumbnail: None,
            small: false,
            lines: vec![],
            images: vec![],
        }
    }

    /// A line of markdown written by us (never game text: it isn't escaped).
    pub fn line(mut self, markdown: impl Into<String>) -> Self {
        self.lines.push(markdown.into());
        self
    }

    /// Show the title as plain bold text, not a big heading.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn description(mut self, d: impl Into<String>) -> Self {
        self.description = d.into();
        self
    }

    pub fn field(mut self, name: &str, value: impl Into<String>) -> Self {
        let value = value.into();
        if !value.is_empty() {
            self.fields.push((name.to_string(), value));
        }
        self
    }

    pub fn ping(mut self, mention: impl Into<String>) -> Self {
        self.mention = mention.into();
        self
    }

    pub fn thumbnail(mut self, url: Option<String>) -> Self {
        self.thumbnail = url;
        self
    }

    /// Upload a JPEG with the post, shown big under the details.
    pub fn image(mut self, name: &str, jpeg: Vec<u8>) -> Self {
        self.images.push((name.to_string(), jpeg));
        self
    }

    /// The uploads, as Discord wants them listed in the body.
    fn attachments(&self) -> Value {
        json!(self.images.iter().enumerate().map(|(i, (n, _))| json!({ "id": i, "filename": n })).collect::<Vec<_>>())
    }

    /// A link button to the private server, if there is one.
    pub fn join(mut self, label: &str, link: &str) -> Self {
        if link.starts_with("https://") && link.len() <= 512 {
            self.button = Some((label.to_string(), link.to_string()));
        }
        self
    }

    fn details(&self) -> String {
        let mut lines = vec![];
        if !self.description.is_empty() {
            lines.push(escape(&self.description));
        }
        for (k, v) in &self.fields {
            lines.push(format!("{k}: **{}**", escape(v)));
        }
        lines.extend(self.lines.iter().cloned());
        truncate(&lines.join("\n"), 3000)
    }

    /// Components V2 layout.
    fn components(&self) -> Value {
        let now = unix_now();
        let title = escape(&truncate(&self.title, 200));
        // Small notices are one line, "**Macro started** · 2 minutes ago", with no label above.
        let mut head = if self.small {
            vec![text(format!("**{title}** · <t:{now}:R>"))]
        } else {
            // when, small, then the title (which says what happened: "Biome Started - SNOWY")
            vec![text(format!("-# <t:{now}:R>")), text(format!("## {title}"))]
        };
        let details = self.details();
        if !details.is_empty() {
            head.push(text(details));
        }
        // With a thumbnail, the heading block becomes a section with the image beside it.
        let mut inner = match &self.thumbnail {
            Some(url) => vec![json!({
                "type": 9,
                "components": head,
                "accessory": { "type": 11, "media": { "url": url } },
            })],
            None => head,
        };
        if !self.images.is_empty() {
            let items: Vec<Value> =
                self.images.iter().map(|(n, _)| json!({ "media": { "url": format!("attachment://{n}") } })).collect();
            inner.push(json!({ "type": 12, "items": items }));
        }
        if let Some((label, url)) = &self.button {
            inner.push(json!({ "type": 14, "divider": true, "spacing": 1 }));
            inner.push(json!({
                "type": 1,
                "components": [{ "type": 2, "style": 5, "label": label, "url": url }],
            }));
        }
        inner.push(text(format!("-# :purple_heart: {FOOTER}")));

        let mut top = vec![];
        if !self.mention.is_empty() {
            top.push(text(self.mention.clone()));
        }
        top.push(json!({ "type": 17, "accent_color": self.color, "components": inner }));
        json!({
            "flags": IS_COMPONENTS_V2,
            "components": top,
            "attachments": self.attachments(),
            "allowed_mentions": { "parse": ["users", "everyone"] },
        })
    }

    /// Classic embed, for when Discord won't take components.
    fn embed(&self) -> Value {
        let mut fields: Vec<Value> = self
            .fields
            .iter()
            .map(|(n, v)| json!({ "name": n, "value": truncate(v, 1024), "inline": true }))
            .collect();
        if let Some((label, url)) = &self.button {
            fields.push(json!({ "name": "Private Server", "value": format!("[{label}]({url})"), "inline": true }));
        }
        let mut description = format!("<t:{}:R>", unix_now());
        if !self.description.is_empty() {
            description = format!("{}\n{description}", self.description);
        }
        for l in &self.lines {
            description = format!("{description}\n{l}");
        }
        if self.small {
            description = format!("**{}**\n{description}", self.title);
        }
        let mut embed = json!({
            "author": { "name": if self.small || self.kind.is_empty() { "stellar macro".to_string() } else { format!("stellar macro · {}", self.kind) } },
            "description": truncate(&description, 4000),
            "color": self.color,
            "footer": { "text": FOOTER, "icon_url": ICON },
            "timestamp": iso_now(),
        });
        if !self.small {
            embed["title"] = json!(truncate(&self.title, 256));
        }
        if !fields.is_empty() {
            embed["fields"] = json!(fields);
        }
        if let Some(url) = &self.thumbnail {
            embed["thumbnail"] = json!({ "url": url });
        }
        // the first screenshot in this embed, any others in image-only embeds after it
        let mut embeds = vec![];
        for (i, (n, _)) in self.images.iter().enumerate() {
            let image = json!({ "url": format!("attachment://{n}") });
            if i == 0 {
                embed["image"] = image;
            } else {
                embeds.push(json!({ "color": self.color, "image": image }));
            }
        }
        embeds.insert(0, embed);
        json!({
            "content": self.mention,
            "embeds": embeds,
            "attachments": self.attachments(),
            "allowed_mentions": { "parse": ["users", "everyone"] },
        })
    }
}

fn text(content: String) -> Value {
    json!({ "type": 10, "content": content })
}

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Escapes Discord markdown in names from the game (e.g. "*", "_", "~").
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '~' | '`' | '|' | '>' | '#' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Biome names exactly as the game's log writes them, in caps: "sand  storm" -> "SAND STORM".
pub fn pretty_biome(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Webhook URL with `with_components=true`, which plain webhooks need for components.
fn with_components(url: &str) -> String {
    format!("{url}{}with_components=true", if url.contains('?') { '&' } else { '?' })
}

/// Discord user mention; empty (a plain message) without an id.
pub fn mention(user_id: &str) -> String {
    if user_id.is_empty() { String::new() } else { format!("<@{user_id}>") }
}

#[derive(Clone)]
pub struct Webhooks {
    tx: Sender<(Post, Option<Sender<Result<(), String>>>)>,
}

impl Webhooks {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("webhook".into())
            .spawn(move || worker(rx))
            .expect("spawn webhook thread");
        Self { tx }
    }

    /// Fire and forget.
    pub fn send(&self, post: Post) {
        let _ = self.tx.send((post, None));
    }

    /// Waits for Discord's answer (for the Test button).
    pub fn send_wait(&self, post: Post) -> Result<(), String> {
        self.send_wait_for(post, Duration::from_secs(30))
    }

    /// Queue a post and wait until it (and everything queued before it) is sent, at most `limit`.
    pub fn send_wait_for(&self, post: Post, limit: Duration) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send((post, Some(tx))).map_err(|e| e.to_string())?;
        rx.recv_timeout(limit).map_err(|_| "Timed out".to_string())?
    }
}

fn worker(rx: Receiver<(Post, Option<Sender<Result<(), String>>>)>) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30))) // screenshots take a moment to upload
        .build()
        .into();
    for (post, reply) in rx {
        let result = deliver(&agent, &post);
        if let Err(e) = &result {
            eprintln!("webhook failed: {e}");
        }
        if let Some(reply) = reply {
            let _ = reply.send(result);
        }
    }
}

fn deliver(agent: &ureq::Agent, post: &Post) -> Result<(), String> {
    match send_body(agent, &with_components(&post.url), &post.components(), &post.images) {
        // 400 = Discord didn't accept the components layout; fall back to an embed.
        Err((400, why)) => {
            eprintln!("components refused ({why}), sending as an embed");
            send_body(agent, &post.url, &post.embed(), &post.images).map_err(|(_, e)| e)
        }
        other => other.map_err(|(_, e)| e),
    }
}

/// Posts `body`, waiting out rate limits. Errors carry the HTTP status (0 = no response).
fn send_body(agent: &ureq::Agent, url: &str, body: &Value, files: &[(String, Vec<u8>)]) -> Result<(), (u16, String)> {
    for _ in 0..3 {
        let sent = if files.is_empty() {
            agent.post(url).send_json(body)
        } else {
            let (boundary, form) = multipart(body, files);
            agent.post(url).header("Content-Type", format!("multipart/form-data; boundary={boundary}")).send(&form[..])
        };
        let mut resp = sent.map_err(|e| (0, e.to_string()))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        if status == 429 {
            let wait = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["retry_after"].as_f64())
                .unwrap_or(2.0)
                .min(30.0);
            std::thread::sleep(Duration::from_secs_f64(wait));
            continue;
        }
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["message"].as_str().map(str::to_string))
            .unwrap_or(text);
        return Err((status, format!("Discord said {status}: {msg}")));
    }
    Err((429, "Rate limited by Discord".into()))
}

/// The body as `payload_json` plus each file as `files[i]`, the way Discord takes uploads.
fn multipart(body: &Value, files: &[(String, Vec<u8>)]) -> (String, Vec<u8>) {
    let boundary = format!("stellar-macro-{:x}", unix_now() ^ 0x5f37_59df);
    let mut out = Vec::new();
    out.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n").bytes());
    out.extend(body.to_string().bytes());
    for (i, (name, bytes)) in files.iter().enumerate() {
        out.extend(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"files[{i}]\"; filename=\"{name}\"\r\nContent-Type: image/jpeg\r\n\r\n").bytes());
        out.extend_from_slice(bytes);
    }
    out.extend(format!("\r\n--{boundary}--\r\n").bytes());
    (boundary, out)
}

/// Current UTC time as ISO 8601, for the embed timestamp.
fn iso_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_shape() {
        let s = iso_now();
        assert_eq!(s.len(), 20);
        assert!(s.starts_with("20") && s.ends_with('Z'));
    }

    #[test]
    fn screenshots_are_attached_and_shown() {
        let p = Post::new("u", "Screenshots", "Aura Storage & Items", AURA)
            .image("auras.jpg", vec![1, 2, 3])
            .image("items.jpg", vec![4]);
        let c = p.components();
        assert_eq!(c["attachments"][1]["filename"], "items.jpg");
        let gallery = c["components"][0]["components"].as_array().unwrap().iter().find(|v| v["type"] == 12).unwrap();
        assert_eq!(gallery["items"][0]["media"]["url"], "attachment://auras.jpg");
        let e = p.embed();
        assert_eq!(e["embeds"][0]["image"]["url"], "attachment://auras.jpg");
        assert_eq!(e["embeds"][1]["image"]["url"], "attachment://items.jpg");

        let (boundary, form) = multipart(&c, &p.images);
        let text = String::from_utf8_lossy(&form);
        assert!(text.starts_with(&format!("--{boundary}\r\n")));
        assert!(text.contains("name=\"files[1]\"; filename=\"items.jpg\""));
        assert!(text.ends_with(&format!("\r\n--{boundary}--\r\n")));
    }

    #[test]
    fn small_title_is_bold_text() {
        let b = Post::new("u", "Macro", "Macro started", GOOD).small().components();
        let inner = &b["components"][0]["components"];
        assert!(inner[0]["content"].as_str().unwrap().starts_with("**Macro started** · <t:"));
        assert!(!inner[0]["content"].as_str().unwrap().contains("-# Macro"));
        let big = Post::new("u", "Macro", "Macro started", GOOD).components();
        assert_eq!(big["components"][0]["components"][1]["content"], "## Macro started");
        let e = Post::new("u", "Macro", "Macro started", GOOD).small().embed();
        assert!(e["embeds"][0].get("title").is_none());
    }

    #[test]
    fn components_shape() {
        let p = Post::new("https://discord.com/api/webhooks/1/x", "Biome started", "Glitched", GOOD)
            .ping("@everyone")
            .field("Previous", "Normal")
            .field("Empty", "")
            .join("Join server", "https://www.roblox.com/share?code=abc&type=Server");
        let b = p.components();
        assert_eq!(b["flags"], 32768);
        assert!(b.get("content").is_none() && b.get("embeds").is_none());
        assert_eq!(b["components"][0]["content"], "@everyone");
        let c = &b["components"][1];
        assert_eq!(c["type"], 17);
        assert_eq!(c["accent_color"], GOOD);
        assert!(c["components"][0]["content"].as_str().unwrap().starts_with("-# <t:"));
        assert_eq!(c["components"][1]["content"], "## Glitched");
        assert_eq!(c["components"][2]["content"], "Previous: **Normal**");
        assert_eq!(c["components"][4]["components"][0]["style"], 5);
        // no kind: just the time up top
        let m = Post::new("u", "", "Rin has arrived!!", GOOD).components();
        let top = m["components"][0]["components"][0]["content"].as_str().unwrap();
        assert!(top.starts_with("-# <t:") && !top.contains('·'));
        // no mention, no button: just the container
        let q = Post::new("u", "Macro", "Macro started", INFO).components();
        assert_eq!(q["components"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn thumbnail_section() {
        let b = Post::new("u", "Biome started", "Glitched", GOOD)
            .thumbnail(Some("https://img/x.png".into()))
            .components();
        let section = &b["components"][0]["components"][0];
        assert_eq!(section["type"], 9);
        assert_eq!(section["components"][1]["content"], "## Glitched");
        assert_eq!(section["accessory"]["media"]["url"], "https://img/x.png");
    }

    #[test]
    fn embed_fallback_shape() {
        let b = Post::new("u", "Biome started", "Glitched", GOOD).ping("<@1>").join("Join server", "https://x.y").embed();
        assert_eq!(b["content"], "<@1>");
        assert_eq!(b["embeds"][0]["title"], "Glitched");
        assert_eq!(b["embeds"][0]["fields"][0]["value"], "[Join server](https://x.y)");
    }

    #[test]
    fn helpers() {
        assert_eq!(pretty_biome("sand  storm"), "SAND STORM");

        assert_eq!(escape("a*b_c"), r"a\*b\_c");
        assert_eq!(with_components("https://d/x"), "https://d/x?with_components=true");
        assert_eq!(with_components("https://d/x?thread_id=1"), "https://d/x?thread_id=1&with_components=true");
    }
}
