//! The running game as the host of a network game (`session` part 2, `sync model`,
//! `messages thing`): the session's work for the game ([`crate::netplay::HostCmd`]) carried out in the
//! game's frame, and what the frame changed in the live location sent to its clients.
//!
//! - **The host's entry**: the first one keeps the chronicle loaded at the
//!   hosting or at Load Saved (rev 10: no chronicle load at the Start), makes the host's slot player the party (its template and slot name,
//!   `player:<name>`) and enters the revive place as a single-player location change; the host's id counter carries
//!   the host bit and starts above the ids of the forming game, the scene records are numbered
//!   as the location message's bases say. A later entry (a travel the session decided) is the single-player
//!   location change (`Jump`).
//! - **The scripts' location requests**: a `Jump` or an exit of the host's world goes to the session, which
//!   travels every player (the clients first, the host last).
//! - **What changed in the frame**: the walk legs started (`0x09`, plain) and the walks
//!   ended (`0x09` flags 4 at the thing's place, guaranteed), the things spawned in play (`0x03`) and the things gone
//!   (`0x10`) of the live location, to its clients (location(L)).
//! - **Every location a player stands in**: each other resident
//!   location that holds a client's player is updated in the frame after the host's own, as the running world
//!   (`crate::live::networlds`), and what changed there goes to its clients the same way.

use std::collections::BTreeSet;

use vtm_game::rpg::quest::location::Request as LocRequest;
use vtm_game::sim::walk::stub::MoveKind;
use vtm_game::world::Origin;
use vtm_mpnet::packet::Msg;
use vtm_mpnet::play_msg::{Create, Field, Walk, Word, ty};
use vtm_script::bridge::Guid;

use super::WorldGame;
use crate::hooks::Ctx;
use crate::nethost::{NONETSYNC, to_location};
use crate::netplay::HostCmd;

/// The take-off message `0x14`.
const TAKE_OFF: u8 = 0x14;

impl WorldGame {
    /// Whether the game hosts a network game in play.
    pub(crate) fn net_host(&self) -> bool {
        self.live.ui.borrow().net.borrow().hosting()
    }

    /// The host's first entry ([`crate::hooks::LocationRequest::Network`] on the host): the queued entry carried out.
    /// Whether a location runs.
    pub(super) fn net_host_start(&mut self, ctx: &mut Ctx) -> bool {
        let cmd = {
            let link = self.net_link();
            let mut l = link.borrow_mut();
            let i = l
                .host
                .cmds
                .iter()
                .position(|c| matches!(c, HostCmd::Enter { .. }));
            i.and_then(|i| l.host.cmds.remove(i))
        };
        let Some(HostCmd::Enter {
            location, entry, ..
        }) = cmd
        else {
            log::warn!("network game: the host's entry is not queued");
            return false;
        };
        let ok = self.net_host_first(ctx, location as usize, entry);
        self.net_link().borrow_mut().host.entering = None;
        if ok {
            self.net_link().borrow_mut().in_world = true;
        } else {
            self.live.net_host.set(false);
        }
        ok
    }

