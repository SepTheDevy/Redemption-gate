//! The way of the lens. Every move is built around a good picture that was found before, tried in the real room at
//! full size, smaller and mirrored, and never enters a wall, crosses to the other side of the talk or loses the face.
use super::super::SpeakerPose;
use super::super::pose::{Vec3, add, dot, length, scale, sub};
use super::film::{Ease, Key, Rack, Take, half_tan, lens_ball, lens_of};
use super::plan::{Idea, Part};
use super::set::{LOW, Pick, Set, head, head_span, right_of, veil};
use super::shots::{Kind, Move};
use crate::rpg::conversation::reading::Tone;

/// The cosine of the largest turn from one view to the next without a cut.
const SWING: f32 = 0.8;
/// The parts of a move that have to be free.
const STEPS: usize = 6;

impl Kind {
    /// How much a push enlarges the subject in a second, as an exponent.
    fn push(self) -> f32 {
        match self {
            Kind::Vista | Kind::Wide => 0.062,
            Kind::Full | Kind::Above => 0.06,
            Kind::Two | Kind::Medium => 0.056,
            Kind::Over | Kind::Close => 0.046,
            Kind::Profile => 0.042,
            Kind::Face => 0.036,
            Kind::Eyes => 0.026,
            Kind::Along => 0.02,
        }
    }
    /// How fast the lens goes around, in degrees per second.
    fn arc(self) -> f32 {
        match self {
            Kind::Vista | Kind::Wide => 4.4,
            Kind::Two | Kind::Full | Kind::Above => 5.4,
            Kind::Over => 3.6,
            Kind::Profile => 4.2,
            Kind::Eyes => 3.2,
            _ => 6.,
        }
    }
}

struct Way {
    keys: [Key; 2],
    ease: Ease,
    still: f32,
}

