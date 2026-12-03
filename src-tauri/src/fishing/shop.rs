//! Auto merchant: when Mari, Jester or Rin turns up, use a Merchant Teleporter, open their
//! shop, read its five slots and buy what's on the list.
//!
//! Item names are read with OCR and matched loosely (see `identify`). Before each purchase
//! the detail panel is read too: a lost click on a slot would otherwise buy whatever was
//! picked before.

use super::boxes::Ui;
use super::ocr::{self, fold};
use super::screen::{self, Img};
use super::{Fisher, R};

/// Tries at opening the shop, each from a new camera angle.
const CAMERA_TRIES: i32 = 6;

/// Everything the merchants sell, as named in the shop.
pub const MERCHANT_ITEMS: &[&str] = &[
    "Void Coin",
    "Lucky Penny",
    "Gear A",
    "Gear B",
    "Mixed Potion",
    "Lucky Potion",
    "Lucky Potion L",
    "Lucky Potion XL",
    "Speed Potion",
    "Speed Potion L",
    "Speed Potion XL",
    "Fortune Spoid I",
    "Fortune Spoid II",
    "Fortune Spoid III",
    "Random Potion Sack",
    "Stella's Star",
    "Stella's Candle",
    "Rune of Wind",
    "Rune of Frost",
    "Rune of Rainstorm",
    "Rune of Hell",
    "Rune of Galaxy",
    "Rune of Corruption",
    "Rune of Nothing",
    "Rune of Everything",
    "Strange Potion I",
    "Strange Potion II",
    "Oblivion Potion",
    "Potion of Bound",
    "Merchant Tracker",
    "Heavenly Potion",
];

/// The most of one item a buy list can ask for.
pub const MAX_BUY: u32 = 10_000;

const SLOTS: [Ui; 5] = [Ui::MerchantSlot1, Ui::MerchantSlot2, Ui::MerchantSlot3, Ui::MerchantSlot4, Ui::MerchantSlot5];
/// After Use, about when the teleport lands. E is pressed again for a while after, in case
/// it lands late.
const TELEPORT_S: f64 = 1.0;
/// On the first try, presses of E while waiting for the merchant to talk.
const FIRST_PRESSES: i32 = 4;
/// The dialogue slides off and the shop fades in from black.
const SHOP_SHOWS_S: f64 = 8.0;
/// The shop's answer line ("Purchased!", "Not enough…"), as a share of the client.
const ANSWER: (f64, f64, f64, f64) = (0.275, 0.835, 0.725, 0.865);
/// Rarity words in their folded spelling (fold turns a into o and l into i).
const TIERS: &[&str] = &["uncommon", "common", "rore", "epic", "iegendory", "mythicoi"];
const BACKSPACE: u16 = 0x0E;

/// How a visit went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Visit {
    /// No Merchant Teleporter in the Inventory.
    NoTeleporter,
    /// Teleported, but the shop never opened (the merchant left, or the teleport missed),
    /// with a screenshot of what was there instead.
    NoShop { shot: Option<Shot> },
    /// What the shop had, what was bought (amount None = as many as possible), and a
    /// screenshot of the shop as it opened.
    Shopped { stock: Vec<String>, bought: Vec<(String, Option<u32>)>, shot: Option<Shot> },
}

/// A JPEG screenshot. Printed as its size, not its bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Shot(pub Vec<u8>);

impl std::fmt::Debug for Shot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shot({} KB)", self.0.len() / 1024)
    }
}

/// What a purchase said back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Bought,
    SoldOut,
    TooPoor,
    AtLimit,
    Error,
}

// ---------------------------------------------------------------- reading names

/// Folded, without rarity words. A | is a separator here, not an I.
fn clean(text: &str) -> String {
    let mut s = fold(&text.replace('|', " "));
    for tier in TIERS {
        s = s.replace(tier, "");
    }
    s
}

/// difflib-style likeness of two strings, 0 to 1.
fn likeness(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - ocr::edit_distance(a, b) as f64 / longest as f64
}

