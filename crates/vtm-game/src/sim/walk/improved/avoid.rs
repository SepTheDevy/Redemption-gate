//! Local avoidance for grounded walkers. The global search knows about occupied
//! crossings, but a body can also obstruct the middle of a long straight leg.
use super::*;
use crate::sim::collide::sector_order;

const HORIZON: f64 = 0.55;

struct Conflict {
    other: ThingId,
    time: f64,
    velocity: Vec3,
}

impl MoveSim {
    /// Predict the first collision along the current legs using relative velocity.
    /// Ignore departing walkers and anything beyond a turn, where velocity changes.
    fn conflict(&self, id: ThingId) -> Option<Conflict> {
        let t = &self.things[id];
        let w = self.walk(id)?;
        if t.shape != ShapeKind::Cylinder || w.dir[2].abs() > 0.01 {
            return None;
        }
        let mut first: Option<Conflict> = None;
        let reach = (w.speed + 400.) * HORIZON + t.radius + 96.;
        let horizon = HORIZON.min(w.remaining / w.speed);
        for sector in sector_order(&self.nav, t.sector, t.pos, reach) {
            for other in self.lists.recent_first(sector) {
                let b = &self.things[other];
                if other == id
                    || b.shape != ShapeKind::Cylinder
                    || !b.ttype.blocks_walkers()
                    || b.disable_collide
                    || b.no_block
                    || (b.dead && b.ttype.is_actor_like())
                    || b.pos[2] > t.pos[2] + t.height
                    || t.pos[2] > b.pos[2] + b.height
                {
                    continue;
                }
                let mut gap = sub(b.pos, t.pos);
                gap[2] = 0.;
                let mut limit = horizon;
                let velocity = self
                    .walk(other)
                    .filter(|v| !v.flying && v.pause_until.is_none() && v.speed > 0.)
                    .map_or([0.; 3], |v| {
                        limit = limit.min(v.remaining / v.speed);
                        scale(v.dir, v.speed)
                    });
                // Steps are applied in thing order. Reserve the space the leader
                // occupies *now*, even if it should vacate it later in this frame.
                if dot(velocity, w.dir) > 0.8 * len(velocity) {
                    if dot(gap, w.dir) <= 0. {
                        continue;
                    }
                    if len(gap) < t.radius + b.radius + 12. {
                        return Some(Conflict {
                            other,
                            time: 0.,
                            velocity,
                        });
                    }
                }
                let mut relative = sub(scale(w.dir, w.speed), velocity);
                relative[2] = 0.;
                let closing = dot(relative, gap);
                if closing <= 0. {
                    continue;
                }
                let speed2 = dot(relative, relative);
                let clearance = t.radius + b.radius;
                let discriminant =
                    closing * closing - speed2 * (dot(gap, gap) - clearance * clearance);
                if discriminant <= 0. {
                    continue;
                }
                let time = ((closing - discriminant.sqrt()) / speed2).max(0.);
                if time <= limit && first.as_ref().is_none_or(|f| time < f.time) {
                    first = Some(Conflict {
                        other,
                        time,
                        velocity,
                    });
                }
            }
        }
        first
    }

    /// Look past the next turn for stationary blockers, so the walker can choose
    /// the near side of a body before turning into it. Moving actors are handled
    /// by the relative velocity test on the current leg.
    fn around_corner(&self, id: ThingId) -> Option<ThingId> {
        let w = self.walk(id)?;
        let t = &self.things[id];
        let mut left = w.speed * HORIZON - w.remaining;
        if left <= 0. || w.last_leg() || t.shape != ShapeKind::Cylinder {
            return None;
        }
        let mut from = w.end();
        for &end in w.points.iter().skip(w.leg + 1).take(3) {
            if (end[2] - t.pos[2]).abs() > 0.01 {
                break;
            }
            let length = dist(from, end).min(left);
            let dir = norm(sub(end, from));
            let steps = (length / t.radius.max(8.)).ceil().min(12.) as usize;
            for k in 1..=steps {
                let p = add(from, scale(dir, length * k as f64 / steps as f64));
                if let Some(other) = self.contact(id, p, false)
                    && self.things[other].shape == ShapeKind::Cylinder
                    && self.walk(other).is_none()
                {
                    return Some(other);
                }
            }
            left -= length;
            if left <= 0. {
                break;
            }
            from = end;
        }
        None
    }

