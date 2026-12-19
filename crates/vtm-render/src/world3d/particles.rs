//! Particle emitters: the life cycle of every emitter, and the update,
//! draw and random draws of all fourteen types: `fire`, `flame`, `trail` and `gas`, `liquid`, `rain`,
//! `sparks`, `shock`, `beam`, `magic`, `ring`, `pad`, `spurt`, `object`, with their order of random draws (§6,
//! §9).
//!
//! The module is plain state and CPU maths: the caller hands in the owner's frame, the clocks, the camera and the two
//! generators (the shared C-library generator and the shared generator of `items` §8.1), and takes the polygons
//! of each emitter's draws as world polygons (camera squares, oriented squares, ribbons as triangles, rain streaks)
//! and the things an `object` emitter asks to create.

use std::cell::Cell;

use vtm_formats::ent::particles::{PType, Particle, Value};

use super::styles::CDraws;
use super::trig;
use vtm_platform::draws::fam;

/// At most this many emitters are active.
pub const MAX_ACTIVE: usize = 128;
/// An emitter not touched for more than this many drawn frames leaves the active list.
pub const UNTOUCHED_FRAMES: u32 = 60;
/// A draw holds at most this many quads.
pub const MAX_QUADS_PER_DRAW: usize = 500;
/// Rain streaks per draw.
pub const MAX_STREAKS_PER_DRAW: usize = 1000;
/// Beam points per draw.
pub const BEAM_POINTS_PER_DRAW: usize = 64;
/// Definition flag: updated but never drawn.
pub const FLAG_HIDDEN: u32 = 0x10000;
/// Trail flag: a segment in every update, without the attack condition. Ring flag: the particle frame is
/// kept in the emitter frame.
pub const FLAG_ALWAYS: u32 = 0x1;

/// The shared generator of `items` §8.1 (an S draw gives its new state x).
pub trait SDraws {
    fn next_s(&mut self) -> u32;

    /// Advances the same state by the second recurrence x ← 389569705·x + 1196435762 (mod 2^32) of the `liquid`
    /// decision and returns the new state.
    fn next_s2(&mut self) -> u32;

    /// u = (x mod 2^23) / 2^23.
    fn unit(&mut self) -> f32 {
        unit_of(self.next_s())
    }
}

/// u = (x mod 2^23) / 2^23 of a state x.
pub fn unit_of(x: u32) -> f32 {
    (x & 0x7f_ffff) as f32 / 8_388_608.0
}

/// The Numerical Recipes generator of `items` §8.1 (state x ← 1664525·x + 1013904223).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuickRand {
    pub x: u32,
}

impl SDraws for QuickRand {
    fn next_s(&mut self) -> u32 {
        self.x = self.x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.x
    }

    fn next_s2(&mut self) -> u32 {
        self.x = self.x.wrapping_mul(389_569_705).wrapping_add(1_196_435_762);
        self.x
    }
}

thread_local! {
    /// The group cursor shared by every `liquid` emitter of the process. The engine runs its frames on one
    /// thread.
    static LIQUID_CURSOR: Cell<usize> = const { Cell::new(0) };
}

/// The owner's world transform: three axes and the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmitterFrame {
    pub axes: [[f32; 3]; 3],
    pub origin: [f32; 3],
}

impl EmitterFrame {
    /// The identity frame at `origin`.
    pub fn at(origin: [f32; 3]) -> EmitterFrame {
        EmitterFrame {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin,
        }
    }

    /// The point (a, b, c) of the frame: origin + a·X + b·Y + c·Z.
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let d = self.dir(p);
        [
            self.origin[0] + d[0],
            self.origin[1] + d[1],
            self.origin[2] + d[2],
        ]
    }

    /// The coordinates (a, b, c) in this frame of the world point `w` (the axes taken as orthonormal): the
    /// inverse of [`EmitterFrame::point`].
    pub fn local(&self, w: [f32; 3]) -> [f32; 3] {
        let d: [f32; 3] = std::array::from_fn(|k| w[k] - self.origin[k]);
        self.axes.map(|a| d[0] * a[0] + d[1] * a[1] + d[2] * a[2])
    }

    /// The vector a·X + b·Y + c·Z.
    pub fn dir(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = self.axes;
        std::array::from_fn(|k| p[0] * x[k] + p[1] * y[k] + p[2] * z[k])
    }

    /// The frame turned by the angles (a, b, c) of §1: each axis becomes the combination of the old axes given by
    /// the matching row; the origin stays.
    pub fn turned(&self, angles: [f32; 3]) -> EmitterFrame {
        let r = turn_rows(angles);
        let [x, y, z] = self.axes;
        let row = |w: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|k| w[0] * x[k] + w[1] * y[k] + w[2] * z[k])
        };
        EmitterFrame {
            axes: [row(r[0]), row(r[1]), row(r[2])],
            origin: self.origin,
        }
    }

    /// This frame (axes and origin taken as coordinates in `outer`) placed in `outer`.
    pub fn placed_in(&self, outer: &EmitterFrame) -> EmitterFrame {
        EmitterFrame {
            axes: self.axes.map(|a| outer.dir(a)),
            origin: outer.point(self.origin),
        }
    }
}

/// The rows of the turn by angles (a, b, c) in degrees, with the game sine and cosine.
fn turn_rows([a, b, c]: [f32; 3]) -> [[f32; 3]; 3] {
    let (sa, ca) = trig::sin_cos(a);
    let (sb, cb) = trig::sin_cos(b);
    let (sc, cc) = trig::sin_cos(c);
    [
        [cb * cc, cb * sc, -sb],
        [sa * sb * cc - ca * sc, sa * sb * sc + ca * cc, sa * cb],
        [ca * sb * cc + sa * sc, ca * sb * sc - sa * cc, ca * cb],
    ]
}

/// The values of a definition with the type defaults of §4.1, §5.1 and §9 (`particle_types.tsv`). A value the
/// original leaves without default ("none" in §9.0) is 0 here, the recommendation of §9.0.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub ptype: PType,
    pub name: Vec<u8>,
    pub material: Vec<u8>,
    pub lifespan: f32,
    pub startsize: f32,
    pub endsize: f32,
    pub minstartsize: f32,
    pub maxstartsize: f32,
    pub birthrate: f32,
    pub minbirthrate: f32,
    pub maxbirthrate: f32,
    pub startcolor: u32,
    pub endcolor: u32,
    pub startcolormin: u32,
    pub startcolormax: u32,
    pub endcolormax: u32,
    pub gravity: f32,
    pub drag: f32,
    pub turbulence: f32,
    pub mindist: f32,
    pub maxdist: f32,
    pub minspeed: f32,
    pub maxspeed: f32,
    pub velocity: [f32; 3],
    pub velocityvar: f32,
    pub growthrate: f32,
    pub mingrowth: f32,
    pub maxgrowth: f32,
    pub minradius: f32,
    pub maxradius: f32,
    /// `rotvel` in axis order x, y, z (degrees per second; the parser reorders the keyword's components).
    pub rotvel: [f32; 3],
    pub count: i32,
    pub numgroups: i32,
    pub mingroup: i32,
    pub maxgroup: i32,
    pub cohesion: f32,
    pub groupcohesion: f32,
    /// `beam`: the spacing of the jitter points.
    pub size: f32,
    pub updaterate: f32,
    pub delay: f32,
    pub sinus: bool,
    pub texturerate: f32,
    pub frequency: f32,
    pub startheight: f32,
    pub endheight: f32,
    pub numsegs: i32,
    pub length: f32,
    pub width: f32,
    pub template: Vec<u8>,
    pub emitshape: i32,
    pub emitradius: f32,
    pub emitwidth: f32,
    pub emitheight: f32,
    pub emitdir: [f32; 3],
    pub startpos: [f32; 3],
    pub endpos: [f32; 3],
    pub flags: u32,
    /// The particle budget (given, or derived as `particles` §4 and §9 of the behaviour spec; 0 when none).
    pub max_particles: u32,
}

fn real(p: &Particle, k: &str, d: f32) -> f32 {
    match p.values.get(k) {
        Some(Value::Real(v)) => *v,
        Some(Value::Int(v)) => *v as f32,
        _ => d,
    }
}

fn int(p: &Particle, k: &str, d: i32) -> i32 {
    match p.values.get(k) {
        Some(Value::Int(v)) => *v,
        Some(Value::Real(v)) => *v as i32,
        _ => d,
    }
}

fn hex(p: &Particle, k: &str, d: u32) -> u32 {
    match p.values.get(k) {
        Some(Value::Hex(v)) => *v,
        Some(Value::Int(v)) => *v as u32,
        _ => d,
    }
}

fn vec3(p: &Particle, k: &str, d: [f32; 3]) -> [f32; 3] {
    match p.values.get(k) {
        Some(Value::Vec3(v)) => std::array::from_fn(|i| v[i].unwrap_or(d[i])),
        _ => d,
    }
}

fn name(p: &Particle, k: &str) -> Vec<u8> {
    match p.values.get(k) {
        Some(Value::Name(n)) => n.clone(),
        _ => Vec::new(),
    }
}

/// The type default of a real value. "None" gives 0.
pub fn default_real(t: PType, key: &str) -> f32 {
    use PType::*;
    match key {
        "lifespan" => 1000.0,
        "startsize" => match t {
            Rain => 10_000.0,
            _ => 10.0,
        },
        "endsize" | "minstartsize" | "maxstartsize" | "minradius" | "maxradius" => 10.0,
        "birthrate" | "minbirthrate" | "maxbirthrate" => 100.0,
        "gravity" => match t {
            Fire | Flame | Sparks => -80.0,
            _ => 0.0,
        },
        "drag" => match t {
            Fire | Flame => 200.0,
            _ => 0.0,
        },
        "growthrate" => match t {
            Shock | Ring => 10.0,
            _ => 0.0,
        },
        "emitradius" | "emitwidth" | "emitheight" => 1.0,
        _ => 0.0,
    }
}

/// The type default of a colour.
pub fn default_colour(t: PType, key: &str) -> u32 {
    use PType::*;
    match (key, t) {
        ("startcolor", Magic | Sparks) => 0,
        ("startcolor", _) => 0xffff_ffff,
        ("endcolor", Trail | Shock | Beam | Ring | Pad) => 0xffff_ffff,
        _ => 0,
    }
}

