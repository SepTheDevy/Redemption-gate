//! The running chronicle of a menu-mode start (m5-int2): the new game, the location requests of the scripts (`Jump`,
//! `TakeExit`), the scene changes of resident locations and the chronicle change (`quests chronicle` §5, §6;
//! `contract` §7.2, §7.3; `startup loop` §6.4).
//!
//! The location state machine of `vtm_game::rpg::quest::location` is driven step by step from here, with the
//! [`Locations`] kept in the live state between the steps, because scripts run inside the steps (constructors, `save`,
//! `endscene`, `beginscene`) and their natives read and change the locations meanwhile (exits, flags, requests).
//!
//! Worlds: the current location's world is the live state's `running`; the other resident locations' worlds wait in
//! [`Chron::parked`]. The party moves between worlds (§5.1, §5.3 Q217: every member is taken out of the world the
//! party leaves): each loaded world brings its own default player slot, which takes the party's player when the
//! party enters that world, and every further member, in slot order, takes the thing it had there before (a return)
//! or a new one; the slot and the members' things in the world left are marked gone. Location saves to files and
//! their restore belong to the save system (M6): every location is loaded from its files, the scripts' `save`
//! callbacks still run where a location is written.

use std::collections::{BTreeMap, HashMap};

use vtm_formats::archive::Resource;
use vtm_formats::chronicle::Chronicle;
use vtm_formats::chronicle::manifest::{Manifest, Record};
use vtm_formats::text::read_lines_max;
use vtm_game::rpg::quest::{Locations, Request as LocRequest};
use vtm_game::world::load::find_place;
use vtm_game::world::orient;
use vtm_script::bridge::Guid;
use vtm_trace::dump::Src;

use super::{Running, View, WorldGame, build_running, level_start_motions};
use crate::hooks::{Ctx, LocationRequest};
use crate::live::Handle;

/// The chronicle of a new game.
pub const NEW_GAME_CHRONICLE: &str = "prague.nsc";
/// Line pieces of the chronicle and manifest files.
const LINE_MAX: usize = 510;

/// The running chronicle.
#[derive(Default)]
pub struct Chron {
    /// The chronicle file's stem, lower-case.
    pub stem: String,
    pub locs: Locations,
    /// The chronicle flag word.
    pub flag_word: i32,
    /// The resident worlds other than the current one, by location.
    pub parked: BTreeMap<usize, Running>,
    /// The location whose world is the live state's `running`.
    pub live_loc: Option<usize>,
    /// The party's player guid (given at the new game, `load` §4.6) and the location whose world holds it.
    pub party: Guid,
    pub party_at: Option<usize>,
    /// The party player's start effects have their ids (once, with the first world loaded).
    pub party_effects: bool,
    /// The manifest's `SPEAKER` (the conversations' main character) and `PLAYER` names.
    pub speaker: Vec<u8>,
    pub player: Vec<u8>,
    /// The chronicle as its file gives it, the base of the chronicle section of a save; `None` for
    /// the developer start's one-location chronicle.
    pub section: Option<vtm_formats::save::ChronicleSection>,
    /// The starting character of a new game still waits for the items of its character file (`npc` §4 `item`,
    /// `load` §4.6 "New game"): they are made when the party first enters a world.
    pub start_items: bool,
    /// The party members and the things they carry (their items, their blade trails), kept through a chronicle
    /// change until the party enters the new chronicle's world.
    pub carried: Option<Carried>,
    /// The chronicle a forming network game loaded in the menus, no location entered (`mp screens` rev 4 §8.3
    /// step 4): dropped when the session closes ([`forming_chronicle_drop`]).
    pub forming: bool,
    /// A network game's host: the client players taken out of their world by a travel, standing in no location until
    /// their placement: each is the same thing
    /// with all it holds, put into the world of the location it is placed in.
    pub travelling: BTreeMap<Guid, Member>,
}

/// The party members taken out of a world, in slot order, with the things they carry.
#[derive(Default)]
pub struct Carried {
    pub members: Vec<Member>,
}

/// One party member taken out of a world: its record and the things it carries.
pub struct Member {
    pub guid: Guid,
    pub thing: vtm_game::world::Thing,
    /// The member's animation state (its layers and clips): the same thing moves, so its drawn pose, which its blade
    /// trail follows, goes with it.
    pub anim: Option<super::Animated>,
    /// (guid, record, is a blade trail of the member).
    pub things: Vec<(Guid, vtm_game::world::Thing, bool)>,
    /// The member's remembered region states as places of its sector's region list (movement rev 7 §9.1).
    pub region_places: Vec<usize>,
    /// The member's own script instance (the same thing moves with its script, contract §11.2).
    pub script: Option<i32>,
    /// The member's portrait head: not set up again, it
    /// carries over unchanged with whatever plays on its two layers.
    pub head: Option<super::HeadAnim>,
}

/// The party as it travels: the members in slot order, each with the items it holds (its inventory and its hand),
/// and the current player (0: none known).
#[derive(Clone, Debug, Default)]
struct Travel {
    members: Vec<(Guid, Vec<Guid>)>,
    current: Guid,
}

/// Where a location change puts the party.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The entrance place with this key.
    Entrance(i32),
    /// Next to this teleport end.
    Near(Guid),
}

/// The file stem of a chronicle name, lower-case.
fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.rsplit_once('.')
        .map_or(base, |(s, _)| s)
        .to_ascii_lowercase()
}

impl WorldGame {
    fn locs<T>(&self, f: impl FnOnce(&mut Locations) -> T) -> Option<T> {
        let mut st = self.live.st.borrow_mut();
        st.chron.as_mut().map(|c| f(&mut c.locs))
    }

    /// Reads and parses a chronicle file; `None` when missing or without an accepted location.
    pub(super) fn read_chronicle(&self, name: &str) -> Option<Chronicle> {
        read_chronicle(&self.handle, name)
    }

    /// Sets up a chronicle that was read ([`open_chronicle`]).
    pub(super) fn open_chronicle(&mut self, name: &str, ch: &Chronicle) {
        open_chronicle(&self.handle, name, ch);
    }

