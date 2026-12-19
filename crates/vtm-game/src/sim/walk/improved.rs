//! Opt-in character movement. Keep the final order intact while steering, so
//! held clicks and approach actions see the same destination throughout.
mod avoid;
use super::*;
use crate::sim::collide::overlap;

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Steering {
    side: f64,
    next_request: u64,
    next_bypass: u64,
    progress: Option<(f64, u64)>,
    replanned: bool,
}

impl MoveSim {
    pub fn improved_movement(&self) -> bool {
        self.improved
    }

    /// Switch on the next world update, including walks already in progress.
    /// Never leave a temporary classic detour as the character's destination.
    pub fn set_improved_movement(&mut self, enabled: bool) {
        if enabled == self.improved {
            return;
        }
        self.improved = enabled;
        for id in 0..self.state.len() {
            let state = &mut self.state[id];
            state.steering = Steering::default();
            state.pause300_taken = false;
            let Some(w) = &state.walk else { continue };
            if w.flying || !self.things[id].ttype.is_actor_like() {
                continue;
            }
            let (goal, poly) = w
                .detour
                .map_or((w.dest(), w.given_goal), |d| (d.dest, d.goal));
            let speed = w.speed;
            let (plan, _, _) = self.plan(id, goal, speed, poly, false);
            if let Ok(Some(walk)) = plan {
                self.begin(id, walk, LegBy::Order);
                self.events.push(MoveEvent::Idle { thing: id });
            } else {
                // A position on a portal can temporarily lack a route. Finish the existing
                // path instead of cancelling a script's outstanding arrival event.
                self.state[id].walk.as_mut().unwrap().pause_until = None;
            }
        }
    }

    /// A step may separate bodies already touching at spawn. Never enter a
    /// new overlap, including one beside the walker or at an offset box pivot.
    fn contact(&self, id: ThingId, at: Vec3, allow_escape: bool) -> Option<ThingId> {
        let w = &self.things[id];
        let current = Body::of(w, w.pos);
        nearest_overlap(
            &self.nav,
            &self.things,
            &self.lists,
            w.sector,
            &Body::of(w, at),
            |o, t| {
                o != id
                    && t.ttype.blocks_walkers()
                    && !t.disable_collide
                    && !t.no_block
                    && !(t.dead && t.ttype.is_actor_like())
                    && !(allow_escape
                        && dot(sub(at, w.pos), sub(w.pos, t.pos)) >= 0.0
                        && overlap(&current, &Body::of(t, t.pos)).is_some())
            },
        )
        .map(|(o, _)| o)
    }

    pub(super) fn obstacle(&self, id: ThingId, at: Vec3) -> bool {
        self.contact(id, at, false).is_some()
    }

    /// Formation and yield orders reserve their endpoints as soon as issued.
    /// Read live walks so that cancellations and new orders free the spot at once.
    pub fn party_spot_taken(&self, id: ThingId, p: Vec3, party: &[ThingId]) -> bool {
        if !self.improved {
            return false;
        }
        let body = Body::of(&self.things[id], p);
        self.obstacle(id, p)
            || party.iter().any(|&other| {
                other != id
                    && self.walk(other).is_some_and(|w| {
                        let t = &self.things[other];
                        !t.dead
                            && !t.disable_collide
                            && !t.no_block
                            && overlap(&body, &Body::of(t, w.dest())).is_some()
                    })
            })
    }

