//! Small, scene-local groups of the engine’s NPD emitters. A spell can have
//! a seal at the caster, a travelling effect, and a response at the target.
//! Simulation uses private visual random streams instead of the combat or
//! loot generators. Casting and reloading never add world objects.
use super::{Cue, Delivery, Pos, Sign, aura::Auras, palette::Shape};
use crate::{
    particles::{ParticleFrame, View},
    scene3d::reuse::mat_name,
};
use render::world3d::{
    particles::{Definition, Emitter, EmitterFrame, QuickRand, UpdateIn},
    styles::CDraws,
};
use std::collections::HashSet;
use vtm_formats::ent::{Tables, particles::PType};
use vtm_game::world::Thing;

mod shine;
pub(super) use shine::before;

const LIMIT: usize = 8;
const END: u64 = 1180;

#[derive(Default)]
pub(crate) struct Stage {
    playing: Vec<Cast>,
    last_sound: Option<(Sign, u64)>,
    light: shine::Memory,
    pub(super) auras: Auras,
}
struct Visual(u32);
impl CDraws for Visual {
    fn next_c(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        (self.0 >> 16) & 32767
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    Feet,
    Body,
    Target,
    Shot,
    Pulse,
    Trail,
}
struct Layer {
    at: Anchor,
    delay: u64,
    duration: u64,
    emitter: Emitter,
}
/// Capture only live attachments from this frame. When offscreen, an
/// actor may have no pose or no matching bone. Never reuse an old point.
#[derive(Clone, Copy, Default)]
struct Sample {
    time: u64,
    point: Option<Pos>,
}

impl Sample {
    fn at(self, now: u64, origin: Pos, fallback: Pos) -> Pos {
        // A few non-human actors have utility points far from the mesh.
        self.point
            .filter(|p| {
                self.time == now && p.iter().zip(origin).all(|(a, b)| (*a - b).abs() < 245.)
            })
            .unwrap_or(fallback)
    }
}

struct Cast {
    start: u64,
    who: usize,
    to: Option<usize>,
    fixed: Option<Pos>,
    origin: Sample,
    impact: Sample,
    sign: Sign,
    rank: u8,
    worked: bool,
    recipient: bool,
    last: u64,
    layers: Vec<Layer>,
    s: QuickRand,
    c: Visual,
}

pub(super) fn height(mut p: Pos, z: f32) -> Pos {
    p[2] += z;
    p
}
pub(super) fn blend(a: Pos, b: Pos, f: f32) -> Pos {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
}
fn channels(tone: u32) -> Pos {
    [16, 8, 0].map(|s| ((tone >> s) & 255) as f32)
}
fn bell(t: f32) -> f32 {
    (t.clamp(0., 1.) * std::f32::consts::PI).sin().max(0.)
}
/// Where a bolt or a stream is after this share of its way.
fn path(shape: Shape, body: Pos, target: Pos, ratio: f32) -> Pos {
    match shape {
        Shape::Fire => height(blend(body, target, ratio), bell(ratio) * 18.),
        // The pulse travels from the stolen blood to the hand, not
        // from the caster into the victim. Lift it over a melee.
        Shape::Drain => height(blend(target, body, ratio), bell(ratio) * 62.),
        _ => height(blend(body, target, ratio), bell(ratio) * 9.),
    }
}
impl Cast {
    fn add(&mut self, db: &Tables, at: Anchor, name: &[u8], delay: u64, duration: u64) {
        let Some(p) = db.particles.get(name) else {
            return;
        };
        let mut d = Definition::of(p);
        if d.material.is_empty() {
            return;
        }
        let style = self.sign.style();
        let size = if self.recipient {
            24.
        } else {
            match style.shape {
                Shape::Circle => 59.,
                Shape::Hands | Shape::Gaze => 34.,
                _ => 44.,
            }
        };
        // Original permanent spell emitters are cut to a single pulse.
        // Keep the installed texture, colour, spin and direction.
        d.max_particles = d.max_particles.min(32);
        match d.ptype {
            PType::Pad => {
                d.startsize = size;
                d.endsize = size * 0.42;
                d.lifespan = 205.;
            }
            PType::Magic => {
                // Magic uses the interval range. Its single birthrate field
                // only affects other emitter types.
                d.minbirthrate = 31.;
                d.maxbirthrate = 48.;
                d.lifespan = 440.;
                d.startsize = d.startsize.min(13.);
                d.endsize = 2.;
                d.minradius = 8.;
                d.maxradius = 24.;
                d.velocity = [
                    0.,
                    0.,
                    if style.shape == Shape::Arise {
                        102.
                    } else {
                        69.
                    },
                ];
                if at == Anchor::Pulse {
                    d.lifespan = 235.;
                    d.minradius = 1.;
                    d.maxradius = 4.;
                    d.mingrowth = 0.;
                    d.maxgrowth = 4.;
                    d.velocity = [0.; 3];
                    d.minbirthrate = 13.;
                    d.maxbirthrate = 18.;
                    d.startsize = 10.;
                }
            }
            PType::Ring => {
                d.startsize = if self.recipient { 24. } else { 37. };
                d.growthrate = if self.recipient { -24. } else { -43. };
                d.startheight = 8.;
                d.endheight = if self.recipient { 67. } else { 109. };
                d.lifespan = 610.;
                d.numsegs = 22;
            }
            PType::Shock => {
                d.startsize = 63.;
                d.growthrate = -102.;
                d.lifespan = 565.;
                d.count = 1;
            }
            PType::Trail => {
                d.endpos = [0., 0., 87.];
                d.lifespan = 228.;
                d.birthrate = 11.;
            }
            PType::Beam => {
                d.startsize = 10.;
                d.endsize = 2.;
                d.turbulence = 7.;
                d.size = 12.;
                d.lifespan = 540.;
                d.max_particles = 1;
            }
            PType::Gas => {
                d.lifespan = d.lifespan.clamp(160., 385.);
                d.birthrate = d.birthrate.max(21.);
                d.startsize = d.startsize.min(if at == Anchor::Shot { 29. } else { 22. });
                d.maxstartsize = d.maxstartsize.min(31.);
                d.minstartsize = d.minstartsize.min(d.maxstartsize);
                d.growthrate = d.growthrate.clamp(-28., 19.);
                if style.shape == Shape::Veil && name.eq_ignore_ascii_case(b"trail_shadow") {
                    d.lifespan = 360.;
                    d.startsize = 23.;
                    d.minstartsize = 14.;
                    d.maxstartsize = 23.;
                    d.growthrate = 16.;
                }
                if style.shape == Shape::Fire && at == Anchor::Shot {
                    d.birthrate = 10.;
                    let size = 8. + f32::from(self.rank) * 2.5;
                    d.startsize = size;
                    d.minstartsize = size * 0.8;
                    d.maxstartsize = size * 1.1;
                    d.lifespan = 163. + f32::from(self.rank) * 18.;
                    d.growthrate = -43.;
                }
            }
            _ => return,
        }
        let emitter = Emitter::created(d, 1., delay as i64);
        self.layers.push(Layer {
            at,
            delay,
            duration,
            emitter,
        });
    }

