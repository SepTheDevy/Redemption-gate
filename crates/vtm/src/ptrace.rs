//! The particle trace record: frame by frame over a window of ticks, the
//! active list before and after the particle step and, per selected emitter, its touch, place, update and draws, its
//! clocks, emitter frame, owner and the owner's attachment, and for `spurt` every group and particle slot. A debug
//! output only, like the attributed draw record of §6.7 ([`vtm_platform::draws`]): nothing of it reaches the run
//! directory or changes what the engine does.
//!
//! The record is written only after [`start`]; until then every call is a no-op apart from a flag test. The driver
//! opens the span of each tick ([`begin_tick`]); the particle step reports what it found ([`particle_step`],
//! [`updated`]); the state at the end of a span is read from the live state handed in by [`attach`] when the next span
//! opens (or at [`end_span`] / [`finish`]).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::rc::{Rc, Weak};

use render::world3d::particles::{EmitterFrame, TraceView};
use serde_json::{Map, Value, json};
use vtm_formats::ent::particles::{PType, TYPE_WORDS};
use vtm_trace::dump::{ThingKey, norm_angle};
use vtm_trace::json::{NumStyle, canonical, round_dec};

/// The name of an emitter whose owner the producer cannot key.
pub const NO_KEY: &str = "(no key)";
/// The name of an emitter that never had an owner.
pub const NO_OWNER: &str = "(no owner)";

/// A trace request: the window t0 … t1 (both included), the listed thing keys and type words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub t0: u64,
    pub t1: u64,
    pub types: Vec<String>,
    pub keys: Vec<String>,
}

impl Request {
    /// Parses `T0:T1:TYPES[:KEYS]`: TYPES and KEYS are comma-separated lists (either may be empty); KEYS is the rest of
    /// the text after the third colon (a thing key holds a colon). The lists come back sorted (keys in the key order
    /// of §5.3) without duplicates.
    pub fn parse(s: &str) -> Result<Request, String> {
        let mut parts = s.splitn(4, ':');
        let num = |p: Option<&str>, what: &str| -> Result<u64, String> {
            p.map(str::trim)
                .filter(|p| !p.is_empty())
                .ok_or_else(|| format!("particle trace request {s:?}: no {what}"))?
                .parse()
                .map_err(|_| format!("particle trace request {s:?}: bad {what}"))
        };
        let t0 = num(parts.next(), "t0")?;
        let t1 = num(parts.next(), "t1")?;
        if t1 < t0 {
            return Err(format!("particle trace request {s:?}: t1 before t0"));
        }
        let list = |p: Option<&str>| -> Vec<String> {
            p.unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut types = list(parts.next());
        for w in &types {
            if !TYPE_WORDS.iter().any(|(t, _)| t == w) {
                return Err(format!(
                    "particle trace request {s:?}: unknown type word {w:?}"
                ));
            }
        }
        types.sort();
        types.dedup();
        let mut keys = list(parts.next());
        keys.sort_by_key(|k| ThingKey(k.clone()));
        keys.dedup();
        Ok(Request {
            t0,
            t1,
            types,
            keys,
        })
    }

    /// Whether an emitter is selected: its owner's (last owner's) key is listed, or its definition's type.
    pub fn selects(&self, name: &str, type_word: &str) -> bool {
        self.keys.iter().any(|k| k == name) || self.types.iter().any(|t| t == type_word)
    }

    fn contains(&self, t: u64) -> bool {
        (self.t0..=self.t1).contains(&t)
    }
}

/// The type word of a particle type.
pub fn type_word(t: PType) -> &'static str {
    TYPE_WORDS
        .iter()
        .find(|(_, p)| *p == t)
        .map_or("?", |(w, _)| w)
}

/// One occupied place of the active list: the emitter's owner thing (its last owner while it drains), its definition
/// name in lower case and whether it drains.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub place: usize,
    pub owner: Option<usize>,
    pub def: String,
    pub drain: bool,
}

/// What the particle step of the span's frame found and did.
#[derive(Default)]
struct Capture {
    drawn: bool,
    before: Vec<Place>,
    touched: HashSet<usize>,
    visited: HashSet<usize>,
    /// Updated emitters by owner thing: the draws and the position of the first.
    updated: HashMap<usize, (u64, u64)>,
}