    /// A new game: the chronicle-wide state reset, the new
    /// chronicle loaded, the locations with flag 80 hex made resident, location 0 entered at entrance key 0.
    pub(super) fn new_game(&mut self, ctx: &mut Ctx) -> bool {
        self.open_install();
        let Some(ch) = self.read_chronicle(NEW_GAME_CHRONICLE) else {
            log::error!("new game: chronicle {NEW_GAME_CHRONICLE} cannot be loaded");
            return false;
        };
        {
            let mut st = self.live.st.borrow_mut();
            st.sys.seq.flags.clear_all();
            st.sys.seq.flags.set(1024, false);
            // The quest log is emptied (quests_chronicle §6.4).
            st.sys.misc.quest = Default::default();
            st.chron = None;
            // `camera` rev 10 §9.1: a new game resets the fade level to "none".
            st.kept_fade = None;
            // `storyteller` §12 rev 3: a new game empties the storyteller's scene list (index −1).
            st.storyteller.scenes.restart();
        }
        self.open_chronicle(NEW_GAME_CHRONICLE, &ch);
        // `quests chronicle` rev 5 §6.2, §6.4 (D): a new game loads its chronicle as a chronicle change does, which
        // empties the message box.
        vtm_game::services::codex::MessageLog::clear(&self.handle);
        // A new game empties the current save folder.
        self.handle.clear_current_saves();
        // The party is created before any location: the character file's items in
        // file order (`cuthbertletter` 1, `broadsword` 2), the worn broadsword's blade trail 3, `Punch` 4, the
        // player 5. The blade trail takes the first spawn ordinal of its template (`spawn:weapon_trail#1`).
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let first = st.next_guid.max(1);
            let template = st
                .chron
                .as_ref()
                .map(|c| c.player.to_ascii_lowercase())
                .unwrap_or_default();
            let ids = st
                .install
                .as_ref()
                .and_then(|i| i.new_game_player_ids(&template, first));
            st.reserved.clear();
            let player = match &ids {
                Some(ids) => {
                    // The items and the trail take their ids and first spawn ordinals now; their things are made
                    // when the party first enters a world (`start_items`).
                    let made = ids
                        .items
                        .iter()
                        .map(|(t, _, id)| (t, *id))
                        .chain(ids.trail.iter().map(|(t, _, id)| (t, *id)));
                    for (tmpl, id) in made {
                        let n = st.spawned.entry(tmpl.clone()).or_insert(0);
                        *n += 1;
                        let n = *n;
                        st.reserved
                            .entry(tmpl.clone())
                            .or_default()
                            .push_back((id, n));
                    }
                    st.next_guid = ids.next;
                    ids.player
                }
                None => {
                    st.next_guid = first + 1;
                    first
                }
            };
            if let Some(c) = st.chron.as_mut() {
                c.party = player;
                c.start_items = true;
            }
        }
        self.chron_start(ctx)
    }

    /// The developer start's one-location chronicle: location 0 named as the
    /// level file was given, resident and entered (flags `LOCATION_FLAG_LOADED | LOCATION_FLAG_SHOWINMAP`), the party
    /// in its world; no chronicle file, manifest or chronicle scripts.
    pub(super) fn dev_chronicle(&mut self, level: &str, scene: &str) {
        let mut st = self.live.st.borrow_mut();
        let st = &mut *st;
        let Some(run) = st.running.as_ref() else {
            return;
        };
        let party = run.world.party.first().map_or(0, |&p| run.guid(p));
        let mut locs = Locations::from_states(vec![Locations::location(
            level.as_bytes(),
            level.as_bytes(),
            scene.as_bytes(),
            0,
        )]);
        locs.mark_resident(0, true);
        locs.set_entered(0);
        st.chron = Some(Chron {
            locs,
            live_loc: Some(0),
            party,
            party_at: Some(0),
            party_effects: true,
            ..Chron::default()
        });
    }

    /// The chronicle start: every location with flag 80 hex made resident, then location 0 entered at
    /// entrance key 0.
    fn chron_start(&mut self, ctx: &mut Ctx) -> bool {
        let n = self.locs(|l| l.len()).unwrap_or(0);
        for i in 0..n {
            let at_start = self.locs(|l| {
                l.flags(i)
                    .is_some_and(|f| f & vtm_game::rpg::quest::location::RESIDENT_AT_START != 0)
            });
            if at_start == Some(true) && !self.make_resident(ctx, i) {
                log::error!("location {i}: its level cannot be loaded");
            }
        }
        n > 0 && self.enter(ctx, 0, 0, -1)
    }

    /// Enters `target` at entrance key `entry`. `exit`: the exit taken, else −1.
    pub(super) fn enter(&mut self, ctx: &mut Ctx, target: usize, entry: i32, exit: i32) -> bool {
        if let Some(cur) = self.locs(|l| l.current()).flatten() {
            // `conversation` rev 9 §7.4: the location's world file is written first, before the old
            // scene's end (its `endscene` callbacks and the aborted conversation's end), so the participants of a
            // running conversation are written with `THING_AF2_CONVERSATION`.
            self.save_location(ctx, cur);
            self.end_scene(ctx, exit, true);
        }
        if !self.make_resident(ctx, target) {
            log::error!("location {target}: its level cannot be loaded");
            return false;
        }
        self.locs(|l| l.set_entered(target));
        self.place_party(target, Spot::Entrance(entry));
        self.chron_begin_scene(ctx);
        true
    }

    /// Makes a location resident: a resident one is used as it is; otherwise its level and scene are loaded
    /// and its scripted things constructed; then the residency limit frees the least recently used ones.
    pub(super) fn make_resident(&mut self, ctx: &mut Ctx, loc: usize) -> bool {
        let Some(state) = self.locs(|l| l.get(loc).cloned()).flatten() else {
            return false;
        };
        if state.resident() {
            self.locs(|l| l.mark_used(loc));
            return true;
        }
        if !self.load_world(ctx, loc, &state.level, &state.scene) {
            return false;
        }
        self.locs(|l| {
            l.mark_resident(loc, true);
            l.mark_used(loc);
        });
        // `session` §20: a network game's host keeps up to 11 and never frees a location a player stands in
        // or is on its way to.
        let net = self.net_host_keeps();
        while let Some(v) = self
            .locs(|l| match &net {
                Some(keep) => {
                    l.limit_victim_keeping(loc, None, vtm_mpnet::session::PLAY_RESIDENT_LIMIT, keep)
                }
                None => l.limit_victim(loc, None),
            })
            .flatten()
        {
            self.free_location(ctx, v);
            self.locs(|l| l.mark_resident(v, false));
        }
        true
    }

    /// The locations a network game's host never frees: those a slot's player stands in (the
    /// host's own included) and those a client's player is on its way to; `None` outside a hosted game.
    fn net_host_keeps(&self) -> Option<Vec<usize>> {
        if !self.live.net_host.get() {
            return None;
        }
        let (players, targets, entering) = {
            let link = self.net_link();
            let l = link.borrow();
            (
                l.host.players.keys().copied().collect::<Vec<u32>>(),
                l.host.targets.clone(),
                l.host.entering,
            )
        };
        let mut keep: Vec<usize> = targets.into_iter().map(|t| t as usize).collect();
        keep.extend(entering.map(|e| e as usize));
        {
            let st = self.live.st.borrow();
            if let Some(c) = st.chron.as_ref() {
                keep.extend(c.party_at);
            }
        }
        for p in players {
            keep.extend(self.handle.net_location_holding(p as Guid));
        }
        Some(keep)
    }

    /// Puts the world of `loc` into the live state's `running`, parking the one there. A world brought live is a new
    /// location for the presenter (its lightmap key): the level's own lightmaps are drawn with its own surfaces,
    /// not those of the world drawn before.
    pub(super) fn bring_live(&mut self, loc: usize) {
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let Some(c) = st.chron.as_mut() else { return };
            if c.live_loc == Some(loc) {
                return;
            }
            if let Some(run) = st.running.as_ref()
                && c.live_loc.is_some()
                && c.party_at == c.live_loc
            {
                st.kept_fade = Some(run.camera.fade_level());
            }
            if let (Some(old), Some(run)) = (c.live_loc, st.running.take()) {
                c.parked.insert(old, run);
            }
            st.running = c.parked.remove(&loc);
            c.live_loc = st.running.is_some().then_some(loc);
        }
        self.handle.refresh_sight();
        self.locations += 1;
    }

    /// Loads a location's level and scene as the live world, its things getting guids and their
    /// scripts (contract §7.2 steps 1–2).
    pub(super) fn load_world(
        &mut self,
        ctx: &mut Ctx,
        loc: usize,
        level: &[u8],
        scene: &[u8],
    ) -> bool {
        // §5.2: a location whose world file is in the current save folder is restored from it (m6-int-scn5), under
        // the scene it was saved with; when the location's scene name differs, the scene is then replaced as in §5.3.
        // `mp save` §3.3: a network game's client reads no world file (its locations come from the level and
        // scene files and the host's messages).
        let mut saved = if self.net_bases.is_some() {
            None
        } else {
            self.handle.read_saved_location(loc as u32)
        };
        let opens = self.handle.take_save_opens();
        self.push_opens(ctx, opens);
        let plan = saved
            .as_mut()
            .map(|w| self.scene_plan(w, loc as i32, scene));
        let scene = plan.as_ref().map_or(scene, |p| &p.build[..]);
        // `load` §5 rev 22, `npc` §1 rev 3: only a chronicle load with an empty party makes a
        // default player and reads its character file; a later entry (a `Jump`, an exit, a return, a chronicle
        // change) reads none.
        let party_empty = self
            .handle
            .rpg()
            .is_none_or(|r| r.party.members().is_empty());
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            // `camera` rev 10 §9.1: the kept level is the game camera's, that of the world the party is in
            // (not that of a world loaded resident before the party enters it, e.g. the second resident location
            // of a chronicle start, whose camera never ran a fade).
            if let Some(run) = st.running.as_ref()
                && st
                    .chron
                    .as_ref()
                    .is_some_and(|c| c.live_loc.is_some() && c.party_at == c.live_loc)
            {
                st.kept_fade = Some(run.camera.fade_level());
            }
            if let Some(c) = st.chron.as_mut()
                && let Some(old) = c.live_loc.take()
                && let Some(run) = st.running.take()
            {
                c.parked.insert(old, run);
            }
            let base = st.next_guid;
            let player = st
                .chron
                .as_ref()
                .map(|c| c.player.to_ascii_lowercase())
                .unwrap_or_default();
            let Some(install) = st.install.as_mut() else {
                return false;
            };
            let scene = (!scene.is_empty()).then_some(scene);
            let loaded = match (player.is_empty(), party_empty) {
                (true, true) => install.developer_start(level, scene, ctx.t),
                (false, true) => install.chronicle_location(level, scene, ctx.t, &player),
                (true, false) => install.location_entry(level, scene, ctx.t, None),
                (false, false) => install.location_entry(level, scene, ctx.t, Some(&player)),
            };
            let world = match loaded {
                Ok(w) => w,
                Err(e) => {
                    log::error!("location {loc} ({}): {e}", String::from_utf8_lossy(level));
                    return false;
                }
            };
            let install = &*install;
            // `saveload` rev 10 §4.2: the things restored from the world file enter in the file's order.
            let mut world = world;
            // `neutral dump` §5.3: spawn ordinals count over the whole run, so the blade trails a location's build
            // makes (numbered from 1 within the world, `load` §6.1) follow the things of their template made
            // before (O `c1/c1_fight_vienna` t 138: the knights' trails are `spawn:weapon_trail#2` … `#6` after the
            // player's `#1`).
            if saved.is_none() {
                let mut made: HashMap<String, u32> = HashMap::new();
                for t in &mut world.things {
                    if let vtm_game::world::Key::Spawn { template, ordinal } = &mut t.key {
                        *ordinal += st.spawned.get(template.as_str()).copied().unwrap_or(0);
                        let n = made.entry(template.clone()).or_insert(0);
                        *n = (*n).max(*ordinal);
                    }
                }
                for (tmpl, n) in made {
                    let c = st.spawned.entry(tmpl).or_insert(0);
                    *c = (*c).max(n);
                }
            }
            if let Some(w) = &saved {
                let order = super::saveload::restore_order(&world.things, w);
                world.reorder_things(&order);
            }
            let mut running = build_running(install, world, &self.rand, ctx.clock.game_ms() as i64);
            let party = st.chron.as_ref().map_or(0, |c| c.party);
            st.next_guid = match self.net_bases {
                // A network game's client: the scene things take the host's ids.
                Some(bases) => super::netclient::net_guids(&mut running, base, party, bases),
                // A network game's host: the scene records numbered from the counter, as the location message's
                // bases tell the clients.
                None if self.live.net_host.get() => {
                    let (next, bases) = crate::nethost::host_guids(&mut running, base, party);
                    self.live
                        .ui
                        .borrow()
                        .net
                        .borrow_mut()
                        .host
                        .bases
                        .insert(loc as u32, bases);
                    next
                }
                None => running.assign_chron_guids(base, party),
            };
            if let Some(w) = &saved {
                let mut rand = self.rand.clone();
                let next = super::saveload::apply_saved_world(
                    &self.handle,
                    &mut running,
                    install,
                    st.clips.as_mut(),
                    &mut st.spawned,
                    &mut rand,
                    w,
                    &[],
                    ctx.t,
                    st.next_guid,
                    loc as u32,
                );
                st.next_guid = next;
                running.by_guid = running
                    .guids
                    .iter()
                    .enumerate()
                    .map(|(i, &g)| (g, i))
                    .collect();
            }
            // `movement` rev 8 §9.1: the things made for the location and the things restored from its
            // saved file alike remember "outside" for every region (the states are not saved; no test, no event).
            if let Some(clips) = st.clips.as_mut() {
                level_start_motions(
                    install,
                    &mut running,
                    clips,
                    &mut self.rand,
                    saved.is_some(),
                );
            }
            // The light-style switches are process-wide (natives_codex §13.2).
            running.scene.styles = st.sys.codex.styles;
            st.running = Some(running);
            if let Some(w) = &saved {
                // `save` rev 10 §4.1: the saved description keys replace the built ones.
                super::saveload::restore_descriptions(st, &w.things);
            }
            if let Some(c) = st.chron.as_mut() {
                c.live_loc = Some(loc);
            }
        }
        // The party's player is created once, before the worlds: its start effects take their ids
        // with the first world's (natives_actor §6.2), its slot in the other worlds takes none.
        let first = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let first = st
                .chron
                .as_mut()
                .is_some_and(|c| !std::mem::replace(&mut c.party_effects, true));
            if first && let Some(run) = st.running.as_mut() {
                for &p in &run.world.party {
                    run.gone[p] = false;
                }
                // The player's starting items took their ids and the first spawn ordinals of their templates at the
                // new game (load §4.6, O `m5/newgame`: the script's `SpawnThing("broadsword")` is
                // `spawn:broadsword#2`; `neutral dump` §5.3); their things are made when the party enters.
            }
            first
        };
        self.handle.register_start_effects();
        self.handle.register_items();
        if saved.is_none() {
            self.handle.register_scene_players();
        }
        self.handle.party_location_start();
        if let Some(w) = &saved {
            let records: Vec<&vtm_formats::save::ThingRecord> = w.things.iter().collect();
            self.handle.restore_saved_actors(&records);
        }
        // `sync model` §3: a network game's client makes no brain (the AI is the host's).
        if self.net_bases.is_none() {
            self.handle.create_brains();
        }
        self.handle.preload_foley();
        // `load` §3.2 "scene sounds" (rev 23, C1 cause M14): the sector and point sounds of the scene files are
        // loaded when the location is built, also for a location made resident at a chronicle start that is entered
        // later or never (London's `L1_HAVN`, New York's `N1_DEVN`). A world restored from its file has none.
        if saved.is_none()
            && let Some(sound) = self.sound.as_ref()
        {
            let st = self.live.st.borrow();
            if let Some(run) = st.running.as_ref() {
                crate::game::load_scene_sounds(&mut sound.borrow_mut(), &run.world.scenes);
            }
        }
        // Things restored from a saved state are not brought alive; a fresh location's are.
        if saved.is_none() {
            self.handle.start_create_foleys();
        }
        if first {
            self.handle.run(|r, _| {
                for &p in &r.world.party {
                    r.gone[p] = true;
                }
            });
        }
        self.locations += 1;
        match &saved {
            // contract §7.5: the saved scripts, `restored(0)` for a world read back on re-entering its location.
            Some(w) => {
                self.script_clock(ctx);
                self.restore_world_scripts(ctx, &[], w, 0, 0);
            }
            None => self.construct_scripts(ctx),
        }
        if let Some(p) = plan
            && let Some(to) = &p.replace
        {
            self.replace_scene_with(ctx, loc, to, p.dropped > 0);
        }
        true
    }

    /// Moves the party into the world of `loc` and puts it at `spot`: the entrance place with a key (`load`
    /// §5) or next to a teleport end. Every member, in slot order, leaves the world it is in
    /// with its held items, blade trails, animation state, remembered region states and script (its brain and its
    /// item, discipline and party state are the game's, not the world's); `quests chronicle` §5.1, §5.3 Q217.
    pub(super) fn place_party(&mut self, loc: usize, spot: Spot) {
        // `quests chronicle` §5.1 rev 6: the members leaving the location left end their actions and release their
        // pets (in the worlds they are still in).
        let leaving = self
            .live
            .st
            .borrow()
            .chron
            .as_ref()
            .is_some_and(|c| c.party_at.is_some_and(|from| from != loc));
        if leaving {
            let members: Vec<Guid> = self.party_travel().members.iter().map(|m| m.0).collect();
            self.handle.members_leave_location(&members);
        }
        self.bring_live(loc);
        let travel = self.party_travel();
        let give_items = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let (Some(c), Some(install)) = (st.chron.as_mut(), st.install.as_ref()) else {
                return;
            };
            let Some(run) = st.running.as_mut() else {
                return;
            };
            let Some(&p) = run.world.party.first() else {
                return;
            };
            // The members come with the things they carry: from the worlds they were in, or, after a chronicle
            // change, from what was kept of them.
            let carried = match c.party_at {
                Some(from) if from != loc => take_party(c, None, from, &travel),
                Some(_) => None,
                None => c.carried.take(),
            };
            if let Some(carried) = carried {
                let mut rand = st.rand.clone().expect("random generator");
                put_party(
                    install,
                    run,
                    p,
                    c.party,
                    carried,
                    st.clips.as_mut(),
                    &mut rand,
                );
            }
            run.gone[p] = false;
            arrange_party(run, p, c.party, &travel);
            c.party_at = Some(loc);
            std::mem::take(&mut c.start_items).then_some(c.party)
        };
        self.place_members(spot);
        if let Some(g) = give_items {
            self.handle.give_start_items(g);
        }
    }

    /// The party as it travels: the party system's members in slot order (the party's player first when the party
    /// system does not know it yet), each with the items it holds (its inventory and its hand), and the current
    /// player.
    fn party_travel(&self) -> Travel {
        let party = self.live.st.borrow().chron.as_ref().map_or(0, |c| c.party);
        let Some(r) = self.handle.rpg() else {
            return Travel {
                members: vec![(party, Vec::new())],
                current: 0,
            };
        };
        let mut members = r.party.members();
        if party != 0 && !members.contains(&party) {
            members.insert(0, party);
        }
        let members = members
            .into_iter()
            .map(|g| {
                let mut v = r.items.inventory(g);
                v.extend(r.items.hand(g));
                (g, v)
            })
            .collect();
        Travel {
            members,
            current: r.party.current(),
        }
    }

    /// Puts the members of the running world at `spot`: the entrance place with key `entry`, or
    /// next to a teleport end: each member, in slot order, by the place-near rule of
    /// `natives thing` §4.1 around the end thing (distance 1.1 × (r_member + r_end), no flags: the first acceptable
    /// candidate, facing along it; the end's own place when none is acceptable).
    fn place_members(&mut self, spot: Spot) {
        let mut st = self.live.st.borrow_mut();
        let st = &mut *st;
        let kept_fade = st.kept_fade;
        let Some(install) = st.install.as_ref() else {
            return;
        };
        let Some(run) = st.running.as_mut() else {
            return;
        };
        let places = run.world.entrance_places().to_vec();
        let end = match spot {
            Spot::Near(g) => run.index_of(g),
            Spot::Entrance(_) => None,
        };
        // `load` §5 "Start place": member n (1-based) stands at the entrance place for (entry, order n) (O
        // `m6/party_advance2` t = 383: both members at the one place of entrance 0). Only members whose things are in
        // this world are placed.
        let members = run.world.party.clone();
        // The remembered region states of the members already in this world, as places of their sectors' lists.
        let kept: HashMap<usize, Vec<usize>> =
            members.iter().map(|&m| (m, run.region_places(m))).collect();
        for (n, &m) in members.iter().enumerate() {
            let (pos, rot, sector) = match (spot, end) {
                (Spot::Near(_), Some(e)) => {
                    let t = &run.world.things[e];
                    (t.position, t.rotation, t.sector)
                }
                (Spot::Entrance(entry), _) => match find_place(&places, entry, n as u32 + 1) {
                    Some(pl) => (
                        pl.position,
                        orient::matrix_of_rows(pl.rotation),
                        Some(pl.sector as usize),
                    ),
                    None => ([0.0; 3], orient::IDENTITY, Some(0)),
                },
                (Spot::Near(_), None) => continue,
            };
            {
                let t = &mut run.world.things[m];
                t.position = pos;
                t.rotation = rot;
                t.euler = None;
                t.sector = sector;
            }
            // `movement` §9.2 rev 16: a member placed at a location start gets its standing polygon there (the §9.2
            // ray at its place), so its first walk order searches a path from it (O `c1_stage6_newyork_end` t 251: the
            // player's `SendActorToPos` from the arrival point is refused for want of a path).
            let mt = super::move_thing(install, &run.world, m, &mut run.assets);
            run.sim.replace(m, mt);
            run.yaws[m] = run.sim.things[m].yaw;
            run.angles[m] = run.sim.things[m].angles;
            if let Some(e) = end
                && let Some((p, rot)) = crate::live::thing::near_place(run, e, m, 0.0, true)
            {
                run.sim.place(m, p);
                run.keep_rotation(m, rot, None);
                run.sync_from_sim();
            }
            // movement rev 7 §9.1: a member that changes location keeps its remembered region states, held by the
            // places of the regions in its sector's list, which now stand for the regions at those places of the new
            // sector's list; the placement tests no region.
            let places = run
                .kept_region_places
                .remove(&m)
                .unwrap_or_else(|| kept.get(&m).cloned().unwrap_or_default());
            run.set_region_places(m, &places);
        }
        let mut camera = std::mem::take(&mut run.camera);
        if matches!(spot, Spot::Near(_)) {
            camera.clear_pose();
        }
        camera.begin_location(&View::of(run, install));
        // `camera` rev 10 §9.1 (O `fade_persist.tsv`): the start keeps the fade level the game's camera had,
        // also when the location's world brings a camera of its own.
        if let Some(level) = kept_fade {
            camera.keep_fade_level(level);
        }
        run.camera = camera;
    }

    /// The scene ends (contract §7.3) with the world kept: `endscene(0, 0, exit)`, the conversation ends. `leaving`:
    /// a location change that keeps the chronicle (an exit, `Jump`, a teleport), whose world file was written first
    ///
    fn end_scene(&mut self, ctx: &mut Ctx, exit: i32, leaving: bool) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        self.script_clock(ctx);
        host.end_scene(exit);
        if let Some(c) = self.handle.conv() {
            if leaving {
                let members = self
                    .handle
                    .rpg()
                    .map(|r| r.party.members())
                    .unwrap_or_default();
                c.scene_end_leaving(&members);
            } else {
                c.scene_end();
            }
        }
        self.flush(ctx, Src::Script);
        // `startup loop` rev 17 §8: the scene's end stops a member's walk action with its stop foley.
        self.handle.scene_end_walk_stops();
        // `load` rev 24 §10: the end of the running location stops the music and the ambient loop
        // and forgets their sounds, after the scene's end handlers; no level changes (the next scene starts music or
        // ambient only from names it gives, at the stored levels).
        if let Some(sound) = self.sound.as_ref() {
            sound.borrow_mut().location_ended(ctx.events, ctx.t);
        }
        // `particles` rev 19 §2.2: every scene end empties the active emitter list, also that of a `Jump`
        // to the current location (whose world stays resident; O `c1/c1_stage1_prague` t = 847 / 848).
        if let Some(r) = self.live.st.borrow_mut().running.as_mut() {
            r.scene.particles.location_start();
        }
    }

    /// The location is written to the current save folder: the scripts' `save` callbacks (contract §7.4).
    /// The file itself belongs to the save system (M6).
    fn save_location(&mut self, ctx: &mut Ctx, loc: usize) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        self.bring_live(loc);
        let things = self.handle.run(|r, _| r.entry_order()).unwrap_or_default();
        crate::live::seq::save_world(&self.handle, &host, &things);
        self.flush(ctx, Src::Script);
        let clock = ctx.clock.state();
        let opens = self.handle.write_location(&clock);
        self.push_opens(ctx, opens);
    }

    /// Frees a resident location's world (nothing written): its things' scripts are destroyed.
    pub(super) fn free_location(&mut self, ctx: &mut Ctx, loc: usize) {
        let run = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let Some(c) = st.chron.as_mut() else { return };
            if c.live_loc == Some(loc) {
                c.live_loc = None;
                st.running.take()
            } else {
                c.parked.remove(&loc)
            }
        };
        let Some(run) = run else { return };
        if let Some(h) = self.live.host.borrow().clone() {
            for g in run.entry_order() {
                h.thing_destroyed(g);
            }
        }
        self.handle.drop_brains(&run.entry_order());
        self.flush(ctx, Src::Script);
    }

    /// The scene of the current location begins (contract §7.2 steps 3–4; `load` §10 music and ambient).
    fn chron_begin_scene(&mut self, ctx: &mut Ctx) {
        // `menus` rev 16 §2.6: what the old scene's end asked of the UI (a camera path's pane close and cursor
        // hide from a `convended` handler) comes before the scene begin's pane steps; the new scene's requests after.
        self.live
            .ui
            .borrow_mut()
            .commands
            .push(crate::live::UiCommand::SceneBegins);
        self.scene_sound(ctx);
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        self.script_clock(ctx);
        let things = self.handle.run(|r, _| r.entry_order()).unwrap_or_default();
        self.handle.build_cast();
        crate::live::seq::save_world(&self.handle, &host, &things);
        self.autosave(ctx);
        host.begin_scene(None);
        self.flush(ctx, Src::Script);
    }

    /// Replaces the location scene of a resident world: the old location scene's things go (their scripts
    /// destroyed), the new scene's things come with their scripts; the level scene's things, the party and the things
    /// created at run time stay. A scene file that does not exist leaves the old scene.
    pub(super) fn replace_scene(&mut self, ctx: &mut Ctx, loc: usize, scene: &[u8]) {
        self.replace_scene_with(ctx, loc, scene, false);
    }

    /// [`Self::replace_scene`]; `new_settings`: the world's scene settings (fog, sky, music, ambient, room type) are taken
    /// anew from its scenes, as a location built with the new scene has them (`save repair` §5: a restored world
    /// whose location-scene records were dropped gets the chronicle's scene fresh).
    pub(super) fn replace_scene_with(
        &mut self,
        ctx: &mut Ctx,
        loc: usize,
        scene: &[u8],
        new_settings: bool,
    ) {
        use vtm_game::world::Origin;
        let exists = {
            let st = self.live.st.borrow();
            st.install.as_ref().is_some_and(|i| {
                i.res
                    .open_resource(&i.fs, &Resource::Scene(scene))
                    .is_some()
            })
        };
        if !exists {
            return;
        }
        self.bring_live(loc);
        let Some(level) = self.locs(|l| l.get(loc).map(|s| s.level.clone())).flatten() else {
            return;
        };
        // §5.3 rev 8: a thing attached with `ATTACH_FLAG_AUTOREMOVE` to a thing of the old scene is removed with it,
        // also when a script spawned it (O `m5/newgame` t = 1201: Anezka's torch flame).
        let old_scene_guids: Vec<Guid> = {
            let st = self.live.st.borrow();
            st.running
                .as_ref()
                .map(|r| {
                    (0..r.world.things.len())
                        .filter(|&i| {
                            !r.gone[i] && r.world.things[i].origin == Origin::LocationScene
                        })
                        .map(|i| r.guid(i))
                        .collect()
                })
                .unwrap_or_default()
        };
        for g in old_scene_guids {
            self.handle.remove_autoremove_children(g);
        }
        let mut old = {
            let mut st = self.live.st.borrow_mut();
            match st.running.take() {
                Some(r) => r,
                None => return,
            }
        };
        // The fresh world of the level with the new scene.
        let fresh = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let Some(install) = st.install.as_mut() else {
                st.running = Some(old);
                return;
            };
            // `load` §5 rev 22: a scene change makes no default player and reads no character file.
            match install.location_entry(&level, Some(scene), ctx.t, None) {
                Ok(w) => w,
                Err(e) => {
                    log::error!("scene change of location {loc}: {e}");
                    st.running = Some(old);
                    return;
                }
            }
        };
        let gone_scripts: Vec<Guid> = (0..old.world.things.len())
            .filter(|&i| !old.gone[i] && old.world.things[i].origin == Origin::LocationScene)
            .map(|i| old.guid(i))
            .collect();
        // The new scene things, brought alive below (their `create` foley, load §4.4 rev 11).
        let mut new_guids: Vec<Guid> = Vec::new();
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let install = st.install.as_ref().expect("install");
            // New scene things in the fresh world's order; the old world keeps everything else.
            let mut run = build_running(install, fresh, &self.rand, ctx.clock.game_ms() as i64);
            let base = st.next_guid;
            st.next_guid = run.assign_guids(base);
            let new_things: Vec<usize> = (0..run.world.things.len())
                .filter(|&i| run.world.things[i].origin == Origin::LocationScene)
                .collect();
            let old_scene: Vec<usize> = (0..old.world.things.len())
                .filter(|&i| old.world.things[i].origin == Origin::LocationScene)
                .collect();
            // The old scene's things are removed: out of the world's sectors and collisions, as a thing that is gone.
            for &i in &old_scene {
                old.gone[i] = true;
                old.sim.things[i].sector = None;
                old.sim.things[i].disable_collide = true;
            }
            // The old scene's regions leave the sectors' region lists and every thing forgets its states for them,
            // without `exited`; its sector and point sounds leave the sectors' sound lists.
            let emptied = old.world.leave_location_scene();
            old.forget_regions(&old_scene);
            old.forget_regions(&emptied);
            // The new scene file first: the new things' movement state reads their scene records (track frames).
            // §5.3 rev 4: each place table of the world is replaced only when the new scene's
            // own table has a record; otherwise the table in force stays (the old location scene's).
            let mut new_scene = run.world.scenes[1].take();
            if let (Some(n), Some(o)) = (new_scene.as_mut(), old.world.scenes[1].as_ref()) {
                if n.entrance_places.is_empty() {
                    n.entrance_places = o.entrance_places.clone();
                }
                if n.conversation_places.is_empty() {
                    n.conversation_places = o.conversation_places.clone();
                }
                if n.interest_points.is_empty() {
                    n.interest_points = o.interest_points.clone();
                }
            }
            old.world.scenes[1] = new_scene;
            old.world.scene_stem = run.world.scene_stem.clone();
            old.world.scene_file = run.world.scene_file.clone();
            if new_settings {
                old.world.settings = vtm_game::world::SceneSettings::choose(&old.world.scenes);
            }
            let mut rng = self.rand.clone();
            let mut added = Vec::with_capacity(new_things.len());
            for i in new_things {
                let t = run.world.things[i].clone();
                let g = run.guids[i];
                added.push(old.add_thing(install, t, g, st.clips.as_mut(), &mut rng));
                new_guids.push(g);
            }
            // The new scene's regions enter the region lists of their sectors and its sounds
            // the sound lists, as at a location start.
            old.world.enter_location_scene(&install.codex, &added);
            st.running = Some(old);
        }
        if let Some(h) = self.live.host.borrow().clone() {
            for g in gone_scripts {
                h.thing_destroyed(g);
            }
        }
        self.handle.register_start_effects();
        self.handle.register_items();
        self.handle.register_scene_players();
        self.handle.party_scene_replaced();
        self.handle.create_brains();
        self.handle.preload_foley();
        for g in new_guids {
            self.handle.play_create_foley(g);
        }
        self.construct_scripts(ctx);
    }

    /// The chronicle change: the file read first (a failure keeps the old chronicle, §6.3), the scene ends,
    /// nothing is written, every world is freed, the chronicle scripts destroyed, the flags cleared, the new
    /// chronicle opened and started.
    fn change_chronicle(&mut self, ctx: &mut Ctx, name: &str) -> bool {
        let Some(ch) = self.read_chronicle(name) else {
            log::error!("chronicle {name} cannot be loaded; the running chronicle stays");
            return false;
        };
        self.end_scene(ctx, -1, false);
        // `camera` rev 10 §9.1 (O `fade_persist.tsv`: grey 36 on every frame after the chronicle change of
        // `m5/quest_chronicle` t 1311): the fade level of the game's camera is kept across the chronicle change.
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            if let Some(run) = st.running.as_ref() {
                st.kept_fade = Some(run.camera.fade_level());
            }
        }
        // §6.2: the party is not replaced; its members and what they carry leave the old worlds before they are freed.
        let travel = self.party_travel();
        let members: Vec<Guid> = travel.members.iter().map(|m| m.0).collect();
        self.handle.members_leave_location(&members);
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            if let Some(c) = st.chron.as_mut()
                && let Some(at) = c.party_at
            {
                let live = c.live_loc.zip(st.running.as_mut());
                c.carried = take_party(c, live, at, &travel);
            }
        }
        let resident = self.locs(|l| l.resident()).unwrap_or_default();
        for i in resident {
            self.free_location(ctx, i);
        }
        let leftovers: Vec<usize> = self
            .live
            .st
            .borrow()
            .chron
            .as_ref()
            .map(|c| c.parked.keys().copied().collect())
            .unwrap_or_default();
        for i in leftovers {
            self.free_location(ctx, i);
        }
        if let Some(h) = self.live.host.borrow().clone() {
            h.clear_chronicle();
        }
        {
            let mut st = self.live.st.borrow_mut();
            st.sys.seq.flags.clear_all();
            // The quest log is emptied, not announced.
            st.sys.misc.quest = Default::default();
        }
        self.open_chronicle(name, &ch);
        // Rev 5 §6.2 (O `m5/quest_chronicle` `level_loaded.14`): the message box is emptied when the new chronicle is
        // loaded, after the old scene's end (the lines its end handlers wrote go too) and before the start location
        // is entered; the quest button's flash stopped with the quest log above.
        vtm_game::services::codex::MessageLog::clear(&self.handle);
        // §6.2: the current save folder has been emptied (no location of the old chronicle keeps its state).
        self.handle.clear_current_saves();
        self.chron_start(ctx)
    }

    /// The end of the frame (natives_seq §1.4): the scene changes of resident locations, then the location or
    /// chronicle request. Returns the location event when a scene began.
    pub(super) fn chron_end_frame(&mut self, ctx: &mut Ctx) -> Option<(LocationRequest, bool)> {
        self.teleport_work(ctx);
        let changes = self.locs(|l| l.take_scene_changes())?;
        for loc in changes {
            let state = self.locs(|l| l.get(loc).cloned()).flatten();
            if let Some(s) = state
                && s.resident()
            {
                let cur = self.locs(|l| l.current()).flatten();
                self.replace_scene(ctx, loc, &s.scene);
                if let Some(c) = cur {
                    self.bring_live(c);
                }
            }
            self.locs(|l| l.scene_change_done(loc));
        }
        let before = self.locs(|l| l.current()).flatten();
        let (entered, target) = match self.locs(|l| l.take_request()).flatten()? {
            LocRequest::Jump { loc, entry } => (self.enter(ctx, loc, entry, -1), Some(loc)),
            LocRequest::TakeExit { loc, exit } => {
                let to = self
                    .locs(|l| {
                        l.get(loc)
                            .and_then(|s| s.exits.get(exit))
                            .and_then(|x| x.to)
                    })
                    .flatten();
                match to {
                    Some((dest, entry)) => (self.enter(ctx, dest, entry, exit as i32), Some(dest)),
                    None => (false, None),
                }
            }
            LocRequest::ChangeChronicle { name } => (
                self.change_chronicle(ctx, &String::from_utf8_lossy(&name)),
                None,
            ),
            LocRequest::Teleport { slot, to_place } => self.teleport(ctx, slot, to_place),
            other => {
                log::warn!("location request {other:?}: not built in this build");
                (false, None)
            }
        };
        // A location entered again while it is the current one keeps its world and gives no location event (O:
        // `m5/newgame` t = 1201 `Jump("Convent", 0)`, `m5/specmaint3_probe` t = 56: no `level_loaded`); its scene
        // still begins (the HUD opens).
        if !entered {
            return None;
        }
        let event = !(target.is_some() && target == before);
        let st = self.live.st.borrow();
        let run = st.running.as_ref()?;
        Some((
            LocationRequest::SceneChange {
                level: run.world.level_stem.clone(),
                // `load` rev 16 §2 item 3, §10 caption (O `m5/quest_chronicle` `scn_c_smyd`): a location
                // left without a location scene (its file does not exist) shows no caption; the missing file's name
                // is not looked up.
                scene: run
                    .world
                    .scene_stem
                    .clone()
                    .filter(|_| run.world.scenes[1].is_some())
                    .unwrap_or_default(),
            },
            event,
        ))
    }

    /// The teleport work of the frame: the place ends of teleports whose portal location
    /// is not the current one are made there (the location made resident for it; `live::teleport::TELEPORT_LIMIT`),
    /// then the saved states of the locations the teleports changed are written to the current save folder.
    fn teleport_work(&mut self, ctx: &mut Ctx) {
        let work = self.handle.take_teleport_work();
        if work.place_ends.is_empty() && work.writes.is_empty() && work.removals.is_empty() {
            return;
        }
        let cur = self.locs(|l| l.current()).flatten();
        let mut writes = work.writes;
        // §6.6 rev 5: an end in a location that is not resident is removed there after the location is made
        // resident (loaded from its saved state); only a location that can be neither found nor loaded keeps it.
        for &(loc, thing) in &work.removals {
            if !self.make_resident(ctx, loc) {
                log::info!("teleport end {thing}: location {loc} cannot be loaded, kept");
                continue;
            }
            self.bring_live(loc);
            self.handle.teleport_remove_here(thing);
            writes.push(loc);
        }
        if let Some(c) = cur {
            self.bring_live(c);
        }
        for p in &work.place_ends {
            let resident = self.make_resident(ctx, p.loc);
            if resident {
                self.bring_live(p.loc);
            }
            self.handle.teleport_place_end(p, resident);
            if let Some(c) = cur {
                self.bring_live(c);
            }
            writes.push(p.loc);
        }
        // Removals made while placing are written too.
        writes.extend(self.handle.take_teleport_work().writes);
        writes.sort_unstable();
        writes.dedup();
        for loc in writes {
            if self.locs(|l| l.get(loc).is_some_and(|s| s.resident())) != Some(true) {
                continue;
            }
            // Rev 5: the ordinary world write, the scripts' `save(0)` first.
            self.save_location(ctx, loc);
        }
        if let Some(c) = cur {
            self.bring_live(c);
        }
    }

    /// Whether thing `g` exists in the resident world of `loc`.
    fn thing_in_world(&self, loc: usize, g: Guid) -> bool {
        let st = self.live.st.borrow();
        let Some(c) = st.chron.as_ref() else {
            return false;
        };
        let world = if c.live_loc == Some(loc) {
            st.running.as_ref()
        } else {
            c.parked.get(&loc)
        };
        world.is_some_and(|w| w.index_of(g).is_some())
    }

    /// The use of a teleport end, carried out at the end of the frame: a location change
    /// as for `Jump` (`quests chronicle` §5.1: the location left is written, its scene ends, the target end's
    /// location becomes the current one, also when it is the same, its scene begins and the automatic save is
    /// written), with the party next to the target end instead of on an entrance place. After the arrival of a use
    /// from the place end its caster end is removed and its slot freed (by the flags). When the target location cannot
    /// be entered nothing happens; when the target end no longer exists the teleport's ends are removed, its slot is
    /// freed and the party does not move. Returns whether a location was entered and which.
    fn teleport(&mut self, ctx: &mut Ctx, slot: usize, to_place: bool) -> (bool, Option<usize>) {
        // Rev 5: the record of the end used, in use or freed.
        let Some(rec) = self.handle.teleport_record(slot) else {
            return (false, None);
        };
        let (loc, end) = if to_place {
            (rec.dest_loc, rec.dest_thing)
        } else {
            (rec.src_loc, rec.src_thing)
        };
        let n = self.locs(|l| l.len()).unwrap_or(0);
        let Some(loc) = usize::try_from(loc).ok().filter(|&l| l < n) else {
            return (false, None);
        };
        // Rev 5: the current location is written first, then the target end's location is made resident
        // (nothing more happens when that fails), then the target end is checked, and only then the scene ends.
        let cur = self.locs(|l| l.current()).flatten();
        if let Some(c) = cur {
            self.save_location(ctx, c);
        }
        let resident = self.make_resident(ctx, loc);
        if let Some(c) = cur {
            self.bring_live(c);
        }
        if !resident {
            log::warn!("teleport slot {slot}: location {loc} cannot be entered");
            return (false, None);
        }
        if end == 0 || !self.thing_in_world(loc, end) {
            log::info!("teleport slot {slot}: its target end {end} no longer exists");
            self.handle.teleport_failed(slot);
            self.teleport_work(ctx);
            return (false, None);
        }
        if cur.is_some() {
            self.end_scene(ctx, -1, true);
        }
        self.locs(|l| l.set_entered(loc));
        self.place_party(loc, Spot::Near(end));
        self.handle.after_teleport_use(slot);
        self.teleport_work(ctx);
        self.chron_begin_scene(ctx);
        (true, Some(loc))
    }

    /// Leaves the chronicle (return to the main menu, quit): every world other than the current one is freed.
    pub(super) fn chron_leave(&mut self, ctx: &mut Ctx) {
        if ctx.requests.shutting_down {
            self.quit_ends_effects(ctx);
        }
        {
            let mut st = self.live.st.borrow_mut();
            if let Some(run) = st.running.as_ref() {
                st.kept_fade = Some(run.camera.fade_level());
            }
        }
        let parked: Vec<usize> = self
            .live
            .st
            .borrow()
            .chron
            .as_ref()
            .map(|c| c.parked.keys().copied().collect())
            .unwrap_or_default();
        for i in parked {
            self.free_location(ctx, i);
        }
        if let Some(h) = self.live.host.borrow().clone() {
            h.clear_chronicle();
        }
        self.live.st.borrow_mut().chron = None;
        // `startup loop` rev 7 §8: the return keeps the save slots and empties the current save folder (O
        // `m3/m34_scn_probe` `quit`: `__Current__/location_0.nsw` is gone, `sp0` stays). Rev 9: the quit leaves
        // the current save folder as it is (it is emptied at the next start).
        // A network game's client leaves the save folders as they are.
        if !ctx.requests.shutting_down && !self.net_client() {
            self.handle.clear_current_saves();
        }
    }
}