    /// Round a sharp corner on clear, level ground with a quadratic Bézier.
    /// Keep both tangent directions and the exact destination. Generated
    /// segments are short enough that they do not get rounded recursively.
    fn round_corner(&mut self, id: ThingId) {
        let t = &self.things[id];
        let w = self.walk(id).unwrap();
        if w.last_leg()
            || w.remaining < 15.
            || w.remaining > t.path_radius().min(32.)
            || w.points.len() + 3 >= path::MAX_WAYPOINTS
        {
            return;
        }
        let corner = w.end();
        let out = sub(w.points[w.leg + 1], corner);
        let turn = dot(w.dir, norm(out));
        if !(-0.75..0.92).contains(&turn) || len(out) < 30. {
            return;
        }
        let end = add(corner, scale(norm(out), w.remaining.min(len(out) * 0.5)));
        let curve: [Vec3; 4] = std::array::from_fn(|i| {
            let f = (i + 1) as f64 / 4.;
            add(
                scale(t.pos, (1. - f) * (1. - f)),
                add(scale(corner, 2. * f * (1. - f)), scale(end, f * f)),
            )
        });
        if self.clear_route(id, &curve) {
            let w = self.state[id].walk.as_mut().unwrap();
            w.points.splice(w.leg..=w.leg, curve);
            self.reaim(id, false);
        }
    }

    /// Check every segment of a proposed bypass, including all floor transitions.
    /// Only shortcut across linked, level ground. Keep stairs on the global path.
    fn clear_route(&self, id: ThingId, points: &[Vec3]) -> bool {
        let t = &self.things[id];
        let Some(mut floor) = t.standing else {
            return false;
        };
        let mut prev = t.pos;
        for &end in points {
            if (end[2] - t.pos[2]).abs() > 0.01 {
                return false;
            }
            let start = prev;
            let steps = (dist(start, end) / 8.).ceil().max(1.) as usize;
            if steps > 64 {
                return false;
            }
            for k in 1..=steps {
                let p = add(start, scale(sub(end, start), k as f64 / steps as f64));
                let Some(next) = self.adjacent_floor(id, floor, prev, p) else {
                    return false;
                };
                if self.obstacle(id, p) {
                    return false;
                }
                floor = next;
                prev = p;
            }
        }
        true
    }

    /// Join the original route beyond the obstruction, keeping the final
    /// destination and every later corner. Compare both sides before committing.
    fn bypass(&mut self, id: ThingId, other: ThingId) -> bool {
        let t = &self.things[id];
        let b = &self.things[other];
        let w = self.walk(id).unwrap();
        let center = [b.pos[0], b.pos[1], t.pos[2]];
        let clearance = t.radius + b.radius;
        let mut best = None;
        let mut shortest = f64::INFINITY;
        let mut remaining = 0.;
        let mut prev = t.pos;
        for (i, &end) in w.points.iter().enumerate().skip(w.leg).take(6) {
            if (end[2] - t.pos[2]).abs() > 0.01 {
                break;
            }
            remaining += dist(prev, end);
            prev = end;
            let towards = sub(end, t.pos);
            if dot(sub(center, t.pos), towards) <= 0. {
                continue;
            }
            // Limit the span checked, even on a very long straight leg.
            let join = add(t.pos, scale(norm(towards), len(towards).min(450.)));
            for side in [-1., 1.] {
                let Some(mut points) = tangent_arc(t.pos, join, center, clearance, side) else {
                    continue;
                };
                points.push(join);
                let mut start = t.pos;
                let mut extra = dist(join, end) - remaining;
                for &p in &points {
                    extra += dist(start, p);
                    start = p;
                }
                if extra < shortest && self.clear_route(id, &points) {
                    if join == end || dist(join, end) < ARRIVE {
                        points.pop();
                    }
                    shortest = extra;
                    best = Some((i, points));
                }
            }
            if remaining > 450. {
                break;
            }
        }
        let Some((i, points)) = best else {
            return false;
        };
        let w = self.state[id].walk.as_mut().unwrap();
        if w.points.len() - i + points.len() >= path::MAX_WAYPOINTS {
            return false;
        }
        w.points.splice(..i, points);
        w.leg = 0;
        self.begin_leg(id, LegBy::Order);
        true
    }

