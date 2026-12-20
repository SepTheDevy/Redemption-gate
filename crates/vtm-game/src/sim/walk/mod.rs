//! Thing movement per frame: walk orders and the step law, the responses to a
//! blocked step, trackers, physics moves and velocity, sector and standing polygon updates,
//! and the movement part of the frame loop.
//!
//! [`MoveSim`] owns the movement view of the things ([`stub::MoveThing`], a stand-in for the world's thing type
//! until the world module is merged), the level geometry ([`NavLevel`]), the per-sector thing lists of the
//! collision search, the game clock of the frame and the random source of the detours.

mod improved;
pub mod rand;
pub mod stub;
pub mod trace;

use super::collide::{Body, SectorLists, all_overlaps, nearest_overlap};
use super::path::{self, Asker, NavLevel, NoPolygon, PathFailure, PathResult, PolyRef};
use rand::{CRand, RandSource};
use stub::{
    MoveKind, MoveThing, ShapeKind, ThingId, ThingType, Vec3, add, dist, dot, len, norm, scale, sub,
};
use trace::{
    Candidate, CandidateFail, Event, Found, LegBy, OrderBy, Passed, PathOutcome, Response, StopBy,
    WalkTrace, WalkView,
};

/// Speed of `SendActorToPos` when 0 or NaN is given (movement §3.1).
pub const DEFAULT_SEND_SPEED: f64 = 150.0;
/// Remaining length below which a leg is complete (movement §3.2).
pub const ARRIVE: f64 = 0.1;
/// Walkers above this speed play the run clips (movement §3.1).
pub const RUN_CLIP_SPEED: f64 = 200.0;
/// Player and AI orders: walk speed below this 3-D distance, else run speed (movement §3.1).
pub const WALK_DISTANCE: f64 = 300.0;
/// Pauses of movement §4.3 (ms).
pub const PAUSE_ACTOR: u64 = 300;
pub const PAUSE_GIVE_UP: u64 = 100;
pub const PAUSE_BLOCKED: u64 = 500;
/// Detour candidates drawn per blocked step (movement §4.3).
pub const DETOUR_DRAWS: usize = 16;
/// Detour rotation (degrees, counter-clockwise positive) and distance per k (movement §4.3).
pub const DETOURS: [(f64, f64); 10] = [
    (91.0, 50.0),
    (-91.0, 50.0),
    (100.0, 100.0),
    (-100.0, 100.0),
    (120.0, 100.0),
    (-120.0, 100.0),
    (140.0, 100.0),
    (95.0, 70.0),
    (-140.0, 100.0),
    (-95.0, 70.0),
];

/// Rounds to single precision: walk state (positions, leg directions, remaining lengths, step lengths) is stored in
/// single precision with wider intermediates (movement §12). The model reproduces the leg ends of the goldens, where
/// the standing polygon on a region border depends on that rounding (`move_pathtie` stairs).
pub fn single(x: f64) -> f64 {
    f64::from(x as f32)
}

fn single3(v: Vec3) -> Vec3 {
    v.map(single)
}

/// The game's approximate reciprocal square root of `movement` §4.3 rev 19 ("Sidestep"): the public
/// single-precision estimate (the bit pattern of the single `x` as an unsigned integer i, the single of the pattern
/// 0x5F3759DF − ⌊i / 2⌋ as y₀) followed by one Newton step for 1/√x, y₀ · (3 − x · y₀²) / 2, whose result is not
/// rounded to a single.
///
/// See C. Lomont, "Fast Inverse Square Root" (2003).
pub fn approx_rsqrt(x: f64) -> f64 {
    let xs = x as f32;
    let y0 = f64::from(f32::from_bits(
        0x5F37_59DF_u32.wrapping_sub(xs.to_bits() >> 1),
    ));
    y0 * (3.0 - f64::from(xs) * y0 * y0) / 2.0
}

/// The facing yaw of a horizontal direction (movement §1): atan2(dy, dx) − 90°, in [0, 360).
pub fn yaw_of(d: Vec3) -> f64 {
    let y = crate::maths::atan2_deg(d[1], d[0]) - 90.0;
    let y = y.rem_euclid(360.0);
    if y >= 360.0 { 0.0 } else { y }
}

/// Rotates a direction about z by `deg` degrees (counter-clockwise positive).
pub fn rotate_z(d: Vec3, deg: f64) -> Vec3 {
    let (s, c) = crate::maths::sin_cos_deg(deg);
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c, d[2]]
}

/// Rotates a direction about z by `deg` degrees with the game sine and cosine (`camera` §2.1; the detour of
/// `movement` §4.3 rev 14, as the chase turn of `ai` §4.3): x′ = x·c − y·s, y′ = x·s + y·c, each a single.
pub fn rotate_z_game(d: Vec3, deg: f64) -> Vec3 {
    let (s, c) = crate::camera::trig::sin_cos(deg as f32);
    let (x, y) = (d[0] as f32, d[1] as f32);
    [f64::from(x * c - y * s), f64::from(x * s + y * c), d[2]]
}

/// Why a walk order was refused (`SendActorToPos` false, movement §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoThing,
    Dead,
    NoPolygon(NoPolygon),
    Path(PathFailure),
    /// Destination in the walker's own region less than 0.1 from it.
    TooClose,
    /// Player and AI orders: another thing overlaps the walker placed at the destination.
    Occupied,
}

/// What the point of an AI order that brings its goal polygon is: the border push
/// works on that point itself ([`MoveSim::order_ai_walk_on_point`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushedPoint {
    /// A point computed for the order (a chase point, a formation spot, a step's point): a push moves only it.
    Copy,
    /// The position of this thing (the pursuit's target; the chase's target and a follow's leader without a floor).
    Thing(ThingId),
    /// A stored value of the walker's own (the walk home's home position), handed back to the caller.
    Stored,
}

/// The speed choice of a player or AI order (movement §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderSpeed {
    Walk,
    Run,
    /// The 300-unit rule; SHIFT (player) selects the run speed.
    Auto {
        run_held: bool,
    },
}

/// The first part of one physics step (movement §8, [`MoveSim::physics_step`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsStep {
    /// The velocity after this frame's gravity change.
    pub velocity: Vec3,
    /// This frame's gravity change (gravity · dt, 0 without gravity).
    pub gravity_change: f64,
    /// The Euler angles after this frame's turn.
    pub angles: Vec3,
    /// The end of the step's segment.
    pub to: Vec3,
}

/// What movement reports to the rest of the engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveEvent {
    /// An improved walker needs a nearby party member to yield.
    Blocked { thing: ThingId, blocker: ThingId },
    /// The scripts of the thing receive the arrived event with this frame number (0 for walks, §3.5; the track
    /// frame for trackers, §7).
    Arrived { thing: ThingId, frame: i32 },
    /// A walk ended (arrived, stopped, ended by a response), a pause began or ended, or a detour started: the walker
    /// takes its standard motion (`animation` §9.3: its idle clip when it stands or is paused, its walk or run
    /// clip when it walks, rev 13: after a pause and on a detour).
    Idle { thing: ThingId },
    /// A tracker move started: the move-start foley, and the loop sound when the thing was not moving.
    TrackStart { thing: ThingId, was_moving: bool },
    /// A tracker reached its frame: loop sound stops, move-stop foley.
    TrackStop { thing: ThingId },
    /// The thing's sector changed (region entered/exited events belong to the script spec, §9.1).
    Sector {
        thing: ThingId,
        from: Option<u32>,
        to: Option<u32>,
    },
    /// A physics thing hit a surface with v·n < −10: the surface's bounce foley; `at`: the surface hit.
    Bounce {
        thing: ThingId,
        at: Option<super::path::PolyRef>,
    },
    /// A walk order made a walker move that was not walking: the `startmove` foley. Later
    /// legs, detour legs and the resumption after a pause make none.
    WalkStart { thing: ThingId },
    /// A running walk paused at a blocked step or ended (arrived, stopped, move-paused, any
    /// other end): the `stopmove` foley, then `scuff_<surface>`.
    WalkStop { thing: ThingId },
    /// A pause ended: the walker takes its walk (or run) clip at `speed` again, before the step of the
    /// frame; reported before that frame's `Idle` (rev 24, Q1457: a step blocked again then pauses with the idle clip
    /// restarted).
    PauseEnd { thing: ThingId, speed: f32 },
}

impl MoveEvent {
    /// The thing the event is about.
    pub fn thing(&self) -> ThingId {
        match *self {
            MoveEvent::Blocked { thing, .. }
            | MoveEvent::Arrived { thing, .. }
            | MoveEvent::Idle { thing }
            | MoveEvent::TrackStart { thing, .. }
            | MoveEvent::TrackStop { thing }
            | MoveEvent::Sector { thing, .. }
            | MoveEvent::Bounce { thing, .. }
            | MoveEvent::WalkStart { thing }
            | MoveEvent::WalkStop { thing }
            | MoveEvent::PauseEnd { thing, .. } => thing,
        }
    }
}

/// A detour in progress: where the walk goes after the detour point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Detour {
    dest: Vec3,
    /// The goal polygon the walk's order brought, `None`: §6.1.
    goal: Option<PolyRef>,
    /// The walker's stored goal polygon when the detour started (the walker trace record's `stored.goal`,
    /// `neutral dump` rev 31 §6.9 Q2052; no rule reads it).
    trace_goal: Option<PolyRef>,
}

/// A walk in progress (movement §3.2).
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    pub speed: f64,
    /// The waypoints followed by the walk's destination.
    pub points: Vec<Vec3>,
    /// Index into `points` of the current leg's end.
    pub leg: usize,
    /// Unit direction of the current leg (3-D).
    pub dir: Vec3,
    /// Remaining length of the current leg.
    pub remaining: f64,
    /// Paused until the game time exceeds this (ms).
    pub pause_until: Option<u64>,
    detour: Option<Detour>,
    flying: bool,
    /// The goal polygon the order brought (an AI order, `movement` §3.1 rev 9), `None`: the one of §6.1.
    given_goal: Option<PolyRef>,
}

impl Walk {
    pub fn dest(&self) -> Vec3 {
        *self.points.last().unwrap_or(&[0.0; 3])
    }

    fn end(&self) -> Vec3 {
        self.points[self.leg.min(self.points.len() - 1)]
    }

    fn last_leg(&self) -> bool {
        self.leg + 1 >= self.points.len()
    }

    pub fn on_detour(&self) -> bool {
        self.detour.is_some()
    }
}

/// A tracker move (movement §7).
#[derive(Clone, Copy, Debug, PartialEq)]
struct TrackMove {
    frame: usize,
    start_pos: Vec3,
    start_angles: Vec3,
    delta_pos: Vec3,
    delta_angles: Vec3,
    rate: f64,
    f: f64,
}

/// A relative rotation of a tracker about a pivot point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PivotMove {
    frame: usize,
    pivot: Vec3,
    start_pos: Vec3,
    start_angles: Vec3,
    /// The total rotation amounts (pitch, roll, yaw), degrees.
    amounts: Vec3,
    /// Duration and elapsed game time, seconds.
    duration: f64,
    elapsed: f64,
}

