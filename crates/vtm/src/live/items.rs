//! Items in the live engine (m6-int-scn2): the item system of `vtm_game::rpg::items` over the
//! live state through [`ItemPort`], its `ItemHost`.
//!
//! An item taken into an inventory or a hand is no longer a thing of the world (items §3.4, the dump lists it only
//! in its owner's `inv`): the engine keeps its thing record but marks it gone from the world and **held**; putting it
//! into the world again ([`ItemHost::put_in_world`]) brings the same record back at its new place.
//!
//! Borrow discipline as in [`super`]: no borrow of the live state is held while the item system runs, and the port
//! takes and releases its own borrows.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Weak;

use vtm_formats::ent::effects::{Effect, Effects};
use vtm_formats::ent::stores::Store;
use vtm_formats::ent::treasure::Treasure;
use vtm_game::rpg::items::data::{ItemData, ItemEffect, ItemTemplate, Loc};
use vtm_game::rpg::items::host::{Foley, ItemHost, Reach, WorldPlace};
use vtm_game::rpg::items::world::ItemWorld;
use vtm_game::rpg::items::{InvEntry, ShopRecord};
use vtm_game::world::orient;
use vtm_script::bridge::{Guid, InstanceId};

use super::{Handle, Live};

/// The reach of a pick-up or an activation beyond the two things' shapes.
const REACH: f32 = 75.0;

/// The tables the items read: the install's templates (through the live state) and copies of the treasure and
/// effect tables.
pub struct ItemTables {
    live: Weak<Live>,
    treasure: Treasure,
    effects: Effects,
}

impl ItemData for ItemTables {
    fn item_template(&self, name: &[u8]) -> Option<ItemTemplate> {
        let live = self.live.upgrade()?;
        let st = live.st.borrow();
        let i = st.install.as_ref()?;
        ItemData::item_template(&i.tables, name)
    }

    fn treasure(&self) -> &Treasure {
        &self.treasure
    }

    fn effect(&self, name: &[u8]) -> Option<&Effect> {
        self.effects.get(name)
    }
}

/// The engine side of the item system.
pub struct ItemPort {
    live: Weak<Live>,
    /// Item things held in an inventory or a hand (gone from the world, record kept).
    pub held: RefCell<HashSet<Guid>>,
    /// The effects a worn item started, by (wearer, item).
    worn_effects: RefCell<HashMap<(Guid, Guid), Vec<i32>>>,
    /// Pick-ups and activations whose approach runs: (actor, target, activation).
    pub(crate) pending: RefCell<Vec<(Guid, Guid, bool)>>,
    /// The money was taken from the starting character's file.
    pub money_set: RefCell<bool>,
    /// A saved inventory is being restored: a worn weapon is wielded without a new blade trail (O `m5/quest_chronicle`:
    /// after the load of t 598 the worn broadsword has no `weapon_trail` thing; `load` §6.1 leaves the moment D).
    pub restoring: std::cell::Cell<bool>,
    /// The new game's starting character is being given its items while it is in no location (`load` rev 10
    /// §4.6 "Where the trail is"): a blade trail made now joins the start location only at its first tick point, so
    /// the dump producer finds it later.
    pub starting: std::cell::Cell<bool>,
}

/// How a weapon becomes an actor's current weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wielding {
    /// Worn, or taken off and worn again, outside a restore.
    Change,
    /// While a saved game is restored: the party's worn items from the main file, the
    /// actors of a location rebuilt from its world file (a save-game load, or the entry of a non-resident location
    /// visited before; `game::saveload` builds those without their default weapons' trails).
    Restore,
}

/// Whether a weapon made current this way makes its blade trail (`load` rev 10 §6.1 "No trail for a restored
/// weapon"): only a change outside a restore does; trails are never saved, so a restored wielder has none until its
/// weapon changes again.
pub(crate) fn makes_trail(w: Wielding) -> bool {
    w == Wielding::Change
}

/// The item system of the live engine.
pub type Items = ItemWorld<ItemTables, ItemPort>;

/// Makes the item system for an opened install.
pub fn items(live: Weak<Live>, install: &vtm_game::world::Install) -> Items {
    let tables = ItemTables {
        live: live.clone(),
        treasure: install.tables.treasure.clone(),
        effects: install.tables.effects.clone(),
    };
    let port = ItemPort {
        live,
        held: RefCell::default(),
        worn_effects: RefCell::default(),
        pending: RefCell::default(),
        money_set: RefCell::new(false),
        restoring: std::cell::Cell::new(false),
        starting: std::cell::Cell::new(false),
    };
    ItemWorld::new(tables, port)
}