    pub(super) fn request_space(&mut self, id: ThingId, other: ThingId) {
        let steering = &mut self.state[id].steering;
        if self.things[other].ttype.is_actor_like() && self.now_ms >= steering.next_request {
            self.events.push(MoveEvent::Blocked {
                thing: id,
                blocker: other,
            });
            steering.next_request = self.now_ms + 800;
        }
    }

    /// Returns this frame's distance budget. Followers match the speed of the
    /// walker ahead through narrow openings. Oncoming walkers pass on the right.
    pub(super) fn anticipate(&mut self, id: ThingId, dt: f64) -> f64 {
        let w = self.walk(id).unwrap();
        let mut budget = w.speed * dt;
        let dir = w.dir;
        let Some(c) = self.conflict(id) else {
            if self.now_ms >= self.state[id].steering.next_bypass
                && let Some(other) = self.around_corner(id)
            {
                self.request_space(id, other);
                self.state[id].steering.next_bypass = self.now_ms + 150;
                if self.bypass(id, other) {
                    return budget;
                }
            }
            self.round_corner(id);
            return budget;
        };
        self.request_space(id, c.other);
        let t = &self.things[id];
        let b = &self.things[c.other];
        let gap = dist(t.pos, b.pos) - t.radius - b.radius;
        let forward = dot(c.velocity, dir);
        if forward > 0.8 * len(c.velocity) && dot(dir, sub(b.pos, t.pos)) > 0. {
            return budget
                .min((gap - 0.1).max(0.))
                .min(forward * dt + (gap - 6.).max(0.) * 0.25);
        }
        if c.velocity == [0.; 3] {
            if self.now_ms >= self.state[id].steering.next_bypass {
                self.state[id].steering.next_bypass = self.now_ms + 150;
                self.bypass(id, c.other);
            }
        } else if forward < -0.5 * len(c.velocity) || id > c.other {
            // Reserve enough lateral separation by the time the two pass.
            let side = if dot(rotate_z(dir, 90.), sub(b.pos, t.pos)) < -1. {
                1.
            } else {
                -1.
            };
            let angle = ((t.radius + b.radius + 6.) / dist(t.pos, b.pos))
                .clamp(0., 1.)
                .asin()
                .to_degrees();
            let v = rotate_z(dir, side * angle.clamp(12., 65.));
            let step = budget.min(10.);
            let p = add(t.pos, scale(v, step));
            if self.steering_floor(id, p) && !self.obstacle(id, p) {
                self.move_walker(id, p);
                self.reaim(id, false);
                self.things[id].yaw = yaw_of(v);
                budget -= step;
            } else if id > c.other && c.time < 0.2 {
                budget = 0.;
            }
        }
        budget
    }
}

/// Tangents joined by a short circumscribed arc. Using tangent intersections
/// keeps even the chords between samples outside the combined collision radii.
fn tangent_arc(start: Vec3, end: Vec3, center: Vec3, radius: f64, side: f64) -> Option<Vec<Vec3>> {
    let a = sub(start, center);
    let b = sub(end, center);
    let r = (radius + 3.).min(len(a) - 0.02).min(len(b) - 0.02);
    if r <= radius || radius <= 0. {
        return None;
    }
    let entry = a[1].atan2(a[0]) + side * (r / len(a)).acos();
    let exit = b[1].atan2(b[0]) - side * (r / len(b)).acos();
    let sweep = ((exit - entry) * side).rem_euclid(std::f64::consts::TAU);
    if sweep > std::f64::consts::PI {
        return None;
    }
    let n = (sweep / 0.32).ceil().max(1.) as usize;
    let delta = side * sweep / n as f64;
    let distance = r / (0.5 * delta).cos();
    Some(
        (0..n)
            .map(|i| {
                let (s, c) = (entry + (i as f64 + 0.5) * delta).sin_cos();
                add(center, [distance * c, distance * s, 0.])
            })
            .collect(),
    )
}
