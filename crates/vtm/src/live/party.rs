//! The party in the live engine (m6-int-scn2): the party system of `vtm_game::rpg::party` over
//! the live state through [`PartyPort`], its `PartyHost`.
//!
//! The party system is the source of membership, the current player, the follow flags, stances, experience and the
//! advancement screen; the world's member list (`World::party`, the dump's `party.slots`) mirrors its slots
//! ([`PartyHost::set_party_flag`]) and [`crate::game::Running::current`] its current player (the camera follows it).
//!
//! Borrow discipline as in [`super`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use vtm_game::rpg::party::{
    DisciplineLevel, EndScreen, Experience, PartyData, PartyHost, PartySystem,
};
use vtm_game::services::actor::{ActorCombat, ActorRecord, ActorStats};
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::{IntField, Layer};

use super::{Handle, Live, UiCommand};

/// The actor flag whose member keeps its action at the scene's end (`startup loop` §8: "unless the member
/// carries actor flag 512").
const SCENE_END_KEEPS_ACTION: u32 = 512;

/// The engine side of the party system.
pub struct PartyPort {
    live: Weak<Live>,
    /// Display names of players built from a character file (the starting character's is the world's).
    pub names: RefCell<HashMap<Guid, String>>,
    /// The stat maxima a character file gave, by player.
    pub maxima: RefCell<HashMap<Guid, [f32; 19]>>,
    /// The stat minima a character file gave, by player.
    pub minima: RefCell<HashMap<Guid, [f32; 19]>>,
}

/// The party system of the live engine.
pub type Party = PartySystem<PartyPort>;

/// Makes the party system for an opened install.
pub fn party(live: Weak<Live>, install: &vtm_game::world::Install) -> Party {
    let port = PartyPort {
        live,
        names: RefCell::default(),
        maxima: RefCell::default(),
        minima: RefCell::default(),
    };
    PartySystem::new(port, Rc::new(PartyData::from_tables(&install.tables)))
}

impl PartyPort {
    fn h(&self) -> Option<Handle> {
        self.live.upgrade().map(Handle)
    }

    /// The own minimum and maximum of stat `k` that player `a`'s character file gave, when the party
    /// system built it from its file.
    pub fn stat_limits(&self, a: Guid, k: usize) -> Option<(f32, f32)> {
        let min = *self.minima.borrow().get(&a)?.get(k)?;
        let max = *self.maxima.borrow().get(&a)?.get(k)?;
        Some((min, max))
    }
}

/// The material of the selection shell.
const SELECTION_SHELL: &str = "shellSprite_white";
/// Its flags: `SHELL_FLAG_BOUNCESHELL` | `SHELL_FLAG_HIPRISHELL` (20480).
const SELECTION_SHELL_FLAGS: i32 = 20480;
/// The length of each half of its ramp, seconds.
const SELECTION_SHELL_SECONDS: f32 = 0.2;

impl Handle {
    /// `natives actor` rev 20 §4.2: the players `players` were built without reading their character
    /// files (restored from a save or a world file), so no file's limits stand for them any more.
    pub fn forget_file_limits(&self, players: &[Guid]) {
        let Some(rpg) = self.rpg() else { return };
        for g in players {
            rpg.party.host.maxima.borrow_mut().remove(g);
            rpg.party.host.minima.borrow_mut().remove(g);
        }
    }

    /// The party at a location start: with no member yet, the world's first member is the
    /// starting character (its follow flag, its experience from the character file); members the world brings that
    /// the party does not know join it.
    pub fn party_location_start(&self, flash: bool) {
        self.party_enters(true, flash);
    }

    /// The party's part of a scene replacement without a location start (`ChangeScene` of the resident location,
    /// `quests chronicle` §5.3): members the new scene brings join as at a location start, but the control
    /// changes nothing, so no selection shell is given (`world` rev 21 §8.1 pass 2, "No selection shell at
    /// a scene replacement"; O `m5/quest_chronicle` `scn_d_*`), and no HUD is built.
    pub fn party_scene_replaced(&self) {
        self.party_enters(false, false);
    }

    fn party_enters(&self, location_start: bool, flash: bool) {
        let Some(rpg) = self.rpg() else { return };
        let (members, character) = self
            .run(|r, _| {
                let m: Vec<Guid> = r.world.party.iter().map(|&ti| r.guid(ti)).collect();
                (m, r.world.character.clone())
            })
            .unwrap_or_default();
        let Some(&first) = members.first() else {
            return;
        };
        if rpg.party.members().is_empty() {
            if let Some(c) = &character {
                rpg.party.set_experience(
                    first,
                    Experience::from_file(c.experience, c.total_experience),
                );
            }
            rpg.party.start_character(first);
        }
        for m in members {
            if !rpg.party.is_member(m) {
                rpg.party.join(m);
            }
        }
        // A scene replacement builds no HUD (no level start): the next advancement screen keeps the message box
        // (`party` §5.1 "Message box"; O `m6/party_advance2` `scn_sa_neg_open`, `scn_sa0_open`: the rank
        // lines stay after `SetupAdvance` + `Advance` on the current location).
        if location_start {
            rpg.party.hud_built();
        }
        // `natives misc` rev 6 §3: the control given to the controlled character at every location start and
        // after every save-game load flashes its white selection shell.
        // The tactical HUD already marks the selected member. Keep the
        // original flash in the real-time campaign and save reader.
        if flash
            && let Some(c) = self
                .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
                .flatten()
        {
            self.selection_shell(c);
        }
    }

