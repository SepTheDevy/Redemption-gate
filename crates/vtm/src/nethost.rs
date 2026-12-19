//! The running game as the host of a network game (`session` part 2 for the host, `sync model`,
//! `messages thing`): the session's [`HostPlayWorld`] over the engine's live world.
//!
//! The session runs in the UI's update (the lobby screen's update, then the play update of the status bar); the world
//! is the game's live state, reached through its [`Handle`]. What the session asks and the game can answer at once is
//! answered from the live state (the locations, their scene records and things, places, the placement of a client's
//! player, the action requests); what needs the game's frame (the host's own location change, a location made
//! resident) is queued on the link ([`HostCmd`]) and carried out by the game ([`crate::game`]'s network host). The
//! game's frame in turn finds what changed in the live location (walk starts and stops, things created and removed)
//! and queues the messages on the link, which the session drains at its next update ([`HostPlayWorld::take_out`]).
//!
//! With no hosted game in play nothing here runs: single player is untouched.

use vtm_formats::chronicle::Chronicle;
use vtm_game::world::{Install, Key, Origin, orient};
use vtm_mpnet::msg::JoinRequest;
use vtm_mpnet::packet::Msg;
use vtm_mpnet::play_msg::{ActionRequest, Create, Field, Place, Placement, action, sector_word};
use vtm_mpnet::session::{BuiltPlayer, HostPlayWorld, HostWorld, Out, PlaceRecord, Request, To};
use vtm_script::bridge::Guid;
use vtm_script::events::{Arg, Callback, Event, Target};

use crate::game::Running;
use crate::live::Handle;
use crate::netplay::{HostCmd, NetLink};

/// Thing types of actors.
fn is_actor_type(t: i32) -> bool {
    t == 0 || t == 7
}

/// `THING_FLAG_NONETSYNC`: never described to clients.
pub const NONETSYNC: u32 = 0x100;

/// The scene record of a thing: (list, record) — list 0 the level scene, 1 the location scene.
pub(crate) fn scene_record(t: &vtm_game::world::Thing) -> Option<(u8, u32)> {
    let list = match t.origin {
        Origin::LevelScene => 0,
        Origin::LocationScene => 1,
        _ => return None,
    };
    match t.scene_key.as_ref().unwrap_or(&t.key) {
        Key::Scene { index, .. } => Some((list, *index)),
        _ => None,
    }
}

/// The guids of a location the host builds: the level scene's
/// records from `base` on, the location scene's from one above the location-scene base `base + n0` (one id between),
/// the party slot the party's id, every other thing an id of the host's counter after the scene records. Returns the
/// next free id and the two bases (the second 0 without a location scene).
pub(crate) fn host_guids(run: &mut Running, base: i32, party: i32) -> (i32, (u32, u32)) {
    let n = run.world.things.len();
    let n0 = run.world.scenes[0].as_ref().map_or(0, |s| s.things.len()) as i32;
    let n1 = run.world.scenes[1].as_ref().map(|s| s.things.len() as i32);
    let b1 = base + n0;
    let mut next = match n1 {
        Some(n1) => b1 + 1 + n1,
        None => b1,
    };
    run.guids = vec![0; n];
    for ti in 0..n {
        let t = &run.world.things[ti];
        run.guids[ti] = if run.world.party.contains(&ti) {
            run.gone[ti] = true;
            party
        } else {
            match scene_record(t) {
                Some((0, r)) => base + r as i32,
                Some((_, r)) => b1 + 1 + r as i32,
                None => {
                    next += 1;
                    next - 1
                }
            }
        };
    }
    run.by_guid = run.guids.iter().enumerate().map(|(i, &g)| (g, i)).collect();
    let bases = (base as u32, if n1.is_some() { b1 as u32 } else { 0 });
    (next, bases)
}

