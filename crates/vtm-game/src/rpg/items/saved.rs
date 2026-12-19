//! The items and shops of a save (spec `save` §3.9 shops, §4.2 inventory, §4.4 item part;
//! `saveload` §3, §5.6; `items` §9.1, §9.2).
//!
//! * Shops: every shop is written with its keeper, title key, flags, rates, mask and entries (count = copies left,
//!   stock = the store file's copies, −1 for an unlimited entry with count 0; a template or a class; the offer as a
//!   treasure record). A load replaces the shops by the saved ones; the store file name is not saved, so a restored
//!   shop has none.
//! * Items of an inventory: the engine writes each item of the list as a thing record with its item part (flags,
//!   amount, effects; the two cell words hold the item's grid cell, (−1, −1) for an item without one: save §4.4
//!   "D: the item's icon cell") and the six equipped ids; [`ItemWorld::restore_item`] puts a read item back.

use vtm_formats::ent::stores::Offer as Source;
use vtm_formats::save::{Name32, ShopEntry, ShopGoods, ShopRecord, TreasureRecord};
use vtm_script::bridge::Guid;

use super::data::{ItemData, ItemEffect, ItemTemplate, Loc, flag};
use super::grid::Cell;
use super::host::ItemHost;
use super::inventory::{Inventory, Place};
use super::shop::{Entry, Offer, Shop};
use super::treasure::Rolled;
use super::world::ItemWorld;

/// Where a read inventory item goes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// The saved grid cell: the grid is the first of the pick-up order whose grid
    /// takes the item at that cell; when none does, as [`Restored::Auto`].
    Cell(Cell),
    /// The saved inventory position and cell: that grid at that cell; when it does not
    /// take the item there, as [`Restored::Auto`].
    Grid(Loc, Cell),
    /// Worn (the item has `ITEM_FLAG_BEINGWORN`): in this slot, or the first slot of its type that is free.
    Worn(Option<Loc>),
    /// In the hand (the inventory's held item).
    Hand,
    /// By the placement rule in the pick-up order of grids; left without a place when nothing fits.
    Auto,
}

/// A read inventory item: its thing id and the saved item state.
#[derive(Clone, Debug)]
pub struct SavedItem {
    pub id: Guid,
    pub template: ItemTemplate,
    pub flags: u32,
    pub amount: i32,
    pub effects: Vec<ItemEffect>,
}

/// The size class of an icon size, the inverse of the table there.
fn size_class(size: Option<(u8, u8)>) -> u32 {
    match size {
        Some((1, 1)) => 0,
        Some((1, 2)) => 1,
        Some((1, 3)) => 2,
        Some((1, 4)) => 3,
        Some((2, 2)) => 4,
        Some((2, 3)) => 5,
        Some((2, 4)) => 6,
        Some((2, 1)) => 7,
        _ => u32::MAX,
    }
}

/// The four words of an item effect record.
pub fn effect_words(e: &ItemEffect) -> [u32; 4] {
    [e.level as u32, e.value.to_bits(), e.duration_ms as u32, 0]
}

/// An item effect of a saved effect record.
pub fn effect_of(name: &Name32, w: &[u32; 4]) -> ItemEffect {
    ItemEffect {
        name: name.text().to_ascii_lowercase(),
        level: (w[0] as i32).max(ItemEffect::NO_LEVEL),
        value: f32::from_bits(w[1]),
        duration_ms: w[2] as i32,
    }
}

/// The treasure record of an offer; `serial` is its treasure serial.
fn treasure_record(offer: &Offer, serial: u32) -> TreasureRecord {
    let t = &offer.rolled.template;
    let mut numbers = [0u32; 13];
    numbers[0] = serial;
    TreasureRecord {
        numbers,
        names: [
            Name32::new(&t.desc),
            Name32::new(&t.desc_identified),
            Name32::new(&t.desc_special),
        ],
        template: Name32::new(&t.name),
        icon: (!t.icon.is_empty()).then(|| (Name32::new(&t.icon), size_class(t.size))),
        restrictions: t
            .restrictions
            .iter()
            .map(|&(k, v)| (k as u32, v.to_bits()))
            .collect(),
        effects: offer
            .rolled
            .all_effects()
            .iter()
            .map(|e| (Name32::new(&e.name), effect_words(e)))
            .collect(),
    }
}

