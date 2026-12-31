//! Looks for the places from which a shot works in the real room: nothing between the lens and the face, no wall in
//! the lens, room behind the head and space in the direction of the look.
use super::super::pose::{Vec3, add, cross, dot, length, lerp, normalise, scale, sub};
use super::super::{CameraWorld, SpeakerPose, ThingId};
use super::film::{Arm, Frame, Key, flat, half_tan, lens_ball, lens_of, turn};
use super::shots::{Angle, Kind};
use super::{Layout, Shown};
use crate::anim::pose::HeadSpan;
use std::cell::RefCell;

/// Half the width of a head with its hair.
const HEAD: f32 = 16.;
/// How far from the middle the face stands beside a shoulder.
const ASIDE: f32 = 0.31;

/// Where a ball ends that sets out for a point, between the walls and the furniture that stands around people.
/// None in a world without walls.
pub(in crate::camera) fn way_to(
    world: &dyn CameraWorld,
    from: Vec3,
    to: Vec3,
    ball: f32,
) -> Option<Vec3> {
    let end = world.tactical_space()?.limit(from, to, ball);
    Some(
        world
            .enclosure()
            .map_or(end, |shelves| shelves.limit(from, end, ball)),
    )
}

pub(super) struct Body {
    pub id: ThingId,
    pub foot: Vec3,
    pub top: f32,
    /// Where the head of someone lies who does not stand.
    pub lies: Option<Vec3>,
}

impl Body {
    pub fn of(world: &dyn CameraWorld, id: ThingId) -> Option<Self> {
        let mut foot = world.thing_position(id)?;
        let head = head(world, id)?;
        let lies = lying(world, id);
        // The clips of the scenes carry people away from their place. The rest of the body goes with the head.
        if lies.is_none() && (head[0] - foot[0]).hypot(head[1] - foot[1]) > 45. {
            [foot[0], foot[1], _] = head;
        }
        Some(Self {
            id,
            foot,
            top: head[2] + 16.,
            lies,
        })
    }
}

/// Everything measured once per line.
pub(super) struct Room<'a> {
    pub world: &'a dyn CameraWorld,
    pub layout: Layout,
    pub people: Vec<Body>,
    /// The one who speaks, and how.
    pub actor: ThingId,
    pub pose: SpeakerPose,
    pub seed: u32,
    /// From where people were seen lately.
    pub ways: RefCell<Vec<(ThingId, Vec3)>>,
}

/// A place for the lens.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pick {
    pub score: f32,
    pub key: Key,
    pub way: Vec3,
    pub half: f32,
    /// What stands in the way there. A moving lens must not meet much more.
    pub lost: f32,
}

/// The head of someone who lies on the ground or a bed: far beside the place of the body and low.
pub(super) fn lying(world: &dyn CameraWorld, id: ThingId) -> Option<Vec3> {
    let foot = world.thing_position(id)?;
    let p = world.helmet_point(id)?;
    let [x, y, up] = sub(p, foot);
    let side = x.hypot(y);
    ((45. ..320.).contains(&side) && (-60. ..115.).contains(&up) && side > up * 0.7).then_some(p)
}

/// Nobody can turn a body that was built backwards, or a face that grows out of a wall.
fn stuck(world: &dyn CameraWorld, id: ThingId) -> bool {
    world.built_backwards(id) || world.bare_face(id).is_some()
}

/// The way somebody's face looks, level.
pub fn front(world: &dyn CameraWorld, id: ThingId) -> Option<Vec3> {
    let ahead = flat(world.thing_basis(id)?.forward);
    Some(if world.built_backwards(id) {
        scale(ahead, -1.)
    } else {
        ahead
    })
}

/// The head of a person. An odd attachment point must not send the lens under the floor, yet a clip may begin far
/// from the place: Ahzra walks out of the mist from 330 units behind hers.
pub(in crate::camera) fn head(world: &dyn CameraWorld, id: ThingId) -> Option<Vec3> {
    if let Some(p) = lying(world, id).or_else(|| world.bare_face(id)) {
        return Some(p);
    }
    let foot = world.thing_position(id)?;
    let p = world.head_point(id).unwrap_or(foot);
    let up = p[2] - foot[2];
    Some(
        if (18.0..=235.).contains(&up) && length(sub(p, foot)) < 420. {
            p
        } else {
            add(foot, [0., 0., 125.])
        },
    )
}

/// How far the top of an ordinary head is above its point, with room for thick hair, and the chin below it.
pub(in crate::camera) const CROWN: f32 = 18.;
const CHIN: f32 = 11.5;

/// The same for one person. A king in his crown takes more of a picture.
pub(super) fn head_span(world: &dyn CameraWorld, id: ThingId) -> HeadSpan {
    let own = world.head_span(id);
    HeadSpan {
        crown: own.map_or(CROWN, |s| (s.crown + 1.5).clamp(CROWN, 60.)),
        chin: own.map_or(CHIN, |s| s.chin.clamp(0., 24.)),
    }
}

