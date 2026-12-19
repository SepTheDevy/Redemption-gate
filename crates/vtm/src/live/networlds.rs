//! A network game's host keeps every location a player stands in live (`session` §19, §20, §29;
//! `scripts` §1 "live location", §3.2, §3.5).
//!
//! The engine runs one world at a time as the live state's `running` (the natives, the systems and the scripts act on
//! it). The host's own player's location is the running world of the frame; every other resident location that holds
//! a placed client player is a **live location** too: once per frame, after the host's own world, the game makes it
//! the running world for its own update ([`Handle::with_location`]) and its things, AI, combat, scripts and timers run
//! there, and the host's session work on a thing of such a location (a placement, a client's request, a travel) runs
//! with that location's world as the running one in the same way. What each world keeps of its own while another
//! is running — the AI's level geometry and the script events raised for it — goes with it; nothing is heard of a
//! world that is not the host's own (the host plays a thing's sound only in its own player's location,
//! `scripts` §5.3 `CreateAtThing`).
//!
//! In single player and on a client nothing here runs: no location is live but the current one.

use std::collections::{BTreeMap, BTreeSet};

use vtm_game::ai::sight::SightLevel;
use vtm_script::bridge::Guid;
use vtm_script::events::Event;

use super::Handle;

/// What the other live locations keep of their own while another world runs.
#[derive(Default)]
pub struct NetWorlds {
    /// The resident locations other than the running one: every one is updated in each frame (`session`
    /// rev 10 §20; the live locations besides the host's own).
    pub live: BTreeSet<usize>,
    /// The resident locations not updated yet whose things' timers wait for their first update (none since rev 10 §20:
    /// every resident location is updated in every frame).
    pub waiting: BTreeSet<usize>,
    /// The AI's level geometry of each world that is not the running one (`ai` §5.6; the running world's is the
    /// AI part's own).
    sights: BTreeMap<usize, Option<SightLevel>>,
    /// The script events raised for each world that is not the running one, delivered at its next update.
    queued: BTreeMap<usize, Vec<Event>>,
}

impl Handle {
    /// The location whose world holds thing `g` (the running one or a parked resident one), `None` when no world
    /// holds it or it is gone.
    pub fn net_location_holding(&self, g: Guid) -> Option<usize> {
        let st = self.0.st.borrow();
        let c = st.chron.as_ref()?;
        if let (Some(l), Some(r)) = (c.live_loc, st.running.as_ref())
            && let Some(ti) = r.index_of(g)
            && !r.gone[ti]
        {
            return Some(l);
        }
        c.parked
            .iter()
            .find(|(_, r)| r.index_of(g).is_some_and(|ti| !r.gone[ti]))
            .map(|(&l, _)| l)
    }

    /// Whether thing `g` stands in another live location of a network game's host than the running world (the host's
    /// own player's location while another one runs included): its timers, pending actions, flight and expiry wait
    /// for that location's own update.
    pub fn net_elsewhere(&self, g: Guid) -> bool {
        if !self.0.net_host.get() || g == 0 {
            return false;
        }
        let live = self.0.net_worlds.borrow();
        if live.live.is_empty() && live.waiting.is_empty() {
            return false;
        }
        let st = self.0.st.borrow();
        let Some(c) = st.chron.as_ref() else {
            return false;
        };
        if st
            .running
            .as_ref()
            .is_some_and(|r| r.index_of(g).is_some_and(|ti| !r.gone[ti]))
        {
            return false;
        }
        // The host's own player's location is live too while another one runs.
        let own = c.party_at;
        live.live
            .iter()
            .chain(&live.waiting)
            .chain(own.iter())
            .any(|l| {
                c.parked
                    .get(l)
                    .is_some_and(|r| r.index_of(g).is_some_and(|ti| !r.gone[ti]))
            })
    }

