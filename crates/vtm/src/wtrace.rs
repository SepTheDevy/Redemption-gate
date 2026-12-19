//! The walker trace record: frame by frame over a window of ticks, the
//! walk state of chosen walkers when their walk work of the frame began and at the end of the span (with the two
//! layers of their animation player), the events of their walks in the order the rules applied (blocked tests with
//! every thing found, responses, sidesteps, pauses, detour searches with their candidates, orders, path searches,
//! legs, stops; rev 31 the clips asked of their layers and their foley events) and the things they met. A debug
//! output only, like the attributed draw record of §6.7 and the particle trace of §6.8: nothing of it reaches the run
//! directory or changes what the engine does.
//!
//! The record is written only after [`start`]; until then every call is a no-op apart from a flag test. The driver
//! opens the span of each tick ([`begin_tick`]), which hands the movement the walkers to note
//! ([`vtm_game::sim::walk::MoveSim::trace`]) and the animation their players ([`vtm_game::anim::trace::watch`]); a
//! thing's update reports the start of its walk work ([`walk_work`]); the player update hands the tags that fire
//! ([`note_tag`]) and the foley code its events ([`foley_open`], [`raise_tag`], [`raise_walk`]); the state at the end
//! of a span and the events noted in it are read from the live state handed in by [`attach`] when the next span opens
//! (or at [`end_span`] / [`finish`]). The notes of the three sources are put in the order they were made by their
//! numbers ([`vtm_game::sim::walk::trace::next_seq`]). The standard-motion choices of `animation` §9.3 that the
//! engine does not make at a leg start (they could only keep the walk clip, §4.1) are written as the `clip` events
//! they would be, marked `x_elided` ([`walk_done`]).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::rc::{Rc, Weak};

use serde_json::{Map, Value, json};
use vtm_game::anim::player::{Layer, LayerId, Player};
use vtm_game::anim::trace::ClipNote;
use vtm_game::sim::path::{NavLevel, PolyRef};
use vtm_game::sim::walk::stub::{MoveThing, ShapeKind};
use vtm_game::sim::walk::trace::{
    Candidate, Event, Found, LegBy, OrderBy, PathOutcome, WalkTrace, WalkView,
};
use vtm_trace::dump::{ThingKey, norm_angle};
use vtm_trace::json::{NumStyle, canonical, round_dec};

/// The decimals of the record's reals (§6.9 "Values": positions, points, directions, lengths, distances, `ahead`,
/// `speed` and `dt`).
const D: usize = 6;

/// A trace request: the window t0 … t1 (both included), the walker keys and the thing keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub t0: u64,
    pub t1: u64,
    pub walkers: Vec<String>,
    pub things: Vec<String>,
}

impl Request {
    /// Parses `T0:T1:WALKERS[:THINGS]`: WALKERS and THINGS are comma-separated lists of thing keys (either may be
    /// empty). A key holds one colon (`scene:mon1_8_2#69`, `player:wilhem`), so after a complete key a colon starts
    /// the THINGS list. The lists come back sorted in the key order of §5.3 without duplicates.
    pub fn parse(s: &str) -> Result<Request, String> {
        let mut parts = s.splitn(3, ':');
        let num = |p: Option<&str>, what: &str| -> Result<u64, String> {
            p.map(str::trim)
                .filter(|p| !p.is_empty())
                .ok_or_else(|| format!("walker trace request {s:?}: no {what}"))?
                .parse()
                .map_err(|_| format!("walker trace request {s:?}: bad {what}"))
        };
        let t0 = num(parts.next(), "t0")?;
        let t1 = num(parts.next(), "t1")?;
        if t1 < t0 {
            return Err(format!("walker trace request {s:?}: t1 before t0"));
        }
        let rest = parts.next().unwrap_or("");
        let mut lists: [Vec<String>; 2] = [Vec::new(), Vec::new()];
        let mut list = 0;
        let mut cur = String::new();
        let mut colons = 0;
        let bad = |why: &str| format!("walker trace request {s:?}: {why}");
        let mut end_key = |cur: &mut String, colons: &mut i32, list: usize| -> Result<(), String> {
            let k = cur.trim().to_string();
            if !k.is_empty() {
                if *colons != 1 || k.starts_with(':') || k.ends_with(':') {
                    return Err(bad(&format!("bad key {k:?}")));
                }
                lists[list].push(k);
            }
            cur.clear();
            *colons = 0;
            Ok(())
        };
        for ch in rest.chars() {
            match ch {
                ',' => end_key(&mut cur, &mut colons, list)?,
                ':' if colons == 1 || cur.trim().is_empty() => {
                    // A colon after a complete key (or at the start of an empty walker list) starts THINGS.
                    if list == 1 {
                        return Err(bad("more than two lists"));
                    }
                    end_key(&mut cur, &mut colons, list)?;
                    list = 1;
                }
                ':' => {
                    colons += 1;
                    cur.push(ch);
                }
                c => cur.push(c),
            }
        }
        end_key(&mut cur, &mut colons, list)?;
        let [mut walkers, mut things] = lists;
        for l in [&mut walkers, &mut things] {
            l.sort_by_key(|k| ThingKey(k.clone()));
            l.dedup();
        }
        Ok(Request {
            t0,
            t1,
            walkers,
            things,
        })
    }