/// Both ends of a move around the picture `p`. `size` scales the move and `hand` is the side to which it goes.
fn way(set: &Set, idea: &Idea, p: Key, ms: f32, size: f32, hand: f32) -> Option<Way> {
    let kind = idea.kind;
    let secs = (ms * 0.001).clamp(2.2, 11.);
    let steady = Ease::Steady(ms);
    let turned = |key: Key, yaw: f32, rise: f32, grow: f32| {
        let mut k = key;
        k.arm.yaw += yaw;
        k.arm.rise = (k.arm.rise + rise).clamp(-40., 80.);
        k.arm.reach *= grow;
        k
    };
    let push = |power: f32| {
        let g = (kind.push() * secs * size * power).exp().clamp(1.03, 1.95);
        let far = turned(p, -2.5 * hand * size, 0., g.powf(0.6));
        let mut near = turned(p, 2.5 * hand * size, 0., g.powf(-0.4));
        near.arm.reach = near.arm.reach.max(46.);
        near.at[0] *= 0.82;
        [far, near]
    };
    Some(match idea.act {
        Move::Hold => {
            let [a, b] = push(0.35);
            Way {
                keys: [a, b],
                ease: steady,
                still: 0.6,
            }
        }
        Move::Push => Way {
            keys: push(1.),
            ease: steady,
            still: 0.6,
        },
        Move::Pull => {
            let [near, far] = {
                let [a, b] = push(1.25);
                [b, a]
            };
            // The room opens up from a little higher.
            Way {
                keys: [near, turned(far, 0., 5. * size, 1.)],
                ease: steady,
                still: 0.4,
            }
        }
        Move::Arc => {
            let a = (kind.arc() * secs * size).clamp(5., 42.) * 0.5 * hand;
            Way {
                keys: [turned(p, -a, 0., 1.04), turned(p, a, 0., 0.96)],
                ease: steady,
                still: 0.5,
            }
        }
        Move::Slide => {
            let right = scale(right_of(scale(p.arm.vector(), 1. / p.arm.reach)), hand);
            if kind.open() || kind == Kind::Profile {
                // A dolly beside the people: near things pass the lens faster than far ones.
                let half = p.arm.reach * half_tan(p.lens) * set.room.layout.aspect;
                let most = if kind == Kind::Profile { 0.2 } else { 0.42 };
                let w = half * (0.055 * secs * size).clamp(0.05, most);
                let at = |k: f32| Key {
                    pivot: add(p.pivot, scale(right, w * k)),
                    ..p
                };
                Way {
                    keys: [at(-0.5), at(0.5)],
                    ease: steady,
                    still: 0.5,
                }
            } else {
                let w = (p.arm.reach * 0.075 * secs * size).clamp(8., 110.);
                let slip = (0.028 * secs * size).min(0.15) * hand;
                let at = |k: f32| {
                    let mut key = p.moved(add(p.eye(), scale(right, w * k)));
                    key.at[0] = (p.at[0] - 2. * slip * k).clamp(-0.5, 0.5);
                    key
                };
                Way {
                    keys: [at(-0.5), at(0.5)],
                    ease: steady,
                    still: 0.5,
                }
            }
        }
        Move::Crane => {
            let high = turned(p, -9. * hand * size, 27. * size, 1. + 0.22 * size);
            Way {
                keys: [high, turned(p, 0., 0., 0.95)],
                ease: Ease::Settle(ms * 0.44),
                still: 1.,
            }
        }
        Move::Rise => {
            let down = turned(p, -3. * hand * size, -13. * size, 1.04);
            Way {
                keys: [down, turned(p, 2. * hand * size, 6. * size, 0.95)],
                ease: steady,
                still: 0.7,
            }
        }
        Move::Reveal => {
            // Right behind the listener, whose back hides the speaker.
            let (_, o) = set.other?;
            let back = if kind == Kind::Over { 50. } else { 62. };
            let eye = add(add(o, scale(set.axis, back)), [0., 0., 3.]);
            let mut from = p.moved(eye);
            from.at[0] = 0.;
            Way {
                keys: [from, p],
                ease: Ease::Settle(ms * 0.36),
                still: 1.,
            }
        }
        Move::Vertigo => {
            let half = p.arm.reach * half_tan(p.lens);
            let end = p.arm.reach * (1. - 0.42 * size);
            if end < 50. {
                return None;
            }
            let mut near = p;
            near.arm.reach = end;
            near.lens = lens_of(half, end).min(52.);
            Way {
                keys: [p, near],
                ease: Ease::Glide(ms * 0.94),
                still: 0.,
            }
        }
        Move::Follow => Way {
            keys: [
                turned(p, -7. * hand * size, 0., 1.),
                turned(p, 7. * hand * size, 0., 0.97),
            ],
            ease: steady,
            still: 0.5,
        },
    })
}