/// The clients' knowledge of the running world's things (location `loc`) as its snapshot gives it, when the host keeps
/// none for that location yet (a resident location a client's player enters while no player stands in it): its
/// syncable things known, their states as they stand, so that what changes after the snapshot is sent.
pub(crate) fn seed_known(h: &Handle, link: &NetLink, loc: u32) {
    if link.borrow().host.known.contains_key(&loc) {
        return;
    }
    let things: Vec<(u32, bool)> = h
        .run(|run, _| {
            (0..run.world.things.len())
                .filter(|&ti| {
                    let t = &run.world.things[ti];
                    !run.gone[ti] && t.flags & NONETSYNC == 0 && t.sector.is_some()
                })
                .map(|ti| {
                    let t = &run.world.things[ti];
                    (
                        run.guid(ti) as u32,
                        t.thing_type != vtm_game::world::thing::EXPLOSION_TYPE,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let states: std::collections::BTreeMap<u32, vtm_mpnet::play_msg::State> = things
        .iter()
        .filter(|(_, stated)| *stated)
        .filter_map(|&(g, _)| h.net_state(g as Guid).map(|s| (g, s)))
        .collect();
    let mut l = link.borrow_mut();
    l.host
        .known
        .insert(loc, things.into_iter().map(|(g, _)| g).collect());
    l.host.states.entry(loc).or_insert(states);
}

/// Whether thing `g` is a travelling client player of the host's game.
fn h_travelling(h: Option<&Handle>, g: Guid) -> bool {
    h.is_some_and(|h| h.net_travelling(g))
}

/// The angles of a thing for a place or a creation.
fn angles_of(t: &vtm_game::world::Thing) -> [f32; 3] {
    t.euler
        .unwrap_or_else(|| orient::reported(&t.rotation).map(|v| v as f32))
}

/// The host's world in play for one session update.
pub(crate) struct HostGame<'a> {
    /// The forming game's side (the joiners' players, `session` §4.3).
    pub forming: crate::mpnet::World<'a>,
    /// The hosted chronicle (its locations, revive place, scene names).
    pub chronicle: Option<&'a Chronicle>,
    /// The live state (`None` until the game has made it).
    pub live: Option<Handle>,
    pub link: &'a NetLink,
}

impl HostGame<'_> {
    /// Runs `f` on the world of location `l` (the live one or a parked resident one).
    fn with_loc<T>(&self, l: u32, f: impl FnOnce(&mut Running, &Install) -> T) -> Option<T> {
        let h = self.live.as_ref()?;
        let mut st = h.0.st.borrow_mut();
        let st = &mut *st;
        let install = st.install.as_ref()?;
        let c = st.chron.as_mut()?;
        if c.live_loc == Some(l as usize) {
            return st.running.as_mut().map(|r| f(r, install));
        }
        c.parked.get_mut(&(l as usize)).map(|r| f(r, install))
    }

    /// The location (number) and running world holding thing `g`, with `f` run on it: the live world first.
    fn with_thing<T>(&self, g: Guid, f: impl FnOnce(u32, &mut Running, usize) -> T) -> Option<T> {
        let h = self.live.as_ref()?;
        let mut st = h.0.st.borrow_mut();
        let st = &mut *st;
        let c = st.chron.as_mut()?;
        if let (Some(l), Some(run)) = (c.live_loc, st.running.as_mut())
            && let Some(ti) = run.index_of(g)
        {
            return Some(f(l as u32, run, ti));
        }
        for (&l, run) in &mut c.parked {
            if let Some(ti) = run.index_of(g) {
                return Some(f(l as u32, run, ti));
            }
        }
        None
    }

    fn push(&self, c: HostCmd) {
        self.link.borrow_mut().host.cmds.push_back(c);
    }

    /// Runs `f` with the world of location `l` as the running one (`crate::live::networlds`): a network game's host
    /// works on another live location's things in that location's world. Without that world, `f` runs as it is.
    fn in_location<T>(&mut self, l: u32, f: impl FnOnce(&mut Self) -> T) -> T {
        let mut f = Some(f);
        if let Some(h) = self.live.clone()
            && let Some(out) = h.with_location(l as usize, || (f.take().expect("once"))(self))
        {
            return out;
        }
        (f.take().expect("once"))(self)
    }

    /// Runs `f` with the world holding thing `g` as the running one (as [`HostGame::in_location`]).
    fn in_world_of<T>(&mut self, g: Guid, f: impl FnOnce(&mut Self) -> T) -> T {
        let l = self.live.as_ref().and_then(|h| h.net_location_holding(g));
        match l {
            Some(l) => self.in_location(l as u32, f),
            None => f(self),
        }
    }

    /// The live location's number.
    fn live_loc(&self) -> Option<u32> {
        let h = self.live.as_ref()?;
        let st = h.0.st.borrow();
        st.chron.as_ref()?.live_loc.map(|l| l as u32)
    }

    /// Makes a client's player thing `g` of `template` in the live world (`sync model` §4.2: a thing holding
    /// the id is renumbered first), with no brain (its actions are the client's requests), named after its slot.
    fn make_player(&self, g: Guid, template: &str, name: &[u8], sector: usize) -> bool {
        let Some(h) = self.live.as_ref() else {
            return false;
        };
        let lower = template.to_ascii_lowercase();
        {
            let mut st = h.0.st.borrow_mut();
            let st = &mut *st;
            if let Some(run) = st.running.as_mut()
                && let Some(&ti) = run.by_guid.get(&g)
            {
                let fresh = st.next_guid;
                st.next_guid += 1;
                run.guids[ti] = fresh;
                run.by_guid.remove(&g);
                run.by_guid.insert(fresh, ti);
            }
            let n = st.spawned.get(&lower).copied().unwrap_or(0) + 1;
            st.spawned.insert(lower.clone(), n);
            st.reserved
                .entry(lower.clone())
                .or_default()
                .push_back((g, n));
        }
        // The clients learn of the player by its placement; the effects its template starts are not sent. Its foley
        // sounds are read after the session's next update has sent the entry's answer ([`Handle::net_late_foley`]).
        h.0.net_quiet.set(true);
        h.0.net_defer_foley.set(true);
        let made = h.create_thing(template, [0.0; 3], orient::IDENTITY, Some(sector));
        h.0.net_defer_foley.set(false);
        h.0.net_quiet.set(false);
        {
            let mut st = h.0.st.borrow_mut();
            if let Some(q) = st.reserved.get_mut(&lower) {
                q.retain(|(id, _)| *id != g);
            }
        }
        if made == 0 {
            return false;
        }
        h.drop_brains(&[made]);
        // `messages rpg` §5.1: the items its joiner announced.
        h.net_make_carried(made);
        if let Some(c) = h.net_character(made as u32) {
            h.0.net_quiet.set(true);
            h.net_apply_character(made, &c);
            h.0.net_quiet.set(false);
        }
        if !name.is_empty() {
            vtm_game::services::misc::PlayerRecord::set_player_name(
                h,
                made,
                &String::from_utf8_lossy(name),
            );
        }
        made == g
    }
}

impl HostWorld for HostGame<'_> {
    fn has_template(&mut self, template: &[u8]) -> bool {
        self.forming.has_template(template)
    }

    fn build_player(&mut self, slot: u8, request: &JoinRequest, team: u8) -> Option<BuiltPlayer> {
        self.forming.build_player(slot, request, team)
    }

    /// `messages rpg` §6.4: a client player's discipline levels (an advancement's changes in play): the levels of
    /// the disciplines it has, limited to −1 … 4; a name it lacks is skipped.
    fn disciplines(&mut self, slot: u8, thing: u32, entries: &[vtm_mpnet::msg::DisciplineEntry]) {
        self.in_world_of(thing as Guid, |this| {
            this.disciplines_here(slot, thing, entries)
        });
    }

    /// `messages rpg` §5.1 in play: the item kept as before, and made at once when the holder is in one of the
    /// host's worlds.
    fn carried_item(&mut self, slot: u8, item: &vtm_mpnet::msg::CarriedItem) -> Option<(u32, u32)> {
        let holder = item.holder as Guid;
        self.in_world_of(holder, |this| this.carried_item_here(slot, item))
    }

    /// `session` §9.2, §23: a slot's player gone in play leaves the host's world.
    fn remove_player(&mut self, slot: u8, thing: u32) {
        self.remove_player_here(slot, thing)
    }
}

impl HostGame<'_> {
    fn disciplines_here(
        &mut self,
        _slot: u8,
        thing: u32,
        entries: &[vtm_mpnet::msg::DisciplineEntry],
    ) {
        let Some(h) = self.live.as_ref() else { return };
        let Some(r) = h.rpg() else { return };
        let g = thing as Guid;
        if h.run(|run, _| run.index_of(g).is_some()) != Some(true) {
            return;
        }
        for e in entries {
            let name = String::from_utf8_lossy(&e.name).into_owned();
            if r.disc.discipline_level(g, &name) >= -1
                && r.disc.catalogue.find(&name).is_some()
                && r.disc
                    .instances(g)
                    .iter()
                    .any(|i| r.disc.catalogue.get(i.def).name.eq_ignore_ascii_case(&name))
            {
                r.disc
                    .set_discipline_level(g, &name, i32::from(e.level).clamp(-1, 4));
            }
        }
    }

    fn carried_item_here(
        &mut self,
        slot: u8,
        item: &vtm_mpnet::msg::CarriedItem,
    ) -> Option<(u32, u32)> {
        let (id, place) = self.forming.carried_item(slot, item)?;
        {
            let mut l = self.link.borrow_mut();
            let known = l.host.carried.entry(item.holder).or_default();
            if !known.iter().any(|k| k.0 == id) {
                known.push((id, item.template.clone(), item.place));
            }
        }
        if let Some(h) = self.live.as_ref()
            && h.net_actor_thing(item.holder as Guid)
        {
            h.net_make_carried(item.holder as Guid);
        }
        Some((id, place))
    }

    fn remove_player_here(&mut self, _slot: u8, thing: u32) {
        let g = thing as Guid;
        // A player freed while it travels stands in no world.
        if let Some(h) = self.live.as_ref() {
            h.net_drop_traveller(g);
        }
        let known = self.with_thing(g, |_, _, _| ()).is_some();
        if known {
            let live = self.live_loc();
            self.in_world_of(g, |this| {
                let Some(h) = this.live.as_ref() else { return };
                h.remove_thing(g);
                // A location other than the host's own may get no further update (no player in it): deleted now.
                if this.live_loc() != live {
                    h.delete_now(g);
                }
            });
        }
        let mut l = self.link.borrow_mut();
        l.host.players.remove(&thing);
        l.host.walks.remove(&thing);
        for k in l.host.known.values_mut() {
            k.remove(&thing);
        }
    }
}

impl HostPlayWorld for HostGame<'_> {
    fn location_count(&mut self) -> u32 {
        self.chronicle.map_or(0, |c| c.locations.len() as u32)
    }

    fn revive_place(&mut self) -> (u32, i32) {
        // `session` §15: the chronicle's revive place, as `SetReviveLocation` last changed it.
        let set = self.live.as_ref().and_then(|h| {
            let st = h.0.st.borrow();
            st.chron.as_ref().map(|_| st.sys.seq.revive)
        });
        if let Some((l, e)) = set {
            return (l.max(0) as u32, e);
        }
        // `mp save` §5.2: a game hosted from a save starts at the save's revive place.
        if let Some(m) = self.link.borrow().host.saved.as_ref() {
            let (l, e) = m.chronicle.revive;
            return (l.max(0) as u32, e);
        }
        self.chronicle.map_or((0, 0), |c| {
            let p = c.revive_place();
            (p.location as u32, p.entry)
        })
    }

    fn is_resident(&mut self, location: u32) -> bool {
        if self.link.borrow().host.entering == Some(location) {
            return true;
        }
        let Some(h) = self.live.as_ref() else {
            return false;
        };
        let st = h.0.st.borrow();
        st.chron.as_ref().is_some_and(|c| {
            c.live_loc == Some(location as usize) || c.parked.contains_key(&(location as usize))
        })
    }

    fn build_location(&mut self, location: u32) -> bool {
        // Built in the game's frame (`HostCmd::Build`); its things are numbered from the counter as it then stands.
        self.push(HostCmd::Build(location));
        true
    }

    fn scene_name(&mut self, location: u32) -> Vec<u8> {
        let from_game = self.live.as_ref().and_then(|h| {
            let st = h.0.st.borrow();
            st.chron
                .as_ref()
                .and_then(|c| c.locs.get(location as usize).map(|s| s.scene.clone()))
        });
        let scene = from_game.or_else(|| {
            self.chronicle
                .and_then(|c| c.locations.get(location as usize))
                .map(|l| l.scene.clone())
        });
        match scene {
            Some(s) if !s.is_empty() => s,
            _ => b"null".to_vec(),
        }
    }

    fn scene_bases(&mut self, location: u32) -> (u32, u32) {
        let l = self.link.borrow();
        match l.host.bases.get(&location) {
            Some(&b) => b,
            None => {
                drop(l);
                (self.next_thing_id(), 0)
            }
        }
    }

    fn next_thing_id(&mut self) -> u32 {
        self.live
            .as_ref()
            .map_or(crate::mpnet::HOST_SCENE_BASE, |h| {
                h.0.st.borrow().next_guid.max(1) as u32
            })
    }

    fn scene_ids(&mut self, location: u32) -> (Vec<u32>, Option<Vec<u32>>) {
        self.with_loc(location, |run, _| {
            let n0 = run.world.scenes[0].as_ref().map_or(0, |s| s.things.len());
            let n1 = run.world.scenes[1].as_ref().map(|s| s.things.len());
            let mut l0 = vec![0u32; n0];
            let mut l1 = n1.map(|n| vec![0u32; n]);
            for ti in 0..run.world.things.len() {
                if run.gone[ti] {
                    continue;
                }
                match scene_record(&run.world.things[ti]) {
                    Some((0, r)) => {
                        if let Some(x) = l0.get_mut(r as usize) {
                            *x = run.guid(ti) as u32;
                        }
                    }
                    Some((_, r)) => {
                        if let Some(x) = l1.as_mut().and_then(|v| v.get_mut(r as usize)) {
                            *x = run.guid(ti) as u32;
                        }
                    }
                    None => {}
                }
            }
            (l0, l1)
        })
        .unwrap_or_default()
    }

    /// `sync model` §6 points 3 … 5 (the parts the engine keeps): a thing spawned in play `0x03`, a scene thing
    /// that moves its place `0x1b`; players, `THING_FLAG_NONETSYNC` and held things left out.
    fn snapshot(&mut self, location: u32, slot: u8) -> Vec<Msg> {
        // In the location's own world (another live location's, or a resident one no player stands in yet): the
        // clients' knowledge of its things starts here when it has none (`crate::game`'s network host).
        self.in_location(location, |this| {
            if let Some(h) = this.live.clone() {
                seed_known(&h, this.link, location);
            }
            this.snapshot_here(location, slot)
        })
    }

    fn place_of(&mut self, thing: u32) -> Option<Place> {
        self.place_of_here(thing)
    }

    fn position(&mut self, thing: u32) -> Option<(u32, [f32; 3])> {
        self.position_here(thing)
    }

    fn team(&mut self, thing: u32) -> u8 {
        self.team_here(thing)
    }

    fn is_actor(&mut self, thing: u32) -> bool {
        self.is_actor_here(thing)
    }

    fn host_controlled(&mut self) -> u32 {
        self.host_controlled_here()
    }

    /// `session` §18.4, §29: a client's player is placed in any
    /// resident location at once, the host's own or another, unless the host's own player is on its way to it (its
    /// entry is carried out in the game's frame first) or the location is still to be built.
    fn can_place(&mut self, location: u32) -> bool {
        let (entering, building) = {
            let l = self.link.borrow();
            (
                l.host.entering,
                l.host
                    .cmds
                    .iter()
                    .any(|c| matches!(c, HostCmd::Build(b) if *b == location)),
            )
        };
        if entering == Some(location) || building {
            return false;
        }
        let Some(h) = self.live.as_ref() else {
            return false;
        };
        let st = h.0.st.borrow();
        st.chron.as_ref().is_some_and(|c| {
            (c.live_loc == Some(location as usize) && st.running.is_some())
                || c.parked.contains_key(&(location as usize))
        })
    }

    fn place_player(&mut self, slot: u8, thing: u32, record: &PlaceRecord) -> Option<Placement> {
        self.in_location(record.location, |this| {
            this.place_player_here(slot, thing, record)
        })
    }

    fn player_entered(&mut self, slot: u8, thing: u32, location: u32, first: bool) {
        self.in_location(location, |this| {
            this.player_entered_here(slot, thing, location, first)
        })
    }

    fn player_travels(&mut self, slot: u8, thing: u32, from: Option<u32>, to: &PlaceRecord) {
        self.in_world_of(thing as Guid, |this| {
            this.player_travels_here(slot, thing, from, to)
        })
    }

    fn host_enters(&mut self, record: &PlaceRecord) {
        self.host_enters_here(record)
    }

    fn action(&mut self, slot: u8, request: &ActionRequest) {
        self.in_world_of(request.actor as Guid, |this| {
            this.action_here(slot, request)
        })
    }

    fn request(&mut self, slot: u8, player: u32, request: Request) {
        self.in_world_of(player as Guid, |this| {
            this.request_here(slot, player, request)
        })
    }

    fn revive_player(&mut self, slot: u8, thing: u32) -> bool {
        self.in_world_of(thing as Guid, |this| this.revive_player_here(slot, thing))
    }

    fn describe(&mut self, slot: u8, thing: u32) -> Vec<Msg> {
        let player = self.live.as_ref().and_then(|h| h.net_slot_player(slot));
        match player {
            Some(p) => self.in_world_of(p, |this| this.describe_here(slot, thing)),
            None => self.describe_here(slot, thing),
        }
    }

    fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.link.borrow_mut().host.out)
    }
}

