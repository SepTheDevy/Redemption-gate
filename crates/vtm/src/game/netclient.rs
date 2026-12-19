//! The running game as a client of a network game (`session` part 2, `sync model`,
//! `messages thing`, `messages seq` §8, `scripts` §3): the session's world calls,
//! queued in [`crate::netplay`], carried out on the game's world.
//!
//! - **Entering**: the chronicle loaded at the join stays the running one (rev 10: no chronicle
//!   load at an entry); at a travel every slot's player the client holds is carried into the new world as the same
//!   thing; the own player becomes the party (its slot's player, its template and name), and the location the host
//!   names is built from its files; the scene things take the host's ids from the location message's two bases
//!   (`sync model` §4.3: the level scene's records from the first base on, the location scene's from one above the
//!   second, or, with a second base of 0, after the level scene with one id between, VERIFICATION Q2690); every other
//!   thing of the build (default weapons, blade trails) takes an id of the client's own counter, without the host bit.
//!   The scripted things get their instances and constructors; no brain is made (the AI is the host's,
//!   §3) and no `beginscene` is raised. The own player stands nowhere until the host places it.
//! - **The snapshot and later messages**: the scene-id lists renumber or remove scene things;
//!   the places `0x1b` are taken at once (`sync model` §7.3; a slot's player the client does not hold yet is made
//!   from its template with the host's id and its slot name); the walks `0x09` walk the copy as told (§7.1, §7.2: a stop
//!   within 0.1 units ends where the copy is, else it walks on to the point); creates `0x03` and removals `0x10`.
//! - **The own placement**: the own player takes the place, the camera begins the location,
//!   and the scene begins as at a single-player location start, without `beginscene`.

use vtm_game::world::{Key, Origin, orient};
use vtm_mpnet::packet::Msg;
use vtm_mpnet::play_msg::{Create, Location, Place, Placement, SceneIds, Walk, Word, ty};
use vtm_script::bridge::Guid;
use vtm_trace::dump::Src;

use super::{Running, View, WorldGame};
use crate::hooks::Ctx;
use crate::netplay::{NetCmd, NetLink};

/// The guids of a location built for a client: the scene records from the bases, the party
/// slot the party's id, every other thing an id of the client's own counter from `next` on. Returns the next free
/// own id.
pub(crate) fn net_guids(run: &mut Running, next: i32, party: i32, bases: (u32, u32)) -> i32 {
    let (b0, b1) = bases;
    let n = run.world.things.len();
    let n0 = run.world.scenes[0].as_ref().map_or(0, |s| s.things.len()) as u32;
    let b1 = if b1 != 0 {
        b1.wrapping_add(1)
    } else {
        b0.wrapping_add(n0).wrapping_add(1)
    };
    let record = |t: &vtm_game::world::Thing| match t.scene_key.as_ref().unwrap_or(&t.key) {
        Key::Scene { index, .. } => Some(*index),
        _ => None,
    };
    let mut next = next;
    run.guids = vec![0; n];
    for ti in 0..n {
        let t = &run.world.things[ti];
        let host = match (t.origin, record(t)) {
            // A level-scene base of 0 (a location the host restored from its world file, Q2440): own ids until the
            // snapshot's list 0 gives the host's.
            (Origin::LevelScene, Some(r)) if b0 != 0 => Some(b0.wrapping_add(r)),
            (Origin::LocationScene, Some(r)) if b0 != 0 => Some(b1.wrapping_add(r)),
            _ => None,
        };
        run.guids[ti] = if run.world.party.contains(&ti) {
            run.gone[ti] = true;
            party
        } else if let Some(id) = host {
            id as i32
        } else {
            next += 1;
            next - 1
        };
    }
    run.by_guid = run.guids.iter().enumerate().map(|(i, &g)| (g, i)).collect();
    next
}

/// The rotation of a place's angles (pitch, roll, yaw; the reported angles of `load` §8.2).
fn rotation_of(angles: [f32; 3]) -> orient::Matrix {
    orient::matrix_of_composition(angles)
}

