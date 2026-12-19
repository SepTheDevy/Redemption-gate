//! The particle emitters of a location: which things own an emitter, the active
//! list, the per-frame touch, update and draw of every active emitter, and the draining of emitters whose owner is
//! gone. Rev 5: newly touched emitters join the active list in the order the world draw visits their things
//! (the visible sectors in walk order, a sector's things most recently entered first; `scene3d::visit_order`). The emitters themselves (update, draw, random draws) are `render::world3d::particles`.
//!
//! Generators: the C draws come from the engine's one C-library generator; the S draws from the shared generator of
//! `items` §8.1 (`particles` revision 3, §1: one state for the whole process, the very state of the treasure
//! and shop-stock rolls, re-seeded when the treasure file is read at start-up and when a new shop is created). The
//! scene pass hands the live item world's generator in ([`crate::live::rpg::Rpg`]); [`ProcessShared`] stands in for
//! it (seeded 0 at process start) where no item world exists.

use std::cell::RefCell;
use std::collections::HashMap;

use render::world3d::particles::{
    Definition, Emitter, EmitterFrame, MAX_ACTIVE, ParticleVertex, QuickRand, SDraws, Spawn,
    UNTOUCHED_FRAMES, UpdateIn,
};
use render::world3d::styles::CDraws;
use vtm_formats::ent::particles::PType;
use vtm_game::world::modifiers::{find, id};

thread_local! {
    /// The stand-in state of the shared generator of `items` §8.1 (see the module comment).
    static SHARED: RefCell<QuickRand> = const { RefCell::new(QuickRand { x: 0 }) };
}

/// The stand-in for the item world's shared generator (no item world: tests, an install without the systems).
pub struct ProcessShared;

impl SDraws for ProcessShared {
    fn next_s(&mut self) -> u32 {
        SHARED.with(|g| g.borrow_mut().next_s())
    }

    fn next_s2(&mut self) -> u32 {
        SHARED.with(|g| g.borrow_mut().next_s2())
    }
}

thread_local! {
    /// S draws made by the emitters (a developer diagnostic of the debug log, as [`crate::game::c_draws`]).
    static S_DRAWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts the S draws of the emitters for the debug log.
struct CountS<'a>(&'a mut dyn SDraws);

impl SDraws for CountS<'_> {
    fn next_s(&mut self) -> u32 {
        S_DRAWS.with(|c| c.set(c.get() + 1));
        self.0.next_s()
    }

    fn next_s2(&mut self) -> u32 {
        S_DRAWS.with(|c| c.set(c.get() + 1));
        self.0.next_s2()
    }
}

/// What the frame tells the emitters about one owner thing.
#[derive(Clone, Copy, Debug)]
pub struct Owner {
    pub frame: EmitterFrame,
    pub in_world: bool,
    /// The position of the thing's track frame 1 (`beam`, `particles` §9.6), when it has track frames.
    pub track: Option<[f32; 3]>,
}

/// The camera of the world view: right and up axes and position.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub pos: [f32; 3],
}

/// The emitters of a location.
#[derive(Default)]
pub struct Emitters {
    /// The emitter of each thing that has one (by thing index), created at its first visit.
    by_thing: HashMap<usize, Emitter>,
    /// Things already looked at that have no emitter.
    none: std::collections::HashSet<usize>,
    /// The creation time of things made from a template during play whose emitter is not made yet
    ///
    made_ms: HashMap<usize, i64>,
    /// The location's start tick point: its game time and the number of things its load made (`particles` rev 13
    /// §2.1: the things of the location's scene files are made there, so that is their creation time).
    start: Option<(i64, usize)>,
    /// Emitters whose owner is gone, still draining.
    draining: Vec<Emitter>,
    /// The last owner (thing index) of each draining emitter (the subject of its draws, `neutral dump` §6.7).
    draining_owner: Vec<usize>,
    /// The active list: thing indices (`Some`) or draining slots (`None` entries are free places).
    active: Vec<Option<Key>>,
    /// Things `object` emitters asked to create this frame, taken by the caller.
    pub spawns: Vec<(usize, Spawn)>,
    /// The holder (thing index) of each attached thing, set by the game before the frame's
    /// world drawing ([`Emitters::set_holders`]).
    holders: HashMap<usize, usize>,
    /// Each attached thing's place in its holder's attach order (oldest 0), set with the holders.
    attached: HashMap<usize, usize>,
    /// The working lists of [`Emitters::frame_into`], kept between frames (performance phase 1c).
    owners: HashMap<usize, Owner>,
    removed: Vec<usize>,
    touch: Vec<(usize, Owner)>,
    spawned: Vec<Spawn>,
    /// The tick of each emitter's most recent touch (by owner thing), kept only while a particle trace record is
    /// written.
    trace_touch: HashMap<usize, u64>,
}