/// The dump's `loc` of an inventory location.
pub fn inv_loc(l: Loc) -> vtm_trace::dump::InvLoc {
    use vtm_trace::dump::InvLoc as I;
    match l {
        Loc::Pack => I::InvInventory,
        Loc::Belt => I::SbQuickUse,
        Loc::Vault => I::VaultGrid,
        Loc::Head => I::InvHead,
        Loc::Neck => I::InvNeck,
        Loc::Body => I::InvBody,
        Loc::RightWeapon => I::InvRightWeapon,
        Loc::LeftWeapon => I::InvLeftWeapon,
        Loc::RightArm => I::InvRightArm,
        Loc::LeftArm => I::InvLeftArm,
        Loc::RightHand => I::InvRightHand,
        Loc::LeftHand => I::InvLeftHand,
    }
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl ItemPort {
    fn h(&self) -> Option<Handle> {
        self.live.upgrade().map(Handle)
    }

    fn is_held(&self, g: Guid) -> bool {
        self.held.borrow().contains(&g)
    }
}

impl Handle {
    /// Runs `f` on a thing record by guid whether or not it is in the world (a held item); `None` for an unknown id.
    pub fn on_record<T>(
        &self,
        g: Guid,
        f: impl FnOnce(&mut crate::game::Running, usize, &vtm_game::world::Install) -> T,
    ) -> Option<T> {
        self.run(|r, i| r.by_guid.get(&g).copied().map(|ti| f(r, ti, i)))
            .flatten()
    }

    /// Whether the id names an item held in an inventory or a hand (a thing that exists, though not in the world).
    pub fn is_held_item(&self, g: Guid) -> bool {
        self.rpg().is_some_and(|rpg| rpg.items.host.is_held(g))
    }

    /// Runs `f` on the record of a held item (`None` for any other id): the natives and the streams see a held item
    /// as an existing thing.
    pub fn on_held<T>(
        &self,
        g: Guid,
        f: impl FnOnce(&mut crate::game::Running, usize, &vtm_game::world::Install) -> T,
    ) -> Option<T> {
        if !self.is_held_item(g) {
            return None;
        }
        self.on_record(g, f)
    }

    /// A note item used: its episode-text entry (template id 30) in the reading screen of
    /// `ExecuteText` (natives_codex §9.1, `live::story`), shown to the user; no script instance owns it. The note keeps
    /// its amount either way. Whether it opened.
    pub fn show_note(&self, reader: Guid, note: &[u8]) -> bool {
        self.open_reading(None, reader, note)
    }

    /// `Remove` of a thing (natives_thing §4.3): its destroy template (id 117), if it has one, is created at its
    /// position, once (a thing already marked removed makes nothing). The created thing's template timer (id 83, "the
    /// thing expires this many ms after it is created", natives_thing §4.3, combat §6.1) sets its expiry time.
    pub fn make_destroy_template(&self, g: Guid) {
        let destroy = self
            .on(g, |r, ti, i| {
                let t = &r.world.things[ti];
                if t.flags & i.codex.flag("REMOVE") != 0 {
                    return None;
                }
                let name = t.modifier(117).map(|m| m.name().to_vec())?;
                let container = i.codex.type_value("CONTAINER") == Some(t.thing_type);
                (!name.is_empty()).then_some((name, t.position, t.rotation, t.sector, container))
            })
            .flatten();
        let Some((name, pos, rot, sector, container)) = destroy else {
            return;
        };
        let made = self.create_thing(&String::from_utf8_lossy(&name), pos, rot, sector);
        if made == 0 {
            return;
        }
        // `items` §7 rev 6: the debris of a container (a made thing with a model) expires 10,000 ms after the
        // removal, whatever its template's timer, and its animation slows to a stop over 9,000 ms.
        let now = self.st().game_ms;
        let debris = container
            && self
                .on(made, |r, ti, _| {
                    r.world.things[ti]
                        .modifier(4)
                        .is_some_and(|m| !m.name().is_empty())
                        .then(|| r.debris_ramps.insert(ti, now))
                        .is_some()
                })
                .unwrap_or(false);
        if debris {
            // The debris expires by `expire_debris` (its ramp start + 10,000 ms), not by the template timer that its
            // creation set.
            self.st().sys.thing.ext.entry(made).or_default().expire_ms = 0;
        }
    }

    /// Takes a thing out of the world, keeping its record (an item going into an inventory or a hand).
    fn hide_thing(&self, g: Guid) {
        self.on(g, |r, ti, _| {
            r.gone[ti] = true;
            let m = &mut r.sim.things[ti];
            m.sector = None;
            m.disable_collide = true;
        });
    }

    /// Brings a held thing's record back into the world at a place.
    fn show_thing(&self, g: Guid, pos: [f32; 3], rot: orient::Matrix, sector: Option<usize>) {
        self.on_record(g, |r, ti, i| {
            r.gone[ti] = false;
            let t = &mut r.world.things[ti];
            t.position = pos;
            t.rotation = rot;
            t.euler = None;
            t.sector = sector;
            let collide_off = t.flags & i.codex.flag("DISABLECOLLIDE") != 0;
            let m = &mut r.sim.things[ti];
            m.pos = pos.map(f64::from);
            m.sector = sector.map(|s| s as u32);
            m.disable_collide = collide_off;
        });
    }

    /// Registers the item things of the running location that the item system does not know yet (a location start).
    pub fn register_items(&self) {
        let Some(rpg) = self.rpg() else { return };
        let list: Vec<Guid> = self
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti])
                    .map(|ti| r.guid(ti))
                    .collect()
            })
            .unwrap_or_default();
        for g in list {
            self.register_item(&rpg, g);
        }
        // The starting character's money, once per game.
        if !*rpg.items.host.money_set.borrow() {
            let gold = self.run(|r, _| r.world.gold).unwrap_or(0);
            rpg.items
                .set_money(gold.clamp(0, i64::from(i32::MAX)) as i32);
            *rpg.items.host.money_set.borrow_mut() = true;
        }
    }

    /// Registers one thing with the item system when it is an item, weapon or armour (flags and amount as loaded).
    pub fn register_item(&self, rpg: &super::rpg::Rpg, g: Guid) {
        if rpg.items.is_item(g) {
            return;
        }
        let Some((tmpl, flags, amount, item)) = self.on(g, |r, ti, i| {
            let t = &r.world.things[ti];
            let item = ["ITEM", "WEAPON", "ARMOR"]
                .iter()
                .any(|n| i.codex.type_value(n) == Some(t.thing_type));
            (t.tmpl.clone(), t.item_flags, t.count, item)
        }) else {
            return;
        };
        if !item {
            return;
        }
        let Some(template) = rpg.items.data.item_template(tmpl.as_bytes()) else {
            return;
        };
        let effects = template.effects.clone();
        rpg.items.register_with(g, template, flags, amount, effects);
    }

    /// A thing was deleted from the world: the item system forgets it (a held item stays known).
    pub fn item_thing_deleted(&self, g: Guid) {
        if let Some(rpg) = self.rpg()
            && !rpg.items.host.is_held(g)
        {
            rpg.items.forget(g);
        }
    }

    /// The pick-ups and activations whose approach has ended: taken or opened once the actor stands within reach.
    pub fn update_items(&self) {
        // The orders of the player's clicks under way.
        self.update_click_actions();
        let Some(rpg) = self.rpg() else { return };
        let pending = rpg.items.host.pending.borrow().clone();
        if pending.is_empty() {
            return;
        }
        let mut keep = Vec::new();
        for (a, target, activate) in pending {
            if !self.thing_alive(a) || !self.thing_alive(target) {
                // A network game's host: an approach in another live location goes on in that location's update.
                if self.net_elsewhere(a) {
                    keep.push((a, target, activate));
                }
                continue;
            }
            if vtm_game::rpg::combat::world::CombatWorld::is_moving(self, a) {
                if self.within_reach(a, target) {
                    vtm_game::services::thing::Movement::stop_move(self, a);
                } else {
                    keep.push((a, target, activate));
                    continue;
                }
            }
            if self.within_reach(a, target) {
                if activate {
                    self.activate_in_reach(a, target);
                } else {
                    rpg.items.take(a, target);
                }
            }
        }
        *rpg.items.host.pending.borrow_mut() = keep;
    }

    fn thing_alive(&self, g: Guid) -> bool {
        self.on(g, |_, _, _| ()).is_some()
    }

    /// Whether `target` is within reach of `a` (75 units beyond the two shapes).
    fn within_reach(&self, a: Guid, target: Guid) -> bool {
        let shape = |g| {
            self.on(g, |r, ti, _| r.sim.things[ti].path_radius() as f32)
                .unwrap_or(0.0)
        };
        let (Some(pa), Some(pt)) = (
            self.on(a, |r, ti, _| r.world.things[ti].position),
            self.on(target, |r, ti, _| r.world.things[ti].position),
        ) else {
            return false;
        };
        dist2(pa, pt) <= REACH + shape(a) + shape(target)
    }

    /// Starts an approach of `a` to `target` for a pick-up or an activation.
    fn approach_for(&self, a: Guid, target: Guid, activate: bool) -> bool {
        // natives_actor §9.1: the same action on the same target does not start again.
        if self.rpg().is_some_and(|r| {
            r.items
                .host
                .pending
                .borrow()
                .contains(&(a, target, activate))
        }) {
            return false;
        }
        let Some(p) = self.on(target, |r, ti, _| r.world.things[ti].position) else {
            return false;
        };
        // §9.1: the approach walks (target within 300 units) or runs (farther): the actor's walk or run speed (a speed
        // of 0 would mean the 150 of `SendActorToPos`).
        let Some(speed) = self.on(a, |r, ti, _| {
            let m = &r.sim.things[ti];
            let far = dist2(r.world.things[ti].position, p) > 300.0;
            (if far { m.run_speed } else { m.walk_speed }) as f32
        }) else {
            return false;
        };
        // `movement` rev 26 / 28 §6.1, §9.2: the approach walks to the target's stored standing
        // polygon (looked up only for a target without one), the destination its place on that polygon's plane.
        let Some((point, goal)) = self.approach_goal(a, target) else {
            return false;
        };
        if !self.approach_send(a, point, goal, f64::from(speed)) {
            return false;
        }
        if let Some(rpg) = self.rpg() {
            let mut pend = rpg.items.host.pending.borrow_mut();
            pend.retain(|&(x, _, _)| x != a);
            pend.push((a, target, activate));
        }
        // §9.1: the target of a started approach gets `THING_FLAG_TARGETTED`.
        self.on(target, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("TARGETTED");
        });
        true
    }

    /// `ActorActionActivate` (natives_actor §9.3, items §7): once the actor is within reach a container is broken
    /// open and any other thing gets its `clicked` callback; an item in an inventory is not used (the action starts).
    pub fn native_activate(&self, a: Guid, target: Guid, flags: i32) -> bool {
        let Some(rpg) = self.rpg() else { return false };
        if rpg.items.host.is_held(target) {
            return true;
        }
        if !self.thing_alive(target) {
            return false;
        }
        use vtm_game::rpg::disciplines::world::Flag;
        if self.rpg_flag(a, Flag::Dead)
            || self.rpg_flag(a, Flag::Restrained)
            || self.rpg_flag(a, Flag::Ethereal)
        {
            return false;
        }
        // §9.3 rev 10: the player's use order (reach 75, tests every 250 ms, the walk to the approach point);
        // then a container is broken open and any other thing's script gets `clicked`.
        self.native_use(a, target, flags)
    }

    /// The activation in reach: a container is broken open, any other thing's script gets
    /// `clicked(thing, actor)`.
    pub(crate) fn activate_in_reach(&self, a: Guid, target: Guid) {
        let Some(rpg) = self.rpg() else { return };
        let container = self
            .on(target, |r, ti, i| {
                i.codex.type_value("CONTAINER") == Some(r.world.things[ti].thing_type)
            })
            .unwrap_or(false);
        if container {
            rpg.items.break_open(target, a);
        } else {
            self.deliver_now(&vtm_script::events::Event::clicked(target, a));
        }
    }

    /// The dump's `inv` of an actor, sorted by `loc`, `tmpl`, `cell`, `count`, `key`.
    pub fn dump_inv(&self, a: Guid) -> Vec<vtm_trace::dump::InvEntry> {
        let Some(rpg) = self.rpg() else {
            return Vec::new();
        };
        let entries: Vec<InvEntry> = rpg.items.inv_entries(a);
        let mut v: Vec<vtm_trace::dump::InvEntry> = entries
            .into_iter()
            .filter_map(|e| {
                let key = self.on_record(e.item, |r, ti, _| r.world.things[ti].key.text())?;
                Some(vtm_trace::dump::InvEntry {
                    key: vtm_trace::dump::ThingKey(key),
                    tmpl: e.tmpl.to_ascii_lowercase(),
                    count: e.count.max(0) as u64,
                    loc: inv_loc(e.loc?),
                    cell: e.cell.map(|(c, r)| [u32::from(c), u32::from(r)]),
                    iflags: e.iflags,
                })
            })
            .collect();
        v.sort_by(|x, y| {
            (x.loc.as_str(), &x.tmpl, x.cell, x.count, &x.key.0).cmp(&(
                y.loc.as_str(),
                &y.tmpl,
                y.cell,
                y.count,
                &y.key.0,
            ))
        });
        v
    }

    /// The item system's flags and amount of a registered item (the dump's `iflags` and `count`).
    pub fn dump_item_state(&self, g: Guid) -> Option<(u32, i32)> {
        let item = self.rpg()?.items.item(g)?;
        Some((item.flags, item.amount))
    }

    /// The party's money. On a network game's client it is the party money that the host's states give;
    /// the item
    /// system there holds the own player's own money, which the client pays with.
    pub fn money(&self) -> Option<i32> {
        let rpg = self.rpg()?;
        if self.net_client()
            && let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(l) = ui.net.try_borrow()
        {
            return Some(l.party_money.min(i32::MAX as u32) as i32);
        }
        Some(rpg.items.money())
    }

    /// The dump's `shop` records.
    pub fn dump_shops(&self) -> Vec<vtm_trace::dump::Shop> {
        let Some(rpg) = self.rpg() else {
            return Vec::new();
        };
        let key = |g: Guid| {
            self.on_record(g, |r, ti, _| r.world.things[ti].key.text())
                .map(vtm_trace::dump::ThingKey)
        };
        rpg.items
            .shop_records()
            .into_iter()
            .map(|s: ShopRecord| {
                let mut shop = vtm_trace::dump::Shop {
                    cp: String::new(),
                    store: s.store,
                    owner: key(s.owner),
                    customer: s.customer.and_then(key),
                    buy: f64::from(s.buy),
                    sell: f64::from(s.sell),
                    stock: s
                        .stock
                        .into_iter()
                        .map(|e| vtm_trace::dump::StockEntry {
                            tmpl: e.tmpl,
                            treasure: e.treasure,
                            count: u64::from(e.count),
                            price: (),
                        })
                        .collect(),
                };
                shop.canonicalise();
                shop
            })
            .collect()
    }

    /// The wielded weapon again (a weapon override or a temporary weapon ends): the template of a worn right-weapon
    /// item, `None` (the default weapon) without one.
    pub(crate) fn worn_weapon_template(&self, actor: Guid) -> Option<String> {
        let worn = self.worn_weapon_item(actor);
        if worn == 0 {
            return None;
        }
        self.on_record(worn, |r, ti, _| r.world.things[ti].tmpl.clone())
    }

    /// The id of the actor's worn right-weapon item, 0 without one (the default weapon): the "current weapon" a network
    /// game's attack request and swing carry.
    pub(crate) fn worn_weapon_item(&self, actor: Guid) -> Guid {
        let Some(rpg) = self.rpg() else { return 0 };
        rpg.items
            .inventory(actor)
            .into_iter()
            .find(|&x| {
                rpg.items.item(x).is_some_and(|i| {
                    i.place
                        == vtm_game::rpg::items::Place::Worn {
                            owner: actor,
                            slot: Loc::RightWeapon,
                        }
                })
            })
            .unwrap_or(0)
    }

    /// The template a worn right-weapon item gives its wearer's combat (`None`: the default weapon).
    pub(crate) fn set_wielded(&self, actor: Guid, template: Option<String>) {
        let changed = self
            .on(actor, |r, ti, _| {
                let t = &mut r.world.things[ti];
                let new = template.or_else(|| {
                    t.default_weapon
                        .as_ref()
                        .map(|w| String::from_utf8_lossy(w).to_ascii_lowercase())
                });
                let changed = t.wielded != new;
                t.wielded = new;
                changed
            })
            .unwrap_or(false);
        if !changed {
            return;
        }
        // `natives actor` §10: a hidden weapon model belongs to its part model; the new weapon's is shown.
        // `combat` §3.4 rev 19: the new model is made with every part shown, the arrow mesh included.
        self.ext(actor, |e| {
            e.parts.weapon_hidden = false;
            e.parts.arrow_hidden = false;
        });
        if let Some(rpg) = self.rpg() {
            rpg.combat
                .combat
                .forget_weapon(super::combat::weapon_id(actor));
        }
        self.weapon_trail(actor);
        // The standard motion follows the wielded weapon.
        let mut st = self.st();
        let st = &mut *st;
        if let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
            && let Some(ti) = run.index_of(actor)
            && let Some(mut rng) = st.rand.clone()
        {
            crate::game::request_standard(install, run, ti, clips, &mut rng);
        }
    }

    /// The blade trail of the wielded weapon: the old weapon's trail thing is removed; a weapon with
    /// the trail flag and a trail template that emits gets a new trail thing when the wielder's motion set has the
    /// `Weapon` attachment point.
    pub(crate) fn weapon_trail(&self, actor: Guid) {
        use vtm_game::world::modifiers::{collect_template, find, id};
        let old: Vec<Guid> = self
            .run(|r, _| {
                let Some(wi) = r.index_of(actor) else {
                    return Vec::new();
                };
                let mut gone = Vec::new();
                r.trails_mut().retain(|&(t, w)| {
                    if w == wi {
                        gone.push(t);
                        false
                    } else {
                        true
                    }
                });
                gone.into_iter().map(|t| r.guid(t)).collect()
            })
            .unwrap_or_default();
        for g in old {
            self.remove_thing(g);
        }
        let restoring = self.rpg().is_some_and(|r| r.items.host.restoring.get());
        if !makes_trail(if restoring {
            Wielding::Restore
        } else {
            Wielding::Change
        }) {
            return;
        }
        let trail = self
            .on(actor, |r, ti, i| {
                let t = &r.world.things[ti];
                let w = t.wielded.clone()?;
                let mods = collect_template(w.as_bytes(), &i.tables.templates).ok()?;
                let flags = find(&mods, id::WEAPON_FLAGS).map_or(0, |m| m.word());
                if flags & vtm_game::world::load::WEAPON_FLAG_TRAIL == 0 {
                    return None;
                }
                let name = find(&mods, id::TRAIL_TEMPLATE)
                    .map(|m| m.name().to_vec())
                    .filter(|n| !n.is_empty())?;
                let point = vtm_formats::nms::attach_id(b"Weapon").unwrap_or(0);
                let set = r.anims[ti].as_ref()?.set.clone()?;
                if set.attach_bone(point) < 0 {
                    return None;
                }
                let tmods = collect_template(&name, &i.tables.templates).ok()?;
                find(&tmods, id::PARTICLES)
                    .filter(|m| i.tables.particles.get(m.name()).is_some())?;
                Some((
                    String::from_utf8_lossy(&name).into_owned(),
                    t.position,
                    t.sector,
                ))
            })
            .flatten();
        let Some((name, pos, sector)) = trail else {
            return;
        };
        let g = self.create_thing(&name, pos, orient::IDENTITY, sector);
        self.run(|r, i| {
            if let (Some(t), Some(w)) = (r.index_of(g), r.index_of(actor)) {
                // `load` §6.1: a trail is not brought alive; its flags are its template's only (no
                // `THING_FLAG_FINALIZED`).
                r.world.things[t].flags &= !i.codex.flag("FINALIZED");
                r.trails_mut().push((t, w));
            }
        });
        if g != 0 && self.rpg().is_some_and(|r| r.items.host.starting.get()) {
            let mut st = self.st();
            let joins = st.t + 1;
            st.watch.add(g, joins);
        }
    }

    /// A UI sound event of `ui.nag` (`NEGATIVE`, `CHARACTERCHANGE`, …): one 2D voice of its first entry.
    pub fn ui_nag_sound(&self, event: &str) {
        let Some(ev) = vtm_formats::ent::foley::event_of(event.as_bytes()) else {
            return;
        };
        let Some(set) = self.foley_set(b"ui.nag") else {
            return;
        };
        let Some((name, volume)) = set
            .entries_of(ev)
            .next()
            .map(|e| (String::from_utf8_lossy(&e.sound).into_owned(), e.volume))
        else {
            return;
        };
        self.game_sound_2d(&name, volume);
    }

    /// Plays a foley event of a set at a thing in or out of the world (a held item plays where it was).
    fn foley_any(&self, set: &[u8], event: Foley, at: Guid) {
        let Some(ev) = vtm_formats::ent::foley::event_of(event.word().as_bytes()) else {
            return;
        };
        self.play_foley_record(set, i32::from(ev.index()), at);
    }
}

