//! Where people look. The plan of a line says at whom or at what. This file
//! finds the direction for each neck in every frame, so a look stays on
//! somebody who walks.
use super::*;
use crate::game::Running;
use std::collections::HashMap;
use vtm_game::anim::{gaze, player::LayerId};
use vtm_game::rpg::conversation::performance::Look;

/// How much of a look the head does. The eyes would do the rest.
const HEAD: f32 = 0.82;
/// Somebody who sits, leans or lies moves the head less.
const STILL: f32 = 0.55;
/// A clip of the scene already moves the head.
const BUSY: f32 = 0.5;
/// From here on a person further to the side is out of sight, and there at last.
const ASIDE: [f32; 2] = [78., 112.];
/// Eyes of a grown person over the floor, for models without a head point.
const EYES: f32 = 150.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Eyes {
    pub look: Look,
    pub pace: f32,
    /// Milliseconds with this look, and how much of it the target was far to the side.
    pub ms: u32,
}

impl Eyes {
    pub(super) fn new(look: Look, pace: f32) -> Self {
        Self { look, pace, ms: 0 }
    }
}

pub(super) fn head(r: &Running, key: usize) -> Pos {
    r.helmet(key)
        .or_else(|| r.bare_face(key))
        .unwrap_or_else(|| {
            let p = r.world.things[key].position;
            [p[0], p[1], p[2] + EYES]
        })
}

/// How well somebody `aside` degrees away can still be looked at, 0 to 1.
fn sight(aside: f32) -> f32 {
    let x = ((ASIDE[1] - aside.abs()) / (ASIDE[1] - ASIDE[0])).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// The direction of a look at nobody, in degrees to the left and up.
fn nowhere(look: Look, side: f32, ms: u32) -> [f32; 2] {
    let t = ms as f32 / 1000.;
    match look {
        Look::Up => [7. * side, 17.],
        Look::Down => [5. * side, -18.],
        Look::Away => [24. * side, 3. - t.min(1.) * 5.],
        // Slowly from one side to the other.
        Look::Around => [38. * side * (t * 1.9 + 0.6).sin(), 5.],
        Look::Person(_) => [0.; 2],
    }
}

/// Nobody holds the head quite still.
fn drift(key: usize, now: u32) -> [f32; 2] {
    let t = now as f32 / 1000.;
    let k = key as f32 * 1.7;
    [
        1.6 * (t * 0.83 + k).sin() + 0.9 * (t * 1.91 + k * 2.3).sin(),
        1.1 * (t * 0.67 + k * 1.3).sin(),
    ]
}

/// Turns every head of the scene. `own` says which clip a person plays for the talk.
pub(super) fn aim(
    r: &mut Running,
    eyes: &HashMap<usize, Eyes>,
    room: Room,
    now: u32,
    own: impl Fn(usize, &[u8]) -> bool,
) {
    for (&key, e) in eyes {
        if key >= r.world.things.len() || r.gone[key] {
            continue;
        }
        let side = if key % 2 == 0 { 1. } else { -1. };
        let (mut goal, mut weight) = match e.look {
            Look::Person(p) if p as usize != key && !r.gone[p as usize] => {
                let (a, b) = (head(r, key), head(r, p as usize));
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let axes = r.world.things[key].rotation;
                let along = |i: usize| (0..3).map(|k| f64::from(d[k] * axes[i][k])).sum::<f64>();
                let front = if r.built_backwards(key) { -1. } else { 1. };
                let to = gaze::direction([front * along(0), front * along(1), along(2)]);
                (to, HEAD * sight(to[0]))
            }
            Look::Person(_) => ([0.; 2], 0.),
            look => (nowhere(look, side, e.ms), HEAD),
        };
        for (g, d) in goal.iter_mut().zip(drift(key, now)) {
            *g += d;
        }
        match own_pose(room, key) {
            // Luther cannot lift his head.
            Some(_) if (room, key) == (Place(45), 116) => weight = 0.,
            Some(_) => weight = weight.min(STILL),
            None => (),
        }
        let busy = r.anims[key].as_ref().is_some_and(|a| {
            a.player
                .layer(LayerId::Action)
                .is_some_and(|l| !own(key, &l.clip.name))
        });
        if busy {
            weight = weight.min(BUSY);
        }
        let gaze = &mut r.gazes.entry(key).or_default().gaze;
        gaze.goal = goal;
        gaze.weight = weight;
        gaze.pace = e.pace;
    }
    relax(r, |key| eyes.contains_key(&key));
}

/// Gives the heads back to their clips, except of those who are `looking`.
pub(super) fn relax(r: &mut Running, looking: impl Fn(usize) -> bool) {
    let mut done = vec![];
    for (&key, look) in r.gazes.iter_mut() {
        if looking(key) {
            continue;
        }
        look.gaze.weight = 0.;
        if look.gaze.at_rest() {
            done.push(key);
        }
    }
    for key in done {
        r.gazes.remove(&key);
        if let Some(a) = r.anims.get_mut(key).and_then(Option::as_mut) {
            a.player.unbend();
        }
    }
}

/// The picture is black. Everybody looks ahead again at once.
pub(super) fn forget(r: &mut Running) {
    for (key, _) in std::mem::take(&mut r.gazes) {
        if let Some(a) = r.anims.get_mut(key).and_then(Option::as_mut) {
            a.player.unbend();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_looks_through_the_back_of_the_own_head() {
        assert_eq!(sight(0.), 1.);
        assert_eq!(sight(-60.), 1.);
        assert!(sight(95.) > 0.2 && sight(95.) < 0.8);
        assert_eq!(sight(180.), 0.);
        assert_eq!(sight(-120.), 0.);
    }

    #[test]
    fn a_look_at_nobody_goes_where_the_word_points() {
        assert!(nowhere(Look::Up, 1., 0)[1] > 10.);
        assert!(nowhere(Look::Down, 1., 0)[1] < -10.);
        assert!(nowhere(Look::Away, -1., 0)[0] < -15.);
        // The eyes wander over the room.
        let all = (0..40).map(|i| nowhere(Look::Around, 1., i * 100)[0]);
        let (low, high) = all.fold((0f32, 0f32), |(a, b), x| (a.min(x), b.max(x)));
        assert!(low < -25. && high > 25.);
    }
}
