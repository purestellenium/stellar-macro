//! Biome Selector: use it from the Inventory, click the picked biome's Drive, then Confirm.
//!
//! The window bobs a little and the Drives scroll, so the Drive is found by its border
//! colour (Confirm takes the same colour once a Drive is picked), not by fixed spots. The
//! window's state (ready, recharging n%, unstable) is read with OCR.

use super::boxes::Ui;
use super::screen::{self, Img};
use super::{Fisher, R};

/// Biome, its Drive, and the Drive's border colour, in list order.
pub const DRIVES: &[(&str, &str, [u8; 3])] = &[
    ("STARFALL", "Radiant Star Drive", [28, 115, 255]),
    ("HELL", "Infernal Flame Drive", [255, 55, 55]),
    ("NULL", "Unknown Void Drive", [255, 255, 255]),
    ("CORRUPTION", "Corrupt Ruin Drive", [151, 46, 255]),
    ("SAND STORM", "Golden Dune Drive", [255, 188, 134]),
    ("SNOWY", "Chilling Frost Drive", [158, 236, 255]),
    ("RAINY", "Abyss Curse Drive", [88, 155, 255]),
    ("WINDY", "Raging Gale Drive", [138, 255, 189]),
    ("HEAVEN", "Angelic Hymn Drive", [255, 206, 128]),
];

/// Golden Dune and Angelic Hymn are only 18 apart.
const COLOUR_TOL: i32 = 12;
/// A full recharge.
pub const RECHARGE_S: u64 = 3600;
/// Where the window sits, as a share of the client: its text is read here.
const AREA: (f64, f64, f64, f64) = (0.27, 0.26, 0.73, 0.74);
/// The title types in, then the Drives one by one.
const OPEN_S: f64 = 3.5;
/// "Are you sure?" types in, then Confirm grows in.
const CONFIRM_S: f64 = 1.5;
/// The animation, then the window closes. Lag can stretch it.
const APPLY_S: [f64; 4] = [9.0, 4.0, 4.0, 4.0];
/// Wheel notches down, looking for a Drive below the list.
const SCROLLS: i32 = 3;
/// How far the window bobs, as a share of the client height.
const REACH: f64 = 0.025;

/// How using the Selector went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selected {
    Used,
    /// None in the Inventory.
    NoSelector,
    /// Used, but its window never showed.
    NoWindow,
    /// Still recharging: about this many seconds left.
    Recharging(u64),
    Unstable,
    /// The Drive wasn't in the list.
    NoDrive,
    /// Confirm didn't show, or the window stayed up after it.
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Ready,
    Recharging(u64),
    Unstable,
}

/// The window's state from its text, or None if it isn't up.
fn state(text: &str) -> Option<State> {
    let t = text.to_lowercase();
    if let Some(i) = t.find("recharg") {
        let rest = &t[i..];
        if let Some(pc) = rest.find('%') {
            let digits: String = rest[..pc].chars().rev().skip_while(|c| c.is_whitespace()).take_while(char::is_ascii_digit).collect();
            let n: u64 = digits.chars().rev().collect::<String>().parse().ok()?;
            let left = RECHARGE_S * (100 - n.min(100)) / 100;
            return Some(State::Recharging(left.max(60)));
        }
        return Some(State::Recharging(600)); // the number was lost: look again in 10 minutes
    }
    if t.contains("unstable") {
        return Some(State::Unstable);
    }
    let squashed: String = t.chars().filter(char::is_ascii_alphabetic).collect();
    (squashed.contains("ready") || squashed.contains("selector") || squashed.contains("drive")).then_some(State::Ready)
}

/// Rows that are mostly `colour` (within the tolerance), as runs: the first row of each.
fn colour_lines(img: &Img, colour: [u8; 3]) -> Vec<usize> {
    let full: Vec<usize> = (0..img.h)
        .filter(|&y| {
            let hits = (0..img.w)
                .filter(|&x| {
                    let p = img.at(x, y);
                    (0..3).all(|c| (p[c] as i32 - colour[c] as i32).abs() < COLOUR_TOL)
                })
                .count();
            hits * 10 > img.w * 6
        })
        .collect();
    full.iter().enumerate().filter(|&(i, &y)| i == 0 || y - full[i - 1] > 1).map(|(_, &y)| y).collect()
}