    /// Runs `f` with the world of location `l` as the running one (a network game's host; the world swapped back
    /// afterwards). `None` when `l` has no resident world. While another world than the one running at the call runs,
    /// no sound starts (the host hears only its own player's location).
    pub fn with_location<T>(&self, l: usize, f: impl FnOnce() -> T) -> Option<T> {
        let prev = {
            let st = self.0.st.borrow();
            let c = st.chron.as_ref()?;
            if c.live_loc == Some(l) {
                None
            } else if c.parked.contains_key(&l) && c.live_loc.is_some() && st.running.is_some() {
                c.live_loc
            } else {
                return None;
            }
        };
        let Some(prev) = prev else {
            return Some(f());
        };
        if !self.swap_running(l) {
            return None;
        }
        let sound = self.0.sound.borrow_mut().take();
        let out = f();
        *self.0.sound.borrow_mut() = sound;
        self.swap_running(prev);
        Some(out)
    }

    /// Runs `f` with the world holding thing `g` as the running one ([`Handle::with_location`]); `None` when no world
    /// holds it.
    pub fn with_world_of<T>(&self, g: Guid, f: impl FnOnce() -> T) -> Option<T> {
        let l = self.net_location_holding(g)?;
        self.with_location(l, f)
    }

    /// Makes the parked world of `l` the running one and parks the running one, with what each keeps of its own.
    fn swap_running(&self, l: usize) -> bool {
        let rpg = self.rpg();
        let mut st = self.0.st.borrow_mut();
        let st = &mut *st;
        let Some(c) = st.chron.as_mut() else {
            return false;
        };
        if c.live_loc == Some(l) {
            return true;
        }
        let Some(old_loc) = c.live_loc else {
            return false;
        };
        let Some(world) = c.parked.remove(&l) else {
            return false;
        };
        if let Some(old) = st.running.replace(world) {
            c.parked.insert(old_loc, old);
        }
        c.live_loc = Some(l);
        let mut nw = self.0.net_worlds.borrow_mut();
        let queued = std::mem::take(&mut st.queued);
        nw.queued.insert(old_loc, queued);
        st.queued = nw.queued.remove(&l).unwrap_or_default();
        if let Some(r) = rpg {
            let new = match nw.sights.remove(&l) {
                Some(s) => s,
                None => st.running.as_ref().map(|r| SightLevel::new(&r.world.level)),
            };
            let old = std::mem::replace(&mut *r.ai.sight.borrow_mut(), new);
            nw.sights.insert(old_loc, old);
        }
        true
    }

    /// The live locations besides the running one, found again: every parked resident world (`session` rev 10
    /// §20, `scripts` rev 8 §1): the host updates every resident
    /// location in every frame, with or without a player in it (a location its last player left, one built by a
    /// travel before the traveller's report), so its actors act and the timers of its things fire.
    pub fn net_refresh_live(&self) -> BTreeSet<usize> {
        let live: BTreeSet<usize> = {
            let st = self.0.st.borrow();
            match st.chron.as_ref() {
                Some(c) if self.0.net_host.get() => c
                    .parked
                    .keys()
                    .copied()
                    .filter(|l| Some(*l) != c.live_loc)
                    .collect(),
                _ => BTreeSet::new(),
            }
        };
        let mut nw = self.0.net_worlds.borrow_mut();
        // What a world keeps for its next update is dropped with its life (its events would have no update to go to).
        let resident: BTreeSet<usize> = {
            let st = self.0.st.borrow();
            st.chron
                .as_ref()
                .map(|c| c.parked.keys().copied().collect())
                .unwrap_or_default()
        };
        nw.queued.retain(|l, _| live.contains(l));
        nw.sights.retain(|l, _| resident.contains(l));
        // Every resident location is live: none waits for a first update.
        nw.waiting.clear();
        nw.live = live.clone();
        live
    }

    /// During travel the host takes a client's player out of its current world, with
    /// everything it holds (its inventory and hand items, its blade trails, its animation, its remembered region states
    /// and its script instance), as a party member leaves a world; its stats, money,
    /// experience, disciplines and effects are the game's, kept by its id. It stands in no location until its
    /// placement ([`Handle::net_put_traveller`]). False when no world holds it.
    pub fn net_take_out_traveller(&self, g: Guid) -> bool {
        let held: Vec<Guid> = self
            .rpg()
            .map(|r| {
                let mut v = r.items.inventory(g);
                v.extend(r.items.hand(g));
                v
            })
            .unwrap_or_default();
        let mut st = self.0.st.borrow_mut();
        let st = &mut *st;
        let Some(c) = st.chron.as_mut() else {
            return false;
        };
        let member = match (c.live_loc, st.running.as_mut()) {
            (Some(_), Some(run)) if run.index_of(g).is_some() => {
                crate::game::chron::take_member(run, g, &held, false)
            }
            _ => c
                .parked
                .values_mut()
                .find(|r| r.index_of(g).is_some())
                .and_then(|r| crate::game::chron::take_member(r, g, &held, false)),
        };
        match member {
            Some(m) => {
                c.travelling.insert(g, m);
                true
            }
            None => false,
        }
    }

