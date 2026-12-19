//! Items and inventories as data: where an item is, an actor's list, grids, worn
//! slots and hand, and the placement and repack rules that need no other system.

use std::collections::BTreeMap;

use vtm_script::bridge::Guid;

use super::data::{ItemEffect, ItemTemplate, Loc};
use super::grid::{Cell, Grid};

/// Where an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Loose: in a world, or kept outside every world (a created treasure).
    Loose,
    /// In a grid of an actor's inventory.
    Grid { owner: Guid, loc: Loc, cell: Cell },
    /// Worn in a slot.
    Worn { owner: Guid, slot: Loc },
    /// In the inventory without a grid place.
    Unplaced { owner: Guid },
    /// In the actor's hand (for the controlled character: on the cursor).
    Hand { owner: Guid },
}

impl Place {
    /// The actor whose inventory holds the item (not its hand).
    pub fn inventory_owner(self) -> Option<Guid> {
        match self {
            Place::Grid { owner, .. } | Place::Worn { owner, .. } | Place::Unplaced { owner } => {
                Some(owner)
            }
            _ => None,
        }
    }

    /// The actor holding the item in its inventory or hand.
    pub fn holder(self) -> Option<Guid> {
        match self {
            Place::Hand { owner } => Some(owner),
            p => p.inventory_owner(),
        }
    }
}

/// One item thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: Guid,
    pub template: ItemTemplate,
    /// The item flag word.
    pub flags: u32,
    /// The amount.
    pub amount: i32,
    /// The item's effects: the template's built-in ones and any rolled ones.
    pub effects: Vec<ItemEffect>,
    pub place: Place,
}

/// An actor's inventory.
#[derive(Clone, Debug, PartialEq)]
pub struct Inventory {
    /// The inventory items, newest first (the hand's item is not in it).
    pub list: Vec<Guid>,
    pub pack: Grid,
    pub belt: Grid,
    pub vault: Grid,
    pub worn: BTreeMap<Loc, Guid>,
    pub hand: Option<Guid>,
}

impl Default for Inventory {
    fn default() -> Inventory {
        Inventory {
            list: Vec::new(),
            pack: Grid::new(10, 4),
            belt: Grid::new(5, 1),
            vault: Grid::new(10, 9),
            worn: BTreeMap::new(),
            hand: None,
        }
    }
}

impl Inventory {
    pub fn grid(&self, loc: Loc) -> Option<&Grid> {
        match loc {
            Loc::Pack => Some(&self.pack),
            Loc::Belt => Some(&self.belt),
            Loc::Vault => Some(&self.vault),
            _ => None,
        }
    }

    pub fn grid_mut(&mut self, loc: Loc) -> Option<&mut Grid> {
        match loc {
            Loc::Pack => Some(&mut self.pack),
            Loc::Belt => Some(&mut self.belt),
            Loc::Vault => Some(&mut self.vault),
            _ => None,
        }
    }

    /// Whether a grid takes an item of that size at all (the belt only 1 × 1 items, §3.1).
    pub fn grid_takes(loc: Loc, size: (u8, u8)) -> bool {
        loc.is_grid() && (loc != Loc::Belt || size == (1, 1))
    }

    /// The first free spot of a grid for the size, when the grid takes it.
    pub fn free_spot(&self, loc: Loc, size: (u8, u8)) -> Option<Cell> {
        if !Inventory::grid_takes(loc, size) {
            return None;
        }
        self.grid(loc)?.first_free(size)
    }

    /// Put a new inventory item first in the list.
    pub fn push_front(&mut self, item: Guid) {
        self.list.retain(|&x| x != item);
        self.list.insert(0, item);
    }

    /// Take an item out of the list, grids, slots and hand.
    pub fn take(&mut self, item: Guid) {
        self.list.retain(|&x| x != item);
        self.pack.remove(item);
        self.belt.remove(item);
        self.vault.remove(item);
        self.worn.retain(|_, &mut x| x != item);
        if self.hand == Some(item) {
            self.hand = None;
        }
    }

    /// The item worn in the slot, or filling it from the linked slot (a TWOHANDED item, §3.2); `twohanded` tells
    /// whether an item has the flag.
    pub fn slot_holder(&self, slot: Loc, twohanded: impl Fn(Guid) -> bool) -> Option<Guid> {
        self.worn.get(&slot).copied().or_else(|| {
            let other = *self.worn.get(&slot.linked()?)?;
            twohanded(other).then_some(other)
        })
    }
}