impl HostGame<'_> {
    /// `sync model` §6 points 3 … 5 in the running world.
    fn snapshot_here(&mut self, location: u32, _slot: u8) -> Vec<Msg> {
        let players: Vec<u32> = {
            let l = self.link.borrow();
            l.host
                .players
                .keys()
                .copied()
                .chain(l.host.own.as_ref().map(|p| p.thing))
                .collect()
        };
        let ever: std::collections::BTreeSet<u32> = self.link.borrow().host.ever.clone();
        let mut stated = Vec::new();
        let live = self.live.clone();
        // `messages thing` §3.1: the fifth word (a stack size or a prop's second save word).
        let extra_of = |g: Guid, ty: i32, c: i32| match live.as_ref() {
            Some(h) => h.net_create_extra(g, ty, c),
            None => Create::extra_for(
                ty,
                || c.max(1) as u32,
                crate::live::netrpg::PROP_SECOND_WORD,
            ),
        };
        let mut out = self
            .with_loc(location, |run, install| {
                let mut out = Vec::new();
                let ever_bit = install.codex.flag("EVERMODIFIED");
                for ti in 0..run.world.things.len() {
                    if run.gone[ti] {
                        continue;
                    }
                    let g = run.guid(ti);
                    let t = &run.world.things[ti];
                    if t.flags & NONETSYNC != 0 || t.sector.is_none() {
                        continue;
                    }
                    // §6 point 2: the state of every thing that differs from its scene
                    // file (`THING_FLAG_EVERMODIFIED`), the players' included.
                    if players.contains(&(g as u32))
                        || ever.contains(&(g as u32))
                        || t.flags & ever_bit != 0
                    {
                        stated.push((g as u32, ever_bit));
                    }
                    if run.world.party.contains(&ti) || players.contains(&(g as u32)) {
                        continue;
                    }
                    let sector = sector_word(location, t.sector.unwrap_or(0) as u32);
                    if scene_record(t).is_none() {
                        if t.origin != Origin::Spawned
                            || t.thing_type == vtm_game::world::thing::EXPLOSION_TYPE
                        {
                            continue;
                        }
                        out.push(
                            Create {
                                template: Field::of(t.tmpl.as_bytes()),
                                position: t.position,
                                angles: angles_of(t),
                                location: location as u16,
                                sector: t.sector.unwrap_or(0) as u16,
                                id: g as u32,
                                extra: extra_of(g, t.thing_type, t.count),
                            }
                            .msg(),
                        );
                    } else if run
                        .sim
                        .things
                        .get(ti)
                        .is_some_and(|m| m.move_kind != vtm_game::sim::walk::stub::MoveKind::None)
                    {
                        out.push(
                            Place {
                                id: g as u32,
                                sector,
                                position: t.position,
                                angles: angles_of(t),
                            }
                            .msg(),
                        );
                    }
                }
                out
            })
            .unwrap_or_default();
        // The state rows of the live location (the engine reads a state from the running world only).
        if self.live_loc() == Some(location)
            && let Some(h) = self.live.as_ref()
        {
            for (g, ever_bit) in stated {
                if let Some(mut st) = h.net_state(g as Guid) {
                    st.flags |= ever_bit;
                    out.push(st.msg());
                }
            }
        }
        out
    }

    fn place_of_here(&mut self, thing: u32) -> Option<Place> {
        self.with_thing(thing as Guid, |l, run, ti| {
            let t = &run.world.things[ti];
            Place {
                id: thing,
                sector: t.sector.map_or(0, |s| sector_word(l, s as u32)),
                position: t.position,
                angles: angles_of(t),
            }
        })
    }

    fn position_here(&mut self, thing: u32) -> Option<(u32, [f32; 3])> {
        self.with_thing(thing as Guid, |l, run, ti| {
            let t = &run.world.things[ti];
            t.sector.map(|_| (l, t.position))
        })
        .flatten()
    }

    fn team_here(&mut self, thing: u32) -> u8 {
        self.with_thing(thing as Guid, |_, run, ti| {
            run.world.things[ti].team.clamp(0, 255) as u8
        })
        .unwrap_or(0)
    }

    fn is_actor_here(&mut self, thing: u32) -> bool {
        self.with_thing(thing as Guid, |_, run, ti| {
            is_actor_type(run.world.things[ti].thing_type)
        })
        .unwrap_or(false)
    }

    fn host_controlled_here(&mut self) -> u32 {
        let own = self.link.borrow().host.own.as_ref().map_or(0, |p| p.thing);
        // `storyteller` §5: the storyteller's possessed actor or viewer.
        let st = self.link.borrow().host.st.controlled;
        if let (Some(c), Some(h)) = (st, self.live.as_ref())
            && h.on(c as Guid, |_, _, _| ()).is_some()
        {
            return c;
        }
        let controlled = self.live.as_ref().and_then(|h| {
            h.run(|r, _| r.controlled().map(|ti| r.guid(ti) as u32))
                .flatten()
        });
        controlled.unwrap_or(own)
    }

    /// `session` §18.4 step 5: the player made in (or moved to) the location's entrance place for (entry,
    /// member k + 1), else (entry, member 2), in the running world (the location's own, [`HostGame::in_location`]).
    fn place_player_here(
        &mut self,
        slot: u8,
        thing: u32,
        record: &PlaceRecord,
    ) -> Option<Placement> {
        let l = record.location;
        if self.live_loc() != Some(l) {
            return None;
        }
        let g = thing as Guid;
        // Entry −2: the place, orientation and sector of the recorded teleport end (the caster end
        // for end 0, the place end for end 1), when it still stands in this location; otherwise no placement (the
        // session then places the player on entry 0, §29).
        let teleport = if record.entry == -2 {
            let r = self
                .live
                .as_ref()
                .and_then(|h| h.teleport_record(record.teleport as usize))?;
            let end = if record.end == 1 {
                r.dest_thing
            } else {
                r.src_thing
            };
            let at = self.with_loc(l, |run, _| {
                let ti = run.index_of(end)?;
                let t = &run.world.things[ti];
                Some((t.position, t.rotation, t.sector?))
            })??;
            Some((at, record.end == 0 && r.actor == g))
        } else {
            None
        };
        let (pos, rot, sector) = match teleport {
            Some((at, _)) => at,
            None => {
                let (pos, rows, sector) = self.with_loc(l, |run, _| {
                    let places = run.world.entrance_places();
                    let p = vtm_game::world::load::find_place(
                        places,
                        record.entry,
                        u32::from(slot) + 1,
                    )
                    .or_else(|| vtm_game::world::load::find_place(places, record.entry, 2))?;
                    Some((p.position, p.rotation, p.sector as usize))
                })??;
                (pos, orient::matrix_of_rows(rows), sector)
            }
        };
        // In the live world: a player that travelled is still marked for removal in the world it left (a parked
        // world deletes it at its next update).
        let exists = self
            .live
            .as_ref()
            .is_some_and(|h| h.on(g, |_, _, _| ()).is_some());
        if !exists && h_travelling(self.live.as_ref(), g) {
            // Rev 10 §18.4 step 5: the slot's own thing, the one that left its last location, with all it holds.
            if !self.live.as_ref().is_some_and(|h| h.net_put_traveller(g)) {
                return None;
            }
        } else if !exists {
            let p = self.link.borrow().host.client_player(thing).cloned()?;
            let template = String::from_utf8_lossy(&p.template).to_ascii_lowercase();
            if !self.make_player(g, &template, &p.name, sector) {
                return None;
            }
        }
        let h = self.live.as_ref()?;
        let put = {
            let mut st = h.0.st.borrow_mut();
            let st = &mut *st;
            let (Some(run), Some(install)) = (st.running.as_mut(), st.install.as_ref()) else {
                return None;
            };
            let ti = run.index_of(g)?;
            if sector >= run.world.sectors.len() {
                return None;
            }
            run.sim.stop(ti);
            {
                let t = &mut run.world.things[ti];
                t.position = pos;
                t.rotation = rot;
                t.euler = None;
                t.sector = Some(sector);
            }
            let mt = crate::game::move_thing(install, &run.world, ti, &mut run.assets);
            run.sim.replace(ti, mt);
            run.yaws[ti] = run.sim.things[ti].yaw;
            run.angles[ti] = run.sim.things[ti].angles;
            let t = &run.world.things[ti];
            let r = t.rotation;
            Placement {
                thing,
                word: 1,
                location: l,
                sector: sector_word(l, sector as u32),
                pose: [
                    r[0][0],
                    r[0][1],
                    r[0][2],
                    r[1][0],
                    r[1][1],
                    r[1][2],
                    r[2][0],
                    r[2][1],
                    r[2][2],
                    t.position[0],
                    t.position[1],
                    t.position[2],
                ],
            }
        };
        // §18.4 step 5: after an arrival at the caster end (end 0) of the teleport's own actor, the teleport's
        // after-arrival clean-up.
        if let Some((_, true)) = teleport {
            h.after_teleport_use(record.teleport as usize);
        }
        // The clients were told of this thing by the placement; it is no creation for them.
        let mut lk = self.link.borrow_mut();
        if let Some(k) = lk.host.known.get_mut(&l) {
            k.insert(thing);
        }
        Some(put)
    }

    fn player_entered_here(&mut self, _slot: u8, thing: u32, _location: u32, first: bool) {
        // §18.4 step 6: `joined` at the first entry, then `beginscene(player, 0)`.
        let Some(h) = self.live.as_ref() else { return };
        let Some(host) = h.0.host.borrow().clone() else {
            return;
        };
        if first {
            host.deliver(&Event::joined(thing as Guid));
        }
        host.deliver(&Event::beginscene(thing as Guid));
    }

    fn player_travels_here(&mut self, _slot: u8, thing: u32, from: Option<u32>, _to: &PlaceRecord) {
        // §19 step 3: the action and walk stopped; step 5 (a client's player): taken out of its location.
        let g = thing as Guid;
        let Some(h) = self.live.as_ref() else { return };
        h.run(|r, _| {
            if let Some(ti) = r.index_of(g) {
                r.sim.stop(ti);
            }
        });
        let own = self.link.borrow().host.own.as_ref().map(|p| p.thing) == Some(thing);
        // `storyteller` §5.3, §5.4: a possessed or selected player's travel leaves the viewer in its place.
        if from.is_some() && self.with_thing(g, |_, _, _| ()).is_some() {
            h.st_player_leaves(g);
        }
        if !own && from.is_some() && self.with_thing(g, |_, _, _| ()).is_some() {
            // `endscene(player, 0, x)` to the location's and the chronicle's scripts (x as in single player, −1
            // for no exit, Q2282).
            if let Some(host) = h.0.host.borrow().clone() {
                host.deliver(&Event {
                    callback: Callback::EndScene,
                    target: Target::WorldChron,
                    args: vec![Arg::Int(g), Arg::Int(0), Arg::Int(-1)],
                });
            }
            // Rev 10 §19 "The travelling player is the same thing": the
            // player is taken out of its world with everything it holds and stands nowhere; its placement puts the
            // same thing into the location's world (no remove, no delete, its script kept).
            h.net_take_out_traveller(g);
            let mut l = self.link.borrow_mut();
            l.host.walks.remove(&thing);
            for k in l.host.known.values_mut() {
                k.remove(&thing);
            }
        }
    }

    fn host_enters_here(&mut self, record: &PlaceRecord) {
        let mut l = self.link.borrow_mut();
        l.host.entering = Some(record.location);
        l.host.cmds.push_back(HostCmd::Enter {
            location: record.location,
            entry: record.entry,
            teleport: record.teleport,
            end: record.end,
        });
    }

    /// `messages thing` §6.1 (the session has checked the actor): a move whose face key names a face of the
    /// actor's location walks the actor to the point as a click on the floor does (one with no face does nothing); a
    /// stop ends its action and walk; use and pickup as the click's orders; an attack wields the request's weapon
    /// first. Every other action is not carried out yet.
    fn action_here(&mut self, _slot: u8, request: &ActionRequest) {
        let Some(h) = self.live.as_ref() else { return };
        let a = request.actor as Guid;
        match request.action {
            action::MOVE => {
                // §6.1 rev 2: a move with no face does nothing (no walk, no `0x1f`, no answer).
                if !h.net_face(a, request.face) {
                    return;
                }
                h.net_move(a, request.point.map(f64::from));
            }
            action::STOP => {
                h.run(|r, _| {
                    if let Some(ti) = r.index_of(a) {
                        r.sim.stop(ti);
                    }
                });
                h.end_other_actions(a);
            }
            action::USE => h.net_use(a, request.target as Guid),
            action::PICK_UP => h.net_pick_up(a, request.target as Guid),
            action::ATTACK => {
                let (mode, weapon) = request.attack.unwrap_or((0, 0));
                let ok = h.net_attack(
                    a,
                    request.target as Guid,
                    request.point,
                    i32::from(mode.min(1)),
                    weapon as Guid,
                    request.flags as i32,
                );
                log::debug!(target: "vtm::net", "host: attack of {a:#x} on {:#x}: {ok}", request.target);
            }
            ACTION_FEED => {
                h.net_feed(a, request.target as Guid);
            }
            ACTION_END_FEED => h.net_stop_feeding(a),
            n => log::debug!(target: "vtm::net", "host: action {n} of {a:#x} not carried out"),
        }
    }

    /// The requests of `messages rpg` and `messages thing` §5.5 by their "Host" rules (the session has made
    /// sure the actor a request names is the sender's player).
    fn request_here(&mut self, slot: u8, player: u32, request: Request) {
        let Some(h) = self.live.clone() else { return };
        let p = player as Guid;
        match request {
            Request::Cast(c) => {
                let name = String::from_utf8_lossy(&c.discipline.text()).into_owned();
                let ok = h.net_cast(
                    p,
                    &name,
                    c.target as Guid,
                    c.point,
                    c.scroll as Guid,
                    c.flags as i32,
                );
                log::debug!(target: "vtm::net", "host: cast {name:?} of slot {slot}: {ok}");
            }
            Request::Use { item, amount, .. } => host_use(&h, p, item as Guid, amount),
            Request::Wear(w) => host_wear(&h, p, w.item as Guid, w.place),
            Request::CancelEffect { effect } => {
                // `messages thing` §5.5: an effect of the player whose definition is cancellable (0x200).
                if let Some(r) = h.rpg() {
                    let cancellable = r.disc.effects(p).iter().any(|e| {
                        e.id == effect as i32
                            && !e.ended
                            && r.disc.effect_table.get(e.def).flags & 0x200 != 0
                    });
                    if cancellable {
                        r.disc.end_effect(
                            &h,
                            p,
                            effect as i32,
                            vtm_game::rpg::disciplines::world::EndReason::Removed,
                        );
                    }
                }
            }
            Request::Sheet(s) => host_sheet(&h, p, &s),
            Request::TakeOff { item, .. } => host_take_off(&h, p, item as Guid),
            Request::Swap {
                item, old, place, ..
            } => host_swap(&h, p, item as Guid, old as Guid, place),
            Request::Stash { put, take, .. } => {
                // `messages rpg` §5.7: the moves made, then `0x16` with the same fields to world (a player).
                let ok = h
                    .rpg()
                    .is_some_and(|r| r.items.stash_move(p, put as Guid, take as Guid));
                if ok {
                    let mut b = Vec::with_capacity(12);
                    for v in [player, put, take] {
                        b.extend_from_slice(&v.to_le_bytes());
                    }
                    h.net_send(To::World, Msg::new(0x16, b), true);
                    settle(&h, player as Guid);
                }
            }
            Request::DropMoney { amount } => host_drop_money(&h, p, amount, self.link),
            Request::Trade(t) => host_trade(&h, slot, p, self.link, t),
            Request::PathEnd { handle } => {
                // `messages seq` §7.3: from the slot whose stored handle it is: `pathended(player)` there.
                let stored = self.link.borrow().host.paths.get(&slot).copied();
                if stored == Some(handle) {
                    self.link.borrow_mut().host.paths.remove(&slot);
                    h.post(Event::pathended(handle as i32, p));
                }
            }
            Request::Conversation { action, a, b, c, d } => {
                host_conversation(&h, slot, self.link, action, [a, b, c, d])
            }
            Request::ReadingEnd(e) => {
                // `messages seq` §9.3: `textended(reader)` to the script instance of the handle, when it still
                // exists and the reader is a character or player.
                let owner = e.handle as vtm_script::bridge::InstanceId;
                let reader = e.reader as Guid;
                let alive =
                    h.0.host
                        .borrow()
                        .as_ref()
                        .is_some_and(|s| s.instance(owner).is_some());
                if alive && h.net_actor_thing(reader) {
                    h.deliver_now(&Event::textended(owner, reader));
                }
            }
            other => {
                log::debug!(target: "vtm::net", "host: request of slot {slot} ({player:#x}) not carried out: {other:?}");
            }
        }
    }

    /// `session` §22: the player is revived when it is dead or has health 0 (as `ReviveActor(1, 1)`).
    fn revive_player_here(&mut self, _slot: u8, thing: u32) -> bool {
        let Some(h) = self.live.as_ref() else {
            return false;
        };
        let g = thing as Guid;
        let dead = h
            .run(|r, i| {
                let ti = r.index_of(g)?;
                let t = &r.world.things[ti];
                let bit = i.codex.actor_flag("DEAD");
                Some(t.actor_flags & bit != 0 || t.health <= 0.0)
            })
            .flatten()
            .unwrap_or(false);
        if dead {
            h.revive_actor(g, 1.0, 1.0);
        }
        dead
    }

    /// `messages thing` §3.4 for a thing that is no slot's player: an item held in an inventory → `0x35`; any
    /// other thing in the sender's location → `0x03`.
    fn describe_here(&mut self, slot: u8, thing: u32) -> Vec<Msg> {
        let Some(h) = self.live.clone() else {
            return Vec::new();
        };
        let g = thing as Guid;
        if let Some((holder, place)) = h.net_item_place(g) {
            let template = h.net_item_template(g).unwrap_or_default();
            return vec![
                vtm_mpnet::msg::PlayerItem {
                    holder: holder as u32,
                    template,
                    item: thing,
                    client_item: 0,
                    place,
                }
                .msg(),
            ];
        }
        let sender_loc = h.net_slot_player(slot).and_then(|p| h.net_location_of(p));
        let Some(l) = h.net_location_of(g).filter(|l| Some(*l) == sender_loc) else {
            return Vec::new();
        };
        self.with_thing(g, |_, run, ti| {
            let t = &run.world.things[ti];
            (t.flags & NONETSYNC == 0).then(|| {
                Create {
                    template: Field::of(t.tmpl.as_bytes()),
                    position: t.position,
                    angles: angles_of(t),
                    location: l as u16,
                    sector: t.sector.unwrap_or(0) as u16,
                    id: thing,
                    extra: h.net_create_extra(g, t.thing_type, t.count),
                }
                .msg()
            })
        })
        .flatten()
        .into_iter()
        .collect()
    }
}