impl ItemHost for ItemPort {
    fn net_take_off(&self, actor: Guid, item: Guid, slot: vtm_game::rpg::items::Loc) -> bool {
        let Some(h) = self.h() else { return false };
        if !h.net_client() || h.0.net_from_host.get() {
            return false;
        }
        let mut b = (actor as u32).to_le_bytes().to_vec();
        b.extend_from_slice(&(item as u32).to_le_bytes());
        b.extend_from_slice(&crate::live::netrpg::place_bits(slot).to_le_bytes());
        h.0.ui
            .borrow()
            .net
            .borrow_mut()
            .out
            .push(crate::netplay::NetOut::Raw {
                msg: vtm_mpnet::packet::Msg::new(0x14, b),
                guaranteed: true,
            });
        true
    }

    fn net_drop_money(&self, amount: u32) -> bool {
        let Some(h) = self.h() else { return false };
        if !h.net_client() || h.0.net_from_host.get() {
            return false;
        }
        h.0.ui
            .borrow()
            .net
            .borrow_mut()
            .out
            .push(crate::netplay::NetOut::Raw {
                msg: vtm_mpnet::packet::Msg::new(0x1d, amount.to_le_bytes().to_vec()),
                guaranteed: true,
            });
        true
    }

    fn net_trade(&self, kind: u8, value: u32) -> bool {
        let Some(h) = self.h() else { return false };
        if !h.net_client() || h.0.net_from_host.get() {
            return false;
        }
        let ui = h.0.ui.borrow();
        let mut l = ui.net.borrow_mut();
        if l.remote_shop.is_none() {
            return false;
        }
        let mut body = vec![kind];
        if kind != 2 {
            body.extend_from_slice(&value.to_le_bytes());
        } else {
            l.remote_shop = None;
        }
        l.out.push(crate::netplay::NetOut::Raw {
            msg: vtm_mpnet::packet::Msg::new(0x43, body),
            guaranteed: true,
        });
        true
    }