    fn compose(&mut self, db: &Tables) {
        use Anchor::*;
        let s = self.sign.style();
        if !self.worked {
            // The magic collapses on the caster. No success mark at a
            // resisting target and no incoming bolt when a roll misses.
            self.add(db, Body, b"invshockwave", 0, 160);
            self.add(db, Body, b"coldMist", 0, 128);
            return;
        }
        if self.recipient {
            self.add(db, Feet, s.pad, 140, 284);
            self.add(db, Body, s.cloud, 174, 197);
            return;
        }
        if self.sign == Sign::Hordes && self.to.is_some() {
            self.add(db, Target, s.pad, 0, 500);
            self.add(db, Target, s.cloud, 21, 409);
            self.add(db, Target, b"coldMist", 98, 306);
            return;
        }
        self.add(db, Feet, s.pad, 0, 500);
        match s.shape {
            Shape::Fire => {
                self.add(db, Shot, s.cloud, 54, 390);
                self.add(db, Target, b"fireball", 441, 185);
                self.add(db, Target, b"redMagic", 423, 215);
                if self.rank >= 3 {
                    self.add(db, Target, b"invshockwave_y", 421, 160);
                }
                if self.rank == 5 {
                    self.add(db, Target, b"fireball", 504, 198);
                }
            }
            Shape::Drain => {
                self.add(db, Shot, s.cloud, 32, 570);
                self.add(db, Pulse, b"redMagic", 67, 430);
                self.add(db, Target, b"bloodMist", 10, 220);
                self.add(db, Body, b"redMagic", 246, 322);
            }
            Shape::Rush => {
                self.add(db, Feet, s.cloud, 0, 331);
                self.add(db, Trail, b"celerityTrail", 0, 800);
            }
            Shape::Gaze => {
                self.add(db, Body, s.cloud, 0, 243);
                if self.to.is_some() {
                    let light: &[u8] = match self.sign {
                        Sign::Dread | Sign::Rage => b"redMagic",
                        Sign::Command | Sign::Summon | Sign::Whisper => b"yellowMagic",
                        Sign::Coil => b"greenMagic",
                        _ => b"blueMagic",
                    };
                    self.add(db, Pulse, light, 62, 262);
                    self.add(db, Target, s.cloud, 298, 307);
                }
            }
            Shape::Arise | Shape::Veil => {
                self.add(db, Feet, s.cloud, 0, 363);
                if self.sign == Sign::Shadow {
                    self.add(db, Body, b"trail_shadow", 0, 459);
                    self.add(db, Feet, b"trail_shadow", 80, 368);
                }
                if self.sign == Sign::Wolf {
                    self.add(db, Body, b"whiteMist", 26, 350);
                    self.add(db, Feet, b"redMagic", 18, 405);
                }
                if self.to.is_some() {
                    self.add(db, Target, b"coldMist", 124, 236);
                }
            }
            _ => {
                let at = if matches!(s.shape, Shape::Circle) || self.sign == Sign::Might {
                    Feet
                } else {
                    Body
                };
                self.add(db, at, s.cloud, 0, 370);
                if self.to.is_some() {
                    self.add(db, Target, b"yellowMagic", 151, 206);
                }
            }
        }
    }