struct Tracer {
    out: BufWriter<File>,
    req: Request,
    /// The tick whose span is open.
    tick: Option<u64>,
    cap: Capture,
    live: Option<Weak<crate::live::Live>>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static TICK: Cell<u64> = const { Cell::new(0) };
    static TR: RefCell<Option<Tracer>> = const { RefCell::new(None) };
}

/// Whether a trace is being written.
pub fn active() -> bool {
    ON.with(Cell::get)
}

/// The tick of the open span.
pub fn tick() -> u64 {
    TICK.with(Cell::get)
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
            cap: Capture::default(),
            live: None,
        })
    });
    ON.with(|o| o.set(true));
    Ok(())
}

/// The live state the end of each span is read from.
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

/// Opens the span of tick `t` (the start of its tick point); the open span of an earlier tick is written first.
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
            tr.cap = Capture::default();
        }
    });
    TICK.with(|c| c.set(t));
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

/// The particle step of the span's frame begins: the emitters touched by this frame's world draw (by owner thing), the
/// things the world draw visited, and the active list as the update pass finds it.
pub fn particle_step(touched: Vec<usize>, visited: Vec<usize>, before: Vec<Place>) {
    if !active() {
        return;
    }
    TR.with(|r| {
        if let Some(tr) = r.borrow_mut().as_mut() {
            let c = &mut tr.cap;
            c.drawn = true;
            c.touched.extend(touched);
            c.visited.extend(visited);
            c.before = before;
        }
    });
}

/// The particle step updated the emitter of `owner` (its last owner while it drains): `draws` C draws from position
/// `first`.
pub fn updated(owner: usize, draws: u64, first: u64) {
    if !active() {
        return;
    }
    TR.with(|r| {
        if let Some(tr) = r.borrow_mut().as_mut() {
            let e = tr.cap.updated.entry(owner).or_insert((0, first));
            e.0 += draws;
        }
    });
}

