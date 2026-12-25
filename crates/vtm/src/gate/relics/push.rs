//! Driving a body back. A kick with Giant's Blood and a shotgun from close up
//! both do it.
use super::*;

/// How finely the floor behind a body is felt out.
const FEEL: f32 = 0.25 * METRE;

/// What cuts the way of a driven body short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Stop {
    /// A wall, a pillar, a closed door, a drop or the end of the floor.
    Ground,
    Body(usize),
}

/// The way of a body that is driven back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Flight {
    /// How far it goes, in units. Nothing if it has no room at all.
    pub far: f32,
    pub cell: usize,
    pub at: Pos,
    /// What stopped it before the full way.
    pub stop: Option<Stop>,
}

impl Gate {
    /// Drives `who` straight away from `from`, at most this many metres, and
    /// says how many it went. A wall, a closed door, a drop or another body
    /// stops it, and nobody budges in a hold, on either side of it. To be
    /// driven is no walking: it costs neither movement nor dice.
    pub(super) fn shove(&mut self, h: &Handle, from: Pos, who: usize, metres: f32) -> f32 {
        let Some((far, cell, at)) = self.landing(h, from, who, metres) else {
            return 0.;
        };
        let u = &mut self.units[who];
        (u.cell, u.at) = (cell, at);
        let key = u.key;
        h.run(|r, _| world::place(r, key, at));
        self.sample_cover(h);
        far / METRE
    }
    /// Where a body comes to rest that is driven back, and how far off that is.
    /// `None` if it does not budge. For the forecast too.
    pub(super) fn landing(
        &self,
        h: &Handle,
        from: Pos,
        who: usize,
        metres: f32,
    ) -> Option<(f32, usize, Pos)> {
        self.flight(h, from, None, who, metres)
            .filter(|f| f.far > 0.)
            .map(|f| (f.far, f.cell, f.at))
    }
    /// The same way with its end: how far, where to and what stops it. `None`
    /// only for a body that cannot be driven at all. `by` is for a forecast: he
    /// has yet to walk to `from`, so where he stands now he is not in the way.
    pub(super) fn flight(
        &self,
        h: &Handle,
        from: Pos,
        by: Option<usize>,
        who: usize,
        metres: f32,
    ) -> Option<Flight> {
        let origin = self.units[who].at;
        let (x, y) = (origin[0] - from[0], origin[1] - from[1]);
        let len = x.hypot(y);
        if len < 1. || self.gripped(who) {
            return None;
        }
        let tree = self.map.tree(origin);
        let steps = (metres * METRE / FEEL).ceil() as usize;
        let mut way = Flight {
            far: 0.,
            cell: self.units[who].cell,
            at: origin,
            stop: None,
        };
        for n in 1..=steps {
            let feet = way.at;
            let far = (n as f32 * FEEL).min(metres * METRE);
            let goal = [
                origin[0] + x / len * far,
                origin[1] + y / len * far,
                feet[2],
            ];
            let (cell, at) = self.map.locate(goal);
            // Off the floor, or a step no body is driven up or down.
            let off = (at[0] - goal[0]).hypot(at[1] - goal[1]) > 1.;
            let step = (at[2] - feet[2]).abs() > FEEL;
            let there = self
                .map
                .route(&tree, origin, at)
                .is_some_and(|way| nav::length(origin, &way) <= far * 1.15 + 1.);
            let taken = self.units.iter().enumerate().position(|(i, u)| {
                i != who
                    && Some(i) != by
                    && u.alive()
                    && distance(u.at, at) < footing::BODY.min(distance(u.at, feet))
            });
            way.stop = if off || step || !there || !self.map.sight(h, feet, at) {
                Some(Stop::Ground)
            } else {
                taken.map(Stop::Body)
            };
            if way.stop.is_some() {
                break;
            }
            (way.far, way.cell, way.at) = (far, cell, at);
        }
        Some(way)
    }
    /// A hold keeps this body where it is, on either side of it.
    pub(super) fn gripped(&self, who: usize) -> bool {
        self.grips().any(|g| g.foe == who || g.holder == who)
            || who < self.team() && self.rules_of(who).grip.is_some()
    }
}
