//! The services behind the `CodexThing` natives over the live state (`vtm_game::services::thing`,
//! `natives thing`).

use std::collections::HashMap;

use vtm_game::services::thing::*;
use vtm_game::sim::walk::stub::{MoveKind, ShapeKind, TrackFrame};
use vtm_game::world::modifiers::id;
use vtm_game::world::{Key, Origin, Thing};
use vtm_script::bridge::Guid;
use vtm_script::events::Event;

use super::Handle;
use crate::game::{Running, facing_matrix};

/// An attachment link: (child, parent, bone, offset, flags).
type Link = (Guid, Guid, i32, Vec3, i32);

/// Script-visible state of a thing that the world layer does not keep.
#[derive(Clone, Debug, Default)]
pub struct Ext {
    pub description: Option<String>,
    /// The thing's render-flag word once a script has written it (`SetRenderFlags` / `ClearRenderFlags`); `None`
    /// while it still holds the template's value (`load` §4.3 id 8, rev 5: one word per thing, template bits
    /// included).
    pub render_flags: Option<i32>,
    pub expire_ms: i32,
    /// `combat` rev 26 §12 "Later": a dead non-player actor's fade start (the death's game time +
    /// 30 000 ms; 0: none), written in a save as the actor part's word after the current soak (`save` rev 17
    /// §4.2), and whether its fade has started.
    pub death_fade_ms: i32,
    pub death_fade_started: bool,
    /// The parent of an attached thing: (parent guid, bone, offset, flags).
    pub parent: Option<(Guid, i32, Vec3, i32)>,
    /// Attached things, oldest first.
    pub children: Vec<Guid>,
    /// The link rotation of an attached thing: the matrix of its reported angles at the call.
    pub link_rot: Option<vtm_game::world::orient::Matrix>,
    /// The number of the link among all links made (`ThingState::links_made` at the call): tells the links a cast
    /// point made.
    pub link_seq: u64,
    pub light: Option<Light>,
    /// Whether the light of the thing's template (if any) was taken over into `light`.
    pub light_init: bool,
    /// The light was made by `AllocateDynamicLight` after the thing updates of this frame and before its world draw:
    /// it is drawn at the world origin in this frame.
    pub light_at_origin: bool,
    pub foley: Option<String>,
    /// The thing's copy of its emitter definition: built at the first use (`None` inside: no emitter).
    pub emitter: Option<Option<Emitter>>,
    /// The model's shell.
    pub shell: Option<render::world3d::effects::Shell>,
    /// The model's alpha once a script set it.
    pub alpha: Option<ModelAlpha>,
    /// The model's draw scale once a script set it.
    pub scale: Option<ModelScale>,
    /// The actor's model parts as scripts set them.
    pub parts: Parts,
}

/// The model parts of an actor that scripts change: the variant place of the body (and of the
/// player's head) and which part models are hidden. A hidden part belongs to its current part model: a new one is
/// shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    /// The body variant that fills the actor's one variant place: set by worn
    /// body armour or by `SetActorNoItemArmor`, whichever set it last; drawn in place of the
    /// body's own meshes.
    pub armour: Option<Vec<u8>>,
    /// `EnableActorArmor(false)` hid the body variant of the place (the body's own meshes stay undrawn, rev 11).
    pub armour_hidden: bool,
    /// `EnableActorWeapon(false)` (or a conversation start, `conversation` §2.5) hid the wielded weapon's
    /// model.
    pub weapon_hidden: bool,
    /// The wielded weapon model's arrow mesh (`arrowmeshshape`) is hidden: by a
    /// shot or a ranged mode's out-of-ammunition tag; shown again by tag 8 and by a newly wielded model.
    pub arrow_hidden: bool,
    /// `EnableActorShield(false)` (or a conversation start) hid the model of the shield worn then: the item hidden.
    /// Another shield worn later is shown (a hidden part belongs to its part model).
    pub shield_hidden: Option<Guid>,
    /// The player's head variant of the place (`<base>_<name>H.nod`), drawn in place of the separate head model in the
    /// head views; `EnableActorArmor` does not touch it.
    pub armour_head: Option<Vec<u8>>,
    /// The worn shield: the item and its sub-model `<model 79>_<skeleton>.nod`,
    /// loaded at the wear.
    pub shield: Option<(Guid, Vec<u8>)>,
    /// The worn body armour item and its model name (modifier 79): the hands variant's name (`conversation`
    /// rev 6 §2.4). Its variants went into the place at the wear.
    pub worn_armour: Option<WornArmour>,
    /// The worn utility item: the item, its own model (modifier 4) and its attachment point (modifier 25).
    pub utility: Option<(Guid, Vec<u8>, i32)>,
}

/// Worn body armour: the item and its model name (modifier 79).
pub type WornArmour = (Guid, Vec<u8>);

/// How the body is drawn: its own meshes, a body variant in their place, or neither
/// (a body variant is loaded but hidden by `EnableActorArmor(false)`: only the other parts show).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BodyDraw {
    #[default]
    Own,
    Variant(Vec<u8>),
    Hidden,
}

impl Parts {
    /// Whether the model of the worn shield `shield` (0: none) is hidden.
    pub fn shield_is_hidden(&self, shield: Guid) -> bool {
        shield != 0 && self.shield_hidden == Some(shield)
    }

    /// The body's drawing and the head variant drawn in place of the head model (`natives actor` rev 11 §10, Q102:
    /// one place for worn body armour and the no-item armour, the last setter shows; `EnableActorArmor(false)` hides
    /// the body variant, the body's own meshes stay undrawn, the head variant stays).
    pub fn variants(&self) -> (BodyDraw, Option<Vec<u8>>) {
        let body = match (&self.armour, self.armour_hidden) {
            (None, _) => BodyDraw::Own,
            (Some(_), true) => BodyDraw::Hidden,
            (Some(v), false) => BodyDraw::Variant(v.clone()),
        };
        (body, self.armour_head.clone())
    }

    /// Fills the variant place (a wear of body armour or `SetActorNoItemArmor`): the new variants replace whatever
    /// filled it and are shown.
    pub fn fill_place(&mut self, body: Option<Vec<u8>>, head: Option<Vec<u8>>) {
        self.armour = body;
        self.armour_head = head;
        self.armour_hidden = false;
    }

    /// The worn shield's sub-model unless hidden.
    pub fn shown_shield(&self) -> Option<Vec<u8>> {
        self.shield
            .as_ref()
            .filter(|(item, _)| !self.shield_is_hidden(*item))
            .map(|(_, f)| f.clone())
    }
}

/// A model's alpha and its running ramp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelAlpha {
    pub value: f32,
    pub ramp: Option<AlphaRamp>,
}

/// A running alpha ramp towards `target`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlphaRamp {
    /// A linear ramp at a rate (per millisecond of game time) fixed at the call.
    Rate { target: f32, per_ms: f32 },
    /// The target is reached at the next model update (a negative time).
    Next { target: f32 },
}

impl ModelAlpha {
    /// `SetAlpha(alpha, ms)` from the current state (`alpha` already clamped to 0..1): ms = 0 at once; a target equal
    /// to the current alpha cancels any ramp and keeps the value; otherwise a linear ramp over ms milliseconds of game
    /// time, a negative ms (or one that is not a number, I) reaching the target at the next model update.
    pub fn set(current: Option<ModelAlpha>, alpha: f32, ms: f32) -> ModelAlpha {
        let value = current.map_or(1.0, |a| a.value);
        let ramp = if ms == 0.0 || alpha == value {
            return ModelAlpha {
                value: if ms == 0.0 { alpha } else { value },
                ramp: None,
            };
        } else if ms > 0.0 {
            AlphaRamp::Rate {
                target: alpha,
                per_ms: (alpha - value) / ms,
            }
        } else {
            AlphaRamp::Next { target: alpha }
        };
        ModelAlpha {
            value,
            ramp: Some(ramp),
        }
    }

    /// One model update of `dt_ms` milliseconds of game time.
    pub fn advance(&mut self, dt_ms: f64) {
        match self.ramp {
            None => {}
            Some(AlphaRamp::Next { target }) => {
                self.value = target;
                self.ramp = None;
            }
            Some(AlphaRamp::Rate { target, per_ms }) => {
                let v = (f64::from(self.value) + f64::from(per_ms) * dt_ms.max(0.0)) as f32;
                let passed = if per_ms >= 0.0 {
                    v >= target
                } else {
                    v <= target
                };
                if passed {
                    self.value = target;
                    self.ramp = None;
                } else {
                    self.value = v;
                }
            }
        }
    }
}

/// A model's draw scale per axis and its running ramp: `from` to `to` over `len_s` seconds of game
/// time (rev 12, Q81: advanced in the model update by the time step of the `SetAlpha` ramp, so a pause holds it),
/// `t_s` run so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelScale {
    pub value: Vec3,
    from: Vec3,
    to: Vec3,
    ramp: Option<(f32, f32)>,
}

impl ModelScale {
    /// `SetScale(scale, seconds)` from the current state (each axis already clamped to 0.01..50): seconds < 0 at once;
    /// otherwise a linear ramp of all three axes from the current scale over `seconds` seconds, so that 0 lands at
    /// the next model update (a time that is not a number counts as 0, I).
    pub fn set(current: Option<ModelScale>, scale: Vec3, seconds: f32) -> ModelScale {
        let value = current.map_or([1.0; 3], |s| s.value);
        if seconds < 0.0 {
            return ModelScale {
                value: scale,
                from: scale,
                to: scale,
                ramp: None,
            };
        }
        let len = if seconds.is_nan() { 0.0 } else { seconds };
        ModelScale {
            value,
            from: value,
            to: scale,
            ramp: Some((len, 0.0)),
        }
    }

    /// One model update of `dt_s` seconds of game time.
    pub fn advance(&mut self, dt_s: f32) {
        let Some((len, t)) = self.ramp else { return };
        let t = t + dt_s.max(0.0);
        if t >= len {
            self.value = self.to;
            self.ramp = None;
        } else {
            let k = t / len;
            self.value = std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k);
            self.ramp = Some((len, t));
        }
    }
}

/// A thing's copy of its particle emitter definition.
#[derive(Clone, Debug)]
pub struct Emitter {
    /// `GetEmitterType`: 1-based index of the type word.
    pub kind: i32,
    /// The definition's name, lower case.
    pub name: String,
    pub ints: HashMap<IntMember, i32>,
    pub floats: HashMap<FloatMember, f32>,
    pub colours: HashMap<ColourMember, u32>,
    pub hidden: bool,
}

impl Emitter {
    /// The copy of definition `p` (values the file does not set read as 0; their type defaults belong to the
    /// particle behaviour spec, which is not available).
    fn of(p: &vtm_formats::ent::particles::Particle) -> Emitter {
        use vtm_formats::ent::particles::{TYPE_WORDS, Value};
        let kind = TYPE_WORDS
            .iter()
            .position(|(_, t)| *t == p.ptype)
            .map_or(0, |i| i as i32 + 1);
        let num = |k: &str| match p.values.get(k) {
            Some(Value::Int(v)) => Some(*v as f64),
            Some(Value::Real(v)) => Some(f64::from(*v)),
            Some(Value::Hex(v)) => Some(f64::from(*v)),
            _ => None,
        };
        let mut ints = HashMap::new();
        for (m, k) in [
            (IntMember::BirthRate, "birthrate"),
            (IntMember::Lifespan, "lifespan"),
            (IntMember::NumGroups, "numgroups"),
            (IntMember::MinGroup, "mingroup"),
            (IntMember::MaxGroup, "maxgroup"),
        ] {
            ints.insert(m, num(k).map_or(0, |v| v as i32));
        }
        let mut floats = HashMap::new();
        for (m, k) in [
            (FloatMember::StartSize, "startsize"),
            (FloatMember::MinDist, "mindist"),
            (FloatMember::MaxDist, "maxdist"),
            (FloatMember::Drag, "drag"),
            (FloatMember::Gravity, "gravity"),
            (FloatMember::Turbulence, "turbulence"),
            (FloatMember::GrowthRate, "growthrate"),
            (FloatMember::Cohesion, "cohesion"),
            (FloatMember::GroupCohesion, "groupcohesion"),
        ] {
            floats.insert(m, num(k).map_or(0.0, |v| v as f32));
        }
        // §12.1: the size variance defaults to 0.25 (no keyword sets it).
        floats.insert(FloatMember::SizeVariance, 0.25);
        floats.insert(FloatMember::VelocityVariance, 0.0);
        let mut colours = HashMap::new();
        for (m, k) in [
            (ColourMember::Start, "startcolor"),
            (ColourMember::End, "endcolor"),
        ] {
            colours.insert(m, num(k).map_or(0, |v| v as u32));
        }
        Emitter {
            kind,
            name: String::from_utf8_lossy(&p.name).to_ascii_lowercase(),
            ints,
            floats,
            colours,
            hidden: false,
        }
    }
}