/// The type default of an integer value.
pub fn default_int(t: PType, key: &str) -> i32 {
    use PType::*;
    match (key, t) {
        ("count", Shock | Ring | Pad) => 1,
        _ => 0,
    }
}

/// The type default of a vector.
pub fn default_vec(t: PType, key: &str) -> [f32; 3] {
    match (key, t) {
        ("velocity", PType::Rain) => [0.0, 0.0, -100.0],
        ("startpos", _) => [10.0, 0.0, 0.0],
        ("endpos", _) => [-10.0, 0.0, 0.0],
        _ => [0.0; 3],
    }
}

/// The particle budget of a definition (`particles` §4 with the type defaults; §9 of the behaviour
/// spec for `rain` 490, `magic` 50, `shock` / `ring` / `pad` 20, `sparks` (B = 100) and `spurt`).
pub fn budget(p: &Particle) -> u32 {
    use PType::*;
    let t = p.ptype;
    if let Some(m) = p.values.get("maxparticles").and_then(|v| match v {
        Value::Int(m) => Some(*m),
        Value::Real(m) => Some(*m as i32),
        _ => None,
    }) && m != 0
    {
        return m as u32;
    }
    let l = int(p, "lifespan", default_real(t, "lifespan") as i32) as u32;
    let b = if p.values.contains_key("birthrate") {
        p.birthrate_b
    } else {
        default_real(t, "birthrate") as u32
    };
    // B = 0 where a division is needed is implementation-defined (formats §4; never shipped): no budget.
    let derived = |b: u32| {
        if l <= b {
            2
        } else {
            l.checked_div(b).map_or(0, |q| 2 * q)
        }
    };
    match t {
        Gas | Fire | Liquid | Beam => derived(b),
        Trail => derived(b).min(300),
        Flame | Object => l.checked_div(b).map_or(0, |q| 2 * q),
        Shock | Pad | Ring => 20,
        Rain => 490,
        Magic => 50,
        Sparks => derived(100),
        Spurt => {
            let g = int(p, "numgroups", 0).max(0) as u32;
            if l <= 100 { g * 2 } else { g * 2 * (l / 100) }
        }
    }
}

impl Definition {
    /// The definition's values, unset ones taking the type defaults.
    pub fn of(p: &Particle) -> Definition {
        let t = p.ptype;
        let r = |k: &str| real(p, k, default_real(t, k));
        let c = |k: &str| hex(p, k, default_colour(t, k));
        let i = |k: &str| int(p, k, default_int(t, k));
        let v = |k: &str| vec3(p, k, default_vec(t, k));
        Definition {
            ptype: t,
            name: p.name.clone(),
            material: name(p, "material"),
            lifespan: r("lifespan"),
            startsize: r("startsize"),
            endsize: r("endsize"),
            minstartsize: r("minstartsize"),
            maxstartsize: r("maxstartsize"),
            birthrate: r("birthrate"),
            minbirthrate: r("minbirthrate"),
            maxbirthrate: r("maxbirthrate"),
            startcolor: c("startcolor"),
            endcolor: c("endcolor"),
            startcolormin: c("startcolormin"),
            startcolormax: c("startcolormax"),
            endcolormax: c("endcolormax"),
            gravity: r("gravity"),
            drag: r("drag"),
            turbulence: r("turbulence"),
            mindist: r("mindist"),
            maxdist: r("maxdist"),
            minspeed: r("minspeed"),
            maxspeed: r("maxspeed"),
            velocity: v("velocity"),
            velocityvar: r("velocityvar"),
            growthrate: r("growthrate"),
            mingrowth: r("mingrowth"),
            maxgrowth: r("maxgrowth"),
            minradius: r("minradius"),
            maxradius: r("maxradius"),
            rotvel: v("rotvel"),
            count: i("count"),
            numgroups: i("numgroups"),
            mingroup: i("mingroup"),
            maxgroup: i("maxgroup"),
            cohesion: r("cohesion"),
            groupcohesion: r("groupcohesion"),
            size: r("size"),
            updaterate: r("updaterate"),
            delay: r("delay"),
            sinus: p.sinus,
            texturerate: r("texturerate"),
            frequency: r("frequency"),
            startheight: r("startheight"),
            endheight: r("endheight"),
            numsegs: i("numsegs"),
            length: r("length"),
            width: r("width"),
            template: if p.template_found == Some(true) {
                name(p, "template")
            } else {
                Vec::new()
            },
            emitshape: r("emitshape") as i32,
            emitradius: r("emitradius"),
            emitwidth: r("emitwidth"),
            emitheight: r("emitheight"),
            emitdir: v("emitdir"),
            startpos: v("startpos"),
            endpos: v("endpos"),
            flags: hex(p, "flags", 0),
            max_particles: budget(p),
        }
    }

    /// Whether this module simulates the type (all fourteen since revision 2).
    pub fn simulated(&self) -> bool {
        true
    }

    /// The ring size: ⌊maxparticles · ρ⌋, or maxparticles for `trail`, `shock`, `beam`, `ring`
    /// and `pad`; the drops of `rain` (⌊N · ρ⌋); none for `object`.
    pub fn ring(&self, detail: f32) -> usize {
        match self.ptype {
            PType::Trail | PType::Shock | PType::Beam | PType::Ring | PType::Pad => {
                self.max_particles as usize
            }
            PType::Object => 0,
            _ => (self.max_particles as f32 * detail).floor().max(0.0) as usize,
        }
    }
}

/// The draw form of a type.
pub fn draw_form(t: PType) -> &'static str {
    match t {
        PType::Fire | PType::Flame | PType::Gas | PType::Liquid | PType::Sparks => "camera quads",
        PType::Magic | PType::Spurt => "camera quads",
        PType::Rain => "camera quads or streaks",
        PType::Shock | PType::Pad => "oriented squares",
        PType::Beam => "camera-facing ribbon",
        PType::Ring => "band ribbon",
        PType::Trail => "ribbon",
        PType::Object => "none (spawns things)",
    }
}

/// The single 0.001 of `particles` rev 12 §4.3, §4.4 (milliseconds to seconds).
const MS_TO_S: f32 = 0.001;

/// `ms` · 0.001 (the single 0.001) rounded to a single.
pub fn single_secs(ms: i64) -> f32 {
    (ms as f64 * f64::from(MS_TO_S)) as f32
}

/// §4.3 rev 12: the life at birth and the stored fade rate of a `fire`, `flame` or `gas` particle of lifetime `life_ms`
/// emitted `age_ms` after its birth time: f = 1 / (L_ms · 0.001) with the single 0.001, stored rounded to a single; the
/// life 1 − f · a with the unrounded f and the single age a, rounded once to a single.
pub fn birth_life(age_ms: i64, life_ms: f32) -> (f32, f32) {
    let rate = 1.0 / (f64::from(life_ms) * f64::from(MS_TO_S));
    let life = 1.0 - rate * f64::from(single_secs(age_ms));
    (life as f32, rate as f32)
}

/// §4.4 rev 12: life − f · dt with the stored single fade rate and the single dt, rounded to a single (the product and
/// the difference in double precision).
pub fn faded_life(life: f32, fade: f32, dt: f32) -> f32 {
    (f64::from(life) - f64::from(fade) * f64::from(dt)) as f32
}

/// The fixed values of §4.1 and §9: emission jitter J_e, lifetime jitter J_l (ms) and size variance.
pub fn fixed_values(t: PType) -> (Option<u32>, Option<u32>, Option<f32>) {
    match t {
        PType::Fire => (Some(20), Some(1000), Some(0.25)),
        PType::Flame => (Some(20), Some(0), Some(0.25)),
        PType::Gas => (Some(20), Some(1000), Some(0.25)),
        PType::Liquid => (Some(20), Some(1000), Some(0.0)),
        PType::Object => (Some(0), None, None),
        _ => (None, None, None),
    }
}

/// One slot of the ring: a particle, a trail segment, a beam or a pad.
#[derive(Clone, Debug, Default, PartialEq)]
struct Slot {
    life: f32,
    /// Position (particles), start end (segments) or centre (`magic`).
    pos: [f32; 3],
    /// Velocity (particles) or end end (segments).
    vel: [f32; 3],
    origin: [f32; 2],
    /// Base size (`fire`), size (`gas`, `shock`, `ring`, `pad`), half side (`liquid`, `sparks`, `spurt`).
    base: f32,
    fade: f32,
    /// False for a particle emitted in the update of the activation: it is never drawn.
    valid: bool,
    /// The slot was used (`pad`, §9.9).
    used: bool,
    /// Expiry time in ms (`liquid`, `sparks`, `spurt`).
    expiry: i64,
    /// Own colour (`sparks`), or start and end colours (`magic`).
    colour: u32,
    colour_end: u32,
    /// The particle's frame (`shock`, `ring`, `pad`).
    frame: Option<EmitterFrame>,
    /// `magic`: radius, angle, turning speed, growth.
    radius: f32,
    angle: f32,
    omega: f32,
    growth: f32,
    beam: Option<Box<Beam>>,
}

/// The state of one beam.
#[derive(Clone, Debug, Default, PartialEq)]
struct Beam {
    n: usize,
    width: f32,
    scroll: f32,
    refresh: i64,
    jitter: Vec<f32>,
    roll: f32,
    /// Λ′: the beam's length when it was last drawn.
    last_len: f32,
}

/// A `liquid` or `spurt` group.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Group {
    offset: [f32; 3],
    velocity: [f32; 3],
    remaining: i32,
    /// `spurt`: point and direction in the emitter frame, expiry and next emission time.
    point: [f32; 3],
    dir: [f32; 3],
    expiry: i64,
    e_ms: i64,
}

/// A `rain` drop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Drop {
    pos: [f32; 3],
    wobble: [f32; 2],
}

/// A thing an `object` emitter asks to create.
#[derive(Clone, Debug, PartialEq)]
pub struct Spawn {
    pub template: Vec<u8>,
    pub pos: [f32; 3],
    /// The owner's orientation.
    pub axes: [[f32; 3]; 3],
    /// The thing's life in ms (0: no expiry).
    pub lifespan: f32,
}

