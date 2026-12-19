//! Destinations and path finding: the best-first search over the regions of the
//! level's path graph, its crossing points, costs and failure rules.

pub(super) mod improved;
pub mod level;

pub use level::{NavLevel, NoPolygon, PolyRef, RayShape};

use level::{LINK_ENTER_OFFSET, LINK_LEAVE_OFFSET, LINK_NO_ACTORS, Link};

use super::walk::stub::{Vec3, add, cross, dist, dot, len, norm, scale, sub};

/// Most waypoints a path may have (movement §6.2: with 256 or more the request fails).
pub const MAX_WAYPOINTS: usize = 256;
/// Costs above this are not used (movement §6.2).
pub const MAX_COST: f64 = 5000.0;

/// The result of a path request (movement §6.2).
#[derive(Clone, Debug, PartialEq)]
pub enum PathResult {
    /// Start and goal polygons are in the same region (or both in none): one straight leg.
    SameRegion,
    /// The crossing points from the start outward, the "blocked node" crossings left out. May be empty (quirk Q12).
    Waypoints(Vec<Vec3>),
    /// The request fails.
    Failed(PathFailure),
}

/// Why a path request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathFailure {
    /// One of the two polygons carries no path node and they differ.
    NoRegion,
    /// The queue ran empty.
    NoWay,
    /// 256 or more waypoints.
    TooLong,
}

/// Who asks: things of type actor do not use links with flag 0x4 (movement §6.2, quirk Q8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asker {
    pub is_actor: bool,
    /// The walker's radius (0 for collision shape 0).
    pub radius: f64,
}

/// Movement §6.2 crossing point parameter `a` of a link for the line from `start` along unit `u`.
pub fn crossing_param(link: &Link, start: Vec3, u: Vec3, radius: f64) -> f64 {
    let e = link.dir;
    if len(cross(u, e)) < 0.001 {
        return 0.0;
    }
    let w = sub(link.start, start);
    let k = dot(u, e);
    let a0 = (k * dot(u, w) - dot(e, w)) / (1.0 - k * k);
    let l = link.length;
    let lo = if link.flags & LINK_ENTER_OFFSET != 0 {
        radius
    } else {
        0.0
    };
    let hi = if link.flags & LINK_LEAVE_OFFSET != 0 {
        l - radius
    } else {
        l
    };
    let a1 = if lo <= hi {
        a0.clamp(lo, hi)
    } else if a0 < 0.0 {
        return 0.5;
    } else {
        a0.min(l)
    };
    if a1 < 0.5 { 0.5 } else { a1.min(l - 0.5) }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    cost: f64,
    priority: f64,
    /// Where the region was entered (the start position for the start region).
    entry: Vec3,
    prev: Option<u32>,
}

/// Movement §6.2: the path from `start` (on polygon `start_poly`) to `goal` (on `goal_poly`).
pub fn search(
    nav: &NavLevel,
    start: Vec3,
    start_poly: Option<PolyRef>,
    goal: Vec3,
    goal_poly: PolyRef,
    asker: Asker,
) -> PathResult {
    let from = nav.region_of(start_poly);
    let to = nav.region_of(Some(goal_poly));
    if from == to {
        return PathResult::SameRegion;
    }
    let (Some(from), Some(to)) = (from, to) else {
        return PathResult::Failed(PathFailure::NoRegion);
    };
    let u = norm(sub(goal, start));
    let mut nodes: Vec<Option<Node>> = vec![None; nav.regions.len()];
    nodes[from as usize] = Some(Node {
        cost: 0.0,
        priority: dist(start, goal) + 10.0,
        entry: start,
        prev: None,
    });
    // The queue: (priority, region), ascending; a new entry goes behind entries of equal priority.
    let mut queue: Vec<(f64, u32)> = vec![(0.0, from)];
    let on_way = |nodes: &[Option<Node>], mut r: u32, t: u32| loop {
        if r == t {
            return true;
        }
        match nodes[r as usize].and_then(|n| n.prev) {
            Some(p) => r = p,
            None => return false,
        }
    };
    while !queue.is_empty() {
        let (_, r) = queue.remove(0);
        if r == to {
            return waypoints(nav, &nodes, from, to);
        }
        let Some(cur) = nodes[r as usize] else {
            continue;
        };
        let Some(region) = nav.regions.get(r as usize) else {
            continue;
        };
        for link in &region.links {
            if asker.is_actor && link.flags & LINK_NO_ACTORS != 0 {
                continue;
            }
            let t = link.target;
            if t as usize >= nodes.len() || on_way(&nodes, r, t) {
                continue;
            }
            let a = crossing_param(link, start, u, asker.radius);
            let crossing = add(link.start, scale(link.dir, a));
            let cost = cur.cost + dist(cur.entry, crossing);
            if cost > MAX_COST {
                continue;
            }
            let priority = cost + dist(crossing, goal) + 10.0;
            let better = nodes[t as usize].is_none_or(|n| priority < n.priority);
            if !better {
                continue;
            }
            nodes[t as usize] = Some(Node {
                cost,
                priority,
                entry: crossing,
                prev: Some(r),
            });
            queue.retain(|&(_, q)| q != t);
            let at = queue.partition_point(|&(p, _)| p <= priority);
            queue.insert(at, (priority, t));
        }
    }
    PathResult::Failed(PathFailure::NoWay)
}

fn waypoints(nav: &NavLevel, nodes: &[Option<Node>], from: u32, to: u32) -> PathResult {
    let mut out = Vec::new();
    let mut r = to;
    while r != from {
        let Some(n) = nodes[r as usize] else {
            break;
        };
        if !nav.regions[r as usize].blocked {
            out.push(n.entry);
        }
        match n.prev {
            Some(p) => r = p,
            None => break,
        }
    }
    out.reverse();
    if out.len() >= MAX_WAYPOINTS {
        return PathResult::Failed(PathFailure::TooLong);
    }
    PathResult::Waypoints(out)
}