/// A thing's dynamic light: `intensity` is the current one (scripts read and set it), recomputed every frame
/// from `base` and the style's factor ([`ThingState::recompute_lights`]).
#[derive(Clone, Debug, Default)]
pub struct Light {
    pub colour: Vec3,
    pub base: f32,
    pub intensity: f32,
    pub radius: f32,
    pub style: i32,
    pub material: String,
    /// The light the template gave: the scene draws it from the template.
    pub template: bool,
}

/// Script-only state of this group's systems.
#[derive(Default)]
pub struct ThingState {
    pub ext: HashMap<Guid, Ext>,
    /// The cast list of the running scene (built at scene begin, §3.1): (cast id, guid).
    pub cast: Vec<(String, Guid)>,
    /// The number of things the world had when the party entered the location: at the scene begin, after
    /// the scene's things and the things their `created` handlers spawned, before the `beginscene` spawns.
    pub party_entry: Option<usize>,
    /// Foley sets read so far, by lower-case file name; `None`
    /// for a file that cannot be read.
    pub foley_sets: HashMap<Vec<u8>, Option<std::rc::Rc<vtm_formats::ent::foley::FoleySet>>>,
    /// The game time step (s) of the model update of the shells this frame has already run, until the frame is drawn.
    pub shells_updated: Option<f32>,
    /// The number of attachment links made so far (`Ext::link_seq`).
    pub links_made: u64,
    /// The frame's thing updates are over and its world draw has not come yet.
    pub updates_done: bool,
}

impl ThingState {
    /// The per-frame recomputation of the dynamic lights' current intensities (natives_thing §11 rev 8,
    /// `recomputed_light_intensity`): for a light whose thing is in a sector of the frame's visible set (`visible`),
    /// base intensity times the factor of the light's style (style 0: 1 whatever its switch; 0 while another style is
    /// off; the current curve value V of styles 1–9 from the process-wide curves of `world` §14.1, advanced
    /// by the world draws), so a value set by script holds until the next frame; any other light keeps its current
    /// value. `on`: the process-wide light-style switches (natives_codex §13.2).
    /// Takes over the template lights of the things not seen yet (§11: a thing whose template gives it a light has
    /// that light, with the template's intensity as base and current intensity, its radius, style, colour and
    /// material).
    pub fn take_template_lights(&mut self, run: &Running) {
        for ti in 0..run.world.things.len() {
            if run.gone[ti] {
                continue;
            }
            let e = self.ext.entry(run.guid(ti)).or_default();
            if e.light_init {
                continue;
            }
            e.light_init = true;
            if e.light.is_some() {
                continue;
            }
            if let Some(l) = crate::scene3d::template_light(&run.world.things[ti].modifiers, None) {
                e.light = Some(Light {
                    colour: l.colour,
                    base: l.base,
                    intensity: l.base,
                    radius: l.reach,
                    style: i32::from(l.style),
                    material: String::from_utf8_lossy(&l.material).into_owned(),
                    template: true,
                });
            }
        }
    }

    /// The model update of the shells: every shell's ramp advances by the frame's game time; a shell whose
    /// ramp ends at level 0 without a due swap ends.
    /// The alpha and scale ramps advance in the same update.
    /// A thing gets a shell (`SetShell`, §9.1; the last call wins). `world` rev 21 §8.1 pass 2 "The frame
    /// of the first shell level": the original gives a shell (by the input or a script of the frame) before the
    /// frame's model update, which advances it at once; the engine runs the frame's scripts and its UI input after
    /// that update ([`ThingState::update_shells`]), so a shell given then takes its first ramp update now, with the
    /// step that update had.
    pub fn give_shell(&mut self, thing: Guid, shell: render::world3d::effects::Shell) {
        let mut shell = Some(shell);
        if let (Some(dt), Some(sh)) = (self.shells_updated, shell.as_mut())
            && !sh.advance(dt)
        {
            shell = None;
        }
        self.ext.entry(thing).or_default().shell = shell;
    }

    /// The frame is drawn: a shell given from now on belongs to the next frame's model update.
    pub fn frame_drawn(&mut self) {
        self.shells_updated = None;
    }

    pub fn update_shells(&mut self, game_dt_ms: f64) {
        let dt = (game_dt_ms / 1000.0) as f32;
        self.shells_updated = Some(dt);
        for e in self.ext.values_mut() {
            if let Some(sh) = e.shell.as_mut()
                && !sh.advance(dt)
            {
                e.shell = None;
            }
            if let Some(a) = e.alpha.as_mut() {
                a.advance(game_dt_ms);
            }
            if let Some(s) = e.scale.as_mut() {
                s.advance(dt);
            }
        }
    }

    pub fn recompute_lights(&mut self, on: &[bool], visible: impl Fn(Guid) -> bool) {
        let curves = crate::scene3d::style_curves();
        for (&g, e) in &mut self.ext {
            if let Some(l) = e.light.as_mut() {
                l.intensity = vtm_game::services::codex::recomputed_light_intensity(
                    l.intensity,
                    l.base,
                    l.style,
                    visible(g),
                    |s| on.get(s).copied().unwrap_or(true),
                    &curves,
                );
            }
        }
    }
}

/// The turn of the `SpawnThingNear` candidate k, in degrees about the z axis: straight ahead,
/// then the 45°, 90° and 135° pairs, then behind. A positive turn is counter-clockwise seen from above (+x towards
/// +y, a left turn for the receiver), and in each pair the left side is tried first.
fn near_turn(k: usize) -> f32 {
    match k {
        0 => 0.0,
        7.. => 180.0,
        _ => {
            // Candidates 1 and 2 are the 45° pair, 3 and 4 the 90° pair, 5 and 6 the 135° pair; odd ones turn left.
            let step = 45.0 * k.div_ceil(2) as f32;
            if k % 2 == 1 { step } else { -step }
        }
    }
}

/// The number of `SpawnThingNear` candidates.
const NEAR_CANDIDATES: usize = 8;

/// The place of a `SpawnThingNear` for the made thing `ti` next to the receiver `ri`: the first acceptable
/// candidate, as the floor point and the rotation facing along the candidate's direction (away from R); `None` when no
/// candidate is acceptable (the thing stays at R's own place).
pub(crate) fn near_place(
    run: &Running,
    ri: usize,
    ti: usize,
    distance: f32,
    overlap_test: bool,
) -> Option<([f64; 3], vtm_game::world::orient::Matrix)> {
    use vtm_game::sim::collide::{Body, nearest_overlap};
    let radius = |id: usize| {
        let m = &run.sim.things[id];
        if m.shape == ShapeKind::None {
            0.0
        } else {
            m.radius as f32
        }
    };
    let d = if distance > 0.0 {
        distance
    } else {
        1.1 * (radius(ri) + radius(ti))
    };
    let r = &run.world.things[ri];
    let (fx, fy) = (r.rotation[1][0], r.rotation[1][1]);
    let len = (fx * fx + fy * fy).sqrt();
    if len == 0.0 {
        return None;
    }
    let (fx, fy) = (fx / len, fy / len);
    let base = r.position;
    let new = &run.sim.things[ti];
    let floor = |x: f32, y: f32| {
        // The floor point on the vertical segment from 60 units above the candidate down to it.
        let top = [f64::from(x), f64::from(y), f64::from(base[2]) + 60.0];
        run.sim
            .nav
            .segment_floor(top, 60.0, r.sector.map(|s| s as u32))
            .map(|(_, z)| z)
    };
    let refused = |p: [f64; 3]| {
        let body = Body::of(new, p);
        let first = nearest_overlap(
            &run.sim.nav,
            &run.sim.things,
            run.sim.sector_lists(),
            new.sector,
            &body,
            |id, _| id != ti && !run.gone.get(id).copied().unwrap_or(true),
        );
        first.is_some_and(|(id, _)| id != ri)
    };
    near_pick(base, (fx, fy), d, floor, refused, overlap_test)
}

/// The candidate choice of `SpawnThingNear` around `base` with the unit forward `f` at distance `d`: the first
/// of the eight candidates (in [`near_turn`] order) whose `floor` point exists and, with `overlap_test`, that `refused`
/// does not refuse; its floor point and the rotation facing along its direction. Without the overlap test (flag 8,
/// and the drop placement of `items` rev 10 §7) things standing at a candidate do not matter.
fn near_pick(
    base: [f32; 3],
    f: (f32, f32),
    d: f32,
    floor: impl Fn(f32, f32) -> Option<f64>,
    refused: impl Fn([f64; 3]) -> bool,
    overlap_test: bool,
) -> Option<([f64; 3], vtm_game::world::orient::Matrix)> {
    for turn in (0..NEAR_CANDIDATES).map(near_turn) {
        let (ux, uy) = near_direction(f, turn);
        let (x, y) = (base[0] + d * ux, base[1] + d * uy);
        let Some(z) = floor(x, y) else {
            continue;
        };
        let p = [f64::from(x), f64::from(y), z];
        if overlap_test && refused(p) {
            continue;
        }
        return Some((p, facing_along(ux, uy)));
    }
    None
}

/// A candidate direction of `SpawnThingNear`: the unit forward `f` turned about the z axis by `turn` degrees
/// with the table sine and cosine, normalised.
pub(crate) fn near_direction(f: (f32, f32), turn: f32) -> (f32, f32) {
    let (s, c) = vtm_game::world::orient::sin_cos(turn);
    let (ux, uy) = (f.0 * c - f.1 * s, f.0 * s + f.1 * c);
    let ul = (ux * ux + uy * uy).sqrt();
    (ux / ul, uy / ul)
}

/// The upright rotation whose forward row r1 is the horizontal unit direction (ux, uy).
pub(crate) fn facing_along(ux: f32, uy: f32) -> vtm_game::world::orient::Matrix {
    [[uy, -ux, 0.0], [ux, uy, 0.0], [0.0, 0.0, 1.0]]
}

/// The cast id of a thing (template modifier 81, lower case).
pub(crate) fn cast_id(t: &Thing) -> Option<String> {
    let m = t.modifier(81)?;
    let n = String::from_utf8_lossy(m.name()).to_ascii_lowercase();
    (!n.is_empty()).then_some(n)
}

/// The template name of a thing as its record or template names it.
pub fn template_text(r: &Running, ti: usize) -> String {
    let t = &r.world.things[ti];
    if let Some(rec) = crate::game::scene_record(&r.world, t)
        && let Some(b) = rec.base_template()
    {
        return String::from_utf8_lossy(b).into_owned();
    }
    t.tmpl.clone()
}

impl Handle {
    pub(crate) fn ext<T>(&self, g: Guid, f: impl FnOnce(&mut Ext) -> T) -> T {
        let mut st = self.st();
        f(st.sys.thing.ext.entry(g).or_default())
    }

    /// Builds the cast list of a beginning scene: the party first, then every actor and player of the location
    /// that is not a party member (`THING_AF_PARTY`; rev 13, Q87: the team does not matter) with a cast id, at most
    /// 64.
    pub fn build_cast(&self) {
        let list = self
            .run(|r, i| {
                let codex = &i.codex;
                let mut v: Vec<(String, Guid)> = Vec::new();
                for &p in &r.world.party {
                    if let Some(c) = cast_id(&r.world.things[p]) {
                        v.push((c, r.guid(p)));
                    }
                }
                let party_flag = codex.actor_flag("PARTY");
                let mut n = 0;
                for ti in 0..r.world.things.len() {
                    let t = &r.world.things[ti];
                    if r.gone[ti] || r.world.party.contains(&ti) || !t.is_living(codex) {
                        continue;
                    }
                    if party_flag != 0 && t.actor_flags & party_flag != 0 {
                        continue;
                    }
                    if let Some(c) = cast_id(t)
                        && n < 64
                    {
                        v.push((c, r.guid(ti)));
                        n += 1;
                    }
                }
                v
            })
            .unwrap_or_default();
        let things = self.run(|r, _| r.world.things.len());
        let mut st = self.st();
        st.sys.thing.cast = list;
        st.sys.thing.party_entry = things;
    }

