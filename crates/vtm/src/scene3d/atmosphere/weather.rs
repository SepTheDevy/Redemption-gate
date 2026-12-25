//! What a frame asks of the weather: a clear view in a fight and of a face, and the breath of the
//! living who stand still in the cold.
use std::collections::HashMap;

use render::atmosphere::Interior;
use render::style::{METRE, Sky};
use render::weather::{Breath, Moment};
use vtm_game::world::World;

use super::{Point, SceneFrame};
use crate::scene3d::{Class, GroupDraw};

/// Models of people with warm blood. The dead, the undead and whatever their masters made breathe no cloud.
const MORTALS: [&str; 10] = [
    "civ",
    "viennaguard",
    "bobbie",
    "businesswoman",
    "lonciv",
    "mugger",
    "gothgirl",
    "homelesslady",
    "nyciv",
    "nypd",
];
/// How tall they stand.
const TALL: f32 = 132.;
/// Share of the flakes that still fall in a fight, and the seconds in which the others go.
const FIGHT: f32 = 0.5;
const CHANGE: f32 = 1.2;
/// Whoever moves faster than this in a second is walking, and breathes again so many seconds after the last step.
const STILL: f32 = 25.;
const CALM: f32 = 0.8;
/// A breath farther away cannot be made out.
const FAR: f64 = 24. * METRE as f64;
/// Nothing falls before a face that is nearer than this in a conversation.
const TALK: f32 = 5. * METRE;

/// Somebody alive: the number of the thing and the way it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    pub thing: usize,
    pub facing: [f32; 2],
}

/// The people of a level.
pub(crate) fn folk(w: &World) -> Vec<Body> {
    let alive = |name: &str| MORTALS.iter().any(|m| name.starts_with(m));
    let all = w.things.iter().enumerate();
    all.filter(|(_, t)| alive(&t.tmpl))
        .map(|(thing, t)| Body {
            thing,
            facing: [t.rotation[1][0], t.rotation[1][1]],
        })
        .collect()
}

/// What is kept from one frame to the next.
#[derive(Debug, Default)]
pub(crate) struct Senses {
    share: Option<f32>,
    /// Where everybody stood, and how far they have come to rest.
    rest: HashMap<usize, (Point, f32)>,
}

impl Senses {
    pub fn moment(
        &mut self,
        frame: &SceneFrame,
        room: &Interior,
        [fight, talk]: [bool; 2],
        bodies: impl Iterator<Item = Body>,
    ) -> Moment {
        let step = (frame.real_step_ms as f32 * 0.001).max(0.);
        let goal = if fight { FIGHT } else { 1. };
        let share = self.share.map_or(goal, |s| toward(s, goal, step / CHANGE));
        self.share = Some(share);
        Moment {
            share,
            clear: if talk { faces(frame) } else { 0. },
            breaths: if cold(room) {
                self.breaths(frame, step, bodies)
            } else {
                Vec::new()
            },
        }
    }

    /// The nearest ones first.
    fn breaths(
        &mut self,
        frame: &SceneFrame,
        step: f32,
        bodies: impl Iterator<Item = Body>,
    ) -> Vec<Breath> {
        let mut before = std::mem::take(&mut self.rest);
        let mut near = Vec::new();
        for body in bodies {
            let Some(shape) = Shape::of(frame, body.thing) else {
                continue;
            };
            let away = frame.camera.eye(shape.middle.map(f64::from))[2];
            if !(0. ..=FAR).contains(&away) {
                continue;
            }
            let calm = before
                .remove(&body.thing)
                .map_or(1., |(at, calm)| rest(at, shape.middle, calm, step));
            self.rest.insert(body.thing, (shape.middle, calm));
            if calm > 0. {
                near.push((away, calm, body, shape));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let breath = |(_, share, body, shape): (f64, f32, Body, Shape)| {
            let [x, y, z] = shape.head(frame, body.thing)?;
            let [a, b] = body.facing;
            Some(Breath {
                at: [x + a * 8., y + b * 8., z - 3.],
                way: body.facing,
                turn: (body.thing as f32 * 0.381_966).fract(),
                size: 1.,
                share,
            })
        };
        near.into_iter().filter_map(breath).take(12).collect()
    }
}

/// How calm somebody is after a step.
fn rest(from: Point, to: Point, calm: f32, step: f32) -> f32 {
    let far = (0..3).map(|k| (to[k] - from[k]).powi(2)).sum::<f32>();
    let still = far.sqrt() <= STILL * step;
    toward(calm, f32::from(still), step / CALM)
}

/// The air is cold wherever it snows, rains or carries ash under the open sky.
fn cold(room: &Interior) -> bool {
    let falls = |w: &render::style::Weather| matches!(w.kind, Sky::Snow | Sky::Rain | Sky::Ash);
    room.roofs.get().is_some_and(|r| r.open) && room.style.weather.iter().any(falls)
}

fn models(frame: &SceneFrame) -> impl Iterator<Item = (usize, &GroupDraw)> {
    let all = frame.draws.iter().filter(|g| g.class == Class::Model);
    all.filter_map(|g| Some((g.thing?, g)))
}

fn points<'a>(frame: &'a SceneFrame, group: &GroupDraw) -> impl Iterator<Item = Point> + 'a {
    let faces = frame.arena.polygons(group.polygons);
    faces.flat_map(|face| face.iter().map(|v| v.pos.map(|c| c as f32)))
}