    fn contains(&self, t: u64) -> bool {
        (self.t0..=self.t1).contains(&t)
    }
}

struct Tracer {
    out: BufWriter<File>,
    req: Request,
    /// The tick whose span is open.
    tick: Option<u64>,
    /// The state of each traced walker when its walk work of the span's frame began, by thing index.
    starts: HashMap<usize, Value>,
    live: Option<Weak<crate::live::Live>>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    /// A span of the window is open.
    static IN: Cell<bool> = const { Cell::new(false) };
    static TR: RefCell<Option<Tracer>> = const { RefCell::new(None) };
    /// The footstep and event tags of the player updates of the open span not yet played: (guid, type, the layer
    /// whose tag fired with its clip and frame after the step), in the order they fired.
    static TAGS: RefCell<VecDeque<(i32, i32, TagAt)>> = const { RefCell::new(VecDeque::new()) };
    /// What raises the foley events being played now.
    static RAISE: RefCell<Option<(&'static str, Option<TagAt>)>> = const { RefCell::new(None) };
    /// The foley events of traced walkers noted in the open span: (note number, thing index, line value).
    static FOLEY: RefCell<Vec<(u64, usize, Value)>> = const { RefCell::new(Vec::new()) };
    /// The traced walker whose walk work runs and the number of walk events noted before it ([`walk_work`]).
    static STEP: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    /// The base-layer clip requests of the standard motion that the engine leaves out, noted in the open span
    /// ([`walk_done`]): (the note number of the leg they belong to, thing index, line value).
    static ELIDED: RefCell<Vec<(u64, usize, Value)>> = const { RefCell::new(Vec::new()) };
}

/// Whether a trace is being written.
pub fn active() -> bool {
    ON.with(Cell::get)
}

/// Whether a span of the window is open.
fn in_window() -> bool {
    active() && IN.with(Cell::get)
}

/// Starts writing the trace of `req` to `path` (the header line).
pub fn start(path: &Path, req: Request, scenario: &str) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "{}", line(&header(&req, scenario)))?;
    TR.with(|r| {
        *r.borrow_mut() = Some(Tracer {
            out,
            req,
            tick: None,
            starts: HashMap::new(),
            live: None,
        })
    });
    ON.with(|o| o.set(true));
    Ok(())
}

/// The live state the walkers are read from.
pub fn attach(live: &Rc<crate::live::Live>) {
    if !active() {
        return;
    }
    TR.with(|r| {
        if let Some(tr) = r.borrow_mut().as_mut() {
            tr.live = Some(Rc::downgrade(live));
        }
    });
}

/// Opens the span of tick `t` (the start of its tick point); the open span of an earlier tick is written first. The
/// movement is told the walkers to note while `t` is in the window.
pub fn begin_tick(t: u64) {
    if !active() {
        return;
    }
    TR.with(|r| {
        if let Some(tr) = r.borrow_mut().as_mut() {
            if tr.tick == Some(t) {
                return;
            }
            tr.write_span();
            tr.tick = Some(t);
            tr.starts.clear();
            let on = tr.req.contains(t);
            IN.with(|i| i.set(on));
            clear_notes();
            if let Some(live) = tr.live.as_ref().and_then(Weak::upgrade)
                && let Ok(mut st) = live.st.try_borrow_mut()
                && let Some(run) = st.running.as_mut()
            {
                run.sim.trace = on.then(|| WalkTrace::new(walker_ids(run, &tr.req)));
                watch_players(run);
            }
        }
    });
}

/// Ends the open span (its lines are written); no span is open after it.
pub fn end_span() {
    if !active() {
        return;
    }
    TR.with(|r| {
        if let Some(tr) = r.borrow_mut().as_mut() {
            tr.write_span();
            tr.tick = None;
        }
    });
    IN.with(|i| i.set(false));
    clear_notes();
}

/// Drops the notes of the clip requests, tags and foley events not written (outside the window none are made).
fn clear_notes() {
    vtm_game::anim::trace::watch([]);
    let _ = vtm_game::anim::trace::take();
    TAGS.with(|t| t.borrow_mut().clear());
    FOLEY.with(|f| f.borrow_mut().clear());
    ELIDED.with(|e| e.borrow_mut().clear());
    STEP.with(|s| s.set(None));
}