    /// Creates a thing of `template` at a place and brings it alive; its id, 0 when nothing is created.
    pub fn create_thing(
        &self,
        template: &str,
        pos: Vec3,
        rot: [[f32; 3]; 3],
        sector: Option<usize>,
    ) -> Guid {
        self.create_thing_placed(template, pos, rot, sector, |_, _, _| {})
    }

    /// As [`Handle::create_thing`], with `place` run on the made thing (in the world, with its movement state) before
    /// it is brought alive: it may move it (`SpawnThingNear`, §4.1).
    pub fn create_thing_placed(
        &self,
        template: &str,
        pos: Vec3,
        rot: [[f32; 3]; 3],
        sector: Option<usize>,
        place: impl FnOnce(&mut Running, usize, &vtm_game::world::Install),
    ) -> Guid {
        let made = {
            let mut st = self.st();
            let t = st.t;
            let made_ms = st.game_ms;
            let st = &mut *st;
            let (Some(run), Some(install)) = (st.running.as_mut(), st.install.as_ref()) else {
                return 0;
            };
            let lower = template.to_ascii_lowercase();
            let key = Key::Spawn {
                template: lower.clone(),
                ordinal: 0,
            };
            let Some((mut thing, trails)) = install.template_thing(
                template.as_bytes(),
                key,
                Origin::Spawned,
                &run.world.sectors,
            ) else {
                return 0;
            };
            // An id and ordinal given out before the thing was made.
            let reserved = st
                .reserved
                .get_mut(&thing.tmpl)
                .and_then(std::collections::VecDeque::pop_front);
            // `neutral dump` §5.3 "Birth tick": the producer keys a thing by its id once; a thing given an id that
            // a thing of a save made in this run had (a load gave the id out again: the next id of an autosave made
            // before that thing was created) is already keyed, with that thing's key and `born` (O `saveload`: the
            // `chrisAwakenSheet` that `CNVT_3_1` spawns again at t 151 is `spawn:chrisawakensheet#1`, born 6).
            // Rev 32: the producer keeps the key and `born` of every run-time thing it keyed in the run with
            // its id; a run-time thing whose id and template equal those of one keyed earlier takes them, one whose
            // id was keyed with another template is new (and from then on the id stands for its key).
            let next_id = reserved.map_or(st.next_guid, |(g, _)| g);
            let earlier = self.0.run_keys.borrow().get(&(next_id as u32)).cloned();
            let known = earlier.or_else(|| self.saved_key(next_id as u32)).filter(
                |(k, _)| matches!(k, Key::Spawn { template, .. } if *template == thing.tmpl),
            );
            // A player template gives a `player:` key (natives_thing §4.1: `player:wilhem`).
            if Some(thing.thing_type) == install.codex.type_value("PLAYER") {
                thing.key = Key::Player(thing.tmpl.clone());
                // `animation` rev 23 §9.3: the character file is read while the template is applied, and
                // the weapon of its `equip` lines is worn then, so the thing's first standard-motion request is made
                // with it; the wear of the file's items ([`Handle::player_created`]) takes over.
                thing.start_weapon = install.character_weapon(&thing);
            } else if let Some((key, _)) = known.clone() {
                thing.key = key;
            } else if let Some((_, ordinal)) = reserved {
                thing.key = Key::Spawn {
                    template: thing.tmpl.clone(),
                    ordinal,
                };
            } else {
                let n = st.spawned.entry(thing.tmpl.clone()).or_insert(0);
                *n += 1;
                thing.key = Key::Spawn {
                    template: thing.tmpl.clone(),
                    ordinal: *n,
                };
            }
            if matches!(thing.key, Key::Spawn { .. }) {
                thing.born = Some(known.as_ref().and_then(|(_, born)| *born).unwrap_or(t));
                self.0
                    .run_keys
                    .borrow_mut()
                    .insert(next_id as u32, (thing.key.clone(), thing.born));
            }
            thing.position = pos;
            thing.rotation = rot;
            thing.euler = None;
            thing.sector = sector;
            let class = thing.class.clone();
            let mut rand = st.rand.clone().expect("random generator");
            let guid = match reserved {
                Some((g, _)) => g,
                None => {
                    st.next_guid += 1;
                    st.next_guid - 1
                }
            };
            // `load` §4.4 rev 12: the steps before the `create` foley now; the rest after it
            // (`rpg_thing_created`).
            let ti = run.add_thing_staged(install, thing, guid, st.clips.as_mut(), &mut rand);
            // `particles` §9.7 rev 10: its emitter's clock starts at this creation time.
            // Rev 18 §2.1, §9.3: a `rain` emitter makes its creation draws now.
            run.scene.particles.thing_created(
                &install.tables,
                &run.world.things[ti],
                ti,
                made_ms,
                &mut crate::scene3d::SimRand(run.sim.rand.as_mut()),
            );
            // `natives thing` rev 15 §4.1, §13 `GetSurfaceMaterial` (O; Q520): spawning gives no standing
            // polygon; a created walker gets one at its first move or walk order (`movement` rev 16 §6.1, §9.2: an
            // AI or mouse walk order takes the §9.2 ray's floor first, O `m6/wake_load_probe13`, the spawned monk's
            // first afraid run; `SendActorToPos` and an action's approach walk the single straight leg).
            if matches!(
                run.sim.things[ti].move_kind,
                vtm_game::sim::walk::stub::MoveKind::Walker
            ) {
                run.sim.things[ti].standing = None;
            }
            place(run, ti, install);
            // `ai` rev 26 §4.6: an actor made during play is brought alive with the rotation of its
            // placement (for `SpawnThingNear` the upright rotation facing along the chosen candidate, never the
            // receiver's), which is so its home rotation, and its home is that place (O
            // `m6/cutscene_weapon_probe18`: the guard reports R_rt of yaw 195.002 from its first think step on).
            {
                let t = &mut run.world.things[ti];
                t.birth_pose = Some((t.rotation, t.position));
            }
            // `load` §3.2 for a created thing: its model, icon, default weapon and wielded model.
            crate::scene3d::loads::created_thing_loads(install, run, ti);
            let g = run.guid(ti);
            (g, ti, class, !trails.is_empty())
        };
        let (g, ti, class, trail) = made;
        self.set_template_timer(g);
        // Its template light, readable by scripts from its creation.
        {
            let mut st = self.st();
            let st = &mut *st;
            if let Some(run) = st.running.as_ref() {
                st.sys.thing.take_template_lights(run);
            }
        }
        // `load` §3.2: the foley set of every built thing, with its sounds (a created thing's at its creation).
        self.preload_thing_foley(g);
        // The gameplay systems' part of bringing it alive (m6-int-scn): start effects and brain.
        self.rpg_thing_created(g);
        // `load` §6.1: an actor that starts wielding a default weapon with a blade trail gets its trail thing, as
        // a location start's actors do (`natives thing` §4.1: brought alive as a scene thing is; O
        // `m6/cutscene_weapon_probe18`: `spawn:weapon_trail#2`, born 106 with the spawned `viennaguard_sword`).
        if trail {
            self.weapon_trail(g);
        }
        // §3.2 of the contract: a scripted template gets its instance at once (zero arguments), then `created`.
        if let (Some(class), Some(host)) = (class, self.host()) {
            let class = String::from_utf8_lossy(&class).into_owned();
            let class = class
                .rsplit_once('.')
                .map_or(class.clone(), |(s, _)| s.to_owned());
            if let Some(id) = host.spawned_thing(g, &class) {
                self.run(|r, _| r.scripts[ti] = Some(id));
            }
            host.thing_alive(g);
        }
        g
    }

    /// `natives thing` §4.3 rev 14: every thing made from a template during play, whoever makes it (a hit's
    /// type-effect pieces, an effect script's visuals, a script's or the driver's spawn, a destroy template), takes the
    /// template timer (id 83): its expiry time is its creation time (the game time of the tick point or of the frame
    /// whose update makes it) + the timer, and it leaves by rule 1 of §4.3.1 while the effect that made it runs on. A
    /// lifetime its maker gives (a hit's damage pieces, an explosion's `CREATE` timer, an `object` emitter, the debris
    /// of a container, `SetExpireTime`) replaces it afterwards. A projectile is left to its flight, which applies the
    /// same timer at its visit with its timer explosion.
    fn set_template_timer(&self, g: Guid) {
        let timer = self
            .on(g, |r, ti, _| {
                r.world.things[ti].modifier(83).map(|m| m.word() as i32)
            })
            .flatten()
            .unwrap_or(0);
        if timer <= 0
            || vtm_game::rpg::combat::world::CombatWorld::category(self, g)
                == vtm_game::rpg::combat::world::Category::Projectile
        {
            return;
        }
        let at = self.st().game_ms + i64::from(timer);
        self.ext(g, |e| e.expire_ms = at as i32);
    }

    /// Creates the things that `object` particle emitters asked for in the last world draw (`particles`
    /// §9.11): a thing of the template at the emission point with the owner's orientation, as a spawned thing, in
    /// the sector containing the point with the owner's sector as hint (the owner's sector when none contains it);
    /// its expiry time is the current game time + lifespan when lifespan ≠ 0. A thing that cannot be created ends
    /// the creations of its emitter for this frame.
    pub fn particle_spawns(&self) {
        let spawns = {
            let mut st = self.st();
            let Some(run) = st.running.as_mut() else {
                return;
            };
            std::mem::take(&mut run.scene.particles.spawns)
        };
        let mut failed: Vec<usize> = Vec::new();
        for (owner, s) in spawns {
            if failed.contains(&owner) {
                continue;
            }
            let Some(sector) = self.run(|r, _| {
                let hint = r.world.things.get(owner).and_then(|t| t.sector);
                vtm_game::world::sectors::containing_sector(&r.world.sectors, s.pos, hint).or(hint)
            }) else {
                continue;
            };
            let template = String::from_utf8_lossy(&s.template).into_owned();
            let g = self.create_thing(&template, s.pos, s.axes, sector);
            if g == 0 {
                failed.push(owner);
                continue;
            }
            if s.lifespan != 0.0 {
                let at = self.st().game_ms as f64 + f64::from(s.lifespan);
                self.ext(g, |e| e.expire_ms = at as i32);
            }
        }
    }

    /// The composed poses of the things attached below `root`: written
    /// by the top-most parent's own update, after its actor and model update, in the frame's update order (the
    /// caller: `game.rs` `thing_update`). A thing that is itself attached composes nothing (its top-most parent does).
    /// The child's pose is the parent's (composed with the bone's current world transform when a bone is given) with
    /// the link's offset in the parent's (or bone's) axes; its sector follows its position. So a child linked after
    /// its parent's update of the frame (by a thing later in the order, by the gameplay systems or by a script
    /// outside the thing updates) shows the copy of the parent's pose that the call left until the parent's next
    /// update (O `c1/c1_disc_prague2` t 492 / 500, `ankhs2PadYellow` on monk 2; `m4/movement_dense` `scn_dense_379`,
    /// the claw hit's `blood0` at the player's place and rotation).
    pub fn compose_links_of(&self, root: Guid) {
        let top = self
            .st()
            .sys
            .thing
            .ext
            .get(&root)
            .is_some_and(|e| e.parent.is_none() && !e.children.is_empty());
        if top {
            self.follow_attachments_under(Some(root), None);
        }
    }

    /// The number of links made so far (to tell the links of a later call by [`Handle::compose_links_since`]).
    pub fn links_made(&self) -> u64 {
        self.st().sys.thing.links_made
    }