    fn light(&self, key: usize, now: u64) -> Option<(Pos, f32, bool)> {
        if self.fixed.is_some() || !self.worked {
            return None;
        }
        let s = self.sign.style();
        let hit = self.to == Some(key);
        if self.who != key && !hit {
            return None;
        }
        let late = match s.shape {
            Shape::Fire => 422,
            Shape::Gaze => 293,
            Shape::Drain => 25,
            _ => 175,
        };
        let time = now.checked_sub(
            self.start
                + if self.recipient {
                    140
                } else if hit {
                    late
                } else {
                    0
                },
        )?;
        let intensity = if self.recipient {
            0.8
        } else if s.shape == Shape::Fire {
            0.62 + f32::from(self.rank) * 0.14
        } else {
            1.
        };
        let power = intensity * bell(time as f32 / if hit { 448. } else { 678. });
        if power < 0.015 {
            return None;
        }
        let shine = self.recipient
            || matches!(
                s.shape,
                Shape::Mantle | Shape::Hands | Shape::Rush | Shape::Arise
            );
        Some((channels(s.tone), power, shine))
    }
    /// Where the magic leaves the caster, and where it arrives.
    fn ends(&self, now: u64, from: Pos, goal: Pos) -> (Pos, Pos) {
        let s = self.sign.style();
        let body = self.origin.at(
            now,
            from,
            height(
                from,
                match s.shape {
                    Shape::Gaze | Shape::Fire => 80.,
                    Shape::Veil => 13.,
                    _ => 49.,
                },
            ),
        );
        let target = if s.shape == Shape::Arise {
            height(goal, 8.)
        } else {
            self.impact.at(
                now,
                goal,
                height(goal, if s.shape == Shape::Gaze { 80. } else { 64. }),
            )
        };
        (body, target)
    }
    fn draw(&mut self, age: u64, from: Pos, goal: Pos, view: View, out: &mut ParticleFrame) {
        let last = self.last;
        self.last = age;
        let s = self.sign.style();
        let now = self.start + age;
        let (body, target) = self.ends(now, from, goal);
        for layer in &mut self.layers {
            let Some(t) = age.checked_sub(layer.delay) else {
                continue;
            };
            let e = &mut layer.emitter;
            let mut start = last.max(layer.delay);
            if t > layer.duration + e.def.lifespan.clamp(220., 640.) as u64 {
                continue;
            }
            // Cap the substep on slow frames. Do not fast-forward a paused cast.
            while start < age {
                let next = (start + 24).min(age);
                let progress = next.saturating_sub(layer.delay);
                let ratio = (progress as f32 / layer.duration as f32).min(1.);
                let mut pos = match layer.at {
                    Anchor::Feet | Anchor::Trail => from,
                    Anchor::Body => body,
                    Anchor::Target => target,
                    Anchor::Shot if s.shape != Shape::Fire => target,
                    Anchor::Shot | Anchor::Pulse => path(s.shape, body, target, ratio),
                };
                if self.sign == Sign::Wisp && layer.at == Anchor::Target {
                    let a = next as f32 * 0.012;
                    pos[0] += 22. * a.cos();
                    pos[1] += 22. * a.sin();
                    pos[2] += 12. * (a * 1.6).sin();
                }
                e.draining = progress >= layer.duration;
                let _ = e.update(UpdateIn {
                    t_ms: next as i64,
                    dt: (next - start) as f32 / 1000.,
                    owner: (!e.draining).then(|| EmitterFrame::at(pos)),
                    in_world: true,
                    attacking: true,
                    detail: 1.,
                    camera: view.pos,
                    track: (s.shape == Shape::Drain).then_some(body),
                    tex_height: 64.,
                    c: &mut self.c,
                    s: &mut self.s,
                });
                start = next;
            }
            let n = out.draws.len();
            e.draw_into(view.right, view.up, view.pos, &mut out.draws);
            if n < out.draws.len() {
                out.materials
                    .resize(out.draws.len(), mat_name(&e.def.material));
            }
        }
    }
}

impl Stage {
    pub(crate) fn follows(&self, key: usize) -> bool {
        self.playing
            .iter()
            .any(|p| p.fixed.is_none() && (p.who == key || p.to == Some(key)))
    }