/// The item `text` names, or the closest one if it's close enough. Longer names are tried
/// first, so "Fortune Spoid II" wins over "Fortune Spoid I" when both fit.
pub fn identify(text: &str, names: &[&str]) -> Option<String> {
    let t: Vec<char> = clean(text).chars().collect();
    if t.is_empty() {
        return None;
    }
    let ts: String = t.iter().collect();
    let mut sorted: Vec<&str> = names.to_vec();
    sorted.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let (mut best, mut score) = (None, 0.0);
    for name in sorted {
        let c: Vec<char> = fold(name).chars().collect();
        if c.is_empty() {
            continue;
        }
        if ts.contains(&c.iter().collect::<String>()) {
            return Some(name.to_string());
        }
        // a misread rarity can run into the name: match the start too
        let start = &t[..c.len().min(t.len())];
        let r = likeness(&c, &t).max(likeness(&c, start));
        if r > score {
            best = Some(name);
            score = r;
        }
    }
    (score >= 0.8).then(|| best.unwrap().to_string())
}

/// The name in the detail panel's "Name | Rarity" title. OCR can glue the | onto the name
/// as an I, so the name with its last letter dropped is tried too.
fn panel_names(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    // cut at the rarity, on the unfolded text so the | is still a |
    let tiers = ["uncommon", "common", "rare", "epic", "legendary", "mythical"];
    let cut = tiers.iter().filter_map(|t| lower.find(t)).min().unwrap_or(lower.len());
    let name = lower[..cut].trim_end_matches(|c: char| c.is_whitespace() || c == '|' || c == '-' || c == '.');
    let mut out = vec![name.to_string()];
    if let Some(shorter) = name.strip_suffix(['i', 'l', '1', 't']) {
        out.push(shorter.to_string());
    }
    out
}

/// Which answer the shop's message line gives.
fn answer_from(text: &str) -> Option<Answer> {
    let t = fold(text);
    [
        ("error", Answer::Error),
        ("internoi", Answer::Error),
        ("idout", Answer::SoldOut),
        ("enou", Answer::TooPoor),
        ("dont", Answer::TooPoor),
        ("ireody", Answer::AtLimit),
        ("purch", Answer::Bought),
    ]
    .into_iter()
    .find(|(word, _)| t.contains(word))
    .map(|(_, a)| a)
}

/// Green and red text pixels in the answer line.
fn answer_pixels(img: &Img) -> (Vec<bool>, Vec<bool>) {
    let green = img.px.iter().map(|p| p[1] > 200 && p[0] < 120 && p[2] < 120).collect();
    let red = img.px.iter().map(|p| p[0] > 200 && p[1] < 120 && p[2] < 120).collect();
    (green, red)
}