    /// Composes the links made since `since` (`links_made` before a cast point) whose top-most parent `later` accepts
    /// (the caster, or a thing updated after it in this frame): a cast point fires inside its caster's update,
    /// so a child it attaches to the caster, or to a thing whose update follows the caster's,
    /// is composed in this frame (O `c1/c1_disc_newyork`: `ringOfWolvesRed` on the player at yaw 180 at the first
    /// checkpoint after the cast); one attached to a thing updated before the caster waits for that thing's next
    /// update (`ringOfSerpentsGreen` on monk 2: yaw 90, the copy, at t 636, then 180).
    pub fn compose_links_since(&self, since: u64, later: &dyn Fn(Guid) -> bool) {
        let fresh: Vec<Guid> = {
            let st = self.st();
            let ext = &st.sys.thing.ext;
            let top = |mut g: Guid| {
                let mut n = 0;
                while let Some((p, ..)) = ext.get(&g).and_then(|e| e.parent) {
                    g = p;
                    n += 1;
                    if n > ext.len() {
                        return None;
                    }
                }
                Some(g)
            };
            ext.iter()
                .filter(|(_, e)| e.parent.is_some() && e.link_seq > since)
                .filter(|&(&c, _)| top(c).is_some_and(later))
                .map(|(&c, _)| c)
                .collect()
        };
        for c in fresh {
            self.follow_attachments_under(None, Some(c));
        }
    }

    /// Places the attached things below `root` (every attached thing with `None`), or, with `only`, that one child
    /// and the things below it.
    fn follow_attachments_under(&self, root: Option<Guid>, only: Option<Guid>) {
        let links: Vec<Link> = {
            let st = self.st();
            st.sys
                .thing
                .ext
                .iter()
                .filter_map(|(&c, e)| e.parent.map(|(p, b, o, f)| (c, p, b, o, f)))
                .collect()
        };
        let link_rots: HashMap<Guid, vtm_game::world::orient::Matrix> = {
            let st = self.st();
            st.sys
                .thing
                .ext
                .iter()
                .filter_map(|(&c, e)| e.link_rot.map(|m| (c, m)))
                .collect()
        };
        if links.is_empty() {
            return;
        }
        let parent_of: HashMap<Guid, Guid> = links.iter().map(|l| (l.0, l.1)).collect();
        // Parents first: order by depth; skip things in a cycle.
        let depth = |mut g: Guid| -> Option<usize> {
            let mut d = 0;
            while let Some(&p) = parent_of.get(&g) {
                d += 1;
                g = p;
                if d > parent_of.len() {
                    return None;
                }
            }
            Some(d)
        };
        // With a root: only the things whose chain of parents reaches it; with `only`: that child and its own.
        let under = |mut g: Guid| -> bool {
            let Some(root) = root.or(only) else {
                return true;
            };
            if only == Some(g) {
                return true;
            }
            let mut n = 0;
            while let Some(&p) = parent_of.get(&g) {
                if p == root {
                    return true;
                }
                g = p;
                n += 1;
                if n > parent_of.len() {
                    return false;
                }
            }
            false
        };
        let mut order: Vec<(usize, Link)> = links
            .iter()
            .filter(|l| under(l.0))
            .filter_map(|l| depth(l.0).map(|d| (d, *l)))
            .collect();
        order.sort_by_key(|(d, l)| (*d, l.0));
        for (_, (child, parent, bone, offset, flags)) in order {
            self.run(|r, _| {
                let (Some(pi), Some(ci)) = (r.index_of(parent), r.index_of(child)) else {
                    return;
                };
                let frame_no = r.frame_no;
                let pt = &r.world.things[pi];
                let rot = pt.rotation;
                let object = vtm_game::anim::pose::Affine {
                    r: std::array::from_fn(|i| std::array::from_fn(|c| f64::from(rot[c][i]))),
                    t: pt.position.map(f64::from),
                };
                let frame = if bone >= 0 {
                    let Some(a) = r.anims[pi].as_mut() else {
                        return;
                    };
                    // `animation` §6.4 rev 19: the last evaluation (a frozen model's is that of its last draw).
                    let pose = a.player.attachment_pose(frame_no).to_vec();
                    let bones = vtm_game::anim::pose::bone_world(&a.model, &pose);
                    let Some(w) = bones.get(bone as usize) else {
                        return;
                    };
                    object.mul(w)
                } else {
                    object
                };
                let off = if flags & 16384 != 0 {
                    [0.0; 3]
                } else {
                    offset.map(f64::from)
                };
                let p = frame.apply(off).map(|v| v as f32);
                let hint = r.world.things[ci].sector.or(r.world.things[pi].sector);
                let sector = vtm_game::world::sectors::containing_sector(&r.world.sectors, p, hint);
                let t = &mut r.world.things[ci];
                t.position = p;
                // The child's rows: the link rotation's rows expressed in the frame's axes.
                let f: [[f64; 3]; 3] =
                    std::array::from_fn(|i| std::array::from_fn(|c| frame.r[c][i]));
                let l = link_rots
                    .get(&child)
                    .copied()
                    .unwrap_or(vtm_game::world::orient::IDENTITY);
                t.rotation = std::array::from_fn(|i| {
                    std::array::from_fn(|c| {
                        (0..3).map(|k| f64::from(l[i][k]) * f[k][c]).sum::<f64>() as f32
                    })
                });
                t.euler = None;
                t.sector = sector;
                let m = &mut r.sim.things[ci];
                m.pos = p.map(f64::from);
                m.sector = sector.map(|s| s as u32);
            });
        }
    }

    /// `quests chronicle` §5.3 rev 8 (scene replacement): the things attached with `ATTACH_FLAG_AUTOREMOVE` to
    /// `parent`, a thing of the old scene, are removed with it, whoever made them; a child
    /// that is itself a thing of the location scene goes with the scene anyway.
    pub fn remove_autoremove_children(&self, parent: Guid) {
        let children = self.ext(parent, |e| e.children.clone());
        for c in children {
            let auto = self.ext(c, |e| {
                e.parent
                    .as_ref()
                    .is_some_and(|p| p.0 == parent && p.3 & 1 != 0)
            });
            let scene = self
                .on(c, |r, ti, _| {
                    r.world.things[ti].origin == vtm_game::world::Origin::LocationScene
                })
                .unwrap_or(true);
            if !auto || scene {
                continue;
            }
            self.ext(c, |e| e.parent = None);
            self.ext(parent, |e| e.children.retain(|&x| x != c));
            let removed = self
                .on(c, |r, ti, i| {
                    r.world.things[ti].flags & i.codex.flag("REMOVE") != 0
                })
                .unwrap_or(true);
            if !removed {
                self.make_destroy_template(c);
                self.remove_thing(c);
            }
        }
    }

    /// Removes a thing: marked now, deleted at the next update.
    pub fn remove_thing(&self, g: Guid) {
        if let Some(c) = self.conv() {
            c.thing_removed(g);
        }
        let children = self.ext(g, |e| {
            e.parent = None;
            std::mem::take(&mut e.children)
        });
        // §4.3, §10: everything attached to it is detached; a link made with `ATTACH_FLAG_AUTOREMOVE` (1) removes the
        // attached thing too, in the same moment (`combat` rev 17 §6.3, O `lv_hhx2` t = 206: the fireball's trail
        // carries `THING_FLAG_REMOVE` with it, and its emitter drains from that frame).
        let mut auto = Vec::new();
        for c in children {
            if self.ext(c, |e| e.parent.take().is_some_and(|p| p.3 & 1 != 0)) {
                auto.push(c);
            }
        }
        self.on(g, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("REMOVE");
        });
        for c in auto {
            let removed = self
                .on(c, |r, ti, i| {
                    r.world.things[ti].flags & i.codex.flag("REMOVE") != 0
                })
                .unwrap_or(true);
            if !removed {
                self.make_destroy_template(c);
                self.remove_thing(c);
            }
        }
        let place = self.on(g, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("REMOVE");
            if !r.to_delete.contains(&ti) {
                r.to_delete.push(ti);
            }
            (r.world.things[ti].key.text(), r.world.things[ti].position)
        });
        // `load` rev 17 §10 (D): the 3-D voices of a removed thing stay where it was, range-stopped.
        if let (Some((key, pos)), Some(s)) = (place, self.0.sound.borrow().clone()) {
            s.borrow_mut().thing_removed(&key, pos);
        }
    }
}

impl Handle {
    /// The shutdown's removal of a thing: it is marked removed
    /// (without its destroy template), taken off its parent, and the links of the things attached to it end, each
    /// child attached with `ATTACH_FLAG_AUTOREMOVE` being marked removed in that moment (only marked: it is deleted
    /// when the teardown reaches it itself). Nothing for a thing not in the running world.
    pub(crate) fn teardown_mark(&self, g: Guid) {
        if self.on(g, |_, _, _| ()).is_none() {
            return;
        }
        let children = self.ext(g, |e| {
            e.parent = None;
            std::mem::take(&mut e.children)
        });
        let mut auto = Vec::new();
        for c in children {
            if self.ext(c, |e| e.parent.take().is_some_and(|p| p.3 & 1 != 0)) {
                auto.push(c);
            }
        }
        self.on(g, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("REMOVE");
        });
        for c in auto {
            let marked = self
                .on(c, |r, ti, i| {
                    r.world.things[ti].flags & i.codex.flag("REMOVE") != 0
                })
                .unwrap_or(true);
            if !marked {
                self.teardown_mark(c);
            }
        }
    }

    /// The shutdown's deletion of a thing right after its removal: its id
    /// stops naming a thing (a later `Remove` on it is false and names no thing). No script callback runs.
    pub(crate) fn teardown_delete(&self, g: Guid) {
        self.on(g, |r, ti, _| {
            r.gone[ti] = true;
            r.to_delete.retain(|&x| x != ti);
        });
    }
}

impl ThingRegistry for Handle {
    fn exists(&self, thing: Guid) -> bool {
        self.on(thing, |_, _, _| ()).is_some()
    }