/// The rotation and position of a placement's pose (three axis vectors, then the position; `save` §1).
fn pose_of(p: &Placement) -> (orient::Matrix, [f32; 3]) {
    let a = &p.pose;
    (
        [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]],
        p.position(),
    )
}

/// How far from the host's end point a stopped copy may be put on it (`net_end_stops`): a few frame steps of a run.
const NET_STOP_SNAP: f32 = 4.0;

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl WorldGame {
    pub(super) fn net_link(&self) -> NetLink {
        self.live.ui.borrow().net.clone()
    }

    /// Whether the game is a client of a network game.
    pub(crate) fn net_client(&self) -> bool {
        self.live.net_client.get()
    }

    /// The start of a network game's location ([`crate::hooks::LocationRequest::Network`], after the own placement):
    /// every queued world call is carried out, the location message's build included. Whether a location runs.
    pub(super) fn net_start(&mut self, ctx: &mut Ctx) -> bool {
        let placed = self.net_commands(ctx, true);
        let running = self.live.st.borrow().running.is_some();
        if running {
            if !placed {
                log::warn!(
                    "network game: the location begins before the host placed the own player"
                );
            }
            self.net_begin_scene(ctx);
            self.net_link().borrow_mut().in_world = true;
        } else {
            self.live.net_client.set(false);
        }
        running
    }

    /// The end of a game frame of a network game's location: the world calls queued since are carried out, up to the
    /// next location message (a travel: its location begins with the request the own placement makes).
    pub(super) fn net_frame(&mut self, ctx: &mut Ctx) {
        if self.live.st.borrow().running.is_none() || !self.net_client() {
            return;
        }
        self.net_end_stops();
        self.net_commands(ctx, false);
    }

    /// `messages thing` §4.1: a walk the host ended (flags 4) stops at the target point. The copy walks there
    /// at the walk's speed; its arrival is decided frame by frame, so at a frame time other than the host's it comes to
    /// rest up to one step off the point (O: 0.575 units at 115 units per second, `same_things` of an
    /// engine client at another pace than its host). Once the copy has stopped, it is put on the point.
    fn net_end_stops(&mut self) {
        if self.net_stops.is_empty() {
            return;
        }
        let stops: Vec<(Guid, [f32; 3])> = self.net_stops.iter().map(|(g, p)| (*g, *p)).collect();
        for (g, target) in stops {
            let done = self
                .handle
                .run(|r, _| {
                    let Some(ti) = r.index_of(g) else { return true };
                    if r.gone[ti] {
                        return true;
                    }
                    if r.sim.is_moving(ti) {
                        return false;
                    }
                    if dist(r.world.things[ti].position, target) <= NET_STOP_SNAP {
                        r.sim.set_position(ti, target.map(f64::from));
                        r.sync_thing_from_sim(ti);
                    }
                    true
                })
                .unwrap_or(true);
            if done {
                self.net_stops.remove(&g);
            }
        }
    }

    /// Carries out the queued world calls; `enter`: a location message is carried out too (else the queue stops
    /// before it). Whether the own player was placed.
    fn net_commands(&mut self, ctx: &mut Ctx, enter: bool) -> bool {
        let link = self.net_link();
        let mut placed = false;
        loop {
            let cmd = {
                let mut l = link.borrow_mut();
                if !enter && matches!(l.cmds.front(), Some(NetCmd::Enter { .. })) {
                    break;
                }
                l.cmds.pop_front()
            };
            let Some(cmd) = cmd else { break };
            log::debug!(target: "vtm::net", "t={} {cmd:?}", ctx.t);
            match cmd {
                NetCmd::Enter { location, players } => {
                    if !self.net_enter(ctx, &location, &players) {
                        log::warn!(
                            "network game: location {} cannot be built",
                            location.location
                        );
                    }
                }
                NetCmd::Drop(thing) => self.net_take_out(thing as Guid),
                NetCmd::Place { placement, own } => {
                    self.net_placement(&placement, own);
                    placed |= own;
                }
                NetCmd::SceneIds(s) => self.net_scene_ids(&s),
                NetCmd::Msg(m) => self.net_msg(ctx, &m),
                NetCmd::Motion { speaker, motion } => self.net_motion(speaker as Guid, motion),
            }
        }
        self.flush(ctx, Src::Script);
        placed
    }

    /// `session` §18.3: the location the host names is built and the own player made the party, standing
    /// nowhere. Rev 10: the chronicle is the one the client loaded
    /// at its join, read at no entry; at a travel every slot's player the client holds
    /// (its own included) is taken out of the world it leaves with everything it holds and is the same thing in the
    /// new location's world. The world left is freed and the new
    /// location built from its files (whether a client keeps a location it left stays open, Q2280).
    fn net_enter(&mut self, ctx: &mut Ctx, l: &Location, players: &[u32]) -> bool {
        self.open_install();
        self.live.net_client.set(true);
        let (chronicle, own) = {
            let link = self.net_link();
            let link = link.borrow();
            (link.chronicle.clone(), link.own.clone())
        };
        let Some(own) = own else {
            return false;
        };
        let first = self.live.st.borrow().running.is_none();
        let party = own.thing as Guid;
        let carried = if first {
            if !self.net_joined_chronicle(&chronicle) {
                return false;
            }
            // `sync model` §3.3: on a client effects start and end only by the host's messages.
            if let Some(r) = self.handle.rpg() {
                r.disc.set_remote(true);
            }
            vtm_game::services::codex::MessageLog::clear(&self.handle);
            let template = String::from_utf8_lossy(&own.template).to_ascii_lowercase();
            let mut st = self.live.st.borrow_mut();
            st.kept_fade = None;
            if let Some(c) = st.chron.as_mut() {
                c.forming = false;
                c.party = party;
                c.player = template.into_bytes();
                c.start_items = false;
            }
            None
        } else {
            Some(self.net_leave_worlds(ctx, party, players))
        };
        let loc = l.location as usize;
        let Some(state) = self.locs_get(loc) else {
            return false;
        };
        // §18.3: the received scene name when the location's own differs (compared without regard to case).
        let scene = l.scene.text();
        let scene = if scene.eq_ignore_ascii_case(&state.scene) {
            state.scene.clone()
        } else {
            scene
        };
        if let Some(carried) = carried
            && let Some(c) = self.live.st.borrow_mut().chron.as_mut()
        {
            c.carried = Some(carried);
        }
        self.net_bases = Some((l.level_base, l.location_base));
        let built = self.load_world(ctx, loc, &state.level, &scene);
        self.net_bases = None;
        if !built {
            return false;
        }
        self.locs_mark_entered(loc);
        self.place_party(loc, super::chron::Spot::Entrance(l.entry));
        if first {
            // The own player is the slot's: its name is the slot name.
            if !own.name.is_empty() {
                vtm_game::services::misc::PlayerRecord::set_player_name(
                    &self.handle,
                    party,
                    &String::from_utf8_lossy(&own.name),
                );
            }
            // The own character's disciplines and sheet.
            if let Some(c) = self.handle.net_character(own.thing) {
                self.handle.net_apply_character(party, &c);
            }
        }
        // `messages thing` rev 5 §5.1: on a client its own player carries no
        // `THING_AF_PARTY`, although it is the party's slot 0 (O: 20 of 20 original clients' dumps, at every checkpoint
        // and every entry); the location's build gave the party player the mark.
        self.handle.run(|r, i| {
            if let Some(ti) = r.index_of(party) {
                r.world.things[ti].actor_flags &= !i.codex.actor_flag("PARTY");
            }
        });
        // §18.3: every slot's player stands nowhere until the host places it (or its place `0x1b` comes).
        for &p in players {
            self.net_take_out(p as Guid);
        }
        self.net_take_out(party);
        true
    }

    /// The chronicle a client runs: the one it loaded at its join (`mp screens` §8.3 step 4; `session`
    /// rev 10 §18.3: no chronicle file, manifest or chronicle script at an entry). A join that loaded none (a session
    /// made without the menus) loads the advertised chronicle here, once, as the join does.
    fn net_joined_chronicle(&mut self, chronicle: &[u8]) -> bool {
        let loaded = self.live.st.borrow().chron.is_some();
        if loaded {
            return true;
        }
        log::info!(
            "network game: no chronicle was loaded at the join; it is loaded at the first entry"
        );
        if !super::chron::forming_chronicle_load(&self.handle, chronicle) {
            log::error!(
                "network game: chronicle {} cannot be loaded",
                String::from_utf8_lossy(chronicle)
            );
            return false;
        }
        true
    }

    /// A client's travel: every slot's
    /// player it holds — its own first, then the others in slot order — is taken out of the worlds with its inventory
    /// and hand items, blade trails, animation, region states and script; then every world the client holds is freed
    /// (its things' scripts destroyed) and no location counts as resident. The members are put into the new world
    /// when the party is placed (`place_party`), the own one into the party's slot.
    fn net_leave_worlds(
        &mut self,
        ctx: &mut Ctx,
        party: Guid,
        players: &[u32],
    ) -> super::chron::Carried {
        // The scene of the location left ends (as a leave does, `startup loop` §8): its `endscene`, the
        // conversation's scene end, the members' walk stops, the emitters; the things' scripts are destroyed with the
        // world below, the carried players' kept.
        self.kept_selectors = self
            .live
            .st
            .borrow()
            .running
            .as_ref()
            .and_then(|r| r.selectors.clone());
        if let Some(host) = self.live.host.borrow().clone() {
            self.flush_left(ctx);
            self.script_clock(ctx);
            host.end_scene(-1);
            if let Some(c) = self.handle.conv() {
                c.scene_end();
            }
            self.flush(ctx, Src::Script);
            self.handle.scene_end_walk_stops();
            if let Some(r) = self.live.st.borrow_mut().running.as_mut() {
                r.scene.particles.location_start();
            }
        }
        let mut order: Vec<Guid> = vec![party];
        order.extend(
            players
                .iter()
                .map(|&p| p as Guid)
                .filter(|&p| p != party && p != 0),
        );
        let held: Vec<(Guid, Vec<Guid>)> = order
            .iter()
            .map(|&g| {
                let v = self
                    .handle
                    .rpg()
                    .map(|r| {
                        let mut v = r.items.inventory(g);
                        v.extend(r.items.hand(g));
                        v
                    })
                    .unwrap_or_default();
                (g, v)
            })
            .collect();
        let mut members = Vec::new();
        let locs: Vec<usize> = {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let Some(c) = st.chron.as_mut() else {
                return super::chron::Carried::default();
            };
            for (g, held) in &held {
                // A player taken out (`gone`) is still the client's: it comes back into the world for the take.
                let world = match st.running.as_mut() {
                    Some(r) if r.by_guid.contains_key(g) => Some(r),
                    _ => c.parked.values_mut().find(|r| r.by_guid.contains_key(g)),
                };
                if let Some(r) = world
                    && let Some(&ti) = r.by_guid.get(g)
                {
                    r.gone[ti] = false;
                    if let Some(m) = super::chron::take_member(r, *g, held, *g == party) {
                        members.push(m);
                    }
                }
            }
            c.party_at = None;
            c.live_loc
                .into_iter()
                .chain(c.parked.keys().copied())
                .collect()
        };
        for l in locs {
            self.free_location(ctx, l);
            let mut st = self.live.st.borrow_mut();
            if let Some(c) = st.chron.as_mut() {
                c.locs.mark_resident(l, false);
            }
        }
        self.live.st.borrow_mut().kept_fade = None;
        super::chron::Carried { members }
    }

    /// The location's state of the running chronicle.
    fn locs_get(&self, loc: usize) -> Option<vtm_game::rpg::quest::location::LocationState> {
        let st = self.live.st.borrow();
        st.chron.as_ref().and_then(|c| c.locs.get(loc).cloned())
    }

    fn locs_mark_entered(&self, loc: usize) {
        let mut st = self.live.st.borrow_mut();
        if let Some(c) = st.chron.as_mut() {
            c.locs.mark_resident(loc, true);
            c.locs.mark_used(loc);
            c.locs.set_entered(loc);
        }
    }

    /// `session` §18.3: a player taken out of the client's world (its walk stopped; it stands nowhere).
    fn net_take_out(&mut self, g: Guid) {
        self.handle.run(|r, _| {
            if let Some(ti) = r.index_of(g) {
                r.sim.stop(ti);
                r.gone[ti] = true;
            }
        });
    }

    /// Puts thing `ti` at a place (a placement or `0x1b`, `sync model` §7.3: at once, the motion stopped); a thing
    /// out of the world comes into it there.
    fn net_put(
        &mut self,
        g: Guid,
        pos: [f32; 3],
        rot: orient::Matrix,
        sector: usize,
        angles: Option<[f32; 3]>,
    ) {
        let mut st = self.live.st.borrow_mut();
        let st = &mut *st;
        let (Some(run), Some(install)) = (st.running.as_mut(), st.install.as_ref()) else {
            return;
        };
        // A thing out of the world (`gone`) is held too: it comes into the world at the place.
        let Some(&ti) = run.by_guid.get(&g) else {
            return;
        };
        if sector >= run.world.sectors.len() {
            return;
        }
        run.sim.stop(ti);
        if run.gone[ti] {
            run.gone[ti] = false;
            let t = &mut run.world.things[ti];
            t.position = pos;
            t.rotation = rot;
            t.euler = None;
            t.sector = Some(sector);
            let mt = super::move_thing(install, &run.world, ti, &mut run.assets);
            run.sim.replace(ti, mt);
            run.yaws[ti] = run.sim.things[ti].yaw;
            run.angles[ti] = run.sim.things[ti].angles;
        } else {
            run.sim.set_position(ti, pos.map(f64::from));
            run.sync_thing_from_sim(ti);
            run.keep_rotation(ti, rot, angles);
        }
    }

    /// `messages seq` §8.1: a player placed in the client's location; the own one begins the scene.
    fn net_placement(&mut self, p: &Placement, own: bool) {
        let g = p.thing as Guid;
        if !own {
            self.net_player_thing(g, p.sector & 0xffff);
        }
        let (rot, pos) = pose_of(p);
        self.net_put(g, pos, rot, (p.sector & 0xffff) as usize, None);
        if own {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            if let (Some(run), Some(install)) = (st.running.as_mut(), st.install.as_ref()) {
                let mut camera = std::mem::take(&mut run.camera);
                camera.begin_location(&View::of(run, install));
                run.camera = camera;
            }
        }
    }

    /// A slot's player the client does not hold yet (a place or placement names it): made from its template with the
    /// host's id and its slot's name, outside any action (no brain: the AI is the host's).
    fn net_player_thing(&mut self, g: Guid, sector: u32) {
        if self
            .handle
            .run(|r, _| r.by_guid.contains_key(&g))
            .unwrap_or(true)
        {
            return;
        }
        let Some(p) = self.net_link().borrow().player(g as u32).cloned() else {
            return;
        };
        let template = String::from_utf8_lossy(&p.template).to_ascii_lowercase();
        let made = self.net_create(g, &template, [0.0; 3], orient::IDENTITY, sector as usize);
        if made {
            if !p.name.is_empty() {
                vtm_game::services::misc::PlayerRecord::set_player_name(
                    &self.handle,
                    g,
                    &String::from_utf8_lossy(&p.name),
                );
            }
            self.net_take_out(g);
        }
    }

    /// Makes a thing of `template` with the host's id `g` (`sync model` §4.2: a thing of the client holding the
    /// id is renumbered from the client's own counter).
    fn net_create(
        &mut self,
        g: Guid,
        template: &str,
        pos: [f32; 3],
        rot: orient::Matrix,
        sector: usize,
    ) -> bool {
        // `messages thing` §3.1: a sector number not below the level's sector count: ignored.
        let sectors = self.handle.run(|r, _| r.world.sectors.len()).unwrap_or(0);
        if sector >= sectors {
            return false;
        }
        self.net_make_room(g);
        let lower = template.to_ascii_lowercase();
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            let n = st.spawned.get(&lower).copied().unwrap_or(0) + 1;
            st.spawned.insert(lower.clone(), n);
            st.reserved
                .entry(lower.clone())
                .or_default()
                .push_back((g, n));
        }
        let made = self.handle.create_thing(template, pos, rot, Some(sector));
        // A reservation the creation did not take (no such template) is dropped.
        {
            let mut st = self.live.st.borrow_mut();
            if let Some(q) = st.reserved.get_mut(&lower) {
                q.retain(|(id, _)| *id != g);
            }
        }
        if made == 0 {
            return false;
        }
        // `sync model` §3: the AI is the host's.
        self.handle.drop_brains(&[made]);
        made == g
    }

    /// `sync model` §4.2: a thing of the client that holds `g` takes a fresh id of the client's own counter.
    fn net_make_room(&mut self, g: Guid) {
        let mut st = self.live.st.borrow_mut();
        let st = &mut *st;
        let Some(run) = st.running.as_mut() else {
            return;
        };
        let Some(&ti) = run.by_guid.get(&g) else {
            return;
        };
        let fresh = st.next_guid;
        st.next_guid += 1;
        run.guids[ti] = fresh;
        run.by_guid.remove(&g);
        run.by_guid.insert(fresh, ti);
    }

    /// `messages seq` §8.2: the scene ids of the current location, record by record: a different id renumbers
    /// the client's thing of that record, 0 removes it.
    fn net_scene_ids(&mut self, s: &SceneIds) {
        let origin = if s.list == 0 {
            Origin::LevelScene
        } else {
            Origin::LocationScene
        };
        let records: Vec<(u32, Guid)> = self
            .handle
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| r.world.things[ti].origin == origin && !r.gone[ti])
                    .filter_map(|ti| {
                        let t = &r.world.things[ti];
                        match t.scene_key.as_ref().unwrap_or(&t.key) {
                            Key::Scene { index, .. } => Some((*index, r.guid(ti))),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (i, id) in s.ids.iter().enumerate() {
            let r = u32::from(s.start) + i as u32;
            let Some(&(_, local)) = records.iter().find(|(x, _)| *x == r) else {
                continue;
            };
            if *id as Guid == local {
                continue;
            }
            if *id == 0 {
                self.handle.remove_thing(local);
                continue;
            }
            let id = *id as Guid;
            self.net_make_room(id);
            self.handle.run(|run, _| {
                if let Some(&ti) = run.by_guid.get(&local) {
                    run.guids[ti] = id;
                    run.by_guid.remove(&local);
                    run.by_guid.insert(id, ti);
                }
            });
        }
    }

    /// A thing message of play, by its receiver rule; unknown ids are ignored.
    fn net_msg(&mut self, _ctx: &mut Ctx, m: &Msg) {
        match m.ty {
            ty::CREATE => {
                let Some(c) = Create::decode(&m.body) else {
                    return;
                };
                if !self.net_current(u32::from(c.location)) {
                    return;
                }
                let template = String::from_utf8_lossy(&c.template.text()).into_owned();
                self.net_create(
                    c.id as Guid,
                    &template,
                    c.position,
                    rotation_of(c.angles),
                    usize::from(c.sector),
                );
            }
            ty::PLACE => {
                let Some(p) = Place::decode(&m.body) else {
                    return;
                };
                if !self.net_current(p.sector >> 16) {
                    return;
                }
                let g = p.id as Guid;
                self.net_player_thing(g, p.sector & 0xffff);
                self.net_put(
                    g,
                    p.position,
                    rotation_of(p.angles),
                    (p.sector & 0xffff) as usize,
                    Some(p.angles),
                );
            }
            ty::WALK => {
                let Some(w) = Walk::decode(&m.body) else {
                    return;
                };
                self.net_walk(&w);
            }
            ty::REMOVE => {
                if let Some(w) = Word::decode(ty::REMOVE, &m.body) {
                    let g = w.value as Guid;
                    let known = self
                        .handle
                        .run(|r, _| r.index_of(g).is_some())
                        .unwrap_or(false);
                    if known {
                        self.handle.remove_thing(g);
                    }
                }
            }
            _ => {
                // `messages rpg`, `messages thing` §5, §6.2: the host's rules of play.
                self.handle.0.net_from_host.set(true);
                self.handle.net_apply_rpg(m);
                self.handle.0.net_from_host.set(false);
            }
        }
    }

    /// Whether the location of a sector word or message is the client's current one.
    fn net_current(&self, location: u32) -> bool {
        let st = self.live.st.borrow();
        st.chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .is_some_and(|l| l as u32 == location)
    }

    /// `sync model` §7.1, §7.2: the copy walks towards the point at the speed; a stop within 0.1 units ends
    /// where the copy is, otherwise the copy walks on to the point (its arrival ends the walk).
    fn net_walk(&mut self, w: &Walk) {
        let g = w.id as Guid;
        let at = self
            .handle
            .run(|r, _| {
                r.index_of(g)
                    .filter(|&ti| !r.gone[ti])
                    .map(|ti| r.world.things[ti].position)
            })
            .flatten();
        let Some(at) = at else { return };
        self.net_stops.remove(&g);
        if w.flags == Walk::STOP && dist(at, w.target) <= 0.1 {
            self.handle.run(|r, _| {
                if let Some(ti) = r.index_of(g) {
                    r.sim.stop(ti);
                }
            });
            return;
        }
        let ok = vtm_game::services::actor::ActorMovement::send_to_pos(
            &self.handle,
            g,
            w.target,
            w.speed,
        );
        if ok && w.flags == Walk::STOP {
            self.net_stops.insert(g, w.target);
        }
        if !ok && w.flags == Walk::STOP {
            // A stop the copy cannot walk to: the place is taken (the copy must end where the host's thing stands).
            self.handle.run(|r, _| {
                if let Some(ti) = r.index_of(g) {
                    r.sim.stop(ti);
                    r.sim.set_position(ti, w.target.map(f64::from));
                    r.sync_thing_from_sim(ti);
                }
            });
        }
    }

    /// `messages seq` §2.4: a chat speaker in the client's location plays its emote's gesture (on the base
    /// layer at speed 30), or the talk motion when it does not walk.
    fn net_motion(&mut self, g: Guid, motion: Option<u32>) {
        let walking = self
            .handle
            .run(|r, _| r.index_of(g).map(|ti| r.sim.is_moving(ti)))
            .flatten();
        let Some(walking) = walking else { return };
        let m = match motion {
            Some(m) => m,
            None if !walking => vtm_mpnet::session::MOTION_TALK,
            None => return,
        };
        vtm_game::services::thing::Animation::play_motion(&self.handle, g, m as i32, true, 30.0);
    }

    /// The scene of the network game's location begins (as at a single-player location start, `messages seq`
    /// §8.1), without `beginscene`, the location save and the autosave.
    fn net_begin_scene(&mut self, ctx: &mut Ctx) {
        self.live
            .ui
            .borrow_mut()
            .commands
            .push(crate::live::UiCommand::SceneBegins);
        self.scene_sound(ctx);
        self.handle.build_cast();
    }
}