    fn net_request_use(&self, actor: Guid, item: Guid) -> bool {
        let Some(h) = self.h() else { return false };
        if !h.net_client() || h.0.net_from_host.get() {
            return false;
        }
        h.0.ui
            .borrow()
            .net
            .borrow_mut()
            .out
            .push(crate::netplay::NetOut::Use {
                item: item as u32,
                amount: 1,
            });
        let _ = actor;
        true
    }

    /// `natives actor` §7.4: while the actor is shape-changed, inventory items cannot be taken out (the item
    /// world's guards of taking off, taking out, dropping and the weapon switch).
    fn shape_changed(&self, actor: Guid) -> bool {
        self.h().is_some_and(|h| h.shape_changed(actor))
    }

    fn spawn_item(&self, template: &[u8]) -> Option<Guid> {
        let h = self.h()?;
        let name = String::from_utf8_lossy(template).into_owned();
        let g = h.create_thing(&name, [0.0; 3], orient::IDENTITY, None);
        if g == 0 {
            return None;
        }
        h.hide_thing(g);
        self.held.borrow_mut().insert(g);
        Some(g)
    }

    fn put_in_world(&self, thing: Guid, at: Guid, place: WorldPlace) -> bool {
        let Some(h) = self.h() else { return false };
        let Some((pos, rot, sector)) = h.on(at, |r, ti, _| {
            let t = &r.world.things[ti];
            (t.position, t.rotation, t.sector)
        }) else {
            return false;
        };
        let (pos, rot, sector) = match place {
            // items rev 10 §7 "Drop placement": the `SpawnThingNear` rule, distance 0, no overlap test.
            WorldPlace::Near => h
                .run(|r, i| {
                    let ri = r.index_of(at)?;
                    let ti = *r.by_guid.get(&thing)?;
                    if r.world.things[ri].flags & i.codex.flag("NOSCATTER") != 0 {
                        return None;
                    }
                    super::thing::near_place(r, ri, ti, 0.0, false)
                })
                .flatten()
                .map_or((pos, rot, sector), |(p, rot)| {
                    (p.map(|v| v as f32), rot, sector)
                }),
            WorldPlace::At => (pos, rot, sector),
        };
        let sector = h
            .run(|r, _| vtm_game::world::sectors::containing_sector(&r.world.sectors, pos, sector))
            .flatten()
            .or(sector);
        if sector.is_none() {
            return false;
        }
        h.show_thing(thing, pos, rot, sector);
        self.held.borrow_mut().remove(&thing);
        true
    }

