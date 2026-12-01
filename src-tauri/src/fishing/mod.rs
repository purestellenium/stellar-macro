//! Auto fishing: cast, wait for the bite, reel by the bar colour, close the
//! catch, repeat. When the bag fills up it can walk to Captain Flarg and sell
//! (trip.rs, along the route files in route.rs), then walk back.
//!
//! Ported from MMacro's fishing.py (ManasAarohi1/MMacro, GPL-3.0): the same
//! screen boxes, colour tests and timings, in Rust.
//!
//! Unlike the rest of Stellar Macro this reads the screen and drives the
//! mouse, so Roblox has to stay visible and in front while it runs.

mod boxes;
mod chores;
mod selector;
mod shop;
mod items;
mod layout;
mod ocr;
pub mod route;
pub mod screen;
mod trip;
mod vision;

use boxes::Part;
use screen::{Img, Window};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use vision::{Kind, Rgb, Side};

const VK_O: u16 = 0x4F;
/// Pressed anywhere, stops fishing.
pub const VK_STOP: u16 = 0x72; // F3

/// Zoomed in, the bobber is lost.
const ZOOM_FIRST: f64 = 1.5;
const ZOOM_TOPUP: f64 = 0.3;
const BITE_WHITE: i32 = 200; // icon lit ~245, dark under 40
const BITE_CAP: i32 = 244; // so a tinted bite still counts
const BITE_POLL: Duration = Duration::from_millis(50);
const BITE_WAIT: f64 = 8.0;
const DRY_CASTS: u32 = 2; // casts doing nothing = full bag
const REEL_S: f64 = 9.0;
const THIN: f64 = 20.0 / 405.0; // 20 px of a 405 px bar
const LOST_S: f64 = 1.5; // bar colour gone: click slow
const NO_BITE_S: f64 = 30.0;
const NO_BITES_MAX: u32 = 4; // ~2 minutes of nothing: stop
const REEL_MIN_S: f64 = 1.0;
const BAR_SHOWS_S: f64 = 1.5;
const GONE_LOOKS: u32 = 3; // misses in a row = reel over
const CLOSE_WAIT_S: f64 = 0.2;
const X_SHOWS_S: f64 = 2.5; // X shows ~1.9 s after the reel
const SEE_CAST_S: f64 = 2.0;
const LOST_RUN: u32 = 5; // "got away" streak = catch window unseen
const SEE_CATCH_S: f64 = 5.0;
const SEE_SHUT_S: f64 = 1.5;
const TRIES: u32 = 3;

/// What the fishing thread tells the app.
#[derive(Debug, Clone)]
pub enum Ev {
    State(&'static str),
    Caught,
    Failed,
    Lost,
    /// Back from Captain Flarg, having sold this many kinds of fish.
    Sold(u32),
    /// A queued chore was done between casts.
    Chore(Done),
}

pub use chores::{Chore, Chores, Done, MAX_POP};
pub use items::Item;
pub use selector::{Selected, DRIVES, RECHARGE_S};
pub use shop::{Shot, Visit, MAX_BUY, MERCHANT_ITEMS};

/// Held while something drives the mouse and keys (fishing, or a chore), so two things
/// never click at once.
static DRIVING: Mutex<()> = Mutex::new(());

/// How to fish.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Walk to Captain Flarg and sell when the bag is full (else stop).
    pub sell: bool,
    /// Also sell after this many catches (0: only when full). A full bag can make the
    /// game's UI lag, so some people like selling sooner.
    pub sell_every: u32,
    /// The VIP gamepass walks faster: use the VIP routes.
    pub vip: bool,
}