/// Runtime movement state of one thing.
#[derive(Clone, Debug, Default)]
struct State {
    steering: improved::Steering,
    walk: Option<Walk>,
    /// A 300 ms pause was taken since the last plain step (movement §4.3 row 3).
    pause300_taken: bool,
    track: Option<TrackMove>,
    pivot: Option<PivotMove>,
    /// The tracker's frame of its last finished move and the frame its current or last move goes to.
    cur_frame: i32,
    goal_frame: i32,
    /// The walk under way is the thing's walk **action**: a walk order of
    /// a click or of the AI made it; a script's order neither sets nor ends it, nor does the walk's own stop or
    /// arrival (rev 18, Q2060): only the thing's next action update that finds it not walking
    /// ([`MoveSim::action_update`]); the approach walk of another action is none. Read only together with a walk
    /// under way ([`MoveSim::walk_is_action`]).
    walk_action: bool,
    /// The walker's stored goal polygon (`neutral dump` rev 31 §6.9 "Field readings", Q2051, Q2052: the walker
    /// trace record's `dest.goal`): stored by every walk order whose walk starts, kept by its legs and pauses, not
    /// cleared when the walk ends; a walk without a walk order stores the polygon it is given only when none is stored
    /// yet. A diagnostic value: no rule reads it.
    stored_goal: Option<PolyRef>,
}

/// The movement simulation.
pub struct MoveSim {
    improved: bool,
    pub nav: NavLevel,
    pub things: Vec<MoveThing>,
    state: Vec<State>,
    lists: SectorLists,
    /// Game time of the current frame (ms).
    pub now_ms: u64,
    /// `WORLD_FLAG_MOVEPAUSED` / `WORLD_FLAG_MOVESTOP` (movement §3.5).
    pub move_paused: bool,
    pub rand: Box<dyn RandSource>,
    events: Vec<MoveEvent>,
    /// The walker trace record asked for: the walkers whose rule applications are noted.
    /// A diagnostic view; `None` (the default) notes nothing.
    pub trace: Option<WalkTrace>,
    /// The processor's rounding toward minus infinity: set by the
    /// lip-sync step of an actor with an active lip-synced voice (in its update, after its move step), cleared at the
    /// end of each shadow cast and at the program's end; while it is set the walk steps (each new place, the remaining
    /// length, the step's length and the direction and length of a leg started there) round their single-precision
    /// results toward minus infinity ([`Rounding::Down`]). Nothing else reads it.
    pub round_down: bool,
    /// Set while `SendActorToPos` or an action's walk to its target thing asks for a walk: for a walker without a
    /// standing polygon that walk is a walk without a walk order in the walker trace record (`neutral dump` rev 31
    /// §6.9, Q2053: no `order`, no `path`, its `leg` `by` `other`). Read only by the record and its stored goal polygon.
    unordered_call: bool,
}

/// The rounding of the walk step's single-precision results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// To nearest (the start rounding).
    Nearest,
    /// Toward minus infinity (from a lip-sync step to the next shadow cast).
    Down,
}

impl Rounding {
    /// The single-precision value of the double `x` by this rounding. For an exactly computed double (a product of
    /// two singles, a value already a single) that is the rounding of the exact value; a leg's direction components
    /// and length ([`leg_from`]) arrive already rounded in double (a quotient, a square root), so for them it is the
    /// rounding of that double, not of the exact value.
    pub fn single(self, x: f64) -> f64 {
        match self {
            Rounding::Nearest => single(x),
            Rounding::Down => single_down(x),
        }
    }

    /// The single-precision value of the sum a + b of two doubles by this rounding; toward minus infinity the
    /// rounding is that of the exact sum (with x87's wider intermediates and the rounding set down, a sum stored in
    /// single precision rounds the exact value down, `startup loop` §5.7). To nearest as before (the double sum,
    /// then the single).
    pub fn sum(self, a: f64, b: f64) -> f64 {
        match self {
            Rounding::Nearest => single(a + b),
            Rounding::Down => sum_down(a, b),
        }
    }
}

/// The largest single not above `x` (rounding toward minus infinity of a double; exact for every double `x`).
pub fn single_down(x: f64) -> f64 {
    if !x.is_finite() {
        return single(x);
    }
    let n = x as f32;
    if f64::from(n) > x {
        f64::from(n.next_down())
    } else {
        f64::from(n)
    }
}

/// The largest single not above the exact sum a + b of two doubles: the double sum and its exact error (the
/// error-free two-sum), so a double sum that rounded up onto a single is taken one single lower.
pub fn sum_down(a: f64, b: f64) -> f64 {
    let s = a + b;
    if !s.is_finite() {
        return single(s);
    }
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    let n = s as f32;
    let nd = f64::from(n);
    if nd > s || (nd == s && err < 0.0) {
        f64::from(n.next_down())
    } else {
        nd
    }
}

/// The leg of `movement` §3.2 from `pos` to `end` under rounding `rd`: its direction (each component a single)
/// and its length (a single), `None` for a direction when the two points are equal.
pub fn leg_from(pos: Vec3, end: Vec3, rd: Rounding) -> (Option<Vec3>, f64) {
    let v = sub(end, pos);
    let l = len(v);
    let dir = (l > 0.0).then(|| scale(v, 1.0 / l).map(|c| rd.single(c)));
    (dir, rd.single(l))
}

/// One walk step of `movement` §3.2 under rounding `rd`: the step's length
/// (the speed times the frame's step in seconds, a single, at most `remaining`), the new place (each component the
/// single of the place plus the direction times the step) and the remaining length after it (a single).
pub fn step_from(
    from: Vec3,
    dir: Vec3,
    speed: f64,
    dt: f64,
    remaining: f64,
    rd: Rounding,
) -> (f64, Vec3, f64) {
    let step = rd.single(single(speed) * single(dt)).min(remaining);
    let to = std::array::from_fn(|k| rd.sum(from[k], dir[k] * step));
    (step, to, rd.sum(remaining, -step))
}

impl MoveSim {
    pub fn new(nav: NavLevel) -> MoveSim {
        let n = nav.sectors.len();
        MoveSim {
            improved: false,
            nav,
            things: Vec::new(),
            state: Vec::new(),
            lists: SectorLists::new(n),
            now_ms: 0,
            move_paused: false,
            rand: Box::new(CRand::default()),
            events: Vec::new(),
            trace: None,
            round_down: false,
            unordered_call: false,
        }
    }

    /// The rounding of the walk step's single-precision results now ([`Self::round_down`]).
    pub fn rounding(&self) -> Rounding {
        if self.round_down {
            Rounding::Down
        } else {
            Rounding::Nearest
        }
    }

    /// Whether the rule applications of walker `id` are noted.
    fn traced(&self, id: ThingId) -> bool {
        self.trace.as_ref().is_some_and(|t| t.walkers.contains(&id))
    }

    /// Notes event `e` of walker `id` (only called when [`Self::traced`]).
    fn note(&mut self, id: ThingId, e: Event) {
        if let Some(t) = self.trace.as_mut() {
            t.events.push((id, e));
            t.seqs.push(trace::next_seq());
        }
    }

    /// The number of events noted so far (a mark for [`Self::note_at`] and [`Self::noted_at`]).
    fn trace_mark(&self) -> usize {
        self.trace.as_ref().map_or(0, |t| t.events.len())
    }

    /// Notes event `e` of walker `id` at mark `at` (before the events noted since).
    fn note_at(&mut self, at: usize, id: ThingId, e: Event) {
        if let Some(t) = self.trace.as_mut() {
            let at = at.min(t.events.len());
            t.events.insert(at, (id, e));
            let at = at.min(t.seqs.len());
            t.seqs.insert(at, trace::next_seq());
        }
    }

    /// The event noted at mark `at`, to complete it.
    fn noted_at(&mut self, at: usize) -> Option<&mut Event> {
        self.trace
            .as_mut()
            .and_then(|t| t.events.get_mut(at))
            .map(|(_, e)| e)
    }

    /// Walker `id`'s walk state as the walker trace record gives it.
    pub fn walk_view(&self, id: ThingId) -> Option<WalkView> {
        let t = self.things.get(id)?;
        let s = self.state.get(id)?;
        let w = s.walk.as_ref();
        Some(WalkView {
            pos: t.pos,
            stand: t.standing,
            walking: w.is_some(),
            until: w.and_then(|w| w.pause_until),
            actor_mark: s.pause300_taken,
            stored: w.and_then(|w| w.detour).map(|d| (d.dest, d.trace_goal)),
            speed: w.map(|w| w.speed),
            leg: w.map(|w| (w.end(), w.dir, w.remaining)),
            path: w
                .filter(|w| !w.last_leg())
                .map(|w| (w.points[..w.points.len() - 1].to_vec(), w.leg)),
            dest: w.map(|w| (w.dest(), s.stored_goal)),
        })
    }

    /// The trace's view of a blocked test of walker `id` placed at `at` along `d`: every thing of the types
    /// that can block found there (the walker and things with DISABLECOLLIDE left out), nearest first by ordering
    /// distance (ties in the order found), each with the reason it is passed over. Empty for a walker that is never
    /// blocked (shape 0 or 3: no test is made).
    fn found_at(&self, id: ThingId, at: Vec3, d: Vec3) -> Vec<Found> {
        let w = &self.things[id];
        if matches!(w.shape, ShapeKind::None | ShapeKind::Box) {
            return Vec::new();
        }
        let body = Body::of(w, at);
        let mut found: Vec<Found> = all_overlaps(
            &self.nav,
            &self.things,
            &self.lists,
            w.sector,
            &body,
            |oid, t| oid != id && t.ttype.blocks_walkers() && !t.disable_collide,
        )
        .into_iter()
        .map(|(oid, dist)| {
            let t = &self.things[oid];
            let ahead = dot(sub(t.pos, w.pos), d);
            let passed = if t.dead && t.ttype == ThingType::Actor {
                Some(Passed::Dead)
            } else if t.no_block {
                Some(Passed::NoBlock)
            } else if ahead <= 0.0 || ahead.is_nan() {
                Some(Passed::Behind)
            } else {
                None
            };
            Found {
                thing: oid,
                dist,
                ahead,
                passed,
            }
        })
        .collect();
        found.sort_by(|a, b| a.dist.total_cmp(&b.dist));
        found
    }

    /// The walkable polygon the sidestep's floor test finds below `p`: the standing polygon when it
    /// contains `p`, else the ray's polygon.
    fn floor_found(&self, id: ThingId, p: Vec3) -> Option<PolyRef> {
        let t = &self.things[id];
        t.standing
            .filter(|&s| self.nav.polygon(s).is_some_and(|poly| poly.contains(p)))
            .or_else(|| self.nav.ray_floor(p, t.sector, t.ray_shape()))
    }

    /// Puts the sector lists in the entry order `rank` gives (lowest first; [`SectorLists::order_by`]).
    pub fn order_sector_lists(&mut self, rank: impl Fn(ThingId) -> usize) {
        self.lists.order_by(rank);
    }

    /// The things of each sector in entry order (movement §4.1; read by the script sphere queries, natives_misc §7).
    pub fn sector_lists(&self) -> &SectorLists {
        &self.lists
    }

    /// Adds a thing (in its given sector, which it enters now). A walker or physics thing without a standing polygon
    /// gets one by the ray of §9.2.
    pub fn add(&mut self, mut t: MoveThing) -> ThingId {
        let id = self.things.len();
        self.ground_thing(&mut t);
        self.lists.change(id, None, t.sector);
        self.things.push(t);
        self.state.push(State::default());
        id
    }