    fn thing_type(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.world.things[ti].thing_type)
            .unwrap_or(-1)
    }

    fn template_name(&self, thing: Guid) -> String {
        self.on(thing, |r, ti, _| template_text(r, ti))
            .unwrap_or_default()
    }

    fn description_id(&self, thing: Guid) -> Option<String> {
        if let Some(d) = self
            .st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.description.clone())
        {
            return Some(d);
        }
        self.on(thing, |r, ti, _| {
            r.world.things[ti]
                .modifier(id::DESCRIPTION)
                .map(|m| String::from_utf8_lossy(m.name()).into_owned())
                .filter(|s| !s.is_empty())
        })
        .flatten()
    }

    fn set_description_id(&self, thing: Guid, id: &str) {
        self.ext(thing, |e| e.description = Some(id.to_owned()));
    }

    // `natives thing` §3.2: the string-table text of a description id (the
    // start-up tables included, e.g. `TREMERENEONATE` → "Tremere Neonate" from `game.nls`).
    fn string_text(&self, id: &str) -> Option<String> {
        self.string_table(id.as_bytes())
            .map(|t| vtm_platform::cp1252::decode(&t))
    }
    fn location_num(&self, thing: Guid) -> Option<i32> {
        vtm_game::services::seq::Things::thing_location(self, thing)
    }

    fn sector(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |r, ti, _| {
            r.world.things[ti].sector.map(|s| s as i32)
        })
        .flatten()
    }

    fn walk(&self, thing: Guid, list: ThingList, step: Walk) -> Guid {
        let party_entry = self.st().sys.thing.party_entry;
        self.on(thing, |r, ti, _| {
            // Newest first: the things of the list in reverse order of entry. The party enters the location
            // when the scene begins (after the scene things and the `created` spawns).
            let sector = r.world.things[ti].sector;
            let n = r.world.things.len();
            let cut = party_entry.unwrap_or(0).min(n);
            let party = &r.world.party;
            let entry: Vec<usize> = (0..cut)
                .filter(|i| !party.contains(i))
                .chain(party.iter().copied().filter(|&p| p < cut))
                .chain(cut..n)
                .collect();
            let list: Vec<usize> = entry
                .into_iter()
                .rev()
                .filter(|&i| !r.gone[i])
                .filter(|&i| match list {
                    ThingList::Sector => sector.is_some() && r.world.things[i].sector == sector,
                    ThingList::World => true,
                })
                .collect();
            let pos = list.iter().position(|&i| i == ti);
            let found = match step {
                Walk::First => list.first().copied(),
                Walk::Next => pos.and_then(|p| list.get(p + 1).copied()),
                Walk::Prev => pos.and_then(|p| p.checked_sub(1)).map(|p| list[p]),
            };
            found.map_or(0, |i| r.guid(i))
        })
        .unwrap_or(0)
    }

    fn spawn(&self, at: Guid, template: &str) -> Guid {
        let Some((pos, rot, sector)) = self.on(at, |r, ti, _| {
            let t = &r.world.things[ti];
            (t.position, t.rotation, t.sector)
        }) else {
            return 0;
        };
        if sector.is_none() {
            return 0;
        }
        self.create_thing(template, pos, rot, sector)
    }

    fn spawn_near(&self, near: Guid, template: &str, distance: f32, overlap_test: bool) -> Guid {
        let Some((pos, rot, sector, ri, no_scatter)) = self.on(near, |r, ti, i| {
            let t = &r.world.things[ti];
            let no_scatter = t.flags & i.codex.flag("NOSCATTER") != 0;
            (t.position, t.rotation, t.sector, ti, no_scatter)
        }) else {
            return 0;
        };
        if sector.is_none() {
            return 0;
        }
        // Made at R's own place, then moved to the first acceptable candidate before it is brought alive.
        self.create_thing_placed(template, pos, rot, sector, |run, ti, _| {
            if no_scatter {
                return;
            }
            if let Some((p, rot)) = near_place(run, ri, ti, distance, overlap_test) {
                run.sim.place(ti, p);
                run.keep_rotation(ti, rot, None);
                run.sync_from_sim();
            }
        })
    }

    fn remove(&self, thing: Guid) {
        // §4.3: the destroy template is created at once (items, m6-int-scn5).
        self.make_destroy_template(thing);
        self.remove_thing(thing);
    }

    fn expire_time(&self, thing: Guid) -> i32 {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .map_or(0, |e| e.expire_ms)
    }

    fn set_expire_time(&self, thing: Guid, ms: i32) {
        self.ext(thing, |e| e.expire_ms = ms);
    }

    fn thing_flags(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.world.things[ti].flags as i32)
            .unwrap_or(0)
    }

    fn set_thing_flags(&self, thing: Guid, flags: i32) {
        self.on(thing, |r, ti, i| {
            r.world.things[ti].flags = flags as u32;
            let m = &mut r.sim.things[ti];
            let f = flags as u32;
            m.disable_collide = f & i.codex.flag("DISABLECOLLIDE") != 0;
            m.no_block = f & i.codex.flag("NOBLOCK") != 0;
            m.camera_block = f & i.codex.flag("CAMERABLOCK") != 0;
            m.no_region_trigger = f & i.codex.flag("NOREGIONTRIGGER") != 0;
        });
    }

    fn orientation(&self, thing: Guid) -> Vec3 {
        self.on(thing, |r, ti, _| {
            r.world.things[ti].reported_orientation().map(|v| v as f32)
        })
        .unwrap_or([0.0; 3])
    }

    fn set_orientation(&self, thing: Guid, angles: Vec3) {
        // `natives thing` rev 10 §6.2: the rotation is the `camera` §1.2 composition of the angles (not the
        // scene-file matrix of `load` §8.1); the position is kept.
        self.on(thing, |r, ti, _| {
            let rot = vtm_game::world::orient::matrix_of_composition(angles);
            r.keep_rotation(ti, rot, Some(angles));
        });
    }

    fn set_heading(&self, thing: Guid, dx: f32, dy: f32) {
        self.on(thing, |r, ti, _| {
            let yaw =
                (vtm_game::maths::atan2_deg(f64::from(dy), f64::from(dx)) - 90.0).rem_euclid(360.0);
            r.world.things[ti].rotation = facing_matrix(yaw);
            r.world.things[ti].euler = None;
            r.sim.things[ti].yaw = yaw;
        });
    }
}

impl PartyCast for Handle {
    fn cast_lookup(&self, cast_id: &str) -> Guid {
        let id = cast_id.to_ascii_lowercase();
        let st = self.st();
        st.sys
            .thing
            .cast
            .iter()
            .find(|(c, _)| *c == id)
            .map_or(0, |(_, g)| *g)
    }
}

impl Movement for Handle {
    fn move_kind(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| match r.sim.things[ti].move_kind {
            MoveKind::None => 0,
            MoveKind::Walker => 1,
            MoveKind::Tracker => 2,
            MoveKind::Physics => 3,
        })
        .unwrap_or(0)
    }

    fn set_move_kind(&self, thing: Guid, kind: i32) {
        if let Some(k) = MoveKind::from_code(kind) {
            self.on(thing, |r, ti, _| r.sim.things[ti].move_kind = k);
        }
    }

    fn collide_type(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| match r.sim.things[ti].shape {
            ShapeKind::None => 0,
            ShapeKind::Sphere => 1,
            ShapeKind::Cylinder => 2,
            ShapeKind::Box => 3,
        })
        .unwrap_or(0)
    }

    fn set_collide_type(&self, thing: Guid, shape: i32) {
        self.on(thing, |r, ti, _| r.sim.set_collide_type(ti, shape));
    }

    fn collide_radius(&self, thing: Guid) -> f32 {
        self.on(thing, |r, ti, _| r.sim.things[ti].radius as f32)
            .unwrap_or(0.0)
    }

    fn set_collide_radius(&self, thing: Guid, radius: f32) {
        self.on(thing, |r, ti, _| {
            r.sim.things[ti].radius = f64::from(radius)
        });
    }

    fn collide_height(&self, thing: Guid) -> f32 {
        self.on(thing, |r, ti, _| r.sim.things[ti].height as f32)
            .unwrap_or(0.0)
    }

    fn set_collide_height(&self, thing: Guid, h: f32) {
        self.on(thing, |r, ti, _| r.sim.things[ti].height = f64::from(h));
    }

    fn position(&self, thing: Guid) -> Vec3 {
        self.on(thing, |r, ti, _| r.world.things[ti].position)
            .unwrap_or([0.0; 3])
    }

    fn set_position(&self, thing: Guid, pos: Vec3) {
        let exited = self
            .on(thing, |r, ti, i| {
                r.sim.set_position(ti, pos.map(f64::from));
                r.sync_from_sim();
                // `natives thing` rev 10 §6.2: the orientation is kept up to one Euler round trip of the rotation
                // the thing has at the call (repeated calls compound).
                let rot = vtm_game::world::orient::round_trip(&r.world.things[ti].rotation);
                r.keep_rotation(ti, rot, None);
                // `movement` rev 7 §9.1: the sector rule with its carry-over (a remembered region the new
                // sector does not list gets `exited` at once), no region test: the next walk or tracker step
                // compares with the state remembered before.
                let mut out = Vec::new();
                r.region_update(ti, i, false, &mut out);
                out
            })
            .unwrap_or_default();
        for e in &exited {
            self.deliver_now(e);
        }
    }

    fn velocity(&self, thing: Guid) -> Vec3 {
        self.on(thing, |r, ti, _| r.sim.velocity(ti).map(|v| v as f32))
            .unwrap_or([0.0; 3])
    }

    fn set_velocity(&self, thing: Guid, v: Vec3) {
        self.on(thing, |r, ti, _| r.sim.set_velocity(ti, v.map(f64::from)));
    }

    fn rot_velocity(&self, thing: Guid) -> Vec3 {
        self.on(thing, |r, ti, _| r.sim.rot_velocity(ti).map(|v| v as f32))
            .unwrap_or([0.0; 3])
    }

    fn set_rot_velocity(&self, thing: Guid, w: Vec3) {
        self.on(thing, |r, ti, _| {
            r.sim.set_rot_velocity(ti, w.map(f64::from))
        });
    }

    fn physics_flags(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| {
            r.sim.physics_flags(ti).map_or(0, |f| f as i32)
        })
        .unwrap_or(0)
    }

    fn set_physics_flags(&self, thing: Guid, flags: i32) {
        self.on(thing, |r, ti, _| r.sim.set_physics_flags(ti, flags as u32));
    }
    fn move_in_progress(&self, thing: Guid) -> bool {
        self.on(thing, |r, ti, _| r.sim.is_moving(ti))
            .unwrap_or(false)
    }

    fn stop_move(&self, thing: Guid) {
        // `animation` §9.3: the standard motion is chosen at the stop itself (O `combat` t = 59: the swing's stop
        // requests `szlachtastand2`, a `variable` clip, before the attack motion and its foley).
        let mut guard = self.st();
        let st = &mut *guard;
        let (Some(run), Some(install), Some(clips), Some(mut rng)) = (
            st.running.as_mut(),
            st.install.as_ref(),
            st.clips.as_mut(),
            st.rand.clone(),
        ) else {
            return;
        };
        let Some(ti) = run.index_of(thing) else {
            return;
        };
        run.sim.stop(ti);
        if run.sim.take_idle_of(ti) {
            // `world` §13.5 item 1: the end of a walk of the controlled character ends the walk marker.
            if run.controlled() == Some(ti) {
                run.scene.queued.end_walk_marker();
            }
            crate::game::request_standard(install, run, ti, clips, &mut rng);
        }
        // `foley` §4.1 rev 8: the stop's `stopmove` and `scuff_*` sound in the update that stops the walk
        // (O `m4/movement_dense` t 210: `#6`'s walk stopped by its attack start), not one update later.
        let stopped = run.sim.take_walk_stop_of(ti)
            && !run.gone[ti]
            && run.world.things[ti].is_living(&install.codex);
        drop(guard);
        if stopped {
            self.walk_foley(thing, false);
        }
    }

    fn num_frames(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.sim.things[ti].track.len() as i32)
            .unwrap_or(0)
    }

    fn frame(&self, thing: Guid, index: i32) -> Frame {
        self.on(thing, |r, ti, _| {
            r.sim.things[ti].track.get(index as usize).map(|f| Frame {
                position: f.pos.map(|v| v as f32),
                angles: f.angles.map(|v| v as f32),
            })
        })
        .flatten()
        .unwrap_or(Frame {
            position: [0.0; 3],
            angles: [0.0; 3],
        })
    }

    fn set_frame_position(&self, thing: Guid, index: i32, pos: Vec3) {
        self.on(thing, |r, ti, _| {
            if let Some(f) = r.sim.things[ti].track.get_mut(index as usize) {
                f.pos = pos.map(f64::from);
            }
        });
    }

    fn set_frame_angles(&self, thing: Guid, index: i32, angles: Vec3) {
        self.on(thing, |r, ti, _| {
            if let Some(f) = r.sim.things[ti].track.get_mut(index as usize) {
                f.angles = angles.map(f64::from);
            }
        });
    }

    fn set_frames(&self, thing: Guid, frames: Vec<Frame>) {
        self.on(thing, |r, ti, _| {
            r.sim.things[ti].track = frames
                .iter()
                .map(|f| TrackFrame {
                    pos: f.position.map(f64::from),
                    angles: f.angles.map(f64::from),
                })
                .collect();
        });
    }

    fn reset_movement(&self, thing: Guid) {
        // `natives thing` §7 `AllocateFrames`: the tracker's own angle state becomes (0, 0, 0), not the thing's
        // angles; the thing keeps its orientation until a move turns it (O `m5/thing_natives`: box `#1` keeps yaw
        // 314.988 in the tick of `AllocateFrames` and `MoveToFrame`, 2.97 one tick later; yaw 90 after the second
        // `AllocateFrames` of t 170, no move following). The reset is not written back to the thing.
        self.on(thing, |r, ti, _| {
            r.sim.reset_movement(ti);
            r.angles[ti] = r.sim.things[ti].angles;
        });
    }

    fn cur_frame(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.sim.track_frames(ti).0)
            .unwrap_or(-1)
    }

    fn goal_frame(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.sim.track_frames(ti).1)
            .unwrap_or(-1)
    }
    fn move_to_frame(&self, thing: Guid, frame: i32, speed: f32) {
        // `scripts` §6.2: no track move starts on a network game's client.
        if self.net_client() {
            return;
        }
        self.on(thing, |r, ti, _| {
            r.sim.move_to_frame(ti, frame, f64::from(speed))
        });
    }

    fn rotate_about(&self, thing: Guid, frame: i32, pivot: Vec3, amounts: Vec3, seconds: f32) {
        self.on(thing, |r, ti, _| {
            r.sim.rotate_about(
                ti,
                frame,
                pivot.map(f64::from),
                amounts.map(f64::from),
                f64::from(seconds),
            )
        });
    }
}

impl Projectiles for Handle {
    fn fire(&self, shooter: Guid, template: &str, aim: Aim, offset: Vec3) -> Guid {
        self.native_fire(shooter, template, aim, offset)
    }
}

impl Items for Handle {
    fn spawn_treasure(&self, at: Guid, class: i32, force: bool) -> Guid {
        self.rpg()
            .map_or(0, |r| r.items.spawn_treasure(at, class, force))
    }
}

