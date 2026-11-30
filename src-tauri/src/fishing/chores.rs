//! Small jobs in the game besides fishing: an anti-AFK jump, claiming daily rewards, using
//! a Strange Controller or Biome Randomizer, and
//! using potions when a biome starts, buying from a merchant, using the Biome Selector. The engine queues them; while fishing they're done
//! between casts, otherwise straight away (see `run_chore`).

use super::boxes::Ui;
use super::{screen, vision, Fisher, Item, Selected, Visit, R};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chore {
    /// Two jumps, so Roblox doesn't kick for being idle.
    Jump,
    /// Claim daily rewards if their window is up, then close it.
    Daily,
    /// Use potions: (name, how many).
    Pop(Vec<(String, u32)>),
    /// Teleport to a merchant and buy: (item, how many; None = as many as possible).
    Merchant { merchant: String, wanted: Vec<(String, Option<u32>)> },
    /// Use the Biome Selector on this biome.
    Select(String),
    /// Use a Strange Controller or Biome Randomizer.
    Use(Item),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Jumped,
    /// Some(true): claimed. Some(false): already claimed, closed it. None: no window came up.
    Daily(Option<bool>),
    /// Each potion and whether it was found (and so used).
    Popped(Vec<(String, u32, bool)>),
    /// Which merchant, and how the visit went.
    Merchant(String, Visit),
    /// Which biome, and how using the Selector went.
    Selected(String, Selected),
    /// The item, and whether there was one to use.
    Used(Item, bool),
    /// Already told to the app as it happened (an item, the moment Use was pressed).
    Reported,
}

pub type Chores = Arc<Mutex<VecDeque<Chore>>>;

const SPACE: u16 = 0x39;
/// The daily rewards window can take a while to show.
const DAILY_SHOWS_S: f64 = 10.0;
/// Between presses of Use.
const USE_GAP_S: f64 = 0.3;
/// At most this many of one potion per biome.
pub const MAX_POP: u32 = 50;

impl Fisher<'_> {
    pub(super) fn chore(&mut self, chore: Chore) -> R<Done> {
        match chore {
            Chore::Jump => {
                self.tap(SPACE)?;
                self.nap(0.25)?;
                self.tap(SPACE)?;
                Ok(Done::Jumped)
            }
            Chore::Daily => self.claim_daily().map(Done::Daily),
            Chore::Pop(potions) => self.pop(&potions).map(Done::Popped),
            Chore::Merchant { merchant, wanted } => self.visit_merchant(&wanted).map(|v| Done::Merchant(merchant, v)),
            Chore::Select(biome) => self.select_biome(&biome).map(|s| Done::Selected(biome, s)),
            Chore::Use(item) => self.use_item(item).map(|found| if found { Done::Reported } else { Done::Used(item, false) }),
        }
    }

    fn daily_state(&self) -> Option<bool> {
        Self::grab(self.ui_rect(Ui::DailyClaim)).and_then(|img| vision::daily(&img))
    }

    fn claim_daily(&mut self) -> R<Option<bool>> {
        self.front()?;
        let mut state = self.daily_state();
        let mut waited = 0.0;
        while state.is_none() && waited < DAILY_SHOWS_S {
            self.nap(0.5)?;
            waited += 0.5;
            state = self.daily_state();
        }
        let Some(claim) = state else { return Ok(None) };
        if claim {
            self.ui_click(Ui::DailyClaim, 1.5)?;
        }
        for _ in 0..3 {
            self.ui_click(Ui::DailyClose, 0.6)?;
            if self.daily_state().is_none() {
                break;
            }
        }
        Ok(Some(claim))
    }

    /// Open the Inventory once and use each potion `n` times (pressing Use again and again;
    /// once they run out, Use does nothing).
    fn pop(&mut self, potions: &[(String, u32)]) -> R<Vec<(String, u32, bool)>> {
        self.open_items()?;
        let mut out = vec![];
        for (name, n) in potions {
            let n = (*n).clamp(1, MAX_POP);
            let found = self.search(name)?;
            if found {
                self.ui_click(Ui::ItemSlot, 0.4)?;
                self.ui_click(Ui::Use, USE_GAP_S)?;
                for _ in 1..n {
                    self.front()?;
                    screen::click(); // the pointer is still on Use
                    self.nap(USE_GAP_S)?;
                }
            }
            out.push((name.clone(), n, found));
        }
        self.ui_click(Ui::InventoryClose, 0.4)?;
        Ok(out)
    }
}