    /// Replaces the movement data of thing `id` (a thing rebuilt from a saved record at its saved place): a walker or
    /// physics thing without a standing polygon gets one by the ray of §9.2 at its position, as [`Self::add`] gives it.
    ///
    /// The thing moves into its new sector's list (`ai` rev 32 §5.6, `movement` §4.1: a party member placed at a
    /// location start is in its sector's thing list from that placement on, so the searches find it).
    pub fn replace(&mut self, id: ThingId, mut t: MoveThing) {
        self.ground_thing(&mut t);
        let from = self.things[id].sector;
        let to = t.sector;
        self.lists.change(id, from, to);
        self.things[id] = t;
    }

    /// Retire a deleted thing without shifting the indices of other things.
    /// Collision queries use the sector lists independently of the live world.
    pub fn discard(&mut self, id: ThingId) {
        let t = &mut self.things[id];
        self.lists.change(id, t.sector.take(), None);
        t.standing = None;
        t.disable_collide = true;
        t.move_kind = MoveKind::None;
        self.state[id] = State::default();
    }

    /// Movement §9.2: "a walker or physics thing has a standing polygon (the floor it is on)": one without gets the
    /// polygon of the §9.2 ray from its position.
    fn ground_thing(&self, t: &mut MoveThing) {
        if t.standing.is_none() && matches!(t.move_kind, MoveKind::Walker | MoveKind::Physics) {
            t.standing = self.nav.ray_floor(t.pos, t.sector, t.ray_shape());
        }
    }

    /// The events since the last call.
    pub fn take_events(&mut self) -> Vec<MoveEvent> {
        std::mem::take(&mut self.events)
    }

    /// The events of thing `id` since the last call (in its own update, `animation` §14); the other things'
    /// events stay queued for their own updates.
    pub fn take_events_of(&mut self, id: ThingId) -> Vec<MoveEvent> {
        let (mine, rest): (Vec<MoveEvent>, Vec<MoveEvent>) = std::mem::take(&mut self.events)
            .into_iter()
            .partition(|e| e.thing() == id);
        self.events = rest;
        mine
    }

    /// Takes the queued `Idle` events of walker `id` (a stop whose standard motion is chosen at once); whether there
    /// was one.
    pub fn take_idle_of(&mut self, id: ThingId) -> bool {
        let before = self.events.len();
        self.events
            .retain(|e| !matches!(e, MoveEvent::Idle { thing } if *thing == id));
        self.events.len() != before
    }

    /// Removes the queued walk-stop events of thing `id`; whether there was one (`foley` §4.1 rev 8: a stop
    /// plays its foley at once, in the update that stops the walk).
    pub fn take_walk_stop_of(&mut self, id: ThingId) -> bool {
        let before = self.events.len();
        self.events
            .retain(|e| !matches!(e, MoveEvent::WalkStop { thing } if *thing == id));
        self.events.len() != before
    }

    /// Drops the queued events of the things for which `gone` holds (they make no further update).
    pub fn drop_events(&mut self, gone: impl Fn(ThingId) -> bool) {
        self.events.retain(|e| !gone(e.thing()));
    }

    pub fn walk(&self, id: ThingId) -> Option<&Walk> {
        self.state.get(id)?.walk.as_ref()
    }

    // ---------------------------------------------------------------------------------------------------------
    // Script calls

    /// `CodexActor.SendActorToPos` (movement §3.1): speed |speed|, 0 or NaN meaning 150.
    pub fn send_actor_to_pos(&mut self, id: ThingId, dest: Vec3, speed: f64) -> bool {
        self.send_actor_to_pos_checked(id, dest, speed).is_ok()
    }

    /// The same order with the reason of a refusal.
    pub fn send_actor_to_pos_checked(
        &mut self,
        id: ThingId,
        dest: Vec3,
        speed: f64,
    ) -> Result<(), Refusal> {
        let speed = if speed.is_nan() || speed == 0.0 {
            DEFAULT_SEND_SPEED
        } else {
            speed.abs()
        };
        // `startup loop` rev 18 §8: a script's walk starts the walker without setting or cancelling
        // the action: under a walk action that no action update has ended yet (its walk ended in this frame, the
        // order given in an `arrived` handler) it is that action's walk; otherwise it is none.
        self.unordered_call = true;
        let res = self.external_order(id, dest, speed);
        self.unordered_call = false;
        res?;
        Ok(())
    }

    /// Whether the thing walks and that walk is its walk action (a click's or the AI's order, `startup loop`
    /// rev 17 §8, Q2011): the scene's end stops such a walk with its stop foley while the walker is still in the world.
    pub fn walk_is_action(&self, id: ThingId) -> bool {
        self.state
            .get(id)
            .is_some_and(|s| s.walk_action && s.walk.is_some())
    }

    /// The thing's action update: one that finds the walker stopped ends
    /// its walk action; a walker walking again (a script's walk ordered in its `arrived` handler) keeps it.
    pub fn action_update(&mut self, id: ThingId) {
        if let Some(s) = self.state.get_mut(id)
            && s.walk.is_none()
        {
            s.walk_action = false;
        }
    }

    /// The walk under way is the approach of another action (a click's walk to drop or to unstake): no walk action.
    pub fn end_walk_action(&mut self, id: ThingId) {
        if let Some(s) = self.state.get_mut(id) {
            s.walk_action = false;
        }
    }

    /// The walk of an attack's approach to its target thing (`combat` §3.2; §10.2 rev 15: the walk order goes
    /// to the target's current place with the target's standing polygon as the goal polygon): no §6.1 search, no
    /// occupied test (the target stands at the destination), no border push and no floor ray for a walker without a
    /// standing polygon; the path search of §6.2 may still refuse it. Speed |speed|, 0 or
    /// NaN meaning 150, as `SendActorToPos`.
    pub fn send_actor_to_thing_on(
        &mut self,
        id: ThingId,
        dest: Vec3,
        goal: PolyRef,
        speed: f64,
    ) -> Result<(), Refusal> {
        let speed = if speed.is_nan() || speed == 0.0 {
            DEFAULT_SEND_SPEED
        } else {
            speed.abs()
        };
        if self.nav.polygon(goal).is_none() {
            return Err(Refusal::NoPolygon(NoPolygon::NoWalkableBelow));
        }
        self.unordered_call = true;
        let res = self.external_order_on(id, dest, speed, Some(goal));
        self.unordered_call = false;
        res?;
        // The approach walk of another action is no walk action.
        self.state[id].walk_action = false;
        Ok(())
    }

    /// A walk order from outside the walk (a script, a click, the AI): as [`Self::order_on`], and a walker that was not
    /// walking and now walks plays `startmove`.
    fn external_order(&mut self, id: ThingId, dest: Vec3, speed: f64) -> Result<(), Refusal> {
        self.external_order_on(id, dest, speed, None)
    }

    /// [`Self::external_order`] with the goal polygon given (`movement` §3.1 rev 9: an AI order brings its own;
    /// `None`: the search of §6.1).
    fn external_order_on(
        &mut self,
        id: ThingId,
        dest: Vec3,
        speed: f64,
        goal: Option<PolyRef>,
    ) -> Result<(), Refusal> {
        let was_walking = self.state.get(id).is_some_and(|s| s.walk.is_some());
        let kept = self
            .state
            .get(id)
            .and_then(|s| s.walk.as_ref())
            .and_then(|w| w.detour);
        let had_floor = self.things.get(id).is_some_and(|t| t.standing.is_some());
        self.order_on(id, dest, speed, None, goal, OrderBy::Other, None)?;
        // `movement` §4.3 rev 21 "On a detour": a new walk order whose path search gives waypoints keeps
        // the walker on its detour, with the destination stored at the detour's start; one with a single leg, or one
        // the walker receives without a standing polygon, ends it (a refused order changes nothing).
        if !self.improved
            && let (Some(det), true) = (kept, had_floor)
            && let Some(w) = self.state[id].walk.as_mut()
            && w.detour.is_none()
            && w.points.len() > 1
        {
            w.detour = Some(det);
        }
        if !was_walking && self.state[id].walk.is_some() {
            self.events.push(MoveEvent::WalkStart { thing: id });
        }
        Ok(())
    }

    /// A player click or AI order (movement §3.1, §4.4): the speed by the order's choice times the movement-speed
    /// factor, refused when the destination is occupied, a destination on a region border moved into the region.
    pub fn order_walk(
        &mut self,
        id: ThingId,
        dest: Vec3,
        choice: OrderSpeed,
    ) -> Result<(), Refusal> {
        let t = self.things.get(id).ok_or(Refusal::NoThing)?;
        let base = match choice {
            OrderSpeed::Walk => t.walk_speed,
            OrderSpeed::Run => t.run_speed,
            OrderSpeed::Auto { run_held: true } => t.run_speed,
            OrderSpeed::Auto { run_held: false } => {
                if dist(t.pos, dest) < WALK_DISTANCE {
                    t.walk_speed
                } else {
                    t.run_speed
                }
            }
        };
        let speed = base * t.speed_factor;
        let dest = if self.improved && t.ttype.is_actor_like() {
            self.free_click(id, dest, speed)?
        } else {
            dest
        };
        self.searched_order(id, dest, speed)
    }

    /// The walk start of a player or AI order whose goal polygon is the §6.1 search's (movement §3.1, §4.4, §6.1):
    /// the goal polygon (found without a standing polygon for a walker that has none, rev 16), the occupied test,
    /// the refusal for want of a goal polygon, then
    /// (rev 17) the floor ray of a walker without a standing polygon, the border push and the path search. A refusal
    /// before the ray changes nothing; one by the path search keeps the ray's floor and the running walk's new speed
    /// ([`Self::refused_by_path`]).
    fn searched_order(&mut self, id: ThingId, dest: Vec3, speed: f64) -> Result<(), Refusal> {
        let t = self.things.get(id).ok_or(Refusal::NoThing)?;
        let had_floor = t.standing.is_some();
        let goal = self.nav.destination_polygon(t.standing, t.sector, dest);
        let from = goal.ok().map(|g| g.sector).or(t.sector);
        if self.occupied_in(id, dest, from) {
            return Err(Refusal::Occupied);
        }
        let goal = goal.map_err(Refusal::NoPolygon)?;
        let fallback = self.floor_for_walk_order(id);
        let dest = self
            .nav
            .push_into_region(goal, dest, self.things[id].path_radius());
        // A walker that had a standing polygon has its goal searched again by the order;
        // one without keeps the goal found without it (rev 16).
        let given = (!had_floor).then_some(goal);
        let res = self.external_order_on(id, dest, speed, given);
        self.refused_by_path(id, &res, speed);
        res?;
        self.take_goal_floor(id, fallback, Some(goal));
        // A click's or the AI's walk order makes a walk action.
        self.state[id].walk_action = true;
        Ok(())
    }

    /// `movement` rev 17 §6.1: a walk order of the AI or the mouse that the
    /// path search refuses leaves a running walk going on at the refused order's speed (walk or run). The end of the
    /// walker's current non-walk action is the caller's (it does not stop the walker).
    fn refused_by_path(&mut self, id: ThingId, res: &Result<(), Refusal>, speed: f64) {
        if !self.improved
            && matches!(res, Err(Refusal::Path(_)))
            && let Some(w) = self.state.get_mut(id).and_then(|s| s.walk.as_mut())
        {
            w.speed = speed;
        }
    }

