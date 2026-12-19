//! The item system: items, inventories, money, equipping, using, containers and
//! treasure, over the tables of [`ItemData`] and the engine of [`ItemHost`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use vtm_script::bridge::Guid;

use super::data::{ItemData, ItemEffect, ItemTemplate, Loc, flag};
use super::grid::Cell;
use super::host::{Foley, ItemHost, Reach, WorldPlace};
use super::inventory::{Inventory, Item, Place};
use super::rng::TreasureRng;
use super::shop::Shop;
use super::trade::Trade;
use super::treasure::{Rolled, roll};

/// `ACTOR_STAT_*` numbers the items read.
pub mod stat {
    pub const GENERATION: i32 = 9;
    pub const MANIPULATION: i32 = 12;
    pub const MANA: i32 = 17;
    pub const MANAPOOL: i32 = 18;
}

/// An active weapon override.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Override {
    pub weapon: Guid,
    pub armour_off: bool,
    pub fist_meshes: bool,
}

/// One entry of the dump's `inv` list; the engine supplies the thing keys and sorts.
#[derive(Clone, Debug, PartialEq)]
pub struct InvEntry {
    pub item: Guid,
    pub tmpl: String,
    pub count: i32,
    /// `None` for an item without a place (repack, §3.4).
    pub loc: Option<Loc>,
    pub cell: Option<Cell>,
    pub iflags: Vec<String>,
}

/// Where the inventory pane puts the item on the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A grid cell: the item's lower-left cell (rows counted up, §3.1 rev 14).
    Cell(Loc, Cell),
    /// A worn slot.
    Slot(Loc),
}

/// The system's state.
#[derive(Debug, Default)]
pub(super) struct State {
    pub items: HashMap<Guid, Item>,
    pub invs: HashMap<Guid, Inventory>,
    pub money: i32,
    pub rng: TreasureRng,
    pub shops: Vec<Shop>,
    pub trade: Option<Trade>,
    pub broken: HashSet<Guid>,
    /// The health of damaged breakable containers.
    pub container_health: HashMap<Guid, f32>,
    pub overrides: HashMap<Guid, Override>,
    /// The temporary weapons in the hand: actor → the carried item that is its wielded weapon.
    pub temporary: HashMap<Guid, Guid>,
    /// The temporary weapon the last restore of an actor put away (its unit is used up next, `combat` §3.4).
    pub thrown: HashMap<Guid, Guid>,
}

/// A money gain above this makes the bark draw.
const MONEY_BARK_MIN: i32 = 10;
/// The chance of `vox_gotcash` at such a gain.
const MONEY_BARK_CHANCE: f64 = 0.2;

impl State {
    pub fn inv(&mut self, actor: Guid) -> &mut Inventory {
        self.invs.entry(actor).or_default()
    }

    fn twohanded(&self, item: Guid) -> bool {
        self.items
            .get(&item)
            .is_some_and(|i| i.flags & flag::TWOHANDED != 0)
    }

    /// Take an item out of wherever it is held; it becomes loose. Its former place.
    pub fn detach(&mut self, item: Guid) -> Option<Place> {
        let place = self.items.get(&item)?.place;
        if let Some(owner) = place.holder() {
            self.inv(owner).take(item);
        }
        self.items.get_mut(&item)?.place = Place::Loose;
        Some(place)
    }

    /// Put a loose item into a grid of the owner's inventory (the caller checked the spot).
    pub fn attach_grid(&mut self, owner: Guid, item: Guid, loc: Loc, cell: Cell) {
        let size = self.items[&item].template.cells();
        let inv = self.inv(owner);
        if let Some(g) = inv.grid_mut(loc) {
            g.place(item, cell, size);
        }
        inv.push_front(item);
        self.items.get_mut(&item).unwrap().place = Place::Grid { owner, loc, cell };
    }

    /// Put a loose item into the owner's hand.
    pub fn attach_hand(&mut self, owner: Guid, item: Guid) {
        self.inv(owner).hand = Some(item);
        self.items.get_mut(&item).unwrap().place = Place::Hand { owner };
    }

    /// Place a loose item by §3.3 in the first of the grids that has room; the grid and cell.
    pub fn place_auto(&mut self, owner: Guid, item: Guid, order: &[Loc]) -> Option<(Loc, Cell)> {
        let size = self.items.get(&item)?.template.cells();
        let (loc, cell) = order
            .iter()
            .find_map(|&loc| Some((loc, self.inv(owner).free_spot(loc, size)?)))?;
        self.attach_grid(owner, item, loc, cell);
        Some((loc, cell))
    }

    /// Repack the pack.
    pub fn repack(&mut self, owner: Guid) {
        let inv = self.inv(owner);
        let mut placed: Vec<(Guid, (u8, u8), usize)> = inv
            .pack
            .items
            .iter()
            .map(|p| {
                let order = inv
                    .list
                    .iter()
                    .position(|&x| x == p.item)
                    .unwrap_or(usize::MAX);
                (p.item, p.size, order)
            })
            .collect();
        inv.pack.items.clear();
        placed
            .sort_by_key(|&(_, (w, h), order)| (std::cmp::Reverse(h), std::cmp::Reverse(w), order));
        for (item, size, _) in placed {
            let inv = self.inv(owner);
            let spot = if size.1 >= 4 {
                None
            } else if let Some(c) = inv.pack.first_free(size) {
                inv.pack.place(item, c, size);
                Some((Loc::Pack, c))
            } else if let Some(c) = inv.free_spot(Loc::Belt, size) {
                inv.belt.place(item, c, size);
                Some((Loc::Belt, c))
            } else {
                None
            };
            self.items.get_mut(&item).unwrap().place = match spot {
                Some((loc, cell)) => Place::Grid { owner, loc, cell },
                None => Place::Unplaced { owner },
            };
        }
    }

    /// The items displaced when `incoming` is worn in the target slot: the
    /// slot's own item, and the linked slot's item when either of the two is TWOHANDED. So for an item without
    /// TWOHANDED only the target slot counts (a TWOHANDED item filling it from the linked slot included); for a
    /// TWOHANDED item both slots of the pair count.
    fn slot_occupants(&self, owner: Guid, slot: Loc, incoming: Guid) -> Vec<Guid> {
        let Some(inv) = self.invs.get(&owner) else {
            return Vec::new();
        };
        let mut v: Vec<Guid> = inv.worn.get(&slot).copied().into_iter().collect();
        if let Some(other) = slot.linked().and_then(|l| inv.worn.get(&l).copied())
            && (self.twohanded(other) || self.twohanded(incoming))
            && !v.contains(&other)
        {
            v.push(other);
        }
        v
    }
}

/// The outcome of one try of a member's weapon switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchTry {
    /// The weapon was switched to.
    Switched,
    /// Refused: nothing changed; the next item is tried.
    Refused,
    /// The search ends without a switch (the scripts refused the taking off, or the try was undone).
    Ended,
}

/// The item system.
pub struct ItemWorld<D, H> {
    pub data: D,
    pub host: H,
    pub(super) st: RefCell<State>,
}

/// Whether an item type has a worn slot.
fn has_worn_slot(item_type: Option<i32>) -> bool {
    matches!(item_type, Some(1..=6 | 8 | 10))
}

fn stat_ok(s: f32, v: f32, at_most: bool) -> bool {
    if at_most {
        s <= v.abs()
    } else if v < 0.0 {
        s >= v && s <= -v
    } else {
        s >= v
    }
}

impl<D: ItemData, H: ItemHost> ItemWorld<D, H> {
    pub fn new(data: D, host: H) -> ItemWorld<D, H> {
        ItemWorld {
            data,
            host,
            st: RefCell::new(State::default()),
        }
    }

