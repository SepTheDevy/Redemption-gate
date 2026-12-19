//! The sphere query of `world` §13.2 (revision 7; plane pairs revision 17): the level polygons near a sphere, used by the light
//! splats, the drop shadow and the marks.
//!
//! From a start sector the query reaches further sectors through the planes of their portals (breadth first, portals
//! in file order; optionally only sectors drawn in the frame), marks the planes of each reached sector's collision tree
//! that the sphere straddles on a path to solid space, and takes every polygon of the sector's groups (flag 0x8
//! skipped) on a marked plane whose signed distance s lies in [−0.1, r] and whose outline passes the polygon test of
//! `movement` §9.3 at the foot point F = L − s·n with the margin √(r² − s²). At most 256 results, nearest plane
//! first.

use vtm_formats::world::nil::{Level, Sector};

/// At most this many results per query; a full list keeps the nearest planes.
pub const MAX_RESULTS: usize = 256;
/// The signed distance below which a polygon's plane is behind the centre.
pub const BEHIND: f64 = -0.1;
/// The group flag of groups the query leaves out.
pub const GROUP_SKIPPED: u32 = 0x8;

/// One polygon of a query result: its sector, its surface index in the sector (surfaces counted over the groups in
/// file order), its plane's signed distance s from the centre, the foot point F = L − s·n and the plane's unit normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub sector: usize,
    pub surface: usize,
    pub s: f64,
    pub foot: [f64; 3],
    pub normal: [f64; 3],
}

