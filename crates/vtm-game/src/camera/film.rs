//! The film that runs in the camera: the takes of the running line, cut one after the other.
use super::director::{CROWN, Frame, Kind, Take, head, lens_ball, smooth, way_to};
use super::pose::{Vec3, add, length, scale, sub};
use super::{CameraWorld, NEAR};

/// What the camera shows at this moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shown {
    pub frame: Frame,
    /// From the lens to the one in focus.
    pub distance: f32,
    pub softness: f32,
    pub unrest: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Film {
    /// The takes, and when each is cut in.
    cuts: Vec<(f32, Take)>,
    shown: Option<usize>,
    /// Milliseconds since the line began.
    clock: f32,
    /// What the subject has moved, as far as the camera has followed: of the shown take and of the one before.
    drift: [Vec3; 2],
    /// How much higher both look to keep a head in the picture.
    lift: [f32; 2],
}

/// The top of a head stays under this height of the picture, -1 to 1, unless the take was planned closer.
const EDGE: f32 = 0.97;
/// A take that cuts an ordinary head by this much was never meant to show a crown.
const TIGHT: f32 = 0.2;
/// No chin is pushed below this height, where the words are.
const WORDS: f32 = -0.45;

/// How far the subject of a take has gone since it was planned. Someone who leaves is not followed.
fn moved(world: &dyn CameraWorld, take: &Take) -> Option<Vec3> {
    let way = head(world, take.subject).map_or([0.; 3], |p| sub(p, take.anchor));
    (take.kind == Kind::Along || length(way) < 95.).then_some(way)
}

/// How much higher a picture has to look, and how much higher it may. Whoever sits up or leans to the lens grows out
/// of the top of a close view faster than the camera follows. A take cuts no more of a head than its plan did.
fn headroom(
    world: &dyn CameraWorld,
    take: &Take,
    age: f32,
    motion: f32,
    shown: &Frame,
) -> [f32; 2] {
    if matches!(take.kind, Kind::Along | Kind::Above) || moved(world, take).is_none() {
        return [0.; 2];
    }
    let Some(point) = head(world, take.subject) else {
        return [0.; 2];
    };
    let height = |frame: &Frame, p: Vec3, up: f32| {
        let at = frame.project(add(p, [0., 0., up]), 1.);
        at.map(|at| at[1])
    };
    let plan = take.frame(age, motion);
    let planned = height(&plan, take.anchor, CROWN).map_or(EDGE, |y| y.max(EDGE));
    let (Some(crown), Some(hat), Some(chin), Some(unit)) = (
        height(shown, point, CROWN),
        height(shown, point, take.head.crown),
        height(shown, point, -take.head.chin),
        shown.unit(point),
    ) else {
        return [0.; 2];
    };
    // Wherever a whole head has room, a tall crown gets it too. A hat that is too high for the picture pushes nobody's
    // face down to the words.
    let room = (chin - WORDS).max(0.);
    let whole = 1. - smooth(((planned - EDGE) / TIGHT).max((hat - planned - room) / TIGHT));
    let top = crown + (hat - crown) * whole;
    [(top - planned).clamp(0., room), room].map(|v| v / unit)
}

impl Film {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn runs(&self) -> bool {
        !self.cuts.is_empty()
    }
    /// The running take and how long it has been seen.
    pub fn now(&self) -> Option<(Take, f32)> {
        let (at, take) = self.cuts.get(self.shown?)?;
        Some((*take, self.clock - at))
    }
    /// The next line begins. The running take goes on until the first of the new ones is due. Cuts that belonged to
    /// the old line do not come any more.
    pub fn next_line(&mut self, takes: &[Take]) {
        if let Some(n) = self.shown {
            let travelling = n > 0
                && self
                    .now()
                    .is_some_and(|(t, age)| t.flow.is_some_and(|ms| age < ms as f32));
            let first = n - usize::from(travelling);
            self.cuts.truncate(n + 1);
            self.cuts.drain(..first);
            self.shown = Some(n - first);
        } else {
            self.cuts.clear();
        }
        for c in &mut self.cuts {
            c.0 -= self.clock;
        }
        self.clock = 0.;
        self.cuts.extend(takes.iter().map(|t| (t.start as f32, *t)));
    }

