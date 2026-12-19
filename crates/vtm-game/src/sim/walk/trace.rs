//! The movement side of the walker trace record: while a trace is asked
//! for ([`MoveSim::trace`](super::MoveSim)), the walk code notes one [`Event`] per application of each movement rule
//! to a listed walker, in the order the rules apply, and [`WalkView`] reads a walker's walk state. A diagnostic view
//! only: nothing here is read by a rule of the walk, and with no trace asked for no event is built.
//!
//! Every note of the record (these walk events, the animation's clip requests of [`crate::anim::trace`] and the
//! foley events the engine notes) takes a number of [`next_seq`], so that the notes of the three sources can be put
//! back into the order they were made in.

use std::cell::Cell;

use super::super::path::PolyRef;
use super::stub::{ThingId, Vec3};

/// The response to a blocked test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    /// No blocker: the step is made.
    Moved,
    /// Row 1.
    LegDone,
    /// Row 2.
    Sidestep,
    /// Row 3.
    PauseActor,
    /// Row 4.
    GiveUp,
    /// Row 5.
    Detour,
    /// Row 6.
    Pause,
}

impl Response {
    pub fn word(self) -> &'static str {
        match self {
            Response::Moved => "moved",
            Response::LegDone => "leg_done",
            Response::Sidestep => "sidestep",
            Response::PauseActor => "pause_actor",
            Response::GiveUp => "give_up",
            Response::Detour => "detour",
            Response::Pause => "pause",
        }
    }
}

/// Why a found thing is passed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passed {
    Dead,
    NoBlock,
    Behind,
}

impl Passed {
    pub fn word(self) -> &'static str {
        match self {
            Passed::Dead => "dead",
            Passed::NoBlock => "noblock",
            Passed::Behind => "behind",
        }
    }
}

/// One thing a blocked test found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub thing: ThingId,
    /// Its ordering distance.
    pub dist: f64,
    /// (its position − the walker's position) · the leg direction.
    pub ahead: f64,
    pub passed: Option<Passed>,
}

/// Who asked for a walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderBy {
    Other,
    Detour,
    Stored,
}

impl OrderBy {
    pub fn word(self) -> &'static str {
        match self {
            OrderBy::Other => "other",
            OrderBy::Detour => "detour",
            OrderBy::Stored => "stored",
        }
    }
}

/// Why a leg starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegBy {
    Order,
    Next,
    Resume,
    Other,
}

impl LegBy {
    pub fn word(self) -> &'static str {
        match self {
            LegBy::Order => "order",
            LegBy::Next => "next",
            LegBy::Resume => "resume",
            LegBy::Other => "other",
        }
    }
}

/// Why a walk stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopBy {
    End,
    Other,
}

impl StopBy {
    pub fn word(self) -> &'static str {
        match self {
            StopBy::End => "end",
            StopBy::Other => "other",
        }
    }
}

/// The result of a path search.
#[derive(Clone, Debug, PartialEq)]
pub enum PathOutcome {
    Fail,
    Single,
    Waypoints(Vec<Vec3>),
}

impl PathOutcome {
    pub fn word(&self) -> &'static str {
        match self {
            PathOutcome::Fail => "fail",
            PathOutcome::Single => "single",
            PathOutcome::Waypoints(_) => "waypoints",
        }
    }

    pub fn points(&self) -> &[Vec3] {
        match self {
            PathOutcome::Waypoints(p) => p,
            _ => &[],
        }
    }
}

/// The first test that refused a detour candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateFail {
    Floor,
    Probe,
    Point,
    Path,
    Walk,
}

impl CandidateFail {
    pub fn word(self) -> &'static str {
        match self {
            CandidateFail::Floor => "floor",
            CandidateFail::Probe => "probe",
            CandidateFail::Point => "point",
            CandidateFail::Path => "path",
            CandidateFail::Walk => "walk",
        }
    }
}

/// One detour candidate drawn. A test that was not made is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub r: u32,
    pub k: usize,
    pub point: Vec3,
    pub floor: Option<PolyRef>,
    pub probe: Option<Vec3>,
    pub probe_blocker: Option<ThingId>,
    pub point_blocker: Option<ThingId>,
    pub path: Option<PathOutcome>,
    /// The engine found no goal polygon for the walk's destination from the candidate (no path search was made; the
    /// candidate is refused as by the path search).
    pub no_goal: bool,
    pub fail: Option<CandidateFail>,
}

/// One application of a movement rule to a traced walker.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Step {
        from: Vec3,
        to: Vec3,
        len: f64,
        found: Vec<Found>,
        blocker: Option<ThingId>,
        response: Response,
    },
    Sidestep {
        blocker: ThingId,
        probe: Option<Vec3>,
        probe_blocker: Option<ThingId>,
        floor: Option<PolyRef>,
        ok: bool,
    },
    Pause {
        ms: u64,
        /// In the movement clock ([`super::MoveSim::now_ms`]).
        until: u64,
    },
    Detour {
        candidates: Vec<Candidate>,
        found: bool,
        stored: Option<(Vec3, Option<PolyRef>)>,
    },
    Order {
        by: OrderBy,
        from: Vec3,
        stand: Option<PolyRef>,
        to: Vec3,
        goal: Option<PolyRef>,
        speed: f64,
        ok: bool,
    },
    Path {
        from: Vec3,
        start: Option<PolyRef>,
        to: Vec3,
        goal: Option<PolyRef>,
        result: PathOutcome,
    },
    Leg {
        by: LegBy,
        from: Vec3,
        to: Vec3,
        speed: f64,
        ok: bool,
        dir: Option<Vec3>,
        remaining: Option<f64>,
    },
    Stop {
        by: StopBy,
    },
}

thread_local! {
    static SEQ: Cell<u64> = const { Cell::new(0) };
}

/// The next number of the record's notes (rising on this thread; see the module documentation).
pub fn next_seq() -> u64 {
    SEQ.with(|s| {
        let n = s.get() + 1;
        s.set(n);
        n
    })
}

/// The trace asked of the movement: the walkers traced and the events noted since the last take.
#[derive(Clone, Debug, Default)]
pub struct WalkTrace {
    pub walkers: Vec<ThingId>,
    pub events: Vec<(ThingId, Event)>,
    /// The note number ([`next_seq`]) of each entry of `events`, at the same index. An event placed before events
    /// noted earlier (the `detour` line before the walk to its accepted candidate) keeps the number it was made with.
    pub seqs: Vec<u64>,
    /// The step of the last frame begun (ms), `None` before the first.
    pub dt_ms: Option<u64>,
}

impl WalkTrace {
    pub fn new(walkers: Vec<ThingId>) -> WalkTrace {
        WalkTrace {
            walkers,
            ..WalkTrace::default()
        }
    }
}

/// A walker's walk state.
#[derive(Clone, Debug, PartialEq)]
pub struct WalkView {
    pub pos: Vec3,
    pub stand: Option<PolyRef>,
    pub walking: bool,
    /// The paused-until time in the movement clock, while a pause runs.
    pub until: Option<u64>,
    pub actor_mark: bool,
    /// The stored destination while on a detour.
    pub stored: Option<(Vec3, Option<PolyRef>)>,
    pub speed: Option<f64>,
    /// The current leg: its end, direction and remaining length.
    pub leg: Option<(Vec3, Vec3, f64)>,
    /// While the leg goes to a waypoint: the waypoints and the index of the one it goes to.
    pub path: Option<(Vec<Vec3>, usize)>,
    /// The destination and its goal polygon.
    pub dest: Option<(Vec3, Option<PolyRef>)>,
}
