//! The watcher: follows the log, keeps the live status, sends alerts.
//!
//! The log is always followed so the window shows the live biome and aura;
//! Start/Stop only decides whether alerts go to Discord.

use crate::config::{self, Config, Notify};
use crate::fishing;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::logs::{Chunk, Follower};
use crate::merchant;
use crate::parse::{self, Line};
use crate::webhook::{self, Post, Webhooks};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const TICK: Duration = Duration::from_millis(250);
const PROCESS_EVERY: Duration = Duration::from_secs(3);
const FEED_MAX: usize = 100;
const MERCHANT_EVERY: Duration = Duration::from_secs(2);
/// A merchant stays a few minutes and its animation replays: one alert per visit.
const MERCHANT_REPEAT: Duration = Duration::from_secs(600);
/// Merchants leave this long after they arrive.
const MERCHANT_STAYS_S: u64 = 180;
/// An arrival alert held for auto merchant's visit goes out plain after this long without one.
const ARRIVAL_HOLD: Duration = Duration::from_secs(90);

/// A merchant's arrival alert, held till auto merchant has looked at their shop.
pub struct HeldArrival {
    name: &'static str,
    notify: Notify,
    /// Unix seconds they arrived.
    at: u64,
    since: Instant,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    BiomeStarted { name: String, previous: Option<String> },
    BiomeEnded { name: String },
    Aura { name: String },
    MainMenu,
    Left,
    Lost { reason: String },
    Reconnected,
}

/// Game state worked out from log lines alone.
#[derive(Default, Debug, Clone)]
pub struct Game {
    pub biome: Option<String>,
    /// None = unknown; Some(None) = nothing equipped.
    pub aura: Option<Option<String>>,
    pub in_menu: bool,
    pub lost: bool,
}

impl Game {
    pub fn apply(&mut self, line: Line) -> Vec<Event> {
        let mut out = vec![];
        match line {
            Line::Presence { biome, aura, main_menu } => {
                if main_menu && !self.in_menu {
                    out.push(Event::MainMenu);
                }
                self.in_menu = main_menu;
                if let Some(b) = biome {
                    let b = b.to_ascii_uppercase();
                    if self.biome.as_deref() != Some(b.as_str()) {
                        let previous = self.biome.replace(b.clone());
                        if let Some(p) = previous.clone().filter(|p| p != "NORMAL") {
                            out.push(Event::BiomeEnded { name: p });
                        }
                        out.push(Event::BiomeStarted { name: b, previous });
                    }
                }
                if let Some(a) = aura {
                    // Only aura-to-aura counts: joining goes _None_ -> saved aura.
                    let known = matches!(self.aura, Some(Some(_)));
                    if self.aura.as_ref() != Some(&a) {
                        self.aura = Some(a.clone());
                        if let (true, Some(name)) = (known, a) {
                            out.push(Event::Aura { name });
                        }
                    }
                }
            }
            Line::Lost(reason) => {
                if !self.lost {
                    self.lost = true;
                    out.push(Event::Lost { reason });
                }
            }
            Line::Left => {
                self.lost = false;
                out.push(Event::Left);
            }
            Line::Joined => {
                if self.lost {
                    self.lost = false;
                    out.push(Event::Reconnected);
                }
            }
        }
        out
    }
}

#[derive(Serialize, Clone)]
pub struct FeedItem {
    pub at: u64,
    pub kind: &'static str,
    pub text: String,
}

#[derive(Serialize, Clone, Default)]
pub struct Status {
    pub running: bool,
    pub roblox_open: bool,
    pub log_file: Option<String>,
    pub biome: Option<String>,
    pub aura: Option<String>,
    pub in_menu: bool,
    pub disconnected: bool,
    pub started_at: Option<u64>,
    pub biome_counts: BTreeMap<String, u32>,
    pub alerts_sent: u32,
    pub feed: VecDeque<FeedItem>,
    pub fishing: FishingStatus,
}

/// Fishing's counts add up across every run since the app opened, so stopping and
/// starting again carries on from where it was.
#[derive(Serialize, Clone, Default)]
pub struct FishingStatus {
    pub on: bool,
    pub caught: u32,
    pub failed: u32,
    pub lost: u32,
    /// Trips to Captain Flarg to sell.
    pub trips: u32,
    /// When the current run started (None when off).
    pub started_at: Option<u64>,
    /// Time fished in earlier runs, in ms (the current run comes on top).
    pub ran_ms: u64,
    /// What it's doing right now, e.g. "Waiting for a bite".
    pub state: String,
}

pub struct Shared {
    pub config: Config,
    pub status: Status,
    /// A rejoin asked for: why, and whether to fish again after.
    pub rejoin: Option<(String, bool)>,
    /// A rejoin is under way (so closing Roblox for it doesn't ask for another).
    pub rejoining: bool,
    /// The macro was started since the app opened (paused or not), so closing the app
    /// should say "Macro stopped".
    pub started_once: bool,
    /// Jobs in the game (jump, daily rewards, potions), done by fishing between casts or by
    /// `watch_chores`.
    pub chores: fishing::Chores,
    /// When to try the Biome Selector next (None: as soon as it can).
    pub next_select: Option<Instant>,
    /// When to use each item next, in `Item::ALL` order (None: as soon as it can).
    pub next_item: [Option<Instant>; 2],
    /// A merchant's arrival alert waiting for auto merchant's screenshot and stock.
    pub held_arrival: Option<HeldArrival>,
}