/// Hands the animation the players of the traced walkers (by their place, which a growing thing list moves: handed
/// again at each thing's walk work and player update).
fn watch_players(run: &crate::game::Running) {
    let ids = run
        .sim
        .trace
        .as_ref()
        .map(|w| w.walkers.clone())
        .unwrap_or_default();
    vtm_game::anim::trace::watch(ids.into_iter().filter_map(|ti| {
        run.anims
            .get(ti)
            .and_then(Option::as_ref)
            .map(|a| (&a.player, ti))
    }));
}

/// The players of the traced walkers are handed again (see [`watch_players`]); called before a thing's player update.
pub fn refresh(run: &crate::game::Running) {
    if in_window() && run.sim.trace.is_some() {
        watch_players(run);
    }
}

/// Ends the trace: the open span is written and the file closed.
pub fn finish() -> io::Result<()> {
    end_span();
    ON.with(|o| o.set(false));
    let tr = TR.with(|r| r.borrow_mut().take());
    if let Some(mut tr) = tr {
        tr.out.flush()?;
    }
    Ok(())
}

/// Thing `ti` begins its walk work of the frame (its movement step, `movement` §3.2): the state of a traced
/// walker that walks is taken as its `start`. A world built during the span (a location start) is told the walkers
/// here.
pub fn walk_work(run: &mut crate::game::Running, ti: usize) {
    if !active() {
        return;
    }
    TR.with(|r| {
        let mut r = r.borrow_mut();
        let Some(tr) = r.as_mut() else {
            return;
        };
        if !tr.tick.is_some_and(|t| tr.req.contains(t)) {
            return;
        }
        if run.sim.trace.is_none() {
            run.sim.trace = Some(WalkTrace::new(walker_ids(run, &tr.req)));
        }
        watch_players(run);
        let traced = run
            .sim
            .trace
            .as_ref()
            .is_some_and(|w| w.walkers.contains(&ti));
        let mark = run.sim.trace.as_ref().map_or(0, |w| w.events.len());
        STEP.with(|s| s.set(traced.then_some((ti, mark))));
        if traced
            && !tr.starts.contains_key(&ti)
            && run.sim.walk(ti).is_some()
            && let Some(v) = run.sim.walk_view(ti)
        {
            let s = state_value(
                &v,
                &thing_place(run, ti),
                &run.sim.nav,
                offset(run),
                anim_state(run, ti),
            );
            tr.starts.insert(ti, s);
        }
    });
}

/// Thing `ti`'s movement step is done (after [`walk_work`]). `animation` §9.3 chooses the standard motion
/// at every leg start and walk start; the engine makes no request where the choice can only keep the walk clip
/// running: at a waypoint leg (`leg` `by` `next`) and at the walk on to a detour's
/// stored destination (`order` `by` `stored`), where the movement asks no standard motion. For a traced walker each
/// such leg of the step gets the `clip` event the choice would be (§6.9: every clip request of a layer, kept or
/// started), from the motion `entry` gives for the leg's speed (its clip file and entry count) and the base layer as
/// it stands (the step does not touch the player), marked `x_elided` (no request made, nothing changed).
pub fn walk_done(
    run: &crate::game::Running,
    ti: usize,
    entry: impl Fn(&crate::game::Running, f64) -> Option<(Vec<u8>, usize)>,
) {
    if !active() {
        return;
    }
    let Some((at, mark)) = STEP.with(|s| s.take()) else {
        return;
    };
    if at != ti || !in_window() {
        return;
    }
    let Some(w) = run.sim.trace.as_ref() else {
        return;
    };
    let legs = elided_legs(&w.events, &w.seqs, mark, ti);
    if legs.is_empty() {
        return;
    }
    let base = run
        .anims
        .get(ti)
        .and_then(Option::as_ref)
        .and_then(|a| a.player.base.as_ref());
    for (seq, speed) in legs {
        if let Some((clip, n)) = entry(run, speed) {
            let v = elided_clip_value(base, &clip, n);
            ELIDED.with(|e| e.borrow_mut().push((seq, ti, v)));
        }
    }
}

/// The legs of walker `ti` among the walk events from index `from` whose start the engine gives no standard-motion
/// request ([`walk_done`]): each started leg `by` `next`, and the first started leg (after the waypoint legs it skips)
/// of an `order` `by` `stored` that started; (the leg's note number, its speed), in the order noted.
fn elided_legs(events: &[(usize, Event)], seqs: &[u64], from: usize, ti: usize) -> Vec<(u64, f64)> {
    let mut out = Vec::new();
    let mut stored = false;
    for (i, (id, e)) in events.iter().enumerate().skip(from) {
        if *id != ti {
            continue;
        }
        let seq = seqs.get(i).copied().unwrap_or(0);
        match e {
            Event::Order { by, ok, .. } => stored = *by == OrderBy::Stored && *ok,
            Event::Leg {
                by,
                ok: true,
                speed,
                ..
            } => {
                if *by == LegBy::Next || (*by == LegBy::Order && stored) {
                    out.push((seq, *speed));
                }
                stored = false;
            }
            Event::Path { .. } | Event::Leg { .. } => {}
            _ => stored = false,
        }
    }
    out
}