/// The lines of a chronicle-kind resource.
fn chronicle_lines(h: &Handle, r: &Resource<'_>) -> Option<Vec<Vec<u8>>> {
    let lines = {
        let st = h.0.st.borrow();
        let i = st.install.as_ref()?;
        i.res
            .open_resource(&i.fs, r)
            .map(|mut o| read_lines_max(&mut o.stream, LINE_MAX))
    };
    // `session` rev 10 §17, §18.3: a network game's chronicle load shows its reads in the `files` stream.
    if h.0.net_chronicle_opens.get() {
        let (name, ext) = match r {
            Resource::Chronicle(n) => (*n, "nsc"),
            Resource::Manifest(n) => (*n, "nmf"),
            Resource::SceneList(n) => (*n, "nss"),
            Resource::StorytellerList(n) => (*n, "nst"),
            _ => (&b""[..], ""),
        };
        if !ext.is_empty() {
            // The resource's own extension replaces the name's (`formats/archive` requests).
            let base = String::from_utf8_lossy(name).to_ascii_lowercase();
            let stem = base.rsplit_once('.').map_or(base.as_str(), |(s, _)| s);
            let path = format!("chronicles/{stem}.{ext}");
            h.0.saves.borrow_mut().log_open('r', lines.is_some(), path);
        }
    }
    lines
}