/// The middle of a box bordered top and bottom in `colour`, nearest `near` (rows in the
/// image), or the first one. `tall` is the list's height: a row is 6-16% of it.
fn bordered(img: &Img, colour: [u8; 3], tall: f64, near: Option<f64>) -> Option<f64> {
    let lines = colour_lines(img, colour);
    let mut pairs = vec![];
    for &a in &lines {
        for &c in &lines {
            let gap = c as f64 - a as f64;
            if gap >= 0.06 * tall && gap <= 0.16 * tall {
                pairs.push((a + c) as f64 / 2.0);
            }
        }
    }
    let want = near.or(pairs.first().copied())?;
    pairs.into_iter().min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
}

impl Fisher<'_> {
    fn client(&self, (l, t, r, b): (f64, f64, f64, f64)) -> (i32, i32, i32, i32) {
        let (w, h) = (self.win.w as f64, self.win.h as f64);
        (
            self.win.x + (l * w) as i32,
            self.win.y + (t * h) as i32,
            self.win.x + (r * w) as i32,
            self.win.y + (b * h) as i32,
        )
    }

    /// The Drive list's box on screen at rest (x, y, w, h), and how far the window bobs.
    fn list_box(&self) -> ((f64, f64, f64, f64), i32) {
        let (cw, ch) = (self.win.w as f64, self.win.h as f64);
        let h = (0.38 * ch).min(0.38 * cw / 1.75);
        let w = 1.75 * h;
        let x0 = self.win.x as f64 + (cw - w) / 2.0;
        let y0 = self.win.y as f64 + (ch - h) / 2.0 + 0.087 * h + 0.02 * 0.913 * h;
        ((x0 + 0.01 * w, y0, 0.72 * w, 0.86 * 0.913 * h), (REACH * ch) as i32 + 1)
    }

    fn selector_state(&self) -> Option<State> {
        state(&self.read(self.client(AREA)))
    }

    /// Screen y of the box bordered in `colour`, from a fresh look. `cols` narrows it to
    /// part of the list's width.
    fn locate(&self, colour: [u8; 3], near: Option<f64>, cols: Option<(f64, f64)>) -> Option<f64> {
        let ((lx, ly, lw, lh), reach) = self.list_box();
        let (x0, x1) = cols.unwrap_or((lx, lx + lw));
        let top = ly as i32 - reach;
        let img = Self::grab((x0 as i32, top, x1 as i32, (ly + lh) as i32 + reach))?;
        bordered(&img, colour, lh, near.map(|y| y - top as f64)).map(|y| top as f64 + y)
    }

    /// Click the `colour`-bordered box nearest y, looking again right before.
    fn press(&self, x: f64, y: f64, colour: [u8; 3], cols: Option<(f64, f64)>) -> R<()> {
        let y = self.locate(colour, Some(y), cols).unwrap_or(y);
        self.click_at(x as i32, y as i32, 0.05)
    }

    /// Cancel, where it sits under "Are you sure?".
    fn cancel(&self) -> R<()> {
        let ((lx, ly, lw, lh), _) = self.list_box();
        self.click_at((lx + 0.73 * lw) as i32, (ly + 0.7 * lh) as i32, 0.3)
    }

    fn close_selector(&self) -> R<()> {
        self.ui_click(Ui::SelectorClose, 0.3)
    }

    /// Use the Biome Selector on `biome` (one of `DRIVES`).
    pub(super) fn select_biome(&mut self, biome: &str) -> R<Selected> {
        let Some(&(_, _, colour)) = DRIVES.iter().find(|(b, ..)| b.eq_ignore_ascii_case(biome)) else {
            return Ok(Selected::NoDrive);
        };
        self.ensure_ocr()?;
        self.open_items()?;
        let found = self.search("Biome Selector")?;
        if found {
            self.ui_click(Ui::ItemSlot, 0.4)?;
            self.ui_click(Ui::Use, 0.4)?;
        }
        self.ui_click(Ui::InventoryClose, 0.4)?;
        if !found {
            return Ok(Selected::NoSelector);
        }

        let mut st = None;
        for _ in 0..3 {
            self.nap(OPEN_S)?;
            st = self.selector_state();
            if st.is_some() {
                break;
            }
        }
        match st {
            None => return Ok(Selected::NoWindow),
            Some(State::Recharging(left)) => {
                self.close_selector()?;
                return Ok(Selected::Recharging(left));
            }
            Some(State::Unstable) => {
                self.close_selector()?;
                return Ok(Selected::Unstable);
            }
            Some(State::Ready) => {}
        }

        let ((lx, ly, lw, lh), _) = self.list_box();
        // an "Are you sure?" left from before hides the Drives
        if self.read(self.client(AREA)).contains("confirm") {
            self.cancel()?;
            self.nap(CONFIRM_S)?;
        }
        // find the Drive: in view, else scroll down a notch at a time, then back to the top
        let mut at = self.locate(colour, None, None);
        let middle = ((lx + lw / 2.0) as i32, (ly + lh / 2.0) as i32);
        for step in [1, 1, 1, -3 * SCROLLS] {
            if at.is_some() {
                break;
            }
            self.front()?;
            screen::glide(middle.0, middle.1);
            screen::wheel(step);
            self.nap(0.6)?;
            at = self.locate(colour, None, None);
        }
        let Some(y) = at else {
            self.close_selector()?;
            return Ok(Selected::NoDrive);
        };
        self.press(lx + lw / 2.0, y, colour, None)?;

        // Confirm turns the Drive's colour, on the left under "Are you sure?"
        let left = (lx + lw * 0.15, lx + lw * 0.49);
        let mut confirm = None;
        for _ in 0..3 {
            self.nap(CONFIRM_S)?;
            confirm = self.locate(colour, Some(ly + 0.7 * lh), Some(left));
            if confirm.is_some() {
                break;
            }
        }
        let Some(cy) = confirm else {
            self.cancel()?;
            self.nap(CONFIRM_S)?;
            self.close_selector()?;
            return Ok(Selected::Refused);
        };
        self.press(lx + lw * 0.32, cy, colour, Some(left))?;

        for wait in APPLY_S {
            self.nap(wait)?;
            if self.selector_state().is_none() {
                return Ok(Selected::Used); // the window closed: it took
            }
        }
        self.close_selector()?; // a refused use leaves the window up
        Ok(Selected::Refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_state() {
        assert_eq!(state("BIOME SELECTOR Radiant Star Drive READY"), Some(State::Ready));
        assert_eq!(state("Biome Selector RECHARGING... 75%"), Some(State::Recharging(900)));
        assert_eq!(state("recharging... 100 %"), Some(State::Recharging(60)));
        assert_eq!(state("Biome Selector RECHARGING..."), Some(State::Recharging(600)));
        assert_eq!(state("UNSTABLE"), Some(State::Unstable));
        assert_eq!(state("Inventory Items"), None);
        assert_eq!(state(""), None);
    }

    #[test]
    fn finds_a_bordered_row() {
        // 100 rows, 10 wide: lines at 20 and 30 in the colour, one at 60 in another
        let blue = [28, 115, 255];
        let mut img = Img { w: 10, h: 100, px: vec![[0, 0, 0]; 1000] };
        for x in 0..10 {
            img.px[20 * 10 + x] = blue;
            img.px[30 * 10 + x] = [30, 117, 250];
            img.px[60 * 10 + x] = [255, 55, 55];
        }
        assert_eq!(bordered(&img, blue, 100.0, None), Some(25.0));
        assert_eq!(bordered(&img, [255, 55, 55], 100.0, None), None);
    }

    #[test]
    fn drives_are_known_biomes() {
        for (biome, ..) in DRIVES {
            assert!(crate::config::biome(biome).is_some(), "{biome}");
        }
    }
}