impl<D: ItemData, H: ItemHost> ItemWorld<D, H> {
    /// The shops as save records, in creation order; treasure serials count from 0 over all offers.
    pub fn shop_saves(&self) -> Vec<ShopRecord> {
        let mut serial = 0u32;
        self.with(|s| {
            s.shops
                .iter()
                .map(|shop| ShopRecord {
                    keeper: shop.keeper as u32,
                    name: Name32::new(&shop.title_key),
                    flags: shop.flags as u32,
                    buy_rate: shop.buy_rate,
                    sell_rate: shop.sell_rate,
                    kind_mask: shop.buy_mask as u32,
                    entries: shop
                        .entries
                        .iter()
                        .map(|e| {
                            let unlimited = e.copies == 0;
                            ShopEntry {
                                count: if unlimited { 0 } else { e.left as i32 },
                                stock: if unlimited { -1 } else { e.copies as i32 },
                                goods: match &e.source {
                                    Source::Direct(name) => ShopGoods::Template(Name32::new(name)),
                                    Source::Random(class) => ShopGoods::Class(*class),
                                },
                                treasure: e.offer.as_ref().map(|o| {
                                    serial += 1;
                                    treasure_record(o, serial - 1)
                                }),
                            }
                        })
                        .collect(),
                })
                .collect()
        })
    }

    /// The number of treasure records [`ItemWorld::shop_saves`] writes (the next treasure serial, save §3.8).
    pub fn treasure_serials(&self) -> u32 {
        self.with(|s| {
            s.shops
                .iter()
                .flat_map(|x| x.entries.iter())
                .filter(|e| e.offer.is_some())
                .count() as u32
        })
    }

    /// A load replaces the shops by the saved ones: no store file name, no
    /// customer, no owner instance; an entry's offer from its treasure record (its template's item with the saved
    /// effects beyond the template's own, identified); an entry of an unknown template is dropped.
    pub fn restore_shops(&self, shops: &[ShopRecord]) {
        let restored: Vec<Shop> = shops
            .iter()
            .map(|r| Shop {
                file: Vec::new(),
                keeper: r.keeper as Guid,
                owner: 0,
                title_key: r.name.text().to_vec(),
                flags: r.flags as i32,
                buy_rate: r.buy_rate,
                sell_rate: r.sell_rate,
                buy_mask: r.kind_mask as i32,
                customer: None,
                entries: r
                    .entries
                    .iter()
                    .filter_map(|e| {
                        let source = match &e.goods {
                            ShopGoods::Template(t) => {
                                let name = t.text().to_ascii_lowercase();
                                self.data.item_template(&name)?;
                                Source::Direct(name)
                            }
                            ShopGoods::Class(c) => Source::Random(*c),
                        };
                        let unlimited = e.stock < 0;
                        let offer = e.treasure.as_ref().and_then(|tr| {
                            let template = self
                                .data
                                .item_template(&tr.template.text().to_ascii_lowercase())
                                .filter(ItemTemplate::is_item)?;
                            let own = template.effects.len();
                            let effects: Vec<ItemEffect> = tr
                                .effects
                                .iter()
                                .skip(own)
                                .map(|(n, w)| effect_of(n, w))
                                .collect();
                            let flags = template.flags | flag::IDENTIFIED;
                            Some(Offer {
                                rolled: Rolled {
                                    amount: template.amount,
                                    template,
                                    effects,
                                },
                                flags,
                            })
                        });
                        Some(Entry {
                            source,
                            copies: if unlimited { 0 } else { e.stock.max(0) as u32 },
                            left: if unlimited { 0 } else { e.count.max(0) as u32 },
                            offer,
                        })
                    })
                    .collect(),
            })
            .collect();
        self.with(|s| {
            s.trade = None;
            s.shops = restored;
        });
    }