/// The draws of a frame's emitters ([`Emitters::frame_into`]): the polygons of each draw and its material.
#[derive(Default)]
pub struct ParticleFrame {
    pub draws: render::world3d::particles::ParticleDraws,
    pub materials: Vec<crate::scene3d::reuse::MatName>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Thing(usize),
    Draining(usize),
}

/// One emitter's draws of a frame: its definition's material and its polygons.
pub struct ParticleDraw {
    pub material: Vec<u8>,
    pub polygons: Vec<Vec<ParticleVertex>>,
}

impl Emitters {
    fn ensure(
        &mut self,
        tables: &vtm_formats::ent::Tables,
        thing: &vtm_game::world::Thing,
        ti: usize,
        t_ms: i64,
    ) {
        if self.by_thing.contains_key(&ti) || self.none.contains(&ti) {
            return;
        }
        let def = find(&thing.modifiers, id::PARTICLES)
            .and_then(|m| tables.particles.get(m.name()))
            .map(Definition::of);
        // `particles` §9.7 rev 10: E starts at the thing's creation time; a thing made at a tick point (one
        // frame step before the frame's game time) emits in the particle step of the frame that follows. Rev 13
        // §2.1: a thing the location's load made has the start tick point's game time.
        let made = self
            .made_ms
            .remove(&ti)
            .or_else(|| self.start.filter(|&(_, n)| ti < n).map(|(ms, _)| ms))
            .unwrap_or(t_ms);
        match def {
            Some(d) => {
                self.by_thing.insert(ti, Emitter::created(d, 1.0, made));
            }
            None => {
                self.none.insert(ti);
            }
        }
    }

    fn emitter_mut(&mut self, k: Key) -> Option<&mut Emitter> {
        match k {
            Key::Thing(t) => self.by_thing.get_mut(&t),
            Key::Draining(i) => self.draining.get_mut(i),
        }
    }

    fn activate(&mut self, k: Key, t_ms: i64, owner: Option<EmitterFrame>) {
        if self.active.contains(&Some(k)) {
            return;
        }
        let slot = match self.active.iter().position(Option::is_none) {
            Some(i) => i,
            None if self.active.len() < MAX_ACTIVE => {
                self.active.push(None);
                self.active.len() - 1
            }
            None => return,
        };
        if let Some(e) = self.emitter_mut(k) {
            e.activate(t_ms, owner);
            self.active[slot] = Some(k);
        }
    }

    /// A thing was made from a template during play at game time `t_ms` (its creation time, `natives thing`
    /// §4.3); its emitter, made when the frame first sees the thing, counts its interval clock from then.
    pub fn thing_made(&mut self, ti: usize, t_ms: i64) {
        self.made_ms.insert(ti, t_ms);
    }

    /// A thing made during play: [`Emitters::thing_made`], and a
    /// `rain` emitter is created at once with its creation draws (all `maxparticles` drops, C generator `rand`); its
    /// first update is the next particle pass. Other emitters are made when the frame first sees the thing.
    pub fn thing_created(
        &mut self,
        tables: &vtm_formats::ent::Tables,
        thing: &vtm_game::world::Thing,
        ti: usize,
        t_ms: i64,
        rand: &mut dyn CDraws,
    ) {
        self.thing_made(ti, t_ms);
        let rain = find(&thing.modifiers, id::PARTICLES)
            .and_then(|m| tables.particles.get(m.name()))
            .is_some_and(|d| Definition::of(d).ptype == PType::Rain);
        if !rain {
            return;
        }
        self.by_thing.remove(&ti);
        self.none.remove(&ti);
        self.ensure(tables, thing, ti, t_ms);
        if let Some(e) = self.by_thing.get_mut(&ti) {
            e.make_drops(rand);
        }
    }

