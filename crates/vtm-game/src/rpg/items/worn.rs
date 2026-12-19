//! The pictures of the inventory pane's worn slots.
//!
//! A worn slot shows the picture of the item it holds (a TWOHANDED item is held by both slots of its pair, §3.2), and
//! its `<name>_r` picture while the slot is under the cursor. Each slot remembers which of the two pictures it shows:
//! in the UI update of every frame a slot that holds an item takes `_r` when it is under the cursor and the normal
//! picture when it is not, except that it keeps its picture while the other slot of its pair holds the same item and
//! is under the cursor; a slot that changes its picture this way gives the same picture at once to the other slot of
//! its pair when that slot holds the same item; an empty slot keeps the picture it remembers and shows it again for
//! the next item it receives, until its next change.

use std::collections::BTreeSet;

use super::data::Loc;
use vtm_script::bridge::Guid;

/// The remembered picture of every worn slot: the slots that show `_r`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WornPictures {
    hover: BTreeSet<Loc>,
}

impl WornPictures {
    /// Whether the slot shows its item's `_r` picture.
    pub fn shows_hover(&self, slot: Loc) -> bool {
        self.hover.contains(&slot)
    }

    fn set(&mut self, slot: Loc, hover: bool) {
        if hover {
            self.hover.insert(slot);
        } else {
            self.hover.remove(&slot);
        }
    }

    /// The UI update of one frame over `slots` (in the pane's order): `holder` gives the item a slot holds (its own or
    /// its pair's TWOHANDED item), `under` the slot under the cursor (the hover element), if any.
    pub fn update(
        &mut self,
        slots: &[Loc],
        holder: impl Fn(Loc) -> Option<Guid>,
        under: Option<Loc>,
    ) {
        for &s in slots {
            let Some(item) = holder(s) else { continue };
            let same_pair = s.linked().filter(|&o| holder(o) == Some(item));
            if same_pair.is_some_and(|o| under == Some(o)) {
                continue;
            }
            let want = under == Some(s);
            if self.shows_hover(s) != want {
                self.set(s, want);
                if let Some(o) = same_pair {
                    self.set(o, want);
                }
            }
        }
    }
}
