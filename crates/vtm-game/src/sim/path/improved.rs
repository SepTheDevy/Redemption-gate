//! Optional A* over directed passages. Entering a room through two different doors
//! gives two independent costs. Each passage has a fixed representative point so the
//! distance to the destination is a consistent lower bound, even with congestion.
use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy)]
struct Passage {
    a: Vec3,
    b: Vec3,
    point: Vec3,
}

impl Passage {
    fn new(link: &Link, start: Vec3, dir: Vec3, radius: f64) -> Option<Self> {
        let inset = |flag| {
            if link.flags & flag != 0 {
                radius.max(0.5)
            } else {
                0.5
            }
        };
        let lo = inset(LINK_ENTER_OFFSET);
        let hi = link.length - inset(LINK_LEAVE_OFFSET);
        if hi < lo {
            return None;
        }
        let at = |s| add(link.start, scale(link.dir, s));
        let offset = crossing_param(link, start, dir, radius).clamp(lo, hi);
        Some(Self {
            a: at(lo),
            b: at(hi),
            point: at(offset),
        })
    }

    fn choose(
        self,
        start: Vec3,
        goal: Vec3,
        radius: f64,
        occupied: &mut impl FnMut(Vec3) -> bool,
    ) -> (Self, f64) {
        let mut p = self;
        // Try both sides of an occupied crossing. Pin the best free
        // alternative so smoothing cannot cut back through the obstacle.
        let mut penalty = 0.0;
        if occupied(p.point) {
            let edge = sub(p.b, p.a);
            let samples = (len(edge) / radius.max(8.0)).ceil().clamp(2.0, 12.0) as usize;
            let score = |q| dist(start, q) + dist(q, goal);
            let free = (0..=samples)
                .map(|i| add(p.a, scale(edge, i as f64 / samples as f64)))
                .filter(|&q| !occupied(q))
                .min_by(|&a, &b| score(a).total_cmp(&score(b)));
            if let Some(q) = free {
                p = Passage {
                    point: q,
                    a: q,
                    b: q,
                };
            } else {
                penalty = 4.0 * radius.max(16.0);
            }
        }
        (p, penalty)
    }

    /// Fraction along a flat shortcut where it crosses the usable part of this passage.
    /// Keep the original 3D steps on slopes, stairs and ambiguous parallel edges.
    fn crossing(self, start: Vec3, end: Vec3) -> Option<f64> {
        if [self.a, self.b, end]
            .iter()
            .any(|p| (p[2] - start[2]).abs() > 0.01)
        {
            return None;
        }
        let v = sub(end, start);
        let edge = sub(self.b, self.a);
        let w = sub(self.a, start);
        let denom = cross(v, edge)[2];
        if denom.abs() < 1e-8 {
            return None;
        }
        let along = cross(w, edge)[2] / denom;
        let across = cross(w, v)[2] / denom;
        ((0.0..=1.0).contains(&along) && (0.0..=1.0).contains(&across)).then_some(along)
    }
}

pub fn can_cross(link: &Link, start: Vec3, end: Vec3, actor: bool, radius: f64) -> bool {
    if actor && link.flags & LINK_NO_ACTORS != 0 {
        return false;
    }
    Passage::new(link, start, norm(sub(end, start)), radius)
        .and_then(|p| p.crossing(start, end))
        .is_some()
}

/// Greedily skip corners only when the straight segment crosses every intervening
/// passage in order. The regions between successive crossings are convex.
fn smooth(mut start: Vec3, goal: Vec3, route: &[Passage]) -> Vec<Vec3> {
    let mut out = Vec::new();
    let mut first = 0;
    while first < route.len() {
        let mut next = first;
        for i in (first + 1..=route.len()).rev() {
            let end = route.get(i).map_or(goal, |p| p.point);
            let mut last = 0.0;
            if route[first..i].iter().all(|p| {
                let Some(t) = p.crossing(start, end) else {
                    return false;
                };
                let ordered = t >= last;
                last = t;
                ordered
            }) {
                next = i;
                break;
            }
        }
        if next == route.len() {
            break;
        }
        start = route[next].point;
        out.push(start);
        first = next + 1;
    }
    out
}

type PassageCache = HashMap<(u32, usize), Option<(Passage, f64, f64)>>;

struct Entry {
    region: u32,
    via: Option<(u32, usize, Passage)>,
    cost: f64,
    parent: Option<usize>,
}

pub fn search(
    nav: &NavLevel,
    start: Vec3,
    start_poly: Option<PolyRef>,
    goal: Vec3,
    goal_poly: PolyRef,
    asker: Asker,
    mut occupied: impl FnMut(Vec3) -> bool,
) -> PathResult {
    let from = nav.region_of(start_poly);
    let to = nav.region_of(Some(goal_poly));
    if from == to {
        return PathResult::SameRegion;
    }
    let (Some(from), Some(to)) = (from, to) else {
        return PathResult::Failed(PathFailure::NoRegion);
    };
    if from as usize >= nav.regions.len() || to as usize >= nav.regions.len() {
        return PathResult::Failed(PathFailure::NoRegion);
    }
    let dir = norm(sub(goal, start));
    let mut entries = vec![Entry {
        region: from,
        via: None,
        cost: 0.0,
        parent: None,
    }];
    let mut open = BinaryHeap::from([Reverse((0u64, 0usize))]);
    let mut passages = PassageCache::new();
    while let Some(Reverse((_, i))) = open.pop() {
        let entry = &entries[i];
        if let Some((r, k, _)) = entry.via
            && passages[&(r, k)].is_some_and(|(_, _, best)| entry.cost > best)
        {
            continue;
        }
        let region = entry.region;
        if region == to {
            let mut route = Vec::new();
            let mut e = entry;
            while let (Some(parent), Some((_, _, passage))) = (e.parent, e.via) {
                if route.len() == MAX_WAYPOINTS {
                    return PathResult::Failed(PathFailure::TooLong);
                }
                route.push(passage);
                e = &entries[parent];
            }
            route.reverse();
            let points = smooth(start, goal, &route);
            return if points.is_empty() {
                PathResult::SameRegion
            } else {
                PathResult::Waypoints(points)
            };
        }
        let pos = entry.via.map_or(start, |(_, _, p)| p.point);
        let cost = entry.cost;
        for (k, link) in nav.regions[region as usize].links.iter().enumerate() {
            if link.target as usize >= nav.regions.len()
                || (asker.is_actor && link.flags & LINK_NO_ACTORS != 0)
            {
                continue;
            }
            // Several entrances to one region share the same outgoing passages.
            // Sample each only once and queue only improvements to its cost.
            let Some((p, penalty, best)) = passages
                .entry((region, k))
                .or_insert_with(|| {
                    let passage = Passage::new(link, start, dir, asker.radius)?;
                    let (p, penalty) = passage.choose(start, goal, asker.radius, &mut occupied);
                    Some((p, penalty, f64::INFINITY))
                })
                .as_mut()
            else {
                continue;
            };
            let (p, penalty) = (*p, *penalty);
            let g = cost + dist(pos, p.point) + penalty;
            let priority = g + dist(p.point, goal);
            // Nonnegative finite floats sort in bit order. Insertion order breaks ties.
            if priority.is_finite() && g < *best {
                *best = g;
                open.push(Reverse((priority.to_bits(), entries.len())));
                entries.push(Entry {
                    region: link.target,
                    via: Some((region, k, p)),
                    cost: g,
                    parent: Some(i),
                });
            }
        }
    }
    PathResult::Failed(PathFailure::NoWay)
}