    pub(super) fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.st.borrow_mut())
    }

    // ---- items

    /// Register an item thing the engine created (a scene thing, `SpawnThing`, …): flags and amount from its
    /// template.
    pub fn register_item(&self, id: Guid, template: ItemTemplate) {
        let (flags, amount, effects) = (template.flags, template.amount, template.effects.clone());
        self.register_with(id, template, flags, amount, effects);
    }

    /// Register an item thing with its own flags, amount and effects.
    pub fn register_with(
        &self,
        id: Guid,
        template: ItemTemplate,
        flags: u32,
        amount: i32,
        effects: Vec<ItemEffect>,
    ) {
        self.with(|s| {
            s.items.insert(
                id,
                Item {
                    id,
                    template,
                    flags,
                    amount,
                    effects,
                    place: Place::Loose,
                },
            )
        });
    }

    /// The engine deleted a thing: forget it (and take it out of any inventory).
    pub fn forget(&self, id: Guid) {
        self.with(|s| {
            s.detach(id);
            s.items.remove(&id);
            s.invs.remove(&id);
        });
    }

    /// A copy of an item.
    pub fn item(&self, id: Guid) -> Option<Item> {
        self.with(|s| s.items.get(&id).cloned())
    }

    pub fn is_item(&self, id: Guid) -> bool {
        self.with(|s| s.items.contains_key(&id))
    }

    /// The item flag word (0 for no item).
    pub fn flags(&self, id: Guid) -> u32 {
        self.with(|s| s.items.get(&id).map_or(0, |i| i.flags))
    }

    pub fn set_flags(&self, id: Guid, flags: u32) {
        self.with(|s| {
            if let Some(i) = s.items.get_mut(&id) {
                i.flags = flags;
            }
        });
    }

    pub fn set_amount(&self, id: Guid, amount: i32) {
        self.with(|s| {
            if let Some(i) = s.items.get_mut(&id) {
                i.amount = amount;
            }
        });
    }

    /// Create an item of a rolled or plain offer (registered, loose, outside every world); `extra` flags are added.
    pub fn create(&self, rolled: &Rolled, extra: u32) -> Option<Guid> {
        let id = self.host.spawn_item(&rolled.template.name)?;
        self.register_with(
            id,
            rolled.template.clone(),
            rolled.template.flags | extra,
            rolled.amount,
            rolled.all_effects(),
        );
        Some(id)
    }

    pub(super) fn delete(&self, id: Guid) {
        // The engine sees the item's last state while it deletes the thing, then the system forgets it.
        self.host.delete_thing(id);
        self.forget(id);
    }

    // ---- money

    pub fn money(&self) -> i32 {
        self.with(|s| s.money)
    }

    /// Set the party's money (character file `cash`, scripts); never below 0.
    pub fn set_money(&self, gold: i32) {
        self.with(|s| s.money = gold.max(0));
    }

    // ---- the shared generator

    /// Seed the generator (start-up reading of the treasure file; the engine passes the local time in the hour).
    pub fn seed(&self, seed: u32) {
        self.with(|s| s.rng.seed(seed));
    }

    /// The generator state and the draws since its last seeding.
    pub fn rng(&self) -> TreasureRng {
        self.with(|s| s.rng.clone())
    }

    /// Puts back a generator state taken with [`ItemWorld::rng`] (`saveload` rev 10 §4.2, `items` rev 18
    /// §8.1, `particles` rev 16 §1: a save-game load does not seed the shared generator; the item world the
    /// load makes anew goes on from the state before it).
    pub fn set_rng(&self, rng: TreasureRng) {
        self.with(|s| s.rng = rng);
    }

    /// One draw for a system sharing the generator (particles, render specs).
    pub fn draw(&self) -> f32 {
        self.with(|s| s.rng.uniform())
    }

    /// One draw for a system sharing the generator that takes the new state itself (particles,
    /// `particles` §1 rev 3).
    pub fn draw_state(&self) -> u32 {
        self.with(|s| s.rng.step())
    }

    /// Another recurrence of a user sharing the generator on the shared state (`particles` §9.2, the
    /// second recurrence of a `liquid` emitter).
    pub fn draw_with(&self, f: impl FnOnce(u32) -> u32) -> u32 {
        self.with(|s| s.rng.advance(f))
    }

    /// Roll one item of a class from the shared generator.
    pub fn roll(&self, class: i32, force: bool) -> Option<Rolled> {
        let mut rng = self.with(|s| std::mem::take(&mut s.rng));
        let r = roll(class, force, &mut rng, &self.data);
        self.with(|s| s.rng = rng);
        r
    }

    // ---- inventories

    /// The actor's inventory list, newest first.
    pub fn inventory(&self, actor: Guid) -> Vec<Guid> {
        self.with(|s| {
            s.invs
                .get(&actor)
                .map(|i| i.list.clone())
                .unwrap_or_default()
        })
    }

    /// The item in the actor's hand (on the cursor for the controlled character).
    pub fn hand(&self, actor: Guid) -> Option<Guid> {
        self.with(|s| s.invs.get(&actor).and_then(|i| i.hand))
    }

    /// The neighbour of an item in its holder's list (natives_misc §8): `next` = the item added before it.
    pub fn list_step(&self, item: Guid, next: bool) -> Guid {
        self.with(|s| {
            let Some(owner) = s.items.get(&item).and_then(|i| i.place.inventory_owner()) else {
                return 0;
            };
            let list = &s.invs[&owner].list;
            let Some(k) = list.iter().position(|&x| x == item) else {
                return 0;
            };
            let j = if next {
                k.checked_add(1)
            } else {
                k.checked_sub(1)
            };
            j.and_then(|j| list.get(j).copied()).unwrap_or(0)
        })
    }

    /// Whether an item counts as wearable for a pick-up.
    fn wearable(&self, item: &Item) -> bool {
        !item.template.worn_slots().is_empty()
            && !(item.template.item_type == Some(1) && self.host.weapon_usable_in_hand(item.id))
    }

    /// A gain of money by `actor`: one draw u at every
    /// gain of more than 10 by a money item picked up (also one a script hands over) or a sale, made after the money
    /// changed, whether or not the bark plays; with u < 0.2 and an actor that can bark its
    /// `vox_gotcash`. Money that is set (console `cash`, a load) or the character file's `cash` never comes here.
    pub(crate) fn money_gained(&self, actor: Guid, amount: i32) {
        if amount <= MONEY_BARK_MIN {
            return;
        }
        if self
            .host
            .money_bark_draw()
            .is_some_and(|u| u < MONEY_BARK_CHANCE)
            && self.host.can_bark(actor)
        {
            self.host.actor_voice(actor, "vox_gotcash");
        }
    }

    /// Take a loose item: `AddToActorInventory`, a pick-up on arrival, a
    /// click in the world. Whether it was taken.
    pub fn take(&self, actor: Guid, item: Guid) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        if it.place != Place::Loose || !it.template.is_item() {
            return false;
        }
        if !self.host.may_pick_up(actor, item) {
            return false;
        }
        let controlled = self.host.controlled() == actor;
        if it.flags & flag::INSTANTCASH != 0 {
            self.host.item_foley(item, Foley::Pickup, item);
            self.with(|s| s.money = s.money.saturating_add(it.amount.max(0)));
            if controlled {
                let key: &[u8] = if self.host.modern_setting() {
                    b"RPG_PICKEDUPCASHMD"
                } else {
                    b"RPG_PICKEDUPCASHDA"
                };
                let text = replace_d(&self.host.text(key), it.amount);
                self.host.log_message(&text);
            }
            self.money_gained(actor, it.amount);
            self.delete(item);
            return true;
        }
        if it.template.item_type == Some(7) {
            self.host.item_foley(item, Foley::Pickup, item);
            self.delete(item);
            return true;
        }
        let hand_empty = self.hand(actor).is_none();
        if controlled && hand_empty && self.host.inventory_pane_open() {
            self.to_hand_from_world(actor, item);
            return true;
        }
        let order: &[Loc] = if self.wearable(&it) {
            &[Loc::Pack, Loc::Belt]
        } else {
            &[Loc::Belt, Loc::Pack]
        };
        let placed = |w: &Self| w.with(|s| s.place_auto(actor, item, order)).is_some();
        let ok = if placed(self) {
            true
        } else if controlled {
            if hand_empty {
                self.to_hand_from_world(actor, item);
                return true;
            }
            self.with(|s| s.repack(actor));
            placed(self)
        } else {
            self.with(|s| s.repack(actor));
            if placed(self) {
                true
            } else if hand_empty {
                self.to_hand_from_world(actor, item);
                return true;
            } else {
                false
            }
        };
        if !ok {
            self.host.actor_voice(actor, "vox_inventoryfull");
            return false;
        }
        // `foley` rev 9 §4.1: the `pickup` sounds at the item before it leaves the world.
        self.host.item_foley(item, Foley::Pickup, item);
        self.host.take_from_world(item);
        true
    }

    fn to_hand_from_world(&self, actor: Guid, item: Guid) {
        self.with(|s| s.attach_hand(actor, item));
        self.host.item_foley(item, Foley::Pickup, item);
        self.host.take_from_world(item);
        if self.host.controlled() == actor {
            self.host.cursor_changed(Some(item));
        }
    }

    /// A character file's item line: the loose item goes into that grid at its first free
    /// spot, without sound; false when it does not fit (the character is left without it).
    pub fn give_to_grid(&self, actor: Guid, item: Guid, loc: Loc) -> bool {
        let loose = self.with(|s| s.items.get(&item).is_some_and(|i| i.place == Place::Loose));
        loose && self.with(|s| s.place_auto(actor, item, &[loc])).is_some()
    }

    /// `AddToActorInventory` (natives_actor §9.3): only category item.
    pub fn add_to_inventory(&self, actor: Guid, item: Guid) -> bool {
        let is_item = self.with(|s| {
            s.items
                .get(&item)
                .is_some_and(|i| i.template.thing_type == Some(super::data::thing_type::ITEM))
        });
        is_item && self.take(actor, item)
    }

    /// `ActorActionPickup` (natives_actor §9.3): a loose item of the actor's world, taken now or on arrival.
    pub fn pickup(&self, actor: Guid, item: Guid, flags: i32) -> bool {
        let loose = self.with(|s| {
            s.items
                .get(&item)
                .is_some_and(|i| i.place == Place::Loose && i.template.is_item())
        });
        if !loose || !self.host.loose_in_world_of(item, actor) {
            return false;
        }
        match self.host.pickup_action(actor, item, flags) {
            Reach::Now => self.take(actor, item),
            Reach::Approach => true,
            Reach::Fails => false,
        }
    }

    /// Take a worn item off; it becomes loose. Whether it was taken off.
    fn take_off(&self, actor: Guid, item: Guid, slot: Loc) -> bool {
        if self.host.shape_changed(actor) || !self.host.may_take_off(actor, item) {
            return false;
        }
        self.host.end_item_effects(actor, item);
        self.with(|s| {
            s.detach(item);
            if let Some(i) = s.items.get_mut(&item) {
                i.flags &= !flag::BEINGWORN;
            }
        });
        self.host.worn_changed(actor, item, slot, false);
        self.host.worn_callback(actor, item, false);
        self.host.item_foley(item, Foley::Remove, actor);
        self.end_override_of(actor, item);
        true
    }

    /// `messages rpg` §5.5 on a network game's client: the host's take-off `0x14`: a worn item of the actor is
    /// taken off and goes into the inventory's first place, or into the hand when it does not fit and the hand is
    /// free. Whether it came off.
    pub fn host_take_off(&self, actor: Guid, item: Guid) -> bool {
        let Some(Place::Worn { owner, slot }) = self.with(|s| s.items.get(&item).map(|i| i.place))
        else {
            return false;
        };
        if owner != actor || !self.take_off(actor, item, slot) {
            return false;
        }
        let order = [Loc::Pack, Loc::Belt];
        if self.with(|s| s.place_auto(actor, item, &order)).is_none() && self.hand(actor).is_none()
        {
            self.with(|s| s.attach_hand(actor, item));
        }
        true
    }

    /// `messages rpg` §5.7: a stash move of the actor: `take` (0 none), an item of its stash (place 0x4000), is
    /// taken out first; `put` (0 none), an item it holds and does not wear, goes into the stash grid's first free spot
    /// (none: stop, nothing more); the item taken out goes into the inventory's first place (else the hand). Whether
    /// every named move was made.
    pub fn stash_move(&self, actor: Guid, put: Guid, take: Guid) -> bool {
        let take_ok = take == 0
            || self.with(|s| {
                matches!(
                    s.items.get(&take).map(|i| i.place),
                    Some(Place::Grid { owner, loc: Loc::Vault, .. }) if owner == actor
                )
            });
        let put_ok = put == 0
            || self.with(|s| {
                s.items.get(&put).is_some_and(|i| {
                    i.place.holder() == Some(actor) && !matches!(i.place, Place::Worn { .. })
                })
            });
        if !take_ok || !put_ok {
            return false;
        }
        if take != 0 {
            self.with(|s| s.detach(take));
        }
        if put != 0 {
            let before = self.with(|s| s.detach(put));
            if self
                .with(|s| s.place_auto(actor, put, &[Loc::Vault]))
                .is_none()
            {
                // No room in the stash: the item goes back where it was.
                if let Some(Place::Hand { .. }) = before {
                    self.with(|s| s.attach_hand(actor, put));
                } else {
                    self.with(|s| s.place_auto(actor, put, &[Loc::Pack, Loc::Belt]));
                }
                if take != 0 {
                    self.with(|s| s.place_auto(actor, take, &[Loc::Vault]));
                }
                return false;
            }
        }
        if take != 0
            && self
                .with(|s| s.place_auto(actor, take, &[Loc::Pack, Loc::Belt]))
                .is_none()
            && self.hand(actor).is_none()
        {
            self.with(|s| s.attach_hand(actor, take));
        }
        true
    }

    fn end_override_of(&self, actor: Guid, item: Guid) {
        let hit = self.with(|s| s.overrides.get(&actor).is_some_and(|o| o.weapon == item));
        if hit {
            self.cancel_weapon_override(actor);
        }
    }

    /// Take an item out of its holder's inventory or hand: a worn item is taken off first; the `remove` foley
    /// sounds; the item becomes loose. The holder, or `None` when nothing was removed.
    pub fn take_out(&self, item: Guid) -> Option<Guid> {
        let place = self.with(|s| s.items.get(&item).map(|i| i.place))?;
        let holder = place.holder()?;
        if self.host.shape_changed(holder) {
            return None;
        }
        match place {
            Place::Worn { slot, .. } => {
                if !self.take_off(holder, item, slot) {
                    return None;
                }
            }
            _ => {
                // §3.7: a temporary weapon that leaves its holder gives the hand back to the remembered weapon.
                if self.temporary_weapon(holder) == Some(item) {
                    self.cancel_temporary_weapon(holder);
                }
                self.with(|s| s.detach(item));
                self.host.item_foley(item, Foley::Remove, holder);
                self.end_override_of(holder, item);
                if matches!(place, Place::Hand { .. }) && self.host.controlled() == holder {
                    self.host.cursor_changed(None);
                }
            }
        }
        Some(holder)
    }

    // ---- temporary weapons and drops on the floor

    /// Whether the item is a weapon whose current mode is consumed (bit 0x20): one that is thrown from the cursor as a
    /// temporary weapon.
    pub fn throwable(&self, item: Guid) -> bool {
        self.item(item).is_some_and(|i| {
            i.template.thing_type == Some(super::data::thing_type::WEAPON)
                && self.host.weapon_usable_in_hand(item)
        })
    }

    /// `combat` §3.7: the player starts an attack while holding on the cursor a weapon whose current mode is
    /// consumed: that item becomes the wielded weapon, the weapon wielded so far is remembered (the armour is not
    /// touched). One at a time (and not during a weapon override): a second request changes nothing. Whether the item
    /// is the temporary weapon now.
    pub fn start_temporary_weapon(&self, actor: Guid, item: Guid) -> bool {
        if self.hand(actor) != Some(item) || !self.throwable(item) {
            return false;
        }
        let (busy, same) = self.with(|s| {
            let cur = s.temporary.get(&actor).copied();
            (
                cur.is_some() || s.overrides.contains_key(&actor),
                cur == Some(item),
            )
        });
        if busy {
            return same;
        }
        self.with(|s| {
            s.temporary.insert(actor, item);
            s.thrown.remove(&actor);
        });
        self.host.wield_temporary(actor, Some(item));
        true
    }

    /// The temporary weapon in the actor's hand.
    pub fn temporary_weapon(&self, actor: Guid) -> Option<Guid> {
        self.with(|s| s.temporary.get(&actor).copied())
    }

    /// Restoring: the remembered weapon is wielded again and the memory cleared; the temporary weapon is
    /// remembered as the one whose unit [`Self::use_up_weapon_unit`] uses up next (an attack frame restores right
    /// before that). Nothing without a temporary weapon. The weapon that was put away.
    pub fn restore_temporary_weapon(&self, actor: Guid) -> Option<Guid> {
        let item = self.with(|s| {
            let item = s.temporary.remove(&actor);
            match item {
                Some(i) => s.thrown.insert(actor, i),
                None => s.thrown.remove(&actor),
            };
            item
        });
        if item.is_some() {
            self.host.wield_temporary(actor, None);
        }
        item
    }

    /// The temporary weapon goes without being thrown (an attack that did not start, the item leaving the hand): the
    /// remembered weapon is wielded again and no unit is used up.
    pub fn cancel_temporary_weapon(&self, actor: Guid) {
        self.restore_temporary_weapon(actor);
        self.with(|s| s.thrown.remove(&actor));
    }

    /// One unit of a thrown temporary weapon is used up: its amount falls
    /// by 1; at 0 a DESTROYABLE item leaves the hand and is deleted, any other keeps amount 0 and gets DISABLED (as
    /// [`Self::use_up_weapon_unit`] does for a worn weapon). False when the last restore put none away.
    fn use_up_thrown(&self, actor: Guid) -> bool {
        let Some(item) = self.with(|s| s.thrown.remove(&actor)) else {
            return false;
        };
        let Some(it) = self.item(item) else {
            return true;
        };
        let amount = it.amount - 1;
        self.set_amount(item, amount.max(0));
        if amount > 0 {
            return true;
        }
        if it.flags & flag::DESTROYABLE == 0 {
            self.set_flags(item, it.flags | flag::DISABLED);
            return true;
        }
        let held = self.hand(actor) == Some(item);
        self.with(|s| {
            s.detach(item);
        });
        if held && self.host.controlled() == actor {
            self.host.cursor_changed(None);
        }
        self.delete(item);
        true
    }

    /// Dropping on the floor: the item in the actor's hand is put into the world at `point` (in the sector
    /// that contains it); the `drop` foley sounds. A temporary weapon in the hand is restored first (§3.7: it leaves
    /// its holder). False when the item is not in the hand or the point is in no sector (the item stays in the hand).
    pub fn drop_held(&self, actor: Guid, item: Guid, point: [f32; 3]) -> bool {
        if self.hand(actor) != Some(item) || self.host.shape_changed(actor) {
            return false;
        }
        if !self.host.put_at_point(item, actor, point) {
            return false;
        }
        if self.temporary_weapon(actor) == Some(item) {
            self.cancel_temporary_weapon(actor);
        }
        self.with(|s| {
            s.detach(item);
        });
        if self.host.controlled() == actor {
            self.host.cursor_changed(None);
        }
        self.host.item_foley(item, Foley::Drop, item);
        true
    }

    /// `RemoveItemFromInventory` (natives_misc §8): take the item out and put it into the world at the holder; the
    /// holder's id, 0 when nothing was removed.
    pub fn remove_from_inventory(&self, item: Guid) -> Guid {
        let Some(holder) = self.take_out(item) else {
            return 0;
        };
        if !self.host.put_in_world(item, holder, WorldPlace::At) {
            self.delete(item);
        }
        holder
    }

    /// `DestroyActorHeldItem`: empty the hand and destroy its item; false when none is held.
    pub fn destroy_held_item(&self, actor: Guid) -> bool {
        let Some(item) = self.hand(actor) else {
            return false;
        };
        self.forget(item);
        if self.host.controlled() == actor {
            self.host.cursor_changed(None);
        }
        self.host.destroy_thing(item);
        true
    }

    // ---- restrictions

    /// Whether the actor may use (wear, use) the item: the restrictions for player characters outside cheat mode, then
    /// the scripts' can-use callbacks.
    pub fn can_use(&self, actor: Guid, item: Guid) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        if self.host.is_player_character(actor) && !self.host.cheat_mode() {
            for &(kind, v) in &it.template.restrictions {
                if !self.restriction_ok(actor, kind, v) {
                    return false;
                }
            }
        }
        self.host.may_use(actor, item)
    }

    /// Whether the template's restrictions allow the actor to use such an item (§4.3, without the scripts'
    /// callbacks, which need an item thing): a trade-list line's rollover colour.
    pub fn restrictions_allow(&self, actor: Guid, template: &ItemTemplate) -> bool {
        if !self.host.is_player_character(actor) || self.host.cheat_mode() {
            return true;
        }
        template
            .restrictions
            .iter()
            .all(|&(kind, v)| self.restriction_ok(actor, kind, v))
    }

    /// The red test of a trade-list offer's name: the restriction rule of §4.3
    /// alone, for any viewer, without the scripts' callbacks or the cheat mode; a restriction with v < 0 refuses when
    /// the stat is below |v| (it acts as a minimum).
    pub fn offer_restrictions_allow(&self, actor: Guid, template: &ItemTemplate) -> bool {
        template
            .restrictions
            .iter()
            .all(|&(kind, v)| self.restriction_test(actor, kind, v, true))
    }

    fn restriction_ok(&self, actor: Guid, kind: i32, v: f32) -> bool {
        self.restriction_test(actor, kind, v, false)
    }

    fn restriction_test(&self, actor: Guid, kind: i32, v: f32, offer: bool) -> bool {
        let h = &self.host;
        let ok = |s: f32, at_most: bool| {
            if offer && v < 0.0 && !at_most {
                s >= -v
            } else {
                stat_ok(s, v, at_most)
            }
        };
        match kind {
            1..=17 => ok(h.stat(actor, kind - 1), kind - 1 == stat::GENERATION),
            18 => ok(h.health(actor), false),
            19..=21 => h.actor_kind(actor) == kind - 19,
            22..=24 => h.actor_kind(actor) != kind - 22,
            25 => ok(h.stat(actor, stat::MANA), false),
            26 => ok(h.stat(actor, stat::MANAPOOL), false),
            _ => true,
        }
    }

    // ---- wearing

    /// Wear a loose item in a slot (no checks): flags, place, foley twice, the wearer's slot, effects, callbacks.
    fn wear(&self, actor: Guid, item: Guid, slot: Loc) {
        self.wear_with(actor, item, slot, true);
    }

    /// [`Self::wear`]; `foley`: the `wear` events are played (not for a character file's `equip` line, §4.1 rev 24).
    fn wear_with(&self, actor: Guid, item: Guid, slot: Loc, foley: bool) {
        self.put_on(actor, item, slot);
        if foley {
            self.host.item_foley(item, Foley::Wear, actor);
            self.host.item_foley(item, Foley::Wear, actor);
        }
        let effects = self.with(|s| {
            s.items
                .get(&item)
                .map(|i| i.effects.clone())
                .unwrap_or_default()
        });
        self.host.worn_changed(actor, item, slot, true);
        self.host.start_item_effects(actor, item, &effects, false);
        self.host.worn_callback(actor, item, true);
    }

    /// The flags and place of a worn item, and the wearer's slot.
    fn put_on(&self, actor: Guid, item: Guid, slot: Loc) {
        self.with(|s| {
            s.inv(actor).worn.insert(slot, item);
            s.inv(actor).push_front(item);
            let i = s.items.get_mut(&item).unwrap();
            i.flags |= flag::BEINGWORN;
            i.place = Place::Worn { owner: actor, slot };
        });
    }

    /// A character file's `equip` line: the loose
    /// item is worn in `slot` while the character is built, without sound and before any script knows it (O
    /// `m5/newgame`: no wear foley, the broadsword wielded with its blade trail at `level_loaded`); false when the slot
    /// does not take it or is not free (the character is left without it).
    pub fn give_worn(&self, actor: Guid, item: Guid, slot: Loc) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        if it.place != Place::Loose
            || !it.template.worn_slots().contains(&slot)
            || !self.with(|s| s.slot_occupants(actor, slot, item).is_empty())
        {
            return false;
        }
        self.host.take_from_world(item);
        self.put_on(actor, item, slot);
        self.host.worn_changed(actor, item, slot, true);
        self.host
            .start_item_effects(actor, item, &it.effects, false);
        true
    }

    /// The scripts equip a loose or inventory item: false when the slot does not take it, the actor
    /// cannot use it, the slot (with its linked slot) is not free, or a TWOHANDED weapon and a shield or utility item
    /// would be worn together.
    pub fn equip(&self, actor: Guid, item: Guid, slot: Loc) -> bool {
        self.equip_with(actor, item, slot, true)
    }

    /// An item worn from a character file's `item <template> equip` line of a thing made during play (`items`
    /// rev 24 §4.1, `foley` rev 10 §4.1, Q2001): as [`Self::equip`] (added, worn, its effects started, the
    /// worn callbacks run), but no `wear` foley is played, neither at the item nor at the wearer (O `m6/hud_probe`,
    /// `m6/hud_rand_probe24b` t 154: `SpawnThing("Serena")` wears the `dagger` of `misc/serena.npc` silently).
    pub fn equip_from_file(&self, actor: Guid, item: Guid, slot: Loc) -> bool {
        self.equip_with(actor, item, slot, false)
    }

    fn equip_with(&self, actor: Guid, item: Guid, slot: Loc, foley: bool) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        if !it.template.worn_slots().contains(&slot) || !self.can_use(actor, item) {
            return false;
        }
        if it.template.item_type == Some(1) && self.with(|s| s.overrides.contains_key(&actor)) {
            return false;
        }
        if !self.with(|s| s.slot_occupants(actor, slot, item).is_empty()) {
            return false;
        }
        if matches!(it.place, Place::Worn { .. }) {
            return false;
        }
        if it.place != Place::Loose {
            self.with(|s| s.detach(item));
        } else {
            self.host.take_from_world(item);
        }
        self.wear_with(actor, item, slot, foley);
        true
    }

    /// The weapon switch of a player-kind member out of ammunition: whether the try
    /// with inventory weapon `item` switched ([`Self::try_switch_weapon`]).
    pub fn switch_weapon(&self, actor: Guid, item: Guid) -> bool {
        self.try_switch_weapon(actor, item) == SwitchTry::Switched
    }

    /// One try of a party member's weapon switch, in this order:
    /// 1. refused (nothing changes) when `item` is not a weapon of the actor's inventory other than the wielded one,
    ///    the actor may not use it by §4.3 (a shape change and a weapon override included), or it is TWOHANDED and
    ///    the actor wears a shield (item type 3) or a utility item (type 10);
    /// 2. the item is taken out of its inventory place with its `remove` foley;
    /// 3. the wielded weapon is taken off by §4.2 (the scripts may refuse: the switch stops and the item of step 2 is
    ///    lost, in no place and no world);
    /// 4. the weapon taken off goes back into the inventory by the placement of §3.4 for an actor other than the
    ///    controlled character (pack then belt for a wearable item, belt then pack for a weapon whose current mode is
    ///    consumed; one repack; else the empty hand), with no `pickup` foley or callback; when even the hand is taken
    ///    the actor's `vox_inventoryfull` plays and the try is undone (the item placed back, pack then belt; the
    ///    weapon worn again) and the search ends (the engine does not loop, §4.4);
    /// 5. the item is worn in the right-weapon slot with the effects of wearing of §4.1, without `wear` foley.
    pub fn try_switch_weapon(&self, actor: Guid, item: Guid) -> SwitchTry {
        let slot = Loc::RightWeapon;
        let Some(it) = self.item(item) else {
            return SwitchTry::Refused;
        };
        let in_inventory = matches!(it.place, Place::Grid { owner, .. } | Place::Unplaced { owner } if owner == actor);
        if !in_inventory
            || it.template.thing_type != Some(super::data::thing_type::WEAPON)
            || !it.template.worn_slots().contains(&slot)
            || !self.can_use(actor, item)
            || self.host.shape_changed(actor)
            || self.with(|s| s.overrides.contains_key(&actor))
        {
            return SwitchTry::Refused;
        }
        if it.template.flags & flag::TWOHANDED != 0 && self.wears_item_type(actor, &[3, 10]) {
            return SwitchTry::Refused;
        }
        // 2.
        self.with(|s| s.detach(item));
        self.host.item_foley(item, Foley::Remove, actor);
        // 3.
        let old = self.with(|s| s.invs.get(&actor).and_then(|i| i.worn.get(&slot).copied()));
        if let Some(o) = old {
            if !self.take_off(actor, o, slot) {
                return SwitchTry::Ended;
            }
            // 4.
            if !self.place_for_member(actor, o) {
                if self.host.can_bark(actor) {
                    self.host.actor_voice(actor, "vox_inventoryfull");
                }
                let back = self.with(|s| {
                    s.place_auto(actor, item, &[Loc::Pack, Loc::Belt])
                        .or_else(|| {
                            s.repack(actor);
                            s.place_auto(actor, item, &[Loc::Pack, Loc::Belt])
                        })
                        .is_some()
                });
                // Rev 18 (D, audit m8-audit8-2): the hand is still taken, so an item that finds no room after the
                // repack is in no inventory place and in no world (lost), after a second `vox_inventoryfull` when
                // the member may bark; no attempt at its former cell as such.
                if !back && self.host.can_bark(actor) {
                    self.host.actor_voice(actor, "vox_inventoryfull");
                }
                self.wear_silently(actor, o, slot);
                return SwitchTry::Ended;
            }
        }
        // 5.
        self.wear_silently(actor, item, slot);
        SwitchTry::Switched
    }

    /// Whether the actor wears an item of one of these item types.
    fn wears_item_type(&self, actor: Guid, types: &[i32]) -> bool {
        self.with(|s| {
            s.invs.get(&actor).is_some_and(|inv| {
                inv.worn.values().any(|w| {
                    s.items
                        .get(w)
                        .and_then(|i| i.template.item_type)
                        .is_some_and(|t| types.contains(&t))
                })
            })
        })
    }

    /// The placement of §3.4 of a loose item into the inventory of an actor other than the controlled character, with
    /// no foley or callback: a wearable item the pack, then the belt; any other the belt, then the pack; one repack and
    /// the same again; else the empty hand. Whether it was placed.
    fn place_for_member(&self, actor: Guid, item: Guid) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        let order: &[Loc] = if self.wearable(&it) {
            &[Loc::Pack, Loc::Belt]
        } else {
            &[Loc::Belt, Loc::Pack]
        };
        self.with(|s| {
            if s.place_auto(actor, item, order).is_some() {
                return true;
            }
            s.repack(actor);
            if s.place_auto(actor, item, order).is_some() {
                return true;
            }
            if s.invs.get(&actor).is_some_and(|i| i.hand.is_none()) {
                s.attach_hand(actor, item);
                return true;
            }
            false
        })
    }

    /// Wears an item with the effects of wearing of §4.1 (`ITEM_FLAG_BEINGWORN`, the wielded weapon, its effects, the
    /// worn callbacks) but without the `wear` foley.
    fn wear_silently(&self, actor: Guid, item: Guid, slot: Loc) {
        self.put_on(actor, item, slot);
        let effects = self.with(|s| {
            s.items
                .get(&item)
                .map(|i| i.effects.clone())
                .unwrap_or_default()
        });
        self.host.worn_changed(actor, item, slot, true);
        self.host.start_item_effects(actor, item, &effects, false);
        self.host.worn_callback(actor, item, true);
    }

    /// A right press on the game view with an item on the cursor: the
    /// item goes back into the inventory by the placement of §3.4 (a wearable item the pack, then the belt; any other
    /// the belt, then the pack; the first free cell). False when it does not fit (the item stays on the cursor).
    pub fn put_back(&self, actor: Guid) -> bool {
        let Some(item) = self.hand(actor) else {
            return false;
        };
        let Some(it) = self.item(item) else {
            return false;
        };
        let order: &[Loc] = if self.wearable(&it) {
            &[Loc::Pack, Loc::Belt]
        } else {
            &[Loc::Belt, Loc::Pack]
        };
        let placed = self.with(|s| {
            s.detach(item);
            if s.place_auto(actor, item, order).is_some() {
                true
            } else {
                s.attach_hand(actor, item);
                false
            }
        });
        if placed && self.host.controlled() == actor {
            self.host.cursor_changed(None);
        }
        placed
    }

    /// A left click on another member's portrait with an item on the cursor (`hud` rev 20 §3.4, Q500; the caller
    /// tested the 400-unit distance): the item is taken off `from`'s cursor and `to` picks it up as an actor that is
    /// not the controlled character: a money item adds its amount to the money and is deleted (no message
    /// line), an item of type 7 is deleted, any other is placed in the pack or the belt by the wearable rule; without
    /// room `to`'s inventory is repacked once and the placement tried again, then the item goes into `to`'s empty
    /// hand; with its hand not empty `to`'s `vox_inventoryfull` plays (when it can bark) and the pick-up fails. The
    /// pick-up's own `pickup` foley is not played; on success the item's `wear` foley sounds at `to` (`foley`
    /// rev 9 §4.1). On failure the item goes back into `from`'s hand (on the cursor again; the caller flashes the
    /// cursor) and `to`'s repacked inventory stays. A temporary weapon in the hand is restored first (`combat`
    /// §3.7). False when there is no item in the hand, `to` is `from` or none, or the pick-up failed.
    pub fn hand_over(&self, from: Guid, to: Guid) -> bool {
        let Some(item) = self.hand(from) else {
            return false;
        };
        let Some(it) = self.item(item) else {
            return false;
        };
        if from == to || to == 0 {
            return false;
        }
        if self.temporary_weapon(from) == Some(item) {
            self.cancel_temporary_weapon(from);
        }
        self.with(|s| {
            s.detach(item);
        });
        self.end_override_of(from, item);
        let controlled_from = self.host.controlled() == from;
        if controlled_from {
            self.host.cursor_changed(None);
        }
        if it.flags & flag::INSTANTCASH != 0 {
            self.host.item_foley(item, Foley::Wear, to);
            self.with(|s| s.money = s.money.saturating_add(it.amount.max(0)));
            self.money_gained(to, it.amount);
            self.delete(item);
            return true;
        }
        if it.template.item_type == Some(7) {
            self.host.item_foley(item, Foley::Wear, to);
            self.delete(item);
            return true;
        }
        let order: &[Loc] = if self.wearable(&it) {
            &[Loc::Pack, Loc::Belt]
        } else {
            &[Loc::Belt, Loc::Pack]
        };
        let placed = |w: &Self| w.with(|s| s.place_auto(to, item, order)).is_some();
        let ok = placed(self)
            || {
                self.with(|s| s.repack(to));
                placed(self)
            }
            || {
                let empty = self.hand(to).is_none();
                if empty {
                    self.with(|s| s.attach_hand(to, item));
                }
                empty
            };
        if ok {
            self.host.item_foley(item, Foley::Wear, to);
            return true;
        }
        if self.host.can_bark(to) {
            self.host.actor_voice(to, "vox_inventoryfull");
        }
        self.with(|s| s.attach_hand(from, item));
        if controlled_from {
            self.host.cursor_changed(Some(item));
        }
        false
    }

    /// A scroll on the cursor whose discipline was cast by the use button: its amount falls by
    /// 1; at 0 it leaves the hand and is deleted.
    pub fn use_up_held(&self, actor: Guid, item: Guid) {
        let Some(it) = self.item(item) else { return };
        if self.hand(actor) != Some(item) {
            return;
        }
        let amount = it.amount - 1;
        if amount > 0 {
            self.set_amount(item, amount);
            return;
        }
        self.with(|s| {
            s.detach(item);
        });
        if self.host.controlled() == actor {
            self.host.cursor_changed(None);
        }
        self.delete(item);
    }

    // ---- the inventory pane

    /// Left click on an item icon with nothing on the cursor: the item is taken out onto the cursor.
    /// While the trade screen is open the click selects the item for a sale instead.
    pub fn pane_pick(&self, actor: Guid, item: Guid) -> bool {
        if self.with(|s| s.trade.is_some()) {
            return self.trade_select_item(item);
        }
        let owned = self.with(|s| {
            s.items.get(&item).and_then(|i| i.place.inventory_owner()) == Some(actor)
                && s.invs.get(&actor).is_some_and(|i| i.hand.is_none())
        });
        if !owned {
            return false;
        }
        if self.host.busy(actor) {
            self.host.negative();
            return false;
        }
        // `messages rpg` §5.5: a network game's client takes a worn item off by the host's answer.
        if let Some(Place::Worn { slot, .. }) = self.item(item).map(|i| i.place)
            && self.host.net_take_off(actor, item, slot)
        {
            return false;
        }
        if self.take_out(item).is_none() {
            return false;
        }
        self.with(|s| s.attach_hand(actor, item));
        if self.host.controlled() == actor {
            self.host.cursor_changed(Some(item));
        }
        true
    }

    /// The grid cell a left click targets with an item on the cursor: `point` is the
    /// cursor point relative to the grid's lower-left corner, y up, and `cell_px` the grid's cell size; the hot spot is the
    /// carried item's icon centre, or the negative cursor's (16, 16) while a refusal's flash is current (`flashing`:
    /// the caller keeps it with a [`super::grid::NegativeFlash`], rev 4). `None` without an item on the cursor or for a
    /// point outside the grid.
    pub fn pane_cell(
        &self,
        actor: Guid,
        point: (f32, f32),
        cell_px: (f32, f32),
        flashing: bool,
    ) -> Option<Cell> {
        let item = self.hand(actor)?;
        let hot = if flashing {
            super::grid::NEGATIVE_HOT_SPOT
        } else {
            super::grid::icon_hot_spot(self.item(item)?.template.cells())
        };
        super::grid::cursor_cell(point, hot, cell_px)
    }

    /// Left click on a grid cell or a worn slot with an item on the cursor. Whether it was placed; a
    /// refusal flashes the negative cursor and plays `NEGATIVE`, the item stays on the cursor.
    pub fn pane_place(&self, actor: Guid, target: Target) -> bool {
        let Some(item) = self.hand(actor) else {
            return false;
        };
        let ok = match target {
            Target::Cell(loc, cell) => self.place_in_cell(actor, item, loc, cell),
            Target::Slot(slot) => self.place_in_slot(actor, item, slot),
        };
        if !ok {
            self.host.negative();
        }
        ok
    }

    fn place_in_cell(&self, actor: Guid, item: Guid, loc: Loc, cell: Cell) -> bool {
        let swap = self.with(|s| {
            let size = s.items[&item].template.cells();
            if !Inventory::grid_takes(loc, size) {
                return None;
            }
            let g = s.inv(actor).grid(loc)?;
            if !g.inside(cell, size) {
                return None;
            }
            let occ = g.occupants(cell, size);
            (occ.len() <= 1).then(|| occ.first().copied())
        });
        let Some(swap) = swap else {
            return false;
        };
        self.with(|s| {
            if let Some(o) = swap {
                s.detach(o);
            }
            s.detach(item);
            s.attach_grid(actor, item, loc, cell);
            if let Some(o) = swap {
                s.attach_hand(actor, o);
            }
        });
        self.host.item_foley(item, Foley::Wear, actor);
        self.host.item_foley(item, Foley::Wear, actor);
        if self.host.controlled() == actor {
            self.host.cursor_changed(swap);
        }
        true
    }

    fn place_in_slot(&self, actor: Guid, item: Guid, slot: Loc) -> bool {
        let Some(it) = self.item(item) else {
            return false;
        };
        // Drop on the other slot of a pair: when the target slot does not accept the item but its
        // linked slot does, the drop acts on the linked slot.
        let slots = it.template.worn_slots();
        let slot = match slot.linked() {
            Some(other) if !slots.contains(&slot) && slots.contains(&other) => other,
            _ => slot,
        };
        if !slots.contains(&slot) || !self.can_use(actor, item) {
            return false;
        }
        if it.template.item_type == Some(1) && self.with(|s| s.overrides.contains_key(&actor)) {
            return false;
        }
        let occ = self.with(|s| s.slot_occupants(actor, slot, item));
        if occ.len() > 1 {
            return false;
        }
        let old = occ.first().copied();
        if let Some(o) = old {
            let oslot = self.with(|s| match s.items[&o].place {
                Place::Worn { slot, .. } => slot,
                _ => slot,
            });
            if !self.take_off(actor, o, oslot) {
                return false;
            }
        }
        self.with(|s| s.detach(item));
        self.wear(actor, item, slot);
        if let Some(o) = old {
            self.with(|s| s.attach_hand(actor, o));
        }
        if self.host.controlled() == actor {
            self.host.cursor_changed(old);
        }
        true
    }

    // ---- using

    /// Use an inventory item (the pane's right click; nothing while the trade screen is open). Whether it was used.
    pub fn use_item(&self, actor: Guid, item: Guid) -> bool {
        if self.with(|s| s.trade.is_some()) {
            return false;
        }
        let Some(it) = self.item(item) else {
            return false;
        };
        if it.place.inventory_owner() != Some(actor)
            || it.flags & flag::DISABLED != 0
            || self.host.is_dead(actor)
        {
            return false;
        }
        let ty = it.template.item_type;
        let hand_weapon = ty == Some(1) && self.host.weapon_usable_in_hand(item);
        if (has_worn_slot(ty) && !hand_weapon) || matches!(ty, Some(7 | 9)) {
            return false;
        }
        if !self.can_use(actor, item) {
            return false;
        }
        if hand_weapon || (ty == Some(11) && it.template.scroll.is_some()) {
            if self.hand(actor).is_some() {
                return false;
            }
            self.with(|s| {
                s.detach(item);
                s.attach_hand(actor, item);
            });
            self.host.item_foley(item, Foley::Use, actor);
            if self.host.controlled() == actor {
                self.host.cursor_changed(Some(item));
            }
            return true;
        }
        if self.host.net_request_use(actor, item) {
            return false;
        }
        if !self.host.used(actor, item) {
            return false;
        }
        match ty {
            Some(13) => {
                self.host.show_note(actor, &it.template.note);
            }
            Some(12) => self.set_amount(item, it.amount - 1),
            _ => {
                self.host.start_item_effects(actor, item, &it.effects, true);
                self.set_amount(item, it.amount - 1);
            }
        }
        self.host.item_foley(item, Foley::Use, actor);
        if ty != Some(13) && it.amount - 1 <= 0 {
            if it.flags & flag::DESTROYABLE != 0 {
                self.delete(item);
            } else {
                self.set_flags(item, it.flags | flag::DISABLED);
            }
        }
        true
    }

    /// A quick-use key: use the item of belt cell (`col`, 0) as a right
    /// click does, with the belt refill. An empty cell (or a dead character) does nothing.
    pub fn quick_use(&self, actor: Guid, col: u8) -> bool {
        let Some(item) = self.with(|s| {
            s.inv(actor)
                .belt
                .occupants((col, 0), (1, 1))
                .first()
                .copied()
        }) else {
            return false;
        };
        self.pane_use(actor, item)
    }

    /// A use from the inventory pane (right click) or a quick-use key: the use of [`Self::use_item`];
    /// when the item lay in the belt and the use emptied its cell (the item went into the hand, or was used up and
    /// deleted) and "backpack auto-load" is on, the first pack item of the same template in the order of the
    /// inventory list (newest first) moves into that belt cell and plays its `wear` foley.
    pub fn pane_use(&self, actor: Guid, item: Guid) -> bool {
        let belt = self.with(|s| s.invs.get(&actor).and_then(|i| i.belt.get(item)));
        let template = self.with(|s| s.items.get(&item).map(|i| i.template.name.clone()));
        if !self.use_item(actor, item) {
            return false;
        }
        let (Some(placed), Some(template)) = (belt, template) else {
            return true;
        };
        let emptied = self.with(|s| {
            s.invs
                .get(&actor)
                .is_none_or(|i| i.belt.get(item).is_none())
        });
        if !emptied || !self.host.backpack_autoload() {
            return true;
        }
        let moved = self.with(|s| {
            let inv = s.invs.entry(actor).or_default();
            let x = inv.list.iter().copied().find(|&x| {
                inv.pack.get(x).is_some()
                    && s.items.get(&x).is_some_and(|i| i.template.name == template)
            })?;
            let size = s.items[&x].template.cells();
            if !inv.belt.fits(placed.cell, size) {
                return None;
            }
            s.detach(x);
            s.attach_grid(actor, x, Loc::Belt, placed.cell);
            Some(x)
        });
        // Rev 22: the `wear` event is played by the moved item itself, a carried item, and no sound starts.
        // The entry choice of a `wear` event with several entries
        // is not made here (the item host plays a carried item's foley where it was, which other goldens show for the
        // pickup moves).
        let _ = moved;
        true
    }

    // ---- items in combat

    /// The item worn in a slot, if any.
    pub fn worn_in(&self, actor: Guid, slot: Loc) -> Option<Guid> {
        self.with(|s| s.invs.get(&actor).and_then(|i| i.worn.get(&slot).copied()))
    }

    /// The actor's worn armour (body slot) for combat; 0 for none.
    pub fn worn_armour(&self, actor: Guid) -> Guid {
        self.worn_in(actor, Loc::Body).unwrap_or(0)
    }

    /// The actor's shield (an item of type 3 in the left-weapon slot, §3.2) for combat; 0 for none.
    pub fn worn_shield(&self, actor: Guid) -> Guid {
        self.worn_in(actor, Loc::LeftWeapon)
            .filter(|&x| {
                self.item(x)
                    .is_some_and(|i| i.template.item_type == Some(3))
            })
            .unwrap_or(0)
    }

    /// One unit of the actor's consumed weapon (the worn right-weapon item) is used up: its amount
    /// falls by 1; at 0 a DESTROYABLE item is deleted (taken off first, so the actor's weapon is its default one
    /// again), any other keeps amount 0 and gets DISABLED (the rule of §5 for a used item). False without such an
    /// item.
    pub fn use_up_weapon_unit(&self, actor: Guid) -> bool {
        // `combat` §3.7: a temporary weapon restored by this attack frame loses the unit.
        if self.use_up_thrown(actor) {
            return true;
        }
        let Some(item) = self.worn_in(actor, Loc::RightWeapon) else {
            return false;
        };
        let Some(it) = self.item(item) else {
            return false;
        };
        let amount = it.amount - 1;
        self.set_amount(item, amount.max(0));
        if amount > 0 {
            return true;
        }
        if it.flags & flag::DESTROYABLE == 0 {
            self.set_flags(item, it.flags | flag::DISABLED);
            return true;
        }
        self.host.end_item_effects(actor, item);
        self.with(|s| {
            s.detach(item);
        });
        self.host.worn_changed(actor, item, Loc::RightWeapon, false);
        self.delete(item);
        true
    }

    /// A staking weapon was used: the stake leaves the attacker's inventory with its `remove` foley
    /// and is destroyed; the attacker takes up its default weapon again (a weapon override ends).
    pub fn stake_used(&self, actor: Guid) {
        if let Some(o) = self.with(|s| s.overrides.get(&actor).copied()) {
            self.host.item_foley(o.weapon, Foley::Remove, actor);
            self.cancel_weapon_override(actor);
            self.delete(o.weapon);
            return;
        }
        let Some(item) = self.worn_in(actor, Loc::RightWeapon) else {
            return;
        };
        if self.take_out(item).is_some() {
            self.delete(item);
        }
    }

    /// The ammunition stack a reload uses: among the owner's inventory items of item
    /// type 9 whose ammunition type (template id 24) is `ammo_type` and that do not lie in the stash grid, the one
    /// with the smallest amount; among equal amounts the first in the inventory list. Its id and amount.
    pub fn ammo_stack(&self, owner: Guid, ammo_type: i32) -> Option<(Guid, i32)> {
        self.with(|s| {
            let inv = s.invs.get(&owner)?;
            let mut best: Option<(Guid, i32)> = None;
            for &id in &inv.list {
                let Some(it) = s.items.get(&id) else { continue };
                if it.template.item_type != Some(9) || it.template.ammo_type != Some(ammo_type) {
                    continue;
                }
                if matches!(
                    it.place,
                    Place::Grid {
                        loc: Loc::Vault,
                        ..
                    }
                ) {
                    continue;
                }
                if best.is_none_or(|(_, n)| it.amount < n) {
                    best = Some((id, it.amount));
                }
            }
            best
        })
    }

    /// An ammunition stack used whole by a reload: it leaves its owner's inventory and is
    /// destroyed (the caller plays its `use` foley first).
    pub fn ammo_used(&self, stack: Guid) {
        if self.take_out(stack).is_some() {
            self.delete(stack);
        }
    }

    // ---- containers taking damage

    /// Damage to a container (§7: a breakable container, template id 116 health > 0, breaks open when its health
    /// falls to 0 or less, as an activation does). The health starts at the template's and is kept per container.
    /// Whether it broke now.
    pub fn container_damage(&self, container: Guid, amount: f32) -> bool {
        if self.with(|s| s.broken.contains(&container)) {
            return false;
        }
        let Some(template) = self
            .host
            .thing_template(container)
            .and_then(|n| self.data.item_template(&n))
        else {
            return false;
        };
        if template.health <= 0 {
            return false;
        }
        let left = self.with(|s| {
            let h = s
                .container_health
                .entry(container)
                .or_insert(template.health as f32);
            *h -= amount;
            *h
        });
        if left > 0.0 {
            return false;
        }
        self.break_open(container, 0)
    }

    /// Whether the container was broken open.
    pub fn is_broken(&self, container: Guid) -> bool {
        self.with(|s| s.broken.contains(&container))
    }

    /// Whether the container is breakable by damage and not broken yet: an
    /// attackable container of the world rollover.
    pub fn container_attackable(&self, container: Guid) -> bool {
        !self.is_broken(container)
            && self
                .host
                .thing_template(container)
                .and_then(|n| self.data.item_template(&n))
                .is_some_and(|t| t.health > 0)
    }

    // ---- dropping money

    /// The gold button's input box answered with `amount`: a money item of that amount is created next to the actor
    /// by the drop placement (rev 10 §7, [`WorldPlace::Near`]) and the amount subtracted. The new item, `None` when nothing was dropped.
    pub fn drop_money(&self, actor: Guid, amount: i32) -> Option<Guid> {
        let money = self.money();
        if amount <= 0 || amount > money {
            return None;
        }
        if self.host.net_drop_money(amount as u32) {
            self.with(|s| s.money -= amount);
            return None;
        }
        let template = self.data.item_template(&self.money_template())?;
        let mut rolled = Rolled::plain(template);
        rolled.amount = amount;
        let id = self.create(&rolled, 0)?;
        if !self.host.put_in_world(id, actor, WorldPlace::Near) {
            self.delete(id);
            return None;
        }
        self.with(|s| s.money -= amount);
        self.host.item_foley(id, Foley::Drop, id);
        Some(id)
    }

    /// The money item's template: with a configured list of n money-drop templates, one draw u picks
    /// entry ⌊u × n⌋; with none (single play) no draw and the setting's template (`GoldBag`).
    fn money_template(&self) -> Vec<u8> {
        let list = self.host.money_templates();
        if list.is_empty() {
            return self.host.money_template();
        }
        let u = self.host.money_template_draw().unwrap_or(0.0);
        let k = ((u * list.len() as f64) as usize).min(list.len() - 1);
        list[k].clone()
    }

    /// The console's `dropcash`: a money item of `amount` (as given: 0 or negative
    /// included, nothing is checked) placed next to the actor by the drop placement as a dropped money item is,
    /// without taking the amount from the money. The new item, `None` when nothing was made (no money template, no
    /// place).
    pub fn create_money_near(&self, actor: Guid, amount: i32) -> Option<Guid> {
        let template = self.data.item_template(&self.money_template())?;
        let mut rolled = Rolled::plain(template);
        rolled.amount = amount;
        let id = self.create(&rolled, 0)?;
        if !self.host.put_in_world(id, actor, WorldPlace::Near) {
            self.delete(id);
            return None;
        }
        self.host.item_foley(id, Foley::Drop, id);
        Some(id)
    }

    /// The console's `pack`: the actor's pack is repacked.
    pub fn repack_pack(&self, owner: Guid) {
        self.with(|s| s.repack(owner));
    }

    // ---- containers

    /// Break a container open: an activation in reach or damage to 0. False when it was broken before.
    pub fn break_open(&self, container: Guid, opener: Guid) -> bool {
        if !self.with(|s| s.broken.insert(container)) {
            return false;
        }
        let template = self
            .host
            .thing_template(container)
            .and_then(|n| self.data.item_template(&n))
            .unwrap_or_default();
        self.drop_next_to(&template, container);
        self.host.thing_foley(container, Foley::Activate);
        if template.destroy.is_empty() {
            self.host.container_break_animation(container);
        } else {
            self.host.remove_thing(container);
        }
        self.host.container_killed(container, opener);
        true
    }

    /// What a giver drops: its template's fixed drop template (id 115) when it names a template,
    /// whatever its category (`items` rev 16 §8.3, `combat` rev 12 §12: no item filter; a name that
    /// names no template counts as none), else one roll of its treasure class (id 92, no force; nothing for 0).
    fn drop_of(&self, giver: &ItemTemplate) -> Option<Rolled> {
        if let Some(t) = (!giver.contents.is_empty())
            .then(|| self.data.item_template(&giver.contents))
            .flatten()
        {
            Some(Rolled::plain(t))
        } else if giver.treasure_class > 0 {
            self.roll(giver.treasure_class, false)
        } else {
            None
        }
    }

    /// Make a giver's drop ([`Self::drop_of`]) and place it next to `at` by the drop placement of §7; when placed its
    /// `drop` foley sounds, a placement that fails deletes it. A thing of an item category is registered as an item;
    /// a drop of another category (the shipped `container_barrel2` → `rat_small_wander`) is made as a plain thing of
    /// its template. The new thing, `None` when nothing dropped.
    fn drop_next_to(&self, giver: &ItemTemplate, at: Guid) -> Option<Guid> {
        let r = self.drop_of(giver)?;
        let id = if r.template.is_item() {
            self.create(&r, 0)?
        } else {
            self.host.spawn_item(&r.template.name)?
        };
        if self.host.put_in_world(id, at, WorldPlace::Near) {
            self.host.item_foley(id, Foley::Drop, id);
            Some(id)
        } else {
            self.delete(id);
            None
        }
    }

    /// A killed actor's drop: its drop template (id 115) of any category, else a
    /// roll of its treasure class (id 92, no force), placed next to the actor by the drop placement of §7 with its
    /// `drop` foley (rev 16; M7 question Q69 answered); a placement that fails deletes it. The new thing, `None` when
    /// nothing dropped.
    pub fn actor_drop(&self, actor: Guid) -> Option<Guid> {
        let template = self
            .host
            .thing_template(actor)
            .and_then(|n| self.data.item_template(&n))?;
        self.drop_next_to(&template, actor)
    }

    // ---- treasure

    /// `CodexThing.SpawnTreasure` (natives_thing §4.2): roll and place at the receiver; the item's id or 0.
    pub fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid {
        if !(0..=255).contains(&class) || !self.host.thing_exists(at) {
            return 0;
        }
        let Some(r) = self.roll(class, force) else {
            return 0;
        };
        let Some(id) = self.create(&r, 0) else {
            return 0;
        };
        if self.host.put_in_world(id, at, WorldPlace::At) {
            id
        } else {
            self.delete(id);
            0
        }
    }

    /// `CodexWorld.CreateTreasure`: roll one item and keep it outside every world; its id or 0.
    pub fn create_treasure(&self, class: i32, force: bool) -> Guid {
        if !(0..=255).contains(&class) {
            return 0;
        }
        self.roll(class, force)
            .and_then(|r| self.create(&r, 0))
            .unwrap_or(0)
    }

    // ---- weapon override (natives_actor §9.3)

    /// `OverrideActorWeapon`.
    pub fn override_weapon(
        &self,
        actor: Guid,
        template: &str,
        armour_off: bool,
        fist_meshes: bool,
    ) -> bool {
        let Some(t) = self.data.item_template(template.as_bytes()) else {
            return false;
        };
        let Some(id) = self.host.spawn_item(&t.name) else {
            return false;
        };
        if t.thing_type != Some(super::data::thing_type::WEAPON) {
            self.host.delete_thing(id);
            return false;
        }
        self.register_item(id, t);
        if self.with(|s| s.overrides.contains_key(&actor)) {
            return true;
        }
        self.with(|s| {
            s.overrides.insert(
                actor,
                Override {
                    weapon: id,
                    armour_off,
                    fist_meshes,
                },
            )
        });
        self.host
            .weapon_override(actor, Some(id), armour_off, fist_meshes);
        true
    }

    /// `CancelOverrideActorWeapon`.
    pub fn cancel_weapon_override(&self, actor: Guid) {
        if let Some(o) = self.with(|s| s.overrides.remove(&actor)) {
            self.host
                .weapon_override(actor, None, o.armour_off, o.fist_meshes);
        }
    }

    // ---- the dump (neutral_dump §5.3, §5.5)

    /// The actor's `inv` entries (unsorted: the engine sorts with its thing keys).
    pub fn inv_entries(&self, actor: Guid) -> Vec<InvEntry> {
        self.with(|s| {
            let Some(inv) = s.invs.get(&actor) else {
                return Vec::new();
            };
            inv.list
                .iter()
                .filter_map(|id| s.items.get(id))
                .map(|i| {
                    let (loc, cell) = match i.place {
                        Place::Grid { loc, cell, .. } => (Some(loc), Some(cell)),
                        Place::Worn { slot, .. } => (Some(slot), None),
                        _ => (None, None),
                    };
                    InvEntry {
                        item: i.id,
                        tmpl: String::from_utf8_lossy(&i.template.name).into_owned(),
                        count: i.amount,
                        loc,
                        cell,
                        iflags: super::data::dump_flag_names(i.flags),
                    }
                })
                .collect()
        })
    }
}

/// Replace `%D` in a message text by the amount.
fn replace_d(text: &[u8], amount: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%' && text.get(i + 1) == Some(&b'D') {
            out.extend_from_slice(amount.to_string().as_bytes());
            i += 2;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}
