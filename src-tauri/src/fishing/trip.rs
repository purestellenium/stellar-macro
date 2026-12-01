//! A trip to Captain Flarg to sell the fish: respawn, square the camera with
//! Collection, walk the route, sell every kind, walk back.
//!
//! The walks are the route files in `%APPDATA%\StellarMacro\paths` (see route.rs).
//! Whether the bag is empty is read off the shop's "Sells for N" line with OCR.

use super::boxes::{Part, Ui};
use super::ocr::{self, Ocr};
use super::route::{self, Key, Step};
use super::{layout, screen, vision, Ev, Fisher, St, Stopped, R, TRIES};
use std::time::{Duration, Instant};

/// Esc, R, Enter: reset the character. The waits let each menu draw.
const RESPAWN: [(u16, f64); 3] = [(0x01, 0.6), (0x13, 0.4), (0x1C, 2.0)];
/// Walks that don't reach Flarg before giving up.
const SHOP_TRIPS: u32 = 3;
/// Each Sell All clears one kind of fish.
const SELL_MAX: u32 = 100;
const TALK_WAIT_S: f64 = 2.0;
/// A sale takes a moment to land; the sold fish stays picked till then.
const SALE_LOOKS: u32 = 15;

impl Fisher<'_> {
    pub(super) fn ui_rect(&self, ui: Ui) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = layout::ui_box_scaled(ui, self.win.w, self.win.h, self.win.dpi_scale());
        (self.win.x + l, self.win.y + t, self.win.x + r, self.win.y + b)
    }

    pub(super) fn ui_click(&self, ui: Ui, settle: f64) -> R<()> {
        let (l, t, r, b) = self.ui_rect(ui);
        self.click_at((l + r) / 2, (t + b) / 2, settle)
    }

    /// Tap a key by scan code.
    pub(super) fn tap(&self, scan: u16) -> R<()> {
        self.front()?;
        screen::scan_key(scan, true);
        let held = self.nap(0.05);
        screen::scan_key(scan, false);
        held
    }

    pub(super) fn read(&self, r: (i32, i32, i32, i32)) -> String {
        match (&self.ocr, Self::grab(r)) {
            (Some(ocr), Some(img)) => ocr.read(&img),
            _ => String::new(),
        }
    }

    // ---------------------------------------------------------------- getting there

    fn respawn(&self) -> R<()> {
        for (scan, wait) in RESPAWN {
            self.tap(scan)?;
            self.nap(wait)?;
        }
        Ok(())
    }

    fn collection_open(&self) -> bool {
        let (l, t, r, b) = self.ui_rect(Ui::CollectionList);
        let (w, h) = (r - l, b - t);
        Self::grab((l + w / 20, t + h * 2 / 5, r - w / 20, b)).is_some_and(|img| vision::collection_open(&img))
    }

    /// Open and shut Collection, which squares the camera so the walk goes the same way
    /// every time. False if it never opened or never shut.
    pub(super) fn align_camera(&self) -> R<bool> {
        let mut opened = false;
        for go in 0..TRIES {
            if go > 0 {
                self.press_chat()?; // chat can cover the Collection button too (the last go shows it again)
            }
            self.ui_click(Ui::Collection, 0.0)?;
            if self.until(1.0, || self.collection_open())? {
                opened = true;
                break;
            }
            let (x, y) = screen::cursor();
            screen::glide(x + 60, y + 120); // off it, to hover fresh
        }
        if !opened {
            return Ok(false);
        }
        for go in 0..TRIES {
            if go > 0 {
                self.press_chat()?; // chat can cover the close button: toggle it
            }
            self.ui_click(Ui::CollectionExit, 0.0)?;
            if self.until(0.6, || !self.collection_open())? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Toggle Roblox's chat window: its button in the top bar, which doesn't change with the
    /// window size but does grow with Windows' display scaling.
    fn press_chat(&self) -> R<()> {
        const CHAT_BUTTON: (f64, f64) = (138.0, 34.0); // at 100%
        let s = self.win.dpi_scale();
        self.click_at(self.win.x + (CHAT_BUTTON.0 * s) as i32, self.win.y + (CHAT_BUTTON.1 * s) as i32, 0.3)
    }

    /// Walk a route. Every key is let go at the end, stopped or not.
    fn walk(&self, steps: &[Step]) -> R<()> {
        self.front()?;
        let mut held: Vec<Key> = vec![];
        let mut out = Ok(());
        for step in steps {
            for k in held.iter().filter(|k| !step.keys.contains(k)) {
                screen::scan_key(k.scan(), false);
            }
            for k in step.keys.iter().filter(|k| !held.contains(k)) {
                screen::scan_key(k.scan(), true);
            }
            held = step.keys.clone();
            if let Err(e) = self.nap(step.secs) {
                out = Err(e);
                break;
            }
        }
        for k in &held {
            screen::scan_key(k.scan(), false);
        }
        out
    }

    // ---------------------------------------------------------------- Captain Flarg

    /// Where a dialogue choice is on screen (green = a reply, red = Leave), or None.
    pub(super) fn choice(&self, green: bool) -> Option<(i32, i32)> {
        let (l, t, r, b) = self.ui_rect(Ui::Choices);
        let img = Self::grab((l, t, r, b))?;
        vision::choice(&img, green).map(|(x, y)| (l + x as i32, t + y as i32))
    }

    pub(super) fn dialogue_up(&self) -> bool {
        self.choice(true).is_some() && self.choice(false).is_some()
    }

    /// Wait for Flarg's choices, pressing E once more if they don't come. With the text
    /// reader loaded (selling) it reads "Sell Fish" off the buttons; colours alone can be
    /// fooled by sunlit grass behind a dialogue that isn't up yet. Without it, both colours
    /// (green Open Shop and red Leave) have to show.
    fn talked(&self) -> R<bool> {
        for go in 0..2 {
            if go == 1 {
                self.tap(Key::E.scan())?;
            }
            for _ in 0..2 {
                self.ui_click(Ui::SkipDialogue, 0.05)?;
            }
            let end = Instant::now() + Duration::from_secs_f64(TALK_WAIT_S);
            while Instant::now() < end {
                if self.choices_up() {
                    self.nap(0.3)?; // the choices finish fading in, or the first click is lost
                    return Ok(true);
                }
                self.nap(0.1)?;
            }
        }
        Ok(false)
    }

    fn choices_up(&self) -> bool {
        match self.ocr {
            Some(_) => ocr::fuzzy_has(&self.read(self.ui_rect(Ui::Choices)), "sell"),
            None => self.dialogue_up(),
        }
    }

    /// Press Leave until the dialogue is gone; `skip` clicks "Click to skip" first.
    pub(super) fn leave_dialogue(&self, skip: bool) -> R<()> {
        for _ in 0..TRIES {
            if !self.dialogue_up() {
                break;
            }
            if skip {
                self.ui_click(Ui::SkipDialogue, 0.2)?;
                if !self.dialogue_up() {
                    break;
                }
            }
            if let Some((x, y)) = self.choice(false) {
                self.click_at(x, y, 0.3)?;
            }
        }
        Ok(())
    }

    /// N from the "Sells for N" line under the picked fish, or None if unread.
    fn sells_for(&self) -> Option<u64> {
        let (l, _, _, name_bottom) = self.ui_rect(Ui::ProductName);
        let (_, sell_top, r, _) = self.ui_rect(Ui::SellAll);
        ocr::sells_for(&self.read((l, name_bottom, r, sell_top)))
    }

    /// Sell All for each kind of fish till the first slot sells for nothing. Returns the
    /// kinds sold.
    fn sell(&mut self) -> R<u32> {
        self.ui_click(Ui::FirstChoice, 0.4)?; // the middle of the choices: Sell Fish
        self.nap(1.0)?; // the shop opens over the dialogue (no Leave: a missed click would leave)
        self.ui_click(Ui::SellTab, 0.2)?;
        let mut sold = 0;
        while sold < SELL_MAX {
            let mut worth = None;
            for _ in 0..TRIES {
                self.ui_click(Ui::FirstSlot, 0.3)?;
                worth = self.sells_for();
                if worth.is_some() {
                    break;
                }
            }
            if !worth.is_some_and(|n| n > 0) {
                break; // empty (or unreadable): done
            }
            self.ui_click(Ui::SellAll, 0.4)?;
            let mut confirm = false;
            for _ in 0..10 {
                if ocr::fuzzy_has(&self.read(self.ui_rect(Ui::ConfirmSell)), "sell") {
                    confirm = true;
                    break;
                }
                self.nap(0.2)?;
            }
            if !confirm {
                break;
            }
            self.ui_click(Ui::ConfirmSell, 0.5)?;
            sold += 1;
            for _ in 0..SALE_LOOKS {
                if !self.sells_for().is_some_and(|n| n > 0) {
                    break; // landed
                }
                self.nap(0.2)?;
            }
        }
        self.ui_click(Ui::ShopClose, 0.4)?;
        self.leave_dialogue(true)?; // the dialogue outlives the shop
        Ok(sold)
    }

    // ---------------------------------------------------------------- the trip

    /// Load the text reader, downloading it the first time.
    pub(super) fn ensure_ocr(&mut self) -> R<()> {
        if self.ocr.is_none() {
            self.tell(Ev::State(if Ocr::is_downloaded() {
                "Loading the text reader"
            } else {
                "Downloading the text reader (first time only)"
            }));
            self.ocr = Some(Ocr::load().map_err(Stopped::Gave)?);
        }
        Ok(())
    }

    /// Respawn, walk to Captain Flarg (selling if `sell`), then on to the fishing spot.
    /// The caller casts after. Also how fishing gets to the spot when it starts elsewhere:
    /// the walk to the spot starts at Flarg.
    pub(super) fn trip(&mut self, sell: bool) -> R<()> {
        if sell {
            self.ensure_ocr()?;
        }
        let (to_shop, to_spot) =
            if self.opts.vip { (route::TO_SHOP_VIP, route::TO_SPOT_VIP) } else { (route::TO_SHOP, route::TO_SPOT) };
        let shop = route::load(to_shop).map_err(|e| Stopped::Gave(format!("Couldn't read the route {e}")))?;
        let spot = route::load(to_spot).map_err(|e| Stopped::Gave(format!("Couldn't read the route {e}")))?;
        if self.window_state() == Some(St::Line) {
            self.fclick(Part::FishButton, 0.3)?; // reel in first: Exit
        }
        let mut there = false;
        for trip in 1..=SHOP_TRIPS {
            self.tell(Ev::State("Walking to Captain Flarg"));
            self.respawn()?;
            if !self.align_camera()? {
                if trip == SHOP_TRIPS {
                    return Err(Stopped::Gave(
                        "Collection wouldn't open to line up the camera, so the walk to Captain Flarg would go wrong."
                            .into(),
                    ));
                }
                continue;
            }
            self.walk(&shop)?;
            self.nap(0.3)?;
            if self.talked()? {
                there = true;
                break;
            }
        }
        if !there {
            return Err(Stopped::Gave(format!(
                "Couldn't reach Captain Flarg after {SHOP_TRIPS} tries. Check the route in {}.",
                route::dir().display()
            )));
        }
        if sell {
            self.tell(Ev::State("Selling"));
            let sold = self.sell()?;
            self.tell(Ev::Sold(sold));
            self.after_sell = true;
            self.since_sell = 0;
        } else {
            self.leave_dialogue(true)?; // only passing by
        }
        self.tell(Ev::State("Walking to the fishing spot"));
        self.nap(0.2)?;
        self.walk(&spot)?;
        self.zoomed = false; // respawning reset the camera
        self.dry = 0;
        Ok(())
    }
}
