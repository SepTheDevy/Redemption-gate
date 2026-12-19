//! Teleports of `CodexSequence.CreateTeleporter` / `ActivateTeleporter` and
//! their saved records.
//!
//! A teleport joins two things, its ends: the **place end**, made from the first template at the party portal place,
//! and the **caster end**, made from the second template next to the thing the teleport is made for (its actor).
//! Using one end carries the party to the other at the end of the frame, as a location change. The 16 slots are the
//! 16 records of the main file.

use vtm_script::bridge::Guid;

use super::Handle;

/// Teleport slots.
pub const SLOTS: usize = 16;
/// Flag bit 0: the teleport is kept (both ends and its slot) through replacement and use.
pub const KEEP: i32 = 0x1;
/// Flag bit 1: the place end is kept.
pub const KEEP_PLACE: i32 = 0x2;
/// Flag bit 2: the caster end is kept.
pub const KEEP_CASTER: i32 = 0x4;
/// Set by the engine for a use from the place end.
pub const USED_FROM_PLACE: i32 = 0x100;
/// `LOCATION_FLAG_NOTELEPORTS`: no teleport is made in such a location.
pub const LOCATION_FLAG_NOTELEPORTS: i32 = 0x20;

/// One teleport record: its seven words in file order. A slot whose actor is 0 is free; a freed slot
/// keeps its other words until it is used again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The portal location (the place end's location).
    pub dest_loc: i32,
    /// The place end.
    pub dest_thing: Guid,
    /// The actor's location (the caster end's location).
    pub src_loc: i32,
    /// The caster end.
    pub src_thing: Guid,
    pub flags: i32,
    /// The thing the teleport was made for; 0: the slot is free.
    pub actor: Guid,
    /// Game time in ms at the creation plus the duration, 0 for no duration. Nothing reads it.
    pub expiry: i32,
}

impl Record {
    /// The seven words in file order.
    pub fn words(&self) -> [i32; 7] {
        [
            self.dest_loc,
            self.dest_thing,
            self.src_loc,
            self.src_thing,
            self.flags,
            self.actor,
            self.expiry,
        ]
    }

    /// A record read from a file, as read.
    pub fn of_words(w: &[i32; 7]) -> Record {
        Record {
            dest_loc: w[0],
            dest_thing: w[1],
            src_loc: w[2],
            src_thing: w[3],
            flags: w[4],
            actor: w[5],
            expiry: w[6],
        }
    }

    pub fn in_use(&self) -> bool {
        self.actor != 0
    }

    /// The place end (location, thing) as an end to remove under the flag rules: kept with bit 0 or bit 1.
    fn place_to_remove(&self) -> Option<(i32, Guid)> {
        (self.flags & (KEEP | KEEP_PLACE) == 0 && self.dest_thing != 0)
            .then_some((self.dest_loc, self.dest_thing))
    }

    /// The caster end as an end to remove: kept with bit 0 or bit 2.
    fn caster_to_remove(&self) -> Option<(i32, Guid)> {
        (self.flags & (KEEP | KEEP_CASTER) == 0 && self.src_thing != 0)
            .then_some((self.src_loc, self.src_thing))
    }
}

/// Which end of a teleport a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Place,
    Caster,
}

/// The ends to remove after a step, as (location, thing).
pub type Removals = Vec<(i32, Guid)>;

/// The 16 teleport slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Teleports {
    pub slots: [Record; SLOTS],
}

impl Teleports {
    /// Entering a chronicle clears every record.
    pub fn clear(&mut self) {
        self.slots = [Record::default(); SLOTS];
    }

    /// The 16 records as saved.
    pub fn words(&self) -> Vec<[i32; 7]> {
        self.slots.iter().map(Record::words).collect()
    }

    /// A load restores all 16 records as read; missing ones are empty.
    pub fn restore(&mut self, words: &[[i32; 7]]) {
        self.clear();
        for (s, w) in self.slots.iter_mut().zip(words) {
            *s = Record::of_words(w);
        }
    }

    /// The actor's earlier teleport: the first slot in use, in slot order, whose actor `owns`
    /// accepts (for a party player: any party player; otherwise the thing itself). Only that first one is looked at.
    pub fn earlier(&self, owns: impl Fn(Guid) -> bool) -> Option<usize> {
        self.slots.iter().position(|r| r.in_use() && owns(r.actor))
    }