impl RenderModel for Handle {
    fn has_model(&self, thing: Guid) -> bool {
        // `natives thing` rev 17 §9.1: a thing has a model when its templates name a model file or its
        // scene record carries an inline mesh (a region's volume mesh included).
        self.on(thing, |r, ti, _| {
            let t = &r.world.things[ti];
            t.model.is_some()
                || crate::game::scene_record(&r.world, t).is_some_and(|rec| rec.mesh.is_some())
        })
        .unwrap_or(false)
    }

    fn bone_count(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| {
            r.anims[ti]
                .as_ref()
                .map_or(0, |a| a.model.bones.len() as i32)
        })
        .unwrap_or(0)
    }

    /// The thing's one render-flag word: the collected template value (id 8) until a
    /// script writes the word, then the written word.
    fn render_flags(&self, thing: Guid) -> i32 {
        let written = self
            .st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.render_flags);
        written.unwrap_or_else(|| {
            self.on(thing, |r, ti, _| {
                crate::scene3d::template_render_flags(&r.world.things[ti])
            })
            .unwrap_or(0)
        })
    }

    fn set_render_flags(&self, thing: Guid, flags: i32) {
        self.ext(thing, |e| e.render_flags = Some(flags));
    }

    fn set_model(&self, thing: Guid, model: &str) -> bool {
        let mut name = model.to_owned();
        if !name.contains('.') {
            name.push_str(".nod");
        }
        self.on(thing, |r, ti, i| {
            let cur = r.world.things[ti].model.clone();
            let Some(cur) = cur else { return false };
            if cur.eq_ignore_ascii_case(name.as_bytes()) {
                return true;
            }
            let Some(new) = r.assets.model(i, name.as_bytes()) else {
                return false;
            };
            let Some(a) = r.anims[ti].as_mut() else {
                // No animation player: the model is replaced as long as it loads.
                r.world.things[ti].model = Some(name.as_bytes().to_vec());
                return true;
            };
            if a.model.bones.len() != new.bones.len() {
                return false;
            }
            a.model = new;
            r.world.things[ti].model = Some(name.as_bytes().to_vec());
            true
        })
        .unwrap_or(false)
    }

    /// §9.1: the model's fade value, at once or as a ramp in the model update; the scene
    /// draws the thing and its sub-models with it ([`crate::scene3d::scene_hook`]).
    fn set_alpha(&self, thing: Guid, alpha: f32, ms: f32) {
        self.ext(thing, |e| {
            e.alpha = Some(ModelAlpha::set(e.alpha, alpha, ms))
        });
    }
    /// §9.1: the model's draw scale about its origin; drawing only (collision, attachment points and bones unchanged).
    fn set_scale(&self, thing: Guid, scale: Vec3, seconds: f32) {
        self.ext(thing, |e| {
            e.scale = Some(ModelScale::set(e.scale, scale, seconds))
        });
    }
    /// §9.1: the last call wins (priority bits have no effect); the renderer resolves the material (an unknown name
    /// falls back to the default material).
    fn set_shell(&self, thing: Guid, material: &str, flags: i32, from: f32, to: f32, seconds: f32) {
        if !self.has_model(thing) {
            return;
        }
        let shell = render::world3d::effects::Shell::new(material, flags, from, to, seconds);
        self.st().sys.thing.give_shell(thing, shell);
        // The material is looked up at the call (resolved by the renderer at its next frame).
        self.run(|r, _| crate::scene3d::loads::add_materials(r, &[material.as_bytes().to_vec()]));
    }
    fn end_shell(&self, thing: Guid) {
        self.ext(thing, |e| e.shell = None);
    }
}

impl Handle {
    /// A motion request; `head`: the request is one of the engine's events (a feed, an awaken,
    /// an unstake, …), whose body motion starts the member's head motion of `hud` §6 "When"; a death motion on
    /// a living member starts none.
    fn play_motion_with_head(
        &self,
        thing: Guid,
        motion: i32,
        base: bool,
        speed: f32,
        head: bool,
    ) -> i32 {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips)) = (st.running.as_mut(), st.clips.as_mut()) else {
            return -1;
        };
        let Some(ti) = run.index_of(thing) else {
            return -1;
        };
        let mut rng = st.rand.clone().expect("random generator");
        let (player, set) = match run.anims[ti].as_mut() {
            Some(a) => {
                let set = a.set.clone();
                (Some(&mut a.player), set)
            }
            None => (None, None),
        };
        let ms = vtm_game::anim::motion::play_motion_set_mode(
            player,
            set.as_deref(),
            clips,
            motion,
            base,
            speed,
            &mut rng,
        );
        if !head {
            return ms;
        }
        let body = u16::try_from(motion).unwrap_or(0);
        let living = st
            .install
            .as_ref()
            .is_some_and(|i| run.world.things[ti].actor_flags & i.codex.actor_flag("DEAD") == 0);
        let torpor = vtm_formats::nms::BODY_KEYS
            .get(usize::from(body).wrapping_sub(1))
            .and_then(|n| vtm_game::ui::hud::head_for_body(n))
            == Some("head_torpor");
        if ms >= 0 && !(torpor && living) {
            crate::game::head_follow_body(run, clips, ti, body, &mut rng);
        }
        ms
    }
}

impl Animation for Handle {
    fn play_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        self.play_motion_with_head(thing, motion, base, speed, true)
    }

    fn play_script_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        // `hud` rev 19 §6 "When": the head follows the events of the table only, never the body's
        // clips: a body motion a script plays starts no head motion (O-consistent `m5/newgame` t 1019, Christof's
        // scripted `deathslow`, his head idle after the location change of t 3112).
        let r = self.play_motion_with_head(thing, motion, base, speed, false);
        // `messages thing` §7.1: a network game's host tells the thing's location.
        self.net_send_motion(thing, motion, base, speed);
        r
    }

    fn stop_motion(&self, thing: Guid) {
        self.on(thing, |r, ti, _| {
            r.anims[ti].as_mut().map(|a| a.player.stop_base())
        });
    }

    fn stop_action(&self, thing: Guid) {
        self.on(thing, |r, ti, _| {
            r.anims[ti].as_mut().map(|a| a.player.stop_action())
        });
    }

    fn set_frozen(&self, thing: Guid, frozen: bool) {
        self.on(thing, |r, ti, _| {
            r.anims[ti].as_mut().map(|a| a.player.set_frozen(frozen))
        });
    }

    fn find_tag(&self, thing: Guid, tag: i32) -> Option<(i32, Vec3)> {
        let id = u8::try_from(tag).ok()?;
        self.on(thing, |r, ti, _| {
            let set = r.anims[ti].as_ref()?.set.clone()?;
            let a = set.attach.iter().find(|a| a.id == id)?;
            Some((a.bone, a.offset))
        })
        .flatten()
    }
}

impl Attachments for Handle {
    fn parent(&self, thing: Guid) -> Guid {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.parent)
            .map_or(0, |p| p.0)
    }

    fn children(&self, thing: Guid) -> Vec<Guid> {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .map(|e| e.children.clone())
            .unwrap_or_default()
    }

    fn attach(&self, parent: Guid, child: Guid, bone: i32, offset: Vec3, flags: i32) {
        // The link rotation: the matrix of the child's reported angles at the call; flag 32768:
        // the identity.
        let link_rot = if flags & 32768 != 0 {
            vtm_game::world::orient::IDENTITY
        } else {
            self.on(child, |r, ti, _| {
                let [pitch, roll, yaw] = r.world.things[ti].reported_orientation();
                vtm_game::world::orient::matrix_of_euler([pitch as f32, roll as f32, yaw as f32])
            })
            .unwrap_or(vtm_game::world::orient::IDENTITY)
        };
        let seq = {
            let mut st = self.st();
            st.sys.thing.links_made += 1;
            st.sys.thing.links_made
        };
        self.ext(child, |e| {
            e.parent = Some((parent, bone, offset, flags));
            e.link_rot = Some(link_rot);
            e.link_seq = seq;
        });
        self.ext(parent, |e| e.children.push(child));
        // `animation` §6.4 rev 13, rev 17: a link to a bone made before the location's first update (the scripts
        // of the location-load tick: no frame drawn yet) reads the parent's pose now, and that update does not
        // evaluate it again, so in the location's first frame the child stands at
        // the pose of before the update (O `m6/rand_start_probe10` `level_loaded`: `spawn:torchflame#1` on Anezka's
        // bone 17 at the frame-0 pose, not at the listed frame 0.96).
        if bone >= 0 {
            self.on(parent, |r, ti, _| {
                if r.frame_no == 0
                    && let Some(a) = r.anims[ti].as_mut()
                {
                    a.player.ensure_pose(1);
                }
            });
        }
        // The child takes the parent's pose at once: its position (with the link offset) and its rotation; a
        // child the attachment rule never moves (a cycle, §10 normative) keeps that pose.
        let pose = self.on(parent, |r, ti, _| {
            let t = &r.world.things[ti];
            (t.position, t.rotation, t.sector)
        });
        if let Some((pos, rot, sector)) = pose {
            self.on(child, |r, ti, _| {
                let p = if flags & 16384 != 0 {
                    pos
                } else {
                    let mut p = pos;
                    for (k, o) in offset.iter().enumerate() {
                        for (a, pa) in p.iter_mut().enumerate() {
                            *pa += o * rot[k][a];
                        }
                    }
                    p
                };
                r.sim.set_position(ti, p.map(f64::from));
                r.sync_from_sim();
                r.keep_rotation(ti, rot, None);
                let t = &mut r.world.things[ti];
                t.position = p;
                t.sector = sector;
            });
        }
    }

    fn detach(&self, child: Guid) {
        let link = self.ext(child, |e| e.parent.take());
        if let Some((p, _, _, flags)) = link {
            self.ext(p, |e| e.children.retain(|&c| c != child));
            // §10: a link made with `ATTACH_FLAG_AUTOREMOVE` removes the child when `DetachThing` or
            // `DetachAllThings` ends it.
            if flags & 1 != 0 {
                ThingRegistry::remove(self, child);
            }
        }
    }
}

impl DynamicLights for Handle {
    fn has_light(&self, thing: Guid) -> bool {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .is_some_and(|e| e.light.is_some())
    }

    fn create_light(&self, thing: Guid, light: NewLight) {
        // `world` rev 28 §9.3: the light's place is written only by its thing's own update, the
        // bringing alive and a load's restore; a call after the thing's update of the frame and before the frame's
        // world draw leaves it at the origin in that draw. A call at a tick point (before the updates) or in the
        // end-of-frame work is placed by the next update.
        let origin = self.st().sys.thing.updates_done;
        self.ext(thing, |e| {
            e.light_at_origin = origin;
            e.light_init = true;
            e.light = Some(Light {
                colour: light.colour,
                base: light.intensity,
                intensity: light.intensity,
                radius: light.radius,
                style: light.style,
                material: light.material.to_owned(),
                template: false,
            })
        });
    }

    fn remove_light(&self, thing: Guid) {
        self.ext(thing, |e| {
            e.light_init = true;
            e.light = None;
        });
    }