    /// The white selection shell of a character that becomes the controlled character (`natives misc` rev 6 §3,
    /// Q105): its model gets the shell `SetShell("shellSprite_white", BOUNCESHELL | HIPRISHELL, 0, 1, 0.2)` gives
    /// (0 → 1 in 0.2 s and back, then ended, by the game time of each model update); its sub-models take it, things
    /// attached to it do not. Nothing for a character without a model.
    pub fn selection_shell(&self, g: Guid) {
        use vtm_game::services::thing::RenderModel;
        RenderModel::set_shell(
            self,
            g,
            SELECTION_SHELL,
            SELECTION_SHELL_FLAGS,
            0.0,
            1.0,
            SELECTION_SHELL_SECONDS,
        );
    }

    /// `startup loop` rev 17 §8, `foley` rev 10 §4.1: the scene's end (the quit, every
    /// location exit) cancels each member's current action, unless the member carries actor flag 512; when that action
    /// is a walk (a click's or the AI's walk order, also while it pauses) the cancel stops the walk at once, while the
    /// member is still in the world, so it plays `stopmove` and `scuff_<surface>` at its place. Every other walk (a
    /// script's order, the approach of another action) is stopped only after the member has left the world, with no
    /// sound; this engine leaves those walks with the world they are in (nothing sounds).
    pub fn scene_end_walk_stops(&self) {
        use vtm_game::services::thing::Movement;
        let Some(rpg) = self.rpg() else { return };
        let members: Vec<Guid> = rpg
            .party
            .members()
            .into_iter()
            .filter(|&g| g != 0)
            .collect();
        for g in members {
            let walking = self
                .on(g, |r, ti, _| {
                    !r.gone[ti]
                        && r.world.things[ti].actor_flags & SCENE_END_KEEPS_ACTION == 0
                        && r.sim.walk_is_action(ti)
                })
                .unwrap_or(false);
            if walking {
                Movement::stop_move(self, g);
            }
        }
    }

    /// The party members across a location change, before they are
    /// taken out of their worlds: each member's current action is cancelled, except a staked member's; after that
    /// (the walk goes with the world it is taken from) its pets are released. Its brain, script and head stay.
    pub fn members_leave_location(&self, members: &[Guid]) {
        use vtm_game::rpg::disciplines::world::Flag;
        for &g in members {
            if !self.rpg_flag(g, Flag::Staked) {
                self.end_other_actions(g);
            }
        }
        if let Some(r) = self.rpg() {
            for &g in members {
                r.ai.ai.release_pets(self, g);
            }
        }
    }

    /// `saveload` rev 16 §4.2: when the game is left (a load, a return
    /// to the main menu), after the left scene's end, the party is emptied and its members are freed, the last first.
    /// Freeing a member frees its worn weapon item first, which takes it off: the member then wields its default
    /// weapon (template modifier 93) and requests its standard motion with it, the
    /// clip read when it is not loaded yet and its random draws made. Nothing of it shows in a restored game. The
    /// engine makes only that weapon change here (the world itself is dropped with the location).
    pub fn free_members(&self) {
        let Some(rpg) = self.rpg() else { return };
        let members: Vec<Guid> = rpg
            .party
            .members()
            .into_iter()
            .filter(|&g| g != 0)
            .collect();
        for &g in members.iter().rev() {
            if self.worn_weapon_template(g).is_some() {
                self.set_wielded(g, None);
            }
        }
    }