/// Per-frame inputs of an emitter update.
pub struct UpdateIn<'a> {
    /// Game time T in ms.
    pub t_ms: i64,
    /// The frame's game time step in seconds.
    pub dt: f32,
    /// The owner's frame (`None` while draining).
    pub owner: Option<EmitterFrame>,
    /// Whether the owner is in a world.
    pub in_world: bool,
    /// The blade-trail attack condition of §5.2.
    pub attacking: bool,
    /// Particle detail ρ.
    pub detail: f32,
    /// The camera position of the world view (`rain` box, §9.3).
    pub camera: [f32; 3],
    /// The position of the owner's track frame 1 (`beam`, §9.6); `None` without track frames.
    pub track: Option<[f32; 3]>,
    /// The height in texels of the first image of the definition's material (`beam` scroll, §9.6).
    pub tex_height: f32,
    pub c: &'a mut dyn CDraws,
    pub s: &'a mut dyn SDraws,
}

/// One running copy of a definition.
#[derive(Clone, Debug, PartialEq)]
pub struct Emitter {
    pub def: Definition,
    slots: Vec<Slot>,
    next: usize,
    /// Next emission time E (ms).
    e_ms: i64,
    /// T of the previous update; `None` until the first update after an activation.
    last_t: Option<i64>,
    frame: Option<EmitterFrame>,
    last_origin: [f32; 3],
    pub draining: bool,
    /// Drawn frames since the emitter was last touched.
    pub untouched: u32,
    /// Remaining count (`shock`, `ring`, `pad`, `beam`; `sparks` uses the definition's count).
    count: i32,
    groups: Vec<Group>,
    groups_made: bool,
    drops: Vec<Drop>,
    /// `rain`: the drop count N and the time of the next drop loss while draining.
    drop_count: i32,
    drop_loss_at: Option<i64>,
    /// Inputs kept for the draw: T, ρ, the beam's far end and texture height.
    t_now: i64,
    detail: f32,
    track: Option<[f32; 3]>,
    tex_height: f32,
    /// Things an `object` emitter asks to create; taken by the caller.
    pub spawns: Vec<Spawn>,
    /// What the last update read: its emitter frame and
    /// its movement m; `None` before the first update.
    read: Option<(Option<EmitterFrame>, [f32; 3])>,
}

/// A diagnostic view of an emitter's state for the particle trace record;
/// reading it changes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceView {
    /// The ring slot the next particle takes.
    pub next_slot: usize,
    /// The next emission time E for a type with one emission clock; `None` for `spurt` (per group), `rain` and `pad`.
    pub e_ms: Option<i64>,
    /// T of the last update or activation and the owner position taken with it; `None` before either.
    pub last_t: Option<i64>,
    pub last_pos: Option<[f32; 3]>,
    /// The emitter frame and the movement m the last update read; `None` before the first update.
    pub read: Option<(Option<EmitterFrame>, [f32; 3])>,
    /// `spurt`: the groups (`None` before they are made).
    pub groups: Option<Vec<TraceGroup>>,
    /// `spurt`: every ring slot that has held a particle, in slot order.
    pub particles: Vec<TraceParticle>,
}

/// One `spurt` group: point and direction in the emitter frame, expiry and next emission time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceGroup {
    pub q: [f32; 3],
    pub d: [f32; 3],
    pub expiry: i64,
    pub e_ms: i64,
}

/// One `spurt` particle slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceParticle {
    pub slot: usize,
    pub expiry: i64,
    pub half: f32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
}

/// lo + (hi − lo)·u.
fn between(lo: f32, hi: f32, u: f32) -> f32 {
    lo + (hi - lo) * u
}

/// A random unit vector.
pub fn random_direction(c: &mut dyn CDraws) -> [f32; 3] {
    loop {
        let v = [
            2.0 * c.draw() - 1.0,
            2.0 * c.draw() - 1.0,
            2.0 * c.draw() - 1.0,
        ];
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 1.0 {
            continue;
        }
        if l > 0.0 {
            return v.map(|x| x / l);
        }
        return v;
    }
}

fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 { v.map(|x| x / l) } else { v }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|x| x * k)
}

/// A point of the emission shape: in the emitter frame's coordinates, or `true` with world coordinates
/// (shape 4, the ball around the world origin).
fn shape_local(def: &Definition, c: &mut dyn CDraws) -> ([f32; 3], bool) {
    let (r, w, h) = (def.emitradius, def.emitwidth, def.emitheight);
    let disc = |c: &mut dyn CDraws| loop {
        let x = 2.0 * r * c.draw() - r;
        let y = 2.0 * r * c.draw() - r;
        if x * x + y * y <= r * r {
            return (x, y);
        }
    };
    let local = match def.emitshape {
        0 => [0.0; 3],
        1 => {
            let u = c.draw();
            def.emitdir.map(|d| u * d)
        }
        2 => {
            let (x, y) = disc(c);
            [x, y, 0.0]
        }
        3 => {
            let x = (2.0 * c.draw() - 1.0) * w;
            let y = (2.0 * c.draw() - 1.0) * h;
            [x, y, 0.0]
        }
        4 => {
            return (
                loop {
                    let x = 2.0 * r * c.draw() - r;
                    let y = 2.0 * r * c.draw() - r;
                    let z = 2.0 * r * c.draw() - r;
                    if x * x + y * y + z * z <= r * r {
                        break [x, y, z];
                    }
                },
                true,
            );
        }
        5 => {
            let (x, y) = disc(c);
            [x, y, c.draw() * h]
        }
        6 => {
            let x = (2.0 * c.draw() - 1.0) * w;
            let y = (2.0 * c.draw() - 1.0) * h;
            let z = (2.0 * c.draw() - 1.0) * r;
            [x, y, z]
        }
        7 => {
            let a = (360.0 * c.draw()).to_radians();
            let z = c.draw() * h;
            [r * a.sin(), r * a.cos(), z]
        }
        // An unknown shape keeps an unspecified point (no shipped definition): the origin.
        _ => [0.0; 3],
    };
    (local, false)
}

/// A point of the emission shape, in world coordinates.
fn shape_point(def: &Definition, frame: &EmitterFrame, c: &mut dyn CDraws) -> [f32; 3] {
    match shape_local(def, c) {
        (p, true) => p,
        (p, false) => frame.point(p),
    }
}

/// Per channel (A, R, G, B): round(e + (s − e)·life), halves to even.
pub fn colour_at(start: u32, end: u32, life: f32) -> u32 {
    let mut out = 0u32;
    for shift in [24, 16, 8, 0] {
        let s = ((start >> shift) & 0xff) as f32;
        let e = ((end >> shift) & 0xff) as f32;
        let c = (e + (s - e) * life).round_ties_even().clamp(0.0, 255.0) as u32;
        out |= c << shift;
    }
    out
}

/// The value at life `life` of a size or height that is `start` at life 1 and `end` at life 0.
pub fn size_at(start: f32, end: f32, life: f32) -> f32 {
    let grow = start - end;
    end + life * grow
}

/// A drawn vertex of a particle: position, colour and texture coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleVertex {
    pub pos: [f32; 3],
    pub colour: u32,
    pub uv: [f32; 2],
}

/// A camera square: corners p − hR − hU, p − hR + hU, p + hR + hU, p + hR − hU with texture coordinates
/// (0, 0), (0, 1), (1, 1), (1, 0).
pub fn camera_square(
    p: [f32; 3],
    h: f32,
    colour: u32,
    right: [f32; 3],
    up: [f32; 3],
) -> Vec<ParticleVertex> {
    camera_square_corners(p, h, colour, right, up).to_vec()
}

/// The corners of [`camera_square`].
pub fn camera_square_corners(
    p: [f32; 3],
    h: f32,
    colour: u32,
    right: [f32; 3],
    up: [f32; 3],
) -> [ParticleVertex; 4] {
    let corner = |sr: f32, su: f32, uv: [f32; 2]| ParticleVertex {
        pos: std::array::from_fn(|i| p[i] + sr * h * right[i] + su * h * up[i]),
        colour,
        uv,
    };
    [
        corner(-1.0, -1.0, [0.0, 0.0]),
        corner(-1.0, 1.0, [0.0, 1.0]),
        corner(1.0, 1.0, [1.0, 1.0]),
        corner(1.0, -1.0, [1.0, 0.0]),
    ]
}

/// The draws of emitters as flat lists (performance phase 1c): the vertices of every polygon one after another, the
/// end of each polygon in that list, and the end of each draw in the polygon list. Cleared, not freed, between
/// frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleDraws {
    verts: Vec<ParticleVertex>,
    polys: Vec<u32>,
    draws: Vec<u32>,
}

impl ParticleDraws {
    pub fn clear(&mut self) {
        self.verts.clear();
        self.polys.clear();
        self.draws.clear();
    }

    /// The number of draws.
    pub fn len(&self) -> usize {
        self.draws.len()
    }

    pub fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }

    /// The polygons of draw `i`, each as its vertices.
    pub fn draw(&self, i: usize) -> impl Iterator<Item = &[ParticleVertex]> + '_ {
        let first = if i == 0 {
            0
        } else {
            self.draws[i - 1] as usize
        };
        (first..self.draws[i] as usize).map(move |k| {
            let start = if k == 0 {
                0
            } else {
                self.polys[k - 1] as usize
            };
            &self.verts[start..self.polys[k] as usize]
        })
    }

    /// The number of polygons made so far.
    fn polygon_count(&self) -> usize {
        self.polys.len()
    }

    fn polygon(&mut self, vertices: &[ParticleVertex]) {
        self.verts.extend_from_slice(vertices);
        self.polys.push(self.verts.len() as u32);
    }

    /// Ends a draw holding the polygons made since polygon `first` (none: no draw).
    fn draw_since(&mut self, first: usize) {
        if self.polys.len() > first {
            self.draws.push(self.polys.len() as u32);
        }
    }

    /// The polygons made since polygon `first` as draws of at most `n` polygons each (none: no draw).
    fn split_since(&mut self, first: usize, n: usize) {
        let mut k = first;
        while k < self.polys.len() {
            k = (k + n).min(self.polys.len());
            self.draws.push(k as u32);
        }
    }

    /// Appends draws given as lists of polygons.
    fn extend_nested(&mut self, draws: Vec<Vec<Vec<ParticleVertex>>>) {
        // A draw without polygons is left out (the drawing skips it).
        for d in draws.into_iter().filter(|d| !d.is_empty()) {
            for p in d {
                self.polygon(&p);
            }
            self.draws.push(self.polys.len() as u32);
        }
    }

    /// The draws as lists of polygons.
    pub fn nested(&self) -> Vec<Vec<Vec<ParticleVertex>>> {
        (0..self.len())
            .map(|i| self.draw(i).map(<[_]>::to_vec).collect())
            .collect()
    }
}