/// Reads and parses a chronicle file; `None` when missing or without an accepted location.
pub(crate) fn read_chronicle(h: &Handle, name: &str) -> Option<Chronicle> {
    let lines = chronicle_lines(h, &Resource::Chronicle(name.as_bytes()))?;
    Chronicle::parse(&lines).ok()
}

/// The manifest of a chronicle: string, voice and episode text tables, player and speaker
/// names. A missing manifest loads nothing.
fn read_manifest(h: &Handle, ch: &Chronicle) {
    let name = ch.metafile.clone().unwrap_or_default();
    read_manifest_named(h, &name);
}

/// The manifest of the given name ([`read_manifest`]).
fn read_manifest_named(h: &Handle, name: &[u8]) {
    let Some(lines) = chronicle_lines(h, &Resource::Manifest(name)) else {
        return;
    };
    let m = Manifest::parse(&lines);
    // strings §6.1: a manifest load begins, every episode text is discarded.
    h.begin_episode_texts();
    for r in &m.records {
        match r {
            Record::Nls(n) => {
                let st = h.0.st.borrow();
                let Some(i) = st.install.as_ref() else {
                    continue;
                };
                let mut tables = h.0.strings.borrow_mut();
                let tables = tables.get_or_insert_with(Default::default);
                tables.request(n, |id| {
                    let mut o = i.res.open_resource(&i.fs, &Resource::StringTable(id))?;
                    Some(read_lines_max(&mut o.stream, 1023))
                });
            }
            Record::Nvo(n) => {
                let mut st = h.0.st.borrow_mut();
                let st = &mut *st;
                let Some(i) = st.install.as_ref() else {
                    continue;
                };
                st.voices.request(n, |id| {
                    let mut o = i.res.open_resource(&i.fs, &Resource::VoiceTable(id))?;
                    Some(read_lines_max(&mut o.stream, 1023))
                });
            }
            Record::Ntx(n) => {
                // Episode texts: the file of the `NTX` line joins the current set.
                let bytes = {
                    let st = h.0.st.borrow();
                    st.install.as_ref().and_then(|i| {
                        let mut o = i.res.open_resource(&i.fs, &Resource::StringTable(n))?;
                        Some(crate::data::read_all(&mut o.stream))
                    })
                };
                if let Some(b) = bytes {
                    h.add_episode_texts(&b);
                }
            }
            // `manifest` §8, `storyteller` §12: the storyteller's scene list (a missing file
            // leaves it empty) and the quick list's marks.
            Record::Nss(n) => {
                let lines = chronicle_lines(h, &Resource::SceneList(n)).unwrap_or_default();
                h.0.st.borrow_mut().storyteller.scenes.read(&lines);
            }
            Record::Nst(n) => {
                if let Some(lines) = chronicle_lines(h, &Resource::StorytellerList(n)) {
                    let list = vtm_formats::chronicle::storyteller::ThingList::parse(&lines);
                    h.0.st.borrow_mut().storyteller.short =
                        list.names.iter().map(|n| n.to_ascii_lowercase()).collect();
                }
            }
            _ => {}
        }
    }
    let mut st = h.0.st.borrow_mut();
    if let Some(c) = st.chron.as_mut() {
        c.speaker = m.speaker().map(<[u8]>::to_vec).unwrap_or_default();
        // The manifest's starting character is made only for an empty party.
        if c.party == 0 {
            c.player = m.player().map(<[u8]>::to_vec).unwrap_or_default();
        }
    }
}