    fn take_from_world(&self, item: Guid) {
        let Some(h) = self.h() else { return };
        // `quests chronicle` rev 4 §5.3: a thing belongs to its scene until it is taken out of its
        // world; an item taken into an inventory no longer does, so a scene replacement leaves it (also when it is
        // dropped again).
        h.run(|r, _| {
            if let Some(&ti) = r.by_guid.get(&item)
                && r.world.things[ti].origin == vtm_game::world::Origin::LocationScene
            {
                r.world.things[ti].origin = vtm_game::world::Origin::Spawned;
            }
        });
        if self.held.borrow_mut().insert(item) {
            h.hide_thing(item);
        }
    }

    fn delete_thing(&self, thing: Guid) {
        let Some(h) = self.h() else { return };
        if self.held.borrow_mut().remove(&thing) {
            return;
        }
        // A world thing stays in the dump until the next update (natives_thing §4.3) with the item's last state.
        if let Some(item) = h.rpg().and_then(|r| r.items.item(thing)) {
            h.on(thing, |r, ti, _| {
                r.world.things[ti].item_flags = item.flags;
                r.world.things[ti].count = item.amount;
            });
        }
        h.remove_thing(thing);
    }

    fn destroy_thing(&self, thing: Guid) {
        self.delete_thing(thing);
    }