pub struct Engine {
    pub shared: Arc<Mutex<Shared>>,
    pub webhooks: Arc<Webhooks>,
    /// Set to stop the fishing thread.
    fishing_stop: Mutex<Option<Arc<AtomicBool>>>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Shared {
    fn feed(&mut self, kind: &'static str, text: impl Into<String>) {
        let f = &mut self.status.feed;
        f.push_front(FeedItem { at: now_ms(), kind, text: text.into() });
        f.truncate(FEED_MAX);
    }

    /// Ask for a rejoin, if auto-rejoin is on and there's something to come back for.
    fn want_rejoin(&mut self, why: impl Into<String>) {
        let fishing = self.status.fishing.on;
        if self.config.auto_rejoin && !self.config.clickless && !self.rejoining && self.rejoin.is_none() && (self.status.running || fishing) {
            self.rejoin = Some((why.into(), fishing));
        }
    }
}

/// Rare biomes: items wait while one is up (a Biome Randomizer would throw it away).
const HOLD_ITEMS_IN: &[&str] = &["GLITCHED", "DREAMSPACE", "CYBERSPACE", "SINGULARITY", "THE RADIANT FOREST"];

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            shared: Arc::new(Mutex::new(Shared { config, status: Status::default(), rejoin: None, rejoining: false, started_once: false, chores: Default::default(), next_select: None, next_item: [None; 2], held_arrival: None })),
            webhooks: Arc::new(Webhooks::start()),
            fishing_stop: Mutex::new(None),
        }
    }

    /// A line in the activity feed from outside the engine (e.g. a hotkey that failed).
    pub fn note(&self, app: &AppHandle, kind: &'static str, text: impl Into<String>) {
        let mut s = self.shared.lock().unwrap();
        s.feed(kind, text);
        let _ = app.emit("status", &s.status);
    }

    /// Start or stop fishing. Starting needs a visible Roblox window.
    pub fn set_fishing(&self, app: &AppHandle, on: bool) -> Result<Status, String> {
        if !on {
            if let Some(stop) = self.fishing_stop.lock().unwrap().take() {
                stop.store(true, Ordering::SeqCst);
            }
            return Ok(self.snapshot());
        }
        if self.shared.lock().unwrap().status.fishing.on {
            return Ok(self.snapshot());
        }
        if self.shared.lock().unwrap().config.clickless {
            return Err("Clickless mode is on. Turn it off to fish.".into());
        }
        // fishing starts the macro too (alerts, chores); without a webhook or server link
        // it can't, and fishing goes ahead on its own
        if let Err(why) = self.set_running(app, true) {
            self.shared.lock().unwrap().feed("macro", format!("Not started with fishing: {why}"));
        }
        fishing::halt_all(false);
        let win = fishing::screen::roblox().ok_or("Open Roblox first (and don't minimise it).")?;
        let opts = {
            let c = &self.shared.lock().unwrap().config;
            fishing::Options {
                sell: c.fish_sell,
                sell_every: if c.fish_sell_full { 0 } else { c.fish_sell_every.max(1) },
                vip: c.fish_vip,
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        *self.fishing_stop.lock().unwrap() = Some(stop.clone());
        {
            let mut s = self.shared.lock().unwrap();
            // the counts and time carry on from earlier runs
            let f = &mut s.status.fishing;
            f.on = true;
            f.started_at = Some(now_ms());
            f.state = "Starting".into();
            s.feed("fishing", "Fishing started. Press F3 to stop");
            if config::valid_webhook(&s.config.webhook_url) {
                let mut post = Post::new(&s.config.webhook_url, "Fishing", "Fishing started", webhook::GOOD).small();
                if opts.sell {
                    post = post.field("Auto-sell", if opts.sell_every > 0 {
                        format!("every {} catches", opts.sell_every)
                    } else {
                        "when full".to_string()
                    });
                }
                send(&mut s, &self.webhooks, post, Notify::Message);
            }
            let _ = app.emit("status", &s.status);
        }
        let (shared, webhooks, app) = (self.shared.clone(), self.webhooks.clone(), app.clone());
        let chores = self.shared.lock().unwrap().chores.clone();
        std::thread::Builder::new()
            .name("fishing".into())
            .spawn(move || {
                let tell = |ev: fishing::Ev| {
                    let mut s = shared.lock().unwrap();
                    let f = &mut s.status.fishing;
                    match ev {
                        fishing::Ev::State(t) => f.state = t.into(),
                        fishing::Ev::Caught => {
                            f.caught += 1;
                            crate::stats::caught();
                        }
                        fishing::Ev::Failed => {
                            f.failed += 1;
                            crate::stats::got_away();
                        }
                        fishing::Ev::Lost => {
                            f.lost += 1;
                            crate::stats::got_away();
                        }
                        fishing::Ev::Chore(done) => chore_done(&mut s, &webhooks, done),
                        fishing::Ev::Sold(kinds) => {
                            f.trips += 1;
                            let caught = f.caught;
                            s.feed("fishing", format!("Sold fish at Captain Flarg ({kinds} kinds)"));
                            if config::valid_webhook(&s.config.webhook_url) {
                                let post = Post::new(&s.config.webhook_url, "Fishing", "Sold fish", webhook::FISH)
                                    .small()
                                    .field("Kinds sold", kinds.to_string())
                                    .field("Caught so far", caught.to_string());
                                send(&mut s, &webhooks, post, Notify::Message);
                            }
                        }
                    }
                    let _ = app.emit("status", &s.status);
                };
                let why = fishing::run(win, stop, chores, opts, tell);
                let mut s = shared.lock().unwrap();
                let f = &mut s.status.fishing;
                if let Some(t) = f.started_at.take() {
                    f.ran_ms += now_ms().saturating_sub(t);
                }
                f.on = false;
                f.state.clear();
                // totals since the app opened
                let (caught, away, trips) = (f.caught, f.failed + f.lost, f.trips);
                let ran = (f.ran_ms > 0).then_some(f.ran_ms / 1000);
                // a small summary when you stop it (giving up gets its own alert below)
                if !matches!(why, fishing::Stopped::Gave(_)) && config::valid_webhook(&s.config.webhook_url) {
                    let mut post = Post::new(&s.config.webhook_url, "Fishing", "Fishing stopped", webhook::BAD)
                        .small()
                        .field("Caught", caught.to_string())
                        .field("Got away", away.to_string());
                    if trips > 0 {
                        post = post.field("Sell trips", trips.to_string());
                    }
                    if let Some(secs) = ran {
                        post = post.field("Fished for", format!("{}h {}m", secs / 3600, secs % 3600 / 60));
                    }
                    send(&mut s, &webhooks, post, Notify::Message);
                }
                match why {
                    fishing::Stopped::ByUser => s.feed("fishing", format!("Fishing stopped ({caught} caught)")),
                    fishing::Stopped::ByKey => s.feed("fishing", format!("Fishing stopped with F3 ({caught} caught)")),
                    fishing::Stopped::Gave(reason) => {
                        s.feed("fishing", format!("Fishing stopped: {reason}"));
                        // stuck, closed or full: a fresh server usually fixes it
                        s.status.fishing.on = true; // so the rejoin knows to fish again
                        s.want_rejoin(format!("fishing stopped: {reason}"));
                        s.status.fishing.on = false;
                        if config::valid_webhook(&s.config.webhook_url) {
                            let post = Post::new(&s.config.webhook_url, "Fishing", "Fishing stopped", webhook::INFO)
                                .description(reason)
                                .field("Caught", caught.to_string());
                            send(&mut s, &webhooks, post, Notify::Message);
                        }
                    }
                }
                let _ = app.emit("status", &s.status);
            })
            .map_err(|e| e.to_string())?;
        Ok(self.snapshot())
    }

    /// Stop fishing and let go of any held keys (on exit).
    pub fn stop_fishing(&self) {
        if let Some(stop) = self.fishing_stop.lock().unwrap().take() {
            stop.store(true, Ordering::SeqCst);
        }
        fishing::release();
    }

    pub fn snapshot(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }

    /// Start, or pause: alerts stop and the app stays open.
    pub fn set_running(&self, app: &AppHandle, on: bool) -> Result<Status, String> {
        {
            let mut s = self.shared.lock().unwrap();
            if on && !config::valid_webhook(&s.config.webhook_url) {
                return Err("Add a valid Discord webhook URL in Settings first.".into());
            }
            if on && config::valid_private_server(&s.config.private_server).is_err() {
                return Err("Add your Sol's RNG private server link in Settings first.".into());
            }
            if s.status.running == on {
                return Ok(s.status.clone());
            }
            s.status.running = on;
            let url = s.config.webhook_url.clone();
            let valid = config::valid_webhook(&url);
            if on {
                fishing::halt_all(false);
                s.started_once = true;
                s.status.started_at = Some(now_ms());
                s.status.biome_counts.clear();
                s.status.alerts_sent = 0;
                s.feed("macro", "Started");
            } else {
                // stop every mouse and keyboard action now: fishing, chores, a rejoin
                fishing::halt_all(true);
                if let Some(stop) = self.fishing_stop.lock().unwrap().take() {
                    stop.store(true, Ordering::SeqCst);
                }
                s.chores.lock().unwrap_or_else(|e| e.into_inner()).clear();
                s.rejoin = None;
                s.status.started_at = None;
                s.feed("macro", "Paused");
            }
            let post = Post::new(&url, "Macro", if on { "Macro started" } else { "Macro paused" },
                                 if on { webhook::GOOD } else { webhook::PAUSED })
                .small();
            if valid {
                self.webhooks.send(post);
            }
            // The biome you're already in gets its usual alert, right after "Macro started".
            if on && let Some(name) = s.status.biome.clone() {
                handle(&mut s, &self.webhooks, Event::BiomeStarted { name, previous: None });
                // ...but no auto pop for a biome that was already up: starting shouldn't grab Roblox
                if !s.status.fishing.on {
                    s.chores.lock().unwrap_or_else(|e| e.into_inner()).clear();
                }
            }
        };
        let snap = self.snapshot();
        let _ = app.emit("status", &snap);
        Ok(snap)
    }

    /// Stop: say so on Discord if the macro was running, then close the app.
    /// (Closing also ends fishing and lifts the merchant blocks; see lib.rs.)
    pub fn quit(&self, app: &AppHandle) {
        self.farewell();
        app.exit(0);
    }

    /// On the way out, however the app is closing (Stop, the window's X, Windows shutting
    /// down): stop fishing and, if the macro was started since the app opened (paused or
    /// not), say "Macro stopped". Waits a few seconds at most for Discord. Safe to call
    /// twice: the second time there's nothing to say.
    pub fn farewell(&self) {
        self.stop_fishing();
        let post = {
            let mut s = self.shared.lock().unwrap();
            s.status.running = false;
            s.status.started_at = None;
            // started at some point (even if paused since): close the session out
            let said_hello = std::mem::replace(&mut s.started_once, false);
            let url = s.config.webhook_url.clone();
            (said_hello && config::valid_webhook(&url))
                .then(|| Post::new(&url, "Macro", "Macro stopped", webhook::BAD).small())
        };
        if let Some(post) = post {
            // don't hang on a slow connection: give it a few seconds, then go anyway
            let _ = self.webhooks.send_wait_for(post, Duration::from_secs(5));
        }
    }

    /// Runs forever on its own thread.
    pub fn watch(shared: Arc<Mutex<Shared>>, webhooks: Arc<Webhooks>, app: AppHandle) {
        let mut follower = Follower::new();
        let mut game = Game::default();
        let mut checked: Option<Instant> = None;
        let mut gone_since: Option<Instant> = None;
        loop {
            let mut changed = false;
            for chunk in follower.poll() {
                match chunk {
                    Chunk::NewLog { path, backfill } => {
                        for l in backfill.iter().filter_map(|l| parse::parse(l)) {
                            game.apply(l); // catch up quietly
                        }
                        let mut s = shared.lock().unwrap();
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                        s.status.log_file = name.clone();
                        s.feed("log", format!("Watching {}", name.unwrap_or_default()));
                        changed = true;
                    }
                    Chunk::Lines(lines) => {
                        let events: Vec<Event> =
                            lines.iter().filter_map(|l| parse::parse(l)).flat_map(|l| game.apply(l)).collect();
                        if !events.is_empty() {
                            let mut s = shared.lock().unwrap();
                            for e in events {
                                if let Event::BiomeStarted { name, .. } = &e {
                                    crate::stats::biome(name);
                                }
                                handle(&mut s, &webhooks, e);
                            }
                            changed = true;
                        }
                    }
                }
            }

            if checked.is_none_or(|t| t.elapsed() >= PROCESS_EVERY) {
                checked = Some(Instant::now());
                let open = roblox_running();
                let mut s = shared.lock().unwrap();
                if open {
                    gone_since = None;
                    if !s.status.roblox_open {
                        s.status.roblox_open = true;
                        s.feed("roblox", "Roblox opened");
                        changed = true;
                    }
                } else if s.status.roblox_open {
                    // closed for two checks in a row, so a relaunch isn't a close
                    let since = *gone_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= PROCESS_EVERY {
                        s.status.roblox_open = false;
                        game = Game { biome: game.biome.clone(), ..Game::default() };
                        s.feed("roblox", "Roblox closed");
                        s.want_rejoin("Roblox closed");
                        let n = s.config.connection;
                        if s.status.running && n != Notify::Off {
                            let post = Post::new(&s.config.webhook_url, "Connection", "Roblox closed", webhook::BAD)
                                .join("Rejoin", &s.config.private_server);
                            send(&mut s, &webhooks, post, n);
                        }
                        changed = true;
                    }
                }
            }

            {
                let mut s = shared.lock().unwrap();
                let aura = game.aura.clone().flatten().map(|a| parse::pretty_aura(&a));
                if s.status.biome != game.biome || s.status.aura != aura
                    || s.status.in_menu != game.in_menu || s.status.disconnected != game.lost
                {
                    s.status.biome = game.biome.clone();
                    s.status.aura = aura;
                    s.status.in_menu = game.in_menu;
                    s.status.disconnected = game.lost;
                    changed = true;
                }
                if changed {
                    let _ = app.emit("status", &s.status);
                }
            }
            std::thread::sleep(TICK);
        }
    }
}

/// Rejoins at most this often before giving up (a loop means something else is wrong).
const REJOINS_MAX: usize = 3;
const REJOINS_WINDOW: Duration = Duration::from_secs(30 * 60);
/// Waiting for the new game's log, then for it to be playable.
const JOIN_WAIT: Duration = Duration::from_secs(150);
const READY_WAIT: Duration = Duration::from_secs(90);

/// Runs forever on its own thread: carries out rejoins asked for with `want_rejoin`.
pub fn watch_rejoin(shared: Arc<Mutex<Shared>>, webhooks: Arc<Webhooks>, app: AppHandle) {
    use tauri::Manager;
    let mut recent: VecDeque<Instant> = VecDeque::new();
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let (why, fish, link) = {
            let mut s = shared.lock().unwrap();
            let Some((why, fish)) = s.rejoin.take() else { continue };
            let Some(link) = crate::rejoin::deeplink(&s.config.private_server) else {
                s.feed("connection", "Can't rejoin: the private server link isn't one Roblox can open");
                continue;
            };
            recent.retain(|t| t.elapsed() < REJOINS_WINDOW);
            if recent.len() >= REJOINS_MAX {
                s.feed("connection", "Not rejoining again: it already happened 3 times in 30 minutes");
                let _ = app.emit("status", &s.status);
                continue;
            }
            s.rejoining = true;
            s.feed("connection", format!("Rejoining: {why}"));
            if s.status.running && config::valid_webhook(&s.config.webhook_url) {
                let post = Post::new(&s.config.webhook_url, "Connection", "Rejoining", webhook::PAUSED)
                    .small()
                    .description(why.clone());
                send(&mut s, &webhooks, post, Notify::Message);
            }
            let _ = app.emit("status", &s.status);
            (why, fish, link)
        };
        recent.push_back(Instant::now());
        let engine = app.state::<Engine>();
        engine.stop_fishing();
        let joined = rejoin_now(&shared, &link);
        let mut s = shared.lock().unwrap();
        s.rejoining = false;
        s.rejoin = None; // anything asked while rejoining was about this
        let ok = joined.is_ok();
        match joined {
            Ok(()) => {
                s.feed("connection", "Rejoined");
                if s.status.running && config::valid_webhook(&s.config.webhook_url) {
                    let post = Post::new(&s.config.webhook_url, "Connection", "Rejoined", webhook::GOOD).small();
                    send(&mut s, &webhooks, post, Notify::Message);
                }
            }
            Err(e) if e == "paused" => s.feed("connection", "Rejoin stopped: the macro was paused"),
            Err(e) => {
                s.feed("connection", format!("Rejoin failed: {e}"));
                s.rejoin = Some((why, fish)); // try again (the limit above stops a loop)
            }
        }
        let _ = app.emit("status", &s.status);
        let again = ok && fish;
        drop(s);
        if again {
            std::thread::sleep(Duration::from_secs(2));
            let _ = engine.set_fishing(&app, true);
        }
    }
}