/// Sets up a chronicle that was read: its locations, flag word,
/// portal and revive places, manifest and chronicle scripts (contract §3.3).
pub(crate) fn open_chronicle(h: &Handle, name: &str, ch: &Chronicle) {
    {
        let mut st = h.0.st.borrow_mut();
        let party = st.chron.as_ref().map_or(0, |c| c.party);
        // A chronicle change keeps the party: its player keeps its template, its start
        // effects and the things it carries; the new manifest's `PLAYER` names no new starting character.
        let (player, party_effects, carried) = match st.chron.take() {
            Some(c) if party != 0 => (c.player, c.party_effects, c.carried),
            _ => (Vec::new(), false, None),
        };
        st.chron = Some(Chron {
            stem: stem(name),
            locs: Locations::from_chronicle(ch),
            flag_word: ch.flag_word() as i32,
            party,
            player,
            party_effects,
            carried,
            section: Some(vtm_game::save::write::section_from_chronicle(
                name.as_bytes(),
                ch,
            )),
            ..Chron::default()
        });
        let portal = ch.portal_place();
        let revive = ch.revive_place();
        st.sys.seq.portal = (portal.location as i32, portal.entry);
        st.sys.seq.revive = (revive.location as i32, revive.entry);
        st.sys.seq.location_flags = None;
        // natives_seq §6.6 rev 4: entering a chronicle clears every teleport record.
        st.sys.seq.teleports.clear();
        st.sys.seq.teleport_work = Default::default();
    }
    read_manifest(h, ch);
    if let Some(host) = h.0.host.borrow().clone() {
        let classes: Vec<String> = ch
            .scripts
            .iter()
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect();
        let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        host.load_chronicle(&refs);
    }
}