    /// An AI order at the speed the AI chose (movement §3.1: the AI's walk or run speed, already multiplied by the
    /// movement-speed factor): refused when the destination is occupied (§4.4 rev 9: every AI order but the pursuit's
    /// walk), a destination on a region border moved into the region, then
    /// as [`Self::order_on`]. The AI steps whose goal polygon no spec names (the walk home, pedestrians, effect modes,
    /// party and pet follows) take the goal polygon of §6.1 (VERIFICATION Q115); the chase and the pursuit bring
    /// theirs ([`Self::order_ai_walk_on`]).
    pub fn order_ai_walk(&mut self, id: ThingId, dest: Vec3, speed: f64) -> Result<(), Refusal> {
        self.searched_order(id, dest, speed)
    }

    /// An AI order that brings its own goal polygon (`movement` §3.1 rev 9; `ai` §4.3 rev 15: the chase point's
    /// floor or the target's standing polygon; §4.4: the pursuit's walk to the target's polygon): no §6.1 search. The
    /// occupied test of §4.4 (when `occupied_test`; the pursuit's walk takes none) is made on the destination as given,
    /// before the border push onto the goal polygon's region; the path search of §6.2 may still refuse the order. An
    /// order refused before the floor ray of a walker without a standing polygon changes nothing (a running walk goes
    /// on); one the path search refuses keeps that floor and gives a running walk its speed.
    pub fn order_ai_walk_on(
        &mut self,
        id: ThingId,
        dest: Vec3,
        goal: PolyRef,
        speed: f64,
        occupied_test: bool,
    ) -> Result<(), Refusal> {
        self.order_ai_walk_on_point(id, dest, goal, speed, occupied_test, PushedPoint::Copy)
            .0
    }

    /// [`Self::order_ai_walk_on`] for an order whose point is not a copy (`movement` rev 28 §3.1, V81: the push
    /// works on the point the order is given). With [`PushedPoint::Thing`] the point is that thing's own position
    /// (the pursuit's target, the chase's target and the follows' leader without a floor): a push that moves the point
    /// (1 … 3 pushes, inside afterwards) puts that thing at the pushed point (its x and y, its z the goal polygon's
    /// height there) with no step, no collision test and no change of its sector, region states or standing polygon,
    /// before the walk's path search (so also when the path search then refuses the order). With
    /// [`PushedPoint::Stored`] the point is a stored value of the caller (the walk home's home position): the pushed
    /// point is handed back for the caller to store. The second value is the pushed point when a push moved it.
    pub fn order_ai_walk_on_point(
        &mut self,
        id: ThingId,
        dest: Vec3,
        goal: PolyRef,
        speed: f64,
        occupied_test: bool,
        point: PushedPoint,
    ) -> (Result<(), Refusal>, Option<Vec3>) {
        let mut moved = None;
        let res =
            self.order_ai_walk_on_inner(id, dest, goal, speed, occupied_test, point, &mut moved);
        (res, moved)
    }

    #[allow(clippy::too_many_arguments)]
    fn order_ai_walk_on_inner(
        &mut self,
        id: ThingId,
        dest: Vec3,
        goal: PolyRef,
        speed: f64,
        occupied_test: bool,
        point: PushedPoint,
        moved: &mut Option<Vec3>,
    ) -> Result<(), Refusal> {
        let Some(t) = self.things.get(id) else {
            return Err(Refusal::NoThing);
        };
        if self.nav.polygon(goal).is_none() {
            return Err(Refusal::NoPolygon(NoPolygon::NoWalkableBelow));
        }
        let radius = t.path_radius();
        // §4.4 rev 11: the occupied test searches from the sector of the order's goal polygon.
        if occupied_test && self.occupied_in(id, dest, Some(goal.sector)) {
            return Err(Refusal::Occupied);
        }
        // §6.1 rev 17: the floor ray comes after the order's own refusals, before the path search.
        let fallback = self.floor_for_walk_order(id);
        let pushed = self.nav.push_into_region(goal, dest, radius);
        if pushed[0] != dest[0] || pushed[1] != dest[1] {
            *moved = Some(pushed);
            if !self.improved
                && let PushedPoint::Thing(o) = point
                && let Some(th) = self.things.get_mut(o)
            {
                th.pos = pushed;
            }
        }
        let dest = pushed;
        let res = self.external_order_on(id, dest, speed, Some(goal));
        self.refused_by_path(id, &res, speed);
        res?;
        self.take_goal_floor(id, fallback, Some(goal));
        self.state[id].walk_action = true;
        Ok(())
    }

    /// `movement` rev 16 §6.1: a walk order of the AI or of the mouse given to a walker without a standing
    /// polygon (a thing made during play before its first move, `natives thing` §4.1) gives it one by the ray of
    /// §9.2 at its position (no old polygon to keep); rev 17: after the order's own refusals (busy, no goal polygon,
    /// occupied destination) and before its path search. Whether the ray found none, so that the walk is the single
    /// straight leg and the walker takes the goal polygon at the order ([`Self::take_goal_floor`]).
    /// `SendActorToPos` and an action's walk to its target thing make no ray (they do not come here).
    fn floor_for_walk_order(&mut self, id: ThingId) -> bool {
        let Some(t) = self.things.get(id) else {
            return false;
        };
        if t.standing.is_some() || t.move_kind != MoveKind::Walker {
            return false;
        }
        let floor = self.nav.ray_floor(t.pos, t.sector, t.ray_shape());
        self.things[id].standing = floor;
        floor.is_none()
    }

    /// The fallback of §6.1 rev 16 (r2 r-specmaint-32): when the ray of [`Self::floor_for_walk_order`] found no
    /// walkable polygon, the walker takes the goal polygon as its standing polygon at once, at the order and before
    /// its first step, once the walk has started; its move steps then treat it as the old polygon of §9.2.
    fn take_goal_floor(&mut self, id: ThingId, fallback: bool, goal: Option<PolyRef>) {
        if fallback
            && self.state[id].walk.is_some()
            && let Some(g) = goal
            && self.things[id].standing.is_none()
        {
            self.things[id].standing = Some(g);
        }
    }

    /// The thing's standing polygon brought up to date by the rule of §9.2 (kept while its position is inside it,
    /// else the ray's polygon, else kept): `ai` §4.3 rev 15, the target's polygon at the chase decision.
    pub fn refresh_standing(&mut self, id: ThingId) -> Option<PolyRef> {
        let t = self.things.get(id)?;
        let standing = self
            .nav
            .standing_polygon(t.standing, t.pos, t.sector, t.ray_shape());
        self.things[id].standing = standing;
        standing
    }

    /// The polygon the standing-polygon ray of §9.2 finds for a thing of `id`'s shape standing at `p`, the ray start's
    /// sector looked for from `id`'s sector first; none when `id` is in no sector (`ai` §4.3 rev 15: the
    /// chase point's floor, with the target's shape and sector). No current standing polygon is preferred.
    pub fn floor_as(&self, id: ThingId, p: Vec3) -> Option<PolyRef> {
        let t = self.things.get(id)?;
        let sector = t.sector?;
        self.nav.ray_floor(p, Some(sector), t.ray_shape())
    }

    /// `movement` rev 13 §3.1 "The point beside the controlled character": with d = 1.1 × (the member's
    /// radius + the controlled character's; 0 for collision shape 0) and f the controlled character's forward axis
    /// flattened, the candidates at distance d in the directions f turned by 0°, +45°, −45°, +90°, −90°, +135°,
    /// −135°, 180° (game sine and cosine); each takes the floor below the candidate raised by 60 within 60 units
    /// (started from the controlled character's sector; none: skipped) and is taken unless the member placed there
    /// overlaps another thing than the controlled character (the §4.4 test with the member's shape). No candidate:
    /// the controlled character's own position.
    pub fn point_beside(&self, member: ThingId, controlled: ThingId) -> Vec3 {
        let (Some(m), Some(c)) = (self.things.get(member), self.things.get(controlled)) else {
            return self.things.get(controlled).map_or([0.0; 3], |c| c.pos);
        };
        let r = |t: &MoveThing| {
            if t.shape == ShapeKind::None {
                0.0
            } else {
                t.radius
            }
        };
        let d = 1.1 * (r(m) + r(c));
        let f = c.axes[1];
        let len = (f[0] * f[0] + f[1] * f[1]).sqrt();
        if len > 0.0 {
            let f = [f[0] / len, f[1] / len];
            // The k-th candidate's turn: 0, then ±45 · ⌈k / 2⌉ (positive first), the last 180.
            for k in 0..8u8 {
                let step = 45.0 * f32::from(k.div_ceil(2));
                let turn = match k {
                    7 => 180.0,
                    _ if k % 2 == 1 => step,
                    _ => -step,
                };
                let (sn, cs) = crate::camera::trig::sin_cos(turn);
                let (sn, cs) = (f64::from(sn), f64::from(cs));
                let dir = [f[0] * cs - f[1] * sn, f[0] * sn + f[1] * cs];
                let cand = [c.pos[0] + d * dir[0], c.pos[1] + d * dir[1], c.pos[2]];
                let top = [cand[0], cand[1], cand[2] + 60.0];
                let Some((floor, z)) = self.nav.segment_floor(top, 60.0, c.sector) else {
                    continue;
                };
                let point = [cand[0], cand[1], z];
                let body = Body::of(m, point);
                let found = nearest_overlap(
                    &self.nav,
                    &self.things,
                    &self.lists,
                    Some(floor.sector),
                    &body,
                    |id, t| {
                        id != controlled
                            && t.ttype != ThingType::Item
                            && !t.dead
                            && !t.disable_collide
                    },
                );
                if found.is_none_or(|(x, _)| x == member) {
                    return point;
                }
            }
        }
        c.pos
    }

    /// The destination search of an AI order: the §6.1 search from walker `id`'s
    /// standing polygon and sector for `p`, whose last step accepts a polygon up to 128 + `extra` below `p`.
    pub fn destination_floor(&self, id: ThingId, p: Vec3, extra: f64) -> Option<PolyRef> {
        let t = self.things.get(id)?;
        self.nav
            .destination_polygon_reach(t.standing, t.sector, p, extra)
            .ok()
    }

    /// The polygon of a point by the §6.1 rule for the point in its own sector, with no standing polygon (`movement`
    /// §3.1 rev 11: an interest point's polygon); none when the point is in no sector or has no polygon below.
    pub fn point_floor(&self, p: Vec3) -> Option<PolyRef> {
        self.nav.first_sector(p)?;
        self.nav.destination_polygon(None, None, p).ok()
    }