    /// Whether thing `g` is a client's player the host has taken out of its world for a travel and not placed yet.
    pub fn net_travelling(&self, g: Guid) -> bool {
        self.0
            .st
            .borrow()
            .chron
            .as_ref()
            .is_some_and(|c| c.travelling.contains_key(&g))
    }

    /// `session` rev 10 §18.4 step 5, §19: the travelling player put into the running world (the location it is
    /// placed in), the same thing with all it holds: the thing it had there before when it returns to a location it
    /// was taken out of, else a new thing of this world with its id; it enters in no sector (its placement gives the
    /// place). False when `g` is not travelling.
    pub fn net_put_traveller(&self, g: Guid) -> bool {
        let mut st = self.0.st.borrow_mut();
        let st = &mut *st;
        let (Some(c), Some(install), Some(run)) =
            (st.chron.as_mut(), st.install.as_ref(), st.running.as_mut())
        else {
            return false;
        };
        let Some(m) = c.travelling.remove(&g) else {
            return false;
        };
        let mut rand = st.rand.clone().expect("random generator");
        let (ti, wielded) = match run.by_guid.get(&g).copied() {
            Some(ti) => (ti, run.world.things[ti].wielded.clone()),
            None => {
                let mut t = m.thing.clone();
                t.sector = None;
                let wielded = t.wielded.clone();
                (run.add_thing(install, t, g, None, &mut rand), wielded)
            }
        };
        crate::game::chron::put_member(install, run, ti, wielded, m, st.clips.as_mut(), &mut rand);
        true
    }

    /// A travelling player whose slot is freed before its placement: it leaves the game
    /// (its script destroyed, its effects ended).
    pub fn net_drop_traveller(&self, g: Guid) -> bool {
        let gone = self
            .0
            .st
            .borrow_mut()
            .chron
            .as_mut()
            .and_then(|c| c.travelling.remove(&g))
            .is_some();
        if gone {
            if let Some(r) = self.rpg() {
                r.disc.end_all_effects(self, g, true);
            }
            if let Some(h) = self.0.host.borrow().clone() {
                h.thing_destroyed(g);
            }
        }
        gone
    }

    /// Forgets the live locations (the network game is over).
    pub fn net_worlds_clear(&self) {
        *self.0.net_worlds.borrow_mut() = NetWorlds::default();
    }

    /// `scripts` §5.3 `TakeExit`, `PlayerJump` on the host: the travel of one player, for the session.
    /// A thing that is no slot's player travels nowhere.
    pub fn net_player_travel(&self, thing: Guid, location: u32, entry: i32) {
        self.net_player_travel_to(
            thing,
            vtm_mpnet::session::PlaceRecord::entrance(location, entry),
        );
    }

    /// The travel of the player `thing` to a place record (an entrance, or a teleport end with entry −2), for the
    /// session. A thing that is no slot's player travels nowhere.
    pub fn net_player_travel_to(&self, thing: Guid, rec: vtm_mpnet::session::PlaceRecord) {
        let Ok(ui) = self.0.ui.try_borrow() else {
            log::warn!("network game: the travel of thing {thing} is lost (the link is busy)");
            return;
        };
        let Ok(mut net) = ui.net.try_borrow_mut() else {
            log::warn!("network game: the travel of thing {thing} is lost (the link is busy)");
            return;
        };
        let own = net.host.own.as_ref().map(|p| p.thing);
        let slot = if own == Some(thing as u32) {
            Some(0)
        } else {
            net.host.players.get(&(thing as u32)).map(|p| p.slot)
        };
        match slot {
            Some(k) => net.host.travels.push((k, rec)),
            None => log::info!(
                "network game: a location request for thing {thing}, which is no slot's player: nothing"
            ),
        }
    }
}