/// The chronicle of a forming network game: hosting begins with the
/// whole chronicle load a chronicle change makes for its new chronicle (`chronicle` §6,
/// `quests chronicle` §6.2): the previous chronicle is dropped, the chronicle flags and the quest log are
/// emptied, the file's locations, exits, flags, portal and revive places are read, its chronicle scripts created and
/// its manifest read with its string tables and storyteller lists; no default player is made and no location is
/// entered. A client that joins loads the advertised chronicle the same way. False (and no chronicle) when the file
/// does not load.
pub(crate) fn forming_chronicle_load(h: &Handle, chronicle: &[u8]) -> bool {
    h.0.net_chronicle_opens.set(true);
    let ok = forming_chronicle_load_logged(h, chronicle);
    h.0.net_chronicle_opens.set(false);
    ok
}

fn forming_chronicle_load_logged(h: &Handle, chronicle: &[u8]) -> bool {
    forming_chronicle_drop(h);
    let mut file = String::from_utf8_lossy(chronicle).into_owned();
    if !file.to_ascii_lowercase().ends_with(".nsc") {
        file.push_str(".nsc");
    }
    let Some(ch) = read_chronicle(h, &file) else {
        log::warn!("network game: chronicle {file} cannot be loaded");
        return false;
    };
    {
        let mut st = h.0.st.borrow_mut();
        st.sys.seq.flags.clear_all();
        st.sys.misc.quest = Default::default();
        st.chron = None;
    }
    open_chronicle(h, &file, &ch);
    if let Some(c) = h.0.st.borrow_mut().chron.as_mut() {
        c.forming = true;
    }
    true
}