impl Tracer {
    fn write_span(&mut self) {
        let Some(t) = self.tick.filter(|&t| self.req.contains(t)) else {
            return;
        };
        let live = self.live.as_ref().and_then(Weak::upgrade);
        let lines = match &live {
            Some(l) => match l.st.try_borrow() {
                Ok(st) => span_lines(t, &self.cap, &st, &self.req),
                Err(_) => {
                    log::warn!("particle trace: the live state is busy at the end of tick {t}");
                    return;
                }
            },
            None => vec![frame_line(t, 0, false, &[], &[])],
        };
        for v in lines {
            if let Err(e) = writeln!(self.out, "{}", line(&v)) {
                log::warn!("particle trace: {e}");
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
        "k": "ptrace",
        "rev": 1,
        "scenario": scenario,
        "t0": req.t0,
        "t1": req.t1,
        "keys": req.keys,
        "types": req.types,
    })
}

/// The lines of the span of tick `t`, read from the live state at its end.
fn span_lines(t: u64, cap: &Capture, st: &crate::live::State, req: &Request) -> Vec<Value> {
    let Some(run) = st.running.as_ref() else {
        return vec![frame_line(t, st.game_ms.max(0) as u64, cap.drawn, &[], &[])];
    };
    let things = &run.world.things;
    let name_of = |owner: Option<usize>| match owner {
        None => NO_OWNER.to_string(),
        Some(ti) => things
            .get(ti)
            .map_or_else(|| NO_KEY.to_string(), |th| th.key.text_untracked()),
    };
    let named = |p: &[Place]| -> Vec<(usize, String, String, bool)> {
        p.iter()
            .map(|p| (p.place, name_of(p.owner), p.def.clone(), p.drain))
            .collect()
    };
    let big_t = run.scene.clock_ms;
    let parts = &run.scene.particles;
    let after = parts.trace_places();
    let before_places: HashMap<Option<usize>, usize> = if cap.drawn {
        cap.before.iter().map(|p| (p.owner, p.place)).collect()
    } else {
        HashMap::new()
    };
    let mut out = vec![frame_line(
        t,
        big_t,
        cap.drawn,
        &if cap.drawn {
            named(&cap.before)
        } else {
            Vec::new()
        },
        &named(&after),
    )];
    let mut lines: Vec<(String, Option<usize>, Value)> = Vec::new();
    for (owner, e, touch_t) in parts.trace_emitters() {
        let name = name_of(owner);
        let word = type_word(e.def.ptype);
        if !req.selects(&name, word) {
            continue;
        }
        let place = before_places.get(&owner).copied();
        let upd = owner.and_then(|o| cap.updated.get(&o).copied());
        let owner_state = owner
            .filter(|_| !e.draining)
            .filter(|&ti| !run.gone.get(ti).copied().unwrap_or(true))
            .map(|ti| owner_of(run, st, ti, &cap.visited));
        let state = EmitterState {
            name: name.clone(),
            def: String::from_utf8_lossy(&e.def.name).to_ascii_lowercase(),
            ptype: e.def.ptype,
            drain: e.draining,
            touched: owner.is_some_and(|o| cap.touched.contains(&o)),
            touch_t,
            place,
            update: upd,
            view: e.trace_view(),
            owner: owner_state,
        };
        lines.push((name, place, emitter_line(t, big_t, &state)));
    }
    lines.sort_by(|a, b| name_order(&a.0, a.1, &b.0, b.1));
    out.extend(lines.into_iter().map(|l| l.2));
    out
}

/// The owner thing at the end of the span.
fn owner_of(
    run: &crate::game::Running,
    st: &crate::live::State,
    ti: usize,
    visited: &HashSet<usize>,
) -> OwnerState {
    let th = &run.world.things[ti];
    let link = run
        .guids
        .get(ti)
        .and_then(|g| st.sys.thing.ext.get(g))
        .and_then(|e| e.parent)
        .and_then(|(pg, bone, ..)| {
            let pi = *run.by_guid.get(&pg)?;
            let p = run.world.things.get(pi)?;
            Some(LinkState {
                to: p.key.text_untracked(),
                bone: (bone >= 0).then_some(i64::from(bone)),
                to_pos: p.position,
                to_ori: p.reported_orientation(),
                to_anim: run
                    .anims
                    .get(pi)
                    .and_then(Option::as_ref)
                    .map(|a| vtm_game::anim::dump::anim_entries(&a.player)),
                to_visited: visited.contains(&pi),
            })
        });
    OwnerState {
        pos: th.position,
        ori: th.reported_orientation(),
        sector: th.sector.map(|s| s as u64),
        link,
    }
}

/// The order of emitter names: keys in the key order of §5.3, then `(no key)`, then
/// `(no owner)`; equal names by place, `null` last.
fn name_order(a: &str, pa: Option<usize>, b: &str, pb: Option<usize>) -> std::cmp::Ordering {
    let rank = |n: &str| match n {
        NO_KEY => 1,
        NO_OWNER => 2,
        _ => 0,
    };
    rank(a)
        .cmp(&rank(b))
        .then_with(|| {
            if rank(a) == 0 {
                ThingKey(a.to_string()).cmp(&ThingKey(b.to_string()))
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .then_with(|| match (pa, pb) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        })
}

/// An emitter's state at the end of a span, as the `emitter` line gives it.
struct EmitterState {
    name: String,
    def: String,
    ptype: PType,
    drain: bool,
    touched: bool,
    touch_t: Option<u64>,
    place: Option<usize>,
    /// The update of this frame: its C draws and the position of the first.
    update: Option<(u64, u64)>,
    view: TraceView,
    owner: Option<OwnerState>,
}

struct OwnerState {
    pos: [f32; 3],
    /// Reported angles (pitch, roll, yaw).
    ori: [f64; 3],
    sector: Option<u64>,
    link: Option<LinkState>,
}

struct LinkState {
    to: String,
    bone: Option<i64>,
    to_pos: [f32; 3],
    to_ori: [f64; 3],
    to_anim: Option<Vec<vtm_trace::dump::AnimEntry>>,
    to_visited: bool,
}

/// A real rounded to 1/10^d; a non-finite value as `null`.
fn real(x: f64, d: usize) -> Value {
    serde_json::Number::from_f64(round_dec(x, d)).map_or(Value::Null, Value::Number)
}

fn v3(v: [f32; 3], d: usize) -> Value {
    Value::Array(v.iter().map(|&x| real(f64::from(x), d)).collect())
}

/// An orientation as §3: `{pitch, roll, yaw}` in degrees, rounded to 1/1000 in [0, 360).
fn ori([pitch, roll, yaw]: [f64; 3]) -> Value {
    json!({"pitch": norm_angle(pitch), "roll": norm_angle(roll), "yaw": norm_angle(yaw)})
}

/// A `spurt` time: the unsigned 32-bit value of `particles` §9.10 "Unsigned times".
fn unsigned(ms: i64) -> u64 {
    u64::from(ms as u32)
}

/// The `frame` line; the lists are (place, emitter name, definition, drain).
fn frame_line(
    t: u64,
    big_t: u64,
    drawn: bool,
    before: &[(usize, String, String, bool)],
    after: &[(usize, String, String, bool)],
) -> Value {
    let list = |l: &[(usize, String, String, bool)]| -> Value {
        Value::Array(
            l.iter()
                .map(|(place, e, def, drain)| {
                    json!({"place": place, "emitter": e, "def": def, "drain": drain})
                })
                .collect(),
        )
    };
    json!({
        "k": "frame",
        "t": t,
        "T": big_t,
        "drawn": drawn,
        "active_before": list(before),
        "active_after": list(after),
    })
}

/// The `emitter` line of tick `t` whose frame has game time `big_t`.
fn emitter_line(t: u64, big_t: u64, e: &EmitterState) -> Value {
    let spurt = e.ptype == PType::Spurt;
    let v = &e.view;
    let (draws, first) = match e.update {
        Some((n, f)) if n > 0 => (n, Some(f)),
        _ => (0, None),
    };
    let frame_value = |f: &EmitterFrame| json!({"pos": v3(f.origin, 3), "ori": ori(vtm_game::world::orient::reported(&f.axes))});
    let owner = e.owner.as_ref().map(|o| {
        let link = o.link.as_ref().map(|l| {
            json!({
                "to": l.to,
                "bone": l.bone,
                "to_pos": v3(l.to_pos, 3),
                "to_ori": ori(l.to_ori),
                "to_anim": l.to_anim.as_ref().map_or(Value::Null, |a| {
                    serde_json::to_value(a).unwrap_or(Value::Null)
                }),
                "to_visited": l.to_visited,
            })
        });
        json!({
            "pos": v3(o.pos, 3),
            "ori": ori(o.ori),
            "sector": o.sector,
            "link": link,
        })
    });
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put("k", json!("emitter"));
    put("t", json!(t));
    put("emitter", json!(e.name));
    put("def", json!(e.def));
    put("type", json!(type_word(e.ptype)));
    put("drain", json!(e.drain));
    put("touched", json!(e.touched));
    put("touch_t", json!(e.touch_t));
    put("place", json!(e.place));
    put("updated", json!(e.update.is_some()));
    put("draws", json!(draws));
    put("first", json!(first));
    put("last_T", json!(v.last_t));
    put(
        "last_pos",
        v.last_pos
            .filter(|_| v.last_t.is_some())
            .map_or(Value::Null, |p| v3(p, 3)),
    );
    put(
        "move",
        v.read.as_ref().map_or(Value::Null, |(_, m)| v3(*m, 3)),
    );
    put(
        "emitter_frame",
        v.read
            .as_ref()
            .and_then(|(f, _)| f.as_ref())
            .map_or(Value::Null, frame_value),
    );
    put("E", json!(if spurt { None } else { v.e_ms }));
    put("next_slot", json!(v.next_slot));
    put("owner", owner.unwrap_or(Value::Null));
    if spurt {
        put(
            "groups",
            v.groups.as_ref().map_or(Value::Null, |g| {
                Value::Array(
                    g.iter()
                        .map(|g| {
                            json!({
                                "q": v3(g.q, 3),
                                "d": v3(g.d, 6),
                                "expiry": unsigned(g.expiry),
                                "E": unsigned(g.e_ms),
                            })
                        })
                        .collect(),
                )
            }),
        );
        let now = big_t as u32;
        put(
            "particles",
            Value::Array(
                v.particles
                    .iter()
                    .map(|p| {
                        json!({
                            "slot": p.slot,
                            "live": (p.expiry as u32) > now,
                            "expiry": unsigned(p.expiry),
                            "half": real(f64::from(p.half), 3),
                            "pos": v3(p.pos, 3),
                            "vel": v3(p.vel, 3),
                        })
                    })
                    .collect(),
            ),
        );
    }
    Value::Object(m)
}