impl Fisher<'_> {
    fn answer_rect(&self) -> (i32, i32, i32, i32) {
        let (w, h) = (self.win.w as f64, self.win.h as f64);
        let (l, t, r, b) = ANSWER;
        (
            self.win.x + (l * w) as i32,
            self.win.y + (t * h) as i32,
            self.win.x + (r * w) as i32,
            self.win.y + (b * h) as i32,
        )
    }

    /// A shop button's white text is showing, with no dark veil over it.
    fn lit(&self, ui: Ui) -> bool {
        Self::grab(self.ui_rect(ui)).is_some_and(|img| {
            let white = img.px.iter().filter(|p| p.iter().all(|&c| c > 200)).count();
            !img.px.is_empty() && white * 100 >= img.px.len()
        })
    }

    fn slot_item(&self, slot: Ui, names: &[&str]) -> Option<String> {
        identify(&self.read(self.ui_rect(slot)), names)
    }

    /// What the detail panel says is picked: what Purchase would buy.
    fn picked(&self) -> Vec<String> {
        let (l, t, r, b) = self.ui_rect(Ui::MerchantDetail);
        // the title is in the top part of the panel
        panel_names(&self.read((l, t, r, t + (b - t) * 3 / 10)))
    }

    // ---------------------------------------------------------------- getting there

    /// Use a Merchant Teleporter. False if there isn't one.
    fn teleport(&mut self) -> R<bool> {
        self.open_items()?;
        let found = self.search("Merchant Teleporter")?;
        if found {
            self.ui_click(Ui::ItemSlot, 0.4)?;
            self.ui_click(Ui::Use, 0.4)?;
        }
        self.ui_click(Ui::InventoryClose, 0.2)?;
        if found {
            self.nap(TELEPORT_S)?;
        }
        Ok(found)
    }

    /// Turn the camera by dragging with the right button held, from the middle of the window
    /// (clear of the game's buttons). `dx` turns it sideways, `dy` tilts it.
    fn turn_camera(&self, dx: i32, dy: i32) -> R<()> {
        self.front()?;
        screen::glide(self.win.x + self.win.w / 2, self.win.y + self.win.h / 2);
        screen::right(true);
        let steps = 15;
        let mut turned = Ok(());
        for i in 0..steps {
            let (x, y) = (dx * (i + 1) / steps - dx * i / steps, dy * (i + 1) / steps - dy * i / steps);
            screen::nudge(x, y);
            turned = self.nap(0.015);
            if turned.is_err() {
                break;
            }
        }
        screen::right(false);
        turned?;
        self.nap(0.3)
    }

    /// Talk, skip the text, click the green Open Shop choice. If the merchant's E prompt
    /// doesn't show (the camera can hide them), each try looks from another angle: as it
    /// was, squared up by Collection, then turned a third of the way round each time, the
    /// last also tilted down. A try only counts once the shop's slots can be read: sunlit
    /// grass or a red sign can pass for the dialogue's colours, and a click on that would
    /// otherwise end the search with no shop and no other angle tried.
    fn open_shop(&self, names: &[&str]) -> R<bool> {
        for go in 0..CAMERA_TRIES {
            match go {
                0 => {}
                1 => {
                    self.align_camera()?;
                }
                _ => {
                    let w = self.win.w.max(800);
                    self.turn_camera(w / 3, if go == CAMERA_TRIES - 1 { w / 12 } else { 0 })?;
                }
            }
            // on the first try the teleport may still be landing: press E a few times
            let presses = if go == 0 { FIRST_PRESSES } else { 1 };
            for press in 0..presses {
                if self.dialogue_up() {
                    break;
                }
                if press == 2 {
                    self.ui_click(Ui::InventoryClose, 0.2)?; // it can pop back up on arrival
                }
                self.tap(super::route::Key::E.scan())?;
                self.nap(0.5)?;
                for _ in 0..3 {
                    if self.dialogue_up() {
                        break;
                    }
                    self.ui_click(Ui::SkipDialogue, 0.2)?;
                }
                if self.until(0.6, || self.dialogue_up())? {
                    break;
                }
            }
            self.nap(0.3)?; // the choices finish fading in
            let Some((x, y)) = self.dialogue_up().then(|| self.choice(true)).flatten() else { continue };
            self.click_at(x, y, 1.5)?;
            if self.dialogue_up() {
                continue; // the click was lost
            }
            if self.until(SHOP_SHOWS_S, || SLOTS.iter().any(|&s| self.slot_item(s, names).is_some()))? {
                return Ok(true);
            }
            self.leave_dialogue(false)?; // no shop: that wasn't the merchant's dialogue
        }
        Ok(false)
    }

    /// slot -> item, once the shop has faded in, with a second look at the slots not read.
    fn read_shop(&self, names: &[&str]) -> R<Vec<(Ui, String)>> {
        let shows = self.until(SHOP_SHOWS_S, || SLOTS.iter().any(|&s| self.slot_item(s, names).is_some()))?;
        if !shows {
            return Ok(vec![]);
        }
        self.nap(0.6)?; // the rest of the fade
        let mut found: Vec<(Ui, String)> = vec![];
        for _ in 0..2 {
            for slot in SLOTS {
                if found.iter().any(|(s, _)| *s == slot) {
                    continue;
                }
                if let Some(item) = self.slot_item(slot, names) {
                    found.push((slot, item));
                }
            }
            if found.len() == SLOTS.len() {
                break;
            }
            self.nap(0.3)?;
        }
        found.sort_by_key(|(s, _)| SLOTS.iter().position(|x| x == s));
        Ok(found)
    }

    // ---------------------------------------------------------------- buying

    /// Wait for a new answer line, and read it. None if nothing came (the click was lost).
    fn answer(&self, before: &(Vec<bool>, Vec<bool>)) -> R<Option<Answer>> {
        let rect = self.answer_rect();
        let (g0, r0) = before;
        let base = g0.iter().chain(r0).filter(|&&p| p).count();
        let start = std::time::Instant::now();
        let mut idle = 0;
        loop {
            let Some(img) = Self::grab(rect) else { return Ok(None) };
            let (g, r) = answer_pixels(&img);
            let new = g.iter().zip(g0).chain(r.iter().zip(r0)).filter(|&(&now, &was)| now && !was).count();
            if new * 20 > 400 + base {
                break; // more than 20 pixels plus 5% of what was there
            }
            let late = start.elapsed().as_secs_f64();
            idle = if late > 1.0 && self.lit(Ui::MerchantPurchase) { idle + 1 } else { 0 };
            if idle >= 2 || late > 6.0 {
                return Ok(None); // no veil either: the click was lost
            }
            self.nap(0.1)?;
        }
        self.nap(0.35)?;
        let Some(img) = Self::grab(rect) else { return Ok(None) };
        if let Some(a) = answer_from(&self.read(rect)) {
            return Ok(Some(a));
        }
        // unreadable: go by its colour
        let (g, r) = answer_pixels(&img);
        let green = g.iter().zip(g0).filter(|&(&now, &was)| now && !was).count();
        let red = r.iter().zip(r0).filter(|&(&now, &was)| now && !was).count();
        Ok(Some(if green > red { Answer::Bought } else { Answer::Error }))
    }

    /// Set the amount (None = Set to Max), press Purchase, read the answer.
    fn purchase(&self, amount: Option<u32>) -> R<Option<Answer>> {
        if !self.until(8.0, || self.lit(Ui::MerchantPurchase))? {
            return Ok(None); // still loading, or the last purchase is still going
        }
        match amount {
            None => self.ui_click(Ui::MerchantMax, 0.15)?,
            Some(n) => {
                self.ui_click(Ui::MerchantAmount, 0.15)?;
                for _ in 0..6 {
                    self.tap(BACKSPACE)?;
                }
                screen::paste_text(&n.to_string());
                self.nap(0.15)?;
            }
        }
        let before = Self::grab(self.answer_rect()).map(|i| answer_pixels(&i)).unwrap_or_default();
        self.ui_click(Ui::MerchantPurchase, 0.3)?;
        self.answer(&before)
    }

    /// The amount box after Set to Max: how many are left. A 1 can read as 7, so the
    /// smaller of two reads wins.
    fn stock_left(&self) -> u32 {
        let text = self.read(self.ui_rect(Ui::MerchantAmount));
        let digits: String = text.chars().map(|c| if c == 'o' { '0' } else { c }).filter(char::is_ascii_digit).collect();
        digits.parse().unwrap_or(0)
    }

    /// Pick the slot, check the panel shows it, then buy (halving the amount when it's too
    /// dear). True if anything was bought.
    fn buy(&self, slot: Ui, item: &str, amount: Option<u32>, names: &[&str]) -> R<bool> {
        let mut shown = false;
        for _ in 0..3 {
            self.ui_click(slot, 0.3)?;
            if self.picked().iter().any(|n| identify(n, names).as_deref() == Some(item)) {
                shown = true;
                break;
            }
        }
        if !shown {
            return Ok(false);
        }
        // n: this purchase; left: still to buy (None = all of it)
        let (mut n, mut left, mut retries, mut bought) = (amount, amount, 1, false);
        loop {
            match self.purchase(n)? {
                Some(Answer::Bought) => {
                    bought = true;
                    if n == left {
                        break;
                    }
                    let got = n.unwrap_or(0);
                    left = left.map(|l| l.saturating_sub(got));
                    let half = n.map_or(MAX_BUY, |n| n / 2);
                    n = Some(left.map_or(half, |l| half.min(l)));
                }
                Some(Answer::TooPoor) => {
                    let had = n.unwrap_or(MAX_BUY);
                    n = Some(self.stock_left().min(had) / 2);
                }
                Some(Answer::SoldOut | Answer::AtLimit) => break,
                _ if retries > 0 => retries -= 1, // one retry for a lost click or an error
                _ => break,
            }
            if n == Some(0) {
                break;
            }
        }
        Ok(bought)
    }

    fn close_shop(&self) -> R<()> {
        for _ in 0..3 {
            self.ui_click(Ui::MerchantClose, 0.8)?;
            let first_last = [SLOTS[0], SLOTS[4]];
            if !first_last.iter().any(|&s| self.slot_item(s, MERCHANT_ITEMS).is_some()) {
                break;
            }
        }
        self.leave_dialogue(true) // the dialogue can outlive the shop
    }

    /// Teleport to the merchant, open the shop and buy what's wanted and in stock.
    pub(super) fn visit_merchant(&mut self, wanted: &[(String, Option<u32>)]) -> R<Visit> {
        self.ensure_ocr()?;
        if !self.teleport()? {
            return Ok(Visit::NoTeleporter);
        }
        let mut names: Vec<&str> = MERCHANT_ITEMS.to_vec();
        for (w, _) in wanted {
            if !names.contains(&w.as_str()) {
                names.push(w);
            }
        }
        if !self.open_shop(&names)? {
            let shot = screen::capture(&self.win).and_then(|img| screen::jpeg(&img)).map(Shot);
            return Ok(Visit::NoShop { shot });
        }
        let stock = self.read_shop(&names)?;
        let shot = screen::capture(&self.win).and_then(|img| screen::jpeg(&img)).map(Shot);
        let mut bought = vec![];
        for (slot, item) in &stock {
            let Some((_, amount)) = wanted.iter().find(|(w, _)| w == item) else { continue };
            if self.buy(*slot, item, *amount, &names)? {
                bought.push((item.clone(), *amount));
            }
        }
        self.close_shop()?;
        Ok(Visit::Shopped { stock: stock.into_iter().map(|(_, i)| i).collect(), bought, shot })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_through_misreads() {
        let id = |t: &str| identify(t, MERCHANT_ITEMS);
        assert_eq!(id("Void Coin").as_deref(), Some("Void Coin"));
        assert_eq!(id("V0id C0in Rare").as_deref(), Some("Void Coin"));
        assert_eq!(id("Fortune Spoid II").as_deref(), Some("Fortune Spoid II"));
        assert_eq!(id("Fortune Spoid III Epic").as_deref(), Some("Fortune Spoid III"));
        assert_eq!(id("Lucky Potion XL").as_deref(), Some("Lucky Potion XL"));
        assert_eq!(id("Heavenly Potlon").as_deref(), Some("Heavenly Potion"));
        assert_eq!(id("Stella's Candle").as_deref(), Some("Stella's Candle"));
        assert_eq!(id("Lucky Potion | Rare").as_deref(), Some("Lucky Potion"));
        assert_eq!(id("nothing here"), None);
        assert_eq!(id(""), None);
    }

    #[test]
    fn panel_title_drops_the_bar() {
        assert_eq!(panel_names("Fortune Spoid II | Epic")[0], "fortune spoid ii");
        // the | read as an I: the shorter name is tried too
        assert!(panel_names("Fortune Spoid III Epic").contains(&"fortune spoid ii".to_string()));
    }

    #[test]
    fn answers() {
        assert_eq!(answer_from("Purchased Void Coin!"), Some(Answer::Bought));
        assert_eq!(answer_from("You don't have enough coins"), Some(Answer::TooPoor));
        assert_eq!(answer_from("Sold out"), Some(Answer::SoldOut));
        assert_eq!(answer_from("You already own the maximum"), Some(Answer::AtLimit));
        assert_eq!(answer_from("Internal error"), Some(Answer::Error));
        assert_eq!(answer_from("hello"), None);
    }
}