/// Load Saved of a network game (`mp save` rev 4 §5.1 step 1, §5.2, Q2936's scripts half
/// withdrawn): the chronicle of the saved game is loaded from the slot's main file and its state restored there, the
/// only load of the chronicle for that game (the Start reads nothing of the save). The chronicle file itself is not
/// read (O `mp3s_fromsave`: the main file, the manifest and its list are read at the Load): the locations with their
/// saved flags, scene names and exits (none resident), the chronicle flag word, portal and revive places come from the
/// main file's chronicle section, the manifest is the one it names; the chronicle flags, the quest log and the
/// teleport records are restored; the chronicle scripts the save names are made (as a chronicle load makes them,
/// zero arguments) and each gets `restore(1)` over its saved bytes, then they get `restored(1)`.
/// The forming game's chronicle is dropped first; no location is entered.
pub(crate) fn saved_chronicle_load(h: &Handle, main: &vtm_formats::save::MainFile) -> bool {
    h.0.net_chronicle_opens.set(true);
    let ok = saved_chronicle_load_logged(h, main);
    h.0.net_chronicle_opens.set(false);
    ok
}

fn saved_chronicle_load_logged(h: &Handle, main: &vtm_formats::save::MainFile) -> bool {
    forming_chronicle_drop(h);
    let name = String::from_utf8_lossy(main.chronicle.file.text()).into_owned();
    if name.is_empty() || main.chronicle.locations.is_empty() {
        log::warn!("network game: the saved game names no chronicle");
        return false;
    }
    let (locs, _) = vtm_game::save::restore::saved_locations(&main.chronicle);
    {
        let mut st = h.0.st.borrow_mut();
        let st = &mut *st;
        st.sys.seq.flags.clear_all();
        st.sys.misc.quest = Default::default();
        st.chron = Some(Chron {
            stem: stem(&name),
            locs,
            flag_word: main.chronicle.flags as i32,
            section: Some(main.chronicle.clone()),
            forming: true,
            ..Chron::default()
        });
        st.sys.seq.portal = main.chronicle.portal;
        st.sys.seq.revive = main.chronicle.revive;
        st.sys.seq.location_flags = None;
        // `save` §3.6: the teleport records as saved.
        st.sys.seq.teleports.restore(&main.teleporters);
        st.sys.seq.teleport_work = Default::default();
        for bit in 0..1024usize {
            let on = main.flag_bits[bit / 32] & (1 << (bit % 32)) != 0;
            st.sys.seq.flags.set(bit, on);
        }
    }
    read_manifest_named(h, main.chronicle.manifest.text());
    let log = crate::live::save::quest_log(&main.quests);
    h.with_quests(|q, host| q.restore(host, &log));
    if let Some(host) = h.0.host.borrow().clone() {
        let classes: Vec<String> = main
            .chronicle_scripts
            .iter()
            .map(|c| String::from_utf8_lossy(c.class.text()).into_owned())
            .collect();
        let refs: Vec<&str> = classes.iter().map(String::as_str).collect();
        let made = host.load_chronicle(&refs);
        // The made instances in the save's order (a class that is missing takes no slot).
        let mut saved = main.chronicle_scripts.iter();
        for id in made {
            let class = host
                .instance(id)
                .map(|i| i.class.clone())
                .unwrap_or_default();
            let Some(rec) = saved.find(|c| c.class.text().eq_ignore_ascii_case(class.as_bytes()))
            else {
                continue;
            };
            h.st().sys.seq.stream.open_read(rec.block.data.clone());
            host.deliver(&vtm_script::events::Event {
                callback: vtm_script::events::Callback::Restore,
                target: vtm_script::events::Target::Instance(id),
                args: vec![vtm_script::events::Arg::Int(1)],
            });
            let _ = h.st().sys.seq.stream.close();
        }
        host.deliver(&vtm_script::events::Event {
            callback: vtm_script::events::Callback::Restored,
            target: vtm_script::events::Target::Chron,
            args: vec![vtm_script::events::Arg::Int(1)],
        });
    }
    true
}

/// The forming game's chronicle is dropped (`mp screens` rev 4 §8.3 step 4: when the session closes; the
/// dump's `chronicle` field is null again): its chronicle scripts are destroyed and the chronicle state freed. A
/// chronicle with a running location (a game in play) is the game's leave's to drop.
pub(crate) fn forming_chronicle_drop(h: &Handle) {
    let forming = {
        let st = h.0.st.borrow();
        st.running.is_none() && st.chron.as_ref().is_some_and(|c| c.forming)
    };
    if !forming {
        return;
    }
    if let Some(host) = h.0.host.borrow().clone() {
        host.clear_chronicle();
    }
    h.0.st.borrow_mut().chron = None;
}

impl super::WorldGame {
    /// `startup loop` rev 10 §8: the shutdown
    /// tears the worlds down; their things are removed in the update order (the most recently entered first,
    /// `saveload` §4.2), and removing an actor ends every effect it carries but the persistent ones, oldest
    /// first, each ended effect's script getting its end callback, whose natives run in the `quit` tick. No other
    /// script callback runs and nothing is saved. (The things themselves are dropped with the worlds.)
    /// Rev 12: the scene's end has taken the party's members out of the running world before the
    /// teardown, with every thing still attached to them (their blade trails), so their effects do not end (O
    /// `c1/c1_disc_vienna`, `c1/c1_disc_prague2` t 1006, `m6/hud_probe` t 446); the world of **every resident
    /// location** is torn down, in the chronicle's location order (the running one in its place in that order).
    /// Rev 13 / 14: in the running world the scene's things go first (scene record order), then the
    /// other things in the update order; each is removed (its auto-remove children only marked), its effects end, and
    /// it is deleted before the next one.
    fn quit_ends_effects(&mut self, ctx: &mut Ctx) {
        let Some(rpg) = self.handle.rpg() else {
            return;
        };
        let members: Vec<i32> = rpg.party.members();
        // The teardown order of a world without the members and the things attached to them (rev 14, Q1450): the
        // scene's things first, in the scene files' record order, then every other thing in the update order, most
        // recent first.
        let teardown = |r: &mut super::Running| -> Vec<i32> {
            let in_party: Vec<usize> = members.iter().filter_map(|&g| r.index_of(g)).collect();
            let attached: Vec<i32> = r
                .trails_mut()
                .iter()
                .filter(|(_, w)| in_party.contains(w))
                .map(|&(t, _)| t)
                .collect::<Vec<usize>>()
                .into_iter()
                .map(|t| r.guid(t))
                .collect();
            use vtm_game::world::Origin;
            let scene: Vec<i32> = (0..r.world.things.len())
                .filter(|&i| {
                    !r.gone[i]
                        && matches!(
                            r.world.things[i].origin,
                            Origin::LevelScene | Origin::LocationScene
                        )
                })
                .map(|i| r.guid(i))
                .collect();
            let mut o = r.entry_order();
            o.retain(|g| !scene.contains(g));
            o.reverse();
            let mut o: Vec<i32> = scene.into_iter().chain(o).collect();
            o.retain(|g| !members.contains(g) && !attached.contains(g));
            o
        };
        // The orders of the worlds, and which of them is the running world's.
        let (orders, live_index): (Vec<Vec<i32>>, Option<usize>) = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            match st.chron.as_mut() {
                Some(c) => {
                    let mut locs: Vec<usize> = c.parked.keys().copied().collect();
                    locs.extend(c.live_loc);
                    locs.sort_unstable();
                    locs.dedup();
                    let live_loc = c.live_loc;
                    let mut live_index = None;
                    let mut orders = Vec::new();
                    for l in locs {
                        let order = if Some(l) == live_loc {
                            let o = st.running.as_mut().map(&teardown);
                            if o.is_some() {
                                live_index = Some(orders.len());
                            }
                            o
                        } else {
                            c.parked.get_mut(&l).map(&teardown)
                        };
                        orders.extend(order);
                    }
                    (orders, live_index)
                }
                None => {
                    let o: Vec<Vec<i32>> = st.running.as_mut().map(teardown).into_iter().collect();
                    let live = (!o.is_empty()).then_some(0);
                    (o, live)
                }
            }
        };
        for (n, order) in orders.into_iter().enumerate() {
            let running = Some(n) == live_index;
            for g in order {
                // `startup loop` rev 13 / 14 §8: each thing of the running world is removed
                // (its auto-remove children only marked), then an actor's effects end with their `effectended`, then
                // it is deleted before the next thing; a deleted thing is skipped (a `Remove` on it from an effect's
                // end is false on no thing, one on a thing only marked is true). A resident location that is not
                // running ends its actors' effects as before (no golden shows one).
                if running {
                    if self.handle.on(g, |_, _, _| ()).is_none() {
                        continue;
                    }
                    self.handle.teardown_mark(g);
                }
                rpg.disc.end_all_effects(&self.handle, g, true);
                if running {
                    self.handle.teardown_delete(g);
                }
            }
        }
        self.flush(ctx, Src::Script);
    }
}