    /// Gives up the teleport of `slot`: its place end is removed unless bit 0 or 1, its caster end unless bit 0 or 2,
    /// and its slot is freed unless bit 0 (the freed slot keeps its other words).
    pub fn give_up(&mut self, slot: usize) -> Removals {
        let r = &mut self.slots[slot];
        let out = r
            .place_to_remove()
            .into_iter()
            .chain(r.caster_to_remove())
            .collect();
        if r.flags & KEEP == 0 {
            r.actor = 0;
        }
        out
    }

    /// The first free slot, `None` when 16 teleports are in use.
    pub fn free_slot(&self) -> Option<usize> {
        self.slots.iter().position(|r| !r.in_use())
    }

    /// The teleport that `thing` is an end of, and which end: the first of the 16 records, **in use or freed**, that
    /// names it (§6.6 rev 5, Q96 b: a freeing clears only the actor, so an end kept by bit 1 or 2 still works until a
    /// new teleport takes the slot and overwrites the record).
    pub fn end_of(&self, thing: Guid) -> Option<(usize, End)> {
        if thing == 0 {
            return None;
        }
        self.slots.iter().enumerate().find_map(|(i, r)| {
            if r.dest_thing == thing {
                Some((i, End::Place))
            } else if r.src_thing == thing {
                Some((i, End::Caster))
            } else {
                None
            }
        })
    }

    /// A use from the place end: the teleport is marked (flag 100 hex); the place end is removed at once unless
    /// bit 0 or 1. Returns that removal and the caster end (location, thing), which gets `THING_FLAG_SAVENEVER`.
    pub fn use_place_end(&mut self, slot: usize) -> (Removals, (i32, Guid)) {
        let r = &mut self.slots[slot];
        r.flags |= USED_FROM_PLACE;
        (
            r.place_to_remove().into_iter().collect(),
            (r.src_loc, r.src_thing),
        )
    }

    /// The arrival after a use from the place end: the caster end is removed unless bit 0 or 2, the slot freed unless
    /// bit 0. A teleport used from the caster end keeps both ends and stays usable (nothing changes).
    pub fn arrived(&mut self, slot: usize) -> Removals {
        let r = &mut self.slots[slot];
        if r.flags & USED_FROM_PLACE == 0 {
            return Vec::new();
        }
        let out = r.caster_to_remove().into_iter().collect();
        if r.flags & KEEP == 0 {
            r.actor = 0;
        }
        out
    }

    /// The target end no longer exists (or is in no world): the ends are removed under the flag rules and the slot is
    /// freed whatever the flags.
    pub fn failed(&mut self, slot: usize) -> Removals {
        let r = &mut self.slots[slot];
        let out = r
            .place_to_remove()
            .into_iter()
            .chain(r.caster_to_remove())
            .collect();
        r.actor = 0;
        out
    }
}

/// A place for a thing: position, rotation and sector.
type Placement = ([f32; 3], [[f32; 3]; 3], Option<usize>);

/// What the end of the frame has to do for the teleports: place ends to make in a portal location that is not the
/// current one (slots), and the locations whose saved states are to be written to the current save folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub place_ends: Vec<PendingPlace>,
    /// Ends to remove in a location that is not resident: (location, thing).
    pub removals: Vec<(usize, Guid)>,
    pub writes: Vec<usize>,
}

/// A place end to make at the end of the frame in the portal location (`template` at the portal entry's place).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPlace {
    pub slot: usize,
    pub template: String,
    pub loc: usize,
    pub entry: i32,
}

impl Handle {
    /// The current location (the developer start's one location is 0).
    fn live_location(&self) -> i32 {
        self.st()
            .chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .map_or(0, |l| l as i32)
    }

    /// Whether `g` is a player with `THING_AF_PARTY` (the party rule of the replacement, §6.6).
    fn party_player(&self, g: Guid) -> bool {
        self.on(g, |r, ti, i| {
            let t = &r.world.things[ti];
            Some(t.thing_type) == i.codex.type_value("PLAYER")
                && t.actor_flags & i.codex.actor_flag("PARTY") != 0
        })
        .unwrap_or(false)
    }