/// The `clip` event of a standard-motion choice the engine leaves out ([`walk_done`]): the base layer, the chosen
/// entry's clip file, `kept` when the base layer holds that file, the layer's frame and speed as they stand
/// (nothing changed); `x_elided` true, `x_entries` the entry count when the identity has several (a request would
/// draw the choice, §8.1; the first is named).
fn elided_clip_value(base: Option<&Layer>, clip: &[u8], entries: usize) -> Value {
    let name = clip_file_name(clip);
    let kept = base.is_some_and(|l| l.clip.dump_name() == name);
    let mut v = json!({
        "e": "clip",
        "layer": "base",
        "clip": name,
        "kept": kept,
        "ok": true,
        "frame": base.map_or(Value::Null, |l| real(f64::from(l.frame))),
        "speed": base.map_or(Value::Null, |l| real(f64::from(l.speed))),
        "x_elided": true,
    });
    if entries > 1 {
        v["x_entries"] = json!(entries);
    }
    v
}

/// A clip file name as the dump writes it (`Clip::dump_name`): the file-name part, ASCII lower case.
fn clip_file_name(name: &[u8]) -> String {
    let part = name
        .rsplit(|&b| b == b'\\' || b == b'/')
        .next()
        .unwrap_or(name);
    String::from_utf8_lossy(&part.to_ascii_lowercase()).into_owned()
}

/// The indices of the listed walkers in the running world.
fn walker_ids(run: &crate::game::Running, req: &Request) -> Vec<usize> {
    req.walkers
        .iter()
        .filter_map(|k| index_of_key(run, k))
        .collect()
}

/// The index of the existing thing keyed `key`.
fn index_of_key(run: &crate::game::Running, key: &str) -> Option<usize> {
    run.world
        .things
        .iter()
        .enumerate()
        .find(|(ti, th)| {
            !run.gone.get(*ti).copied().unwrap_or(true) && th.key.text_untracked() == key
        })
        .map(|(ti, _)| ti)
}

/// The game time minus the movement clock (the movement keeps its pause ends in a clock of its own that starts with
/// the world; both advance by the frame step).
fn offset(run: &crate::game::Running) -> i64 {
    run.scene.clock_ms as i64 - run.sim.now_ms as i64
}

impl Tracer {
    fn write_span(&mut self) {
        let Some(t) = self.tick.filter(|&t| self.req.contains(t)) else {
            return;
        };
        let live = self.live.as_ref().and_then(Weak::upgrade);
        let lines = match &live {
            Some(l) => match l.st.try_borrow_mut() {
                Ok(mut st) => {
                    let game_ms = st.game_ms.max(0) as u64;
                    match st.running.as_mut() {
                        Some(run) => span_lines(t, run, &self.req, &mut self.starts),
                        None => vec![frame_line(t, game_ms, 0.0)],
                    }
                }
                Err(_) => {
                    log::warn!("walker trace: the live state is busy at the end of tick {t}");
                    return;
                }
            },
            None => vec![frame_line(t, 0, 0.0)],
        };
        for v in lines {
            if let Err(e) = writeln!(self.out, "{}", line(&v)) {
                log::warn!("walker trace: {e}");
                return;
            }
        }
    }
}

/// One JSONL line: canonical JSON text.
fn line(v: &Value) -> String {
    canonical(v, NumStyle::Plain)
}

/// The header line.
fn header(req: &Request, scenario: &str) -> Value {
    json!({
        "k": "wtrace",
        "rev": 2,
        "scenario": scenario,
        "t0": req.t0,
        "t1": req.t1,
        "walkers": req.walkers,
        "things": req.things,
    })
}

/// The `frame` line.
fn frame_line(t: u64, big_t: u64, dt: f64) -> Value {
    json!({"k": "frame", "t": t, "T": big_t, "dt": real(dt)})
}

