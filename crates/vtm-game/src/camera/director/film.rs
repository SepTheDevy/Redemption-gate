//! One uncut piece of film: where the lens stands, how it travels while it runs and what it holds in the picture.
//!
//! A path is two keys around a point. The lens turns around that point, comes closer, climbs or slides, and at every
//! moment it is pointed again so that the point keeps the place in the picture that the keys ask for. The movement is
//! therefore large in the room and calm on the screen.
use super::super::pose::{Basis, Vec3, add, dot, length, lerp, normalise, scale, sub};
use super::super::{NEAR, ThingId};
use super::shots::{Angle, Kind, Move};
use crate::anim::pose::HeadSpan;

pub(super) fn half_tan(lens: f32) -> f32 {
    (lens * 0.5).to_radians().tan()
}
pub(super) fn lens_of(half: f32, distance: f32) -> f32 {
    2. * (half / distance.max(1.)).atan().to_degrees()
}
pub(super) fn turn(v: Vec3, degrees: f32) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}
pub(super) fn flat(v: Vec3) -> Vec3 {
    normalise([v[0], v[1], 0.])
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The near plane with its corners fits in a ball of this size around the lens.
pub fn lens_ball(lens: f32, aspect: f32) -> f32 {
    let h = NEAR * half_tan(lens);
    NEAR.hypot(h * 1f32.hypot(aspect)) + 1.
}

/// Turn the lens at `eye` until `point` appears at the wanted place of the picture.
pub fn compose(eye: Vec3, point: Vec3, lens: f32, aspect: f32, at: [f32; 2]) -> Vec3 {
    let t = half_tan(lens);
    let d = sub(point, eye);
    let mut look = point;
    for _ in 0..4 {
        let Some(basis) = Basis::look_at(eye, look) else {
            return point;
        };
        let depth = dot(d, basis.forward).max(1.);
        look = sub(
            sub(point, scale(basis.right, at[0] * t * aspect * depth)),
            scale(basis.up, at[1] * t * depth),
        );
    }
    look
}

/// The lens at one moment. `lens` is the vertical field of view, `roll` the tilt of the horizon, both in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub eye: Vec3,
    pub look: Vec3,
    pub lens: f32,
    pub roll: f32,
}

impl Frame {
    pub fn mix(a: Frame, b: Frame, k: f32) -> Frame {
        // Look points at the same distance, or the view swings on its way.
        let far = length(sub(b.look, b.eye));
        let ahead = add(
            a.eye,
            scale(normalise(sub(a.look, a.eye)), far.max(NEAR * 2.)),
        );
        Frame {
            eye: lerp(a.eye, b.eye, k),
            look: lerp(ahead, b.look, k),
            lens: a.lens + (b.lens - a.lens) * k,
            roll: a.roll + (b.roll - a.roll) * k,
        }
    }
    /// How high one unit at a point appears, in half pictures. `None` behind the lens.
    pub fn unit(&self, point: Vec3) -> Option<f32> {
        let basis = Basis::look_at(self.eye, self.look)?;
        let depth = dot(sub(point, self.eye), basis.forward);
        (depth > NEAR).then(|| 1. / (depth * half_tan(self.lens)))
    }
    /// Where a point appears: right and up from the middle, each -1 to 1 at the edges. `None` behind the lens.
    pub fn project(&self, point: Vec3, aspect: f32) -> Option<[f32; 2]> {
        let basis = Basis::look_at(self.eye, self.look)?.rolled(self.roll);
        let d = sub(point, self.eye);
        let depth = dot(d, basis.forward);
        let t = half_tan(self.lens);
        (depth > NEAR).then(|| {
            [
                dot(d, basis.right) / (depth * t * aspect),
                dot(d, basis.up) / (depth * t),
            ]
        })
    }
    /// The reverse: what appears at this place of the picture, as deep in it as the point `like`.
    pub fn point(&self, at: [f32; 2], like: Vec3, aspect: f32) -> Option<Vec3> {
        let basis = Basis::look_at(self.eye, self.look)?.rolled(self.roll);
        let depth = dot(sub(like, self.eye), basis.forward);
        let t = half_tan(self.lens);
        (depth > NEAR).then(|| {
            let side = add(
                scale(basis.right, at[0] * t * aspect),
                scale(basis.up, at[1] * t),
            );
            add(self.eye, scale(add(basis.forward, side), depth))
        })
    }
}

/// From the point to the lens: direction and height in degrees, and the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    pub yaw: f32,
    pub rise: f32,
    pub reach: f32,
}

impl Arm {
    pub fn of(v: Vec3) -> Arm {
        let level = v[0].hypot(v[1]);
        Arm {
            yaw: v[1].atan2(v[0]).to_degrees(),
            rise: v[2].atan2(level).to_degrees(),
            reach: length(v).max(1.),
        }
    }
    pub fn vector(self) -> Vec3 {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (up, level) = self.rise.to_radians().sin_cos();
        [
            self.reach * level * c,
            self.reach * level * s,
            self.reach * up,
        ]
    }
}

/// One end of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// The point that keeps its place in the picture.
    pub pivot: Vec3,
    pub arm: Arm,
    /// That place, -1 to 1 from the middle.
    pub at: [f32; 2],
    pub lens: f32,
    pub roll: f32,
}