    /// The next cut: in how many milliseconds it is due, its take, and what that will show if nobody moves any more.
    pub fn coming(
        &self,
        world: &dyn CameraWorld,
        motion: f32,
        aspect: f32,
    ) -> Option<(f32, Take, Frame)> {
        let &(at, take) = self.cuts.iter().find(|c| c.0 > self.clock)?;
        let drift = moved(world, &take).unwrap_or(self.drift[0]);
        let mut frame = view(world, &take, take.opens(), drift, motion, aspect).frame;
        frame.look[2] += headroom(world, &take, take.opens(), motion, &frame)[0];
        Some((at - self.clock, take, frame))
    }

    /// Roll on by `ms`.
    pub fn roll(
        &mut self,
        world: &dyn CameraWorld,
        ms: f32,
        motion: f32,
        aspect: f32,
    ) -> Option<Shown> {
        self.clock += ms;
        let n = self
            .cuts
            .iter()
            .rposition(|c| c.0 <= self.clock)
            .or((!self.cuts.is_empty()).then_some(0))?;
        let (at, take) = self.cuts[n];
        let along = take.kind == Kind::Along;
        // Someone who nods does not shake the picture.
        let goal = moved(world, &take).unwrap_or(self.drift[0]);
        let cut = self.shown != Some(n);
        if cut {
            self.drift = [goal, self.drift[0]];
            self.shown = Some(n);
        } else {
            let off = sub(goal, self.drift[0]);
            let size = length(off);
            // The closer the picture, the sooner a head that leans would leave it.
            let (slack, rate) = match take.kind {
                Kind::Along => (0., 0.012),
                Kind::Eyes => (1., 0.0048),
                Kind::Face => (2., 0.0036),
                Kind::Close => (3.5, 0.0028),
                _ => (5., 0.0023),
            };
            // A lunge is caught up with sooner than a nod.
            let rate = if along {
                rate
            } else {
                rate * (1. + size / 25.)
            };
            if size > slack {
                let k = (1. - (-rate * ms).exp()) * (size - slack) / size;
                self.drift[0] = add(self.drift[0], scale(off, k));
            }
        }
        let age = self.clock - at;
        let mut new = view(world, &take, age, self.drift[0], motion, aspect);
        let [room, most] = headroom(world, &take, age, motion, &new.frame);
        if cut {
            self.lift = [room, self.lift[0]];
        } else {
            // The operator looks up at once and takes the time to come back, all the more for a little. Whoever nods
            // does not rock the picture, but a face that sinks to the words is followed.
            let (more, rate) = match room - self.lift[0] {
                more if more > 0. => ((more - 1.).max(0.), 0.008),
                _ if self.lift[0] > most => (most - self.lift[0], 0.008),
                less => (less, 0.0004 * (less / -6.).min(1.)),
            };
            self.lift[0] += more * (1. - (-rate * ms).exp());
        }
        new.frame.look[2] += self.lift[0];
        let Some(over) = take.flow.map(|ms| ms as f32).filter(|&ms| age < ms) else {
            return Some(new);
        };
        let Some((at, before)) = n.checked_sub(1).map(|n| self.cuts[n]) else {
            return Some(new);
        };
        let mut old = view(
            world,
            &before,
            self.clock - at,
            self.drift[1],
            motion,
            aspect,
        );
        old.frame.look[2] += self.lift[1];
        let k = smooth(age / over);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Some(Shown {
            frame: Frame::mix(old.frame, new.frame, k),
            distance: mix(old.distance, new.distance),
            softness: mix(old.softness, new.softness),
            unrest: mix(old.unrest, new.unrest),
        })
    }
}

/// The picture of one take, with the way its subject has gone since.
fn view(
    world: &dyn CameraWorld,
    take: &Take,
    age: f32,
    drift: Vec3,
    motion: f32,
    aspect: f32,
) -> Shown {
    let planned = take.frame(age, motion);
    let (look_k, eye_k) = take.follow();
    let mut frame = Frame {
        eye: add(planned.eye, scale(drift, eye_k)),
        look: add(planned.look, scale(drift, look_k)),
        ..planned
    };
    if frame.eye != planned.eye {
        let from = if take.kind == Kind::Along {
            add(take.anchor, drift)
        } else {
            planned.eye
        };
        frame.eye =
            way_to(world, from, frame.eye, lens_ball(frame.lens, aspect)).unwrap_or(frame.eye);
    }
    let own = length(sub(add(take.anchor, drift), frame.eye));
    let (who, k) = take.sharp(age);
    let first = head(world, who).map_or(own, |p| length(sub(p, frame.eye)));
    Shown {
        frame,
        distance: (first + (own - first) * k).max(NEAR * 2.),
        softness: take.kind.softness(),
        unrest: take.unrest,
    }
}
