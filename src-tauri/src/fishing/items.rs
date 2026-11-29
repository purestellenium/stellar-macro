//! Using items from the Inventory while fishing: Strange Controller and Biome
//! Randomizer. Open the Inventory, type the name in its search bar, check the first
//! result is that item (by reading its name), Use it, close the Inventory.
//!
//! Each runs on its own timer, between casts, and waits while a rare biome is up so a
//! Biome Randomizer never throws one away.

use super::boxes::Ui;
use super::{screen, vision, Ev, Fisher, R};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    StrangeController,
    BiomeRandomizer,
}

impl Item {
    pub const ALL: [Item; 2] = [Item::StrangeController, Item::BiomeRandomizer];

    pub fn name(self) -> &'static str {
        match self {
            Item::StrangeController => "Strange Controller",
            Item::BiomeRandomizer => "Biome Randomizer",
        }
    }

    /// Search text that finds only this item: the Inventory search takes Lua patterns,
    /// so `^…$` pins both ends and pattern symbols are escaped. (MMacro's game.exact.)
    fn exact_search(self) -> String {
        let mut s = String::from("^");
        for c in self.name().to_lowercase().chars() {
            match c {
                '(' | ')' | '%' | '.' | '+' | '*' | '?' | '^' | '$' | '-' => {
                    s.push('%');
                    s.push(c);
                }
                '[' | ']' => s.push('.'),
                c => s.push(c),
            }
        }
        s.push('$');
        s
    }

    /// The in-game cooldown, plus a minute of slack.
    pub fn every(self) -> Duration {
        Duration::from_secs(60 * match self {
            Item::StrangeController => 21,
            Item::BiomeRandomizer => 36,
        })
    }
}

/// When each item was last used (or last looked for and not found).
#[derive(Default)]
pub struct Timers {
    last: [Option<Instant>; 2],
}

impl Timers {
    fn slot(item: Item) -> usize {
        item as usize
    }

    pub fn due(&self, item: Item) -> bool {
        self.last[Self::slot(item)].is_none_or(|t| t.elapsed() >= item.every())
    }

    pub fn done(&mut self, item: Item) {
        self.last[Self::slot(item)] = Some(Instant::now());
    }
}

impl Fisher<'_> {
    /// Use whichever turned-on items are due. Called between casts, line in.
    pub(super) fn use_due_items(&mut self) -> R<()> {
        for item in Item::ALL {
            let on = match item {
                Item::StrangeController => self.opts.strange_controller,
                Item::BiomeRandomizer => self.opts.biome_randomizer,
            };
            if !on || !self.items.due(item) || (self.rare)() {
                continue;
            }
            self.items.done(item); // found or not, look again next cooldown
            let used = self.use_item(item)?;
            self.tell(Ev::Item(item.name(), used));
        }
        Ok(())
    }

    /// After an exact search, the first slot holds the item or nothing, and the second is
    /// always empty. So: does the first slot look different from the empty second one?
    fn first_slot_filled(&self) -> bool {
        let (Some(a), Some(b)) = (Self::grab(self.ui_rect(Ui::ItemSlot)), Self::grab(self.ui_rect(Ui::ItemSlot2)))
        else {
            return false;
        };
        vision::differ(&a, &b)
    }

    /// Search the Inventory for `item` and Use it. False if it wasn't found.
    fn use_item(&mut self, item: Item) -> R<bool> {
        self.tell(Ev::State("Using an item"));
        self.ui_click(Ui::Inventory, 0.8)?;
        self.ui_click(Ui::ItemsTab, 0.4)?;
        let mut found = false;
        // one search, plus one retry in case the paste or the results were slow
        for _ in 0..2 {
            // twice: the first click can just focus the window
            self.ui_click(Ui::Search, 0.1)?;
            self.ui_click(Ui::Search, 0.2)?;
            screen::paste_text(&item.exact_search());
            self.nap(0.8)?; // results redraw
            if self.first_slot_filled() {
                found = true;
                break;
            }
        }
        if found {
            self.ui_click(Ui::ItemSlot, 0.4)?;
            self.ui_click(Ui::Use, 0.6)?;
        }
        self.ui_click(Ui::InventoryClose, 0.4)?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_search_pins_the_whole_name() {
        assert_eq!(Item::StrangeController.exact_search(), "^strange controller$");
        assert_eq!(Item::BiomeRandomizer.exact_search(), "^biome randomizer$");
    }

    #[test]
    fn timers_wait_out_the_cooldown() {
        let mut t = Timers::default();
        assert!(t.due(Item::StrangeController) && t.due(Item::BiomeRandomizer));
        t.done(Item::StrangeController);
        assert!(!t.due(Item::StrangeController));
        assert!(t.due(Item::BiomeRandomizer));
    }
}