fn f64v(a: [f32; 3]) -> [f64; 3] {
    a.map(f64::from)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Step 2: the start sector and the sectors reached from it, in the order reached. A portal's target is reached
/// when the centre lies in front of the portal's plane closer than r: (L − P0)·n ≥ 0 and < r, P0 its first corner
/// (the plane is tested, not the polygon; every portal counts). With `drawn`, a target not drawn is skipped.
pub fn sectors_reached(
    level: &Level,
    centre: [f64; 3],
    r: f64,
    start: usize,
    drawn: Option<&dyn Fn(usize) -> bool>,
) -> Vec<usize> {
    let mut list = vec![start];
    let mut i = 0;
    while i < list.len() {
        let Some(sec) = level.sectors.get(list[i]) else {
            i += 1;
            continue;
        };
        for p in &sec.portals {
            let Ok(t) = usize::try_from(p.target) else {
                continue;
            };
            if t >= level.sectors.len() || list.contains(&t) {
                continue;
            }
            let p0 = f64v(p.corners[0]);
            let x = dot(
                [centre[0] - p0[0], centre[1] - p0[1], centre[2] - p0[2]],
                f64v(p.normal),
            );
            if !(x >= 0.0 && x < r) {
                continue;
            }
            if drawn.is_some_and(|d| !d(t)) {
                continue;
            }
            list.push(t);
        }
        i += 1;
    }
    list
}

/// Step 3: walks the collision tree from node `node`; marks the planes of nodes the sphere straddles (|d| ≤ r) when
/// a walk through one of their children reaches a solid leaf. Returns whether this walk reached a solid leaf.
fn walk_tree(
    sec: &Sector,
    node: usize,
    centre: [f64; 3],
    r: f64,
    marked: &mut [bool],
    depth: usize,
) -> bool {
    let Some(n) = sec.tree.get(node) else {
        return false;
    };
    if n.is_leaf() {
        return n.flags & 2 != 0;
    }
    // Internal nodes point to higher indices; the depth guard keeps a malformed tree finite.
    if depth > sec.tree.len() {
        return false;
    }
    let Some(pl) = sec.planes.get(usize::from(n.plane)) else {
        return false;
    };
    let d = dot(f64v(pl.normal), centre) - f64::from(pl.d);
    let (front, back) = (usize::from(n.front), usize::from(n.back));
    if d > r {
        return walk_tree(sec, front, centre, r, marked, depth + 1);
    }
    if d < -r {
        return walk_tree(sec, back, centre, r, marked, depth + 1);
    }
    let a = walk_tree(sec, front, centre, r, marked, depth + 1);
    let b = walk_tree(sec, back, centre, r, marked, depth + 1);
    if a || b {
        // Rev 17: marking a plane marks its partner of the opposite pair 2k, 2k + 1 with it.
        let p = usize::from(n.plane);
        for q in [p, p ^ 1] {
            if let Some(m) = marked.get_mut(q) {
                *m = true;
            }
        }
    }
    a || b
}

/// The candidate planes of a sector (step 3): one flag per plane of the sector. Step 4 then takes a polygon whose own
/// plane index is marked. Rev 17: the planes of a sector are stored in opposite pairs 2k, 2k + 1 and a straddled
/// node marks both planes of its plane's pair, so a floor polygon whose plane is the reverse of the collision node's
/// plane (`P1_CNVT` sector 8, planes 222 and 223) is a candidate too.
pub fn marked_planes(sec: &Sector, centre: [f64; 3], r: f64) -> Vec<bool> {
    let mut marked = vec![false; sec.planes.len()];
    if !sec.tree.is_empty() {
        walk_tree(sec, 0, centre, r, &mut marked, 0);
    }
    marked
}

/// The two retained coordinates of `movement` §9.3 for a plane normal: the axis of the largest absolute component
/// is dropped (ties z over y over x); the others in the order (z, y), (x, z), (y, x), swapped when that component is
/// ≤ 0.
pub fn retained_axes(n: [f64; 3]) -> (usize, usize) {
    let a = n.map(f64::abs);
    let dropped = if a[2] >= a[1] && a[2] >= a[0] {
        2
    } else if a[1] >= a[0] {
        1
    } else {
        0
    };
    let (u, v) = match dropped {
        0 => (2, 1),
        1 => (0, 2),
        _ => (1, 0),
    };
    if n[dropped] <= 0.0 { (v, u) } else { (u, v) }
}

/// Step 4: the polygon test of `movement` §9.3 with a margin: an edge whose cross product with the point is
/// negative still accepts it when the cross product taken with the edge vector normalised to unit length (in the two
/// retained coordinates) is ≥ −margin.
pub fn passes_with_margin(poly: &[[f64; 3]], normal: [f64; 3], p: [f64; 3], margin: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let (u, v) = retained_axes(normal);
    (0..n).all(|i| {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let (eu, ev) = (b[u] - a[u], b[v] - a[v]);
        let c = (p[u] - a[u]) * ev - (p[v] - a[v]) * eu;
        if c >= 0.0 {
            return true;
        }
        let l = (eu * eu + ev * ev).sqrt();
        l > 0.0 && c / l >= -margin
    })
}

/// The query (steps 1 to 5): the polygons near the sphere of radius `r` about `centre`, from sector `start`, with
/// `drawn` limiting the reached sectors to those drawn in the frame (splats and drop shadows).
pub fn query(
    level: &Level,
    centre: [f64; 3],
    r: f64,
    start: usize,
    drawn: Option<&dyn Fn(usize) -> bool>,
) -> Vec<Hit> {
    let mut results: Vec<(usize, Hit)> = Vec::new();
    let mut seq = 0usize;
    for si in sectors_reached(level, centre, r, start, drawn) {
        let sec = &level.sectors[si];
        if sec.tree.is_empty() {
            continue;
        }
        let marked = marked_planes(sec, centre, r);
        let mut surface = 0usize;
        let mut sv = 0usize;
        for g in &sec.groups {
            for _ in 0..g.surface_count {
                let Some(sf) = sec.surfaces.get(surface) else {
                    break;
                };
                let this = surface;
                surface += 1;
                let nv = usize::from(sf.vertex_count);
                let verts = sec.surface_vertices.get(sv..sv + nv);
                sv += nv;
                if g.flags & GROUP_SKIPPED != 0
                    || !marked.get(usize::from(sf.plane)).copied().unwrap_or(false)
                {
                    continue;
                }
                let (Some(verts), Some(pl)) = (verts, sec.planes.get(usize::from(sf.plane))) else {
                    continue;
                };
                let n = f64v(pl.normal);
                let s = dot(n, centre) - f64::from(pl.d);
                if !(BEHIND..=r).contains(&s) {
                    continue;
                }
                let foot = [
                    centre[0] - s * n[0],
                    centre[1] - s * n[1],
                    centre[2] - s * n[2],
                ];
                let poly: Vec<[f64; 3]> = verts
                    .iter()
                    .filter_map(|v| sec.vertices.get(usize::from(v.vertex)).map(|p| f64v(*p)))
                    .collect();
                let margin = (r * r - s * s).max(0.0).sqrt();
                if !passes_with_margin(&poly, n, foot, margin) {
                    continue;
                }
                let hit = Hit {
                    sector: si,
                    surface: this,
                    s,
                    foot,
                    normal: n,
                };
                seq += 1;
                if results.len() < MAX_RESULTS {
                    results.push((seq, hit));
                } else if let Some((imax, _)) = results
                    .iter()
                    .enumerate()
                    .fold(None, |best: Option<(usize, f64)>, (i, (_, h))| match best {
                        Some((_, bs)) if bs >= h.s => best,
                        _ => Some((i, h.s)),
                    })
                    .filter(|&(_, bs)| bs > s)
                {
                    results[imax] = (seq, hit);
                }
            }
        }
    }
    results.sort_by(|a, b| a.1.s.total_cmp(&b.1.s).then(a.0.cmp(&b.0)));
    results.into_iter().map(|(_, h)| h).collect()
}