impl Room<'_> {
    pub fn pose_of(&self, id: ThingId) -> SpeakerPose {
        if self.lies(id).is_some() {
            SpeakerPose::Reclining
        } else if id == self.actor {
            self.pose
        } else {
            SpeakerPose::Standing
        }
    }
    fn lies(&self, id: ThingId) -> Option<Vec3> {
        match self.people.iter().find(|b| b.id == id) {
            Some(b) => b.lies,
            None => lying(self.world, id),
        }
    }
    /// The same view of someone again and again shows the same wall again and again.
    fn stale(&self, id: ThingId, way: Vec3) -> f32 {
        self.ways
            .borrow()
            .iter()
            .filter(|w| w.0 == id)
            .map(|w| {
                let angle = dot(w.1, way).clamp(-1., 1.).acos().to_degrees();
                (1. - angle / 26.).max(0.) * 15.
            })
            .sum::<f32>()
            .min(26.)
    }
    /// The blurred arm of someone who stands beside the lens reaches into the picture this far.
    pub fn arms(&self, key: &Key, skip: &[ThingId]) -> f32 {
        let aspect = self.layout.aspect;
        let frame = key.frame(aspect);
        let subject = length(sub(key.pivot, frame.eye));
        let mut most = 0f32;
        for b in self.people.iter().filter(|b| b.lies.is_none()) {
            let chest = [b.foot[0], b.foot[1], b.top - 34.];
            let far = length(sub(chest, frame.eye));
            if skip.contains(&b.id) || far > subject * 0.75 {
                continue;
            }
            let (Some(at), Some(unit)) = (frame.project(chest, aspect), frame.unit(chest)) else {
                continue;
            };
            let arm = 1. + 34. * unit / aspect - at[0].abs();
            if at[0].abs() > 1. && at[1] > -0.9 && arm > most {
                // Nobody sees the arm of someone behind a wall.
                let free = self.reach(b.id, chest, frame.eye, 2.) + 1. >= far;
                most = if free { arm } else { most };
            }
        }
        most.min(1.)
    }
    /// Heads of bystanders that the edge of the picture cuts through.
    fn cropped(&self, key: &Key, skip: &[ThingId]) -> f32 {
        let aspect = self.layout.aspect;
        let frame = key.frame(aspect);
        let mut lost = match self.arms(key, skip) {
            arm if arm > 0.015 => 26. + (arm * 120.).min(54.),
            _ => 0.,
        };
        for b in self.people.iter().filter(|b| b.lies.is_none()) {
            if skip.contains(&b.id) {
                continue;
            }
            let at = |z: f32| [b.foot[0], b.foot[1], z];
            let (Some(top), Some(chest)) = (
                frame.project(at(b.top), aspect),
                frame.project(at(b.top - 52.), aspect),
            ) else {
                continue;
            };
            let (x, y) = (top[0].abs(), top[1]);
            let cut = if x < 0.97 && y > 0.97 && chest[1] > -0.9 && chest[1] < 1.25 {
                30.
            } else if (0.86..1.07).contains(&x) && (-0.7..0.97).contains(&y) {
                11.
            } else {
                continue;
            };
            // Nobody misses the head of someone behind a wall.
            let head = at(b.top - 16.);
            if self.reach(b.id, head, frame.eye, 2.) + 1. >= length(sub(frame.eye, head)) {
                lost += cut;
            }
        }
        lost.min(84.)
    }
    /// What a wall in the picture costs.
    fn wall_costs(&self, key: &Key, middle: Vec3) -> f32 {
        let walled = self.walled(&key.frame(self.layout.aspect), middle);
        (walled - 0.1).max(0.) * 80.
    }
    /// The part of a picture of people around `middle` that a wall or a pillar in front of them takes, 0 to 1. Only
    /// the upper half counts. Text covers much of the lower one. The walls of a corridor lead the eye and are welcome
    /// at the edges. One that also reaches into the picture is in the way.
    pub fn walled(&self, frame: &Frame, middle: Vec3) -> f32 {
        let aspect = self.layout.aspect;
        let blocked = |x: f32, y: f32, along: f32| {
            let Some(point) = frame.point([x, y], middle, aspect) else {
                return false;
            };
            let near = lerp(frame.eye, point, along);
            let way = length(sub(near, frame.eye));
            self.reach(self.actor, frame.eye, near, 1.) + 2. < way
        };
        let mut lost = 0;
        for (side, y) in [(-1., 0.1), (-1., 0.65), (1., 0.1), (1., 0.65)] {
            let inner = blocked(0.35 * side, y, 0.7);
            let outer = blocked(0.65 * side, y, if inner { 0.7 } else { 0.45 });
            lost += u8::from(inner) + u8::from(outer);
        }
        f32::from(lost) / 8.
    }
    /// How far a ball gets from one point towards another.
    pub fn reach(&self, id: ThingId, from: Vec3, to: Vec3, ball: f32) -> f32 {
        let arm = sub(to, from);
        let size = length(arm);
        if size < 0.01 {
            return 0.;
        }
        if let Some(end) = way_to(self.world, from, to, ball) {
            return length(sub(end, from));
        }
        self.world
            .shot_line_test(Some(id), from, scale(arm, 1. / size), size + ball)
            .map_or(size, |d| (d - ball).clamp(0., size))
    }
    pub fn sees(&self, id: ThingId, head: Vec3, eye: Vec3) -> bool {
        self.reach(id, head, eye, 2.) + 1. >= length(sub(eye, head))
    }
    /// People and furniture between the lens and the point.
    pub fn hidden(&self, eye: Vec3, point: Vec3, skip: &[ThingId]) -> f32 {
        let arm = sub(point, eye);
        let d = length(arm).max(1.);
        let dir = scale(arm, 1. / d);
        let mut lost = 0f32;
        for b in &self.people {
            if let Some(head) = b.lies {
                // A body on the ground fills the picture when the lens stands beside it.
                let near = [0., 0.5, 1.]
                    .map(|k| length(sub(lerp(b.foot, head, k), eye)))
                    .into_iter()
                    .fold(f32::MAX, f32::min);
                if !skip.contains(&b.id) {
                    lost += (95. - near).max(0.) * 1.2;
                }
                continue;
            }
            if skip.contains(&b.id) {
                continue;
            }
            let v = sub(b.foot, eye);
            let level = arm[0].hypot(arm[1]).max(1.);
            let (x, y) = (arm[0] / level, arm[1] / level);
            let along = v[0] * x + v[1] * y;
            if along < -24. || along > level - 14. {
                continue;
            }
            let across = (v[0] * y - v[1] * x).abs();
            let height = eye[2] + dir[2] * d * (along / level).clamp(0., 1.);
            if height > b.top + 22. || height < b.foot[2] - 12. {
                continue;
            }
            // Someone right in front of the lens fills the picture.
            let wide = if along < 70. { 52. } else { 40. };
            lost += (wide - across).max(0.) * if along < 70. { 3.2 } else { 2.2 };
        }
        if let Some(space) = self.world.tactical_space() {
            lost += 26. * space.furniture(eye, point);
        }
        lost
    }
    /// Rooms look better than walls behind a head.
    fn depth(&self, id: ThingId, head: Vec3, way: Vec3) -> f32 {
        let to = sub(head, scale(way, 520.));
        self.reach(id, head, to, 2.) / 520.
    }
    /// A number from 0 to 1 that is the same on every visit.
    pub fn chance(&self, n: u32) -> f32 {
        let mut x = self
            .seed
            .wrapping_mul(0x9e37_79b9)
            .wrapping_add(n.wrapping_mul(0x85eb_ca6b));
        x ^= x >> 15;
        x = x.wrapping_mul(0x2c1b_3c6d);
        x ^= x >> 12;
        (x & 1023) as f32 / 1023.
    }
    pub fn floor(&self, id: ThingId) -> f32 {
        self.people
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.foot[2])
            .or_else(|| self.world.thing_position(id).map(|p| p[2]))
            .unwrap_or(f32::MIN)
    }

    /// A view of one point of a person from the direction `way`, at the wanted size if the room is large enough. Also
    /// returns what is wrong with it.
    fn single(
        &self,
        id: ThingId,
        point: Vec3,
        way: Vec3,
        kind: Kind,
        at: [f32; 2],
    ) -> Option<(Key, f32, f32)> {
        let half = if self.pose_of(id) == SpeakerPose::Seated && !kind.near() {
            kind.half() * 1.12
        } else {
            kind.half()
        };
        let want = half / half_tan(kind.lens());
        let ball = lens_ball(kind.lens() + 8., self.layout.aspect);
        let mut d = self.reach(id, point, add(point, scale(way, want)), ball);
        // The lens does not dig into the floor.
        let drop = point[2] - self.floor(id) - LOW;
        if way[2] < 0. && d * -way[2] > drop {
            d = drop / -way[2];
        }
        if d < 44. {
            return None;
        }
        let lens = lens_of(half, d).min(if kind == Kind::Full { 52. } else { 47. });
        let shown = d * half_tan(lens);
        Some((
            Key {
                pivot: point,
                arm: Arm::of(scale(way, d)),
                at,
                lens,
                roll: 0.,
            },
            shown,
            (1. - d / want).max(0.) * 46. + (half / shown - 1.).max(0.) * 90.,
        ))
    }
}