/// An oriented square: corners C + sY − sX, C − sY − sX, C − sY + sX, C + sY + sX with texture coordinates
/// (0, 1), (0, 0), (1, 0), (1, 1).
pub fn oriented_square(f: &EmitterFrame, s: f32, colour: u32) -> Vec<ParticleVertex> {
    oriented_square_corners(f, s, colour).to_vec()
}

/// The corners of [`oriented_square`].
pub fn oriented_square_corners(f: &EmitterFrame, s: f32, colour: u32) -> [ParticleVertex; 4] {
    let [x, y, _] = f.axes;
    let corner = |sy: f32, sx: f32, uv: [f32; 2]| ParticleVertex {
        pos: std::array::from_fn(|i| f.origin[i] + sy * s * y[i] + sx * s * x[i]),
        colour,
        uv,
    };
    [
        corner(1.0, -1.0, [0.0, 1.0]),
        corner(-1.0, -1.0, [0.0, 0.0]),
        corner(-1.0, 1.0, [1.0, 0.0]),
        corner(1.0, 1.0, [1.0, 1.0]),
    ]
}

/// The triangles of a ribbon of point pairs: pairs i and i + 1 give (first i, second i, second i + 1)
/// and (first i, second i + 1, first i + 1).
pub fn ribbon(pairs: &[(ParticleVertex, ParticleVertex)]) -> Vec<Vec<ParticleVertex>> {
    let mut tris = Vec::new();
    for w in pairs.windows(2) {
        let ((a0, b0), (a1, b1)) = (w[0], w[1]);
        tris.push(vec![a0, b0, b1]);
        tris.push(vec![a0, b1, a1]);
    }
    tris
}

/// The approximate arctangent of §9.6 in degrees.
fn approx_atan(r: f32) -> f32 {
    (r - 0.22629 * r * r * r) * 180.0 / std::f32::consts::PI
}

/// The beam's roll angle φ towards the camera.
fn beam_angle(cx: f32, cz: f32) -> f32 {
    if cx == 0.0 && cz == 0.0 {
        return 0.0;
    }
    let (ax, az) = (cx.abs(), cz.abs());
    let mut a = if az >= ax {
        approx_atan(ax / az)
    } else {
        90.0 - approx_atan(az / ax)
    };
    if cz < 0.0 {
        a = 180.0 - a;
    }
    if cx >= 0.0 {
        a = -a;
    }
    a
}

impl Emitter {
    /// A new emitter made at game time 0.
    pub fn new(def: Definition, detail: f32) -> Emitter {
        Emitter::created(def, detail, 0)
    }

    /// A new emitter made at game time `t_ms`: every slot empty, E = 0, except `magic`, `shock` and `ring`
    /// (E = the creation time) and `beam` (the creation time plus `delay`).
    pub fn created(def: Definition, detail: f32, t_ms: i64) -> Emitter {
        let n = def.ring(detail);
        let e_ms = match def.ptype {
            PType::Magic | PType::Shock | PType::Ring => t_ms,
            PType::Beam => t_ms + def.delay as i64,
            _ => 0,
        };
        let count = def.count;
        let drop_count = if def.ptype == PType::Rain {
            def.max_particles as i32
        } else {
            0
        };
        Emitter {
            def,
            slots: vec![Slot::default(); n],
            next: 0,
            e_ms,
            last_t: None,
            frame: None,
            last_origin: [0.0; 3],
            draining: false,
            untouched: 0,
            count,
            groups: Vec::new(),
            groups_made: false,
            drops: Vec::new(),
            drop_count,
            drop_loss_at: None,
            t_now: t_ms,
            detail,
            track: None,
            tex_height: 1.0,
            spawns: Vec::new(),
            read: None,
        }
    }