    /// Puts a read inventory item back: the item is registered with its saved flags, amount and
    /// effects and placed as `place` says, without sound, without starting a worn item's effects (the wearer's saved
    /// effect instances are restored with the wearer) and without callbacks. The engine has made the item's thing
    /// and keeps it out of the world. False when it could not be placed (it stays known, without a place).
    pub fn restore_item(&self, owner: Guid, saved: SavedItem, place: Restored) -> bool {
        let SavedItem {
            id: item,
            template,
            flags,
            amount,
            effects,
        } = saved;
        self.register_with(item, template.clone(), flags, amount, effects);
        let size = template.cells();
        let order: [Loc; 2] = if !template.worn_slots().is_empty() {
            [Loc::Pack, Loc::Belt]
        } else {
            [Loc::Belt, Loc::Pack]
        };
        match place {
            Restored::Cell(cell) => {
                let loc = self.with(|s| {
                    order.into_iter().find(|&loc| {
                        Inventory::grid_takes(loc, size)
                            && s.inv(owner)
                                .grid(loc)
                                .is_some_and(|g| g.inside(cell, size) && g.fits(cell, size))
                    })
                });
                match loc {
                    Some(loc) => {
                        self.with(|s| s.attach_grid(owner, item, loc, cell));
                        true
                    }
                    None => self.restore_item_auto(owner, item, &order),
                }
            }
            Restored::Grid(loc, cell) => {
                let ok = self.with(|s| {
                    Inventory::grid_takes(loc, size)
                        && s.inv(owner)
                            .grid(loc)
                            .is_some_and(|g| g.inside(cell, size) && g.fits(cell, size))
                });
                if ok {
                    self.with(|s| s.attach_grid(owner, item, loc, cell));
                    true
                } else {
                    self.restore_item_auto(owner, item, &order)
                }
            }
            Restored::Worn(slot) => {
                let slot = slot
                    .filter(|s| template.worn_slots().contains(s))
                    .or_else(|| {
                        self.with(|s| {
                            let inv = s.inv(owner);
                            template
                                .worn_slots()
                                .iter()
                                .copied()
                                .find(|l| !inv.worn.contains_key(l))
                        })
                    });
                let Some(slot) = slot else {
                    return self.restore_item_auto(owner, item, &order);
                };
                self.with(|s| {
                    s.inv(owner).worn.insert(slot, item);
                    s.inv(owner).push_front(item);
                    if let Some(i) = s.items.get_mut(&item) {
                        i.flags |= flag::BEINGWORN;
                        i.place = Place::Worn { owner, slot };
                    }
                });
                self.host.worn_changed(owner, item, slot, true);
                true
            }
            Restored::Hand => {
                self.with(|s| s.attach_hand(owner, item));
                if self.host.controlled() == owner {
                    self.host.cursor_changed(Some(item));
                }
                true
            }
            Restored::Auto => self.restore_item_auto(owner, item, &order),
        }
    }

    fn restore_item_auto(&self, owner: Guid, item: Guid, order: &[Loc]) -> bool {
        if self.with(|s| s.place_auto(owner, item, order)).is_some() {
            return true;
        }
        self.with(|s| {
            s.inv(owner).push_front(item);
            if let Some(i) = s.items.get_mut(&item) {
                i.place = Place::Unplaced { owner };
            }
        });
        false
    }

    /// Forgets every inventory and item an actor holds (the load restores them from the save).
    pub fn clear_inventory(&self, owner: Guid) -> Vec<Guid> {
        self.with(|s| {
            let Some(inv) = s.invs.remove(&owner) else {
                return Vec::new();
            };
            let mut ids = inv.list.clone();
            ids.extend(inv.hand);
            ids.sort_unstable();
            ids.dedup();
            for id in &ids {
                s.items.remove(id);
            }
            ids
        })
    }
}

/// The inventory position word of an item record: the inventory pane element that shows
/// the item: 1 head, 2 neck, 4 body, 8 right weapon, 16 left weapon, 32 right arm, 64 left arm, 128 right hand,
/// 256 left hand (worn), 512 belt, 1024 pack, 16384 stash; 0 in no inventory grid.
pub fn position_word(loc: Option<Loc>) -> i32 {
    match loc {
        None => 0,
        Some(Loc::Head) => 1,
        Some(Loc::Neck) => 2,
        Some(Loc::Body) => 4,
        Some(Loc::RightWeapon) => 8,
        Some(Loc::LeftWeapon) => 16,
        Some(Loc::RightArm) => 32,
        Some(Loc::LeftArm) => 64,
        Some(Loc::RightHand) => 128,
        Some(Loc::LeftHand) => 256,
        Some(Loc::Belt) => 512,
        Some(Loc::Pack) => 1024,
        Some(Loc::Vault) => 16384,
    }
}

/// The location a position word names (`None` for 0 and for values outside the table).
pub fn position_loc(word: i32) -> Option<Loc> {
    [
        Loc::Head,
        Loc::Neck,
        Loc::Body,
        Loc::RightWeapon,
        Loc::LeftWeapon,
        Loc::RightArm,
        Loc::LeftArm,
        Loc::RightHand,
        Loc::LeftHand,
        Loc::Belt,
        Loc::Pack,
        Loc::Vault,
    ]
    .into_iter()
    .find(|&l| position_word(Some(l)) == word)
}

/// The position word and the two cell words of an item at `place`: a grid item its grid's
/// word and top-left cell, a worn item its slot's word and (0, 0), any other (in the hand, loose, unplaced) 0 and
/// (−1, −1).
pub fn position_words(place: Place) -> (i32, [i32; 2]) {
    match place {
        Place::Grid { loc, cell, .. } => (
            position_word(Some(loc)),
            [i32::from(cell.0), i32::from(cell.1)],
        ),
        Place::Worn { slot, .. } => (position_word(Some(slot)), [0, 0]),
        _ => (0, [-1, -1]),
    }
}