/// The pose of a body in this frame.
#[derive(Clone, Copy, Debug)]
struct Shape {
    middle: Point,
    foot: f32,
}

impl Shape {
    fn of(frame: &SceneFrame, thing: usize) -> Option<Self> {
        let mut sum = [0.; 3];
        let mut count = 0.;
        let [mut foot, mut top] = [f32::MAX, f32::MIN];
        for (_, group) in models(frame).filter(|(t, _)| *t == thing) {
            for p in points(frame, group) {
                sum = [0, 1, 2].map(|k| sum[k] + p[k]);
                count += 1.;
                foot = foot.min(p[2]);
                top = top.max(p[2]);
            }
        }
        // Whoever lies or sits hides the face in most of these poses.
        (count > 0. && top - foot > TALL * 0.75).then(|| Self {
            middle: sum.map(|v| v / count),
            foot,
        })
    }

    /// The middle of the head: of all that the model has where one should be.
    fn head(&self, frame: &SceneFrame, thing: usize) -> Option<Point> {
        let heights = self.foot + TALL * 0.8..self.foot + TALL * 1.02;
        let mut sum = [0.; 3];
        let mut count = 0.;
        for (_, group) in models(frame).filter(|(t, _)| *t == thing) {
            for p in points(frame, group).filter(|p| heights.contains(&p[2])) {
                if (p[0] - self.middle[0]).hypot(p[1] - self.middle[1]) < TALL * 0.2 {
                    sum = [0, 1, 2].map(|k| sum[k] + p[k]);
                    count += 1.;
                }
            }
        }
        (count > 12.).then(|| sum.map(|v| v / count))
    }
}

/// Distance of the farthest face that the camera of a conversation looks at.
fn faces(frame: &SceneFrame) -> f32 {
    let mut tops: HashMap<usize, Point> = HashMap::new();
    for (thing, group) in models(frame) {
        let high = points(frame, group).max_by(|a, b| a[2].total_cmp(&b[2]));
        if let Some(p) = high
            && tops.get(&thing).is_none_or(|top| p[2] > top[2])
        {
            tops.insert(thing, p);
        }
    }
    let depths = tops.values().filter_map(|top| {
        let [right, up, depth] = frame.camera.eye(top.map(f64::from)).map(|v| v as f32);
        let seen = right.abs() < depth * 0.45 && up.abs() < depth * 0.45;
        (seen && depth < TALK).then_some(depth)
    });
    depths.fold(0., f32::max)
}

fn toward(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fight_thins_the_snow_little_by_little() {
        let mut share = 1.;
        for _ in 0..6 {
            let next = toward(share, FIGHT, 0.05);
            assert!(share - next <= 0.051);
            share = next;
        }
        assert!((share - 0.7).abs() < 1e-3);
        assert_eq!(toward(0.52, FIGHT, 0.05), FIGHT);
    }

    #[test]
    fn a_walker_breathes_no_cloud_until_he_stands() {
        let step = 0.016;
        let walk = rest([0.; 3], [2., 0., 0.], 1., step);
        assert!(walk < 1.);
        let sway = rest([0.; 3], [0.1, 0.1, 0.], 0.5, step);
        assert!(sway > 0.5);
    }
}