/// The lens stays this far above the floor.
pub(super) const LOW: f32 = 15.;

/// The people of a shot and the direction between them.
#[derive(Clone, Copy)]
pub(super) struct Set<'a> {
    pub room: &'a Room<'a>,
    pub actor: ThingId,
    pub subject: Vec3,
    pub other: Option<(ThingId, Vec3)>,
    pub gap: f32,
    /// From the subject to the other person, level.
    pub axis: Vec3,
    /// From where a face is seen best: the axis, for someone who lies the way to the feet, for a face in a wall mostly
    /// its front.
    pub look: Vec3,
}

impl<'a> Set<'a> {
    /// Someone alone is filmed from the front, two people along the line between them.
    pub fn new(room: &'a Room<'a>, actor: ThingId, other: Option<ThingId>) -> Option<Self> {
        let subject = head(room.world, actor)?;
        let facing = front(room.world, actor).unwrap_or([0., 1., 0.]);
        // Someone who can't be turned and shows the other one their back counts as alone.
        let faces = |o: Vec3| !stuck(room.world, actor) || dot(facing, flat(sub(o, subject))) > 0.;
        let other = other
            .filter(|&id| id != actor)
            .and_then(|id| Some((id, head(room.world, id)?)))
            .filter(|(_, o)| faces(*o));
        let gap = other.map_or(0., |(_, o)| (o[0] - subject[0]).hypot(o[1] - subject[1]));
        let mut axis = match other {
            Some((_, o)) if gap > 12. => flat(sub(o, subject)),
            _ => facing,
        };
        if room.pose_of(actor) == SpeakerPose::Seated && dot(facing, axis) > 0.2 {
            axis = flat(add(axis, facing));
        }
        if length(axis) < 0.5 {
            axis = [0., 1., 0.];
        }
        Some(Self {
            room,
            actor,
            subject,
            other: other.filter(|_| gap > 12.),
            gap,
            axis,
            look: Self::look_of(room, actor, subject, axis),
        })
    }
    fn look_of(room: &Room, id: ThingId, head: Vec3, axis: Vec3) -> Vec3 {
        // A face in a wall looks straight ahead, wherever the other one stands.
        if room.world.bare_face(id).is_some() {
            let ahead = front(room.world, id).unwrap_or(axis);
            return flat(add(axis, scale(ahead, 2.)));
        }
        let feet = room
            .lies(id)
            .and_then(|_| room.world.thing_position(id))
            .map(|foot| flat(sub(foot, head)));
        feet.filter(|v| length(*v) > 0.5).unwrap_or(axis)
    }
    /// The one who is seen lies.
    fn lies(&self) -> bool {
        self.room.pose_of(self.actor) == SpeakerPose::Reclining
    }
    /// The same two people, looking at the listener.
    pub fn turned(&self) -> Option<Set<'a>> {
        let (id, head) = self.other?;
        if stuck(self.room.world, id) {
            return Set::new(self.room, id, Some(self.actor));
        }
        let axis = scale(self.axis, -1.);
        Some(Set {
            room: self.room,
            actor: id,
            subject: head,
            other: Some((self.actor, self.subject)),
            gap: self.gap,
            axis,
            look: Self::look_of(self.room, id, head, axis),
        })
    }
    /// 1 or -1: on which hand of the axis the camera stands when it keeps to the given side of the room.
    pub fn hand(&self, side: Vec3) -> f32 {
        if dot(turn(self.axis, 90.), side) >= 0. {
            1.
        } else {
            -1.
        }
    }
    /// The side of the room from which the two are seen best.
    pub fn better_side(&self) -> Vec3 {
        let value = |hand: f32| {
            let mut sum = 0.;
            for (kind, weight) in [(Kind::Over, 1.), (Kind::Two, 0.7), (Kind::Close, 0.6)] {
                let of = |s: &Set, hand| {
                    s.search(kind, Angle::Level, hand, None, f32::MIN)
                        .map_or(-40., |p| p.score)
                };
                sum += weight * of(self, hand);
                if let Some(o) = self.turned() {
                    sum += weight * of(&o, -hand);
                }
            }
            sum
        };
        let hand = if value(1.) >= value(-1.) { 1. } else { -1. };
        scale(turn(self.axis, 90.), hand)
    }
    pub fn pair(&self) -> Vec<ThingId> {
        let mut v = vec![self.actor];
        v.extend(self.other.map(|o| o.0));
        v
    }

    /// The people who stand around and look at the two. Backs do not listen.
    pub fn audience(&self) -> Vec<ThingId> {
        let near = self.other.map(|o| o.0);
        self.room
            .people
            .iter()
            .filter(|b| b.id != self.actor && Some(b.id) != near)
            .filter(|b| (b.foot[2] + 150. - self.subject[2]).abs() < 70.)
            .filter(|b| {
                let to = sub(self.subject, [b.foot[0], b.foot[1], self.subject[2]]);
                let far = length(to);
                (70. ..330.).contains(&far)
                    && front(self.room.world, b.id)
                        .is_some_and(|ahead| dot(ahead, scale(to, 1. / far)) > 0.45)
            })
            .map(|b| b.id)
            .collect()
    }

    /// Try the places for a shot and keep the best.
    /// A place that cannot get more than `floor` points may be left out.
    pub fn search(
        &self,
        kind: Kind,
        angle: Angle,
        hand: f32,
        last: Option<Shown>,
        floor: f32,
    ) -> Option<Pick> {
        let mut best = Best { pick: None, floor };
        match kind {
            Kind::Medium | Kind::Close | Kind::Face | Kind::Eyes | Kind::Full => {
                self.singles(kind, angle, hand, last, &mut best);
            }
            Kind::Over => self.shoulder(angle, hand, last, &mut best),
            Kind::Two | Kind::Profile | Kind::Wide | Kind::Vista => {
                self.together(kind, angle, hand, last, &mut best);
            }
            Kind::Above => self.above(&mut best),
            Kind::Along => self.along(hand, &mut best),
        }
        best.pick
    }

    /// Two similar views of the same person in a row look like a mistake.
    fn jump(&self, last: Option<Shown>, way: Vec3, half: f32) -> f32 {
        let Some(l) = last.filter(|l| l.who == self.actor) else {
            return 0.;
        };
        let angle = dot(l.way, way).clamp(-1., 1.).acos().to_degrees();
        let size = (l.half / half).max(half / l.half);
        if angle < 28. && size < 1.32 { 48. } else { 0. }
    }

    fn singles(&self, kind: Kind, angle: Angle, hand: f32, last: Option<Shown>, best: &mut Best) {
        let ideal = match kind {
            Kind::Close => 29.,
            Kind::Face | Kind::Eyes => 22.,
            Kind::Full => 48.,
            _ => 37.,
        };
        let seated = self.room.pose_of(self.actor) == SpeakerPose::Seated;
        let lies = self.lies();
        let rises: [f32; 3] = match angle {
            Angle::High if lies => [0.85, 1.2, 0.55],
            _ if lies => [0.14, 0.27, 0.42],
            Angle::Level | Angle::Dutch if seated => [-0.09, 0.02, 0.13],
            Angle::Level | Angle::Dutch => [0.02, -0.09, 0.13],
            Angle::Low => [-0.36, -0.5, -0.24],
            Angle::High => [0.52, 0.74, 0.34],
        };
        // Someone who lies is seen from the feet and above, or from the side.
        let (ideal, turns) = match angle {
            Angle::High if lies => (24., [24., -24., 44., -44., 8., 66., -66., 95., -95.]),
            _ if lies => (82., [82., -82., 66., -66., 100., -100., 50., -50., 118f32]),
            _ => (ideal, [30., 21., 40., 52., 12., 66., -18., -32., -50.]),
        };
        let mut y = self.room.layout.eyes(kind);
        if lies && angle == Angle::High {
            y = y.max(0.34);
        }
        for (n, turned) in turns.into_iter().enumerate() {
            for (m, rise) in rises.into_iter().enumerate() {
                let mut way = turn(self.look, turned * hand);
                way[2] = rise;
                let way = normalise(way);
                let stale = self.room.stale(self.actor, way);
                let wrong = turned < 0. && self.other.is_some() && !lies;
                let mut most = 104. + 6. * self.room.chance(n as u32)
                    - (turned.abs() - ideal).abs() * 0.4
                    - m as f32 * 3.5
                    - if wrong { 42. } else { 0. }
                    - stale;
                if !best.hopes(most) {
                    continue;
                }
                // Leave room in the direction of the look.
                let room = match kind {
                    _ if lies => 0.,
                    Kind::Eyes => 0.1,
                    _ => 0.2,
                };
                let x = room * hand * (turned / 34f32).clamp(-1., 1.);
                let Some((mut key, half, lost)) =
                    self.room
                        .single(self.actor, self.subject, way, kind, [x, y])
                else {
                    continue;
                };
                let eye = key.eye();
                if angle == Angle::Dutch {
                    key.roll = 7.5 * hand;
                }
                let mut score = 100. - lost - (turned.abs() - ideal).abs() * 0.4 - m as f32 * 3.5;
                if wrong {
                    score -= 42.;
                }
                let jump = self.jump(last, way, half);
                score -= jump + stale;
                most -= lost + jump;
                if !best.hopes(most) {
                    continue;
                }
                let hidden = self.room.hidden(eye, self.subject, &[self.actor]);
                most -= hidden.min(110.);
                if !best.hopes(most) {
                    continue;
                }
                let cropped = self.room.cropped(&key, &[self.actor]) * 0.7;
                if !best.hopes(most - cropped) {
                    continue;
                }
                score -= cropped;
                score -= hidden.min(110.);
                score += 15. * self.room.depth(self.actor, self.subject, way) - 8.;
                score += 6. * self.room.chance(n as u32) - 3.;
                if best.hopes(score) {
                    score -= self.room.wall_costs(&key, self.subject);
                }
                best.keep(Pick {
                    score,
                    key,
                    way,
                    half,
                    lost: hidden,
                });
            }
        }
    }

    /// The listener's head and shoulder stand at the edge, the speaker faces us beside them.
    fn shoulder(&self, angle: Angle, hand: f32, last: Option<Shown>, best: &mut Best) {
        let Some((other, o)) = self.other else {
            return;
        };
        let lies = self.lies();
        let most = if lies { 175. } else { 95. };
        if !(62.0..=340.).contains(&self.gap)
            || (o[2] - self.subject[2]).abs() > most
            || self.room.pose_of(other) == SpeakerPose::Reclining
        {
            return;
        }
        // Whoever turns away from the speaker would show us a face where a shoulder belongs.
        let turned = front(self.room.world, other).map_or(0., |ahead| dot(ahead, self.axis));
        if turned > 0.35 {
            return;
        }
        let layout = self.room.layout;
        let kind = Kind::Over;
        let rises = match angle {
            _ if lies => [26., 44., 12.],
            Angle::Level | Angle::Dutch => [7., 18., -4.],
            Angle::Low => [-34., -24., -14.],
            Angle::High => [44., 58., 30.],
        };
        let places = [104., 128., 84., 152., 68.]
            .into_iter()
            .flat_map(|behind| [1., 0.84].map(|near| (behind, kind.half() * near)));
        for (n, (behind, wanted)) in places.enumerate() {
            for (m, rise) in rises.into_iter().enumerate() {
                let across = turn(self.axis, 90. * hand);
                let mut lens = kind.lens();
                let (mut eye, mut half) = (o, wanted);
                for _ in 0..3 {
                    let wide = half_tan(lens) * layout.aspect;
                    // Between the speaker, a third off the middle, and the head that the edge cuts through.
                    let edge = (0.62 + HEAD / (behind * wide)).min(1.08);
                    let angle = (ASIDE * wide).atan() + (edge * wide).atan();
                    let aside = offset(behind, self.gap, angle);
                    eye = add(
                        add(o, scale(self.axis, behind)),
                        add(scale(across, aside.max(26.)), [0., 0., rise]),
                    );
                    let d = length(sub(eye, self.subject));
                    lens = lens_of(wanted, d).clamp(12., 40.);
                    half = d * half_tan(lens);
                }
                let ball = lens_ball(lens, layout.aspect);
                let d = length(sub(eye, self.subject));
                let way = normalise(sub(eye, self.subject));
                let mut score = 104. - (behind - 104f32).abs() * 0.06 - m as f32 * 4.;
                score -= turned.max(0.) * 60.;
                score -= (half / wanted - 1.).abs() * 60.;
                score -= self.jump(last, way, half) + self.room.stale(self.actor, way);
                let more = 4. + 6. * self.room.chance(40 + n as u32);
                if !best.hopes(score + more) {
                    continue;
                }
                let hidden = self.room.hidden(eye, self.subject, &[self.actor, other]);
                score -= hidden.min(110.);
                if !best.hopes(score + more)
                    || self.room.reach(self.actor, self.subject, eye, ball) + 0.6 < d
                {
                    continue;
                }
                score += 15. * self.room.depth(self.actor, self.subject, way) - 8.;
                score += 6. * self.room.chance(40 + n as u32) - 3.;
                let key = Key {
                    pivot: self.subject,
                    arm: Arm::of(sub(eye, self.subject)),
                    at: [ASIDE * hand, layout.eyes(kind)],
                    lens,
                    roll: if angle == Angle::Dutch { 6. * hand } else { 0. },
                };
                score -= self.room.cropped(&key, &[self.actor, other]) * 0.8;
                // A back is a frame for the face. It must not become the picture.
                let Some(veil) = veil(&key.frame(layout.aspect), layout.aspect, o, self.subject)
                else {
                    continue;
                };
                score -= (veil.taken - 0.26).max(0.) * 260. + (0.12 - veil.free).max(0.) * 160.;
                best.keep(Pick {
                    score,
                    key,
                    way,
                    half,
                    lost: hidden,
                });
            }
        }
    }

    /// How far the people around stand from the middle, as far as they belong to the group.
    fn spread(&self, middle: Vec3) -> f32 {
        self.room
            .people
            .iter()
            .filter(|b| (b.foot[2] - (middle[2] - 150.)).abs() < 90.)
            .map(|b| (b.foot[0] - middle[0]).hypot(b.foot[1] - middle[1]))
            .filter(|d| *d < 290.)
            .fold(0., f32::max)
    }

    /// Both people, or the room around them.
    fn together(&self, kind: Kind, angle: Angle, hand: f32, last: Option<Shown>, best: &mut Best) {
        let layout = self.room.layout;
        let place = matches!(kind, Kind::Wide | Kind::Vista);
        let heads = match self.other {
            Some((_, o)) => vec![self.subject, o],
            None if place => vec![self.subject],
            None => return,
        };
        if self.gap > if place { 620. } else { 420. } {
            return;
        }
        let middle = scale(
            heads.iter().fold([0.; 3], |a, &b| add(a, b)),
            1. / heads.len() as f32,
        );
        let half = match kind {
            Kind::Profile => (self.gap * 0.5 + 38.) / layout.aspect,
            Kind::Two => (self.gap * 0.5 + 58.) / layout.aspect,
            _ => ((self.gap * 0.5 + 58.) * 1.3).max(self.spread(middle) + 45.) / layout.aspect,
        }
        .max(kind.half())
        // One of them may stand while the other lies.
        .max(
            self.other
                .map_or(0., |(_, o)| (o[2] - self.subject[2]).abs() * 0.5 + 38.),
        );
        let lens = kind.lens();
        let want = half / half_tan(lens);
        let people = self.pair();
        let rises: &[f32] = match (kind, angle) {
            (Kind::Profile, Angle::Low) => &[-0.16, -0.08],
            (Kind::Profile, _) => &[0.0, 0.07],
            (Kind::Two, Angle::Low) => &[-0.2, -0.1],
            (Kind::Two, Angle::High) => &[0.45, 0.62],
            (Kind::Two, _) => &[0.05, 0.16, 0.3],
            (Kind::Wide, Angle::Low) => &[-0.12, -0.05],
            (Kind::Wide, Angle::High) => &[0.7, 0.95, 0.5],
            (Kind::Wide, _) => &[0.16, 0.3, 0.45, 0.04],
            (_, Angle::High) => &[0.9, 1.2, 0.65],
            _ => &[0.3, 0.46, 0.66, 0.14],
        };
        let turns: &[f32] = if kind == Kind::Profile {
            &[0., 7., -7.]
        } else {
            &[18., -18., 0., 36., -36., 52., -52., 68., -68.]
        };
        for (n, &turned) in turns.iter().enumerate() {
            for (m, &rise) in rises.iter().enumerate() {
                let mut way = turn(self.axis, 90. * hand + turned);
                way[2] = rise;
                let way = normalise(way);
                let mut most = 106. + 6. * self.room.chance(80 + n as u32)
                    - (turned.abs() - 18.).abs() * 0.25
                    - m as f32 * 2.;
                if !best.hopes(most) {
                    continue;
                }
                let ball = lens_ball(lens + 6., layout.aspect);
                let mut d =
                    self.room
                        .reach(self.actor, middle, add(middle, scale(way, want)), ball);
                let drop = middle[2] - self.room.floor(self.actor) - LOW;
                if way[2] < 0. && d * -way[2] > drop {
                    d = drop / -way[2];
                }
                if d < want * if kind == Kind::Vista { 0.42 } else { 0.5 } {
                    continue;
                }
                let wide = lens_of(half, d).min(match kind {
                    Kind::Two | Kind::Profile => 48.,
                    Kind::Wide => 56.,
                    _ => 62.,
                });
                let shown = d * half_tan(wide);
                if shown < half * if kind == Kind::Vista { 0.62 } else { 0.8 } {
                    continue;
                }
                let eye = add(middle, scale(way, d));
                let mut score =
                    100. - (1. - d / want).max(0.) * 60. - (turned.abs() - 18.).abs() * 0.25;
                score -= m as f32 * 2.;
                let jump = self.jump(last, way, shown) * 0.5;
                score -= jump;
                most -= (1. - d / want).max(0.) * 60. + jump;
                if !best.hopes(most) {
                    continue;
                }
                let mut hidden = 0f32;
                for &p in &heads {
                    hidden = hidden.max(self.room.hidden(eye, p, &people));
                }
                if !best.hopes(most - hidden.min(70.) * 1.6)
                    || heads
                        .iter()
                        .zip(&people)
                        .any(|(&p, &id)| !self.room.sees(id, p, eye))
                {
                    continue;
                }
                score -= hidden.min(70.) * 1.6;
                score += 18. * self.room.depth(self.actor, middle, way) - 9.;
                score += 6. * self.room.chance(80 + n as u32) - 3.;
                let key = Key {
                    pivot: middle,
                    arm: Arm::of(scale(way, d)),
                    at: [0., layout.eyes(kind)],
                    lens: wide,
                    roll: if angle == Angle::Dutch { 6. * hand } else { 0. },
                };
                score -= self.room.cropped(&key, &[]);
                if best.hopes(score) {
                    score -= self.room.wall_costs(&key, middle);
                }
                best.keep(Pick {
                    score,
                    key,
                    way,
                    half: shown,
                    lost: hidden,
                });
            }
        }
    }

    fn above(&self, best: &mut Best) {
        let lies = self.lies();
        let mut y = self.room.layout.eyes(Kind::Above);
        let turns = if lies {
            // The head up in the picture, the body below it.
            y = y.max(0.44);
            [16., -16., 38., -38., 0., 62., -62., 88., -88.]
        } else {
            [64., -64., 90., -90., 30., -30., 130., -130., 180.]
        };
        for (n, angle) in turns.into_iter().enumerate() {
            for rise in [1.15, 0.75, 1.7] {
                let mut way = turn(self.look, angle);
                way[2] = rise;
                let way = normalise(way);
                let Some((key, half, lost)) =
                    self.room
                        .single(self.actor, self.subject, way, Kind::Above, [0., y])
                else {
                    continue;
                };
                let hidden = self.room.hidden(key.eye(), self.subject, &[self.actor]);
                let score = 100. - lost - (rise - 1.15f32).abs() * 18. - hidden.min(110.)
                    + 5. * self.room.chance(120 + n as u32)
                    - self.room.stale(self.actor, way)
                    - if lies { angle.abs() * 0.2 } else { 0. };
                best.keep(Pick {
                    score,
                    key,
                    way,
                    half,
                    lost: hidden,
                });
            }
        }
    }

    fn along(&self, hand: f32, best: &mut Best) {
        let low = 52.;
        let chest = sub(self.subject, [0., 0., low]);
        // The layout knows the height of the eyes. The chest is that much lower.
        let y = self.room.layout.eyes(Kind::Along) - low / Kind::Along.half();
        for angle in [38., -38., 60., -60., 90., -90., 145., -145.] {
            let mut way = turn(self.axis, angle * hand);
            way[2] = 0.2;
            let way = normalise(way);
            let Some((key, half, lost)) =
                self.room
                    .single(self.actor, chest, way, Kind::Along, [0.12 * hand, y])
            else {
                continue;
            };
            let hidden = self.room.hidden(key.eye(), chest, &[self.actor]);
            let score = 100.
                - lost
                - angle.abs() * 0.12
                - if angle < 0. { 10. } else { 0. }
                - hidden.min(110.);
            best.keep(Pick {
                score,
                key,
                way,
                half,
                lost: hidden,
            });
        }
    }
}