    /// Writes the saved state of location `loc` to the current save folder (§6.6: "Both locations' saved states are
    /// written to the current save folder at once"): the current location at once, another resident location at the
    /// end of the frame, where its world can be made the live one. Rev 5: the ordinary world write of a
    /// location change, so the scripts of the location's saved things get `save(0)` first and the file holds their
    /// current data (the clock goes into no file written here).
    fn write_location_of(&self, loc: i32) {
        let Ok(l) = usize::try_from(loc) else { return };
        if loc != self.live_location() {
            self.st().sys.seq.teleport_work.writes.push(l);
            return;
        }
        if let Some(host) = self.host() {
            let things = self.run(|r, _| r.entry_order()).unwrap_or_default();
            crate::live::seq::save_world(self, &host, &things);
        }
        use vtm_trace::dump::{Event as DumpEvent, OpenEvent as FileOpen, OpenMode, Src};
        let clock = crate::live::save::clock_state(&[0; vtm_formats::save::CLOCK_WORDS]);
        let opens = self.write_location(&clock);
        let mut st = self.st();
        let t = st.t;
        for o in opens {
            st.streams.push(DumpEvent::Open(FileOpen {
                t,
                src: Src::Engine,
                res: o.path,
                mode: if o.mode == 'w' {
                    OpenMode::W
                } else {
                    OpenMode::R
                },
                ok: o.ok,
            }));
        }
    }

    /// Removes an end in its location: in the current world it is removed as `Remove` does (listed with
    /// `THING_FLAG_REMOVE`, gone at the next update); in another resident world it is marked so; in a location that is
    /// not resident it is removed at the end of the frame, after the location is made resident (§6.6 rev 5, Q96 a;
    /// [`TELEPORT_LIMIT`]: there, not inside the call). The location's state is written.
    fn remove_end(&self, loc: i32, thing: Guid) {
        let resident = usize::try_from(loc).ok().is_some_and(|l| {
            loc == self.live_location()
                || self
                    .st()
                    .chron
                    .as_ref()
                    .is_some_and(|c| c.parked.contains_key(&l))
        });
        if !resident && let Ok(l) = usize::try_from(loc) {
            self.st().sys.seq.teleport_work.removals.push((l, thing));
            return;
        }
        if loc == self.live_location() {
            self.remove_thing(thing);
        } else {
            let mut st = self.st();
            let st = &mut *st;
            let world = usize::try_from(loc)
                .ok()
                .and_then(|l| st.chron.as_mut()?.parked.get_mut(&l));
            match (world, st.install.as_ref()) {
                (Some(run), Some(i)) => {
                    if let Some(ti) = run.index_of(thing) {
                        run.world.things[ti].flags |= i.codex.flag("REMOVE");
                        if !run.to_delete.contains(&ti) {
                            run.to_delete.push(ti);
                        }
                    }
                }
                _ => log::info!("teleport end {thing} in location {loc}: no world, kept"),
            }
        }
        self.write_location_of(loc);
    }

    /// `CreateTeleporter(thing, template1, template2, duration, flags)` after the native's checks: the native
    /// answers true whether or not a teleport is made.
    pub(crate) fn teleport_create(
        &self,
        actor: Guid,
        template1: &[u8],
        template2: &[u8],
        duration: i32,
        flags: i32,
    ) {
        use vtm_game::services::seq::Chronicle;
        let actor_loc = self.live_location();
        // No teleport in a location with `LOCATION_FLAG_NOTELEPORTS`; the earlier teleport is kept then.
        if Chronicle::location_flags(self, actor_loc) & LOCATION_FLAG_NOTELEPORTS != 0 {
            log::debug!("CreateTeleporter({actor}): LOCATION_FLAG_NOTELEPORTS, no teleport");
            return;
        }
        // The actor's earlier teleport is given up (for a party player: the first one of any party player).
        let party = self.party_player(actor);
        let slots = self.st().sys.seq.teleports.clone();
        let earlier = slots.earlier(|a| {
            if party {
                a == actor || self.party_player(a)
            } else {
                a == actor
            }
        });
        if let Some(slot) = earlier {
            let gone = self.st().sys.seq.teleports.give_up(slot);
            for (loc, thing) in gone {
                self.remove_end(loc, thing);
            }
        }
        let Some(slot) = self.st().sys.seq.teleports.free_slot() else {
            log::debug!("CreateTeleporter({actor}): 16 teleports in use");
            return;
        };
        let (portal_loc, portal_entry) = self.st().sys.seq.portal;
        let resolvable = usize::try_from(portal_loc).is_ok_and(|l| {
            self.st()
                .chron
                .as_ref()
                .map_or(l == 0, |c| l < c.locs.len().max(1))
        });
        if !resolvable {
            log::debug!("CreateTeleporter({actor}): portal location {portal_loc} cannot be found");
            return;
        }
        let t1 = String::from_utf8_lossy(template1).into_owned();
        let t2 = String::from_utf8_lossy(template2).into_owned();
        // The portal place of the current location (the place end is made after the caster end: the probe's ids, 17
        // for the caster end and 18 for the place end).
        let here = portal_loc == actor_loc;
        let place = if here {
            match self.portal_place(portal_entry) {
                Some(p) => Some(p),
                None => {
                    log::debug!(
                        "CreateTeleporter({actor}): the portal place has no entrance place"
                    );
                    return;
                }
            }
        } else {
            None
        };
        // The caster end, next to the actor by the place-near rule (distance 0, no flags).
        let Some(caster) = self.make_caster_end(actor, &t2) else {
            log::debug!("CreateTeleporter({actor}): the caster end finds no place");
            return;
        };
        let place_end = match place {
            Some((pos, rot, sector)) => {
                let g = self.create_thing(&t1, pos, rot, sector);
                if g == 0 {
                    self.remove_thing(caster);
                    return;
                }
                g
            }
            None => 0,
        };
        let expiry = if duration == 0 {
            0
        } else {
            (self.st().game_ms as i32).wrapping_add(duration)
        };
        self.st().sys.seq.teleports.slots[slot] = Record {
            dest_loc: portal_loc,
            dest_thing: place_end,
            src_loc: actor_loc,
            src_thing: caster,
            flags,
            actor,
            expiry,
        };
        if !here && let Ok(loc) = usize::try_from(portal_loc) {
            // A portal location that is not the current one: its place end is made at the end of the frame, where the
            // location is made resident ([`TELEPORT_LIMIT`]).
            self.st()
                .sys
                .seq
                .teleport_work
                .place_ends
                .push(PendingPlace {
                    slot,
                    template: t1,
                    loc,
                    entry: portal_entry,
                });
        }
        self.write_location_of(actor_loc);
        self.write_location_of(portal_loc);
    }