/// The feeding request of a client.
const ACTION_FEED: u32 = 7;
/// The end of a client's feeding (action 21).
const ACTION_END_FEED: u32 = 21;

/// `messages rpg` §5.8 on the host: the item must be held by the actor, which must be alive and in a location;
/// `0x17` goes to **world** (the actor is a slot's player) before the item's effect, then the item is used.
fn host_use(h: &Handle, a: Guid, item: Guid, amount: u32) {
    let Some(r) = h.rpg() else { return };
    let held = h
        .net_item_place(item)
        .is_some_and(|(holder, _)| holder == a);
    if !held || h.net_location_of(a).is_none() {
        return;
    }
    let mut body = Vec::with_capacity(12);
    body.extend_from_slice(&(a as u32).to_le_bytes());
    body.extend_from_slice(&(item as u32).to_le_bytes());
    body.extend_from_slice(&amount.to_le_bytes());
    h.net_send(To::World, Msg::new(0x17, body), true);
    for _ in 0..amount.clamp(1, 16) {
        if !r.items.use_item(a, item) {
            break;
        }
    }
}

/// `messages rpg` §5.4 on the host: the item, held by the actor, is worn at the place (it leaves the hand;
/// what the place held goes back into the inventory); `0x13` goes to **world** with the frame's inventory changes.
fn host_wear(h: &Handle, a: Guid, item: Guid, place: u32) {
    let Some(r) = h.rpg() else { return };
    let Some(loc) = crate::live::netrpg::loc_of_bits(place & 0x1ff) else {
        return;
    };
    let Some((holder, now)) = h.net_item_place(item) else {
        return;
    };
    if holder != a {
        return;
    }
    if now != place {
        r.items.equip(a, item, loc);
    }
    // The wear reaches the clients by the frame's inventory changes (`crate::game`'s network host).
}