    /// The flyers' move: no walk order, a single straight leg to `dest`
    /// with the point's polygon `goal`, no occupied test, no path search and no border push. Refused for a dead
    /// walker and a destination less than 0.1 away. A walker that was not walking plays `startmove`. In the walker trace
    /// record a walk without a walk order: no `order`, no `path`, its `leg`
    /// `by` `other`; it stores its goal polygon only when the walker has none stored.
    pub fn fly_straight(
        &mut self,
        id: ThingId,
        dest: Vec3,
        goal: Option<PolyRef>,
        speed: f64,
    ) -> Result<(), Refusal> {
        let t = self.things.get(id).ok_or(Refusal::NoThing)?;
        if t.dead || t.health <= 0.0 {
            return Err(Refusal::Dead);
        }
        if dist(t.pos, dest) < ARRIVE {
            return Err(Refusal::TooClose);
        }
        if self.state[id].stored_goal.is_none() {
            self.state[id].stored_goal = goal;
        }
        let was_walking = self.state[id].walk.is_some();
        self.begin(
            id,
            Walk {
                speed,
                points: vec![dest],
                leg: 0,
                dir: [0.0; 3],
                remaining: 0.0,
                pause_until: None,
                detour: None,
                flying: true,
                given_goal: goal,
            },
            LegBy::Other,
        );
        if !was_walking {
            self.events.push(MoveEvent::WalkStart { thing: id });
        }
        Ok(())
    }

    /// The plane normal of the polygon a walker's destination lies on (the goal polygon of movement §6.1 from where it
    /// stands; `world` §13.5 item 1 rev 10: the walk-target marker lies in that plane).
    pub fn target_normal(&self, id: ThingId, dest: Vec3) -> Option<Vec3> {
        let t = self.things.get(id)?;
        let goal = self
            .nav
            .destination_polygon(t.standing, t.sector, dest)
            .ok()?;
        Some(self.nav.polygon(goal)?.normal)
    }

    /// Movement §4.4: with the walker's shape placed at the destination, the nearest overlapping thing (items, dead
    /// actors and things with DISABLECOLLIDE left out; the walker itself takes part) is not the walker.
    pub fn occupied(&self, id: ThingId, dest: Vec3) -> bool {
        self.occupied_in(id, dest, self.things[id].sector)
    }

    /// [`Self::occupied`] with the sector search of §4.1 starting from `sector` (§4.4 rev 11: a walk order's test
    /// starts from the sector of the order's goal polygon).
    pub fn occupied_in(&self, id: ThingId, dest: Vec3, sector: Option<u32>) -> bool {
        let w = &self.things[id];
        let body = Body::of(w, dest);
        let found = nearest_overlap(
            &self.nav,
            &self.things,
            &self.lists,
            sector,
            &body,
            |_, t| t.ttype != ThingType::Item && !t.dead && !t.disable_collide,
        );
        found.is_some_and(|(x, _)| x != id)
    }

    /// `CodexThing.Stop`: ends a walk at once (no arrived event); true for an existing thing.
    pub fn stop(&mut self, id: ThingId) -> bool {
        let Some(s) = self.state.get_mut(id) else {
            return false;
        };
        let stopped = s.walk.take().is_some();
        // A tracker stops where it is, without arrived event (natives_thing §6.3).
        s.track = None;
        s.pivot = None;
        if stopped {
            self.events.push(MoveEvent::Idle { thing: id });
            self.events.push(MoveEvent::WalkStop { thing: id });
            if self.traced(id) {
                self.note(id, Event::Stop { by: StopBy::Other });
            }
        }
        true
    }

    /// The tracker's current and goal frame numbers.
    pub fn track_frames(&self, id: ThingId) -> (i32, i32) {
        self.state
            .get(id)
            .map_or((0, 0), |s| (s.cur_frame, s.goal_frame))
    }

    /// `AllocateFrames`' reset: no move in progress, current and goal frame 0, zero velocity,
    /// rotation velocity and physics flags, and the tracker's angle state (0, 0, 0).
    pub fn reset_movement(&mut self, id: ThingId) {
        let (Some(s), Some(t)) = (self.state.get_mut(id), self.things.get_mut(id)) else {
            return;
        };
        let stopped = s.walk.take().is_some();
        s.track = None;
        s.pivot = None;
        s.cur_frame = 0;
        s.goal_frame = 0;
        t.physics.velocity = [0.0; 3];
        t.physics.rot_velocity = [0.0; 3];
        t.physics.set_flags(0);
        t.angles = [0.0; 3];
        if stopped && self.traced(id) {
            self.note(id, Event::Stop { by: StopBy::Other });
        }
    }

    /// `CodexThing.RotatePivot`: a relative rotation of a tracker by `amounts` (degrees in
    /// total, about the world axes) around `pivot` over `seconds` (> 0) of game time; it replaces any move in
    /// progress (that move ends without arrived event). The move-start foley plays; no loop sound.
    pub fn rotate_about(
        &mut self,
        id: ThingId,
        frame: i32,
        pivot: Vec3,
        amounts: Vec3,
        seconds: f64,
    ) -> bool {
        let Some(t) = self.things.get(id) else {
            return false;
        };
        if t.move_kind != MoveKind::Tracker || seconds.is_nan() || seconds <= 0.0 {
            return false;
        }
        let Ok(frame) = usize::try_from(frame) else {
            return false;
        };
        let start_angles = self.track_angles(id);
        let s = &mut self.state[id];
        s.track = None;
        s.walk = None;
        s.goal_frame = frame as i32;
        s.pivot = Some(PivotMove {
            frame,
            pivot,
            start_pos: t.pos,
            start_angles,
            amounts,
            duration: seconds,
            elapsed: 0.0,
        });
        self.events.push(MoveEvent::TrackStart {
            thing: id,
            was_moving: true,
        });
        true
    }

    /// The angles a tracker's moves start from.
    fn track_angles(&self, id: ThingId) -> Vec3 {
        self.things[id].angles
    }

    /// Whether the next [`MoveSim::frame`] makes a walk step (a sidestep or a paused walk's test included) or a
    /// tracker step of thing `id`: the moves after which the regions are tested (movement rev 7 §9.1; a physics step
    /// tests none).
    pub fn steps_in_frame(&self, id: ThingId) -> bool {
        let (Some(s), Some(t)) = (self.state.get(id), self.things.get(id)) else {
            return false;
        };
        match t.move_kind {
            MoveKind::Walker => s.walk.is_some(),
            MoveKind::Tracker => s.track.is_some() || s.pivot.is_some(),
            _ => false,
        }
    }

    /// `CodexThing.IsMoving`: walking (pauses included), tracking, or a physics thing with a velocity.
    pub fn is_moving(&self, id: ThingId) -> bool {
        let (Some(s), Some(t)) = (self.state.get(id), self.things.get(id)) else {
            return false;
        };
        s.walk.is_some()
            || s.track.is_some()
            || s.pivot.is_some()
            || (t.move_kind == MoveKind::Physics && t.physics.velocity != [0.0; 3])
    }

    /// `CodexThing.SetPosition` (movement §8): position set directly, orientation and standing polygon kept, sector
    /// updated; no collision test.
    pub fn set_position(&mut self, id: ThingId, pos: Vec3) -> bool {
        if id >= self.things.len() {
            return false;
        }
        self.things[id].pos = pos;
        self.update_sector(id);
        true
    }

    /// A placement by combat or feeding (movement §8): position set directly, sector and standing polygon updated,
    /// no collision.
    pub fn place(&mut self, id: ThingId, pos: Vec3) -> bool {
        if id >= self.things.len() {
            return false;
        }
        let t = &self.things[id];
        let standing = self
            .nav
            .standing_polygon(t.standing, pos, t.sector, t.ray_shape());
        let t = &mut self.things[id];
        t.pos = pos;
        t.standing = standing;
        self.update_sector(id);
        true
    }

    /// `CodexThing.SetVelocity` (movement §8, quirks Q5, Q6): physics things only.
    pub fn set_velocity(&mut self, id: ThingId, v: Vec3) -> bool {
        match self.things.get_mut(id) {
            Some(t) if t.move_kind == MoveKind::Physics => {
                t.physics.velocity = v;
                true
            }
            _ => false,
        }
    }

    /// `CodexThing.SetRotVelocity`: physics things only.
    pub fn set_rot_velocity(&mut self, id: ThingId, v: Vec3) -> bool {
        match self.things.get_mut(id) {
            Some(t) if t.move_kind == MoveKind::Physics => {
                t.physics.rot_velocity = v;
                true
            }
            _ => false,
        }
    }

    /// `CodexThing.GetVelocity`: zeros for things that are not physics things.
    pub fn velocity(&self, id: ThingId) -> Vec3 {
        match self.things.get(id) {
            Some(t) if t.move_kind == MoveKind::Physics => t.physics.velocity,
            _ => [0.0; 3],
        }
    }

    /// `CodexThing.GetPhysicsFlags` (movement §2 id 87; frozen = bit 3).
    pub fn physics_flags(&self, id: ThingId) -> Option<u32> {
        let t = self.things.get(id)?;
        (t.move_kind == MoveKind::Physics).then(|| t.physics.flags())
    }

    /// `CodexThing.SetPhysicsFlags` / `ClearPhysicsFlags`: the new flag word of a physics
    /// thing; nothing for any other.
    pub fn set_physics_flags(&mut self, id: ThingId, flags: u32) {
        if let Some(t) = self.things.get_mut(id)
            && t.move_kind == MoveKind::Physics
        {
            t.physics.set_flags(flags);
        }
    }

    /// Whether the next [`MoveSim::step_thing`] of `id` is a physics step of its own (movement §8): a physics thing
    /// that is not driven by combat and not frozen (rev 23: only the frozen bit stops the steps; the velocities set
    /// while it was frozen are kept for the steps after a script clears it).
    pub fn physics_turns(&self, id: ThingId) -> bool {
        self.things
            .get(id)
            .is_some_and(|t| t.move_kind == MoveKind::Physics && !t.driven && !t.physics.frozen)
    }

    /// `CodexThing.GetRotVelocity`.
    pub fn rot_velocity(&self, id: ThingId) -> Vec3 {
        match self.things.get(id) {
            Some(t) if t.move_kind == MoveKind::Physics => t.physics.rot_velocity,
            _ => [0.0; 3],
        }
    }

    /// `CodexThing.LookAtPos` (movement §3.3): the facing set at once to the horizontal direction of `p`.
    pub fn look_at_pos(&mut self, id: ThingId, p: Vec3) -> bool {
        let Some(t) = self.things.get_mut(id) else {
            return false;
        };
        let d = [p[0] - t.pos[0], p[1] - t.pos[1], 0.0];
        if d[0] != 0.0 || d[1] != 0.0 {
            t.yaw = yaw_of(d);
        }
        true
    }

    /// `CodexThing.LookAtThing`.
    pub fn look_at_thing(&mut self, id: ThingId, other: ThingId) -> bool {
        match self.things.get(other).map(|t| t.pos) {
            Some(p) => self.look_at_pos(id, p),
            None => false,
        }
    }

    /// `CodexThing.MoveToFrame` (movement §7, quirk Q4).
    pub fn move_to_frame(&mut self, id: ThingId, frame: i32, speed: f64) -> bool {
        let Some(t) = self.things.get(id) else {
            return false;
        };
        if t.move_kind != MoveKind::Tracker {
            return false;
        }
        let Some(target) = usize::try_from(frame)
            .ok()
            .and_then(|f| t.track.get(f))
            .copied()
        else {
            return false;
        };
        if target.pos == t.pos {
            return true;
        }
        let delta_pos = sub(target.pos, t.pos);
        let length = len(delta_pos);
        let was_moving = self.state[id].track.is_some() || self.state[id].pivot.is_some();
        self.state[id].pivot = None;
        self.state[id].goal_frame = frame;
        self.state[id].track = Some(TrackMove {
            frame: frame as usize,
            start_pos: t.pos,
            start_angles: t.angles,
            delta_pos,
            delta_angles: sub(target.angles, t.angles),
            rate: speed / length,
            f: 0.0,
        });
        self.events.push(MoveEvent::TrackStart {
            thing: id,
            was_moving,
        });
        true
    }