    /// The location's load made `things` things in its start tick point at game time `t_ms` (`particles` rev 13
    /// §2.1, `load`): their creation time, from which a `magic`, `shock` or `ring` emitter counts E and a
    /// `beam` emitter its `delay` (§9.6 rev 13: a level's beam emitter with a `delay` shorter than the frame step makes
    /// its first beam in its first update).
    pub fn location_made(&mut self, t_ms: i64, things: usize) {
        self.start = Some((t_ms, things));
    }

    /// [`Emitters::materials`] handed to `f` one by one (`keys` a working list).
    pub fn for_each_material(
        &self,
        keys: &mut Vec<usize>,
        mut f: impl FnMut(Option<usize>, &[u8]),
    ) {
        keys.clear();
        keys.extend(self.by_thing.keys().copied());
        keys.sort_unstable();
        for t in keys.iter() {
            f(Some(*t), &self.by_thing[t].def.material);
        }
        for e in &self.draining {
            f(None, &e.def.material);
        }
    }

    /// The attached things of the frame and their holders (child → holder, thing indices), with each child's place
    /// in its holder's attach order (`attached`: child → n, the n-th attachment made to that holder, oldest 0; a
    /// child without one counts as attached before every other).
    pub fn set_holders(&mut self, holders: HashMap<usize, usize>, attached: HashMap<usize, usize>) {
        self.holders = holders;
        self.attached = attached;
    }

    /// The touch order of §2.2 rev 15: the world draw visits a thing (touching its emitter) before the thing's
    /// attachments, those newest first (each with its own attachments after it). An attached thing whose holder is
    /// visited takes its place after the holder; one whose holder is not visited keeps its own place.
    fn touch_order(&self, visited: &[(usize, Owner)], out: &mut Vec<(usize, Owner)>) {
        out.clear();
        if self.holders.is_empty() {
            out.extend_from_slice(visited);
            return;
        }
        let by: HashMap<usize, Owner> = visited.iter().copied().collect();
        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(ti, _) in visited {
            if let Some(&h) = self.holders.get(&ti)
                && by.contains_key(&h)
            {
                children.entry(h).or_default().push(ti);
            }
        }
        // §2.2: the most recently made attachment first (the attach order, not the things' own ages: an older thing
        // attached later comes first).
        for c in children.values_mut() {
            c.sort_by_key(|t| std::cmp::Reverse(self.attached.get(t).copied()));
        }
        let mut seen = std::collections::HashSet::new();
        fn visit(
            ti: usize,
            by: &HashMap<usize, Owner>,
            children: &HashMap<usize, Vec<usize>>,
            seen: &mut std::collections::HashSet<usize>,
            out: &mut Vec<(usize, Owner)>,
        ) {
            if !seen.insert(ti) {
                return;
            }
            out.push((ti, by[&ti]));
            for &c in children.get(&ti).into_iter().flatten() {
                visit(c, by, children, seen, out);
            }
        }
        for &(ti, _) in visited {
            let held = self.holders.get(&ti).is_some_and(|h| by.contains_key(h));
            if !held {
                visit(ti, &by, &children, &mut seen, out);
            }
        }
        // Things in a holder cycle keep their own places.
        for &(ti, o) in visited {
            if seen.insert(ti) {
                out.push((ti, o));
            }
        }
    }

    /// The active list for the particle trace record: each occupied place
    /// with its emitter's owner (the last owner while it drains), definition name and drain state.
    pub fn trace_places(&self) -> Vec<crate::ptrace::Place> {
        self.active
            .iter()
            .enumerate()
            .filter_map(|(place, k)| {
                let k = (*k)?;
                let (owner, e) = match k {
                    Key::Thing(t) => (Some(t), self.by_thing.get(&t)?),
                    Key::Draining(i) => {
                        (self.draining_owner.get(i).copied(), self.draining.get(i)?)
                    }
                };
                Some(crate::ptrace::Place {
                    place,
                    owner,
                    def: String::from_utf8_lossy(&e.def.name).to_ascii_lowercase(),
                    drain: e.draining,
                })
            })
            .collect()
    }

    /// The emitters not yet discarded: those of things, then the draining
    /// ones that hold a place, each with its owner (last owner) and the tick of its most recent touch.
    pub fn trace_emitters(&self) -> Vec<(Option<usize>, &Emitter, Option<u64>)> {
        let mut out: Vec<(Option<usize>, &Emitter, Option<u64>)> = self
            .by_thing
            .iter()
            .map(|(&t, e)| (Some(t), e, self.trace_touch.get(&t).copied()))
            .collect();
        out.sort_by_key(|x| x.0);
        for k in self.active.iter().flatten() {
            if let Key::Draining(i) = *k
                && let Some(e) = self.draining.get(i)
            {
                let owner = self.draining_owner.get(i).copied();
                let touch = owner.and_then(|t| self.trace_touch.get(&t).copied());
                out.push((owner, e, touch));
            }
        }
        out
    }