/// Close Roblox, open the server, press Play, and wait till it's playable.
fn rejoin_now(shared: &Arc<Mutex<Shared>>, link: &str) -> Result<(), String> {
    let wait_fishing = Instant::now();
    let paused = || if fishing::halted() { Err("paused".to_string()) } else { Ok(()) };
    while shared.lock().unwrap().status.fishing.on && wait_fishing.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(200)); // let fishing let go of the mouse
    }
    paused()?;
    let old_log = shared.lock().unwrap().status.log_file.clone();
    if !crate::rejoin::close_roblox() {
        return Err("Roblox wouldn't close".into());
    }
    paused()?;
    std::thread::sleep(Duration::from_secs(2));
    paused()?;
    crate::rejoin::open(link)?;
    // the new game's log means it's joining
    let start = Instant::now();
    loop {
        let s = shared.lock().unwrap();
        if s.status.log_file != old_log && s.status.roblox_open {
            break;
        }
        drop(s);
        paused()?;
        if start.elapsed() > JOIN_WAIT {
            return Err("the game didn't open".into());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    // the title screen shows "In Main Menu": press Play till it's gone
    let start = Instant::now();
    let (mut seen_menu, mut presses, mut last_press) = (false, 0, None::<Instant>);
    loop {
        let (in_menu, lost) = {
            let s = shared.lock().unwrap();
            (s.status.in_menu, s.status.disconnected && s.status.log_file != old_log)
        };
        paused()?;
        if lost && start.elapsed() > Duration::from_secs(20) {
            return Err("disconnected again while joining".into());
        }
        if in_menu {
            seen_menu = true;
            if presses < 3 && last_press.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                fishing::press_play();
                presses += 1;
                last_press = Some(Instant::now());
            }
        } else if seen_menu || start.elapsed() > Duration::from_secs(60) {
            break; // past the title screen (or it never showed one)
        }
        if start.elapsed() > READY_WAIT {
            return Err("stuck on the title screen".into());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    std::thread::sleep(Duration::from_secs(8)); // let the world load
    Ok(())
}

/// Runs forever on its own thread: watches Roblox's cache for merchants.
pub fn watch_merchants(shared: Arc<Mutex<Shared>>, webhooks: Arc<Webhooks>, app: AppHandle) {
    let mut tracker = merchant::Tracker::new();
    let mut last_seen: std::collections::HashMap<&str, Instant> = Default::default();

    let mut cleaned = false;
    let mut warned_session = false;
    let mut error_shown = false;
    loop {
        std::thread::sleep(MERCHANT_EVERY);
        let tracked = shared.lock().unwrap().config.tracked_merchants();
        let Some(path) = merchant::db_path() else { continue };

        if tracked.is_empty() {
            // Not tracking: make sure no block is left in Roblox's cache (also after a crash).
            if !cleaned {
                cleaned = true;
                if let Ok(n) = merchant::unblock(&path)
                    && n > 0
                {
                    let mut s = shared.lock().unwrap();
                    s.feed("merchant", "Merchant tracking off; Roblox's merchant animations restored");
                    let _ = app.emit("status", &s.status);
                }
                tracker = merchant::Tracker::new();
            }
            continue;
        }
        cleaned = false;

        let poll = match tracker.poll(&path, &tracked) {
            Ok(p) => {
                error_shown = false;
                p
            }
            Err(e) => {
                if !error_shown {
                    error_shown = true;
                    let mut s = shared.lock().unwrap();
                    s.feed("merchant", format!("Couldn't read Roblox's cache: {e}"));
                    let _ = app.emit("status", &s.status);
                }
                continue;
            }
        };

        let mut s = shared.lock().unwrap();
        let mut changed = false;
        if poll.blocked > 0 && s.status.roblox_open && !warned_session {
            warned_session = true;
            s.feed("merchant", "Merchant tracking on. If a merchant already came this session, rejoin once so every visit is seen");
            changed = true;
        }
        for m in poll.came {
            if last_seen.get(m.name).is_some_and(|t| t.elapsed() < MERCHANT_REPEAT) {
                continue;
            }
            last_seen.insert(m.name, Instant::now());
            let now = now_ms() / 1000;
            s.feed("merchant", format!("Merchant arrived: {}", m.title));
            // auto merchant, whatever the alert is set to
            let visit = (s.status.running || s.status.fishing.on) && s.config.buys_from(m.name);
            if visit {
                let wanted = s.config.buy[m.name].iter().map(|i| (i.name.clone(), i.amount)).collect();
                queue(&s.chores, fishing::Chore::Merchant { merchant: m.name.to_string(), wanted });
            }
            let n = s.config.merchants.get(m.name).copied().unwrap_or(Notify::Message);
            if s.status.running && n != Notify::Off {
                if visit {
                    // sent once the visit has a screenshot and the stock (see merchant_done)
                    s.held_arrival = Some(HeldArrival { name: m.name, notify: n, at: now, since: Instant::now() });
                } else {
                    let post = arrival_post(&s, m, now, None);
                    send(&mut s, &webhooks, post, n);
                }
            }
            changed = true;
        }
        // a held arrival whose visit never reported (paused, or fishing waiting on a bite)
        if s.held_arrival.as_ref().is_some_and(|h| h.since.elapsed() > ARRIVAL_HOLD)
            && let Some(h) = s.held_arrival.take()
            && let Some(m) = merchant::merchant(h.name)
        {
            let post = arrival_post(&s, m, h.at, None);
            send(&mut s, &webhooks, post, h.notify);
        }
        if changed {
            let _ = app.emit("status", &s.status);
        }
    }
}

/// "Mari has arrived...", their stock if auto merchant read it, when they leave, and a
/// Join button.
fn arrival_post(s: &Shared, m: &merchant::Merchant, at: u64, stock: Option<&[String]>) -> Post {
    let mut post = Post::new(&s.config.webhook_url, "", m.arrival, m.color).thumbnail(Some(m.portrait.to_string()));
    if let Some(stock) = stock {
        post = with_stock(post, stock).line("");
    }
    post.line(format!("Leaves **<t:{}:R>**", at + MERCHANT_STAYS_S))
        .join("Join server", &s.config.private_server)
}

/// A "Stock" section: each item the shop showed, in code. Nothing read: just says so,
/// without the section.
fn with_stock(mut post: Post, stock: &[String]) -> Post {
    if stock.is_empty() {
        return post.line("Couldn't read the shop");
    }
    post = post.line("**Stock**");
    for item in stock {
        // names come from MERCHANT_ITEMS (or the buy list), never raw OCR text
        post = post.line(format!("`{}`", item.replace('`', "")));
    }
    post
}

fn send(s: &mut Shared, webhooks: &Webhooks, post: Post, notify: Notify) {
    webhooks.send(prepare(s, post, notify));
}

/// Add the mention and count the alert.
fn prepare(s: &mut Shared, mut post: Post, notify: Notify) -> Post {
    match notify {
        Notify::Ping => post = post.ping(webhook::mention(&s.config.discord_user_id)),
        Notify::Everyone => post = post.ping("@everyone"),
        Notify::Off | Notify::Message => {}
    }
    s.status.alerts_sent += 1;
    post
}

/// Wait for the biome to show on screen before taking its picture.
const BIOME_SHOT_AFTER: Duration = Duration::from_millis(1500);

/// Send `post` with a screenshot of Roblox, taken a moment from now (on another thread,
/// so the log keeps being read). If there's nothing to capture, it goes without.
fn send_with_screenshot(webhooks: &Webhooks, post: Post) {
    let webhooks = webhooks.clone();
    std::thread::spawn(move || {
        std::thread::sleep(BIOME_SHOT_AFTER);
        let post = match fishing::screen::roblox_jpeg() {
            Some(j) => post.image("screenshot.jpg", j),
            None => post,
        };
        webhooks.send(post);
    });
}

/// Queue a chore unless the same one is already waiting.
fn queue(chores: &fishing::Chores, chore: fishing::Chore) {
    let mut q = chores.lock().unwrap_or_else(|e| e.into_inner());
    if !q.contains(&chore) {
        q.push_back(chore);
    }
}

/// Tell the feed (and Discord, for the ones worth it) that a chore was done.
fn chore_done(s: &mut Shared, webhooks: &Webhooks, done: fishing::Done) {
    let url = s.config.webhook_url.clone();
    let hook = config::valid_webhook(&url);
    match done {
        fishing::Done::Jumped => s.feed("afk", "Jumped (anti-AFK)"),
        fishing::Done::Daily(None) => {}
        fishing::Done::Daily(Some(false)) => s.feed("daily", "Daily rewards were already claimed"),
        fishing::Done::Daily(Some(true)) => {
            s.feed("daily", "Claimed daily rewards");
            if hook {
                send(s, webhooks, Post::new(&url, "Daily rewards", "Claimed daily rewards", webhook::GOOD).small(), Notify::Message);
            }
        }
        fishing::Done::Popped(potions) => {
            let text: Vec<String> = potions
                .iter()
                .map(|(name, n, found)| if *found { format!("{name} x{n}") } else { format!("{name} (none found)") })
                .collect();
            s.feed("pop", format!("Used potions: {}", text.join(", ")));
            if hook {
                let mut post = Post::new(&url, "Auto pop", "Used potions", webhook::AURA).small();
                for (name, n, found) in potions {
                    post = post.field(&name, if found { format!("x{n}") } else { "none found".into() });
                }
                send(s, webhooks, post, Notify::Message);
            }
        }
        fishing::Done::Merchant(name, visit) => merchant_done(s, webhooks, &name, visit),
        fishing::Done::Reported => {}
        fishing::Done::Used(item, used) => {
            let i = item.index();
            // found or not, look again after the cooldown
            s.next_item[i] = Some(Instant::now() + item.every());
            let name = item.name();
            let line = if used { format!("Used a {name}") } else { format!("Couldn't use a {name} (none left, or the search failed)") };
            s.feed("item", line.clone());
            if hook {
                let colour = if used { webhook::AURA } else { webhook::INFO };
                send(s, webhooks, Post::new(&url, "Item", line, colour).small(), Notify::Message);
            }
        }
        fishing::Done::Selected(biome, result) => {
            let pretty = webhook::pretty_biome(&biome);
            let (wait, line) = match result {
                fishing::Selected::Used => (fishing::RECHARGE_S + 30, format!("Used the Biome Selector: {pretty}")),
                fishing::Selected::Recharging(left) => (left + 30, String::new()),
                fishing::Selected::NoSelector => (SELECT_RETRY_S, "No Biome Selector in the Inventory".into()),
                fishing::Selected::NoWindow => (SELECT_RETRY_S, "The Biome Selector's window didn't open".into()),
                fishing::Selected::Unstable => (SELECT_RETRY_S, "The Biome Selector is unstable right now".into()),
                fishing::Selected::NoDrive => (SELECT_RETRY_S, format!("Couldn't find the Drive for {pretty}")),
                fishing::Selected::Refused => (SELECT_RETRY_S, "The Biome Selector didn't take".into()),
            };
            s.next_select = Some(Instant::now() + Duration::from_secs(wait));
            if !line.is_empty() {
                s.feed("select", line);
            }
            if result == fishing::Selected::Used && hook {
                let color = config::biome(&biome).map(|b| b.color).unwrap_or(config::UNKNOWN_COLOR);
                let post = Post::new(&url, "Biome Selector", format!("Selected {pretty}"), color)
                    .thumbnail(config::thumbnail(&biome))
                    .small();
                send(s, webhooks, post, Notify::Message);
            }
        }
    }
}

/// How an auto merchant visit went, to the feed and Discord.
fn merchant_done(s: &mut Shared, webhooks: &Webhooks, name: &str, visit: fishing::Visit) {
    let url = s.config.webhook_url.clone();
    let hook = config::valid_webhook(&url);
    let m = merchant::merchant(name);
    let color = m.map_or(webhook::INFO, |m| m.color);
    let amount = |n: Option<u32>| n.map_or("max".to_string(), |n| format!("x{n}"));
    // the arrival alert held for this visit: the visit's news goes out in it
    let held = s.held_arrival.take_if(|h| h.name == name);
    let arrival = |s: &Shared, stock: Option<&[String]>| match (&held, m) {
        (Some(h), Some(m)) => Some(arrival_post(s, m, h.at, stock)),
        _ => None,
    };
    let post = match visit {
        fishing::Visit::NoTeleporter => {
            s.feed("merchant", format!("Couldn't visit {name}: no Merchant Teleporter in the Inventory"));
            match arrival(s, None) {
                Some(p) => p.field("Auto merchant", "Couldn't visit: no Merchant Teleporter in the Inventory"),
                None => Post::new(&url, "Auto merchant", format!("Couldn't visit {name}"), webhook::BAD)
                    .description("No Merchant Teleporter in the Inventory.")
                    .small(),
            }
        }
        fishing::Visit::NoShop { shot } => {
            s.feed("merchant", format!("Teleported to {name}, but their shop didn't open"));
            let post = match arrival(s, None) {
                Some(p) => p.field("Auto merchant", "Teleported, but the shop didn't open"),
                None => Post::new(&url, "Auto merchant", format!("{name}'s shop didn't open"), webhook::BAD)
                    .description("The teleport may have missed, or they'd already left.")
                    .small(),
            };
            match shot {
                // what was on screen instead, to see what went wrong
                Some(fishing::Shot(jpeg)) => post.image("no_shop.jpg", jpeg),
                None => post,
            }
        }
        fishing::Visit::Shopped { stock, bought, shot } => {
            let list: Vec<String> = bought.iter().map(|(item, n)| format!("{item} {}", amount(*n))).collect();
            s.feed(
                "merchant",
                if list.is_empty() {
                    format!("{name} had nothing on your list")
                } else {
                    format!("Bought from {name}: {}", list.join(", "))
                },
            );
            let mut post = match arrival(s, Some(&stock)) {
                Some(p) => p,
                None => with_stock(
                    Post::new(
                        &url,
                        "Auto merchant",
                        if list.is_empty() { format!("Nothing to buy from {name}") } else { format!("Bought from {name}") },
                        color,
                    )
                    .thumbnail(m.map(|m| m.portrait.to_string())),
                    &stock,
                ),
            };
            if let Some(fishing::Shot(jpeg)) = shot {
                post = post.image("shop.jpg", jpeg);
            }
            post
        }
    };
    let notify = held.map_or(Notify::Message, |h| h.notify);
    if hook {
        send(s, webhooks, post, notify);
    }
}

/// After the Biome Selector fails, try again this much later.
const SELECT_RETRY_S: u64 = 10 * 60;
const AFK_EVERY: Duration = Duration::from_secs(10 * 60);
/// After joining a server, the daily rewards window shows up a little later.
const DAILY_AFTER_JOIN: Duration = Duration::from_secs(90);

/// Runs forever on its own thread: queues the anti-AFK jump and daily rewards on their
/// timers, and does queued chores when not fishing (fishing does them between casts).
pub fn watch_chores(shared: Arc<Mutex<Shared>>, webhooks: Arc<Webhooks>, app: AppHandle) {
    let mut next_jump: Option<Instant> = None;
    let mut next_daily = crate::clock::next_daily(crate::clock::unix_now());
    let mut log: Option<String> = None;
    let mut joined: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let (chores, fishing) = {
            let mut s = shared.lock().unwrap();
            let fishing = s.status.fishing.on;
            let active = (s.status.running || fishing) && !s.rejoining && !s.config.clickless;
            let now = Instant::now();
            if !active {
                s.chores.lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            // anti-AFK: fishing clicks enough on its own
            if s.config.anti_afk && active && !fishing {
                let due = *next_jump.get_or_insert(now + AFK_EVERY);
                if now >= due {
                    queue(&s.chores, fishing::Chore::Jump);
                    next_jump = Some(now + AFK_EVERY);
                }
            } else {
                next_jump = None;
            }
            // daily rewards: after the reset, and after joining a server (a new log). A join
            // seen while paused still counts: it's claimed once the macro or fishing starts.
            if s.status.log_file != log {
                log = s.status.log_file.clone();
                joined = Some(now + DAILY_AFTER_JOIN);
            }
            let reset = crate::clock::unix_now() >= next_daily;
            if reset {
                next_daily = crate::clock::next_daily(crate::clock::unix_now());
            }
            if s.config.daily_rewards && active {
                let after_join = joined.is_some_and(|t| now >= t);
                if reset || after_join {
                    queue(&s.chores, fishing::Chore::Daily);
                }
                if after_join {
                    joined = None;
                }
            }
            // Strange Controller, Biome Randomizer: on their cooldowns, held while a rare biome is up
            let rare = s.status.biome.as_deref().is_some_and(|b| HOLD_ITEMS_IN.contains(&b));
            for item in fishing::Item::ALL {
                let on = match item {
                    fishing::Item::StrangeController => s.config.strange_controller,
                    fishing::Item::BiomeRandomizer => s.config.biome_randomizer,
                };
                let i = item.index();
                if on && active && !rare && s.next_item[i].is_none_or(|t| now >= t) {
                    queue(&s.chores, fishing::Chore::Use(item));
                    s.next_item[i] = Some(now + Duration::from_secs(SELECT_RETRY_S)); // till it reports back
                }
            }
            // Biome Selector: when it's due, only from Normal so it never replaces a biome
            let normal = s.status.biome.as_deref().is_some_and(|b| b.eq_ignore_ascii_case("NORMAL"));
            if s.config.biome_selector && active && normal && s.next_select.is_none_or(|t| now >= t) {
                queue(&s.chores, fishing::Chore::Select(s.config.selector_biome.clone()));
                s.next_select = Some(now + Duration::from_secs(SELECT_RETRY_S)); // till it reports back
            }
            (s.chores.clone(), fishing)
        };
        if fishing {
            continue;
        }
        let Some(chore) = chores.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else { continue };
        let told = |ev: fishing::Ev| {
            if let fishing::Ev::Chore(done) = ev {
                let mut s = shared.lock().unwrap();
                chore_done(&mut s, &webhooks, done);
                let _ = app.emit("status", &s.status);
            }
        };
        match fishing::run_chore(chore.clone(), told) {
            Ok(done) => {
                let mut s = shared.lock().unwrap();
                chore_done(&mut s, &webhooks, done);
                let _ = app.emit("status", &s.status);
            }
            // fishing just started: it'll take it between casts
            Err(e) if e == "busy fishing" => chores.lock().unwrap_or_else(|e| e.into_inner()).push_front(chore),
            Err(e) => {
                let mut s = shared.lock().unwrap();
                s.feed("chore", format!("Skipped a chore: {e}"));
                let _ = app.emit("status", &s.status);
            }
        }
    }
}

fn handle(s: &mut Shared, webhooks: &Webhooks, e: Event) {
    let cfg = s.config.clone();
    let running = s.status.running;
    let url = cfg.webhook_url.as_str();
    match e {
        Event::BiomeStarted { name, previous } => {
            s.feed("biome", format!("Biome started: {}", webhook::pretty_biome(&name)));
            if running {
                *s.status.biome_counts.entry(name.clone()).or_default() += 1;
            }
            // auto pop, whatever the biome's alert is set to
            let busy = running || s.status.fishing.on;
            let listed = cfg.pop.iter().find(|(b, _)| b.eq_ignore_ascii_case(&name)).map(|(_, p)| p);
            if busy && cfg.auto_pop && !cfg.clickless && let Some(list) = listed.filter(|l| !l.is_empty()) {
                let potions = list.iter().map(|p| (p.name.clone(), p.amount)).collect();
                queue(&s.chores, fishing::Chore::Pop(potions));
            }
            let n = cfg.biome_notify(&name);
            if running && n != Notify::Off {
                let color = config::biome(&name).map(|b| b.color).unwrap_or(config::UNKNOWN_COLOR);
                let mut post = Post::new(url, "Biome started", format!("Biome Started - {}", webhook::pretty_biome(&name)), color)
                    .thumbnail(config::thumbnail(&name))
                    .field("Previous", previous.as_deref().map(webhook::pretty_biome).unwrap_or_default());
                if let Some(a) = &s.status.aura {
                    post = post.field("Aura", a.clone());
                }
                let post = post.join("Join server", &cfg.private_server);
                if n == Notify::Everyone {
                    // the rarest ones come with a screenshot, so a misread is easy to spot
                    send_with_screenshot(webhooks, prepare(s, post, n));
                } else {
                    send(s, webhooks, post, n);
                }
            }
        }
        Event::BiomeEnded { name } => {
            s.feed("biome", format!("Biome ended: {}", webhook::pretty_biome(&name)));
            if running && cfg.biome_ended && cfg.biome_notify(&name) != Notify::Off {
                let color = config::biome(&name).map(|b| b.color).unwrap_or(config::UNKNOWN_COLOR);
                send(s, webhooks, Post::new(url, "Biome ended", format!("Biome Ended - {}", webhook::pretty_biome(&name)), color).thumbnail(config::thumbnail(&name)), Notify::Message);
            }
        }
        Event::Aura { name } => {
            let name = parse::pretty_aura(&name);
            s.feed("aura", format!("Aura equipped: {name}"));
            if running && cfg.aura != Notify::Off {
                let post = Post::new(url, "Aura equipped", format!("Aura Equipped - {name}"), webhook::AURA);
                send(s, webhooks, post, cfg.aura);
            }
        }
        Event::MainMenu => s.feed("roblox", "In main menu"),
        Event::Left => s.feed("connection", "Left the game"),
        Event::Lost { reason } => {
            s.feed("connection", format!("Disconnected: {reason}"));
            s.want_rejoin(format!("disconnected ({reason})"));
            if running && cfg.connection != Notify::Off {
                let post = Post::new(url, "Connection", "Disconnected", webhook::BAD)
                    .description(reason)
                    .join("Rejoin", &cfg.private_server);
                send(s, webhooks, post, cfg.connection);
            }
        }
        Event::Reconnected => {
            s.feed("connection", "Reconnected");
            if running && cfg.connection != Notify::Off {
                send(s, webhooks, Post::new(url, "Connection", "Reconnected", webhook::GOOD), Notify::Message);
            }
        }
    }
}

/// Is a Roblox client process running? (normal or Microsoft Store)
fn roblox_running() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    const NAMES: [&str; 2] = ["robloxplayerbeta.exe", "windows10universal.exe"];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return true; // can't tell; don't report a close
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut entry) != 0;
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
            if NAMES.contains(&name.as_str()) {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Posts one "Merchant arrived" alert per merchant to the webhook in your settings, built the
    /// same way watch_merchants builds them (no pings). `cargo test sample_merchants -- --ignored`
    #[test]
    #[ignore]
    fn sample_merchants() {
        let cfg = config::load();
        assert!(config::valid_webhook(&cfg.webhook_url), "no webhook in settings");
        let hooks = Webhooks::start();
        for m in merchant::MERCHANTS {
            let now = now_ms() / 1000;
            let post = Post::new(&cfg.webhook_url, "", m.arrival, m.color)
                .thumbnail(Some(m.portrait.to_string()))
                .line(format!("Leaves **<t:{}:R>**", now + MERCHANT_STAYS_S))
                .join("Join server", &cfg.private_server);
            hooks.send_wait(post).unwrap();
            println!("sent {}", m.title);
        }
    }

    /// Posts a sample of Mari's arrival alert after an auto merchant visit (stock and a shop
    /// screenshot), built by arrival_post like merchant_done does (no pings). The screenshot
    /// comes from the JPEG at SHOP_JPG. `cargo test sample_mari_visit -- --ignored`
    #[test]
    #[ignore]
    fn sample_mari_visit() {
        let engine = Engine::new(config::load());
        let s = engine.shared.lock().unwrap();
        assert!(config::valid_webhook(&s.config.webhook_url), "no webhook in settings");
        let mari = merchant::MERCHANTS.iter().find(|m| m.name == "Mari").unwrap();
        let stock: Vec<String> =
            ["Speed Potion", "Lucky Potion", "Mixed Potion", "Speed Potion L", "Lucky Potion"].map(String::from).to_vec();
        let mut post = arrival_post(&s, mari, now_ms() / 1000, Some(&stock));
        if let Ok(path) = std::env::var("SHOP_JPG") {
            post = post.image("shop.jpg", std::fs::read(path).unwrap());
        }
        Webhooks::start().send_wait(post).unwrap();
    }

    /// Runs the Stop button's goodbye with the macro marked running: posts "Macro stopped".
    /// `cargo test sample_farewell -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn sample_farewell() {
        let engine = Engine::new(config::load());
        engine.shared.lock().unwrap().started_once = true; // as if started, then paused
        let started = Instant::now();
        engine.farewell();
        println!("farewell took {:?}", started.elapsed());
        assert!(!engine.shared.lock().unwrap().status.running);
    }

    /// Posts a sample "Biome Started" alert (no ping), built like handle() builds it.
    /// `cargo test sample_biome -- --ignored`
    #[test]
    #[ignore]
    fn sample_biome() {
        let cfg = config::load();
        assert!(config::valid_webhook(&cfg.webhook_url), "no webhook in settings");
        let name = "SNOWY";
        let color = config::biome(name).map(|b| b.color).unwrap_or(config::UNKNOWN_COLOR);
        let post = Post::new(&cfg.webhook_url, "Biome started", format!("Biome Started - {}", webhook::pretty_biome(name)), color)
            .thumbnail(config::thumbnail(name))
            .field("Previous", webhook::pretty_biome("NORMAL"))
            .field("Aura", "Aquatic Flame")
            .join("Join server", &cfg.private_server);
        Webhooks::start().send_wait(post).unwrap();
    }

    fn p(biome: &str, aura: Option<Option<&str>>) -> Line {
        Line::Presence {
            biome: Some(biome.into()),
            aura: aura.map(|a| a.map(String::from)),
            main_menu: false,
        }
    }

    #[test]
    fn biome_changes() {
        let mut g = Game::default();
        assert_eq!(g.apply(p("NORMAL", None)), vec![Event::BiomeStarted { name: "NORMAL".into(), previous: None }]);
        assert_eq!(g.apply(p("NORMAL", None)), vec![]);
        assert_eq!(
            g.apply(p("GLITCHED", None)),
            vec![Event::BiomeStarted { name: "GLITCHED".into(), previous: Some("NORMAL".into()) }]
        );
        assert_eq!(
            g.apply(p("NORMAL", None)),
            vec![
                Event::BiomeEnded { name: "GLITCHED".into() },
                Event::BiomeStarted { name: "NORMAL".into(), previous: Some("GLITCHED".into()) }
            ]
        );
    }

    #[test]
    fn aura_only_after_known() {
        let mut g = Game::default();
        g.apply(p("NORMAL", Some(Some("Hades"))));
        assert_eq!(g.apply(p("NORMAL", Some(Some("Hades")))), vec![]);
        assert_eq!(g.apply(p("NORMAL", Some(Some("Eden")))), vec![Event::Aura { name: "Eden".into() }]);
        assert_eq!(g.apply(p("NORMAL", Some(None))), vec![]); // unequipped
        assert_eq!(g.apply(p("NORMAL", Some(Some("Hades")))), vec![]); // join: _None_ -> saved aura
    }

    /// `cargo test real_logs -- --ignored --nocapture`: replays your Roblox logs.
    #[test]
    #[ignore]
    fn real_logs() {
        for path in crate::logs::player_logs().into_iter().take(10).rev() {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let mut g = Game::default();
            let events: Vec<Event> = text.lines().filter_map(crate::parse::parse).flat_map(|l| g.apply(l)).collect();
            println!("{} -> biome {:?}, aura {:?}, lost {}", path.file_name().unwrap().to_string_lossy(), g.biome, g.aura, g.lost);
            for e in events {
                println!("    {e:?}");
            }
        }
    }

    #[test]
    fn connection_once() {
        let mut g = Game::default();
        assert_eq!(g.apply(Line::Joined), vec![]);
        assert_eq!(g.apply(Line::Lost("x".into())), vec![Event::Lost { reason: "x".into() }]);
        assert_eq!(g.apply(Line::Lost("y".into())), vec![]);
        assert_eq!(g.apply(Line::Joined), vec![Event::Reconnected]);
    }
}