    /// `session` §17 item 1: the host's player made the party, the revive place entered as in single player.
    /// Rev 10: the Start loads no chronicle: the running chronicle is
    /// the one the host loaded at its hosting or at Load Saved (`mp save`
    /// §5.1, with the save's state), its flags, quest log, scripts and their state as they stand; only the save
    /// folder is prepared (a new game) and the location entered.
    fn net_host_first(&mut self, ctx: &mut Ctx, loc: usize, entry: i32) -> bool {
        self.open_install();
        let (chronicle, own, first_id, saved) = {
            let link = self.net_link();
            let mut l = link.borrow_mut();
            (
                l.host.chronicle.clone(),
                l.host.own.clone(),
                l.host.first_id,
                l.host.saved.take(),
            )
        };
        let Some(own) = own else {
            return false;
        };
        let loaded = self.live.st.borrow().chron.is_some();
        if !loaded {
            // A hosting made without the menus (no chronicle loaded at the hosting): loaded here, once, as the
            // hosting does.
            log::info!(
                "network game: no chronicle was loaded at the hosting; it is loaded at the start"
            );
            let ok = match &saved {
                Some(main) => super::chron::saved_chronicle_load(&self.handle, main),
                None => super::chron::forming_chronicle_load(&self.handle, &chronicle),
            };
            if !ok {
                log::error!(
                    "network game: chronicle {} cannot be loaded",
                    String::from_utf8_lossy(&chronicle)
                );
                return false;
            }
        }
        {
            let mut st = self.live.st.borrow_mut();
            st.kept_fade = None;
            if let Some(c) = st.chron.as_mut() {
                c.forming = false;
            }
            // `sync model` §4.1: every id the host gives out carries the host bit; the counter starts above
            // the ids its forming game gave the players.
            st.next_guid = st.next_guid.max(first_id as i32);
        }
        self.live.net_host.set(true);
        // `mp save` §4 item 4: a network save names the chronicle as the host loaded it (the list row's value,
        // the file name without its extension, its case kept; O `MP_DAInn`).
        if let Some(sec) = self
            .live
            .st
            .borrow_mut()
            .chron
            .as_mut()
            .and_then(|c| c.section.as_mut())
        {
            sec.file = vtm_formats::save::Name32::new(&chronicle);
        }
        vtm_game::services::codex::MessageLog::clear(&self.handle);
        match &saved {
            // `mp save` §5.2: the start of a game hosted from a save keeps the current save folder (the world
            // files Load Saved copied there); the save's state was restored at the Load.
            Some(main) => {
                let mut st = self.live.st.borrow_mut();
                st.next_guid = st.next_guid.max(main.next_thing_id as i32);
            }
            // §17 item 1: a game not hosted from a save prepares the current save folder as for a new game.
            None => self.handle.clear_current_saves(),
        }
        let template = String::from_utf8_lossy(&own.template).to_ascii_lowercase();
        {
            let mut st = self.live.st.borrow_mut();
            if let Some(c) = st.chron.as_mut() {
                c.party = own.thing as Guid;
                c.player = template.into_bytes();
                c.start_items = false;
            }
        }
        if !self.enter(ctx, loc, entry, -1) {
            return false;
        }
        if !own.name.is_empty() {
            vtm_game::services::misc::PlayerRecord::set_player_name(
                &self.handle,
                own.thing as Guid,
                &String::from_utf8_lossy(&own.name),
            );
        }
        // The host's character: its disciplines and sheet.
        if let Some(c) = self.handle.net_character(own.thing) {
            self.handle.net_apply_character(own.thing as Guid, &c);
        }
        if let Some(main) = &saved {
            // `save` §3.6: the teleport records as saved (the entry cleared them); §3.9 the shops.
            let mut st = self.live.st.borrow_mut();
            st.sys.seq.teleports.restore(&main.teleporters);
            st.sys.seq.teleport_work = Default::default();
            drop(st);
            if let Some(r) = self.handle.rpg() {
                r.items.restore_shops(&main.shops);
            }
        }
        true
    }

    /// The host's work at the end of a game frame, before the frame's location change: the session's queued work
    /// (a later entry of the host's player becomes the frame's `Jump`, a location made resident is built and the live
    /// one brought back), the scripts' location requests handed to the session, and what changed in the live location
    /// sent to its clients.
    pub(super) fn net_host_frame(&mut self, ctx: &mut Ctx) {
        if self.live.st.borrow().running.is_none() {
            return;
        }
        let link = self.net_link();
        // The scripts' requests of the frame go to the session; the host's own entry below is
        // the session's answer.
        let taken = {
            let mut st = self.live.st.borrow_mut();
            st.chron.as_mut().and_then(|c| {
                let r = c.locs.take_request()?;
                Some(match r {
                    LocRequest::Jump { loc, entry } => Some((loc as u32, entry)),
                    LocRequest::TakeExit { loc, exit } => c
                        .locs
                        .get(loc)
                        .and_then(|s| s.exits.get(exit))
                        .and_then(|x| x.to)
                        .map(|(d, e)| (d as u32, e)),
                    other => {
                        log::warn!(
                            "network game: location request {other:?} not carried out on the host"
                        );
                        None
                    }
                })
            })
        };
        if let Some(Some(j)) = taken {
            link.borrow_mut().host.jumps.push(j);
        }
        // A scripts' `TakeExit` / `PlayerJump` of one player went to the link at the call.
        let cmds: Vec<HostCmd> = link.borrow_mut().host.cmds.drain(..).collect();
        for c in cmds {
            match c {
                HostCmd::Enter {
                    location,
                    entry,
                    teleport,
                    end,
                } => {
                    let mut st = self.live.st.borrow_mut();
                    if let Some(c) = st.chron.as_mut() {
                        // `session` §19: a teleport used by the host's own player carries it to the teleport's
                        // other end as the single-player teleport does.
                        c.locs.set_request(if entry == -2 {
                            LocRequest::Teleport {
                                slot: teleport as usize,
                                to_place: end == 1,
                            }
                        } else {
                            LocRequest::Jump {
                                loc: location as usize,
                                entry: entry.max(0),
                            }
                        });
                    }
                    drop(st);
                    link.borrow_mut().host.entering = None;
                }
                HostCmd::Build(l) => {
                    let cur = self
                        .live
                        .st
                        .borrow()
                        .chron
                        .as_ref()
                        .and_then(|c| c.live_loc);
                    if cur != Some(l as usize) {
                        if !self.make_resident(ctx, l as usize) {
                            log::warn!("network game: location {l} cannot be built");
                        }
                        if let Some(c) = cur {
                            self.bring_live(c);
                        }
                    }
                }
            }
        }
        // `storyteller` §13 (elapsed time), §3, §5.2 (the camera follows the selection or the possessed actor).
        self.handle.st_frame();
        self.handle.st_sync_camera();
        self.net_host_changes();
        self.net_host_states();
        self.net_host_live_locations(ctx);
    }