    /// A location start: no emitter stays active; draining emitters are discarded.
    pub fn location_start(&mut self) {
        self.active.clear();
        self.draining.clear();
        self.draining_owner.clear();
    }

    /// [`Emitters::frame`] into `out` (its old contents replaced).
    #[allow(clippy::too_many_arguments)]
    pub fn frame_into(
        &mut self,
        tables: &vtm_formats::ent::Tables,
        things: &[vtm_game::world::Thing],
        visited: &[(usize, Owner)],
        gone: &dyn Fn(usize) -> bool,
        t_ms: i64,
        dt: f32,
        detail: f32,
        rand: &mut dyn CDraws,
        shared: &mut dyn SDraws,
        view: View,
        tex_height: &dyn Fn(&[u8]) -> f32,
        out: &mut ParticleFrame,
    ) {
        out.draws.clear();
        out.materials.clear();
        let mut owners = std::mem::take(&mut self.owners);
        owners.clear();
        owners.extend(visited.iter().copied());
        // Removed owners: an active emitter drains, an inactive one is discarded.
        let mut removed = std::mem::take(&mut self.removed);
        removed.clear();
        removed.extend(self.by_thing.keys().copied().filter(|&t| gone(t)));
        for &t in &removed {
            let Some(mut e) = self.by_thing.remove(&t) else {
                continue;
            };
            if let Some(slot) = self.active.iter().position(|k| *k == Some(Key::Thing(t))) {
                e.draining = true;
                self.draining.push(e);
                self.draining_owner.push(t);
                self.active[slot] = Some(Key::Draining(self.draining.len() - 1));
            }
        }
        // Creation: every thing present gets its emitter when first seen; a `rain` emitter is active from
        // its creation.
        for (ti, t) in things.iter().enumerate() {
            if gone(ti) || self.by_thing.contains_key(&ti) || self.none.contains(&ti) {
                continue;
            }
            self.ensure(tables, t, ti, t_ms);
            if self
                .by_thing
                .get(&ti)
                .is_some_and(|e| e.def.ptype == PType::Rain)
            {
                let f = owners.get(&ti).map_or_else(|| frame_of(t), |o| o.frame);
                self.activate(Key::Thing(ti), t_ms, Some(f));
            }
        }
        // Touch: the visited things, each before its attachments.
        let mut touch = std::mem::take(&mut self.touch);
        self.touch_order(visited, &mut touch);
        for &(ti, owner) in &touch {
            if let Some(e) = self.by_thing.get_mut(&ti) {
                e.untouched = 0;
                self.activate(Key::Thing(ti), t_ms, Some(owner.frame));
            }
        }
        // `neutral dump` rev 28 §6.8 (a diagnostic only): the touches and the active list as the update
        // pass finds it.
        let tracing = crate::ptrace::active();
        if tracing {
            let tick = crate::ptrace::tick();
            let touched: Vec<usize> = touch
                .iter()
                .map(|v| v.0)
                .filter(|ti| self.by_thing.contains_key(ti))
                .collect();
            for &ti in &touched {
                self.trace_touch.insert(ti, tick);
            }
            crate::ptrace::particle_step(
                touched,
                visited.iter().map(|v| v.0).collect(),
                self.trace_places(),
            );
        }
        // Update and draw the active emitters in list order.
        let mut spawned = std::mem::take(&mut self.spawned);
        for slot in 0..self.active.len() {
            let Some(k) = self.active[slot] else { continue };
            let owner = match k {
                Key::Thing(t) => owners.get(&t).copied(),
                Key::Draining(_) => None,
            };
            let subject_thing = match k {
                Key::Thing(t) => Some(t),
                Key::Draining(i) => self.draining_owner.get(i).copied(),
            };
            let Some(e) = self.emitter_mut(k) else {
                self.active[slot] = None;
                continue;
            };
            if !e.draining && e.untouched > UNTOUCHED_FRAMES {
                self.active[slot] = None;
                continue;
            }
            let last_owner = match (k, owner) {
                (Key::Thing(t), None) => things.get(t).map(|th| Owner {
                    frame: frame_of(th),
                    in_world: th.sector.is_some(),
                    track: None,
                }),
                _ => owner,
            };
            let height = if e.def.ptype == PType::Beam {
                tex_height(&e.def.material)
            } else {
                1.0
            };
            // `neutral dump` §6.7: the emitter's draws, with its owner (its last owner while it drains).
            let _ctx =
                vtm_platform::draws::context(vtm_platform::draws::Context::Particles, || {
                    subject_thing.and_then(|t| things.get(t)).map_or_else(
                        || vtm_platform::draws::NO_OWNER.to_string(),
                        |th| th.key.text_untracked(),
                    )
                });
            let c_before = crate::game::c_draws();
            let s_before = S_DRAWS.with(std::cell::Cell::get);
            let mut counted = CountS(&mut *shared);
            let empty = e.live() == 0;
            let nothing_left = e.update(UpdateIn {
                t_ms,
                dt,
                owner: (!e.draining)
                    .then_some(last_owner.map(|o| o.frame))
                    .flatten(),
                in_world: last_owner.is_some_and(|o| o.in_world),
                attacking: false,
                detail,
                camera: view.pos,
                track: last_owner.and_then(|o| o.track),
                tex_height: height,
                c: rand,
                s: &mut counted,
            });
            if tracing && let Some(t) = subject_thing {
                crate::ptrace::updated(t, crate::game::c_draws() - c_before, c_before);
            }
            // Developer diagnostic (`VTM_LOG_DEBUG`): each emitter's draws of the frame (`particles` rev 5
            // §6.2, the `emitter` rows of `rand_start.tsv`).
            if log::log_enabled!(target: "vtm::draws", log::Level::Debug) {
                let who = match k {
                    Key::Thing(t) => things
                        .get(t)
                        .map_or_else(String::new, |th| th.key.text_untracked()),
                    Key::Draining(i) => format!("draining {i}"),
                };
                log::debug!(
                    target: "vtm::draws",
                    "emitter t_ms={t_ms} slot={slot} {who} {} empty={empty} c={} s={}",
                    String::from_utf8_lossy(&e.def.name),
                    crate::game::c_draws() - c_before,
                    S_DRAWS.with(std::cell::Cell::get) - s_before,
                );
            }
            // A `rain` emitter counts as touched in its own updates while it is not draining.
            if e.def.ptype == PType::Rain && !e.draining {
                e.untouched = 0;
            } else {
                e.untouched += 1;
            }
            spawned.clear();
            spawned.append(&mut e.spawns);
            let draining = e.draining;
            if !nothing_left {
                let before = out.draws.len();
                e.draw_into(view.right, view.up, view.pos, &mut out.draws);
                if out.draws.len() > before {
                    let m = crate::scene3d::reuse::mat_name(&e.def.material);
                    out.materials.resize(out.draws.len(), m);
                }
            }
            if let Key::Thing(t) = k {
                self.spawns.extend(spawned.drain(..).map(|s| (t, s)));
            }
            if nothing_left {
                // An emitter with owner that is not draining leaves the active list; any other is discarded.
                self.active[slot] = None;
                if let Key::Thing(t) = k
                    && (draining || owner.is_none() && gone(t))
                {
                    self.by_thing.remove(&t);
                }
                continue;
            }
        }
        self.owners = owners;
        self.removed = removed;
        self.touch = touch;
        self.spawned = spawned;
    }
}

/// The emitter frame of a thing: its model axes (the rows of its rotation) and its position.
pub fn frame_of(t: &vtm_game::world::Thing) -> EmitterFrame {
    EmitterFrame {
        axes: [t.rotation[0], t.rotation[1], t.rotation[2]],
        origin: t.position,
    }
}

/// The attached things (child → holder, thing indices) that the world draw does not visit because a holder above
/// them is a thing the viewer cannot see: the
/// attachments of the `unseen` things, theirs, and so on.
pub fn unvisited_attachments(
    holders: &HashMap<usize, usize>,
    unseen: &std::collections::HashSet<usize>,
) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    let mut grew = !unseen.is_empty();
    while grew {
        grew = false;
        for (&c, h) in holders {
            if (unseen.contains(h) || out.contains(h)) && out.insert(c) {
                grew = true;
            }
        }
    }
    out
}
