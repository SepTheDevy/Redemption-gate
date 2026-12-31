//! The water wheel of the mines: lever, latch, wheel, three buckets and the falling water.
//!
//! The original leaves the crossing shut until the water has sunk, which takes close to a minute.
//! In the Gate it is open with the lever, so the water falls faster here. The wheel still turns
//! for its whole minute and then finishes the step it is in.
use super::*;

const LATCH: usize = 2;
const LEVER: usize = 3;
const WHEEL: usize = 0;
const WATER: usize = 6;
const BUCKETS: [usize; 3] = [7, 5, 4];
/// The lever is down after one second, the latch lifts, and a second later the wheel is free.
const LIFTED: i32 = 1_000;
const FREE: i32 = 2_000;
const STOPS: i32 = 58_000;
/// Units a second. The way down is 56 units.
const FALLS: f64 = 7.;

#[derive(Default)]
pub(super) struct Mill {
    ms: i32,
    /// The corner each bucket is going to.
    corners: [i32; 3],
}

/// Turns a thing about the pivot of its second frame. Negative seconds turn it the other way.
fn pivot(r: &mut Running, k: usize, seconds: f64) {
    let Some(f) = r.sim.things.get(k).and_then(|t| t.track.get(1)).copied() else {
        return;
    };
    let turn = f.angles.map(|a| if seconds < 0. { -a } else { a });
    r.sim.rotate_about(k, 1, f.pos, turn, seconds.abs());
}

impl Gate {
    /// The lever has been pulled before: everything is where the water left it.
    pub(in crate::gate) fn wheel_turned(r: &mut Running) {
        pivot(r, LEVER, 0.01);
        r.sim.move_to_frame(LATCH, 1, 100_000.);
        r.sim.move_to_frame(WATER, 1, 100_000.);
    }

    pub(in crate::gate) fn free_wheel(&mut self, h: &Handle) {
        self.story.originals.mill = Some(Mill::default());
        h.run(|r, _| pivot(r, LEVER, 1.));
    }

    pub(super) fn wheel_tick(&mut self, h: &Handle, step: i32) {
        let Some(mill) = &mut self.story.originals.mill else {
            return;
        };
        let last = mill.ms;
        mill.ms += step;
        let reached = |at| last < at && mill.ms >= at;
        h.run(|r, _| {
            if reached(LIFTED) {
                r.sim.move_to_frame(LATCH, 1, 50.);
            }
            if reached(FREE) {
                pivot(r, WHEEL, -7.);
                r.sim.move_to_frame(WATER, 1, FALLS);
            } else if mill.ms > FREE && !r.sim.is_moving(WHEEL) {
                pivot(r, WHEEL, -8.);
            }
            if mill.ms >= FREE {
                for (k, corner) in BUCKETS.into_iter().zip(&mut mill.corners) {
                    if !r.sim.is_moving(k) {
                        *corner = (*corner + 1) % 4;
                        r.sim.move_to_frame(k, *corner, 40.);
                    }
                }
            }
        });
        if mill.ms >= STOPS {
            self.story.originals.mill = None;
        }
    }
}