    /// `CodexActor.SetActorWalkSpeed`: returns the old value.
    pub fn set_walk_speed(&mut self, id: ThingId, v: f64) -> Option<f64> {
        self.things
            .get_mut(id)
            .map(|t| std::mem::replace(&mut t.walk_speed, v))
    }

    /// `CodexActor.SetActorRunSpeed`: returns the old value.
    pub fn set_run_speed(&mut self, id: ThingId, v: f64) -> Option<f64> {
        self.things
            .get_mut(id)
            .map(|t| std::mem::replace(&mut t.run_speed, v))
    }

    /// `CodexThing.SetCollideType`: returns the old shape; values outside 0..3 leave the shape unchanged.
    pub fn set_collide_type(&mut self, id: ThingId, code: i32) -> Option<ShapeKind> {
        let t = self.things.get_mut(id)?;
        let old = t.shape;
        if let Some(s) = ShapeKind::from_code(code) {
            t.shape = s;
        }
        Some(old)
    }

    /// `CodexThing.GetSector`: the `.nil` index of the thing's sector (open point 3: verified on `movement_dense`).
    pub fn sector(&self, id: ThingId) -> Option<u32> {
        self.things.get(id)?.sector
    }

    // ---------------------------------------------------------------------------------------------------------
    // Planning

    /// Plans a walk from the thing's position: `Ok(None)` for a successful search without waypoints (quirk Q12). The
    /// goal polygon is `goal` when the order brings one, else the one of §6.1. With `traced` also the goal polygon
    /// taken and the walker trace record's `path` event of the search (`neutral dump` §6.9; `None` when the plan
    /// stopped before its path search).
    fn plan(
        &self,
        id: ThingId,
        dest: Vec3,
        speed: f64,
        goal: Option<PolyRef>,
        traced: bool,
    ) -> (
        Result<Option<Walk>, Refusal>,
        Option<PolyRef>,
        Option<Event>,
    ) {
        let Some(t) = self.things.get(id) else {
            return (Err(Refusal::NoThing), None, None);
        };
        if t.dead || t.health <= 0.0 {
            return (Err(Refusal::Dead), None, None);
        }
        let goal_given = goal;
        let goal = match goal {
            Some(g) => g,
            None => match self.nav.destination_polygon(t.standing, t.sector, dest) {
                Ok(g) => g,
                Err(e) => return (Err(Refusal::NoPolygon(e)), None, None),
            },
        };
        let result = if t.standing.is_none() {
            PathResult::SameRegion
        } else {
            let asker = Asker {
                is_actor: t.ttype == ThingType::Actor,
                radius: t.path_radius(),
            };
            if self.improved && t.ttype.is_actor_like() {
                path::improved::search(&self.nav, t.pos, t.standing, dest, goal, asker, |p| {
                    self.obstacle(id, p)
                })
            } else {
                path::search(&self.nav, t.pos, t.standing, dest, goal, asker)
            }
        };
        // `neutral dump` rev 31 §6.9: a walker without a standing polygon makes no path search, so no
        // `path` event.
        let note = (traced && t.standing.is_some()).then(|| Event::Path {
            from: t.pos,
            start: t.standing,
            to: dest,
            goal: Some(goal),
            result: outcome_of(&result),
        });
        let mut points = match result {
            PathResult::SameRegion => {
                if dist(t.pos, dest) < ARRIVE {
                    return (Err(Refusal::TooClose), Some(goal), note);
                }
                Vec::new()
            }
            PathResult::Waypoints(w) if w.is_empty() => return (Ok(None), Some(goal), note),
            PathResult::Waypoints(w) => w,
            PathResult::Failed(f) => return (Err(Refusal::Path(f)), Some(goal), note),
        };
        points.push(dest);
        let walk = Walk {
            speed,
            points,
            leg: 0,
            dir: [0.0; 3],
            remaining: 0.0,
            pause_until: None,
            detour: None,
            flying: false,
            given_goal: goal_given,
        };
        (Ok(Some(walk)), Some(goal), note)
    }

    /// Starts a walk order: a new order replaces the current one. The goal polygon is `goal` when the order brings
    /// one, else the one of §6.1. `by`: who asks (the walker trace record's `order`);
    /// `record_goal`: the goal polygon the record states for the order and stores (`neutral dump` rev 31 §6.9
    /// Q2052: the walk on to a stored destination brings the one stored at the detour's start), `None`: the one the
    /// plan took. The record writes no `order` for an order refused before its walk start (no thing, a dead
    /// walker, no goal polygon) and none for a walk without a walk order ([`MoveSim::unordered_call`] for a walker
    /// without a standing polygon: its leg is `by` `other`).
    #[allow(clippy::too_many_arguments)]
    fn order_on(
        &mut self,
        id: ThingId,
        dest: Vec3,
        speed: f64,
        detour: Option<Detour>,
        goal: Option<PolyRef>,
        by: OrderBy,
        record_goal: Option<PolyRef>,
    ) -> Result<(), Refusal> {
        let traced = self.traced(id);
        let before = self.things.get(id).map(|t| (t.pos, t.standing));
        let unordered =
            by == OrderBy::Other && self.unordered_call && before.is_some_and(|b| b.1.is_none());
        let (planned, goal_taken, path_note) = self.plan(id, dest, speed, goal, traced);
        let before_start = matches!(
            planned,
            Err(Refusal::NoThing | Refusal::Dead | Refusal::NoPolygon(_))
        );
        let goal_rec = record_goal.or(goal_taken).or(goal);
        let mark = self.trace_mark();
        let written = traced && !before_start && !unordered;
        if written && let Some((from, stand)) = before {
            let e = Event::Order {
                by,
                from,
                stand,
                to: dest,
                goal: goal_rec,
                speed,
                ok: false,
            };
            self.note(id, e);
            if let Some(e) = path_note {
                self.note(id, e);
            }
        }
        let Some(mut w) = planned? else {
            return Ok(());
        };
        w.detour = detour;
        // Q2052: a walk without a walk order stores its polygon only when none is stored.
        if !unordered || self.state[id].stored_goal.is_none() {
            self.state[id].stored_goal = goal_rec;
        }
        self.begin(
            id,
            w,
            if unordered {
                LegBy::Other
            } else {
                LegBy::Order
            },
        );
        if written && let Some(Event::Order { ok, .. }) = self.noted_at(mark) {
            *ok = true;
        }
        Ok(())
    }

    /// Starts walk `w` of thing `id`. `movement` §4.3 rev 19: the pause belongs to the walker, not to the
    /// walk: a walk order given while a pause runs keeps the paused-until time (the new leg is faced at once; the
    /// first step waits for the pause's end). Only a stop of the walk (the walk is gone) clears it.
    fn begin(&mut self, id: ThingId, mut w: Walk, by: LegBy) {
        let now = self.now_ms;
        if self.improved
            && self.state[id]
                .walk
                .as_ref()
                .is_none_or(|old| old.dest() != w.dest())
        {
            self.state[id].steering = improved::Steering::default();
        }
        if !self.improved
            && let Some(until) = self.state[id]
                .walk
                .as_ref()
                .and_then(|old| old.pause_until)
                .filter(|&until| now <= until)
        {
            w.pause_until = Some(until);
        }
        self.state[id].walk = Some(w);
        self.begin_leg(id, by);
    }

    /// Sets up the current leg from the thing's position: waypoint legs shorter than 0.1 are skipped; the facing
    /// is set unless the leg is steep (|dz| ≥ 0.8). `by`: why the leg starts (the walker trace record's `leg`; each try
    /// is one `leg` event with that cause, a skipped leg as not started, `neutral dump` rev 31 §6.9 Q2054).
    fn begin_leg(&mut self, id: ThingId, by: LegBy) {
        let traced = self.traced(id);
        let rd = self.rounding();
        let pos = self.things[id].pos;
        let Some(w) = self.state[id].walk.as_mut() else {
            return;
        };
        let mut notes = Vec::new();
        loop {
            let v = sub(w.end(), pos);
            let l = len(v);
            if !w.last_leg() && l < ARRIVE {
                if traced {
                    notes.push(Event::Leg {
                        by,
                        from: pos,
                        to: w.end(),
                        speed: w.speed,
                        ok: false,
                        dir: None,
                        remaining: None,
                    });
                }
                w.leg += 1;
                continue;
            }
            let (dir, remaining) = leg_from(pos, w.end(), rd);
            w.remaining = remaining;
            if let Some(dir) = dir {
                w.dir = dir;
                if w.dir[2].abs() < 0.8 {
                    self.things[id].yaw = yaw_of(w.dir);
                }
            }
            if traced {
                notes.push(leg_note(w, pos, by));
            }
            break;
        }
        for e in notes {
            self.note(id, e);
        }
    }