/// The lines of the span of tick `t`, read from the running world at its end; the events noted in the span are taken.
fn span_lines(
    t: u64,
    run: &mut crate::game::Running,
    req: &Request,
    starts: &mut HashMap<usize, Value>,
) -> Vec<Value> {
    let (events, seqs, dt_ms) = match run.sim.trace.as_mut() {
        Some(w) => (
            std::mem::take(&mut w.events),
            std::mem::take(&mut w.seqs),
            w.dt_ms.take(),
        ),
        None => (Vec::new(), Vec::new(), None),
    };
    let clips = vtm_game::anim::trace::take();
    let foleys = FOLEY.with(|f| std::mem::take(&mut *f.borrow_mut()));
    let elided = ELIDED.with(|e| std::mem::take(&mut *e.borrow_mut()));
    let big_t = run.scene.clock_ms;
    let off = offset(run);
    let dt = dt_ms.map_or(0.0, |ms| ms as f64 / 1000.0);
    let mut out = vec![frame_line(t, big_t, dt)];
    let key = |ti: usize| -> String {
        run.world.things.get(ti).map_or_else(
            || crate::ptrace::NO_KEY.to_string(),
            |th| th.key.text_untracked(),
        )
    };
    let mut named: BTreeSet<ThingKey> = BTreeSet::new();
    for k in &req.walkers {
        let Some(ti) = index_of_key(run, k) else {
            continue;
        };
        let mine: Vec<(u64, &Event)> = events
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| *id == ti)
            .map(|(i, (_, e))| (seqs.get(i).copied().unwrap_or(0), e))
            .collect();
        for (_, e) in &mine {
            for n in event_things(e) {
                named.insert(ThingKey(key(n)));
            }
        }
        let end = run.sim.walk_view(ti).map_or(Value::Null, |v| {
            state_value(
                &v,
                &thing_place(run, ti),
                &run.sim.nav,
                off,
                anim_state(run, ti),
            )
        });
        let walk: Vec<(u64, Value)> = mine
            .iter()
            .map(|(s, e)| (*s, event_value(e, &key, &run.sim.nav, off)))
            .collect();
        let others: Vec<(u64, Value)> = clips
            .iter()
            .filter(|(_, id, _)| *id == ti)
            .map(|(s, _, c)| (*s, clip_value(c)))
            .chain(
                foleys
                    .iter()
                    .filter(|(_, id, _)| *id == ti)
                    .map(|(s, _, v)| (*s, v.clone())),
            )
            .chain(
                elided
                    .iter()
                    .filter(|(_, id, _)| *id == ti)
                    .map(|(s, _, v)| (*s, v.clone())),
            )
            .collect();
        let ev = Value::Array(merge_by_seq(walk, others));
        out.push(json!({
            "k": "walker",
            "t": t,
            "walker": k,
            "start": starts.remove(&ti).unwrap_or(Value::Null),
            "end": end,
            "events": ev,
        }));
        named.insert(ThingKey(k.clone()));
    }
    for k in &req.things {
        if index_of_key(run, k).is_some() {
            named.insert(ThingKey(k.clone()));
        }
    }
    for k in named {
        let Some(ti) = index_of_key(run, &k.0) else {
            continue;
        };
        out.push(thing_line(t, run, ti, &k.0));
    }
    out
}

/// The events of a walker in the order they were made: the walk events in their own order (an event placed before
/// events noted earlier keeps its place), each other event (clip, foley; never made inside a walk rule) before the
/// first walk event with a higher note number.
fn merge_by_seq(walk: Vec<(u64, Value)>, others: Vec<(u64, Value)>) -> Vec<Value> {
    let mut others = others;
    others.sort_by_key(|(s, _)| *s);
    let mut others = others.into_iter().peekable();
    let mut out = Vec::new();
    for (s, v) in walk {
        while let Some((_, o)) = others.next_if(|(o, _)| *o < s) {
            out.push(o);
        }
        out.push(v);
    }
    out.extend(others.map(|(_, o)| o));
    out
}

/// The things an event names (a blocker, a thing a blocked test found).
fn event_things(e: &Event) -> Vec<usize> {
    match e {
        Event::Step { found, blocker, .. } => found
            .iter()
            .map(|f| f.thing)
            .chain(blocker.iter().copied())
            .collect(),
        Event::Sidestep {
            blocker,
            probe_blocker,
            ..
        } => std::iter::once(*blocker)
            .chain(probe_blocker.iter().copied())
            .collect(),
        Event::Detour { candidates, .. } => candidates
            .iter()
            .flat_map(|c| c.probe_blocker.into_iter().chain(c.point_blocker))
            .collect(),
        _ => Vec::new(),
    }
}

/// The thing-record part of a walker's state: position as the record, orientation, sector.
struct Place {
    ori: [f64; 3],
    sector: Option<u64>,
}

fn thing_place(run: &crate::game::Running, ti: usize) -> Place {
    let th = &run.world.things[ti];
    Place {
        ori: th.reported_orientation(),
        sector: th.sector.map(|s| s as u64),
    }
}

/// A real rounded to 1/10^6; a non-finite value as `null`.
fn real(x: f64) -> Value {
    serde_json::Number::from_f64(round_dec(x, D)).map_or(Value::Null, Value::Number)
}

fn v3(v: [f64; 3]) -> Value {
    Value::Array(v.iter().map(|&x| real(x)).collect())
}

fn v3s(v: &[[f64; 3]]) -> Value {
    Value::Array(v.iter().map(|&p| v3(p)).collect())
}

/// An orientation as §3: `{pitch, roll, yaw}` in degrees, rounded to 1/1000 in [0, 360).
fn ori([pitch, roll, yaw]: [f64; 3]) -> Value {
    json!({"pitch": norm_angle(pitch), "roll": norm_angle(roll), "yaw": norm_angle(yaw)})
}