    fn remove_thing(&self, thing: Guid) {
        let Some(h) = self.h() else { return };
        // natives_thing §4.3: the destroy template's thing is created at the thing's position.
        h.make_destroy_template(thing);
        h.remove_thing(thing);
    }

    fn thing_exists(&self, thing: Guid) -> bool {
        self.h()
            .is_some_and(|h| h.thing_alive(thing) || self.is_held(thing))
    }

    fn thing_template(&self, thing: Guid) -> Option<Vec<u8>> {
        self.h()?.on_record(thing, |r, ti, _| {
            r.world.things[ti].tmpl.as_bytes().to_vec()
        })
    }

    fn loose_in_world_of(&self, item: Guid, actor: Guid) -> bool {
        let Some(h) = self.h() else { return false };
        !self.is_held(item) && h.thing_alive(item) && h.thing_alive(actor)
    }

    fn pickup_action(&self, actor: Guid, item: Guid, flags: i32) -> Reach {
        let Some(h) = self.h() else {
            return Reach::Fails;
        };
        if h.within_reach(actor, item) {
            return Reach::Now;
        }
        if flags & 8 != 0 || !h.approach_for(actor, item, false) {
            return Reach::Fails;
        }
        Reach::Approach
    }

    fn stat(&self, actor: Guid, s: i32) -> f32 {
        self.h().map_or(0.0, |h| {
            vtm_game::services::actor::ActorStats::stat(
                &h,
                actor,
                vtm_script::natives::actor::Layer::Current,
                s,
            )
        })
    }

    fn health(&self, actor: Guid) -> f32 {
        self.h().map_or(0.0, |h| {
            vtm_game::services::actor::ActorStats::health(&h, actor)
        })
    }

    fn actor_kind(&self, actor: Guid) -> i32 {
        self.h()
            .and_then(|h| h.on(actor, |r, ti, _| i32::from(r.world.things[ti].actor_kind)))
            .unwrap_or(2)
    }

    fn is_player_character(&self, actor: Guid) -> bool {
        self.h().is_some_and(|h| {
            h.on(actor, |r, ti, i| {
                i.codex.type_value("PLAYER") == Some(r.world.things[ti].thing_type)
            })
            .unwrap_or(false)
        })
    }

    fn controlled(&self) -> Guid {
        self.h()
            .map_or(0, |h| vtm_game::services::misc::Party::current_player(&h))
    }

    // `items` §4.3: the console's `noitemstatchecks` is the cheat mode in which the
    // restrictions are not checked.
    fn cheat_mode(&self) -> bool {
        self.h().is_some_and(|h| {
            h.0.console_settings
                .borrow()
                .switch(vtm_game::ui::console::Switch::NoItemStatChecks)
        })
    }

    fn is_dead(&self, actor: Guid) -> bool {
        self.h()
            .is_some_and(|h| h.rpg_flag(actor, vtm_game::rpg::disciplines::world::Flag::Dead))
    }

    fn busy(&self, actor: Guid) -> bool {
        self.h().is_some_and(|h| h.combat_busy(actor))
    }

    /// A weapon item whose current mode (mode 1: a weapon starts there, combat §2.2) is consumed (bit 0x20) is used
    /// from the hand.
    fn weapon_usable_in_hand(&self, item: Guid) -> bool {
        let Some(h) = self.h() else { return false };
        h.on_record(item, |r, ti, _| {
            let data =
                vtm_game::rpg::combat::data::WeaponData::from_mods(&r.world.things[ti].modifiers);
            data.modes[0].has(vtm_game::rpg::combat::data::weapon_flag::CONSUMED)
        })
        .unwrap_or(false)
    }