    /// `session` §19, §20, §29, `scripts` §3.2, §3.5: every other location a client's
    /// player stands in is updated once in the frame, after the host's own, in location order: its world
    /// runs as the running one ([`crate::live::Handle::with_location`]) with the world update of a live location
    /// (things, AI, combat, disciplines, items, scripts and timers; nothing of the host's own view), and what changed
    /// there goes to its clients as for the host's own location. A location no player stands in any more is no
    /// longer updated and what its clients were told is forgotten; it stays resident.
    fn net_host_live_locations(&mut self, ctx: &mut Ctx) {
        let live = self.handle.net_refresh_live();
        let h = self.handle.clone();
        for l in &live {
            h.with_location(*l, || {
                if let Some(r) = self.handle.rpg() {
                    r.disc.begin_thing_pass();
                }
                self.update_world(ctx, true);
                self.net_host_changes();
                self.net_host_states();
            });
        }
        let cur = self
            .live
            .st
            .borrow()
            .chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .map(|l| l as u32);
        let link = self.net_link();
        let mut lk = link.borrow_mut();
        let keep = |l: &u32| Some(*l) == cur || live.contains(&(*l as usize));
        lk.host.known.retain(|l, _| keep(l));
        lk.host.states.retain(|l, _| keep(l));
    }