/// A polygon reference: sector, surface index, path node (`null` for −1); `null` for none.
fn poly(nav: &NavLevel, p: Option<PolyRef>) -> Value {
    match p {
        None => Value::Null,
        Some(p) => json!({
            "sector": p.sector,
            "surface": p.surface,
            "region": nav.polygon(p).and_then(|q| q.region),
        }),
    }
}

/// A point with its goal polygon, `{pos, goal}`.
fn dest(nav: &NavLevel, d: Option<([f64; 3], Option<PolyRef>)>) -> Value {
    d.map_or(
        Value::Null,
        |(p, g)| json!({"pos": v3(p), "goal": poly(nav, g)}),
    )
}

/// A movement-clock time as game time.
fn game_time(ms: u64, off: i64) -> Value {
    json!((ms as i64 + off).max(0))
}

/// The layer name of §6.9 (`base`, `action`).
fn layer_word(l: LayerId) -> &'static str {
    match l {
        LayerId::Base => "base",
        LayerId::Action => "action",
    }
}

/// A layer of a state's `anim`: clip, frame, speed (frames per second), the finished mark.
fn layer_value(l: Option<&Layer>) -> Value {
    l.map_or(Value::Null, |l| {
        json!({
            "clip": l.clip.dump_name(),
            "frame": real(f64::from(l.frame)),
            "speed": real(f64::from(l.speed)),
            "held": l.finished,
        })
    })
}

/// The two layers of a player.
fn player_value(p: &Player) -> Value {
    json!({"base": layer_value(p.base.as_ref()), "action": layer_value(p.action.as_ref())})
}

/// A state's `anim` (rev 31): the two layers of thing `ti`'s animation player, `null` for a thing without an animated
/// model.
fn anim_state(run: &crate::game::Running, ti: usize) -> Value {
    run.anims
        .get(ti)
        .and_then(Option::as_ref)
        .map_or(Value::Null, |a| player_value(&a.player))
}

/// A `clip` event (rev 31).
fn clip_value(c: &ClipNote) -> Value {
    json!({
        "e": "clip",
        "layer": layer_word(c.layer),
        "clip": c.clip,
        "kept": c.kept,
        "ok": c.ok,
        "frame": c.frame.map_or(Value::Null, |f| real(f64::from(f))),
        "speed": c.speed.map_or(Value::Null, |f| real(f64::from(f))),
    })
}

/// A walker state.
fn state_value(v: &WalkView, place: &Place, nav: &NavLevel, off: i64, anim: Value) -> Value {
    json!({
        "pos": v3(v.pos),
        "ori": ori(place.ori),
        "sector": place.sector,
        "stand": poly(nav, v.stand),
        "walking": v.walking,
        "paused": v.until.is_some(),
        "until": v.until.map_or(Value::Null, |u| game_time(u, off)),
        "actor_mark": v.actor_mark,
        "detour": v.stored.is_some(),
        "stored": dest(nav, v.stored),
        "speed": v.speed.map_or(Value::Null, real),
        "leg": v.leg.map_or(Value::Null, |(to, dir, remaining)| {
            json!({"to": v3(to), "dir": v3(dir), "remaining": real(remaining)})
        }),
        "path": v.path.as_ref().map_or(Value::Null, |(points, next)| {
            json!({"points": v3s(points), "next": next})
        }),
        "dest": dest(nav, v.dest),
        "anim": anim,
    })
}

fn key_or_null(key: &impl Fn(usize) -> String, id: Option<usize>) -> Value {
    id.map_or(Value::Null, |i| json!(key(i)))
}

fn found_value(f: &Found, key: &impl Fn(usize) -> String) -> Value {
    json!({
        "thing": key(f.thing),
        "dist": real(f.dist),
        "ahead": real(f.ahead),
        "passed": f.passed.map(|p| p.word()),
    })
}

fn path_value(p: &PathOutcome) -> Value {
    json!({"result": p.word(), "points": v3s(p.points())})
}

fn candidate_value(c: &Candidate, key: &impl Fn(usize) -> String, nav: &NavLevel) -> Value {
    let mut v = json!({
        "r": c.r,
        "k": c.k,
        "point": v3(c.point),
        "floor": poly(nav, c.floor),
        "probe": c.probe.map_or(Value::Null, v3),
        "probe_blocker": key_or_null(key, c.probe_blocker),
        "point_blocker": key_or_null(key, c.point_blocker),
        "path": c.path.as_ref().map_or(Value::Null, path_value),
        "fail": c.fail.map(|f| f.word()),
    });
    if c.no_goal {
        v["x_no_goal"] = json!(true);
    }
    v
}

