//! People turn and step in a scene. They used to jump into their new place at
//! the start of a line. Now the camera still knows that place in advance, and
//! the body takes its time to get there.
use super::*;
use crate::game::{Running, facing_matrix};
use std::collections::HashMap;

/// Smaller turns than this are not worth a movement.
const LEVEL: f32 = 1.5;
/// Feet move in a turn wider than this.
const FEET: f32 = 50.;
/// Units each second of somebody who walks up to a person in a talk.
const STROLL: f32 = 112.;

/// A place in the room and the direction of the body in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Spot {
    pub at: Pos,
    pub yaw: f32,
}

/// The shortest way from one direction to another, in degrees.
pub(in crate::gate::prague::stage) fn turn(from: f32, to: f32) -> f32 {
    (to - from + 180.).rem_euclid(360.) - 180.
}
/// The direction from one place to another.
pub(in crate::gate::prague::stage) fn towards(from: Pos, to: Pos) -> f32 {
    let (x, y) = (to[0] - from[0], to[1] - from[1]);
    (y.atan2(x).to_degrees() - 90.).rem_euclid(360.)
}
/// Where the body ends when it turns to `goal` and leaves `rest` degrees to the head.
pub(super) fn turned(yaw: f32, goal: f32, rest: f32) -> f32 {
    let way = turn(yaw, goal);
    let left = rest.min(way.abs());
    (goal - left.copysign(way)).rem_euclid(360.)
}

/// One movement of a body.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Motion {
    from: Spot,
    to: Spot,
    /// Milliseconds until it begins, and how long it takes.
    wait: u32,
    long: u32,
    now: u32,
    /// Where it left the body in the last frame. A script that moved it since then is right.
    last: Spot,
    feet: bool,
    walking: bool,
}

impl Motion {
    pub(super) fn new(from: Spot, to: Spot, wait: u32) -> Self {
        let far = distance(from.at, to.at);
        let way = turn(from.yaw, to.yaw).abs();
        let round = 300. + way * 4.;
        let long = if far > 4. {
            (far / STROLL * 1000. + 260.).max(round)
        } else {
            round
        };
        Self {
            from,
            to,
            wait,
            long: long as u32,
            now: 0,
            last: from,
            feet: far > 4. || way > FEET,
            walking: false,
        }
    }
    fn spot(&self) -> Spot {
        let x = self.now.saturating_sub(self.wait) as f32 / self.long.max(1) as f32;
        let x = x.clamp(0., 1.);
        // Both begin softly. The body looks where it goes before it arrives.
        let ease = |x: f32| x * x * (3. - 2. * x);
        let yaw = self.from.yaw + turn(self.from.yaw, self.to.yaw) * ease((x * 1.25).min(1.));
        Spot {
            at: nav::mix(self.from.at, self.to.at, ease(x)),
            yaw: yaw.rem_euclid(360.),
        }
    }
    fn over(&self) -> bool {
        self.now >= self.wait + self.long
    }
}

/// Everybody who can be moved, with their places.
pub(in crate::gate) type Places = HashMap<usize, Spot>;

pub(super) fn spot(r: &Running, key: usize) -> Option<Spot> {
    let t = r.world.things.get(key)?;
    let (up, forward) = (t.rotation[2], t.rotation[1]);
    // Somebody who lies or leans has a turn of their own.
    (up[2] > 0.999).then(|| Spot {
        at: t.position,
        yaw: (-forward[0])
            .atan2(forward[1])
            .to_degrees()
            .rem_euclid(360.),
    })
}

pub(in crate::gate::prague::stage) fn put(r: &mut Running, key: usize, to: Spot) {
    let yaw = f64::from(to.yaw);
    r.world.things[key].rotation = facing_matrix(yaw);
    r.world.things[key].euler = None;
    r.sim.things[key].yaw = yaw;
    if r.world.things[key].position != to.at {
        world::place(r, key, to.at);
    }
}

fn same(a: Spot, b: Spot) -> bool {
    distance(a.at, b.at) < 1. && turn(a.yaw, b.yaw).abs() < 0.5
}

/// The bodies that are on their way.
#[derive(Default)]
pub(super) struct Moves(HashMap<usize, Motion>);