    /// Ground clicks can settle near an occupied point. Scripted walks, AI
    /// orders and attack approaches retain their exact goal and arrival rules.
    pub(super) fn free_click(&self, id: ThingId, dest: Vec3, speed: f64) -> Result<Vec3, Refusal> {
        let t = &self.things[id];
        let goal = self
            .nav
            .destination_polygon(t.standing, t.sector, dest)
            .map_err(Refusal::NoPolygon)?;
        let radius = t.path_radius();
        let pushed = self.nav.push_into_region(goal, dest, radius);
        if !self.occupied_in(id, dest, Some(goal.sector)) && !self.obstacle(id, pushed) {
            return Ok(dest);
        }
        let mut toward = sub(t.pos, dest);
        toward[2] = 0.;
        let direction = if len(toward) < ARRIVE {
            [1., 0., 0.]
        } else {
            norm(toward)
        };
        // Search inside-out, favouring the near side on ties. Check the point
        // after the normal border correction, which can move it back into a body.
        let step = (radius / 4.).clamp(4., 12.);
        let mut checked = 0;
        for ring in 1..=16 {
            for j in 0..24 {
                let angle = if j % 2 == 0 { j / 2 } else { -(j + 1) / 2 };
                let offset = scale(rotate_z(direction, angle as f64 * 15.), ring as f64 * step);
                let mut p = add(dest, offset);
                let Some(floor) = self.nav.ray_floor(p, Some(goal.sector), t.ray_shape()) else {
                    continue;
                };
                let Some(z) = self.nav.polygon(floor).and_then(|f| f.plane_z(p[0], p[1])) else {
                    continue;
                };
                if (z - dest[2]).abs() > step {
                    continue;
                }
                p[2] = z;
                let candidate = self.nav.push_into_region(floor, p, radius);
                if dist(dest, candidate) > ring as f64 * step + 0.1
                    || self.occupied_in(id, p, Some(floor.sector))
                    || self.obstacle(id, candidate)
                {
                    continue;
                }
                if let (Ok(Some(_)), _, _) = self.plan(id, candidate, speed, None, false) {
                    return Ok(p);
                }
                checked += 1;
                if checked >= 8 {
                    return Err(Refusal::Occupied);
                }
            }
        }
        Err(Refusal::Occupied)
    }

    /// Lateral probes may cross a neighbouring passage, but never a wall,
    /// disconnected floor or a link this walker cannot use.
    fn steering_floor(&self, id: ThingId, p: Vec3) -> bool {
        let t = &self.things[id];
        t.standing
            .is_some_and(|floor| self.adjacent_floor(id, floor, t.pos, p).is_some())
    }

    fn adjacent_floor(&self, id: ThingId, old: PolyRef, from: Vec3, p: Vec3) -> Option<PolyRef> {
        let t = &self.things[id];
        let floor = if self.nav.polygon(old)?.contains(p) {
            old
        } else {
            self.nav.ray_floor(p, Some(old.sector), t.ray_shape())?
        };
        let z = self.nav.polygon(floor)?.plane_z(p[0], p[1])?;
        if (p[2] - z).abs() > 0.1 {
            return None;
        }
        if floor == old {
            return Some(old);
        }
        let region = self.nav.region_of(Some(old))?;
        let next = self.nav.region_of(Some(floor))?;
        (next == region
            || self
                .nav
                .regions
                .get(region as usize)?
                .links
                .iter()
                .any(|link| {
                    link.target == next
                        && path::improved::can_cross(
                            link,
                            from,
                            p,
                            t.ttype == ThingType::Actor,
                            t.path_radius(),
                        )
                }))
        .then_some(floor)
    }

    /// Rank headings by progress and clear space ahead. Prefer the same side
    /// until clear, with a right-hand tie break for two approaching walkers.
    fn steer(&self, id: ThingId, dir: Vec3, step: f64) -> Option<(Vec3, f64)> {
        let t = &self.things[id];
        let forward = norm([dir[0], dir[1], 0.0]);
        if forward == [0.0; 3] {
            return None;
        }
        let side = self.state[id].steering.side;
        let mut best = None;
        let mut score = f64::NEG_INFINITY;
        for angle in [20., 40., 60., 75., 90., 105.] {
            for sign in [-1., 1.] {
                let v = rotate_z(forward, angle * sign);
                let p = add(t.pos, scale(v, step));
                if !self.steering_floor(id, p) || self.contact(id, p, true).is_some() {
                    continue;
                }
                let mut rank = dot(v, forward) + if side == sign { 0.65 } else { 0.0 };
                for k in [0.5, 1.0] {
                    let ahead = add(p, scale(v, k * t.path_radius()));
                    if !self.steering_floor(id, ahead) || self.contact(id, ahead, true).is_some() {
                        break;
                    }
                    rank += 0.55;
                }
                if rank > score {
                    best = Some((v, sign));
                    score = rank;
                }
            }
        }
        best
    }