    fn intensity(&self, thing: Guid) -> f32 {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.light.as_ref().map(|l| l.intensity))
            .unwrap_or(0.0)
    }

    fn set_intensity(&self, thing: Guid, v: f32) {
        self.ext(thing, |e| {
            if let Some(l) = e.light.as_mut() {
                l.intensity = v
            }
        });
    }

    fn radius(&self, thing: Guid) -> f32 {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.light.as_ref().map(|l| l.radius))
            .unwrap_or(0.0)
    }

    fn set_radius(&self, thing: Guid, v: f32) {
        self.ext(thing, |e| {
            if let Some(l) = e.light.as_mut() {
                l.radius = v
            }
        });
    }

    fn colour(&self, thing: Guid) -> Vec3 {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.light.as_ref().map(|l| l.colour))
            .unwrap_or([0.0; 3])
    }

    fn set_colour(&self, thing: Guid, rgb: Vec3) {
        self.ext(thing, |e| {
            if let Some(l) = e.light.as_mut() {
                l.colour = rgb
            }
        });
    }

    fn material(&self, thing: Guid) -> Option<String> {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.light.as_ref().map(|l| l.material.clone()))
    }

    fn set_material(&self, thing: Guid, name: &str) -> bool {
        // As every material lookup: an unknown name gives `dflt`; false when even that fails.
        let found = self
            .run(|_, i| {
                use vtm_formats::archive::Resource;
                let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
                    let mut o = i.res.open_resource(&i.fs, &Resource::Material(script))?;
                    Some(vtm_formats::text::read_lines(&mut o.stream))
                };
                let mut images = vtm_formats::nam::LookupImages::new(
                    &i.fs,
                    &i.res,
                    vtm_formats::tga::TextureMode::Bits16,
                );
                vtm_formats::nam::resolve(name.as_bytes(), &mut scripts, &mut images).map(|r| {
                    match r.origin {
                        vtm_formats::nam::Origin::Default(_) => "dflt".to_owned(),
                        _ => name.to_owned(),
                    }
                })
            })
            .flatten();
        let Some(found) = found else { return false };
        self.ext(thing, |e| match e.light.as_mut() {
            Some(l) => {
                l.material = found;
                true
            }
            None => false,
        })
    }

    fn style(&self, thing: Guid) -> i32 {
        self.st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.light.as_ref().map(|l| l.style))
            .unwrap_or(0)
    }

    fn set_style(&self, thing: Guid, style: i32) {
        self.ext(thing, |e| {
            if let Some(l) = e.light.as_mut() {
                l.style = style
            }
        });
    }
}

impl Handle {
    /// The thing's emitter copy, built from its template's particle-name modifier (id 119) at the first use.
    fn with_emitter<T>(&self, thing: Guid, f: impl FnOnce(&mut Emitter) -> T) -> Option<T> {
        let built = self
            .st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.emitter.clone());
        let em = match built {
            Some(e) => e,
            None => {
                let e = self
                    .on(thing, |r, ti, i| {
                        let m = r.world.things[ti].modifier(id::PARTICLES)?;
                        i.tables.particles.get(m.name()).map(Emitter::of)
                    })
                    .flatten();
                self.ext(thing, |x| x.emitter = Some(e.clone()));
                e
            }
        };
        em?;
        self.ext(thing, |x| {
            x.emitter.as_mut().and_then(|e| e.as_mut()).map(f)
        })
    }
}

impl Particles for Handle {
    fn emitter_kind(&self, thing: Guid) -> Option<i32> {
        self.with_emitter(thing, |e| e.kind)
    }

    fn emitter_name(&self, thing: Guid) -> String {
        self.with_emitter(thing, |e| e.name.clone())
            .unwrap_or_default()
    }

    fn int_member(&self, thing: Guid, m: IntMember) -> i32 {
        self.with_emitter(thing, |e| e.ints.get(&m).copied().unwrap_or(0))
            .unwrap_or(-1)
    }

    fn set_int_member(&self, thing: Guid, m: IntMember, v: i32) {
        self.with_emitter(thing, |e| e.ints.insert(m, v));
    }

    fn float_member(&self, thing: Guid, m: FloatMember) -> f32 {
        self.with_emitter(thing, |e| e.floats.get(&m).copied().unwrap_or(0.0))
            .unwrap_or(-1.0)
    }

    fn set_float_member(&self, thing: Guid, m: FloatMember, v: f32) {
        self.with_emitter(thing, |e| e.floats.insert(m, v));
    }

    fn colour_member(&self, thing: Guid, m: ColourMember) -> u32 {
        self.with_emitter(thing, |e| e.colours.get(&m).copied().unwrap_or(0))
            .unwrap_or(0)
    }

    fn set_colour_member(&self, thing: Guid, m: ColourMember, argb: u32) {
        self.with_emitter(thing, |e| e.colours.insert(m, argb));
    }

    fn set_hidden(&self, thing: Guid, hidden: bool) {
        self.with_emitter(thing, |e| e.hidden = hidden);
    }
}

impl Handle {
    /// The foley sets of a location's things and every sound their entries name, loaded when the location starts.
    pub fn preload_foley(&self) {
        // In a chronicle the party's player is not a thing of the location's scene files: its set is the one the
        // chronicle's player was given (O: `m5/quest_chronicle` asks for `playerChristofHuman.nag` at the new game),
        // which this preload does not establish; the party's own sets are left out there. The default weapon the
        // player takes when the chronicle start makes it is loaded with its foley set (`load` rev 15 §3.2, §4.4:
        // `weaponfists.nag` and its 16 `fist_*` sounds at t 33 of `m5/newgame`).
        let chronicle = self.st().chron.as_ref().is_some_and(|c| !c.stem.is_empty());
        let things: Vec<(Guid, bool)> = self
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti] || (chronicle && r.world.party.contains(&ti)))
                    .map(|ti| (r.guid(ti), chronicle && r.world.party.contains(&ti)))
                    .collect()
            })
            .unwrap_or_default();
        for (g, party) in things {
            if party {
                if let Some(n) = self.wielded_foley_file(g) {
                    self.preload_foley_set(&n);
                }
            } else {
                self.preload_thing_foley(g);
            }
        }
    }

    /// The foley set file of the weapon thing `g` wields (template modifier 6 of its wielded template).
    pub(crate) fn wielded_foley_file(&self, g: Guid) -> Option<Vec<u8>> {
        self.on(g, |r, ti, i| {
            r.world.things[ti].wielded.as_ref().and_then(|w| {
                let mods =
                    vtm_game::world::modifiers::collect_template(w.as_bytes(), &i.tables.templates)
                        .ok()?;
                vtm_game::world::modifiers::find(&mods, id::FOLEY).map(|m| m.name().to_vec())
            })
        })
        .flatten()
    }

    /// Loads the foley set of one built thing and of the weapon it wields, with every sound their entries name
    /// (`load` §3.2, template modifier 6; also for a thing created while the location runs, by a script or a
    /// driver step, §6.2).
    pub fn preload_thing_foley(&self, g: Guid) {
        if self.0.net_defer_foley.get() {
            self.0.net_deferred_foley.borrow_mut().push(g);
            return;
        }
        let weapon = self.wielded_foley_file(g);
        // The set a script gave the thing, else its template's.
        if let Some(n) = self.thing_foley_file(g) {
            self.preload_foley_set(&n);
        }
        if let Some(n) = weapon {
            self.preload_foley_set(&n);
        }
    }

    /// A network game's host: the foley sounds of the client players made in an earlier session update
    /// ([`super::Live::net_deferred_foley`]), read now. The entry's answer `session` §18.4 waits for the
    /// session's next update; reading a player's
    /// some 170 sound and lip files in the update that made it delayed that answer by the time of the reads, so they are read after it.
    pub fn net_late_foley(&self, things: Vec<Guid>) {
        for g in things {
            if self.on(g, |_, _, _| ()).is_some() {
                self.preload_thing_foley(g);
            }
        }
    }

    /// Loads a foley set and every sound its entries name (`load` §3.2; the UI set `ui.nag` at the module start,
    /// `startup loop` §2.4).
    pub fn preload_foley_set(&self, name: &[u8]) {
        if name.is_empty() {
            return;
        }
        let Some(set) = self.foley_set(name) else {
            return;
        };
        for e in &set.entries {
            let name = String::from_utf8_lossy(&e.sound).into_owned();
            if !name.is_empty() {
                self.sound_exists(&name);
            }
        }
    }

    /// A foley set by file name.
    pub(crate) fn foley_set(
        &self,
        name: &[u8],
    ) -> Option<std::rc::Rc<vtm_formats::ent::foley::FoleySet>> {
        let key = name.to_ascii_lowercase();
        if let Some(s) = self.st().sys.thing.foley_sets.get(&key) {
            return s.clone();
        }
        let set = {
            let st = self.st();
            st.install.as_ref().and_then(|i| {
                let mut o = i
                    .res
                    .open_resource(&i.fs, &vtm_formats::archive::Resource::Foley(&key))?;
                let mut bytes = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = o.stream.read(&mut buf, 1, 4096);
                    if n == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                let assets = vtm_formats::ent::InstallAssets::new(&i.fs, &i.res);
                Some(std::rc::Rc::new(vtm_formats::ent::foley::FoleySet::parse(
                    &bytes, &assets,
                )))
            })
        };
        self.st().sys.thing.foley_sets.insert(key, set.clone());
        set
    }

    /// The file name of the thing's foley set: the one a script set, else its template's (`foley` §1, template
    /// modifier 6).
    pub fn thing_foley_file(&self, thing: Guid) -> Option<Vec<u8>> {
        if let Some(n) = self
            .st()
            .sys
            .thing
            .ext
            .get(&thing)
            .and_then(|e| e.foley.clone())
        {
            return Some(n.into_bytes());
        }
        self.on(thing, |r, ti, _| {
            r.world.things[ti]
                .modifier(id::FOLEY)
                .map(|m| m.name().to_vec())
                .filter(|n| !n.is_empty())
        })
        .flatten()
    }

    /// Plays foley event `event` (0..150, the game's actor order) of the thing's set (`natives thing` §13,
    /// `foley` §3): with n > 1 entries one draw r of the shared generator picks entry r mod n counted from the
    /// event's last line; a `local` entry plays as a 2D sound, any other on the thing (and sets
    /// `THING_FLAG_SOUNDLINK`). The voice tag, 0 when nothing plays.
    pub fn play_foley_event(&self, thing: Guid, event: i32) -> i32 {
        match self.thing_foley_file(thing) {
            Some(n) => self.play_foley_of(&n, event, thing),
            None => {
                // `neutral dump` rev 31 §6.9 `foley`: a traced walker without a foley set (`set` false).
                self.trace_foley_skipped(thing, event, false);
                0
            }
        }
    }

    /// The walker trace record's `foley` event of an event that plays nothing before its entry choice:
    /// no foley set, or (`silent`) `THING_FLAG_SILENT`.
    fn trace_foley_skipped(&self, thing: Guid, event: i32, silent: bool) {
        if !crate::wtrace::active() {
            return;
        }
        let set = silent && self.thing_foley_file(thing).is_some();
        let rec = self.on(thing, |r, ti, _| {
            crate::wtrace::foley_open(r, ti, event, set)
        });
        if let Some(Some(mut rec)) = rec {
            rec.silent = silent;
        }
    }

    /// The walker trace record's `foley` event of event `event` of set file `set_file` played at `thing`, when the
    /// set is the thing's own; `None` otherwise.
    fn trace_foley_open(
        &self,
        set_file: &[u8],
        event: i32,
        thing: Guid,
    ) -> Option<crate::wtrace::FoleyRec> {
        if !crate::wtrace::active()
            || !self
                .thing_foley_file(thing)
                .is_some_and(|n| n.eq_ignore_ascii_case(set_file))
        {
            return None;
        }
        self.on(thing, |r, ti, _| {
            crate::wtrace::foley_open(r, ti, event, true)
        })
        .flatten()
    }

    /// The foley set file of a template (modifier 6), if it names one.
    pub fn template_foley_file(&self, template: &str) -> Option<Vec<u8>> {
        self.run(|_, i| {
            let mods = vtm_game::world::modifiers::collect_template(
                template.as_bytes(),
                &i.tables.templates,
            )
            .ok()?;
            vtm_game::world::modifiers::find(&mods, id::FOLEY)
                .map(|m| m.name().to_vec())
                .filter(|n| !n.is_empty())
        })
        .flatten()
    }

    /// Whether the foley set file has an entry for the event.
    pub fn foley_knows(&self, set_file: &[u8], event: i32) -> bool {
        use vtm_formats::ent::foley::Event as FoleyEvent;
        let Some(ev) = FoleyEvent::from_index(i64::from(event)) else {
            return false;
        };
        self.foley_set(set_file)
            .is_some_and(|s| s.entries_of(ev).next().is_some())
    }

    /// Plays foley event `event` of the set file `set_file` at thing `thing` (as [`Self::play_foley_event`]).
    pub fn play_foley_of(&self, set_file: &[u8], event: i32, thing: Guid) -> i32 {
        self.play_foley_at(set_file, event, thing, false)
    }

    /// As [`Self::play_foley_of`] at a thing record whether or not it is in the world (a held item plays where it
    /// last was, m6-int-scn2).
    pub fn play_foley_record(&self, set_file: &[u8], event: i32, thing: Guid) -> i32 {
        self.play_foley_at(set_file, event, thing, true)
    }

    fn play_foley_at(&self, set_file: &[u8], event: i32, thing: Guid, any: bool) -> i32 {
        use vtm_formats::ent::foley::{Event as FoleyEvent, flag};
        use vtm_game::anim::random::RandomSource;
        let Some(ev) = FoleyEvent::from_index(i64::from(event)) else {
            return 0;
        };
        // `neutral dump` rev 31 §6.9: the walker trace record's `foley` event, written when it is dropped.
        let mut rec = self.trace_foley_open(set_file, event, thing);
        let Some(set) = self.foley_set(set_file) else {
            if let Some(r) = rec.as_mut() {
                r.set = false;
            }
            return 0;
        };
        let entries: Vec<_> = set.entries_of(ev).collect();
        if let Some(r) = rec.as_mut() {
            r.n = entries.len();
        }
        let entry = match entries.len() {
            0 => return 0,
            1 => {
                if let Some(r) = rec.as_mut() {
                    r.entry = Some(0);
                }
                entries[0]
            }
            n => {
                let Some(mut rand) = self.st().rand.clone() else {
                    return 0;
                };
                let _f = vtm_platform::draws::family_with(|| {
                    vtm_platform::draws::fam::foley_entry(
                        ev.actor_word().unwrap_or("(unused event)"),
                    )
                });
                let r = rand.next_rand() as usize;
                if let Some(t) = rec.as_mut() {
                    t.r = Some(r as u32);
                    t.entry = Some(r % n);
                }
                entries[n - 1 - r % n]
            }
        };
        if let Some(r) = rec.as_mut() {
            r.range = Some(entry.range);
            if !entry.sound.is_empty() {
                r.sound = Some(crate::wtrace::sound_key(&String::from_utf8_lossy(
                    &entry.sound,
                )));
            }
        }
        let Some(sound) = self.0.sound.borrow().clone() else {
            return 0;
        };
        let at = |r: &mut crate::game::Running, ti: usize, _: &vtm_game::world::Install| {
            (r.world.things[ti].position, r.world.things[ti].key.text())
        };
        let found = if any {
            self.on_record(thing, at)
        } else {
            self.on(thing, at)
        };
        let Some((pos, key)) = found else {
            if let Some(r) = rec.as_mut().filter(|r| r.sound.is_some()) {
                r.world = Some(false);
            }
            return 0;
        };
        // `foley` rev 8 / 9 §4.1: after the entry choice, a thing that sounds outside the viewer's
        // world (a carried item, in no world) plays nothing; the test is made on the thing the event is played at.
        if any
            && self.on(thing, |_, _, _| ()).is_none()
            && self.run(|r, _| r.viewer().is_some()).unwrap_or(false)
        {
            if let Some(r) = rec.as_mut().filter(|r| r.sound.is_some()) {
                r.world = Some(false);
            }
            return 0;
        }
        let name = String::from_utf8_lossy(&entry.sound).into_owned();
        let loops = if entry.flags & flag::LOOPING != 0 {
            0
        } else {
            1
        };
        let local = entry.flags & flag::LOCAL != 0;
        if let Some(r) = rec.as_mut().filter(|r| r.sound.is_some()) {
            r.world = Some(true);
            r.positional = Some(!local);
            if !local {
                let l = vtm_game::services::misc::ScriptSounds::listener_position(self);
                let d2: f64 = (0..3)
                    .map(|k| (f64::from(pos[k]) - f64::from(l[k])).powi(2))
                    .sum();
                r.dist = Some(d2.sqrt());
            }
        }
        // `natives actor` rev 13 §4.3 "Spoken line": a `voice` entry played on an actor is a spoken line; while the
        // actor's line plays (game time before its end) it does not start at all (the entry choice above is made).
        let voice = entry.flags & flag::VOICE != 0 && !local;
        if voice && self.spoken_line_refuses(thing) {
            return 0;
        }
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        let inst = if local {
            sound
                .borrow_mut()
                .request_2d(&mut log, t, &name, entry.volume, loops)
        } else {
            // `mixer` §1.1 item 3: the foley takes the range test of positional requests (D), with the entry's
            // range from the sound listener's position.
            let listener = vtm_game::services::misc::ScriptSounds::listener_position(self);
            sound.borrow_mut().request_3d_in_range(
                &mut log,
                t,
                &name,
                entry.volume,
                loops,
                pos,
                Some(key.clone()),
                listener,
                entry.range,
                // `load` rev 19 §10: a stereo or MP3 foley sound plays on a 2-D voice with the distance
                // law, applied from its start to the distance from the thing to the listener.
                Some((entry.inner_range, entry.range)),
            )
        };
        self.st().streams.extend(log.events);
        if let Some(r) = rec.as_mut() {
            r.started = inst.is_some();
        }
        if let Some(k) = inst.filter(|_| !local) {
            self.sound_linked(thing);
            // `load` rev 17 §10: range-stopped once the thing is removed.
            self.follow_voice(&sound, k, &key, thing, entry.range, pos);
        }
        // The started line ends at the start's game time + the sound's duration.
        if let Some(i) = inst.filter(|_| voice) {
            let ms = sound.borrow_mut().sample_duration_ms(&name).unwrap_or(0);
            self.start_spoken_line(thing, ms);
            // `lipsync` §4: a sound started on the thing with the voice option starts its lip synchronisation.
            let track = self.sample_lip_track(&name);
            self.start_lips(thing, track, super::conv::SAMPLE_VOICE, Some(i), ms);
        }
        inst.map_or(0, |i| i as i32)
    }
}