    /// The items of the starting character's file,
    /// made in file order with the ids and spawn ordinals the new game gave out: into the pack, the belt, or worn in the
    /// first slot the item allows, without sound (a worn weapon is wielded and makes its blade trail); an item that does
    /// not fit is not given. `g`: the starting character, in the running world.
    pub fn give_start_items(&self, g: Guid) {
        use vtm_formats::ent::npc::Slot;
        use vtm_game::rpg::items::{ItemData, Loc, Rolled};
        let Some(rpg) = self.rpg() else { return };
        // The character file's weapon is made now: the wear below takes over (`Thing::start_weapon`).
        self.on(g, |r, ti, _| r.world.things[ti].start_weapon = None);
        let lines = self
            .run(|r, _| {
                r.world
                    .character
                    .as_ref()
                    .map(|c| c.items.clone())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        for line in lines.iter().filter(|l| l.template_known) {
            let Some(slot) = line.slot else { continue };
            let Some(t) = rpg.items.data.item_template(&line.template) else {
                continue;
            };
            if !t.is_item() {
                continue;
            }
            let first_worn = t.worn_slots().first().copied();
            let Some(item) = rpg.items.create(&Rolled::plain(t), 0) else {
                continue;
            };
            rpg.items.host.starting.set(true);
            let ok = match slot {
                Slot::Main => rpg.items.give_to_grid(g, item, Loc::Pack),
                Slot::Belt => rpg.items.give_to_grid(g, item, Loc::Belt),
                Slot::Equip => first_worn.is_some_and(|s| rpg.items.give_worn(g, item, s)),
            };
            rpg.items.host.starting.set(false);
            if !ok {
                rpg.items.forget(item);
                vtm_game::rpg::items::ItemHost::delete_thing(&rpg.items.host, item);
            }
        }
        // Ids given out for things that were not made (an item that is not an item template) stay used.
        self.st().reserved.clear();
    }

    /// The things of player kind a scene file placed (`neutral dump` rev 17 §5.3: keyed `player:<name>` with
    /// `name` and `xp`, O `m6/scene_player_probe17`: `BROT_29_1.nsd` record 13, `lily`, with its character file's
    /// values, disciplines and items): each gets what its character file gives, as a spawned player does
    /// ([`Handle::player_created`]). Only at a location start that read its scene file (not for a world restored from
    /// a save, whose records give these values) and once per thing.
    pub fn register_scene_players(&self) {
        use vtm_game::world::Origin;
        let Some(rpg) = self.rpg() else { return };
        let list: Vec<Guid> = self
            .run(|r, i| {
                (0..r.world.things.len())
                    .filter(|&ti| {
                        let t = &r.world.things[ti];
                        !r.gone[ti]
                            && matches!(t.origin, Origin::LevelScene | Origin::LocationScene)
                            && i.codex.type_value("PLAYER") == Some(t.thing_type)
                    })
                    .map(|ti| r.guid(ti))
                    .collect()
            })
            .unwrap_or_default();
        let gold_before = self.run(|r, _| r.world.gold).unwrap_or(0);
        for g in list {
            if rpg.party.host.names.borrow().contains_key(&g) {
                continue;
            }
            self.player_created(g);
        }
        // `load` rev 12 §5 item 3, §11 (Q87 (b)): the cash of the scene players' character files read in this
        // start is part of the start money, also when the item system took the starting character's money already
        // (O `m6/scene_player_probe17`: 10 + 50 = 60 from `level_loaded` on).
        let added = self.run(|r, _| r.world.gold).unwrap_or(0) - gold_before;
        if added != 0 && *rpg.items.host.money_set.borrow() {
            let m = i64::from(rpg.items.money()).saturating_add(added);
            rpg.items.set_money(m.clamp(0, i64::from(i32::MAX)) as i32);
        }
    }

    /// A player created while the location runs (`SpawnThing` of a player template, `party` §2.2 rev 5): its
    /// character file gives its stats (the file's lines over the template's base values), maxima, health, name,
    /// disciplines and experience counters.
    pub fn player_created(&self, g: Guid) {
        use vtm_game::rpg::party::file::{StatLine, file_stats};
        use vtm_game::world::modifiers::{find, id, stat_of_id};
        let Some(rpg) = self.rpg() else { return };
        let loaded = self
            .on(g, |r, ti, i| {
                let t = &r.world.things[ti];
                if i.codex.type_value("PLAYER") != Some(t.thing_type) {
                    return None;
                }
                let file = find(&t.modifiers, id::CHARACTER)?.name().to_vec();
                let mut template_base = [20.0f32; 19];
                for m in &t.modifiers {
                    if let Some(n) = stat_of_id(m.id)
                        && let Some(v) = template_base.get_mut(n as usize)
                    {
                        *v = m.real();
                    }
                }
                let assets = vtm_formats::ent::InstallAssets::new(&i.fs, &i.res);
                let mut ld = vtm_formats::ent::Loader::new(&i.fs, &i.res, &assets, &i.tables);
                let cf = ld.character(&file)?.clone();
                let codex_stat = |k: usize| {
                    (0..19).find(|&n| {
                        i.codex.stat_name(n).as_deref() == Some(vtm_formats::ent::npc::STATS[k])
                    })
                };
                let lines: Vec<StatLine> = cf
                    .stat_line_values
                    .iter()
                    .filter_map(|&(k, st)| {
                        Some(StatLine {
                            stat: codex_stat(k)?,
                            min: st.min,
                            max: st.max,
                            value: st.value,
                        })
                    })
                    .collect();
                let fs = file_stats(template_base, &lines);
                let c = cf.character;
                let t = &mut r.world.things[ti];
                t.stats = fs.current;
                if let Some(m) = c.max_health {
                    t.max_health = m;
                }
                t.health = c.health.unwrap_or(t.max_health);
                r.sim.things[ti].health = f64::from(t.health);
                Some((fs, c))
            })
            .flatten();
        let Some((fs, c)) = loaded else { return };
        // `npc` `cash`, `load` rev 12 §5 item 3: a character file's cash is added to the party money,
        // for every file read (O: `m6/scene_player_probe17`, `misc/lily.npc` 50 + the default player's 10 = 60).
        if c.cash_added != 0 {
            self.run(|r, _| r.world.gold = r.world.gold.saturating_add(c.cash_added).max(0));
        }
        self.aext(g, |e| e.base = Some(fs.base));
        rpg.party.host.maxima.borrow_mut().insert(g, fs.max);
        rpg.party.host.minima.borrow_mut().insert(g, fs.min);
        rpg.party
            .host
            .names
            .borrow_mut()
            .insert(g, String::from_utf8_lossy(&c.name).into_owned());
        for d in c.disciplines.iter().filter(|d| d.known) {
            let name = String::from_utf8_lossy(&d.name).into_owned();
            rpg.disc.learn(g, &name, d.level);
            if let Some(q) = d.quick {
                rpg.disc.set_discipline_slot(g, &name, q);
            }
        }
        rpg.party
            .set_experience(g, Experience::from_file(c.experience, c.total_experience));
        // The file's item lines, in file order: into the pack, the belt, or worn in the first slot the
        // item allows; an item that does not fit is not given. The weapon counted since the thing was made
        // (`Thing::start_weapon`, `animation` rev 23 §9.3) is now made: the wear takes over.
        self.on(g, |r, ti, _| r.world.things[ti].start_weapon = None);
        use vtm_formats::ent::npc::Slot;
        use vtm_game::rpg::items::{ItemData, Loc, Rolled};
        for line in c.items.iter().filter(|l| l.template_known) {
            let Some(slot) = line.slot else { continue };
            let Some(t) = rpg.items.data.item_template(&line.template) else {
                continue;
            };
            if !t.is_item() {
                continue;
            }
            let first_worn = t.worn_slots().first().copied();
            let Some(item) = rpg.items.create(&Rolled::plain(t), 0) else {
                continue;
            };
            let ok = match slot {
                Slot::Main => rpg.items.give_to_grid(g, item, Loc::Pack),
                Slot::Belt => rpg.items.give_to_grid(g, item, Loc::Belt),
                // `items` rev 24 §4.1: worn without the pane, without a notice and without a sound.
                Slot::Equip => first_worn.is_some_and(|s| rpg.items.equip_from_file(g, item, s)),
            };
            if !ok {
                rpg.items.forget(item);
                vtm_game::rpg::items::ItemHost::delete_thing(&rpg.items.host, item);
            }
        }
    }

    /// The icon of a discipline (`game.ndd` `icon`, `disciplines`) without its file extension (the
    /// `_R` / `_L` images are named from it, `hud` §4.1).
    pub fn discipline_icon(&self, name: &str) -> Option<String> {
        self.run(|_, i| {
            let d = i.tables.disciplines.get(name.as_bytes())?;
            Some(strip_ext(&d.icon))
        })
        .flatten()
    }

    /// The tab icon of a discipline group (`game.ndg`), without its file extension.
    pub fn group_icon(&self, group: &str) -> Option<String> {
        self.run(|_, i| {
            let g = i.tables.groups.get(group.as_bytes())?;
            Some(with_tga(&strip_ext(&g.tab_icon)))
        })
        .flatten()
    }

    /// The display text of a string-table key, the key itself when the tables lack it.
    pub fn display_text(&self, key: &str) -> String {
        self.string_table(key.as_bytes())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_else(|| key.to_string())
    }

    /// What the status bar's discipline slots show for member `g`: the icon of each hot slot 0..5
    /// (of the disciplines with that quick slot, the later one in the member's discipline order; `<icon>_R` for the
    /// current discipline) and the current slot's `<icon>_L` image.
    pub fn hud_discipline_slots(&self, g: Guid) -> ([Option<String>; 6], Option<String>) {
        let mut slots: [Option<String>; 6] = Default::default();
        let Some(rpg) = self.rpg() else {
            return (slots, None);
        };
        let d = rpg.disc.actor_disciplines(g);
        let icon = |def: usize| self.discipline_icon(&rpg.disc.catalogue.get(def).name);
        for (q, slot) in slots.iter_mut().enumerate() {
            let Some((k, inst)) = d
                .instances
                .iter()
                .enumerate()
                .rev()
                .find(|(_, i)| i.slot == q as i32)
            else {
                continue;
            };
            *slot = icon(inst.def).map(|ic| {
                with_tga(&vtm_game::ui::hud::hot_slot_image(
                    &ic,
                    d.current == Some(k),
                ))
            });
        }
        let current = d
            .current
            .and_then(|k| d.instances.get(k))
            .and_then(|i| icon(i.def))
            .map(|ic| with_tga(&vtm_game::ui::hud::current_slot_image(&ic)));
        (slots, current)
    }

    /// The values other systems give the character pane: the clan's display name and icon. The
    /// wielded weapon's damage and the soaks are not read here (0).
    pub fn pane_inputs(&self, p: Guid) -> vtm_game::rpg::party::PaneInputs {
        let clan = self.clan_of(p).map(|c| {
            let icon = self
                .run(|_, i| i.tables.clans.get(&c).and_then(|x| x.icon.clone()))
                .flatten();
            (
                vtm_game::services::actor::ActorClans::clan_text(self, p),
                icon.map(|i| with_tga(&strip_ext(&i))).unwrap_or_default(),
            )
        });
        // `party` §6.3 rev 6: the damage and damage type of the current attack mode of the wielded weapon (the
        // default weapon when no other is in hand); the soaks of the actor (types 0 .. 2 base and current, 3 .. 7
        // current).
        let (damage, damage_type) = self
            .rpg()
            .and_then(|r| {
                let w = vtm_game::rpg::combat::CombatWorld::weapon(self, p);
                let (data, m) = r.combat.combat.current_mode(self, w)?;
                Some((data.modes[m].damage as f32, Some(data.modes[m].damage_type)))
            })
            .unwrap_or((0.0, None));
        use vtm_game::services::actor::{ActorStats, Layer};
        let soak = |layer: Layer, t: i32| ActorStats::soak(self, p, layer, t);
        vtm_game::rpg::party::PaneInputs {
            clan,
            damage,
            damage_type,
            soak_base: [0, 1, 2].map(|t| soak(Layer::Base, t)),
            soak: [0, 1, 2].map(|t| soak(Layer::Current, t)),
            soak_percent: [3, 4, 5, 6, 7].map(|t| soak(Layer::Current, t)),
        }
    }

    /// What the character pane's damage field follows of a character's weapon: the wielded
    /// template (`None` for the default weapon) with the damage and damage type of its current attack mode.
    pub fn weapon_state(&self, p: Guid) -> (Option<String>, f32, Option<u32>) {
        let wielded = self
            .on(p, |r, ti, _| r.world.things[ti].wielded.clone())
            .flatten();
        let i = self.pane_inputs(p);
        (wielded, i.damage, i.damage_type)
    }

    /// The discipline hot slot `q` of member `g` shows, by catalogue name.
    pub fn hud_slot_discipline(&self, g: Guid, q: i32) -> Option<String> {
        let rpg = self.rpg()?;
        let d = rpg.disc.actor_disciplines(g);
        let inst = d.instances.iter().rev().find(|i| i.slot == q)?;
        Some(rpg.disc.catalogue.get(inst.def).name.clone())
    }

    /// The disciplines the six hot slots of member `g` show, by catalogue name.
    pub fn hud_slot_names(&self, g: Guid) -> [Option<String>; 6] {
        std::array::from_fn(|q| self.hud_slot_discipline(g, q as i32))
    }

    /// The name of member `g`'s current discipline, by catalogue name.
    pub fn current_discipline_name(&self, g: Guid) -> Option<String> {
        let rpg = self.rpg()?;
        let d = rpg.disc.actor_disciplines(g);
        let inst = d.current.and_then(|k| d.instances.get(k))?;
        Some(rpg.disc.catalogue.get(inst.def).name.clone())
    }

    /// The active effects of `g` that have an icon, in start order: icon, `effects.ned` row and
    /// flags, and the time left of a timed effect at game time `now_ms` (`None`: permanent).
    pub fn effect_icons(&self, g: Guid, now_ms: i64) -> Vec<(String, u32, u32, Option<i64>)> {
        let Some(rpg) = self.rpg() else {
            return Vec::new();
        };
        let list = rpg.disc.effects(g);
        self.run(|_, i| {
            list.iter()
                .filter_map(|e| {
                    let def = rpg.disc.effect_table.get(e.def);
                    let rec = i.tables.effects.get(def.name.as_bytes())?;
                    let icon = rec.icon.as_ref()?;
                    let left = e.expiry.map(|x| x as i64 - now_ms);
                    Some((with_tga(&strip_ext(icon)), rec.row, rec.flags, left))
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The dump's `name` and `xp` of a player character.
    pub fn dump_player(&self, g: Guid) -> Option<(String, i64)> {
        let rpg = self.rpg()?;
        let name = rpg.party.host.name(g);
        Some((name, i64::from(rpg.party.experience(g).total)))
    }

    /// A party gameplay key.
    pub fn party_key(&self, k: vtm_game::ui::PartyKey) {
        use vtm_game::ui::PartyKey;
        let Some(rpg) = self.rpg() else { return };
        match k {
            PartyKey::NextMember => rpg.party.key_tab(),
            PartyKey::Follow => rpg.party.key_follow(),
            PartyKey::Stance(s) => {
                rpg.party
                    .key_stance(vtm_game::ai::Stance::from_value(i32::from(s)));
                self.0.ui.borrow_mut().radios_refresh = true;
            }
            PartyKey::Slot(n) => rpg.party.key_slot(usize::from(n)),
            PartyKey::Regroup { shift } => {
                rpg.party.key_regroup(shift);
                self.0.ui.borrow_mut().radios_refresh = true;
            }
            // `ai` rev 28 §8.5: the discipline and quick-use keys go to the possessed actor while control
            // has passed to it.
            PartyKey::Discipline(k) => {
                let cur = self.possessed().unwrap_or_else(|| rpg.party.current());
                if cur != 0 {
                    rpg.disc.select_key(self, cur, i32::from(k));
                    self.0.ui.borrow_mut().hud_slots_dirty = true;
                }
            }
            PartyKey::QuickUse(col) => {
                // `items` §5 rev 6: the belt cell's item of the controlled character, used as by a right click.
                let cur = self.possessed().unwrap_or_else(|| rpg.party.current());
                if cur != 0 {
                    rpg.items.quick_use(cur, col);
                }
            }
        }
    }
}

impl PartyHost for PartyPort {
    fn is_player(&self, a: Guid) -> bool {
        self.h().is_some_and(|h| {
            h.on(a, |r, ti, i| {
                i.codex.type_value("PLAYER") == Some(r.world.things[ti].thing_type)
            })
            .unwrap_or(false)
        })
    }

    fn actor_type(&self, a: Guid) -> i32 {
        self.h().map_or(0, |h| h.int_field(a, IntField::Type))
    }

    fn flags2(&self, a: Guid) -> i32 {
        self.h().map_or(0, |h| h.int_field(a, IntField::Flags2))
    }

    fn set_flags2(&self, a: Guid, word: i32) {
        if let Some(h) = self.h() {
            h.set_int_field(a, IntField::Flags2, word);
        }
    }

    fn is_dead(&self, a: Guid) -> bool {
        self.h()
            .is_some_and(|h| h.rpg_flag(a, vtm_game::rpg::disciplines::world::Flag::Dead))
    }

    fn set_party_flag(&self, a: Guid, on: bool) {
        let Some(h) = self.h() else { return };
        h.on(a, |r, ti, i| {
            let bit = i.codex.actor_flag("PARTY");
            if on {
                if !r.world.party.contains(&ti) {
                    r.world.party.push(ti);
                }
                r.world.things[ti].actor_flags |= bit;
            } else {
                r.world.party.retain(|&m| m != ti);
                r.world.things[ti].actor_flags &= !bit;
            }
        });
    }

    fn name(&self, a: Guid) -> String {
        let Some(h) = self.h() else {
            return String::new();
        };
        if let Some(n) = h.st().sys.misc.names.get(&a) {
            return n.clone();
        }
        if let Some(n) = self.names.borrow().get(&a) {
            return n.clone();
        }
        h.on(a, |r, ti, _| {
            let key = match &r.world.things[ti].key {
                vtm_game::world::Key::Player(n) => n.clone(),
                _ => return String::new(),
            };
            match &r.world.character {
                Some(c) if String::from_utf8_lossy(&c.name).eq_ignore_ascii_case(&key) => {
                    String::from_utf8_lossy(&c.name).into_owned()
                }
                _ => key,
            }
        })
        .unwrap_or_default()
    }

    fn clan(&self, a: Guid) -> Option<String> {
        let h = self.h()?;
        let t = vtm_game::services::actor::ActorClans::clan_text(&h, a);
        (!t.is_empty()).then(|| t.to_ascii_lowercase())
    }

    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32 {
        self.h()
            .map_or(0.0, |h| ActorStats::stat(&h, a, layer, stat))
    }

    fn store_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32) {
        let Some(h) = self.h() else { return };
        ActorStats::set_stat(&h, a, layer, stat, v);
    }

    // `party` §5.4, §4.2 rev 11: current = base + the combined value of the active stat effects on that stat.
    fn recompute_stat(&self, a: Guid, stat: i32) {
        let Some(h) = self.h() else { return };
        let effects = h.rpg().map_or(0.0, |r| {
            r.disc.effects_value(
                a,
                vtm_game::rpg::disciplines::rules::kind::STAT,
                stat as u32,
            )
        });
        let base = ActorStats::stat(&h, a, Layer::Base, stat);
        ActorStats::set_stat(&h, a, Layer::Current, stat, base + effects);
    }

    fn stat_maximum(&self, a: Guid, stat: i32) -> f32 {
        self.maxima
            .borrow()
            .get(&a)
            .and_then(|m| m.get(stat as usize).copied())
            .unwrap_or_else(|| vtm_game::rpg::party::file::npc_default_max(stat))
    }

    fn health(&self, a: Guid) -> f32 {
        self.h().map_or(0.0, |h| ActorStats::health(&h, a))
    }

    fn max_health(&self, a: Guid) -> f32 {
        self.h().map_or(0.0, |h| ActorStats::max_health(&h, a))
    }

    fn store_max_health(&self, a: Guid, m: f32) {
        if let Some(h) = self.h() {
            h.on(a, |r, ti, _| r.world.things[ti].max_health = m);
        }
    }

    fn heal(&self, a: Guid, amount: f32) {
        if let Some(h) = self.h() {
            ActorCombat::heal(&h, a, amount);
        }
    }

    fn disciplines(&self, a: Guid) -> Vec<DisciplineLevel> {
        let Some(rpg) = self.h().and_then(|h| h.rpg()) else {
            return Vec::new();
        };
        rpg.disc
            .instances(a)
            .iter()
            .map(|i| {
                (
                    rpg.disc.catalogue.get(i.def).name.to_ascii_lowercase(),
                    i.level,
                )
            })
            .collect()
    }

    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) {
        if let Some(rpg) = self.h().and_then(|h| h.rpg()) {
            rpg.disc.learn(a, name, level);
        }
    }

    fn restore_disciplines(&self, a: Guid, instances: &[DisciplineLevel]) {
        // The instances become the listed ones with their levels: the levels are set first (a
        // level ≥ 0 may give the next discipline of its group at −1), then every instance gained since is removed.
        let Some(rpg) = self.h().and_then(|h| h.rpg()) else {
            return;
        };
        for (name, level) in instances {
            rpg.disc.set_discipline_level(a, name, *level);
        }
        if let Some(h) = self.h() {
            let mut st = h.st();
            let misc = &mut st.sys.misc;
            misc.new_disc.retain(|(x, _)| *x != a);
            let snap: Vec<(Guid, String)> = misc
                .new_disc_snapshot
                .iter()
                .filter(|(x, _)| *x == a)
                .cloned()
                .collect();
            misc.new_disc.extend(snap);
        }
        for (name, _) in self.disciplines(a) {
            if !instances.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                rpg.disc.remove_discipline(a, &name);
            }
        }
    }

    fn ui_sound(&self, event: &str) {
        if let Some(h) = self.h() {
            h.ui_nag_sound(event);
        }
    }

    fn bark(&self, a: Guid, event: &str) {
        let Some(h) = self.h() else { return };
        let Some(set) = h.thing_foley_file(a) else {
            return;
        };
        if let Some(ev) = vtm_formats::ent::foley::event_of(event.as_bytes()) {
            h.play_foley_of(&set, i32::from(ev.index()), a);
            h.net_send_foley(a, a, i32::from(ev.index()));
        }
    }

    /// A message-box line (the status bar's message log, natives_codex §17.1): the text of `key` with its name
    /// placeholder (`%P`, as the shipped `RPG_NEWRANKGAINED` "%P has gained a new rank!" has it, else `%s`) filled
    /// with `arg`; `RPG_NEWRANKGAINED` in yellow.
    fn message(&self, key: &str, arg: &str) {
        let Some(h) = self.h() else { return };
        let text = self.text(key);
        let line = if text.contains("%P") {
            text.replacen("%P", arg, 1)
        } else {
            text.replacen("%s", arg, 1)
        };
        let color = (key == vtm_game::rpg::party::system::RPG_NEWRANKGAINED).then_some(0xFFFF00);
        h.log_print(line.as_bytes(), color);
    }

    /// The message box is emptied.
    fn clear_messages(&self) {
        if let Some(h) = self.h() {
            vtm_game::services::codex::MessageLog::clear(&h);
        }
    }

    fn chance(&self) -> f64 {
        use vtm_game::anim::random::RandomSource;
        let rand = self.h().and_then(|h| h.st().rand.clone());
        rand.map_or(0.0, |mut r| f64::from(r.next_rand() % 32768) / 32768.0)
    }

    fn idle(&self, a: Guid) -> bool {
        // §2.4 rev 9: not moving and can act now (the next-action time reached, not barred from control, not busy).
        self.h().is_some_and(|h| {
            !vtm_game::rpg::combat::world::CombatWorld::is_moving(&h, a)
                && !vtm_game::ai::world::AiWorld::busy(&h, a)
                && !h.ai_part().is_some_and(|r| r.ai.ai.input_barred(a))
        })
    }

    fn can_bark(&self, a: Guid) -> bool {
        self.h().is_some_and(|h| h.can_bark(a))
    }

    fn current_changed(&self, p: Guid) {
        let Some(h) = self.h() else { return };
        // The follow camera follows the new controlled member.
        h.run(|r, i| {
            r.current = p;
            if let Some(ti) = r.controlled() {
                let mut camera = std::mem::take(&mut r.camera);
                camera.set_followed(
                    &crate::game::View::of(r, i),
                    vtm_game::camera::ThingId(ti as u32),
                );
                r.camera = camera;
            }
        });
        h.st().sys.misc.current = p;
        // `natives misc` rev 6 §3: `SetCurrentPlayer`, TAB, the F-keys and the portraits flash the new controlled
        // character's white selection shell.
        h.selection_shell(p);
        // `party` rev 10 §6.3: a change of the controlled character in play or map mode fills the character pane
        // for the new one.
        if h.party_fill_mode() {
            h.fill_character_pane(p);
        }
    }

    fn fill_character_pane(&self, p: Guid) {
        if let Some(h) = self.h() {
            h.fill_character_pane(p);
        }
    }

    fn portraits_changed(&self) {}

    fn member_joined(&self, _p: Guid) {}

    /// The panes show the player's restored or bought values; on the advancement screen the status bar's
    /// discipline slots are redrawn too (`hud` §4.1: the discipline pane changed the disciplines; the menu
    /// runtime honours the mark only while the screen is open).
    fn refresh_panes(&self, _p: Guid) {
        if let Some(h) = self.h() {
            h.0.ui.borrow_mut().panes_changed = true;
        }
    }

    fn stop_member(&self, p: Guid) {
        let Some(h) = self.h() else { return };
        vtm_game::services::thing::Movement::stop_move(&h, p);
        h.combat_cancel(p);
    }

    /// The end notices of `party` §2.4 rev 6: every screen message is removed, then one timed screen message
    /// shows the text (`RPG_ENDGAME_PARTYDEAD`, or `RPG_ENDGAME_HUMANITYLOST` with `%P` = the names of the members at
    /// humanity 0 joined without a separator, slot order) over the hint `RPG_ENDGAME_PRESSESC`. A party-dead notice
    /// is not made while an end notice stands; a humanity notice is made anyway. ESCAPE is not special afterwards.
    /// Each named member with a head model plays `head_frenzy`.
    fn end_screen(&self, screen: EndScreen) {
        let Some(h) = self.h() else { return };
        let text = match &screen {
            EndScreen::PartyDead => {
                // `session` §22: in a network game a dead player is revived from the escape menu; no end.
                if h.st().sys.misc.end_notice || h.net_client() || h.0.net_host.get() {
                    return;
                }
                self.text("RPG_ENDGAME_PARTYDEAD")
            }
            EndScreen::HumanityLost(names) => {
                let joined: String = names.iter().map(|&m| self.name(m)).collect();
                for &m in names {
                    h.head_motion(m, b"head_frenzy");
                }
                self.text("RPG_ENDGAME_HUMANITYLOST")
                    .replacen("%P", &joined, 1)
            }
        };
        log::info!("party end notice: {screen:?}");
        h.st().sys.misc.end_notice = true;
        vtm_game::services::codex::ScreenMessages::clear_all(&h);
        let hint = self.text("RPG_ENDGAME_PRESSESC");
        h.0.ui.borrow_mut().commands.push(UiCommand::EndNotice {
            text: text.into_bytes(),
            hint: hint.into_bytes(),
        });
    }

    fn advancement_shown(&self, p: Guid) {
        let Some(h) = self.h() else { return };
        // `party` rev 10 §6.3: the advancement screen's opening and its next member fill the character pane for the
        // advanced player.
        h.fill_character_pane(p);
        // `hud` §15.2: the reset puts back the new marks as they were when the screen began to show the player.
        {
            let mut st = h.st();
            let snap: Vec<(Guid, String)> = st
                .sys
                .misc
                .new_disc
                .iter()
                .filter(|(a, _)| *a == p)
                .cloned()
                .collect();
            st.sys.misc.new_disc_snapshot = snap;
        }
        // `hud` §13.4 point 4 rev 5, `menus` §2.4 rev 10: the screen opens at the end of the frame of the
        // request, after that frame's UI update, so its elements are first compared in the next frame.
        let mut ui = h.0.ui.borrow_mut();
        for file in [
            "characterPane.nui",
            "disciplinePane.nui",
            "statusBarADV.nui",
        ] {
            ui.commands.push(UiCommand::PaneAtFrameEnd {
                file: file.to_owned(),
            });
        }
    }

    fn advancement_ok(&self, p: Guid, start: &vtm_game::rpg::party::advance::StartState) {
        // `messages rpg` §6.2, §6.4: a network game's client sends the disciplines changed on the screen, then
        // its player's sheet.
        let Some(h) = self.h() else { return };
        if !h.net_client() {
            return;
        }
        let now = self.disciplines(p);
        let changed: Vec<vtm_mpnet::msg::DisciplineEntry> = now
            .iter()
            .filter(|(n, l)| {
                !start
                    .disciplines
                    .iter()
                    .any(|(m, k)| m.eq_ignore_ascii_case(n) && k == l)
            })
            .map(|(n, l)| vtm_mpnet::msg::DisciplineEntry {
                name: n.to_ascii_lowercase().into_bytes(),
                level: (*l).clamp(-1, 4) as i8,
            })
            .collect();
        let stat = |s: i32| self.stat(p, vtm_script::natives::actor::Layer::Current, s);
        let mut stats = [0f32; 9];
        for (i, s) in vtm_mpnet::play_msg::SHEET_OUT_STATS.iter().enumerate() {
            stats[i] = stat(i32::from(*s));
        }
        let xp = h.rpg().map(|r| r.party.experience(p)).unwrap_or_default();
        let sheet = vtm_mpnet::play_msg::SheetOut {
            stats,
            experience: xp.available.max(0) as u32,
            total_experience: xp.total.max(0) as u32,
            stat10: stat(10),
            max_health: vtm_game::services::actor::ActorStats::max_health(&h, p),
            actor_type: self.actor_type(p).clamp(0, 3) as u8,
            generation: stat(9).max(0.0) as u8,
        };
        h.0.ui
            .borrow()
            .net
            .borrow_mut()
            .out
            .push(crate::netplay::NetOut::AdvanceOk { changed, sheet });
    }

    fn advancement_closed(&self) {
        let Some(h) = self.h() else { return };
        // `party` rev 10 §6.3: OK on the last member fills the character pane for the controlled character again.
        if let Some(c) = h.rpg().map(|r| r.party.current()) {
            h.fill_character_pane(c);
        }
        let mut ui = h.0.ui.borrow_mut();
        for file in [
            "characterPane.nui",
            "disciplinePane.nui",
            "statusBarADV.nui",
        ] {
            ui.commands.push(UiCommand::Pane {
                file: file.to_owned(),
                open: false,
            });
        }
        ui.commands.push(UiCommand::ScreenDescClose);
    }

    fn discipline_rollover(&self, name: &str) -> String {
        self.text(name)
    }

    fn text(&self, key: &str) -> String {
        self.h()
            .and_then(|h| h.string_table(key.as_bytes()))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_else(|| key.to_string())
    }
}

/// An image name without its file extension (`.tga`).
fn strip_ext(name: &[u8]) -> String {
    let n = String::from_utf8_lossy(name).into_owned();
    match n.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("tga") => stem.to_string(),
        _ => n,
    }
}

/// An image request name with the `.tga` extension.
pub fn with_tga(stem: &str) -> String {
    format!("{stem}.tga")
}

impl Handle {
    /// A head motion of a member's portrait head: base layer for `head_idle` / `head_hurt`,
    /// the action layer for the others; a request for the motion the layer already plays changes nothing; a motion the
    /// head motion set does not define is not played.
    pub fn head_motion(&self, member: Guid, key: &[u8]) {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips)) = (st.running.as_mut(), st.clips.as_mut()) else {
            return;
        };
        let Some(ti) = run.index_of(member) else {
            return;
        };
        let Some(rng) = st.rand.as_mut() else { return };
        crate::game::head_motion(run, clips, ti, key, rng);
    }

    /// The action layer of a member's portrait head stops: the base layer's
    /// `head_idle` or `head_hurt` shows again (a revival, VERIFICATION Q760).
    pub fn stop_head_action(&self, member: Guid) {
        let mut st = self.st();
        let Some(run) = st.running.as_mut() else {
            return;
        };
        if let Some(ti) = run.index_of(member) {
            crate::game::stop_head_action(run, ti);
        }
    }
}

impl Handle {
    /// The new discipline instances of `a` stop being new: their groups, newest instance first.
    pub fn take_new_disciplines(&self, a: Guid) -> Vec<String> {
        let names: Vec<String> = {
            let mut st = self.st();
            let misc = &mut st.sys.misc;
            let mine: Vec<String> = misc
                .new_disc
                .iter()
                .filter(|(x, _)| *x == a)
                .map(|(_, n)| n.clone())
                .collect();
            misc.new_disc.retain(|(x, _)| *x != a);
            mine
        };
        let Some(rpg) = self.rpg() else {
            return Vec::new();
        };
        names
            .iter()
            .rev()
            .filter(|n| rpg.disc.discipline_level(a, n) == -1)
            .filter_map(|n| {
                let d = rpg.disc.catalogue.find(n)?;
                Some(rpg.disc.catalogue.get(d).group.clone())
            })
            .collect()
    }
}