    pub(crate) fn sample(
        &mut self,
        key: usize,
        time: u64,
        mut bone: impl FnMut(&[u8]) -> Option<Pos>,
    ) {
        for p in &mut self.playing {
            if p.fixed.is_some() {
                continue;
            }
            let shape = p.sign.style().shape;
            if p.who == key {
                let point = match shape {
                    Shape::Fire | Shape::Drain | Shape::Hands => bone(b"RFingers")
                        .or_else(|| bone(b"RWrist"))
                        .or_else(|| bone(b"Weapon")),
                    Shape::Gaze => bone(b"Head").or_else(|| bone(b"Neck")),
                    _ => bone(b"Chest"),
                };
                p.origin = Sample { time, point };
            }
            if p.to == Some(key) {
                let point = if shape == Shape::Gaze {
                    bone(b"Head")
                } else {
                    None
                }
                .or_else(|| bone(b"Chest"));
                p.impact = Sample { time, point };
            }
        }
    }

    /// One in-world capture for each outcome, only in a requested replay.
    pub(in crate::gate) fn review(
        &self,
        now: u64,
        shots: &mut std::collections::BTreeSet<String>,
    ) -> Option<String> {
        self.playing.iter().find_map(|p| {
            let time = now.saturating_sub(p.start);
            if !(130..760).contains(&time) {
                return None;
            }
            let tag = if !p.worked {
                "resisted"
            } else if time >= 440 {
                "impact"
            } else {
                "cast"
            };
            let label = format!("power-{:?}-{tag}", p.sign);
            shots.insert(label.clone()).then_some(label)
        })
    }
    pub(super) fn start(
        &mut self,
        now: u64,
        who: usize,
        to: Option<usize>,
        fixed: Option<Pos>,
        cue: Cue,
        db: &Tables,
    ) -> bool {
        let seed = now as u32 ^ (who as u32).wrapping_mul(30139);
        let mut cast = Cast {
            start: now,
            who,
            to,
            fixed,
            origin: Sample::default(),
            impact: Sample::default(),
            sign: cue.sign,
            rank: cue.rank.clamp(1, 5),
            worked: cue.worked,
            recipient: cue.delivery == Delivery::Recipient,
            last: 0,
            layers: Vec::with_capacity(4),
            s: QuickRand { x: seed },
            c: Visual(!seed),
        };
        cast.compose(db);
        self.playing.retain(|p| {
            now.saturating_sub(p.start) < END && (p.who != who || p.sign != cue.sign || p.to != to)
        });
        if self.playing.len() >= LIMIT {
            self.playing.remove(0);
        }
        self.playing.push(cast);
        if cue.delivery == Delivery::Recipient {
            return false;
        }
        // Rapid clicks, including multiple paid Celerity dots, give one cue.
        if self.last_sound.is_some_and(|(sign, t)| {
            now.saturating_sub(t) < if sign == cue.sign { 420 } else { 85 }
        }) {
            false
        } else {
            self.last_sound = Some((cue.sign, now));
            true
        }
    }
    pub(super) fn glow(&self, key: usize, now: u64) -> Option<(Pos, f32, bool)> {
        self.playing
            .iter()
            .filter_map(|p| p.light(key, now))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub(crate) fn draw(
        &mut self,
        now: u64,
        things: &[Thing],
        unseen: &HashSet<usize>,
        view: View,
        out: &mut ParticleFrame,
    ) {
        self.playing.retain_mut(|p| {
            let Some(age) = now.checked_sub(p.start).filter(|&t| t < END) else {
                return false;
            };
            let visible = |key| {
                things
                    .get(key)
                    .filter(|_| !unseen.contains(&key))
                    .map(|t: &Thing| t.position)
            };
            let Some(from) = p.fixed.or_else(|| visible(p.who)) else {
                return false;
            };
            let goal = match p.to {
                Some(i) => {
                    if let Some(v) = visible(i) {
                        v
                    } else {
                        return false;
                    }
                }
                None => from,
            };
            p.draw(age, from, goal, view, out);
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::world::Install;

    fn cue(sign: Sign, worked: bool) -> Cue {
        Cue {
            sign,
            rank: 1,
            id: 1,
            target: Some(2),
            worked,
            delivery: Delivery::Gesture,
        }
    }
    const EYE: View = View {
        pos: [90., -360., 280.],
        right: [1., 0., 0.],
        up: [0., 0.6, 0.8],
    };

    #[test]
    #[ignore = "Uses installed Redemption particles in VTM_DATA"]
    fn installed_casts_draw_at_play_speed_and_expire() {
        let path = std::env::var_os("VTM_DATA").unwrap();
        let db = Install::open(std::path::Path::new(&path)).unwrap();
        for &sign in Sign::ALL {
            let ranks = (sign == Sign::Flame).then_some((2..=5).map(|rank| (33, true, rank)));
            for (step, worked, rank) in
                [(16, true, 1), (33, true, 1), (100, true, 1), (33, false, 1)]
                    .into_iter()
                    .chain(ranks.into_iter().flatten())
            {
                let mut stage = Stage::default();
                let c = Cue {
                    rank,
                    ..cue(sign, worked)
                };
                assert!(stage.start(0, 0, Some(1), None, c, &db.tables));
                let cast = &mut stage.playing[0];
                assert!(cast.layers.len() >= 2, "{sign:?} lost a layer");
                if sign == Sign::Flame && worked {
                    assert_eq!(
                        cast.layers.len(),
                        4 + usize::from(rank >= 3) + usize::from(rank == 5)
                    );
                }
                let mut seen = false;
                for ms in (step..END).step_by(step as usize) {
                    let mut out = ParticleFrame::default();
                    cast.draw(ms, [0.; 3], [210., 44., 0.], EYE, &mut out);
                    assert_eq!(out.materials.len(), out.draws.len());
                    for i in 0..out.draws.len() {
                        for v in out.draws.draw(i).flatten() {
                            assert!(
                                v.pos.into_iter().all(|n| n.is_finite() && n.abs() < 2000.),
                                "{sign:?} {ms} ms: {:?}",
                                v.pos
                            );
                            assert!(v.uv.into_iter().all(f32::is_finite));
                            seen |= v.colour >> 24 > 0;
                        }
                    }
                }
                assert!(seen, "Invisible {sign:?} at {step}ms, worked={worked}");
                assert!(stage.glow(0, END).is_none());
                stage.draw(
                    END,
                    &[],
                    &HashSet::new(),
                    EYE,
                    &mut ParticleFrame::default(),
                );
                assert!(stage.playing.is_empty());
            }
        }
        for sign in [Sign::Awe, Sign::Call, Sign::Flight] {
            let mut group = Stage::default();
            for key in [1, 2, 3] {
                let mut pulse = cue(sign, true);
                pulse.delivery = Delivery::Recipient;
                pulse.target = None;
                assert!(!group.start(0, key, None, None, pulse, &db.tables));
                assert!(group.glow(key, 80).is_none());
                assert!(
                    group
                        .glow(key, 414)
                        .is_some_and(|(_, intensity, highlight)| highlight && intensity > 0.5)
                );
                let mark = group.playing.last_mut().unwrap();
                let mut frame = ParticleFrame::default();
                mark.draw(80, [0.; 3], [0.; 3], EYE, &mut frame);
                assert_eq!(frame.draws.len(), 0);
                mark.draw(380, [0.; 3], [0.; 3], EYE, &mut frame);
                assert!(!frame.draws.is_empty());
            }
            assert!(group.start(0, 0, None, None, cue(sign, true), &db.tables));
            assert_eq!(group.playing.len(), 4);
            assert!(group.glow(2, END).is_none());
        }
        let mut stage = Stage::default();
        let c = cue(Sign::Speed, true);
        assert!(stage.start(0, 0, None, None, c, &db.tables));
        assert!(!stage.start(82, 0, None, None, c, &db.tables));
        assert_eq!(stage.playing.len(), 1);
        assert!(stage.start(421, 0, None, None, c, &db.tables));
        for n in 1..=12 {
            stage.start(425, n, None, None, c, &db.tables);
        }
        assert_eq!(stage.playing.len(), LIMIT);
        stage.draw(
            470,
            &[],
            &HashSet::new(),
            EYE,
            &mut ParticleFrame::default(),
        );
        assert!(stage.playing.is_empty());
        // A disappearance leaves a fixed puff at the last seen location.
        let mut vanish = cue(Sign::Vanish, true);
        vanish.target = None;
        stage.start(600, 1, None, Some([0.; 3]), vanish, &db.tables);
        let mut out = ParticleFrame::default();
        stage.draw(760, &[], &HashSet::from([1]), EYE, &mut out);
        assert!(stage.glow(1, 760).is_none());
        assert!(!out.materials.is_empty());

        let mut both = Stage::default();
        for j in [1, 2] {
            let sound = both.start(800, 0, Some(j), None, cue(Sign::Hordes, true), &db.tables);
            assert_eq!(sound, j == 1);
        }
        assert_eq!(both.playing.len(), 2);
        assert!(
            both.playing
                .iter()
                .all(|p| p.layers.iter().all(|l| l.at == Anchor::Target))
        );
    }

    #[test]
    fn cast_anchor_never_uses_an_old_or_foreign_pose() {
        let origin = [0.; 3];
        let body = [0., 0., 60.];
        let hand = [10., 0., 91.];
        let at = Sample {
            time: 29,
            point: Some(hand),
        };
        assert_eq!(at.at(29, origin, body), hand);
        assert_eq!(at.at(30, origin, body), body);
        assert_eq!(at.at(29, [999., 0., 0.], body), body);
    }
}