/// The best place so far. Lines of sight take the most time, so a place that cannot win any more is left out before
/// they are looked at.
struct Best {
    pick: Option<Pick>,
    floor: f32,
}

impl Best {
    /// `most` is what a place gets if nothing else speaks against it.
    fn hopes(&self, most: f32) -> bool {
        let beaten = self.pick.map_or(self.floor, |p| p.score.max(self.floor));
        most + 0.01 > beaten
    }

    fn keep(&mut self, pick: Pick) {
        if self.pick.is_none_or(|b| pick.score > b.score) {
            self.pick = Some(pick);
        }
    }
}

/// What the one in front, whose back we see, takes from a picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct Veil {
    /// Room between them and the face, in half pictures. Below zero they cover it.
    pub free: f32,
    /// Their part of the whole picture.
    pub taken: f32,
}

/// Looks at the head and the shoulders at `front`, with the face behind them.
pub(super) fn veil(frame: &Frame, aspect: f32, front: Vec3, face: Vec3) -> Option<Veil> {
    let (f, unit) = (frame.project(front, aspect)?, frame.unit(front)?);
    let (me, mine) = (frame.project(face, aspect)?, frame.unit(face)?);
    let side = if f[0] < me[0] { -1. } else { 1. };
    let apart = (f[0] - me[0]) * side - 12. * mine / aspect;
    let (head, shoulders) = (HEAD * unit / aspect, 29. * unit / aspect);
    let collar = f[1] - 26. * unit;
    let mut free = apart - head;
    if collar > me[1] - 16. * mine {
        free = free.min(apart - shoulders);
    }
    let across = |half: f32| ((f[0] + half).min(1.) - (f[0] - half).max(-1.)).max(0.) * 0.5;
    let tall = |low: f32, high: f32| (high.min(1.) - low.max(-1.)).max(0.) * 0.5;
    let taken =
        across(head) * tall(collar, f[1] + 19. * unit) + across(shoulders) * tall(-1., collar);
    Some(Veil { free, taken })
}

/// How far to the side of a head the lens must stand, `behind` it, so that the head and a person `gap` in front of it
/// appear the given angle apart.
pub(super) fn offset(behind: f32, gap: f32, angle: f32) -> f32 {
    let seen = |x: f32| (x / behind).atan() - (x / (behind + gap)).atan();
    // The angle grows up to the geometric mean of the two distances.
    let (mut lo, mut hi) = (0., (behind * (behind + gap)).sqrt());
    if seen(hi) < angle {
        return hi;
    }
    for _ in 0..24 {
        let x = (lo + hi) * 0.5;
        if seen(x) < angle {
            lo = x;
        } else {
            hi = x;
        }
    }
    hi
}

/// The way to the right of a level view.
pub(super) fn right_of(way: Vec3) -> Vec3 {
    normalise(cross(scale(way, -1.), [0., 0., 1.]))
}