    fn item_foley(&self, item: Guid, event: Foley, at: Guid) {
        let Some(h) = self.h() else { return };
        let Some(set) = h
            .on_record(item, |r, ti, _| {
                r.world.things[ti]
                    .modifier(vtm_game::world::modifiers::id::FOLEY)
                    .map(|m| m.name().to_vec())
                    .filter(|n| !n.is_empty())
            })
            .flatten()
        else {
            return;
        };
        h.foley_any(&set, event, at);
    }

    fn thing_foley(&self, thing: Guid, event: Foley) {
        let Some(h) = self.h() else { return };
        let Some(set) = h.thing_foley_file(thing) else {
            return;
        };
        h.foley_any(&set, event, thing);
    }

    // `items` rev 19 §3.5: the money template's draw from a configured list (none in single play, so the
    // list of [`ItemHost::money_templates`] stays empty and this is never asked).
    fn money_template_draw(&self) -> Option<f64> {
        use vtm_game::anim::random::RandomSource;
        let mut rand = self.h()?.st().rand.clone()?;
        let _f = vtm_platform::draws::family(vtm_platform::draws::fam::COMBAT_DROP_TEMPLATE);
        Some(vtm_game::rpg::combat::types::unit(rand.next_rand()))
    }

    fn money_bark_draw(&self) -> Option<f64> {
        use vtm_game::anim::random::RandomSource;
        let mut rand = self.h()?.st().rand.clone()?;
        let _f = vtm_platform::draws::family(vtm_platform::draws::fam::ITEMS_MONEY_BARK);
        Some(vtm_game::rpg::combat::types::unit(rand.next_rand()))
    }

    fn actor_voice(&self, actor: Guid, event: &str) {
        let Some(h) = self.h() else { return };
        let Some(set) = h.thing_foley_file(actor) else {
            return;
        };
        if let Some(ev) = vtm_formats::ent::foley::event_of(event.as_bytes()) {
            h.play_foley_of(&set, i32::from(ev.index()), actor);
        }
    }

    fn can_bark(&self, actor: Guid) -> bool {
        self.h().is_some_and(|h| h.can_bark(actor))
    }

    fn ui_event(&self, event: &str) {
        if let Some(h) = self.h() {
            h.ui_nag_sound(event);
        }
    }

    fn negative(&self) {
        if let Some(h) = self.h() {
            h.ui_nag_sound("NEGATIVE");
            h.0.ui.borrow_mut().negative = true;
        }
    }

    fn log_message(&self, text: &[u8]) {
        // The status bar's message log (natives_codex §17.1). The item system's one line is the money pick-up
        // (`RPG_PICKEDUPCASHDA` / `…MD`), added with its own colour, yellow.
        if let Some(h) = self.h() {
            h.log_print(text, Some(0xFF_FF00));
        }
    }

    fn text(&self, key: &[u8]) -> Vec<u8> {
        self.h()
            .and_then(|h| h.string_table(key))
            .unwrap_or_else(|| key.to_vec())
    }

    fn inventory_pane_open(&self) -> bool {
        self.h()
            .is_some_and(|h| h.0.ui.borrow().open.iter().any(|p| p == "inventorypane"))
    }

    fn worn_changed(&self, actor: Guid, item: Guid, slot: Loc, worn: bool) {
        let Some(h) = self.h() else { return };
        // `animation` rev 10 §6.2: the worn shield, body armour and utility item are drawn.
        if matches!(slot, Loc::LeftWeapon | Loc::Body) {
            h.worn_part_changed(actor, item, worn);
        }
        if slot != Loc::RightWeapon {
            return;
        }
        let template = if worn {
            h.on_record(item, |r, ti, _| r.world.things[ti].tmpl.clone())
        } else {
            None
        };
        h.set_wielded(actor, template);
    }

    fn start_item_effects(&self, actor: Guid, item: Guid, effects: &[ItemEffect], used: bool) {
        let Some(h) = self.h() else { return };
        let Some(rpg) = h.rpg() else { return };
        let mut ids = Vec::new();
        for e in effects {
            let name = String::from_utf8_lossy(&e.name).into_owned();
            if name.is_empty() {
                continue;
            }
            let id = rpg
                .disc
                .start_effect(&h, actor, &name, e.magnitude(), e.duration_ms, actor);
            if id > 0 {
                ids.push(id);
            }
        }
        if !used {
            self.worn_effects.borrow_mut().insert((actor, item), ids);
        }
    }

    fn end_item_effects(&self, actor: Guid, item: Guid) {
        let Some(h) = self.h() else { return };
        let Some(rpg) = h.rpg() else { return };
        let ids = self
            .worn_effects
            .borrow_mut()
            .remove(&(actor, item))
            .unwrap_or_default();
        for id in ids {
            rpg.disc.end_effect(
                &h,
                actor,
                id,
                vtm_game::rpg::disciplines::world::EndReason::Removed,
            );
        }
    }

    fn wield_temporary(&self, actor: Guid, item: Option<Guid>) {
        let Some(h) = self.h() else { return };
        let template = match item {
            Some(w) => h.on_record(w, |r, ti, _| r.world.things[ti].tmpl.clone()),
            None => h.worn_weapon_template(actor),
        };
        h.set_wielded(actor, template);
    }

    // `items` §3.5 rev 9: the dropped item becomes a world thing at exactly the drop point with no rotation
    // (yaw, pitch and roll 0; not the character's facing), in the sector of the point found from the character's.
    fn put_at_point(&self, thing: Guid, near: Guid, point: [f32; 3]) -> bool {
        let Some(h) = self.h() else { return false };
        let rot = orient::IDENTITY;
        let Some(sector) = h.on(near, |r, ti, _| r.world.things[ti].sector) else {
            return false;
        };
        let Some(sector) = h
            .run(|r, _| {
                vtm_game::world::sectors::containing_sector(&r.world.sectors, point, sector)
            })
            .flatten()
        else {
            return false;
        };
        h.show_thing(thing, point, rot, Some(sector));
        self.held.borrow_mut().remove(&thing);
        true
    }

