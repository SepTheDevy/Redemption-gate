//! Pedestrians: walkers between interest points, flyers, the interest-point run of a group.

use vtm_formats::world::nsd::InterestPoint;
use vtm_platform::draws::fam;

use super::consts::MIND_FAST_PED;
use super::perception::dist;
use super::system::{Ai, draw};
use super::world::{AiFlag, AiWorld, Id, Pace};

/// The interest points of a pedestrian of group `group`: the run of consecutive records of the world's table
/// that starts at the first record of the group; later records of the group after a record of another group are not
/// used. Empty for a group without records (and for −1 when no record has it).
pub fn interest_run(table: &[InterestPoint], group: i32) -> &[InterestPoint] {
    let Some(start) = table.iter().position(|p| p.group == group) else {
        return &[];
    };
    let len = table[start..]
        .iter()
        .take_while(|p| p.group == group)
        .count();
    &table[start..start + len]
}

/// The index ⌊u × n⌋ of a random point, at most n − 1.
fn pick(u: f64, n: usize) -> usize {
    ((u * n as f64) as usize).min(n.saturating_sub(1))
}

impl Ai {
    /// Idle for a pedestrian step: not walking, no action, alive, not restrained.
    fn ped_idle<W: AiWorld + ?Sized>(w: &W, a: Id) -> bool {
        !w.walking(a) && !w.busy(a) && !w.flag(a, AiFlag::Dead) && !w.flag(a, AiFlag::Restrained)
    }

    /// The next-time draw of a pedestrian step: the next step `base` + u′ × `span` ms later.
    fn ped_next<W: AiWorld + ?Sized>(&self, w: &W, a: Id, now: u64, span: f64) {
        // The flyer's step is the one with the 15,000 ms span.
        let family = if span == 15_000.0 {
            fam::AI_FLYER_STEP
        } else {
            fam::AI_WALKER_STEP
        };
        let wait = 1_000.0 + draw(w, family) * span;
        self.next_in(a, now, wait as u64);
    }

    /// A walker's step and its draws: with `AIMAIN_FLAG_STOPPEDS` it cancels its action, stops and
    /// waits 1,000 ms (no draw). Idle with interest points: the index draw picks the point; when `wanderRadius` ≠ 0
    /// and the point is farther (3-D) than it from the position at which the actor was brought alive, the step waits
    /// 500 ms (no other draw); otherwise the walk order and then the next-time draw (1,000 + u′ × 5,000 ms, 1,000 +
    /// u′ × 1,000 with mind flag 0x1000), whether or not the walk starts. Any other step: only the next-time draw.
    pub(super) fn ped_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if w.main_flags() & self.main.stop_peds != 0 {
            w.cancel_action(a);
            w.stop(a);
            self.next_in(a, now, 1_000);
            return;
        }
        let Some((points, radius, fast, home)) = self.get(a, |b| {
            (
                b.interest.clone(),
                b.config.wander_radius,
                b.config.mind_flags & MIND_FAST_PED != 0,
                b.birth_pos,
            )
        }) else {
            return;
        };
        let span = if fast { 1_000.0 } else { 5_000.0 };
        if points.is_empty() || !Self::ped_idle(w, a) {
            self.ped_next(w, a, now, span);
            return;
        }
        let p = points[pick(draw(w, fam::AI_WALKER_STEP), points.len())];
        if radius != 0.0 && dist(home, p) > radius {
            self.next_in(a, now, 500);
            return;
        }
        // `movement` §3.1 rev 11: the interest point's position with its polygon (the §6.1 rule for the
        // point in its own sector); a point without one refuses the order.
        if let Some(f) = w.point_floor(p) {
            w.walk_on(a, p, f, if fast { Pace::Run } else { Pace::Walk }, true);
        }
        self.ped_next(w, a, now, span);
    }

    /// A flyer's step and its draws: with `AIMAIN_FLAG_STOPFLYPEDS` as a walker (no draw). An idle
    /// flyer in a world that has interest points makes the index draw (also with an empty run: no empty-run test, it
    /// flies to the first record of the world's table); a straight flight when the line between the points 50 above
    /// both is free, then the next-time draw (1,000 + u′ × 15,000 ms); else a wait of 500 ms (no other draw). Any other
    /// step (not idle, or a world without interest points): only the next-time draw.
    pub(super) fn fly_step<W: AiWorld + ?Sized>(&self, w: &W, a: Id) {
        let now = w.now_ms();
        if w.main_flags() & self.main.stop_fly_peds != 0 {
            w.cancel_action(a);
            w.stop(a);
            self.next_in(a, now, 1_000);
            return;
        }
        let Some((points, fallback)) = self.get(a, |b| (b.interest.clone(), b.fly_fallback)) else {
            return;
        };
        let world_has_points = !points.is_empty() || fallback.is_some();
        if !Self::ped_idle(w, a) || !world_has_points {
            self.ped_next(w, a, now, 15_000.0);
            return;
        }
        let u = draw(w, fam::AI_FLYER_STEP);
        let target = if points.is_empty() {
            fallback
        } else {
            Some(points[pick(u, points.len())])
        };
        let Some(t) = target else {
            self.ped_next(w, a, now, 15_000.0);
            return;
        };
        let p = w.position(a);
        let from = [p[0], p[1], p[2] + 50.0];
        let to = [t[0], t[1], t[2] + 50.0];
        let free = {
            let k = 0.975;
            let a_end = [
                from[0] + (to[0] - from[0]) * k,
                from[1] + (to[1] - from[1]) * k,
                from[2] + (to[2] - from[2]) * k,
            ];
            let b_end = [
                to[0] + (from[0] - to[0]) * k,
                to[1] + (from[1] - to[1]) * k,
                to[2] + (from[2] - to[2]) * k,
            ];
            w.line_free(from, a_end) && w.line_free(to, b_end)
        };
        if !free {
            self.next_in(a, now, 500);
            return;
        }
        w.fly_to(a, t);
        self.ped_next(w, a, now, 15_000.0);
    }
}