/// An event.
fn event_value(e: &Event, key: &impl Fn(usize) -> String, nav: &NavLevel, off: i64) -> Value {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    match e {
        Event::Step {
            from,
            to,
            len,
            found,
            blocker,
            response,
        } => {
            put("e", json!("step"));
            put("from", v3(*from));
            put("to", v3(*to));
            put("len", real(*len));
            put(
                "found",
                Value::Array(found.iter().map(|f| found_value(f, key)).collect()),
            );
            put("blocker", key_or_null(key, *blocker));
            put("response", json!(response.word()));
        }
        Event::Sidestep {
            blocker,
            probe,
            probe_blocker,
            floor,
            ok,
        } => {
            put("e", json!("sidestep"));
            put("blocker", json!(key(*blocker)));
            put("probe", probe.map_or(Value::Null, v3));
            put("probe_blocker", key_or_null(key, *probe_blocker));
            put("floor", poly(nav, *floor));
            put("ok", json!(ok));
        }
        Event::Pause { ms, until } => {
            put("e", json!("pause"));
            put("ms", json!(ms));
            put("until", game_time(*until, off));
        }
        Event::Detour {
            candidates,
            found,
            stored,
        } => {
            put("e", json!("detour"));
            put(
                "candidates",
                Value::Array(
                    candidates
                        .iter()
                        .map(|c| candidate_value(c, key, nav))
                        .collect(),
                ),
            );
            put("found", json!(found));
            put("stored", dest(nav, *stored));
        }
        Event::Order {
            by,
            from,
            stand,
            to,
            goal,
            speed,
            ok,
        } => {
            put("e", json!("order"));
            put("by", json!(by.word()));
            put("from", v3(*from));
            put("stand", poly(nav, *stand));
            put("to", v3(*to));
            put("goal", poly(nav, *goal));
            put("speed", real(*speed));
            put("ok", json!(ok));
        }
        Event::Path {
            from,
            start,
            to,
            goal,
            result,
        } => {
            put("e", json!("path"));
            put("from", v3(*from));
            put("start", poly(nav, *start));
            put("to", v3(*to));
            put("goal", poly(nav, *goal));
            put("result", json!(result.word()));
            put("points", v3s(result.points()));
        }
        Event::Leg {
            by,
            from,
            to,
            speed,
            ok,
            dir,
            remaining,
        } => {
            put("e", json!("leg"));
            put("by", json!(by.word()));
            put("from", v3(*from));
            put("to", v3(*to));
            put("speed", real(*speed));
            put("ok", json!(ok));
            put("dir", dir.map_or(Value::Null, v3));
            put("remaining", remaining.map_or(Value::Null, real));
        }
        Event::Stop { by } => {
            put("e", json!("stop"));
            put("by", json!(by.word()));
        }
    }
    Value::Object(m)
}

/// A thing's collision shape.
fn shape_value(m: &MoveThing) -> Value {
    let kind = match m.shape {
        ShapeKind::None => 0,
        ShapeKind::Sphere => 1,
        ShapeKind::Cylinder => 2,
        ShapeKind::Box => 3,
    };
    let bbox = match (m.shape, m.bbox) {
        (ShapeKind::Box, Some((lo, hi))) => json!({"min": v3(lo), "max": v3(hi)}),
        _ => Value::Null,
    };
    json!({"kind": kind, "radius": real(m.radius), "height": real(m.height), "box": bbox})
}

/// The `thing` line of thing `ti` keyed `key`.
fn thing_line(t: u64, run: &crate::game::Running, ti: usize, key: &str) -> Value {
    let th = &run.world.things[ti];
    let m = run.sim.things.get(ti);
    let anim = run
        .anims
        .get(ti)
        .and_then(Option::as_ref)
        .map_or(Value::Null, |a| {
            serde_json::to_value(vtm_game::anim::dump::anim_entries(&a.player))
                .unwrap_or(Value::Null)
        });
    json!({
        "k": "thing",
        "t": t,
        "thing": key,
        "pos": v3(th.position.map(f64::from)),
        "ori": ori(th.reported_orientation()),
        "sector": th.sector.map(|s| s as u64),
        "shape": m.map_or(Value::Null, shape_value),
        "noblock": m.is_some_and(|m| m.no_block),
        "nocollide": m.is_some_and(|m| m.disable_collide),
        // §6.9 `dead` (a dead actor): written for a dead thing of type actor or player. The blocker test of
        // `movement` §4.2 (and the `passed` reason `dead` of this record's `found` entries) passes over only a dead
        // thing of type actor, so a dead player-type thing is written `dead` here and still blocks there.
        "dead": m.is_some_and(|m| m.dead && m.ttype.is_actor_like()),
        "anim": anim,
    })
}

/// The layer whose tag fired, its clip and its frame after the step.
#[derive(Clone, Debug, PartialEq)]
pub struct TagAt {
    pub layer: LayerId,
    pub clip: String,
    pub frame: f32,
}

fn tag_value(t: &TagAt) -> Value {
    json!({"layer": layer_word(t.layer), "clip": t.clip, "frame": real(f64::from(t.frame))})
}

