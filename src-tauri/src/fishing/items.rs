//! Using items from the Inventory: Strange Controller and Biome Randomizer. Open the
//! Inventory, type the name in its search bar, check the first result is there, Use it,
//! close the Inventory.
//!
//! The engine runs each on its own timer as a chore (between casts while fishing), and
//! holds them while a rare biome is up so a Biome Randomizer never throws one away.

use super::boxes::Ui;
use super::{screen, vision, Done, Ev, Fisher, R};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    StrangeController,
    BiomeRandomizer,
}

impl Item {
    pub const ALL: [Item; 2] = [Item::StrangeController, Item::BiomeRandomizer];

    /// Its place in `ALL`.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::StrangeController => "Strange Controller",
            Item::BiomeRandomizer => "Biome Randomizer",
        }
    }

    /// The in-game cooldown, plus a minute of slack.
    pub fn every(self) -> Duration {
        Duration::from_secs(60 * match self {
            Item::StrangeController => 21,
            Item::BiomeRandomizer => 36,
        })
    }
}

/// Search text that finds only the item called `name`: the Inventory search takes Lua patterns,
/// so `^…$` pins both ends and pattern symbols are escaped.
fn exact_search(name: &str) -> String {
    let mut s = String::from("^");
    for c in name.to_lowercase().chars() {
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

impl Fisher<'_> {
    /// After an exact search, the first slot holds the item or nothing, and the second is
    /// always empty. So: does the first slot look different from the empty second one?
    fn first_slot_filled(&self) -> bool {
        let (Some(a), Some(b)) = (Self::grab(self.ui_rect(Ui::ItemSlot)), Self::grab(self.ui_rect(Ui::ItemSlot2)))
        else {
            return false;
        };
        vision::differ(&a, &b)
    }

    /// Open the Inventory on its Items tab.
    pub(super) fn open_items(&mut self) -> R<()> {
        self.ui_click(Ui::Inventory, 0.8)?;
        self.ui_click(Ui::ItemsTab, 0.4)
    }

    /// With the Items tab open, search for exactly `name`. True if the first slot holds it.
    pub(super) fn search(&mut self, name: &str) -> R<bool> {
        // one search, plus one retry in case the paste or the results were slow
        for _ in 0..2 {
            // twice: the first click can just focus the window
            self.ui_click(Ui::Search, 0.1)?;
            self.ui_click(Ui::Search, 0.2)?;
            screen::paste_text(&exact_search(name));
            self.nap(0.8)?; // results redraw
            if self.first_slot_filled() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Search the Inventory for `item` and Use it. False if it wasn't found.
    pub(super) fn use_item(&mut self, item: Item) -> R<bool> {
        self.tell(Ev::State("Using an item"));
        self.open_items()?;
        let found = self.search(item.name())?;
        if found {
            self.ui_click(Ui::ItemSlot, 0.4)?;
            self.ui_click(Ui::Use, 0.0)?;
            // say so now: a Biome Randomizer's new biome shows in the log straight away, and
            // its alert shouldn't beat this one
            self.tell(Ev::Chore(Done::Used(item, true)));
            self.nap(0.6)?;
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
        assert_eq!(exact_search(Item::StrangeController.name()), "^strange controller$");
        assert_eq!(exact_search(Item::BiomeRandomizer.name()), "^biome randomizer$");
        assert_eq!(exact_search("Fortune Potion I"), "^fortune potion i$");
        assert_eq!(exact_search("Pump King's Blood"), "^pump king's blood$");
    }
}