/// `messages rpg` §5.5 on the host: a worn item of the actor taken off (into the pack or belt, else the hand);
/// when it fits nowhere and the hand is busy, the refusal `0x1f` 29 and the item stays worn. The `0x14` to world comes
/// with the frame's inventory changes.
fn host_take_off(h: &Handle, a: Guid, item: Guid) {
    let Some(r) = h.rpg() else { return };
    let Some((holder, place)) = h.net_item_place(item) else {
        return;
    };
    if holder != a || place & 0x1ff == 0 {
        h.net_action(a, crate::live::netrpg::act::REFUSED, 0, [0.0; 3], 0);
        return;
    }
    if !r.items.host_take_off(a, item) || h.net_item_place(item).is_none_or(|(x, _)| x != a) {
        // Nowhere to go: worn again.
        if let Some(loc) = crate::live::netrpg::loc_of_bits(place & 0x1ff) {
            r.items.equip(a, item, loc);
        }
        h.net_action(a, crate::live::netrpg::act::REFUSED, 0, [0.0; 3], 0);
    }
}

/// `messages rpg` §5.6 on the host: the old item worn at the place comes off (into the inventory, else the
/// hand), the new item is worn there; then `0x15` with the four fields to world (the frame's inventory changes are
/// settled so that the swap is not sent again as a wear and a take-off).
fn host_swap(h: &Handle, a: Guid, item: Guid, old: Guid, place: u32) {
    let Some(r) = h.rpg() else { return };
    let Some(loc) = crate::live::netrpg::loc_of_bits(place & 0x1ff) else {
        return;
    };
    let worn_old = h.net_item_place(old) == Some((a, place & 0x1ff));
    let new_held = h
        .net_item_place(item)
        .is_some_and(|(x, p)| x == a && p & 0x1ff == 0);
    if !worn_old || !new_held {
        return;
    }
    if !r.items.host_take_off(a, old) {
        h.net_action(a, crate::live::netrpg::act::REFUSED, 0, [0.0; 3], 0);
        return;
    }
    if !r.items.equip(a, item, loc) {
        r.items.equip(a, old, loc);
        return;
    }
    let mut b = Vec::with_capacity(16);
    for v in [a as u32, item as u32, old as u32, place] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    h.net_send(To::World, Msg::new(0x15, b), true);
    settle(h, a);
}