impl Key {
    pub fn eye(&self) -> Vec3 {
        add(self.pivot, self.arm.vector())
    }
    /// Stand the lens somewhere else without a change of the point.
    pub fn moved(self, eye: Vec3) -> Key {
        Key {
            arm: Arm::of(sub(eye, self.pivot)),
            ..self
        }
    }
    pub fn frame(&self, aspect: f32) -> Frame {
        let eye = self.eye();
        Frame {
            eye,
            look: compose(eye, self.pivot, self.lens, aspect, self.at),
            lens: self.lens,
            roll: self.roll,
        }
    }
    pub fn mix(a: Key, b: Key, k: f32) -> Key {
        let plain = |a: f32, b: f32| a + (b - a) * k;
        // Sizes grow by equal factors in equal times, as the eye expects of a dolly.
        let even = |a: f32, b: f32| a * (b / a).powf(k);
        let around = (b.arm.yaw - a.arm.yaw + 540.).rem_euclid(360.) - 180.;
        Key {
            pivot: lerp(a.pivot, b.pivot, k),
            arm: Arm {
                yaw: a.arm.yaw + around * k,
                rise: plain(a.arm.rise, b.arm.rise),
                reach: even(a.arm.reach, b.arm.reach),
            },
            at: [plain(a.at[0], b.at[0]), plain(a.at[1], b.at[1])],
            lens: 2. * even(half_tan(a.lens), half_tan(b.lens)).atan().to_degrees(),
            roll: plain(a.roll, b.roll),
        }
    }
}

/// How the way is covered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    /// Already rolling at the cut and still rolling at the next one. Stops softly when nothing follows.
    Steady(f32),
    /// Starts and stops softly. The duration in milliseconds.
    Glide(f32),
    /// Quick at first, then slower and slower. The time constant in milliseconds.
    Settle(f32),
}

/// What is left of a steady way for the soft stop.
const COAST: f32 = 0.16;

impl Ease {
    pub fn at(self, ms: f32) -> f32 {
        let ms = ms.max(0.);
        match self {
            Ease::Steady(total) => {
                let t = ms / total.max(1.);
                let way = if t <= 1. {
                    t
                } else {
                    1. + COAST * (1. - (-(t - 1.) / COAST).exp())
                };
                way / (1. + COAST)
            }
            Ease::Glide(total) => smooth(ms / total.max(1.)),
            Ease::Settle(tau) => 1. - (-ms / tau.max(1.)).exp(),
        }
    }
}

/// The lens is sharp on someone else first and finds the subject later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rack {
    pub from: ThingId,
    pub at: u32,
    pub over: u32,
}

/// One uncut piece of film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Take {
    pub kind: Kind,
    pub angle: Angle,
    pub act: Move,
    pub subject: ThingId,
    /// The subject's head when the take was set up. The camera follows what it has moved since.
    pub anchor: Vec3,
    /// How far the head reaches above and below it, with what is worn on it.
    pub head: HeadSpan,
    pub keys: [Key; 2],
    pub ease: Ease,
    pub aspect: f32,
    /// The part of the way that a camera without movement shows.
    pub still: f32,
    /// The unrest of the hand that carries the camera. 1 is a calm hand.
    pub unrest: f32,
    pub rack: Option<Rack>,
    /// When it is cut in, in milliseconds after the line began.
    pub start: u32,
    /// Instead of a cut the running picture travels here within this time.
    pub flow: Option<u32>,
}

impl Take {
    pub fn way(&self, ms: f32, motion: f32) -> f32 {
        let k = self.ease.at(ms);
        self.still + (k - self.still) * motion.clamp(0., 1.)
    }
    pub fn frame(&self, ms: f32, motion: f32) -> Frame {
        Key::mix(self.keys[0], self.keys[1], self.way(ms, motion)).frame(self.aspect)
    }
    /// How long its way is planned for, in milliseconds.
    pub fn span(&self) -> f32 {
        match self.ease {
            Ease::Steady(ms) | Ease::Glide(ms) => ms,
            Ease::Settle(tau) => tau * 2.4,
        }
    }
    /// When its own picture is there. A reveal begins behind a back, and without a cut the view before goes over into
    /// this one.
    pub fn opens(&self) -> f32 {
        let behind = if self.act == Move::Reveal {
            self.span()
        } else {
            0.
        };
        behind.max(self.flow.map_or(0., |ms| ms as f32))
    }
    /// How much of the subject's own movement the look point and the lens take over.
    pub fn follow(&self) -> (f32, f32) {
        match self.kind {
            Kind::Along => (1., 1.),
            Kind::Vista | Kind::Wide => (0.2, 0.),
            Kind::Two | Kind::Profile => (0.35, 0.1),
            Kind::Eyes => (1., 0.7),
            Kind::Face => (1., 0.5),
            _ => (0.85, 0.35),
        }
    }
    /// The one in focus and how far the focus has come to the subject.
    pub fn sharp(&self, ms: f32) -> (ThingId, f32) {
        match self.rack {
            Some(r) => (r.from, smooth((ms - r.at as f32) / r.over.max(1) as f32)),
            None => (self.subject, 1.),
        }
    }
}

/// The unrest of a camera on a shoulder: yaw and pitch in degrees, and a shift in world units.
pub fn sway(ms: f64, lens: f32, amount: f32) -> ([f32; 2], [f32; 2]) {
    if amount <= 0. {
        return ([0.; 2], [0.; 2]);
    }
    let t = ms * 0.001;
    let wave = |a: f64, b: f64, c: f64| {
        ((t * a).sin() * 0.55 + (t * b + 1.7).sin() * 0.3 + (t * c + 4.1).sin() * 0.15) as f32
    };
    // A long lens magnifies every tremble.
    let k = amount * (lens / 64.).clamp(0.2, 1.1);
    (
        [
            wave(0.83, 1.71, 3.37) * 0.42 * k,
            wave(0.67, 1.43, 2.91) * 0.3 * k,
        ],
        [
            wave(0.41, 0.97, 2.03) * 1.1 * amount,
            wave(0.53, 1.19, 2.33) * 0.8 * amount,
        ],
    )
}