/// Takes the travelling members (slot order) out of the worlds they are in (`quests chronicle` §5.3 Q217: every
/// member is taken out of the world when the party leaves a location): the party's player from the world of `from`,
/// each further member from that world or, when it is not there, from the other world that holds it (`live`: the
/// running world and its location, when it is one of them). `None` when no member was found.
fn take_party(
    c: &mut Chron,
    mut live: Option<(usize, &mut Running)>,
    from: usize,
    travel: &Travel,
) -> Option<Carried> {
    let party = c.party;
    let mut locs = vec![from];
    locs.extend(c.parked.keys().copied().filter(|&l| l != from));
    if let Some((l, _)) = &live
        && *l != from
    {
        locs.push(*l);
    }
    let mut members = Vec::new();
    for (g, held) in &travel.members {
        let player = *g == party;
        for &l in &locs {
            if player && l != from {
                break;
            }
            let world = match &mut live {
                Some((ll, r)) if *ll == l => Some(&mut **r),
                _ => c.parked.get_mut(&l),
            };
            if let Some(m) = world.and_then(|w| take_member(w, *g, held, player)) {
                members.push(m);
                break;
            }
        }
    }
    (!members.is_empty()).then_some(Carried { members })
}

/// Takes one party member and the things it carries out of a world: its held items (whose records are in that world)
/// and its blade trails. They are marked gone there. The party's player
/// (`player`) leaves its slot in the world's member list (the slot of the default player, marked gone); another
/// member leaves the list, and from then on it belongs to no scene (§5.3 Q217: a member that changed location stays
/// at a scene replacement). `None` when the member is not in that world.
pub(crate) fn take_member(
    old: &mut Running,
    g: Guid,
    held: &[Guid],
    player: bool,
) -> Option<Member> {
    use vtm_game::world::Origin;
    let oi = old.index_of(g)?;
    let mut thing = old.world.things[oi].clone();
    let region_places = old.region_places(oi);
    let anim = old.anims[oi].take();
    let script = old.scripts[oi].take();
    let head = old.heads.remove(&oi);
    old.gone[oi] = true;
    if !player {
        old.world.party.retain(|&m| m != oi);
        if matches!(thing.origin, Origin::LevelScene | Origin::LocationScene) {
            thing.origin = Origin::Spawned;
        }
    }
    let mut things = Vec::new();
    for &h in held {
        if let Some(&ti) = old.by_guid.get(&h) {
            things.push((h, old.world.things[ti].clone(), false));
            old.gone[ti] = true;
        }
    }
    let mut kept = Vec::new();
    for (t, w) in std::mem::take(old.trails_mut()) {
        if w == oi {
            things.push((old.guid(t), old.world.things[t].clone(), true));
            old.gone[t] = true;
        } else {
            kept.push((t, w));
        }
    }
    *old.trails_mut() = kept;
    Some(Member {
        guid: g,
        thing,
        anim,
        things,
        region_places,
        script,
        head,
    })
}

/// Puts the carried members into a world, in slot order: the party's player (`party`) into the world's party slot
/// `p`, every other member into the thing it had in this world before (a return to a location it was taken out of:
/// no second thing) or else into a new thing of this world with its guid. See [`put_member`].
fn put_party(
    install: &vtm_game::world::Install,
    run: &mut Running,
    p: usize,
    party: Guid,
    carried: Carried,
    mut clips: Option<&mut vtm_game::anim::clip::ClipLibrary<super::InstallClips>>,
    rand: &mut super::SharedRand,
) {
    for m in carried.members {
        let (ti, wielded) = if m.guid == party {
            (p, run.world.things[p].wielded.clone())
        } else {
            match run.by_guid.get(&m.guid).copied() {
                Some(ti) => (ti, run.world.things[ti].wielded.clone()),
                None => {
                    // The record's sector is one of the world left: the thing enters this world in no sector, and
                    // its place and sector are given when the party is placed.
                    let mut t = m.thing.clone();
                    t.sector = None;
                    let wielded = t.wielded.clone();
                    (run.add_thing(install, t, m.guid, None, rand), wielded)
                }
            }
        };
        put_member(install, run, ti, wielded, m, clips.as_deref_mut(), rand);
    }
}

/// Puts a member (into thing `ti` of the world, which wielded `wielded` before) and the things it carries into a
/// world: held items stay out of the world, blade trails follow the member. The member keeps its animation state
/// (the same thing moves, `load` §6.1: its trail goes with it and follows its drawn pose); only a member that comes
/// without one and whose wielded weapon differs from the thing's asks for the standard motion (animation §9.1 step
/// 1). `animation` §9.3 chooses the standard motion "when the weapon changes" and "at the level start",
/// which concerns the scene things taking their standard motion when the scene begins; a carried member is no scene
/// thing of the new location and keeps its weapon, so with its animation it requests nothing (checked by m7-fix-f;
/// the goldens keep its idle frame and action-layer pose through the change, `m5/quest_chronicle`).
pub(crate) fn put_member(
    install: &vtm_game::world::Install,
    run: &mut Running,
    ti: usize,
    wielded: Option<String>,
    m: Member,
    clips: Option<&mut vtm_game::anim::clip::ClipLibrary<super::InstallClips>>,
    rand: &mut super::SharedRand,
) {
    run.world.things[ti] = m.thing;
    run.gone[ti] = false;
    run.kept_region_places.insert(ti, m.region_places);
    let kept_anim = m.anim.is_some();
    if let Some(a) = m.anim {
        run.anims[ti] = Some(a);
    }
    if m.script.is_some() {
        run.scripts[ti] = m.script;
    }
    if let Some(h) = m.head {
        run.heads.insert(ti, h);
    }
    for (g, rec, trail) in m.things {
        let t = match run.by_guid.get(&g) {
            Some(&t) => {
                run.world.things[t] = rec;
                t
            }
            None => run.add_thing(install, rec, g, None, rand),
        };
        if trail {
            run.gone[t] = false;
            run.trails_mut().push((t, ti));
        } else {
            run.gone[t] = true;
            let s = &mut run.sim.things[t];
            s.sector = None;
            s.disable_collide = true;
        }
    }
    if !kept_anim
        && run.world.things[ti].wielded != wielded
        && let Some(clips) = clips
    {
        super::request_standard(install, run, ti, clips, rand);
    }
}

/// The world's member list after the party entered it: the
/// travelling members in slot order (the party's player in slot `p`), then any other thing the list held; the
/// party's current player becomes the world's controlled character.
fn arrange_party(run: &mut Running, p: usize, party: Guid, travel: &Travel) {
    let mut order: Vec<usize> = Vec::with_capacity(run.world.party.len());
    for (g, _) in &travel.members {
        let ti = if *g == party {
            Some(p)
        } else {
            run.index_of(*g)
        };
        if let Some(ti) = ti
            && !order.contains(&ti)
        {
            order.push(ti);
        }
    }
    if !order.contains(&p) {
        order.insert(0, p);
    }
    for &m in &run.world.party {
        if !order.contains(&m) {
            order.push(m);
        }
    }
    run.world.party = order;
    if travel.current != 0
        && run
            .index_of(travel.current)
            .is_some_and(|i| run.world.party.contains(&i))
    {
        run.current = travel.current;
    }
}