/// The frame's inventory comparison takes the player's inventory as it now stands (a change already sent).
fn settle(h: &Handle, a: Guid) {
    let now = h.net_inventory(a);
    if let Ok(ui) = h.0.ui.try_borrow()
        && let Ok(mut l) = ui.net.try_borrow_mut()
    {
        l.host.inv.insert(a as u32, now);
    }
}

/// `messages rpg` §5.11 on the host: the sender's player in a location; an amount up to its money makes a
/// money item next to it (as the console's `dropcash`) and, once placed, the amount comes off its money; more than it
/// has: nothing (no answer, rev 2). The item reaches the clients as a new thing.
fn host_drop_money(h: &Handle, a: Guid, amount: u32, link: &NetLink) {
    if amount == 0 || h.net_location_of(a).is_none() {
        return;
    }
    let money = link
        .borrow()
        .host
        .money
        .get(&(a as u32))
        .copied()
        .unwrap_or(0);
    if amount > money {
        return;
    }
    let Some(r) = h.rpg() else { return };
    if r.items
        .create_money_near(a, amount.min(i32::MAX as u32) as i32)
        .is_some()
    {
        link.borrow_mut()
            .host
            .money
            .insert(a as u32, money - amount);
    }
}

/// `messages seq` §6.2 on the host: a client customer's buy, sale or close of the shop it has open. The purchase
/// and the sale are the single-player ones with the customer's own money (the party's money of the host's items is the
/// host player's); on success the answer goes back to the slot. The frame's inventory comparison takes the change as
/// sent.
fn host_trade(h: &Handle, slot: u8, p: Guid, link: &NetLink, t: vtm_mpnet::session::Trade) {
    use vtm_mpnet::session::Trade;
    let Some((keeper, _)) = link.borrow().host.shops.get(&slot).copied() else {
        return;
    };
    let Some(r) = h.rpg() else { return };
    let keeper = keeper as Guid;
    if let Trade::Closed = t {
        link.borrow_mut().host.shops.remove(&slot);
        r.items.close_remote_trade(keeper);
        return;
    }
    // The customer's money stands in for the party's while the trade runs.
    let party = r.items.money();
    let own = link
        .borrow()
        .host
        .money
        .get(&(p as u32))
        .copied()
        .unwrap_or(0);
    r.items.set_money(own.min(i32::MAX as u32) as i32);
    let answer = match t {
        Trade::Buy { offer } => r.items.buy(keeper, offer as usize, p).ok().map(|(id, _)| {
            let mut b = vec![0u8];
            b.extend_from_slice(&offer.to_le_bytes());
            b.extend_from_slice(&(id as u32).to_le_bytes());
            b
        }),
        Trade::Sell { item } => r.items.sell(keeper, item as Guid, p).map(|_| {
            let mut b = vec![1u8];
            b.extend_from_slice(&item.to_le_bytes());
            b
        }),
        Trade::Closed => None,
    };
    let left = r.items.money().max(0) as u32;
    r.items.set_money(party);
    link.borrow_mut().host.money.insert(p as u32, left);
    if let Some(b) = answer {
        h.net_send(To::Slot(slot), Msg::new(0x43, b), true);
        settle(h, p);
    }
}