    /// Re-aims the current leg at its end from the thing's position; with `face` also faces it.
    fn reaim(&mut self, id: ThingId, face: bool) {
        let rd = self.rounding();
        let pos = self.things[id].pos;
        let Some(w) = self.state[id].walk.as_mut() else {
            return;
        };
        let (dir, remaining) = leg_from(pos, w.end(), rd);
        w.remaining = remaining;
        if let Some(dir) = dir {
            w.dir = dir;
            if face && w.dir[2].abs() < 0.8 {
                self.things[id].yaw = yaw_of(w.dir);
            }
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // The frame

    /// One frame of movement: the game clock advances by `dt_ms`, then every thing moves in thing order.
    pub fn frame(&mut self, dt_ms: u64) {
        self.begin_frame(dt_ms);
        for id in 0..self.things.len() {
            self.step_thing(id, dt_ms);
        }
    }

    /// The start of a frame's movement: the game clock advances by `dt_ms`. Each thing then makes its own step in
    /// its own update ([`Self::step_thing`]; `ai` §4.3 rev 18, 19: the things' whole updates in their update
    /// order, each thing's walk step before its brain).
    pub fn begin_frame(&mut self, dt_ms: u64) {
        self.now_ms += dt_ms;
        if let Some(t) = self.trace.as_mut() {
            t.dt_ms = Some(dt_ms);
        }
    }

    /// The movement of thing `id` in its update of the frame (`dt_ms` the frame's step): a walk, tracker, pivot or
    /// physics step.
    pub fn step_thing(&mut self, id: ThingId, dt_ms: u64) {
        let dt = dt_ms as f64 / 1000.0;
        let Some(t) = self.things.get(id) else {
            return;
        };
        match t.move_kind {
            MoveKind::Walker if self.state[id].walk.is_some() => self.step_walker(id, dt),
            MoveKind::Tracker if self.state[id].track.is_some() => self.step_tracker(id, dt),
            MoveKind::Tracker if self.state[id].pivot.is_some() => self.step_pivot(id, dt),
            MoveKind::Physics if !self.things[id].driven => self.step_physics(id, dt),
            _ => {}
        }
    }

    /// Moves a thing after a walk step or sidestep: standing polygon, floor height, sector.
    fn move_walker(&mut self, id: ThingId, mut p: Vec3) {
        let t = &self.things[id];
        let standing = self
            .nav
            .standing_polygon(t.standing, p, t.sector, t.ray_shape());
        if let Some(poly) = standing.and_then(|s| self.nav.polygon(s))
            && poly.normal[2] > 0.3
            && let Some(z) = poly.plane_z(p[0], p[1])
        {
            p[2] = z;
        }
        let t = &mut self.things[id];
        t.pos = single3(p);
        t.standing = standing;
        self.update_sector(id);
    }

    fn update_sector(&mut self, id: ThingId) {
        let t = &self.things[id];
        let from = t.sector;
        let to = self.nav.update_sector(from, t.pos);
        if to != from {
            self.things[id].sector = to;
            self.lists.change(id, from, to);
            self.events.push(MoveEvent::Sector {
                thing: id,
                from,
                to,
            });
        }
    }

    /// The thing blocking walker `id` placed at `at`, walking along `d` (movement §4.2).
    pub fn blocker(&self, id: ThingId, at: Vec3, d: Vec3) -> Option<ThingId> {
        let w = &self.things[id];
        if matches!(w.shape, ShapeKind::None | ShapeKind::Box) {
            return None;
        }
        let body = Body::of(w, at);
        nearest_overlap(
            &self.nav,
            &self.things,
            &self.lists,
            w.sector,
            &body,
            |oid, t| {
                oid != id
                    && t.ttype.blocks_walkers()
                    && !t.disable_collide
                    && !t.no_block
                    && !(t.dead && t.ttype == ThingType::Actor)
                    && dot(sub(t.pos, w.pos), d) > 0.0
            },
        )
        .map(|(b, _)| b)
    }

    fn finish_walk(&mut self, id: ThingId, arrived: bool, by: StopBy) {
        self.state[id].walk = None;
        self.events.push(MoveEvent::Idle { thing: id });
        self.events.push(MoveEvent::WalkStop { thing: id });
        if arrived {
            self.events.push(MoveEvent::Arrived {
                thing: id,
                frame: 0,
            });
        }
        if self.traced(id) {
            self.note(id, Event::Stop { by });
        }
    }

    /// The current leg is complete: the next leg starts now, or the walk ends (a detour walks on to its
    /// destination with a new path search).
    fn complete_leg(&mut self, id: ThingId) {
        let Some(w) = self.state[id].walk.as_mut() else {
            return;
        };
        if !w.last_leg() {
            w.leg += 1;
            self.begin_leg(id, LegBy::Next);
            return;
        }
        if let Some(det) = w.detour {
            let speed = w.speed;
            self.state[id].walk = None;
            if self
                .order_on(
                    id,
                    det.dest,
                    speed,
                    None,
                    det.goal,
                    OrderBy::Stored,
                    det.trace_goal,
                )
                .is_err()
                || self.state[id].walk.is_none()
            {
                // D: the spec does not say what follows when the walk on from a detour point cannot start.
                self.finish_walk(id, false, StopBy::Other);
            }
            return;
        }
        self.finish_walk(id, true, StopBy::End);
    }

    fn step_walker(&mut self, id: ThingId, dt: f64) {
        let now = self.now_ms;
        let Some(w) = self.state[id].walk.as_mut() else {
            return;
        };
        if let Some(until) = w.pause_until {
            if now <= until {
                return;
            }
            w.pause_until = None;
            let speed = w.speed as f32;
            self.events.push(MoveEvent::PauseEnd { thing: id, speed });
            self.reaim(id, true);
            if self.traced(id)
                && let Some(w) = self.state[id].walk.as_ref()
            {
                let e = leg_note(w, self.things[id].pos, LegBy::Resume);
                self.note(id, e);
            }
            // `movement` §4.3 rev 12, `animation` §9.3 rev 13: the end of a pause takes the walk (or run) clip
            // again.
            self.events.push(MoveEvent::Idle { thing: id });
        }
        if self.move_paused {
            self.finish_walk(id, false, StopBy::Other);
            return;
        }
        let w = self.state[id].walk.as_ref().expect("walk");
        if self.improved && !w.flying && self.things[id].ttype.is_actor_like() {
            self.step_improved(id, dt);
            return;
        }
        if w.last_leg() && w.remaining < ARRIVE {
            // A final leg shorter than 0.1 makes no progress; the walk ends in this frame.
            self.finish_walk(id, true, StopBy::End);
            return;
        }
        // `startup loop` rev 16 §5.7: the step's single-precision results round as the processor's
        // rounding stands (toward minus infinity from a speaker's lip-sync step to the next shadow cast).
        let rd = self.rounding();
        let d = w.dir;
        let from = self.things[id].pos;
        let (step, target, remaining) = step_from(from, d, w.speed, dt, w.remaining, rd);
        let traced = self.traced(id);
        let mark = self.trace_mark();
        let blocker = self.blocker(id, target, d);
        if traced {
            let found = self.found_at(id, target, d);
            let e = Event::Step {
                from,
                to: target,
                len: step,
                found,
                blocker,
                response: Response::Moved,
            };
            self.note(id, e);
        }
        if let Some(b) = blocker {
            let r = self.respond(id, b, step, d);
            if traced && let Some(Event::Step { response, .. }) = self.noted_at(mark) {
                *response = r;
            }
            return;
        }
        self.move_walker(id, target);
        let s = &mut self.state[id];
        s.pause300_taken = false;
        let w = s.walk.as_mut().expect("walk");
        w.remaining = remaining;
        if w.remaining < ARRIVE {
            self.complete_leg(id);
        }
    }

    fn pause(&mut self, id: ThingId, ms: u64) {
        let now = self.now_ms;
        if let Some(w) = self.state[id].walk.as_mut() {
            w.pause_until = Some(now + ms);
            self.events.push(MoveEvent::Idle { thing: id });
            self.events.push(MoveEvent::WalkStop { thing: id });
            if self.traced(id) {
                self.note(
                    id,
                    Event::Pause {
                        ms,
                        until: now + ms,
                    },
                );
            }
        }
    }

    /// Movement §4.3: the response to a blocked step; the row taken.
    fn respond(&mut self, id: ThingId, blocker: ThingId, step: f64, d: Vec3) -> Response {
        let radius = self.things[id].path_radius();
        let w = self.state[id].walk.as_ref().expect("walk");
        // 1: the walker's radius is larger than the remaining length.
        if radius > w.remaining {
            if w.last_leg() {
                self.finish_walk(id, false, StopBy::End);
            } else {
                self.state[id].walk.as_mut().expect("walk").leg += 1;
                self.begin_leg(id, LegBy::Next);
            }
            return Response::LegDone;
        }
        // 2: sidestep.
        if self.sidestep(id, blocker, step, d) {
            return Response::Sidestep;
        }
        // 3: an actor blocker and no 300 ms pause since the last plain step.
        if self.things[blocker].ttype.is_actor_like() && !self.state[id].pause300_taken {
            self.state[id].pause300_taken = true;
            self.pause(id, PAUSE_ACTOR);
            return Response::PauseActor;
        }
        // 4: on a detour: give it up, start again towards the destination, pause 100 ms.
        let w = self.state[id].walk.as_ref().expect("walk");
        if let Some(det) = w.detour {
            let speed = w.speed;
            self.state[id].walk = None;
            match self.order_on(
                id,
                det.dest,
                speed,
                None,
                det.goal,
                OrderBy::Stored,
                det.trace_goal,
            ) {
                Ok(()) if self.state[id].walk.is_some() => self.pause(id, PAUSE_GIVE_UP),
                // D: the spec does not say what follows when the new search fails.
                _ => self.finish_walk(id, false, StopBy::Other),
            }
            return Response::GiveUp;
        }
        // 5: a detour.
        if self.detour(id, d) {
            return Response::Detour;
        }
        // 6: pause 500 ms.
        self.pause(id, PAUSE_BLOCKED);
        Response::Pause
    }

    /// A walkable polygon below `p` (sidestep test, movement §4.3 with §9.2).
    fn floor_below(&self, id: ThingId, p: Vec3) -> bool {
        let t = &self.things[id];
        t.standing
            .and_then(|s| self.nav.polygon(s))
            .is_some_and(|poly| poly.contains(p))
            || self.nav.ray_floor(p, t.sector, t.ray_shape()).is_some()
    }

    fn sidestep(&mut self, id: ThingId, blocker: ThingId, step: f64, d: Vec3) -> bool {
        let traced = self.traced(id);
        let refused = |sim: &mut MoveSim| {
            if traced {
                let e = Event::Sidestep {
                    blocker,
                    probe: None,
                    probe_blocker: None,
                    floor: None,
                    ok: false,
                };
                sim.note(id, e);
            }
            false
        };
        let pos = self.things[id].pos;
        let bpos = self.things[blocker].pos;
        // Rev 19: n = (Δx, Δy, 0) · ρ(Δx² + Δy²), Δy and the sum of squares singles, n's components singles.
        let dx = bpos[0] - pos[0];
        let dy = single(bpos[1] - pos[1]);
        let q = single(dx * dx + dy * dy);
        if q <= 0.0 {
            return refused(self);
        }
        let r = approx_rsqrt(q);
        let n = single3([dx * r, dy * r, 0.0]);
        let c = dot(n, d);
        if !(c > 0.0 && c <= 0.95) {
            return refused(self);
        }
        let s = norm(sub(d, scale(n, c + 0.01)));
        let target = add(pos, scale(s, step));
        let probe_blocker = self.blocker(id, target, d);
        let fails = probe_blocker.is_some() || !self.floor_below(id, target);
        if traced {
            let floor = probe_blocker
                .is_none()
                .then(|| self.floor_found(id, target))
                .flatten();
            let e = Event::Sidestep {
                blocker,
                probe: Some(target),
                probe_blocker,
                floor,
                ok: !fails,
            };
            self.note(id, e);
        }
        if fails {
            return false;
        }
        self.move_walker(id, target);
        self.reaim_approx(id);
        true
    }

    /// The re-aim after a sidestep: with e the offset from the walker's new position to
    /// the current leg's end and q = |e|² (single), the leg direction is e · ρ(q) and the remaining length ρ(q) · q,
    /// both singles; the facing stays. The direction is then not of unit length until the next leg starts.
    fn reaim_approx(&mut self, id: ThingId) {
        let pos = self.things[id].pos;
        let Some(w) = self.state[id].walk.as_mut() else {
            return;
        };
        let e = sub(w.end(), pos);
        let q = single(dot(e, e));
        if q <= 0.0 {
            w.remaining = 0.0;
            return;
        }
        let r = approx_rsqrt(q);
        w.dir = single3(scale(e, r));
        w.remaining = single(r * q);
    }

    fn detour(&mut self, id: ThingId, d: Vec3) -> bool {
        let traced = self.traced(id);
        let mark = self.trace_mark();
        let mut candidates: Vec<Candidate> = Vec::new();
        let w = self.state[id].walk.as_ref().expect("walk");
        let (speed, dest, given) = (w.speed, w.dest(), w.given_goal);
        let goal_now = self.state[id].stored_goal;
        for _ in 0..DETOUR_DRAWS {
            let r = vtm_platform::draws::tagged(vtm_platform::draws::fam::MOVE_DETOUR, || {
                self.rand.next_value()
            });
            let k = ((10 * r as u64) / 32767).min(9) as usize;
            let (rot, distance) = DETOURS[k];
            let rd = rotate_z_game(d, rot);
            let t = &self.things[id];
            let cand = add(t.pos, scale(rd, distance));
            let mut c = Candidate {
                r,
                k,
                point: cand,
                floor: None,
                probe: None,
                probe_blocker: None,
                point_blocker: None,
                path: None,
                no_goal: false,
                fail: None,
            };
            let mut refuse = |c: Candidate, why: CandidateFail| {
                if traced {
                    candidates.push(Candidate {
                        fail: Some(why),
                        ..c
                    });
                }
            };
            let Ok(cand_poly) = self.nav.destination_polygon(t.standing, t.sector, cand) else {
                refuse(c, CandidateFail::Floor);
                continue;
            };
            c.floor = Some(cand_poly);
            let probe = add(t.pos, rd);
            c.probe = Some(probe);
            c.probe_blocker = self.blocker(id, probe, d);
            if c.probe_blocker.is_some() {
                refuse(c, CandidateFail::Probe);
                continue;
            }
            c.point_blocker = self.blocker(id, cand, d);
            if c.point_blocker.is_some() {
                refuse(c, CandidateFail::Point);
                continue;
            }
            let dest_poly = match given {
                Some(g) => g,
                None => match self
                    .nav
                    .destination_polygon(Some(cand_poly), t.sector, dest)
                {
                    Ok(g) => g,
                    Err(_) => {
                        c.no_goal = true;
                        c.path = Some(PathOutcome::Fail);
                        refuse(c, CandidateFail::Path);
                        continue;
                    }
                },
            };
            let asker = Asker {
                is_actor: t.ttype == ThingType::Actor,
                radius: t.path_radius(),
            };
            let result = path::search(&self.nav, cand, Some(cand_poly), dest, dest_poly, asker);
            if traced {
                c.path = Some(outcome_of(&result));
            }
            if matches!(result, PathResult::Failed(_)) {
                refuse(c, CandidateFail::Path);
                continue;
            }
            let (planned, goal_taken, path_note) = self.plan(id, cand, speed, None, traced);
            // `neutral dump` rev 31 §6.9: every candidate that reaches the walk test writes the events of
            // that walk start (its `order` `by` `detour`, its `path`; its `leg` when one is tried), placed after the
            // `detour` event in candidate order; the detour walk's goal polygon is the candidate's floor.
            let cand_goal = goal_taken.or(Some(cand_poly));
            if traced {
                let t = &self.things[id];
                let e = Event::Order {
                    by: OrderBy::Detour,
                    from: t.pos,
                    stand: t.standing,
                    to: cand,
                    goal: cand_goal,
                    speed,
                    ok: matches!(planned, Ok(Some(_))),
                };
                self.note(id, e);
                if let Some(e) = path_note {
                    self.note(id, e);
                }
            }
            let Ok(Some(mut walk)) = planned else {
                refuse(c, CandidateFail::Walk);
                continue;
            };
            walk.detour = Some(Detour {
                dest,
                goal: given,
                trace_goal: goal_now,
            });
            if traced {
                candidates.push(c);
            }
            self.state[id].stored_goal = cand_goal;
            self.begin(id, walk, LegBy::Order);
            // `movement` §4.3 rev 12: the detour walk starts as a walk (walk or run clip, `animation` §9.3), also
            // straight from a pause (O `m4/move_tie_b` t 169).
            self.events.push(MoveEvent::Idle { thing: id });
            if traced {
                let e = Event::Detour {
                    candidates,
                    found: true,
                    stored: Some((dest, goal_now)),
                };
                self.note_at(mark, id, e);
            }
            return true;
        }
        if traced {
            let e = Event::Detour {
                candidates,
                found: false,
                stored: None,
            };
            self.note_at(mark, id, e);
        }
        false
    }

    fn step_tracker(&mut self, id: ThingId, dt: f64) {
        let Some(m) = self.state[id].track.as_mut() else {
            return;
        };
        m.f = (m.f + dt * m.rate).min(1.0);
        let m = *m;
        let t = &mut self.things[id];
        if m.f >= 1.0 {
            let fr = t.track[m.frame];
            t.pos = fr.pos;
            t.angles = fr.angles;
            self.state[id].track = None;
            self.state[id].cur_frame = m.frame as i32;
            self.events.push(MoveEvent::Arrived {
                thing: id,
                frame: m.frame as i32,
            });
            self.events.push(MoveEvent::TrackStop { thing: id });
        } else {
            t.pos = add(m.start_pos, scale(m.delta_pos, m.f));
            t.angles = add(m.start_angles, scale(m.delta_angles, m.f));
        }
        self.update_sector(id);
    }

    /// One step of a relative rotation: at progress f = elapsed / duration (capped at 1)
    /// the pose is the start pose turned by f·amounts about the world axes around the pivot. The sector is not
    /// updated during the rotation (D); at the end the arrived event carries the pivot frame's number.
    fn step_pivot(&mut self, id: ThingId, dt: f64) {
        let Some(m) = self.state[id].pivot.as_mut() else {
            return;
        };
        m.elapsed += dt;
        let f = (m.elapsed / m.duration).min(1.0);
        let m = *m;
        let turn = scale(m.amounts, f);
        let r = crate::world::orient::matrix_of_euler(turn.map(|v| v as f32));
        let d = sub(m.start_pos, m.pivot);
        // The rows are the turned axes: a world offset d becomes Σ d_k · row_k.
        let rd: Vec3 = std::array::from_fn(|c| (0..3).map(|k| d[k] * f64::from(r[k][c])).sum());
        let t = &mut self.things[id];
        t.pos = add(m.pivot, rd);
        t.angles = add(m.start_angles, turn);
        if f >= 1.0 {
            self.state[id].pivot = None;
            self.state[id].cur_frame = m.frame as i32;
            self.update_sector(id);
            self.events.push(MoveEvent::Arrived {
                thing: id,
                frame: m.frame as i32,
            });
            self.events.push(MoveEvent::TrackStop { thing: id });
        }
    }

    /// Movement §8 physics step (D throughout, open point 7).
    fn step_physics(&mut self, id: ThingId, dt: f64) {
        let Some(mut step) = self.physics_step(id, dt) else {
            return;
        };
        let t = &self.things[id];
        if let Some((frac, n, at)) = self.nav.segment_contact(t.pos, step.to, t.sector)
            && let Some(hard) = self.physics_reaction(id, &mut step, frac, n)
        {
            if hard {
                self.events.push(MoveEvent::Bounce {
                    thing: id,
                    at: Some(at),
                });
            }
            return;
        }
        self.physics_advance(id, &step);
    }

    /// The first part of a physics step (movement §8): the velocity after this frame's gravity change, the turn and
    /// the end of the segment; `None` for a frozen thing or one that is not a physics thing.
    pub fn physics_step(&self, id: ThingId, dt: f64) -> Option<PhysicsStep> {
        let t = self.things.get(id)?;
        if t.move_kind != MoveKind::Physics || t.physics.frozen {
            return None;
        }
        let ph = t.physics;
        let mut v = ph.velocity;
        let dg = if ph.gravity_applies {
            ph.gravity * dt
        } else {
            0.0
        };
        v[2] -= dg;
        Some(PhysicsStep {
            velocity: v,
            gravity_change: dg,
            angles: add(t.angles, scale(ph.rot_velocity, dt)),
            to: add(t.pos, scale(v, dt)),
        })
    }

    /// The default reaction of a physics thing to a surface hit at fraction `frac` of its step with normal `n`
    /// (movement §8): the part of the gravity change after the hit is taken back; when v·n ≤ 1 the velocity is
    /// reflected and damped, the thing may freeze and stays where it was in this frame. `Some(hard)` (v·n < −10:
    /// the bounce foley) when it reacted, `None` when the step goes on (with the taken-back velocity in `step`).
    pub fn physics_reaction(
        &mut self,
        id: ThingId,
        step: &mut PhysicsStep,
        frac: f64,
        n: Vec3,
    ) -> Option<bool> {
        let mut v = step.velocity;
        v[2] += (1.0 - frac) * step.gravity_change;
        let vn = dot(v, n);
        if vn > 1.0 {
            step.velocity = v;
            return None;
        }
        let e = self.things[id].physics.restitution;
        v = add(v, scale(n, -(e + 1.0) * vn.min(-1.0) + 0.1));
        v = scale(v, 0.8);
        let t = &mut self.things[id];
        t.angles = step.angles;
        t.physics.velocity = v;
        t.physics.frozen = v[0] < 1.0 && v[1] < 1.0 && v[2] < 10.0;
        Some(vn < -10.0)
    }

    /// The end of a physics step without a reaction (movement §8): the thing takes the new velocity and turn and
    /// moves to the end of its segment (standing polygon and sector updated).
    pub fn physics_advance(&mut self, id: ThingId, step: &PhysicsStep) {
        let t = &mut self.things[id];
        t.angles = step.angles;
        t.physics.velocity = step.velocity;
        t.physics.frozen = false;
        if step.to != t.pos {
            let standing = self
                .nav
                .standing_polygon(t.standing, step.to, t.sector, t.ray_shape());
            let t = &mut self.things[id];
            t.pos = step.to;
            t.standing = standing;
            self.update_sector(id);
        }
    }
}

/// The walker trace record's outcome of a path search.
fn outcome_of(r: &PathResult) -> PathOutcome {
    match r {
        PathResult::SameRegion => PathOutcome::Single,
        PathResult::Waypoints(w) => PathOutcome::Waypoints(w.clone()),
        PathResult::Failed(_) => PathOutcome::Fail,
    }
}

/// The walker trace record's `leg` event of walk `w`'s current leg as just set from `from` (`neutral dump` rev 31
/// §6.9 Q2054): not started (`ok` false) when its end lies less than 0.1 (3-D) from `from` (also at a pause's end, where
/// the stored remaining length may differ from that distance).
fn leg_note(w: &Walk, from: Vec3, by: LegBy) -> Event {
    let ok = dist(from, w.end()) >= ARRIVE;
    Event::Leg {
        by,
        from,
        to: w.end(),
        speed: w.speed,
        ok,
        dir: ok.then_some(w.dir),
        remaining: ok.then_some(w.remaining),
    }
}

#[test]
fn discarded_gate_stops_blocking_both_movement_modes() {
    let mut sim = MoveSim::new(NavLevel {
        sectors: vec![path::level::Sector {
            hull: vec![],
            portals: vec![],
            polygons: vec![],
            walkable: vec![],
        }],
        regions: vec![],
    });
    let gate_pos = [64., 0., 0.];
    let gate = sim.add(MoveThing {
        pos: gate_pos,
        sector: Some(0),
        shape: ShapeKind::Box,
        bbox: Some(([-4., -96., 0.], [4., 96., 160.])),
        ..MoveThing::default()
    });
    let walker = sim.add(MoveThing {
        ttype: ThingType::Player,
        sector: Some(0),
        shape: ShapeKind::Cylinder,
        radius: 32.,
        height: 128.,
        ..MoveThing::default()
    });

    let forward = [1., 0., 0.];
    assert_eq!(sim.blocker(walker, gate_pos, forward), Some(gate));
    assert!(sim.obstacle(walker, gate_pos));

    sim.discard(gate);
    assert_eq!(sim.blocker(walker, gate_pos, forward), None);
    assert!(!sim.obstacle(walker, gate_pos));
    assert!(sim.sector_lists().recent_first(0).eq([walker]));
}