    /// `sync model` §5.1, §5.3: the state `0x04` of every thing of the live location whose state changed since
    /// the last frame (the engine finds the change by comparing what `0x04` carries, blood, mana and frenzy left out:
    /// they are the vitals'), to the thing's location, guaranteed (a weapon's plain); the thing then counts as ever
    /// modified (`THING_FLAG_EVERMODIFIED` set on it; the snapshot sends its state). The vitals `0x06` of each client
    /// slot's player whose blood, mana, frenzy or health changed, plain, to its own slot, and of an actor a client
    /// player feeds on, to the feeder's slot (slot 0 never).
    fn net_host_states(&mut self) {
        use vtm_mpnet::play_msg::{State, StateKind, Vitals};
        use vtm_mpnet::session::{Out, To};
        let link = self.net_link();
        // `THING_FLAG_EVERMODIFIED` (the mark a thing keeps once its state was sent) and `THING_FLAG_MODIFIED`.
        let (ever_bit, ever_bits) = {
            let codex = &self.live.st.borrow();
            codex.install.as_ref().map_or((0, 0), |i| {
                let ever = i.codex.flag("EVERMODIFIED");
                (ever, i.codex.flag("MODIFIED") | ever)
            })
        };
        let (loc, things) = {
            let st = self.live.st.borrow();
            let (Some(run), Some(c)) = (st.running.as_ref(), st.chron.as_ref()) else {
                return;
            };
            let Some(loc) = c.live_loc.map(|l| l as u32) else {
                return;
            };
            let things: Vec<u32> = (0..run.world.things.len())
                .filter(|&ti| {
                    let t = &run.world.things[ti];
                    !run.gone[ti]
                        && t.flags & NONETSYNC == 0
                        && t.sector.is_some()
                        && t.thing_type != vtm_game::world::thing::EXPLOSION_TYPE
                })
                .map(|ti| run.guid(ti) as u32)
                .collect();
            (loc, things)
        };
        let fresh = !link.borrow().host.states.contains_key(&loc);
        // The part of a state whose change sends it: the vitals and the marks left out.
        let key = |s: &State| {
            let mut k = *s;
            k.flags &= !ever_bits;
            if let StateKind::Actor {
                blood,
                mana,
                frenzy,
                ..
            } = &mut k.kind
            {
                *blood = 0.0;
                *mana = 0.0;
                *frenzy = 0.0;
            }
            k
        };
        let mut out = Vec::new();
        let mut now = std::collections::BTreeMap::new();
        for g in things {
            let Some(s) = self.handle.net_state(g as Guid) else {
                continue;
            };
            let before = link
                .borrow()
                .host
                .states
                .get(&loc)
                .and_then(|m| m.get(&g))
                .copied();
            match before {
                Some(b) if !fresh && key(&b) != key(&s) => {
                    let mut sent = s;
                    sent.flags |= ever_bits;
                    let guaranteed = !matches!(s.kind, StateKind::Weapon { .. });
                    out.push(crate::nethost::to_location(loc, sent.msg(), guaranteed));
                    link.borrow_mut().host.ever.insert(g);
                    let _ = self.handle.run(|r, _| {
                        if let Some(ti) = r.index_of(g as Guid) {
                            r.world.things[ti].flags |= ever_bit;
                        }
                    });
                }
                _ => {}
            }
            now.insert(g, s);
        }
        // Vitals.
        let players: Vec<(u32, u8)> = link
            .borrow()
            .host
            .players
            .values()
            .filter(|p| p.slot >= 1)
            .map(|p| (p.thing, p.slot))
            .collect();
        let mut watched: Vec<(u32, u8)> = players.clone();
        if let Some(r) = self.handle.rpg() {
            for &(p, k) in &players {
                if let Some(f) = r.disc.feed_of(p as Guid) {
                    watched.push((f.victim as u32, k));
                }
            }
        }
        let mut vitals = std::collections::BTreeMap::new();
        for (g, k) in watched {
            // Each player in the update of its own location (the running world).
            if self.handle.net_location_of(g as Guid) != Some(loc) {
                continue;
            }
            let v = self.handle.net_vitals(g as Guid);
            let before = link.borrow().host.vitals.get(&g).copied();
            if before.is_some_and(|b| b != v) {
                let m = Vitals {
                    id: g,
                    blood: v[0],
                    mana: v[1],
                    frenzy: v[2],
                    health: v[3],
                }
                .msg();
                out.push(Out::new(To::Slot(k), m, false));
            }
            vitals.insert(g, v);
        }
        let mut l = link.borrow_mut();
        l.host.states.insert(loc, now);
        l.host.vitals.extend(vitals);
        l.host.out.extend(out);
    }