/// `messages seq` §5.2 on the host: a client's report on the conversation the host started on it: ignored
/// without a running conversation of the slot or with its owner gone; node reached (0) and answer picked (1) give the
/// owner `convreached` / `convchosen` under `CONV_XFLAG_WANTFEEDBACK` and the line heard by the players near
/// (`0x31`, §5.3); the end (2) clears the slot's conversation and gives `convended` (aborted b, return value a).
fn host_conversation(h: &Handle, slot: u8, link: &NetLink, action: u8, v: [u32; 4]) {
    let Some(conv) = link.borrow().host.conversations.get(&slot).cloned() else {
        return;
    };
    let owner = conv.owner as vtm_script::bridge::InstanceId;
    let alive =
        h.0.host
            .borrow()
            .as_ref()
            .is_some_and(|s| s.instance(owner).is_some());
    if !alive {
        return;
    }
    let feedback = conv.flags & vtm_game::rpg::conversation::flags::WANTFEEDBACK != 0;
    let starter = conv.starter as Guid;
    let [a, b, c, d] = v;
    match action {
        0 | 1 => {
            if feedback {
                let ev = if action == 0 {
                    Event::convreached(owner, starter, b as i32, a as i32, d as i32, c as Guid)
                } else {
                    Event::convchosen(owner, starter, b as i32, a as i32, d as i32, c as Guid)
                };
                h.deliver_now(&ev);
            }
            let line = h
                .conv()
                .and_then(|s| s.node_line(&conv.name, &conv.file, b as usize, a as usize));
            if let Some((speaker, key)) = line {
                h.net_overheard(slot, starter, speaker.as_deref(), &key);
            }
        }
        2 => {
            link.borrow_mut().host.conversations.remove(&slot);
            if feedback {
                h.deliver_now(&Event::convended(owner, starter, b != 0, a as i32));
            }
        }
        _ => {}
    }
}