    /// The portal place of the current world: the entrance place found for (portal entry, member 1) by the look-up
    /// of `natives misc` §3.3, as position, rotation and sector.
    fn portal_place(&self, entry: i32) -> Option<Placement> {
        self.run(|r, _| {
            let places = r.world.entrance_places();
            vtm_game::world::load::find_place(places, entry, 1).map(|pl| {
                (
                    pl.position,
                    vtm_game::world::orient::matrix_of_rows(pl.rotation),
                    Some(pl.sector as usize),
                )
            })
        })
        .flatten()
    }

    /// The caster end of `template` next to `actor` (`natives thing` §4.1 `SpawnThingNear` with distance 0 and no
    /// flags); `None` when the actor is in no sector, the template makes nothing or no candidate is acceptable (the
    /// made thing is then discarded).
    fn make_caster_end(&self, actor: Guid, template: &str) -> Option<Guid> {
        let (pos, rot, sector, ri, no_scatter) = self.on(actor, |r, ti, i| {
            let t = &r.world.things[ti];
            let no_scatter = t.flags & i.codex.flag("NOSCATTER") != 0;
            (t.position, t.rotation, t.sector, ti, no_scatter)
        })?;
        sector?;
        let mut placed = no_scatter;
        let g = self.create_thing_placed(template, pos, rot, sector, |run, ti, _| {
            if no_scatter {
                return;
            }
            if let Some((p, rot)) = super::thing::near_place(run, ri, ti, 0.0, true) {
                run.sim.place(ti, p);
                run.keep_rotation(ti, rot, None);
                run.sync_from_sim();
                placed = true;
            }
        });
        if g == 0 {
            return None;
        }
        if !placed {
            self.remove_thing(g);
            return None;
        }
        Some(g)
    }

    /// `ActivateTeleporter(thing, player)` after the native's check of the player: `thing` names an end of one
    /// of the 16 records, in use or freed (rev 5); a thing that is no end changes nothing.
    pub(crate) fn teleport_activate(&self, end: Guid, player: Guid) {
        let Some((slot, which)) = self.st().sys.seq.teleports.end_of(end) else {
            log::debug!("ActivateTeleporter({end}, {player}): no teleport has that end");
            return;
        };
        let to_place = match which {
            End::Caster => true,
            End::Place => {
                let (gone, (caster_loc, caster)) = self.st().sys.seq.teleports.use_place_end(slot);
                for (loc, thing) in gone {
                    self.remove_end(loc, thing);
                }
                self.set_savenever(caster_loc, caster);
                false
            }
        };
        // `session` §19: in a network game the host moves only that player, to the
        // teleport's other end (entry −2; end 1 the place end, end 0 the caster end), by the session's travel.
        if self.0.net_host.get() {
            let Some(r) = self.teleport_record(slot) else {
                return;
            };
            let (loc, end) = if to_place {
                (r.dest_loc, 1)
            } else {
                (r.src_loc, 0)
            };
            let Ok(location) = u32::try_from(loc) else {
                return;
            };
            self.net_player_travel_to(
                player,
                vtm_mpnet::session::PlaceRecord {
                    location,
                    entry: -2,
                    teleport: slot as u32,
                    end,
                },
            );
            return;
        }
        let stored = self
            .st()
            .chron
            .as_mut()
            .map(|c| {
                c.locs
                    .set_request(vtm_game::rpg::quest::Request::Teleport { slot, to_place })
            })
            .is_some();
        if stored {
            self.location_requested();
        } else {
            log::warn!("ActivateTeleporter({end}): no location request slot (developer start)");
        }
    }