    /// `sync model` §3 point 1, §7: the live location's walk legs started and walks ended, things spawned and
    /// gone since the last frame, as messages to the location's clients.
    fn net_host_changes(&mut self) {
        let link = self.net_link();
        let players: BTreeSet<u32> = {
            let l = link.borrow();
            l.host
                .players
                .keys()
                .copied()
                .chain(l.host.own.as_ref().map(|p| p.thing))
                .collect()
        };
        let st = self.live.st.borrow();
        let (Some(run), Some(c)) = (st.running.as_ref(), st.chron.as_ref()) else {
            return;
        };
        let Some(loc) = c.live_loc.map(|l| l as u32) else {
            return;
        };
        let mut l = link.borrow_mut();
        let host = &mut l.host;
        let fresh = !host.known.contains_key(&loc);
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        let mut known = host.known.remove(&loc).unwrap_or_default();
        for ti in 0..run.world.things.len() {
            if run.gone[ti] {
                continue;
            }
            let t = &run.world.things[ti];
            let g = run.guid(ti) as u32;
            if t.flags & NONETSYNC != 0 || t.sector.is_none() {
                continue;
            }
            seen.insert(g);
            if fresh {
                // What was sent of the location's walks before is forgotten with it.
                host.walks.remove(&g);
                known.insert(g);
            } else if !known.contains(&g) {
                known.insert(g);
                if t.origin == Origin::Spawned
                    && !players.contains(&g)
                    && t.thing_type != vtm_game::world::thing::EXPLOSION_TYPE
                {
                    out.push(to_location(
                        loc,
                        Create {
                            template: Field::of(t.tmpl.as_bytes()),
                            position: t.position,
                            angles: t.euler.unwrap_or_else(|| {
                                vtm_game::world::orient::reported(&t.rotation).map(|v| v as f32)
                            }),
                            location: loc as u16,
                            sector: t.sector.unwrap_or(0) as u16,
                            id: g,
                            extra: self
                                .handle
                                .net_create_extra(g as Guid, t.thing_type, t.count),
                        }
                        .msg(),
                        true,
                    ));
                }
            }
            let walker = run
                .sim
                .things
                .get(ti)
                .is_some_and(|m| m.move_kind == MoveKind::Walker);
            if !walker {
                continue;
            }
            match run.sim.walk(ti) {
                Some(w) => {
                    let end =
                        w.points[w.leg.min(w.points.len().saturating_sub(1))].map(|v| v as f32);
                    let speed = w.speed as f32;
                    if host.walks.get(&g) != Some(&(end, speed)) {
                        host.walks.insert(g, (end, speed));
                        let m = Walk {
                            id: g,
                            target: end,
                            speed,
                            flags: 0,
                            move_action: u8::from(run.sim.walk_is_action(ti)),
                        };
                        out.push(to_location(loc, m.msg(), false));
                    }
                }
                None => {
                    if let Some((_, speed)) = host.walks.remove(&g) {
                        let m = Walk {
                            id: g,
                            target: t.position,
                            speed,
                            flags: Walk::STOP,
                            move_action: 0,
                        };
                        out.push(to_location(loc, m.msg(), true));
                    }
                }
            }
        }
        if !fresh {
            let gone: Vec<u32> = known.difference(&seen).copied().collect();
            for g in gone {
                known.remove(&g);
                host.walks.remove(&g);
                if players.contains(&g) {
                    continue;
                }
                // `messages rpg` §5.3: an item an actor picked up is a pick-up for the location, not a removal.
                match self.handle.net_item_place(g as Guid) {
                    Some((holder, _)) => {
                        let mut b = (holder as u32).to_le_bytes().to_vec();
                        b.extend_from_slice(&g.to_le_bytes());
                        out.push(to_location(loc, Msg::new(ty::PICK_UP, b), true));
                        if let Some(inv) = host.inv.get_mut(&(holder as u32)) {
                            inv.insert(g, u32::MAX);
                        }
                    }
                    None => out.push(to_location(loc, Word::new(ty::REMOVE, g).msg(), true)),
                }
            }
        }
        host.known.insert(loc, known);
        // `messages rpg` §5.3 – §5.5: the players' inventories against the last frame (each player in the update
        // of the location it stands in).
        let mut inv_out = Vec::new();
        for &p in &players {
            if run.index_of(p as Guid).is_none_or(|ti| run.gone[ti]) {
                continue;
            }
            let now = self.handle.net_inventory(p as Guid);
            let before = host.inv.insert(p, now.clone());
            let Some(before) = before else { continue };
            for (&item, &place) in &now {
                match before.get(&item) {
                    // Picked up from the location this frame: sent above.
                    Some(&u32::MAX) => {}
                    None => {
                        let mut b = p.to_le_bytes().to_vec();
                        b.extend_from_slice(&item.to_le_bytes());
                        inv_out.push(to_location(loc, Msg::new(ty::PICK_UP, b), true));
                    }
                    Some(&old) if old != place && place & 0x1ff != 0 => {
                        let m = vtm_mpnet::play_msg::Wear {
                            actor: p,
                            item,
                            place,
                        }
                        .msg();
                        inv_out.push(vtm_mpnet::session::Out::new(
                            vtm_mpnet::session::To::World,
                            m,
                            true,
                        ));
                    }
                    Some(&old) if old != place && old & 0x1ff != 0 => {
                        let mut b = p.to_le_bytes().to_vec();
                        b.extend_from_slice(&item.to_le_bytes());
                        inv_out.push(vtm_mpnet::session::Out::new(
                            vtm_mpnet::session::To::World,
                            Msg::new(TAKE_OFF, b),
                            true,
                        ));
                    }
                    _ => {}
                }
            }
            for &item in before.keys() {
                if now.contains_key(&item) || seen.contains(&item) {
                    continue;
                }
                // An item used up or destroyed in the inventory (a drop into the location is its creation).
                if self.handle.net_item_place(item as Guid).is_none()
                    && run.index_of(item as Guid).is_none()
                {
                    inv_out.push(vtm_mpnet::session::Out::new(
                        vtm_mpnet::session::To::World,
                        Word::new(ty::REMOVE, item).msg(),
                        true,
                    ));
                }
            }
        }
        host.out.extend(out);
        host.out.extend(inv_out);
    }
}