/// `messages rpg` §6.2 on the host: a client player's sheet after its advancement: the stats in the body's
/// order, the experience counts, stat 10, the maximum health, generation last.
fn host_sheet(h: &Handle, p: Guid, s: &vtm_mpnet::play_msg::SheetOut) {
    use vtm_game::services::actor::ActorStats;
    use vtm_script::natives::actor::Layer;
    for (i, stat) in vtm_mpnet::play_msg::SHEET_OUT_STATS.iter().enumerate() {
        ActorStats::set_stat(h, p, Layer::Current, i32::from(*stat), s.stats[i]);
    }
    if let Some(r) = h.rpg() {
        r.party.set_experience(
            p,
            vtm_game::rpg::party::system::Experience {
                available: s.experience.min(i32::MAX as u32) as i32,
                total: s.total_experience.min(i32::MAX as u32) as i32,
            },
        );
    }
    ActorStats::set_stat(h, p, Layer::Current, 10, s.stat10);
    ActorStats::store_max_health(h, p, s.max_health);
    ActorStats::set_stat(h, p, Layer::Current, 9, f32::from(s.generation));
}

/// A message about thing `g` of location `l` for its location's clients.
pub fn to_location(l: u32, m: Msg, guaranteed: bool) -> Out {
    Out::new(To::Location(Some(l)), m, guaranteed)
}

/// `messages seq` §2.4: a chat speaker in the host's world plays its emote's gesture (on the base layer at speed
/// 30), or the talk motion when it does not walk.
pub(crate) fn chat_motion(h: &Handle, speaker: u32, motion: Option<u32>) {
    let g = speaker as Guid;
    let walking = h
        .run(|r, _| r.index_of(g).map(|ti| r.sim.is_moving(ti)))
        .flatten();
    let Some(walking) = walking else { return };
    let m = match motion {
        Some(m) => m,
        None if !walking => vtm_mpnet::session::MOTION_TALK,
        None => return,
    };
    vtm_game::services::thing::Animation::play_motion(h, g, m as i32, true, 30.0);
}