    /// `THING_FLAG_SAVENEVER` on the caster end of a use from the place end, in its location.
    fn set_savenever(&self, loc: i32, thing: Guid) {
        let mut st = self.st();
        let st = &mut *st;
        let Some(i) = st.install.as_ref() else { return };
        let bit = i.codex.flag("SAVENEVER");
        let live = st
            .chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .map_or(0, |l| l as i32);
        let world = if loc == live {
            st.running.as_mut()
        } else {
            usize::try_from(loc)
                .ok()
                .and_then(|l| st.chron.as_mut()?.parked.get_mut(&l))
        };
        if let Some(run) = world
            && let Some(ti) = run.index_of(thing)
        {
            run.world.things[ti].flags |= bit;
        }
    }

    /// The record of a teleport slot.
    pub fn teleport_record(&self, slot: usize) -> Option<Record> {
        self.st().sys.seq.teleports.slots.get(slot).copied()
    }

    /// After the arrival of a teleport: for a use from the place end its caster end is removed unless bit 0 or
    /// 2 and its slot is freed unless bit 0.
    pub fn after_teleport_use(&self, slot: usize) {
        let gone = self.st().sys.seq.teleports.arrived(slot);
        for (loc, thing) in gone {
            self.remove_end(loc, thing);
        }
    }

    /// The target end of a use no longer exists: the ends are removed under the flag rules, the slot freed.
    pub fn teleport_failed(&self, slot: usize) {
        let gone = self.st().sys.seq.teleports.failed(slot);
        for (loc, thing) in gone {
            self.remove_end(loc, thing);
        }
    }

    /// The place end made at the end of the frame in the portal location, which is the live world now when
    /// `resident`. Without the location, an entrance place or a made thing no teleport is made: the slot is freed and
    /// the caster end removed.
    pub fn teleport_place_end(&self, p: &PendingPlace, resident: bool) {
        let made = resident
            .then(|| self.portal_place(p.entry))
            .flatten()
            .map(|(pos, rot, sector)| self.create_thing(&p.template, pos, rot, sector))
            .filter(|&g| g != 0);
        match made {
            Some(g) => {
                if let Some(r) = self.st().sys.seq.teleports.slots.get_mut(p.slot) {
                    r.dest_thing = g;
                }
            }
            None => {
                log::debug!(
                    "teleport slot {}: no place end in location {}",
                    p.slot,
                    p.loc
                );
                let (caster_loc, caster) = {
                    let mut st = self.st();
                    let r = &mut st.sys.seq.teleports.slots[p.slot];
                    r.actor = 0;
                    (r.src_loc, r.src_thing)
                };
                self.remove_end(caster_loc, caster);
            }
        }
    }

    /// An end removed at the end of the frame in its location, which was made resident and is the live world now:
    /// removed as `Remove` does and never written (`THING_FLAG_SAVENEVER`), so the location's
    /// saved state written next no longer holds it.
    pub fn teleport_remove_here(&self, thing: Guid) {
        self.remove_thing(thing);
        self.on(thing, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("SAVENEVER");
        });
    }

    /// The teleport work of the frame, taken.
    pub fn take_teleport_work(&self) -> Pending {
        let mut w = std::mem::take(&mut self.st().sys.seq.teleport_work);
        w.writes.sort_unstable();
        w.writes.dedup();
        w
    }
}

/// Named limit of this build: the work in a location that is not the current one is done at the end of the frame
/// (the location made resident there) instead of inside the call: the place end of another portal location, and the
/// removal of an end in a location that is not resident.
pub const TELEPORT_LIMIT: &str =
    "a remote place end and a removal in a non-resident location made at the frame end";