    /// Retry the route once on a persistent obstruction. Bound the time spent
    /// shuffling around an unreachable point, without reporting a false arrival.
    fn stalled(&mut self, id: ThingId) -> bool {
        let state = &mut self.state[id];
        let w = state.walk.as_ref().unwrap();
        let steering = &mut state.steering;
        let now = self.now_ms;
        let (best, since) = *steering.progress.get_or_insert((w.remaining, now));
        if w.remaining + 1.0 < best {
            steering.progress = Some((w.remaining, now));
            steering.replanned = false;
            return false;
        }
        if now.saturating_sub(since) < 550 {
            return false;
        }
        if !steering.replanned {
            let (goal, speed, poly) = (w.dest(), w.speed, w.given_goal);
            let (plan, _, _) = self.plan(id, goal, speed, poly, false);
            if let Ok(Some(walk)) = plan {
                self.begin(id, walk, LegBy::Order);
                self.state[id].steering = Steering {
                    replanned: true,
                    ..Steering::default()
                };
                return true;
            }
        }
        self.finish_walk(id, false, StopBy::Other);
        true
    }

    pub(super) fn step_improved(&mut self, id: ThingId, dt: f64) {
        let initial_yaw = self.things[id].yaw;
        self.advance(id, dt);
        // Keep visual facing continuous across corners and short avoidance legs.
        let yaw = self.things[id].yaw;
        let turn = (yaw - initial_yaw + 180.).rem_euclid(360.) - 180.;
        let limit = 540. * dt;
        self.things[id].yaw = (initial_yaw + turn.clamp(-limit, limit)).rem_euclid(360.);
    }

    fn advance(&mut self, id: ThingId, dt: f64) {
        let mut budget = self.anticipate(id, dt);
        if budget <= 0.0 {
            return;
        }
        let stride = (self.things[id].path_radius() * 0.5).clamp(2.0, 10.0);
        // Keep contact probes close together even after a slow frame. A cap
        // protects against malformed speeds and zero-length waypoint chains.
        for _ in 0..512 {
            let Some(w) = self.walk(id) else { break };
            if w.remaining < ARRIVE {
                self.complete_leg(id);
                self.state[id].steering.progress = None;
                self.state[id].steering.replanned = false;
                continue;
            }
            if budget <= 0.0 {
                break;
            }
            let step = budget.min(stride).min(w.remaining);
            let dir = w.dir;
            let remaining = w.remaining - step;
            let from = self.things[id].pos;
            let target = add(from, scale(dir, step));
            let obstacle = self.contact(id, target, true);
            if (obstacle.is_some() || self.state[id].steering.progress.is_some())
                && self.stalled(id)
            {
                return;
            }
            if let Some(blocker) = obstacle {
                self.request_space(id, blocker);
                // An actor may have moved onto a corner after the order was issued.
                // Rebuild this route before steering toward an occupied waypoint.
                let w = self.walk(id).unwrap();
                if !w.last_leg()
                    && !self.state[id].steering.replanned
                    && self.obstacle(id, w.end())
                    && let (Ok(Some(new)), _, _) =
                        self.plan(id, w.dest(), w.speed, w.given_goal, false)
                {
                    self.begin(id, new, LegBy::Order);
                    self.state[id].steering.replanned = true;
                    continue;
                }
                let Some((v, side)) = self.steer(id, dir, step) else {
                    // Replan immediately if boxed in, then allow time for a companion
                    // to yield without restarting the idle animation every few frames.
                    if !self.state[id].steering.replanned
                        && let (Ok(Some(new)), _, _) =
                            self.plan(id, w.dest(), w.speed, w.given_goal, false)
                    {
                        self.begin(id, new, LegBy::Order);
                        self.state[id].steering.replanned = true;
                        continue;
                    }
                    return;
                };
                self.state[id].steering.side = side;
                self.move_walker(id, add(from, scale(v, step)));
                self.reaim(id, false);
                self.things[id].yaw = yaw_of(v);
            } else {
                self.move_walker(id, target);
                self.state[id].walk.as_mut().unwrap().remaining = remaining;
                if dir[2].abs() < 0.8 {
                    self.things[id].yaw = yaw_of(dir);
                }
            }
            budget -= step;
        }
    }
}