/// Every step of the way is in free space and shows what the shot is about. At both ends, walls close to the lens
/// take no more of the picture than `walls`.
fn clear(set: &Set, idea: &Idea, pick: &Pick, keys: [Key; 2], side: Vec3, walls: f32) -> bool {
    let room = set.room;
    let aspect = room.layout.aspect;
    let floor = room.floor(set.actor);
    // Only a view that keeps to its side can leave it.
    let kept = dot(sub(pick.key.eye(), set.subject), side) > 0.;
    let mut skip = vec![set.actor];
    if idea.kind.shared() || idea.act == Move::Reveal {
        skip = set.pair();
    }
    let arms = room.arms(&pick.key, &skip) + 0.02;
    for n in 0..=STEPS {
        let key = Key::mix(keys[0], keys[1], n as f32 / STEPS as f32);
        let eye = key.eye();
        if eye[2] < floor + LOW - 1.
            || room.reach(set.actor, key.pivot, eye, lens_ball(key.lens, aspect)) + 0.6
                < key.arm.reach
        {
            return false;
        }
        if kept && set.other.is_some() && dot(sub(eye, set.subject), side) < -3. {
            return false;
        }
        if room.hidden(eye, set.subject, &skip) > pick.lost + 22. {
            return false;
        }
        if n % STEPS != 0 {
            continue;
        }
        let frame = key.frame(aspect);
        let seen = |p: Vec3| frame.project(p, aspect);
        let Some(me) = seen(set.subject) else {
            return false;
        };
        if me[0].abs() > 0.8
            || me[1] > 0.93
            || room.arms(&key, &skip) > arms
            || room.walled(&frame, key.pivot) > walls
        {
            return false;
        }
        let Some((_, o)) = set.other else { continue };
        match idea.kind {
            Kind::Two | Kind::Profile
                if seen(o).is_none_or(|p| p[0].abs() > 0.92 || (p[0] - me[0]).abs() < 0.22) =>
            {
                return false;
            }
            // The back in front must not slip over the face or grow into the picture.
            Kind::Over if idea.act != Move::Reveal || n > 0 => {
                let front = |key: &Key| veil(&key.frame(aspect), aspect, o, set.subject);
                let first = front(&pick.key);
                let free = first.map_or(0., |v| v.free).min(0.1) - 0.05;
                let taken = first.map_or(1., |v| v.taken).max(0.24) + 0.05;
                if front(&key).is_some_and(|v| v.free < free || v.taken > taken) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// Put the chosen picture into motion.
pub(super) fn take(
    set: &Set,
    idea: &Idea,
    pick: &Pick,
    part: &Part,
    side: Vec3,
    before: Option<(Take, f32)>,
    hand: f32,
) -> Take {
    let ms = part.len.max(2200) as f32;
    let power = idea.power * (0.8 + 0.45 * part.force);
    let quiet = [Move::Push, Move::Arc, Move::Slide, Move::Pull, Move::Hold];
    let aspect = set.room.layout.aspect;
    let walls = (set.room)
        .walled(&pick.key.frame(aspect), pick.key.pivot)
        .max(0.125);
    let mut found = None;
    'search: for (n, act) in std::iter::once(idea.act).chain(quiet).enumerate() {
        if n > 0 && act == idea.act {
            continue;
        }
        let idea = Idea { act, ..*idea };
        for size in [1., 0.68, 0.42, 0.24] {
            for hand in [hand, -hand] {
                if let Some(w) = way(set, &idea, pick.key, ms, size * power, hand)
                    && clear(set, &idea, pick, w.keys, side, walls)
                {
                    found = Some((act, w));
                    break 'search;
                }
            }
        }
    }
    let (act, w) = found.unwrap_or((
        Move::Hold,
        Way {
            keys: [pick.key; 2],
            ease: Ease::Steady(ms),
            still: 0.,
        },
    ));
    // Travel from the running picture instead of a cut where the way is free.
    let flow = part.flow.filter(|_| {
        before.is_some_and(|(t, age)| {
            let from = t.frame(age, 1.);
            let to = w.keys[0].eye();
            let ball = lens_ball(from.lens.max(w.keys[0].lens), aspect);
            let far = length(sub(to, from.eye));
            // A long way round shows nobody but the wall between them.
            let seen = |eye: Vec3, look: Vec3| {
                let v = sub(look, eye);
                scale(v, 1. / length(v).max(0.01))
            };
            let turn = dot(
                seen(from.eye, from.look),
                seen(to, w.keys[0].frame(aspect).look),
            );
            turn > SWING && far < 300. && set.room.reach(set.actor, from.eye, to, ball) + 0.6 >= far
        })
    });
    let unrest = match part.tone {
        Tone::Threat => 1. + 0.9 * part.force,
        Tone::Wonder => 0.9,
        Tone::Grief => 0.75,
        _ => 0.6,
    } * match act {
        Move::Crane | Move::Slide | Move::Vertigo => 0.35,
        _ if idea.kind == Kind::Vista => 0.3,
        _ => 1.,
    };
    let rack = set
        .other
        .filter(|_| act == Move::Reveal && set.room.pose_of(set.actor) != SpeakerPose::Reclining)
        .map(|(id, _)| Rack {
            from: id,
            at: (ms * 0.12) as u32,
            over: 900,
        });
    Take {
        kind: idea.kind,
        angle: idea.angle,
        act,
        subject: set.actor,
        anchor: head(set.room.world, set.actor).unwrap_or(set.subject),
        head: head_span(set.room.world, set.actor),
        keys: w.keys,
        ease: w.ease,
        aspect,
        still: w.still,
        unrest,
        rack,
        start: part.start,
        flow,
    }
}