    fn weapon_override(
        &self,
        actor: Guid,
        weapon: Option<Guid>,
        armour_off: bool,
        fist_meshes: bool,
    ) {
        let _ = (armour_off, fist_meshes);
        let Some(h) = self.h() else { return };
        // `natives actor` §9.3: `THING_AF2_WEAPONOVERRIDE` is set while the override lasts.
        let bit = h.af2_value("WEAPONOVERRIDE");
        h.aext(actor, |e| {
            e.weapon_override = weapon.is_some();
            let w = e.flags2.unwrap_or(0);
            e.flags2 = Some(if weapon.is_some() { w | bit } else { w & !bit });
        });
        let template = match weapon {
            Some(w) => h.on_record(w, |r, ti, _| r.world.things[ti].tmpl.clone()),
            None => h.worn_weapon_template(actor),
        };
        h.set_wielded(actor, template);
    }

    // ---- the item scripts' callbacks (contract §9: thing+cap of the item; veto chains §6.3)

    fn may_pick_up(&self, actor: Guid, item: Guid) -> bool {
        self.h()
            .is_none_or(|h| h.deliver_veto(&vtm_script::events::Event::pickup(item, actor)))
    }

    fn may_use(&self, actor: Guid, item: Guid) -> bool {
        self.h()
            .is_none_or(|h| h.deliver_veto(&vtm_script::events::Event::canuse(item, actor)))
    }

    fn used(&self, actor: Guid, item: Guid) -> bool {
        self.h()
            .is_none_or(|h| h.deliver_veto(&vtm_script::events::Event::used(item, actor)))
    }

    fn may_take_off(&self, actor: Guid, item: Guid) -> bool {
        self.h()
            .is_none_or(|h| h.deliver_veto(&vtm_script::events::Event::unworn(item, actor)))
    }

    fn worn_callback(&self, actor: Guid, item: Guid, worn: bool) {
        // `worn` after an item was put on; taking off is asked by `unworn` before (`may_take_off`).
        if worn && let Some(h) = self.h() {
            h.deliver_now(&vtm_script::events::Event::worn(item, actor));
        }
    }

    fn show_note(&self, reader: Guid, note: &[u8]) -> bool {
        self.h().is_some_and(|h| h.show_note(reader, note))
    }

    fn backpack_autoload(&self) -> bool {
        self.h()
            .is_none_or(|h| !h.0.ui.borrow().backpack_autoload_off)
    }

    fn container_break_animation(&self, container: Guid) {
        // `items` §7 rev 6: motion 121 (`deathquick`) of the container's own motion set on the action layer at
        // speed 30; without model, set or that motion nothing shows. The broken container is no
        // longer highlighted (`THING_FLAG_NOHIGHLIGHT` added, D).
        let Some(h) = self.h() else { return };
        vtm_game::services::thing::Animation::play_motion(&h, container, 121, false, 30.0);
        h.on(container, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("NOHIGHLIGHT");
        });
    }

    fn container_killed(&self, container: Guid, opener: Guid) {
        if let Some(h) = self.h() {
            h.deliver_now(&vtm_script::events::Event::killed(container, opener));
        }
    }

    fn buysell_query(&self, owner: InstanceId, item: Guid) -> bool {
        // Contract revision 5 §9 (`cb-043`): one recipient, veto; no method or no runtime allows the sale.
        self.h()
            .is_none_or(|h| h.deliver_veto(&vtm_script::events::Event::buysellquery(owner, item)))
    }

    fn buysell_ended(&self, owner: InstanceId, aborted: bool) {
        let Some(h) = self.h() else { return };
        h.deliver_now(&vtm_script::events::Event::buysellended(owner, aborted));
        h.0.ui.borrow_mut().dirty = true;
    }

    fn store_file(&self, name: &[u8]) -> Option<Store> {
        let h = self.h()?;
        h.run(|_, i| {
            let mut o = i
                .res
                .open_resource(&i.fs, &vtm_formats::archive::Resource::Store(name))?;
            let bytes = crate::data::read_all(&mut o.stream);
            Some(Store::parse(&bytes, &i.tables.templates))
        })
        .flatten()
    }

    fn local_ms_in_hour(&self) -> u32 {
        let Some(h) = self.h() else { return 0 };
        let t = vtm_game::services::codex::Clock::local_time(&h);
        t.minute as u32 * 60_000 + t.second as u32 * 1_000 + t.millisecond as u32
    }

    fn open_trade_screen(&self) {
        let Some(h) = self.h() else { return };
        let bar = h.status_bar_file();
        let mut ui = h.0.ui.borrow_mut();
        for file in ["buySellPane.nui", "inventoryPane.nui", bar] {
            ui.commands.push(super::UiCommand::Pane {
                file: file.to_owned(),
                open: true,
            });
        }
    }

    fn close_trade_screen(&self) {
        let Some(h) = self.h() else { return };
        let mut ui = h.0.ui.borrow_mut();
        for file in ["buySellPane.nui", "inventoryPane.nui"] {
            ui.commands.push(super::UiCommand::Pane {
                file: file.to_owned(),
                open: false,
            });
        }
    }
}

impl Handle {
    /// `items` §7 rev 6: a container's debris expires 10,000 ms after the container's removal, removed at the first
    /// update whose game time is strictly later and deleted in that update.
    pub fn expire_debris(&self) {
        let now = self.st().game_ms;
        let due: Vec<Guid> = self
            .run(|r, _| {
                let due: Vec<usize> = r
                    .debris_ramps
                    .iter()
                    .filter(|&(&ti, &start)| {
                        !r.gone[ti] && now > start + crate::game::DEBRIS_LIFE_MS
                    })
                    .map(|(&ti, _)| ti)
                    .collect();
                for ti in &due {
                    r.debris_ramps.remove(ti);
                }
                due.into_iter().map(|ti| r.guid(ti)).collect()
            })
            .unwrap_or_default();
        for g in due {
            self.make_destroy_template(g);
            self.remove_thing(g);
        }
    }
}