/// A footstep or event tag of type `kind` fired on layer `layer` of player `p` of thing `guid`, to be played after the
/// update (`animation` §10; the tags the player update hands on for their foley, in the order they fire).
pub fn note_tag(guid: i32, kind: u32, layer: LayerId, p: &Player) {
    if !in_window() {
        return;
    }
    if let Some(l) = p.layer(layer) {
        let at = TagAt {
            layer,
            clip: l.clip.dump_name(),
            frame: l.frame,
        };
        TAGS.with(|t| t.borrow_mut().push_back((guid, kind as i32, at)));
    }
}

/// While it lives, the foley events played are raised by what it names.
pub struct Raise(bool);

impl Drop for Raise {
    fn drop(&mut self) {
        if self.0 {
            RAISE.with(|r| *r.borrow_mut() = None);
        }
    }
}

fn raise(from: &'static str, tag: Option<TagAt>) -> Raise {
    if !in_window() {
        return Raise(false);
    }
    RAISE.with(|r| *r.borrow_mut() = Some((from, tag)));
    Raise(true)
}

/// The foley of the tag of type `kind` of thing `guid` (the first such tag noted and not yet played): `foot` for
/// types 0 … 3, else `tag`.
pub fn raise_tag(guid: i32, kind: i32) -> Raise {
    if !in_window() {
        return Raise(false);
    }
    let tag = TAGS.with(|t| {
        let mut t = t.borrow_mut();
        let i = t.iter().position(|(g, k, _)| *g == guid && *k == kind)?;
        t.remove(i).map(|(_, _, at)| at)
    });
    raise(
        if (0..=3).contains(&kind) {
            "foot"
        } else {
            "tag"
        },
        tag,
    )
}

/// The walk's own foley (`startmove`, `stopmove`, `scuff_*`, `foley` §4.1).
pub fn raise_walk() -> Raise {
    raise("walk", None)
}

/// A foley event of a traced walker, noted when it is dropped. The fields after `silent` are
/// filled in by the foley code as it goes; those it does not reach keep their "nothing" values.
pub struct FoleyRec {
    seq: u64,
    ti: usize,
    from: &'static str,
    event: String,
    tag: Option<TagAt>,
    surface: Option<i64>,
    stand: Value,
    pub set: bool,
    pub silent: bool,
    pub n: usize,
    pub r: Option<u32>,
    pub entry: Option<usize>,
    pub sound: Option<String>,
    pub world: Option<bool>,
    pub positional: Option<bool>,
    pub range: Option<f32>,
    pub dist: Option<f64>,
    pub started: bool,
}

/// Opens the record of foley event `event` (its index) of thing `ti` when it is a traced walker in the open span;
/// `set`: the walker has a foley set.
pub fn foley_open(
    run: &crate::game::Running,
    ti: usize,
    event: i32,
    set: bool,
) -> Option<FoleyRec> {
    if !in_window()
        || !run
            .sim
            .trace
            .as_ref()
            .is_some_and(|w| w.walkers.contains(&ti))
    {
        return None;
    }
    let (from, tag) = RAISE
        .with(|r| r.borrow().clone())
        .unwrap_or(("other", None));
    let word = vtm_formats::ent::foley::Event::from_index(i64::from(event))
        .and_then(|e| e.actor_word())
        .map_or_else(|| event.to_string(), str::to_string);
    let stand = run.sim.things.get(ti).and_then(|m| m.standing);
    Some(FoleyRec {
        seq: vtm_game::sim::walk::trace::next_seq(),
        ti,
        from,
        event: word,
        tag: if matches!(from, "foot" | "tag") {
            tag
        } else {
            None
        },
        surface: (from == "foot").then(|| i64::from(event) - 28),
        stand: poly(&run.sim.nav, stand),
        set,
        silent: false,
        n: 0,
        r: None,
        entry: None,
        sound: None,
        world: None,
        positional: None,
        range: None,
        dist: None,
        started: false,
    })
}

impl FoleyRec {
    fn value(&self) -> Value {
        let opt = |x: Option<f64>| x.map_or(Value::Null, real);
        json!({
            "e": "foley",
            "from": self.from,
            "event": self.event,
            "tag": self.tag.as_ref().map_or(Value::Null, tag_value),
            "surface": self.surface,
            "stand": self.stand,
            "set": self.set,
            "silent": self.silent,
            "n": self.n,
            "r": self.r,
            "entry": self.entry,
            "sound": self.sound,
            "world": self.world,
            "positional": self.positional,
            "range": opt(self.range.map(f64::from)),
            "dist": opt(self.dist),
            "started": self.started,
        })
    }
}

impl Drop for FoleyRec {
    fn drop(&mut self) {
        let v = self.value();
        FOLEY.with(|f| f.borrow_mut().push((self.seq, self.ti, v)));
    }
}

/// The sound table's name of a sound: lower case, without path and extension.
pub fn sound_key(n: &str) -> String {
    let n = n.rsplit(['/', '\\']).next().unwrap_or(n);
    let n = n.rsplit_once('.').map_or(n, |(stem, _)| stem);
    n.to_ascii_lowercase()
}