    /// The emitter's state for the particle trace record.
    pub fn trace_view(&self) -> TraceView {
        let spurt = self.def.ptype == PType::Spurt;
        TraceView {
            next_slot: self.next,
            e_ms: match self.def.ptype {
                PType::Spurt | PType::Rain | PType::Pad => None,
                _ => Some(self.e_ms),
            },
            last_t: self.last_t,
            last_pos: self.last_t.map(|_| self.last_origin),
            read: self.read,
            groups: (spurt && self.groups_made).then(|| {
                self.groups
                    .iter()
                    .map(|g| TraceGroup {
                        q: g.point,
                        d: g.dir,
                        expiry: g.expiry,
                        e_ms: g.e_ms,
                    })
                    .collect()
            }),
            particles: if spurt {
                self.slots
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.used)
                    .map(|(slot, s)| TraceParticle {
                        slot,
                        expiry: s.expiry,
                        half: s.base,
                        pos: s.pos,
                        vel: s.vel,
                    })
                    .collect()
            } else {
                Vec::new()
            },
        }
    }

    /// The emitter becomes active: it remembers T and the owner's position, so the movement of its next
    /// update counts from now.
    pub fn activate(&mut self, t_ms: i64, owner: Option<EmitterFrame>) {
        self.last_t = Some(t_ms);
        if let Some(f) = owner {
            self.last_origin = f.origin;
            self.frame = Some(f);
        }
        self.untouched = 0;
    }

    /// Whether a slot holds a live particle at the last update's time.
    fn slot_live(&self, s: &Slot) -> bool {
        match self.def.ptype {
            PType::Liquid | PType::Spurt => s.used && s.expiry > self.t_now,
            PType::Sparks => s.used && s.expiry >= self.t_now,
            _ => s.life > 0.0,
        }
    }

    /// Live particles, segments, beams, pads or drops.
    pub fn live(&self) -> usize {
        if self.def.ptype == PType::Rain {
            return self.used_drops();
        }
        self.slots.iter().filter(|s| self.slot_live(s)).count()
    }

    fn used_drops(&self) -> usize {
        ((self.drop_count.max(0) as f32 * self.detail).floor() as usize).min(self.drops.len())
    }

    /// One update. Returns true when the emitter has nothing left: the caller
    /// takes an emitter with owner that is not draining off the active list, and discards any other.
    pub fn update(&mut self, mut inp: UpdateIn<'_>) -> bool {
        if let Some(f) = inp.owner {
            self.frame = Some(f);
        }
        let origin = self.frame.map_or(self.last_origin, |f| f.origin);
        let m: [f32; 3] = if inp.owner.is_some() {
            std::array::from_fn(|k| origin[k] - self.last_origin[k])
        } else {
            [0.0; 3]
        };
        let delta = inp.t_ms - self.last_t.unwrap_or(inp.t_ms);
        self.read = Some((self.frame, m));
        self.last_t = Some(inp.t_ms);
        self.last_origin = origin;
        self.t_now = inp.t_ms;
        self.detail = inp.detail;
        self.track = inp.track;
        self.tex_height = inp.tex_height;
        let drained_none = |e: &Emitter| e.draining && e.live() == 0;
        // `neutral dump` §6.7: the update's draws are counted under its type's rule (an `object` emitter's
        // shape point has no family of its own in the record).
        let family = match self.def.ptype {
            PType::Fire => Some(fam::PART_FIRE),
            PType::Flame => Some(fam::PART_FLAME),
            PType::Gas => Some(fam::PART_GAS),
            PType::Liquid => Some(fam::PART_LIQUID),
            PType::Rain => Some(fam::PART_RAIN),
            PType::Sparks => Some(fam::PART_SPARKS),
            PType::Beam => Some(fam::PART_BEAM_JITTER),
            PType::Magic => Some(fam::PART_MAGIC),
            PType::Spurt => Some(fam::PART_SPURT),
            PType::Trail | PType::Shock | PType::Ring | PType::Pad | PType::Object => None,
        };
        let _f = family.map(vtm_platform::draws::family);
        match self.def.ptype {
            PType::Fire | PType::Flame | PType::Gas => {
                let moved = self.update_fire(&mut inp, m, delta);
                // §2.2 rev 7 / rev 12 (O for `fire` and `gas`): the update that reports nothing left is complete (its
                // turbulence direction drawn above); it is the first update that finds no particle live (its
                // single-precision life above 0) when it comes to move them.
                self.draining && moved == 0
            }
            PType::Trail => {
                // §2.3 rev 17 (D; O-c `ranged` t = 216 … 227): a trail update reports something left when any segment
                // had a life above 0 at its start, before the update's loss; the update that takes the last segment
                // to 0 still reports something left, and the emitter is discarded in the next update.
                let had = self.live() > 0;
                self.update_trail(&inp);
                self.draining && !had
            }
            PType::Liquid => {
                self.update_liquid(&mut inp);
                drained_none(self)
            }
            PType::Rain => self.update_rain(&mut inp),
            PType::Sparks => {
                self.update_sparks(&mut inp, m, delta);
                drained_none(self)
            }
            PType::Shock | PType::Ring => {
                self.update_shock(&inp);
                self.def.ptype == PType::Shock && self.live() == 0
            }
            PType::Pad => self.update_pad(&inp),
            PType::Beam => {
                if inp.owner.is_none() {
                    return true;
                }
                self.update_beam(&mut inp);
                false
            }
            PType::Magic => {
                // §9.7 rev 19 (D; O `c1/c1_disc_london` t = 890): "live" is read at the start of the update, before its
                // decrements, so the update that takes the last life to 0 still reports something left and the
                // draining emitter is discarded in the next update.
                let had = self.live() > 0;
                self.update_magic(&mut inp);
                self.draining && !had
            }
            PType::Spurt => {
                self.update_spurt(&mut inp);
                drained_none(self)
            }
            PType::Object => {
                if inp.owner.is_none() {
                    return true;
                }
                self.update_object(&mut inp);
                false
            }
        }
    }

    fn take_slot(&mut self) -> Option<usize> {
        if self.slots.is_empty() {
            return None;
        }
        let i = self.next % self.slots.len();
        self.next = (i + 1) % self.slots.len();
        Some(i)
    }

    /// The emission catch-up of §4.2 / §9.0: false when E is later than T; E raised to T − lifespan. Rev 5: while T
    /// is below `lifespan` E is not raised (a new emitter emits from E = 0 up to T, no wrap-around).
    fn catch_up(&mut self, t: i64) -> bool {
        if self.e_ms > t {
            return false;
        }
        self.e_ms = self.e_ms.max(t - self.def.lifespan as i64);
        true
    }

    /// `fire`, `flame` and `gas`. Returns the number of particles the update moved and faded: those
    /// whose life was above 0 before its own fading, the live particles of the "nothing left" test.
    fn update_fire(&mut self, inp: &mut UpdateIn<'_>, m: [f32; 3], delta: i64) -> usize {
        let ptype = self.def.ptype;
        let fire = ptype == PType::Fire;
        let gas = ptype == PType::Gas;
        let t = inp.t_ms;
        let c = &mut *inp.c;
        let s = &mut *inp.s;
        if inp.owner.is_some() && inp.in_world && !self.draining && self.catch_up(t) {
            let lifespan = self.def.lifespan;
            let interval = (self.def.birthrate / inp.detail.max(0.1)).floor() as i64;
            let frame = self.frame.expect("owner frame");
            while self.e_ms < t {
                // §4.3 rev 12: the age (T − E) · 0.001 rounded to a single.
                let age = single_secs(t - self.e_ms);
                let d = &self.def;
                let shape = shape_point(d, &frame, c);
                let valid = delta > 0;
                let k = if valid {
                    ((t - self.e_ms) as f32 / 1000.0 * 1000.0) / delta as f32
                } else {
                    0.0
                };
                let spawn: [f32; 3] = std::array::from_fn(|i| shape[i] - k * m[i]);
                let _variant = s.next_s() % 4;
                let base = d.startsize + c.draw() * 0.25 * d.startsize;
                let (pos, vel, origin, life_ms) = if gas {
                    // §9.1: distance (C), direction, speed (C), lifetime (C).
                    let dist = between(d.mindist, d.maxdist, c.draw());
                    let e = random_direction(c);
                    let speed = between(d.minspeed, d.maxspeed, c.draw());
                    let life_ms = lifespan + (c.draw() * 1000.0).floor();
                    (
                        std::array::from_fn(|i| spawn[i] + dist * e[i]),
                        e.map(|x| speed * x),
                        [spawn[0], spawn[1]],
                        life_ms,
                    )
                } else if fire {
                    let life_ms = lifespan + (s.next_s() % 1000) as f32;
                    let u = s.unit();
                    let dist = d.mindist + (d.maxdist - d.mindist) * u;
                    let e = random_direction(c);
                    let speed = d.minspeed + (d.maxspeed - d.minspeed) * c.draw();
                    (
                        std::array::from_fn(|i| spawn[i] + dist * e[i]),
                        e.map(|x| speed * x),
                        [spawn[0], spawn[1]],
                        life_ms,
                    )
                } else {
                    let f: [f32; 3] = std::array::from_fn(|_| 1.0 - 0.5 / 2.0 + 0.5 * c.draw());
                    let v = [
                        d.velocity[0] * f[0],
                        d.velocity[1] * f[1],
                        d.velocity[2] * f[2],
                    ];
                    (spawn, frame.dir(v), [spawn[0], spawn[1]], lifespan)
                };
                let (life, fade) = birth_life(t - self.e_ms, life_ms);
                let pos: [f32; 3] = std::array::from_fn(|i| pos[i] + age * vel[i]);
                let jitter = (s.next_s() % 20) as i64;
                if let Some(slot) = self.take_slot() {
                    self.slots[slot] = Slot {
                        life,
                        pos,
                        vel,
                        origin,
                        base,
                        fade,
                        valid,
                        used: true,
                        ..Slot::default()
                    };
                }
                self.e_ms += interval + jitter;
            }
        }
        // §4.4 / §9.1: motion and fading; rev 12: dt is the frame's game time step in ms × 0.001 as a single.
        let dt = single_secs((f64::from(inp.dt) * 1000.0).round() as i64);
        let d = &self.def;
        let mut g = if d.gravity != 0.0 {
            [0.0, 0.0, -d.gravity * dt]
        } else {
            [0.0; 3]
        };
        if d.turbulence != 0.0 {
            let _f = vtm_platform::draws::family(if ptype == PType::Gas {
                fam::PART_GAS_TURBULENCE
            } else {
                fam::PART_FIRE_TURBULENCE
            });
            let tv = random_direction(c);
            let tt = tv.map(|x| d.turbulence * dt * x);
            g = if ptype == PType::Flame {
                tt
            } else {
                std::array::from_fn(|i| g[i] + tt[i])
            };
        }
        let per = if gas { 1000.0 } else { 100.0 };
        let k = if d.drag != 0.0 {
            1.0 - d.drag * dt / per
        } else {
            1.0
        };
        let growth = d.growthrate;
        let mut moved = 0;
        for p in self.slots.iter_mut().filter(|p| p.life > 0.0) {
            moved += 1;
            for ((v, x), gi) in p.vel.iter_mut().zip(p.pos.iter_mut()).zip(g) {
                *v = (*v + gi) * k;
                *x += *v * dt;
            }
            if fire {
                p.vel[0] -= (p.pos[0] - p.origin[0]) * dt;
                p.vel[1] -= (p.pos[1] - p.origin[1]) * dt;
            }
            if gas {
                p.base = (p.base + growth * dt).max(0.0);
            }
            p.life = faded_life(p.life, p.fade, dt);
        }
        moved
    }

    fn update_trail(&mut self, inp: &UpdateIn<'_>) {
        let t = inp.t_ms;
        let always = self.def.flags & FLAG_ALWAYS != 0;
        if !self.draining
            && inp.owner.is_some()
            && self.e_ms < t
            && (always || inp.attacking)
            && let Some(frame) = self.frame
        {
            let (a, b) = (frame.point(self.def.startpos), frame.point(self.def.endpos));
            if let Some(slot) = self.take_slot() {
                self.slots[slot] = Slot {
                    life: 1.0,
                    pos: a,
                    vel: b,
                    valid: true,
                    used: true,
                    ..Slot::default()
                };
            }
            self.e_ms = t + (self.def.birthrate * inp.detail).floor() as i64;
        }
        let loss = inp.dt / (self.def.lifespan / 1000.0);
        for sg in self.slots.iter_mut().filter(|s| s.life > 0.0) {
            sg.life = (sg.life - loss).max(0.0);
        }
    }

    /// `liquid`.
    fn update_liquid(&mut self, inp: &mut UpdateIn<'_>) {
        let t = inp.t_ms;
        let c = &mut *inp.c;
        let s = &mut *inp.s;
        let d = self.def.clone();
        let init = |frame: &EmitterFrame, c: &mut dyn CDraws, s: &mut dyn SDraws| {
            let v = normalise([
                2.0 * s.unit() - 1.0,
                2.0 * s.unit() - 1.0,
                2.0 * s.unit() - 1.0,
            ]);
            let y = normalise(frame.axes[1]);
            let g = normalise(std::array::from_fn(|i| (1.0 - d.cohesion) * v[i] + y[i]));
            let offset: [f32; 3] =
                std::array::from_fn(|i| (d.mindist + s.unit() * (d.maxdist - d.mindist)) * g[i]);
            let speed = d.minspeed + c.draw() * (d.maxspeed - d.minspeed);
            let remaining =
                d.mingroup + (s.unit() * (d.maxgroup - d.mingroup) as f32).floor() as i32;
            Group {
                offset,
                velocity: scale(g, speed),
                remaining,
                ..Group::default()
            }
        };
        if let Some(frame) = self.frame
            && inp.owner.is_some()
        {
            if !self.groups_made {
                self.groups_made = true;
                self.groups = (0..d.numgroups.max(0))
                    .map(|_| init(&frame, c, s))
                    .collect();
            }
            // A decision value below `groupcohesion` emits; a value ≤ 0 would never emit and the original would
            // not leave the loop (no shipped definition): no emission here.
            if !self.draining
                && !self.groups.is_empty()
                && d.groupcohesion > 0.0
                && self.catch_up(t)
            {
                let interval = (d.birthrate / inp.detail.max(0.1)).floor() as i64;
                while self.e_ms < t {
                    let mut g = LIQUID_CURSOR.with(Cell::get);
                    if g >= self.groups.len() {
                        g = 0;
                    }
                    if self.groups[g].remaining == 0 {
                        self.groups[g] = init(&frame, c, s);
                    }
                    let u = unit_of(s.next_s2());
                    if u < d.groupcohesion {
                        let _variant = s.next_s() % 4;
                        let expiry = self.e_ms + d.lifespan as i64 + i64::from(s.next_s() % 1000);
                        let _size = c.draw() * 0.0;
                        let jitter = i64::from(s.next_s() % 20);
                        let grp = self.groups[g];
                        if let Some(slot) = self.take_slot() {
                            self.slots[slot] = Slot {
                                pos: add(frame.origin, grp.offset),
                                vel: grp.velocity,
                                base: d.startsize,
                                expiry,
                                used: true,
                                valid: true,
                                life: 1.0,
                                ..Slot::default()
                            };
                        }
                        self.groups[g].remaining -= 1;
                        self.e_ms += interval + jitter;
                    }
                    LIQUID_CURSOR.with(|k| k.set((g + 1) % self.groups.len()));
                }
            }
        }
        let dt = inp.dt;
        for p in self.slots.iter_mut().filter(|p| p.used && p.expiry > t) {
            p.vel[2] -= d.gravity * dt;
            for (x, v) in p.pos.iter_mut().zip(p.vel) {
                *x += v * dt;
            }
        }
    }

    /// The creation draws of a `rain` emitter: the positions of all `maxparticles` drops around
    /// the world origin, three C draws each, made when the emitter is created (when its thing is made), not at its
    /// first update; the initial wobble is implementation-defined, recommended (0, 0). Nothing for another type or
    /// when the drops are made already.
    pub fn make_drops(&mut self, c: &mut dyn CDraws) {
        if self.def.ptype != PType::Rain || !self.drops.is_empty() || self.drop_count <= 0 {
            return;
        }
        // `neutral dump` §6.7: the creation draws count under the type's family, wherever they are made.
        let _f = vtm_platform::draws::family(fam::PART_RAIN);
        let sz = self.def.startsize;
        self.drops = (0..self.drop_count)
            .map(|_| Drop {
                pos: [
                    (2.0 * c.draw() - 1.0) * sz,
                    (2.0 * c.draw() - 1.0) * sz,
                    (2.0 * c.draw() - 1.0) * sz,
                ],
                wobble: [0.0; 2],
            })
            .collect();
    }

    /// `rain`. Returns nothing left.
    fn update_rain(&mut self, inp: &mut UpdateIn<'_>) -> bool {
        let d = self.def.clone();
        // An emitter not made by a thing's creation (a scene file's thing) makes its drops at its first update.
        self.make_drops(&mut *inp.c);
        let c = &mut *inp.c;
        let dt = inp.dt;
        let t = inp.t_ms;
        let used = self.used_drops();
        if d.turbulence * dt != 0.0 {
            for drop in &mut self.drops[..used] {
                let (a, b) = (c.draw(), c.draw());
                drop.wobble[0] += (2.0 * a - 1.0) * d.turbulence * dt;
                drop.wobble[1] += (2.0 * b - 1.0) * d.turbulence * dt;
                for w in &mut drop.wobble {
                    if w.abs() > d.velocityvar {
                        *w = 0.0;
                    }
                }
                drop.pos[0] += drop.wobble[0] * dt;
                drop.pos[1] += drop.wobble[1] * dt;
            }
        }
        if self.draining {
            let step = (d.birthrate / inp.detail.max(0.1)).floor() as i64;
            let at = *self.drop_loss_at.get_or_insert(t + step);
            let mut at = at;
            while at <= t && self.drop_count > 0 && step > 0 {
                self.drop_count -= 1;
                at += step;
            }
            self.drop_loss_at = Some(at);
            if self.drop_count <= 0 {
                return true;
            }
        }
        let used = self.used_drops();
        let edge = d.startsize;
        let lo: [f32; 3] = std::array::from_fn(|i| inp.camera[i] - edge / 2.0);
        let hi: [f32; 3] = std::array::from_fn(|i| inp.camera[i] + edge / 2.0);
        for drop in &mut self.drops[..used] {
            for i in 0..3 {
                let mut x = drop.pos[i] + d.velocity[i] * dt;
                if edge > 0.0 {
                    if x > hi[i] {
                        x = lo[i] + (x - lo[i]).rem_euclid(edge);
                    } else if x < lo[i] {
                        x = hi[i] - (hi[i] - x).rem_euclid(edge);
                    }
                }
                drop.pos[i] = x;
            }
        }
        false
    }

    /// `sparks`.
    fn update_sparks(&mut self, inp: &mut UpdateIn<'_>, m: [f32; 3], delta: i64) {
        let t = inp.t_ms;
        let d = self.def.clone();
        let c = &mut *inp.c;
        let s = &mut *inp.s;
        if !self.draining
            && let Some(frame) = self.frame
            && inp.owner.is_some()
            && self.catch_up(t)
        {
            while self.e_ms < t {
                let age = (t - self.e_ms) as f32 / 1000.0;
                let valid = delta > 0;
                let shape = shape_point(&d, &frame, c);
                let k = if valid {
                    (age * 1000.0) / delta as f32
                } else {
                    0.0
                };
                let at: [f32; 3] = std::array::from_fn(|i| shape[i] - k * m[i]);
                let n = (c.draw() * d.count as f32).floor() as i32 + 1;
                for _ in 0..n.max(0) {
                    let half = d.minstartsize + c.draw() * (d.maxstartsize - d.minstartsize);
                    let speed = c.draw() * d.velocityvar;
                    let e = random_direction(c);
                    let vel = add(scale(e, speed), d.velocity);
                    let colour = colour_at(d.startcolormax, d.startcolormin, c.draw());
                    if let Some(slot) = self.take_slot() {
                        self.slots[slot] = Slot {
                            pos: add(at, scale(vel, age)),
                            vel,
                            base: half,
                            expiry: t + d.lifespan as i64,
                            colour,
                            used: true,
                            valid,
                            life: 1.0,
                            ..Slot::default()
                        };
                    }
                }
                let x = s.next_s();
                let span = (d.maxbirthrate - d.minbirthrate) as i64;
                // Equal bounds: the spec's division by zero is implementation-defined; E += minbirthrate.
                let extra = if span > 0 { i64::from(x) % span } else { 0 };
                self.e_ms += d.minbirthrate as i64 + extra;
            }
        }
        let dt = inp.dt;
        for p in self.slots.iter_mut().filter(|p| p.used && p.expiry >= t) {
            p.vel[2] -= d.gravity * dt;
            for (x, v) in p.pos.iter_mut().zip(p.vel) {
                *x += v * dt;
            }
        }
    }

    /// `shock` and `ring`.
    fn update_shock(&mut self, inp: &UpdateIn<'_>) {
        let t = inp.t_ms;
        let d = self.def.clone();
        if inp.owner.is_some()
            && !self.draining
            && self.count != 0
            && self.e_ms <= t
            && let Some(frame) = self.frame
        {
            while self.e_ms <= t {
                let pf = if d.ptype == PType::Ring && d.flags & FLAG_ALWAYS != 0 {
                    EmitterFrame::at([0.0, 0.0, 1.0])
                } else {
                    EmitterFrame {
                        axes: frame.axes,
                        origin: add(frame.origin, [0.0, 0.0, 1.0]),
                    }
                };
                if let Some(slot) = self.take_slot() {
                    self.slots[slot] = Slot {
                        life: 1.0,
                        fade: 1000.0 / d.lifespan,
                        base: d.startsize,
                        frame: Some(pf),
                        used: true,
                        valid: true,
                        ..Slot::default()
                    };
                }
                if self.count > 0 {
                    self.count -= 1;
                }
                self.e_ms += d.birthrate as i64;
                if d.birthrate <= 0.0 {
                    break;
                }
            }
        }
        let dt = inp.dt;
        let turn = d.rotvel.map(|a| a * dt);
        for p in self.slots.iter_mut().filter(|p| p.life > 0.0) {
            p.life -= p.fade * dt;
            if p.life < 0.0 {
                p.life = 0.0;
                continue;
            }
            if let Some(f) = p.frame.as_mut() {
                *f = f.turned(turn);
            }
            p.base += d.growthrate * dt;
        }
    }

    /// `pad`. Returns nothing left.
    fn update_pad(&mut self, inp: &UpdateIn<'_>) -> bool {
        let d = self.def.clone();
        if self.count != 0
            && !self.draining
            && let Some(frame) = self.frame
        {
            for _ in 0..self.count.max(0) {
                if let Some(slot) = self.take_slot() {
                    self.slots[slot] = Slot {
                        life: 0.0,
                        fade: 1000.0 / d.lifespan,
                        base: d.startsize,
                        frame: Some(EmitterFrame {
                            axes: frame.axes,
                            origin: add(frame.origin, [0.0, 0.0, 1.0]),
                        }),
                        used: true,
                        valid: true,
                        ..Slot::default()
                    };
                }
            }
            self.count = 0;
        }
        let dt = inp.dt;
        let turn = d.rotvel.map(|a| a * dt);
        let origin = self.frame.map(|f| add(f.origin, [0.0, 0.0, 1.0]));
        let mut any = false;
        let draining = self.draining;
        for p in self.slots.iter_mut().filter(|p| p.used) {
            let updated = if draining {
                p.life = (p.life - p.fade * dt).max(0.0);
                p.life != 0.0
            } else {
                p.life = (p.life + p.fade * dt).min(1.0);
                true
            };
            if !updated {
                continue;
            }
            any = true;
            if let Some(f) = p.frame.as_mut() {
                *f = f.turned(turn);
                if let Some(o) = origin {
                    f.origin = o;
                }
            }
            p.base = size_at(d.startsize, d.endsize, p.life);
        }
        !any
    }

    /// `beam`, with an owner.
    fn update_beam(&mut self, inp: &mut UpdateIn<'_>) {
        let t = inp.t_ms;
        let d = self.def.clone();
        let c = &mut *inp.c;
        let ends = self.frame.map(|f| f.origin).zip(inp.track);
        let len = ends.map(|(q, p)| {
            let v: [f32; 3] = std::array::from_fn(|i| p[i] - q[i]);
            dot(v, v).sqrt()
        });
        if let Some(len) = len
            && !self.draining
            && (d.count == 0 || self.count > 0)
            && self.catch_up(t)
            && self.e_ms < t
            && len > 0.0
        {
            let n = ((len / d.size).ceil() as usize).max(2);
            if let Some(slot) = self.take_slot() {
                self.slots[slot] = Slot {
                    life: 1.0,
                    used: true,
                    valid: true,
                    beam: Some(Box::new(Beam {
                        n,
                        width: d.startsize,
                        scroll: 0.0,
                        refresh: i64::MIN,
                        jitter: vec![0.0; n],
                        roll: 0.0,
                        last_len: len,
                    })),
                    ..Slot::default()
                };
            }
            self.e_ms = t + d.birthrate as i64;
            if d.count != 0 {
                self.count -= 1;
            }
        }
        let dt = inp.dt;
        let h = inp.tex_height;
        for p in self.slots.iter_mut().filter(|p| p.life > 0.0) {
            let life = p.life;
            let Some(b) = p.beam.as_mut() else { continue };
            if t >= b.refresh {
                b.refresh = t + d.updaterate as i64;
                let amp = c.draw() * 2.0 * d.turbulence;
                if d.sinus {
                    let half = b.last_len / 2.0;
                    let k = if half != 0.0 {
                        (1.0 - (amp - half).abs() / half) * d.turbulence
                    } else {
                        0.0
                    };
                    for (i, j) in b.jitter.iter_mut().enumerate() {
                        *j = k * trig::sin((amp + i as f32 * d.size) * d.frequency);
                    }
                } else {
                    let n = b.jitter.len();
                    for i in 0..n {
                        b.jitter[i] = if i == 0 || i + 1 == n {
                            0.0
                        } else {
                            c.draw() * 2.0 * d.turbulence - d.turbulence
                        };
                    }
                }
                b.roll = c.draw() * 360.0;
                b.width = size_at(d.startsize, d.endsize, life);
            }
            b.scroll -= d.texturerate * dt;
            if b.scroll < 0.0 && h > 0.0 {
                let q = (b.scroll / h).trunc();
                b.scroll += h * (1.0 - q);
            }
            if let Some(len) = len {
                b.last_len = len;
            }
            p.life = life - dt / (d.lifespan / 1000.0);
        }
    }

    /// `magic`.
    fn update_magic(&mut self, inp: &mut UpdateIn<'_>) {
        let t = inp.t_ms;
        let d = self.def.clone();
        let c = &mut *inp.c;
        if !self.draining
            && let Some(frame) = self.frame
            && self.catch_up(t)
        {
            while self.e_ms < t {
                let a = (t - self.e_ms) as f32 / 1000.0;
                let centre = add(frame.origin, scale(d.velocity, a));
                let radius = d.minradius + c.draw() * (d.maxradius - d.minradius);
                let angle = c.draw() * 360.0;
                let omega = d.minspeed + c.draw() * (d.maxspeed - d.minspeed);
                let growth = d.mingrowth + c.draw() * (d.maxgrowth - d.mingrowth);
                let u = c.draw();
                let colour = colour_at(d.startcolormax, d.startcolor, u);
                let colour_end = colour_at(d.endcolormax, d.endcolor, u);
                if let Some(slot) = self.take_slot() {
                    self.slots[slot] = Slot {
                        life: 1.0,
                        pos: centre,
                        vel: frame.axes[0],
                        radius,
                        angle,
                        omega,
                        growth,
                        colour,
                        colour_end,
                        used: true,
                        valid: true,
                        ..Slot::default()
                    };
                }
                let step = (d.minbirthrate + c.draw() * (d.maxbirthrate - d.minbirthrate)).floor();
                self.e_ms += step as i64;
                if step <= 0.0 {
                    break;
                }
            }
        }
        let dt = inp.dt;
        for p in self.slots.iter_mut().filter(|p| p.life > 0.0) {
            p.pos = add(p.pos, scale(d.velocity, dt));
            p.angle += p.omega * dt;
            p.radius += p.growth * dt;
            p.life -= dt * 1000.0 / d.lifespan;
        }
    }

    /// `spurt`.
    fn update_spurt(&mut self, inp: &mut UpdateIn<'_>) {
        let t = inp.t_ms;
        let d = self.def.clone();
        let c = &mut *inp.c;
        let init = |frame: &EmitterFrame, c: &mut dyn CDraws, first: bool| {
            // The point is kept in the emitter frame's coordinates. Rev 4: the ball point of shape
            // 4 is a world point around the world origin; that world point is expressed in the frame of this
            // moment (so the group emits from around the world origin and then follows the owner rigidly).
            let (q, world) = shape_local(&d, c);
            let q = if world { frame.local(q) } else { q };
            let e = random_direction(c);
            let dir = normalise(add(d.velocity, scale(e, d.velocityvar)));
            let expiry = if first {
                t + (c.draw() * d.maxgroup as f32).floor() as i64
            } else {
                t + (d.mingroup as f32 + c.draw() * (d.maxgroup - d.mingroup) as f32).floor() as i64
            };
            Group {
                point: q,
                dir,
                expiry,
                e_ms: t,
                ..Group::default()
            }
        };
        if let Some(frame) = self.frame
            && inp.owner.is_some()
        {
            if !self.groups_made {
                self.groups_made = true;
                self.groups = (0..d.numgroups.max(0))
                    .map(|_| init(&frame, c, true))
                    .collect();
            }
            if !self.draining {
                // Rev 4: T, E and the expiries are unsigned 32-bit millisecond counts. While
                // T < lifespan the catch-up start T − lifespan wraps to a value later than T, so the group emits
                // nothing in that update.
                let life = d.lifespan as i64 as u32;
                let tu = t as u32;
                for g in 0..self.groups.len() {
                    if (self.groups[g].expiry as u32) <= tu {
                        self.groups[g] = init(&frame, c, false);
                    }
                    let mut e = self.groups[g].e_ms as u32;
                    if tu.wrapping_sub(e) > life {
                        e = tu.wrapping_sub(life);
                    }
                    let grp = self.groups[g];
                    while e < tu {
                        let half = d.minstartsize + c.draw() * (d.maxstartsize - d.minstartsize);
                        let speed = d.minspeed + c.draw() * (d.maxspeed - d.minspeed);
                        let vel = scale(frame.dir(grp.dir), speed);
                        if let Some(slot) = self.take_slot() {
                            self.slots[slot] = Slot {
                                pos: frame.point(grp.point),
                                vel,
                                base: half,
                                expiry: i64::from(e.wrapping_add(life)),
                                used: true,
                                valid: true,
                                life: 1.0,
                                ..Slot::default()
                            };
                        }
                        let step =
                            (d.minbirthrate + c.draw() * (d.maxbirthrate - d.minbirthrate)).floor();
                        e = e.wrapping_add(step as i64 as u32);
                        if step <= 0.0 {
                            break;
                        }
                    }
                    self.groups[g].e_ms = i64::from(e);
                }
            }
        }
        let dt = inp.dt;
        for p in self.slots.iter_mut().filter(|p| p.used && p.expiry > t) {
            p.vel[2] -= d.gravity * dt;
            for (x, v) in p.pos.iter_mut().zip(p.vel) {
                *x += v * dt;
            }
        }
    }

    /// `object`, with an owner: the things to create are left in [`Emitter::spawns`]; the caller creates
    /// them (and stops at the first that cannot be created).
    fn update_object(&mut self, inp: &mut UpdateIn<'_>) {
        let t = inp.t_ms;
        let d = self.def.clone();
        if d.template.is_empty() || !inp.in_world || self.draining {
            return;
        }
        let Some(frame) = self.frame else { return };
        if !self.catch_up(t) {
            return;
        }
        while self.e_ms < t {
            let pos = shape_point(&d, &frame, inp.c);
            self.spawns.push(Spawn {
                template: d.template.clone(),
                pos,
                axes: frame.axes,
                lifespan: d.lifespan,
            });
            self.e_ms += d.birthrate as i64;
            if d.birthrate <= 0.0 {
                break;
            }
        }
    }

    /// The emitter's draws: each draw is a list of polygons (quads, or triangles of a
    /// ribbon). `right` and `up` are the camera's axes, `eye` its position (beams face it).
    pub fn draw(&self, right: [f32; 3], up: [f32; 3]) -> Vec<Vec<Vec<ParticleVertex>>> {
        self.draw_from(right, up, [0.0; 3])
    }

    /// [`Emitter::draw_from`] appended to `out` (the camera-facing and oriented square types without a list of their
    /// own; performance phase 1c).
    pub fn draw_into(&self, right: [f32; 3], up: [f32; 3], eye: [f32; 3], out: &mut ParticleDraws) {
        if self.def.flags & FLAG_HIDDEN != 0
            && matches!(self.def.ptype, PType::Trail | PType::Magic | PType::Ring)
        {
            return;
        }
        let d = &self.def;
        let first = out.polygon_count();
        match d.ptype {
            PType::Fire | PType::Flame | PType::Gas => {
                for p in self.slots.iter().filter(|p| p.life > 0.0 && p.valid) {
                    let h = match d.ptype {
                        PType::Fire => p.base * p.life,
                        PType::Gas => p.base,
                        _ => size_at(d.startsize, d.endsize, p.life),
                    };
                    out.polygon(&camera_square_corners(
                        p.pos,
                        h,
                        colour_at(d.startcolor, d.endcolor, p.life),
                        right,
                        up,
                    ));
                }
                out.split_since(first, MAX_QUADS_PER_DRAW);
            }
            PType::Liquid | PType::Spurt | PType::Sparks => {
                for p in self.slots.iter().filter(|p| self.slot_live(p) && p.valid) {
                    let colour = if d.ptype == PType::Sparks {
                        p.colour
                    } else {
                        d.startcolor
                    };
                    out.polygon(&camera_square_corners(p.pos, p.base, colour, right, up));
                }
                if d.ptype == PType::Spurt {
                    out.split_since(first, MAX_QUADS_PER_DRAW);
                } else {
                    out.draw_since(first);
                }
            }
            PType::Magic => {
                for p in self.slots.iter().filter(|p| p.life > 0.0) {
                    let (s, c) = trig::sin_cos(p.angle);
                    let a = p.vel;
                    let turned = [a[0] * c - a[1] * s, a[0] * s + a[1] * c, a[2]];
                    let centre = add(p.pos, scale(turned, p.radius));
                    out.polygon(&camera_square_corners(
                        centre,
                        size_at(d.startsize, d.endsize, p.life),
                        colour_at(p.colour, p.colour_end, p.life),
                        right,
                        up,
                    ));
                }
                out.draw_since(first);
            }
            PType::Shock | PType::Pad => {
                for p in self.slots.iter().filter(|p| p.life > 0.0) {
                    if let Some(f) = p.frame {
                        out.polygon(&oriented_square_corners(
                            &f,
                            p.base,
                            colour_at(d.startcolor, d.endcolor, p.life),
                        ));
                    }
                }
                out.draw_since(first);
            }
            PType::Rain if d.length == 0.0 => {
                let used = self.used_drops();
                let colour = d.startcolor;
                for p in &self.drops[..used] {
                    out.polygon(&camera_square_corners(p.pos, d.width, colour, right, up));
                }
                out.split_since(first, MAX_QUADS_PER_DRAW);
            }
            _ => out.extend_nested(self.draw_from(right, up, eye)),
        }
    }

    /// [`Emitter::draw`] with the camera position.
    pub fn draw_from(
        &self,
        right: [f32; 3],
        up: [f32; 3],
        eye: [f32; 3],
    ) -> Vec<Vec<Vec<ParticleVertex>>> {
        if self.def.flags & FLAG_HIDDEN != 0
            && matches!(self.def.ptype, PType::Trail | PType::Magic | PType::Ring)
        {
            return Vec::new();
        }
        let d = &self.def;
        let split = |quads: Vec<Vec<ParticleVertex>>, n: usize| -> Vec<Vec<Vec<ParticleVertex>>> {
            if quads.is_empty() {
                Vec::new()
            } else {
                quads.chunks(n).map(<[_]>::to_vec).collect()
            }
        };
        match d.ptype {
            PType::Fire | PType::Flame | PType::Gas => {
                let quads: Vec<Vec<ParticleVertex>> = self
                    .slots
                    .iter()
                    .filter(|p| p.life > 0.0 && p.valid)
                    .map(|p| {
                        let h = match d.ptype {
                            PType::Fire => p.base * p.life,
                            PType::Gas => p.base,
                            _ => size_at(d.startsize, d.endsize, p.life),
                        };
                        camera_square(
                            p.pos,
                            h,
                            colour_at(d.startcolor, d.endcolor, p.life),
                            right,
                            up,
                        )
                    })
                    .collect();
                split(quads, MAX_QUADS_PER_DRAW)
            }
            PType::Liquid | PType::Spurt | PType::Sparks => {
                let quads: Vec<Vec<ParticleVertex>> = self
                    .slots
                    .iter()
                    .filter(|p| self.slot_live(p) && p.valid)
                    .map(|p| {
                        let colour = if d.ptype == PType::Sparks {
                            p.colour
                        } else {
                            d.startcolor
                        };
                        camera_square(p.pos, p.base, colour, right, up)
                    })
                    .collect();
                if d.ptype == PType::Spurt {
                    split(quads, MAX_QUADS_PER_DRAW)
                } else if quads.is_empty() {
                    Vec::new()
                } else {
                    vec![quads]
                }
            }
            PType::Magic => {
                let quads: Vec<Vec<ParticleVertex>> = self
                    .slots
                    .iter()
                    .filter(|p| p.life > 0.0)
                    .map(|p| {
                        let (s, c) = trig::sin_cos(p.angle);
                        let a = p.vel;
                        let turned = [a[0] * c - a[1] * s, a[0] * s + a[1] * c, a[2]];
                        let centre = add(p.pos, scale(turned, p.radius));
                        camera_square(
                            centre,
                            size_at(d.startsize, d.endsize, p.life),
                            colour_at(p.colour, p.colour_end, p.life),
                            right,
                            up,
                        )
                    })
                    .collect();
                if quads.is_empty() {
                    Vec::new()
                } else {
                    vec![quads]
                }
            }
            PType::Shock | PType::Pad => {
                let quads: Vec<Vec<ParticleVertex>> = self
                    .slots
                    .iter()
                    .filter(|p| p.life > 0.0)
                    .filter_map(|p| {
                        let f = p.frame?;
                        Some(oriented_square(
                            &f,
                            p.base,
                            colour_at(d.startcolor, d.endcolor, p.life),
                        ))
                    })
                    .collect();
                if quads.is_empty() {
                    Vec::new()
                } else {
                    vec![quads]
                }
            }
            PType::Ring => self.draw_rings(),
            PType::Beam => self.draw_beams(eye),
            PType::Rain => {
                let used = self.used_drops();
                let colour = d.startcolor;
                if d.length == 0.0 {
                    let quads = self.drops[..used]
                        .iter()
                        .map(|p| camera_square(p.pos, d.width, colour, right, up))
                        .collect();
                    split(quads, MAX_QUADS_PER_DRAW)
                } else {
                    let quads = self.drops[..used]
                        .iter()
                        .map(|p| {
                            let w = scale(right, d.width);
                            let l = scale(d.velocity, d.length);
                            let v =
                                |pos: [f32; 3], uv: [f32; 2]| ParticleVertex { pos, colour, uv };
                            vec![
                                v(p.pos, [0.0, 0.0]),
                                v(add(p.pos, w), [1.0, 0.0]),
                                v(add(add(p.pos, l), w), [1.0, 1.0]),
                                v(add(p.pos, l), [0.0, 1.0]),
                            ]
                        })
                        .collect();
                    split(quads, MAX_STREAKS_PER_DRAW)
                }
            }
            PType::Trail => {
                let n = self.slots.len();
                if n == 0 {
                    return Vec::new();
                }
                // Oldest first: from the slot after the newest round the ring.
                let segs: Vec<&Slot> = (0..n)
                    .map(|k| &self.slots[(self.next + k) % n])
                    .filter(|s| s.life > 0.0)
                    .collect();
                if segs.len() < 2 {
                    return Vec::new();
                }
                let pairs: Vec<(ParticleVertex, ParticleVertex)> = segs
                    .iter()
                    .map(|s| {
                        let colour = colour_at(d.startcolor, d.endcolor, s.life);
                        (
                            ParticleVertex {
                                pos: s.pos,
                                colour,
                                uv: [0.0, s.life],
                            },
                            ParticleVertex {
                                pos: s.vel,
                                colour,
                                uv: [1.0, s.life],
                            },
                        )
                    })
                    .collect();
                // Trail ribbons join (older start, older end, newer end), (older start, newer end, newer start).
                vec![ribbon(&pairs)]
            }
            PType::Object => Vec::new(),
        }
    }

    /// `ring` bands: one draw per live particle.
    fn draw_rings(&self) -> Vec<Vec<Vec<ParticleVertex>>> {
        let d = &self.def;
        if !(1..=63).contains(&d.numsegs) {
            return Vec::new();
        }
        let k_segs = (d.numsegs as f32 * self.detail).floor() as usize;
        if k_segs == 0 {
            return Vec::new();
        }
        let delta = 360.0 / k_segs as f32;
        let mut out = Vec::new();
        for p in self.slots.iter().filter(|p| p.life > 0.0) {
            let Some(mut f) = p.frame else { continue };
            if d.flags & FLAG_ALWAYS != 0
                && let Some(outer) = self.frame
            {
                f = f.placed_in(&outer);
            }
            let h = size_at(d.startheight, d.endheight, p.life);
            let low = colour_at(d.startcolor, d.endcolor, p.life);
            let high = colour_at(d.startcolormax, d.endcolormax, p.life);
            let z = f.axes[2];
            let pair = |k: usize, u: f32| {
                let (s, c) = trig::sin_cos(k as f32 * delta);
                let pk = f.point([p.base * c, p.base * s, 0.0]);
                (
                    ParticleVertex {
                        pos: pk,
                        colour: low,
                        uv: [u, 0.0],
                    },
                    ParticleVertex {
                        pos: add(pk, scale(z, h)),
                        colour: high,
                        uv: [u, 1.0],
                    },
                )
            };
            let mut pairs: Vec<_> = (0..k_segs)
                .map(|k| pair(k, k as f32 * d.texturerate / k_segs as f32))
                .collect();
            pairs.push(pair(0, d.texturerate));
            out.push(ribbon(&pairs));
        }
        out
    }

    /// `beam` ribbons: one draw per 64 points of each live beam.
    fn draw_beams(&self, eye: [f32; 3]) -> Vec<Vec<Vec<ParticleVertex>>> {
        let d = &self.def;
        let (Some(frame), Some(p_end)) = (self.frame, self.track) else {
            return Vec::new();
        };
        let q = frame.origin;
        let pq: [f32; 3] = std::array::from_fn(|i| p_end[i] - q[i]);
        let len = dot(pq, pq).sqrt();
        if len <= 0.0 {
            return Vec::new();
        }
        let y = scale(pq, 1.0 / len);
        let xz = cross(y, [0.0, 0.0, 1.0]);
        let (x, z) = if dot(xz, xz) > 0.0 {
            let x = normalise(xz);
            (x, cross(x, y))
        } else {
            let z = normalise(cross([1.0, 0.0, 0.0], y));
            (cross(y, z), z)
        };
        let h_tex = if self.tex_height > 0.0 {
            self.tex_height
        } else {
            1.0
        };
        let mut out = Vec::new();
        for p in self.slots.iter().filter(|p| p.life > 0.0) {
            let Some(b) = p.beam.as_ref() else { continue };
            if b.width <= 0.0 {
                continue;
            }
            let colour = colour_at(d.startcolor, d.endcolor, p.life);
            let m = ((b.n as f32 * self.detail).floor() as usize).max(2);
            let (st, ct) = trig::sin_cos(b.roll);
            let xr: [f32; 3] = std::array::from_fn(|i| ct * x[i] - st * z[i]);
            let zr: [f32; 3] = std::array::from_fn(|i| st * x[i] + ct * z[i]);
            let cam: [f32; 3] = std::array::from_fn(|i| eye[i] - q[i]);
            let phi = beam_angle(dot(cam, xr), dot(cam, zr));
            let (sp, cp) = trig::sin_cos(phi);
            let h = b.width / 2.0;
            let pairs: Vec<(ParticleVertex, ParticleVertex)> = (0..m)
                .map(|i| {
                    let xi = i as f32 * len / (m - 1) as f32;
                    let j = b.jitter.get(i).copied().unwrap_or(0.0);
                    let base = add(q, scale(y, xi));
                    let a = add(add(base, scale(xr, j + h * cp)), scale(zr, h * sp));
                    let bb = add(add(base, scale(xr, j - h * cp)), scale(zr, -h * sp));
                    let v = (xi + b.scroll) / h_tex;
                    (
                        ParticleVertex {
                            pos: a,
                            colour,
                            uv: [0.0, v],
                        },
                        ParticleVertex {
                            pos: bb,
                            colour,
                            uv: [1.0, v],
                        },
                    )
                })
                .collect();
            for chunk in pairs.chunks(BEAM_POINTS_PER_DRAW) {
                let tris = ribbon(chunk);
                if !tris.is_empty() {
                    out.push(tris);
                }
            }
        }
        out
    }
}