impl Handle {
    /// The walk's own foley: `startmove` (2) when a walk starts; `stopmove` (3) and then
    /// `scuff_<surface>` (46 + the surface word index of the material of the standing polygon, `nam` §5.3) when a
    /// running walk pauses or ends; no scuff without a standing polygon or without a material. Each is an ordinary
    /// foley event of the thing (range test from the listener; nothing for a `THING_FLAG_SILENT` thing, as footsteps).
    /// The bounce foley of a physics thing: the
    /// `walk_<surface>` event of the hit surface's material, as a projectile's bounce.
    pub fn bounce_foley(&self, thing: Guid, sector: u32, surface: u32) {
        if self.thing_flags(thing) & self.flag_value("SILENT") as i32 != 0 {
            return;
        }
        let m = self.surface_sound_type(sector, surface);
        if let Some(e) = vtm_game::rpg::combat::types::walk_event(m) {
            self.play_foley_event(thing, i32::from(e.index()));
        }
    }

    pub fn walk_foley(&self, thing: Guid, start: bool) {
        let _raise = crate::wtrace::raise_walk();
        if self.thing_flags(thing) & self.flag_value("SILENT") as i32 != 0 {
            self.trace_foley_skipped(thing, if start { 2 } else { 3 }, true);
            return;
        }
        if start {
            self.play_foley_event(thing, 2);
            return;
        }
        self.play_foley_event(thing, 3);
        if let Surface::Named(m) = self.surface(thing) {
            self.play_foley_event(thing, 46 + i32::from(self.material_surface(m.as_bytes())));
        }
    }

    /// The foley of an animation tag event: types 0–3 a footstep, foley event 28 + the surface
    /// word index of the material under the thing, 35 when the surface has no material, 28 when the
    /// thing stands on no surface; types 7, 9, 11, 12 the events 75, 115, 78, 79. Other types play nothing here.
    pub fn tag_foley(&self, thing: Guid, tag_type: i32) {
        let event = match tag_type {
            0..=3 => match self.surface(thing) {
                Surface::NoFloor => 28,
                Surface::NoMaterial => 35,
                Surface::Named(m) => 28 + i32::from(self.material_surface(m.as_bytes())),
            },
            7 => 75,
            9 => 115,
            11 => 78,
            12 => 79,
            _ => return,
        };
        let _raise = crate::wtrace::raise_tag(thing, tag_type);
        if self.thing_flags(thing) & self.flag_value("SILENT") as i32 != 0 {
            self.trace_foley_skipped(thing, event, true);
            return;
        }
        self.play_foley_event(thing, event);
    }

    /// The material sound type of a level surface: the surface word of the material of the group
    /// that holds the surface; 7 (wood) for a surface without a material.
    pub(super) fn surface_sound_type(&self, sector: u32, surface: u32) -> i32 {
        let name = self.run(|r, _| {
            let level = &r.world.level;
            let sec = level.sectors.get(sector as usize)?;
            let mut first = 0usize;
            for g in &sec.groups {
                let n = usize::from(g.surface_count);
                if (surface as usize) < first + n {
                    return usize::try_from(g.material)
                        .ok()
                        .and_then(|m| level.materials.get(m))
                        .cloned();
                }
                first += n;
            }
            None
        });
        match name.flatten() {
            Some(m) => i32::from(self.material_surface(&m)),
            None => 7,
        }
    }

    /// The surface word index of a material.
    fn material_surface(&self, name: &[u8]) -> u8 {
        self.run(|_, i| {
            use vtm_formats::archive::Resource;
            let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
                let mut o = i.res.open_resource(&i.fs, &Resource::Material(script))?;
                Some(vtm_formats::text::read_lines(&mut o.stream))
            };
            let mut images = vtm_formats::nam::LookupImages::new(
                &i.fs,
                &i.res,
                vtm_formats::tga::TextureMode::Bits16,
            );
            vtm_formats::nam::resolve(name, &mut scripts, &mut images).map(|r| r.material.surface)
        })
        .flatten()
        .unwrap_or(vtm_formats::nam::STONE)
    }

    fn flag_value(&self, suffix: &str) -> u32 {
        self.run(|_, i| i.codex.flag(suffix)).unwrap_or(0)
    }
}

impl SoundSurfaces for Handle {
    fn set_foley(&self, thing: Guid, set: &str) -> bool {
        if !self.exists(thing) {
            return false;
        }
        // Same name as the current set: nothing changes; otherwise the file must exist and load. Either way
        // the set is loaded with every sound its entries name: a chronicle's player is
        // left out of the location's foley preload (O: `m5/quest_chronicle`, `christof_0_0_2194.wav` of
        // `playerChristofHuman.nag` at `level_loaded`).
        if self
            .thing_foley_file(thing)
            .is_some_and(|n| n.eq_ignore_ascii_case(set.as_bytes()))
        {
            self.preload_foley_set(set.as_bytes());
            return true;
        }
        if self.foley_set(set.as_bytes()).is_none() {
            return false;
        }
        self.ext(thing, |e| e.foley = Some(set.to_owned()));
        // Loading a set loads every sound its entries name (`load` §3.2 "foley set"; O: `boot`, the player's
        // `playerChristofHuman.nag` set by the start script brings `christof_0_0_2194.wav`).
        self.preload_foley_set(set.as_bytes());
        true
    }

    fn play_foley(&self, thing: Guid, event: i32) -> i32 {
        let r = self.play_foley_event(thing, event);
        // `scripts` §5.5: `PlayFoleyMode` on the host sends the foley (when it plays).
        if r != 0 {
            self.net_send_foley(thing, thing, event);
        }
        r
    }
    fn surface(&self, thing: Guid) -> Surface {
        // The material of the thing's standing polygon: the material of the group that holds that surface.
        self.on(thing, |r, ti, _| {
            let Some(p) = r.sim.things[ti].standing else {
                return Surface::NoFloor;
            };
            let level = &r.world.level;
            let Some(sec) = level.sectors.get(p.sector as usize) else {
                return Surface::NoFloor;
            };
            let mut first = 0usize;
            for g in &sec.groups {
                let n = usize::from(g.surface_count);
                if (p.surface as usize) < first + n {
                    return usize::try_from(g.material)
                        .ok()
                        .and_then(|m| level.materials.get(m))
                        .map_or(Surface::NoMaterial, |m| {
                            Surface::Named(String::from_utf8_lossy(m).into_owned())
                        });
                }
                first += n;
            }
            Surface::NoMaterial
        })
        .unwrap_or(Surface::NoFloor)
    }
}

impl ThingScripts for Handle {
    fn trigger(&self, thing: Guid, triggerer: i32, trigger_id: i32, params: [f32; 4]) {
        let has_script = self
            .on(thing, |r, ti, _| r.scripts[ti].is_some())
            .unwrap_or(false);
        if has_script {
            self.deliver_now(&Event::triggered(thing, triggerer, trigger_id, params));
        }
    }

    fn release_all_captures(&self, thing: Guid) {
        if let Some(h) = self.host() {
            h.release_all_captures(thing);
        }
    }
}