/// Whose feet begin or stop to move in this frame.
#[derive(Default)]
pub(super) struct Feet {
    pub off: Vec<usize>,
    pub still: Vec<usize>,
}

impl Moves {
    pub(super) fn moves(&self, key: usize) -> bool {
        self.0.contains_key(&key)
    }
    pub(super) fn start(&mut self, key: usize, from: Spot, to: Spot, wait: u32) {
        let way = turn(from.yaw, to.yaw).abs();
        if way < LEVEL && distance(from.at, to.at) < 1. {
            return;
        }
        let walking = self.0.get(&key).is_some_and(|m| m.walking);
        let mut motion = Motion::new(from, to, wait);
        motion.walking = walking;
        self.0.insert(key, motion);
    }
    /// Everybody arrives at once, before the next line places them anew.
    pub(super) fn settle(&mut self, r: &mut Running) -> Vec<usize> {
        let mut still = vec![];
        for (key, m) in self.0.drain() {
            if spot(r, key).is_some_and(|s| same(s, m.last)) {
                put(r, key, m.to);
            }
            if m.walking {
                still.push(key);
            }
        }
        still
    }
    pub(super) fn step(&mut self, r: &mut Running, dt: u32) -> Feet {
        let mut feet = Feet::default();
        self.0.retain(|&key, m| {
            if !spot(r, key).is_some_and(|s| same(s, m.last)) {
                if m.walking {
                    feet.still.push(key);
                }
                return false;
            }
            m.now = m.now.saturating_add(dt);
            if m.feet && !m.walking && m.now >= m.wait {
                m.walking = true;
                feet.off.push(key);
            }
            let to = if m.over() { m.to } else { m.spot() };
            put(r, key, to);
            m.last = spot(r, key).unwrap_or(to);
            if m.over() && m.walking {
                feet.still.push(key);
            }
            !m.over()
        });
        feet
    }
}

/// The places of all people.
pub(super) fn places(r: &Running) -> Places {
    (0..r.world.things.len())
        .filter(|&k| matches!(r.world.things[k].thing_type, 0 | 7) && !r.gone[k])
        .filter_map(|k| Some((k, spot(r, k)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, yaw: f32) -> Spot {
        Spot {
            at: [x, 0., 0.],
            yaw,
        }
    }

    #[test]
    fn a_body_turns_the_short_way_and_ends_where_it_should() {
        assert_eq!(turn(350., 10.), 20.);
        assert_eq!(turn(10., 350.), -20.);
        let mut m = Motion::new(at(0., 350.), at(0., 10.), 0);
        assert_eq!(m.spot(), at(0., 350.));
        m.now = m.long * 2 / 5;
        assert!(turn(0., m.spot().yaw).abs() < 6.);
        m.now = m.long;
        assert!(m.over() && turn(10., m.spot().yaw).abs() < 0.01);
    }

    #[test]
    fn a_step_starts_and_stops_softly_and_moves_the_feet() {
        let mut m = Motion::new(at(0., 0.), at(80., 0.), 200);
        assert!(m.feet);
        m.now = 200;
        assert_eq!(m.spot().at[0], 0.);
        let mut far = 0.;
        let mut fastest = 0f32;
        for _ in 0..200 {
            m.now += 10;
            let x = m.spot().at[0];
            assert!(x >= far);
            fastest = fastest.max((x - far) * 100.);
            far = x;
        }
        assert!((far - 80.).abs() < 0.01);
        assert!(fastest < 190., "{fastest}");
        // A glance to the side needs no feet.
        assert!(!Motion::new(at(0., 0.), at(0., 30.), 0).feet);
    }

    #[test]
    fn the_head_does_the_last_part_of_a_turn() {
        assert_eq!(turned(0., 90., 15.), 75.);
        assert_eq!(turned(0., 270., 15.), 285.);
        assert_eq!(turned(0., 10., 15.), 0.);
        assert!((towards([0.; 3], [0., 50., 0.])).abs() < 0.01);
        assert!((towards([0.; 3], [50., 0., 0.]) - 270.).abs() < 0.01);
    }
}