/// Why fishing ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// Stop pressed in the app.
    ByUser,
    /// F3 held.
    ByKey,
    /// Fishing gave up; the reason is for the user.
    Gave(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum St {
    /// Fish button showing (blue): line in.
    Fish,
    /// Exit button showing (red): line out.
    Line,
    Catch,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landed {
    Caught,
    Lost,
    Failed,
}

type R<T> = Result<T, Stopped>;

fn gave<T>(why: &str) -> R<T> {
    Err(Stopped::Gave(why.to_string()))
}

/// Click the title screen's Play button. False if Roblox's window isn't there.
pub fn press_play() -> bool {
    let Some(win) = screen::roblox() else { return false };
    if !win.focus() {
        return false;
    }
    let (l, t, r, b) = layout::ui_box_scaled(boxes::Ui::Play, win.w, win.h, win.dpi_scale());
    screen::glide_click(win.x + (l + r) / 2, win.y + (t + b) / 2)
}

/// Lets go of everything fishing might hold. Safe to call any time.
pub fn release() {
    screen::key(VK_O, false);
    screen::left(false);
    screen::right(false);
}

/// Pausing the macro: stop everything that drives the mouse or keyboard (fishing, chores,
/// rejoining) at its next look, and let go of anything held. `false` allows it again.
pub fn halt_all(on: bool) {
    screen::set_halted(on);
    if on {
        release();
    }
}

pub fn halted() -> bool {
    screen::halted()
}

/// Fish until stopped. Blocks; run it on its own thread.
/// `chores` queued by the engine are done between casts.
pub fn run(
    win: Window,
    stop: Arc<AtomicBool>,
    chores: Chores,
    opts: Options,
    on: impl FnMut(Ev),
) -> Stopped {
    let _driving = DRIVING.lock().unwrap_or_else(|e| e.into_inner());
    // F3, tapped anywhere (a hotkey, so a quick tap isn't missed between looks)
    let f3 = Arc::new(AtomicBool::new(false));
    let flag = f3.clone();
    let _stop_key = screen::hotkey(VK_STOP, move || flag.store(true, Ordering::SeqCst));
    let mut f = Fisher::new(win, stop, f3, chores, opts, Box::new(on));
    let out = f.fish().err().unwrap_or(Stopped::ByUser);
    release();
    out
}

/// Do a chore now, outside fishing (which does its own between casts). Brings Roblox to the
/// front for it, then gives the front back to whatever had it. `on` hears what happens along
/// the way (an item reports itself the moment it's used).
pub fn run_chore(chore: Chore, on: impl FnMut(Ev)) -> Result<Done, String> {
    let Ok(_driving) = DRIVING.try_lock() else { return Err("busy fishing".into()) };
    let win = screen::roblox().ok_or("Roblox isn't open")?;
    let before = screen::foreground();
    let no = Arc::new(AtomicBool::new(false));
    // F3 stops it, tapped or held (a hotkey, so a quick tap isn't missed between looks)
    let f3 = Arc::new(AtomicBool::new(false));
    let flag = f3.clone();
    let _stop_key = screen::hotkey(VK_STOP, move || flag.store(true, Ordering::SeqCst));
    let idle: Chores = Default::default();
    let mut f = Fisher::new(win, no, f3, idle, Options::default(), Box::new(on));
    let out = f.chore(chore).map_err(|e| match e {
        Stopped::Gave(why) => why,
        Stopped::ByKey => "stopped with F3".into(),
        Stopped::ByUser => "the macro was paused".into(),
    });
    release();
    if before != win.hwnd {
        screen::set_foreground(before);
    }
    out
}

impl<'a> Fisher<'a> {
    fn new(
        win: Window,
        stop: Arc<AtomicBool>,
        f3: Arc<AtomicBool>,
        chores: Chores,
        opts: Options,
        on: Box<dyn FnMut(Ev) + 'a>,
    ) -> Self {
        Fisher {
            win,
            stop,
            f3,
            chores,
            opts,
            ocr: None,
            after_sell: false,
            since_sell: 0,
            on,
            bugged: false,
            peak: 0,
            dipped: false,
            idle: 0,
            zoomed: false,
            cast_at: Instant::now(),
            dry: 0,
            lost_run: 0,
            no_bites: 0,
        }
    }
}

struct Fisher<'a> {
    win: Window,
    stop: Arc<AtomicBool>,
    /// F3 was pressed.
    f3: Arc<AtomicBool>,
    /// Jobs from the engine, done between casts.
    chores: Chores,
    opts: Options,
    /// The text reader, loaded when selling first needs it.
    ocr: Option<ocr::Ocr>,
    /// Just back from selling: a full bag now means selling didn't work.
    after_sell: bool,
    /// Catches since the last sale.
    since_sell: u32,
    on: Box<dyn FnMut(Ev) + 'a>,
    /// The prompt window sometimes sits centred, buttons higher.
    bugged: bool,
    peak: i32,
    dipped: bool,
    idle: i32,
    zoomed: bool,
    cast_at: Instant,
    dry: u32,
    lost_run: u32,
    no_bites: u32,
}

impl Fisher<'_> {
    // ---------------------------------------------------------------- control

    fn halt(&self) -> R<()> {
        if screen::halted() {
            return Err(Stopped::ByUser); // the macro was paused
        }
        // the hotkey, or F3 held if another app has the hotkey
        if self.f3.load(Ordering::SeqCst) || screen::held(VK_STOP) {
            self.stop.store(true, Ordering::SeqCst);
            return Err(Stopped::ByKey);
        }
        if self.stop.load(Ordering::SeqCst) {
            return Err(Stopped::ByUser);
        }
        Ok(())
    }

    fn nap(&self, secs: f64) -> R<()> {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.halt()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        self.halt()
    }

    /// Wait until `done` holds, checking every 50 ms, for at most `secs`. True if it did.
    fn until(&self, secs: f64, done: impl Fn() -> bool) -> R<bool> {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            if done() {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            self.nap(0.05)?;
        }
    }

    fn tell(&mut self, ev: Ev) {
        (self.on)(ev);
    }

    /// Re-measure Roblox's window; give up if it's gone.
    fn refresh(&mut self) -> R<()> {
        match self.win.refresh() {
            Some(w) => {
                self.win = w;
                Ok(())
            }
            None => gave("Roblox's window closed or was minimised."),
        }
    }

    fn front(&self) -> R<()> {
        if self.win.focus() { Ok(()) } else { gave("Roblox isn't the window in front, so clicks would go elsewhere.") }
    }

    // ---------------------------------------------------------------- where things are

    /// Vertical offset of the centred (bugged) window, in pixels.
    fn shift(&self, on: bool) -> i32 {
        if !on {
            return 0;
        }
        let (_, t, _, b) = layout::part_box_scaled(Part::PromptRoot, self.win.w, self.win.h, self.win.dpi_scale());
        self.win.h / 2 - (t + b) / 2
    }

    /// A part's box on screen; `on` = in the centred spot (the catch window never moves).
    fn rect_at(&self, part: Part, on: bool) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = layout::part_box_scaled(part, self.win.w, self.win.h, self.win.dpi_scale());
        let dy = if part.in_result() { 0 } else { self.shift(on) };
        (self.win.x + l, self.win.y + t + dy, self.win.x + r, self.win.y + b + dy)
    }

    fn rect(&self, part: Part) -> (i32, i32, i32, i32) {
        self.rect_at(part, self.bugged)
    }

    fn centre(&self, part: Part) -> (i32, i32) {
        let (l, t, r, b) = self.rect(part);
        ((l + r) / 2, (t + b) / 2)
    }

    fn grab(r: (i32, i32, i32, i32)) -> Option<Img> {
        screen::grab(r.0, r.1, r.2, r.3)
    }

    // ---------------------------------------------------------------- input

    fn click_at(&self, x: i32, y: i32, settle: f64) -> R<()> {
        self.front()?;
        screen::glide_click(x, y);
        self.nap(settle)
    }

    /// Click a button where it is now. The catch X also clicks the centred window's X.
    fn fclick(&self, part: Part, settle: f64) -> R<()> {
        if part != Part::ResultClose {
            let (x, y) = self.centre(part);
            return self.click_at(x, y, settle);
        }
        let (x, y) = self.centre(Part::ResultClose);
        self.click_at(x, y, 0.0)?;
        let (_, t, r, _) = self.rect_at(Part::PromptRoot, true);
        let k = self.win.h as f64 / 1080.0;
        self.click_at(r - (8.0 * k).round() as i32, t + (9.0 * k).round() as i32, 0.0)?;
        self.nap(settle)
    }

    // ---------------------------------------------------------------- reading the screen

    fn button_state(&self, on: bool) -> Option<St> {
        let img = Self::grab(self.rect_at(Part::FishButton, on))?;
        let (blue, red) = (vision::share(&img, Kind::Blue), vision::share(&img, Kind::Red));
        if blue >= 0.02 && red < 0.005 {
            Some(St::Fish)
        } else if red >= 0.02 && blue < 0.005 {
            Some(St::Line)
        } else {
            None
        }
    }

    fn centred_edge(&self) -> bool {
        let (l, t, r, _) = self.rect_at(Part::PromptRoot, true);
        let cut = (r - l) / 10;
        Self::grab((l + cut, t - 4, r - cut, t + 8)).is_some_and(|img| vision::centred_edge(&img))
    }

    /// Catch/failed window, Fish, Exit, or None if unsure. Seeing the button centred sets `bugged`.
    fn window_state(&mut self) -> Option<St> {
        if let Some(x) = Self::grab(self.rect_at(Part::ResultX, false))
            && vision::share(&x, Kind::White) >= 0.03
            && vision::share(&x, Kind::Dark) >= 0.5
            && let Some(top) = Self::grab(self.rect_at(Part::ResultHeader, false))
        {
            if vision::share(&top, Kind::Red) >= 0.05 {
                return Some(St::Failed);
            }
            if vision::share(&top, Kind::Text) >= 0.03 {
                return Some(St::Catch); // title colour varies by fish
            }
        }
        for on in [false, true] {
            if let Some(st) = self.button_state(on)
                && (!on || self.centred_edge())
            {
                self.bugged = on;
                return Some(st);
            }
        }
        None
    }

    /// Wait for a state; returns the last seen. None counts only after 3 looks in a row.
    fn wait_state(&mut self, want: impl Fn(Option<St>) -> bool, secs: f64) -> R<Option<St>> {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        let (mut st, mut blank) = (None, 0);
        while Instant::now() < end {
            self.halt()?;
            st = self.window_state();
            blank = if st.is_none() { blank + 1 } else { 0 };
            if want(st) && (st.is_some() || blank >= 3) {
                return Ok(st);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(st)
    }

    /// Catch bar showing? None if it couldn't be read. `new` also wants it still empty inside.
    fn catch_bar_up(&self, new: bool) -> Option<bool> {
        let (l, t, r, b) = self.rect(Part::CatchBar);
        let pad = (b - t).max(3); // windowed Roblox draws it a few px off
        Self::grab((l, t - pad, r, b + pad)).map(|img| vision::catch_bar(&img, new))
    }

    /// The bar between its two light outline lines, looked for around the box; the box if unseen.
    fn bar_rows(&self, bar: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = bar;
        let pad = ((b - t) / 2).max(4);
        let Some(img) = Self::grab((l, t - pad, r, b + pad)) else { return bar };
        let on = vision::light_rows(&img, 110, 0.9);
        let h = (b - t) as f64;
        match (on.first(), on.last()) {
            (Some(&a), Some(&z)) if on.len() >= 2 && (z - a) as f64 >= 0.6 * h && (z - a) as f64 <= 1.5 * h => {
                (l, t - pad + a as i32 + 1, r, t - pad + z as i32)
            }
            _ => bar,
        }
    }

    /// The zone colour where the zone starts, once two looks agree.
    fn sample(&self, bar: (i32, i32, i32, i32)) -> R<Option<Rgb>> {
        let w = bar.2 - bar.0;
        let (x0, x1) = (bar.0 + w * 186 / 405, bar.0 + w * 206 / 405);
        let mut last: Option<Rgb> = None;
        for _ in 0..60 {
            let c = Self::grab((x0, bar.1, x1, bar.3)).and_then(|img| vision::sample_colour(&img));
            if let (Some(c), Some(l)) = (c, last)
                && (0..3).all(|i| (c[i] - l[i]).abs() <= 8)
            {
                return Ok(Some(c));
            }
            self.halt()?;
            last = c;
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(last)
    }

    fn icon_level(&self) -> i32 {
        let (x, y) = self.centre(Part::Icon);
        screen::grab(x, y, x + 1, y + 1).map_or(0, |i| *i.at(0, 0).iter().min().unwrap() as i32)
    }

    // ---------------------------------------------------------------- fishing

    /// Zoom out, press Fish, and check the line went out (retrying a few times).
    fn cast(&mut self) -> R<()> {
        let mut moved = false;
        loop {
            let next = self.chores.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            let Some(chore) = next else { break };
            self.tell(Ev::State(if matches!(chore, Chore::Merchant { .. }) { "Visiting the merchant" } else { "Doing a chore" }));
            let done = self.chore(chore)?;
            // a merchant teleport leaves the fishing spot behind
            moved |= matches!(done, Done::Merchant(_, ref v) if *v != Visit::NoTeleporter);
            self.tell(Ev::Chore(done));
        }
        if moved {
            self.trip(false)?;
        }
        self.front()?;
        let zoom = if self.zoomed { ZOOM_TOPUP } else { ZOOM_FIRST };
        screen::key(VK_O, true);
        let held = self.nap(zoom);
        screen::key(VK_O, false);
        held?;
        self.zoomed = true;
        for _ in 0..TRIES {
            if matches!(self.window_state(), Some(St::Catch | St::Failed)) {
                self.fclick(Part::ResultClose, 0.3)?; // a late catch window covers Fish
            }
            self.fclick(Part::FishButton, 0.1)?;
            let st = self.wait_state(|s| !matches!(s, Some(St::Fish | St::Catch | St::Failed)), SEE_CAST_S)?;
            if !matches!(st, Some(St::Fish | St::Catch | St::Failed)) {
                break;
            }
            self.fclick(Part::ResultClose, 0.3)?; // a centred window can leave Fish dead
        }
        self.cast_at = Instant::now();
        self.idle = self.icon_level();
        self.peak = 0;
        self.dipped = false;
        self.tell(Ev::State("Waiting for a bite"));
        Ok(())
    }

    /// True once the icon lights up after being dark since the cast, or the catch bar shows.
    fn bitten(&mut self, within: f64) -> R<bool> {
        let (x, y) = self.centre(Part::Icon);
        let white = BITE_CAP.min(BITE_WHITE.max(self.idle + 30));
        let end = Instant::now() + Duration::from_secs_f64(within);
        while Instant::now() < end {
            self.halt()?;
            let level = screen::grab(x, y, x + 1, y + 1).map_or(0, |i| *i.at(0, 0).iter().min().unwrap() as i32);
            self.peak = self.peak.max(level);
            if level < white {
                self.dipped = true;
            } else if self.dipped {
                return Ok(true);
            }
            if self.catch_bar_up(true) == Some(true) {
                return Ok(true); // some sizes only flash the icon
            }
            std::thread::sleep(BITE_POLL);
        }
        Ok(false)
    }

    /// Click while the zone is thin or gone, until the catch bar goes. None if no bar showed.
    fn reel(&mut self) -> R<Option<u32>> {
        let bar = self.rect(Part::Bar);
        let park = self.centre(Part::FishButton);
        self.front()?;
        screen::glide(park.0, park.1);
        let end = Instant::now() + Duration::from_secs_f64(BAR_SHOWS_S);
        let mut up = self.catch_bar_up(true) == Some(true);
        while !up && Instant::now() < end {
            self.halt()?;
            std::thread::sleep(Duration::from_millis(20));
            up = self.catch_bar_up(true) == Some(true);
        }
        if !up && matches!(self.wait_state(|s| s.is_some(), 1.0)?, Some(St::Line | St::Fish)) {
            return Ok(None); // no bar: a click would hit Exit
        }
        self.tell(Ev::State("Reeling"));
        let bar = self.bar_rows(bar);
        let mut colour = self.sample(bar)?;
        let bar = self.bar_rows(bar);
        let thin = ((THIN * (bar.2 - bar.0) as f64).round() as usize).max(3);
        let start = Instant::now();
        let (mut clicks, mut seen, mut gone) = (0u32, false, 0u32);
        let (mut missing, mut plain): (Option<Instant>, bool) = (None, false);
        while start.elapsed().as_secs_f64() < REEL_S {
            self.halt()?;
            let up = self.catch_bar_up(false);
            seen |= up == Some(true);
            gone = if seen && up == Some(false) { gone + 1 } else { 0 };
            if gone >= GONE_LOOKS && start.elapsed().as_secs_f64() >= REEL_MIN_S {
                break; // don't click the catch window
            }
            let Some(c) = colour.filter(|c| !vision::bad_colour(*c)) else {
                screen::click(); // no zone colour: click slow
                clicks += 1;
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            let Some(img) = Self::grab(bar) else { continue };
            let span = vision::run_span(&img, c);
            missing = if span.is_some() { None } else { missing.or(Some(Instant::now())) };
            if missing.is_some_and(|m| m.elapsed().as_secs_f64() >= LOST_S) {
                screen::click();
                clicks += 1;
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            let side = span.filter(|s| s.0 >= thin).and_then(|s| vision::left_of(&img, s.1));
            if side == Some(Side::Empty) {
                plain = true; // a late look took the zone without the fill under it
            } else if side == Some(Side::Fill) && plain {
                if let Some(m) = vision::left_median(&img, span.unwrap().1).filter(|m| !vision::bad_colour(*m)) {
                    colour = Some(m); // the fill is in the zone now: its colour
                    plain = false;
                }
            }
            if span.is_none_or(|s| s.0 < thin) || side == Some(Side::Empty) {
                screen::click();
                clicks += 1;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(Some(clicks))
    }

    /// Shut the catch window once its X shows.
    fn close_catch(&mut self) -> R<Landed> {
        self.nap(CLOSE_WAIT_S)?;
        let (rl, rt, rr, rb) = self.rect(Part::ResultClose);
        let x = ((rl + rr) / 2, (rt + rb) / 2);
        screen::glide(x.0, x.1); // hover the X, click as it shows
        let start = Instant::now();
        let mut st;
        loop {
            self.halt()?;
            st = self.window_state();
            let waited = start.elapsed().as_secs_f64();
            if matches!(st, Some(St::Catch | St::Failed)) || waited > SEE_CATCH_S {
                break; // slow PCs draw it late
            }
            if st.is_none() && waited > X_SHOWS_S {
                break; // unreadable: assume the X is up
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if matches!(st, Some(St::Fish | St::Line)) {
            return Ok(Landed::Lost);
        }
        let seen = matches!(st, Some(St::Catch | St::Failed));
        if seen {
            self.click_at(x.0, x.1, 0.05)?;
        }
        if st == Some(St::Failed) {
            if !seen {
                self.fclick(Part::ResultClose, 0.1)?;
            }
            return Ok(Landed::Failed);
        }
        if seen {
            return Ok(Landed::Caught); // still up: the cast shuts it
        }
        for _ in 0..TRIES {
            self.fclick(Part::ResultClose, 0.1)?;
            if self.wait_state(|s| s != Some(St::Catch), SEE_SHUT_S)? != Some(St::Catch) {
                break;
            }
        }
        Ok(Landed::Caught)
    }

    /// No fishing window at all on three looks in a row.
    fn no_menu(&mut self) -> R<bool> {
        for _ in 0..3 {
            if self.window_state().is_some() {
                return Ok(false);
            }
            self.nap(0.15)?;
        }
        Ok(true)
    }

    fn no_bite(&mut self) -> R<()> {
        self.no_bites += 1;
        if self.no_bites >= NO_BITES_MAX {
            return gave("Nothing bit for 2 minutes. Check you're standing at your fishing spot.");
        }
        self.tell(Ev::State("No bite, casting again"));
        self.fclick(Part::ResultClose, 0.1)?;
        self.nap(1.0)?;
        self.cast()
    }

    /// At the spot after a walk: the Fish button should show.
    fn after_trip(&mut self) -> R<()> {
        self.nap(0.5)?;
        if self.window_state().is_none() && self.no_menu()? {
            return gave("Walked to the fishing spot but the Fish button isn't showing. Check the to-spot route.");
        }
        self.cast()
    }

    fn fish(&mut self) -> R<()> {
        if self.opts.sell {
            self.ensure_ocr()?; // download it now, not with a full bag
        }
        self.refresh()?;
        self.front()?;
        self.nap(0.3)?;
        // always start from the same place: respawn and walk to the spot (via Captain
        // Flarg, selling on the way if that's on), wherever the player is standing
        self.trip(self.opts.sell)?;
        self.after_trip()?;
        loop {
            self.refresh()?;
            if self.bitten(BITE_WAIT)? {
                let Some(_clicks) = self.reel()? else {
                    if self.cast_at.elapsed().as_secs_f64() >= NO_BITE_S {
                        self.no_bite()?;
                    }
                    continue;
                };
                let mut landed = self.close_catch()?;
                self.dry = 0;
                self.after_sell = false;
                self.no_bites = 0;
                if landed == Landed::Lost {
                    self.lost_run += 1;
                    if self.lost_run >= LOST_RUN {
                        self.fclick(Part::ResultClose, 0.1)?; // catch window unseen: count it
                        landed = Landed::Caught;
                    } else if self.window_state() == Some(St::Line) {
                        continue; // line still out: casting now would press Exit
                    }
                } else {
                    self.lost_run = 0;
                }
                self.tell(match landed {
                    Landed::Caught => Ev::Caught,
                    Landed::Failed => Ev::Failed,
                    Landed::Lost => Ev::Lost,
                });
                if landed == Landed::Caught {
                    self.since_sell += 1;
                }
                if self.opts.sell && self.opts.sell_every > 0 && self.since_sell >= self.opts.sell_every {
                    self.trip(true)?;
                    self.after_trip()?;
                    continue;
                }
                self.cast()?;
                continue;
            }
            match self.window_state() {
                Some(St::Failed) => {
                    self.fclick(Part::ResultClose, 0.1)?;
                    self.tell(Ev::Failed);
                    self.cast()?;
                    continue;
                }
                Some(St::Catch) => {
                    // catch window came late
                    self.fclick(Part::ResultClose, 0.1)?;
                    self.tell(Ev::Caught);
                    self.cast()?;
                    continue;
                }
                Some(St::Fish) => {
                    self.nap(0.3)?;
                    if self.window_state() == Some(St::Fish) {
                        self.dry += 1;
                        if self.dry > DRY_CASTS {
                            self.dry = 0;
                            if !self.opts.sell {
                                return gave("Your fish bag looks full. Sell your fish, then start again.");
                            }
                            if self.after_sell {
                                return gave("Your bag is still full right after selling, so selling didn't work.");
                            }
                            self.trip(true)?;
                            self.after_trip()?;
                            continue;
                        }
                        self.cast()?;
                        continue;
                    }
                }
                _ => {}
            }
            if self.cast_at.elapsed().as_secs_f64() >= NO_BITE_S {
                self.no_bite()?;
            }
        }
    }
}
