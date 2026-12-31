//! The sector walk and the portal narrowing of the world pass.
//!
//! Each frame the visible sectors are listed by a depth-first walk over the portals, starting from the sector that
//! contains the camera with the rectangle (0, 0, X1, Y1). A portal leads on when it is enabled, passes the facing
//! test (kept per portal for the rest of the walk) and its opening inside the walked sector's rectangle is not
//! empty; a sector reached again takes the union of its rectangle and the opening and is walked again when that
//! union grew. The sectors are drawn in list order, each one's world groups clipped to its rectangle limited to the
//! view (the narrowing).
//!
//! Rev 31: a portal's corners are brought to clip coordinates by the renderer's single-precision
//! world-to-clip matrix M = V·P ([`WorldToClip`]); the near cut, the projection and the clip to the sides of R round
//! to singles where the spec writes s(·). The other arithmetic is `f64` on the single inputs; the rectangles are kept
//! as singles.

use super::projection::{CameraFrame, CameraRect, Lens, projection_record};

/// The list holds at most this many sectors.
pub const MAX_VISIBLE: usize = 255;

/// The eye depth at which a portal's outline is cut.
const PORTAL_NEAR: f64 = 0.01;

/// A portal of a sector as the walk sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkPortal {
    /// The sector the portal leads into.
    pub target: usize,
    pub corners: [[f32; 3]; 4],
    /// The unit normal, pointing into the sector that owns the portal record.
    pub normal: [f32; 3],
    /// Not disabled by script.
    pub enabled: bool,
}

/// The camera of a walk: its frame, the view's camera rectangle and the lens (field of view, far distance).
#[derive(Clone, Copy, Debug)]
pub struct WalkCamera {
    pub frame: CameraFrame,
    pub view: CameraRect,
    pub lens: Lens,
}

/// The start rectangle of a walk: (0, 0, X1, Y1) with X1, Y1 the right and bottom edges of the view.
pub fn start_rect(view: &CameraRect) -> CameraRect {
    CameraRect {
        x0: 0.0,
        y0: 0.0,
        x1: view.x1,
        y1: view.y1,
    }
}

/// The smallest rectangle that holds both (smallest left and top, largest right and bottom).
pub fn union(a: &CameraRect, b: &CameraRect) -> CameraRect {
    CameraRect {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    }
}

/// The rectangle a sector's world groups are clipped to: its visible rectangle limited to the view's
/// camera rectangle. `None` when that is the view's rectangle itself (no narrowing).
pub fn narrowing(rect: &CameraRect, view: &CameraRect) -> Option<CameraRect> {
    let r = CameraRect {
        x0: rect.x0.max(view.x0),
        y0: rect.y0.max(view.y0),
        x1: rect.x1.min(view.x1),
        y1: rect.y1.min(view.y1),
    };
    (r != *view).then_some(r)
}

/// A point of the screen plane.
type Pt = [f64; 2];

/// One Sutherland–Hodgman step of `poly` into `out` (its old contents replaced): keeps the points with `inside(p)`;
/// an edge whose ends lie on different sides gets the point on the side, interpolated along the edge (`at(a, b)`).
fn clip_side(
    poly: &[Pt],
    inside: impl Fn(&Pt) -> bool,
    at: impl Fn(&Pt, &Pt) -> Pt,
    out: &mut Vec<Pt>,
) {
    out.clear();
    for i in 0..poly.len() {
        let s = &poly[if i == 0 { poly.len() - 1 } else { i - 1 }];
        let e = &poly[i];
        match (inside(s), inside(e)) {
            (true, true) => out.push(*e),
            (true, false) => out.push(at(s, e)),
            (false, true) => {
                out.push(at(s, e));
                out.push(*e);
            }
            (false, false) => {}
        }
    }
}

/// Rounding to the nearest single (the spec's s(·)), kept in an `f64`.
fn s32(v: f64) -> f64 {
    f64::from(v as f32)
}

/// The point of the edge a–b where coordinate `k` equals `v` (rev 31, §5.1 step 4): the distances to the side are
/// d_a = s(a_k − v) and d_b = s(b_k − v); the new point lies on the side and its other coordinate is
/// s(q₁ + (q₂ − q₁)·d_a/(d_a − d_b)).
fn cross_at(a: &Pt, b: &Pt, k: usize, v: f64) -> Pt {
    let (da, db) = (s32(a[k] - v), s32(b[k] - v));
    let o = 1 - k;
    let mut p = [0.0; 2];
    p[k] = v;
    p[o] = s32(a[o] + (b[o] - a[o]) * da / (da - db));
    p
}

/// The renderer's single-precision world-to-clip matrix (rev 31, §5.1 step 4): M = V·P in the row-vector
/// convention, V the view matrix of the camera (its rotation has the right, up and forward axes as columns, row 3 the
/// eye translation) and P the projection record of the full camera rectangle. Only the columns 0, 1 and 3
/// (X, Y and w) are kept: `m[i]` = (M_i0, M_i1, M_i3) for rows i = 0 … 3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldToClip {
    m: [[f32; 3]; 4],
}

impl WorldToClip {
    /// The matrix of a walk camera. Every entry is formed in double precision (a product of two singles is exact)
    /// and rounded once to a single: t_a = s(−(E_x·a_x + E_y·a_y + E_z·a_z)) for each axis a; M_ij =
    /// s(V_i0·P_0j + V_i1·P_1j + V_i2·P_2j) for i < 3; M_3j = s(t_r·P_0j + t_u·P_1j + t_f·P_2j + P_3j).
    pub fn of(cam: &WalkCamera) -> WorldToClip {
        let f = &cam.frame;
        let axes = [f.right, f.up, f.forward].map(|a| a.map(s32));
        let e = f.pos.map(s32);
        let t = axes.map(|a| s32(-(e[0] * a[0] + e[1] * a[1] + e[2] * a[2])));
        let r = projection_record(&cam.view, &cam.view, &cam.lens);
        // P's columns 0, 1, 3 by row: (P_i0, P_i1, P_i3).
        let p: [[f64; 3]; 4] = [
            [f64::from(r.m11), 0.0, 0.0],
            [0.0, f64::from(r.m22), 0.0],
            [f64::from(r.m31), f64::from(r.m32), f64::from(r.m34)],
            [0.0, 0.0, 0.0],
        ];
        let mut m = [[0f32; 3]; 4];
        for (i, row) in m.iter_mut().take(3).enumerate() {
            // V_ij for column j: axis j's component i.
            let v = [axes[0][i], axes[1][i], axes[2][i]];
            for (j, e) in row.iter_mut().enumerate() {
                *e = (v[0] * p[0][j] + v[1] * p[1][j] + v[2] * p[2][j]) as f32;
            }
        }
        for (j, e) in m[3].iter_mut().enumerate() {
            *e = (t[0] * p[0][j] + t[1] * p[1][j] + t[2] * p[2][j] + p[3][j]) as f32;
        }
        WorldToClip { m }
    }

    /// The clip coordinates (X, Y, w) of a corner, each a sum in double precision in the spec's order, rounded to a
    /// single: X = s(z·M_20 + y·M_10 + x·M_00 + M_30), Y = s(y·M_11 + z·M_21 + x·M_01 + M_31),
    /// w = s(y·M_13 + z·M_23 + x·M_03 + M_33).
    pub fn corner(&self, c: [f32; 3]) -> [f64; 3] {
        let [x, y, z] = c.map(f64::from);
        let m = self.m.map(|r| r.map(f64::from));
        [
            s32(z * m[2][0] + y * m[1][0] + x * m[0][0] + m[3][0]),
            s32(y * m[1][1] + z * m[2][1] + x * m[0][1] + m[3][1]),
            s32(y * m[1][2] + z * m[2][2] + x * m[0][2] + m[3][2]),
        ]
    }
}

/// The bounding box (left, top, right, bottom) of a non-empty point list.
fn bounds(pts: &[Pt]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pts {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

/// The lists of the portal opening, kept between calls (performance phase 1c).
#[derive(Clone, Debug, Default)]
pub struct OpeningScratch {
    kept: Vec<[f64; 3]>,
    pts: Vec<Pt>,
    out: Vec<Pt>,
}

/// The opening of a portal inside the rectangle `r`, `None` when it is empty.
pub fn opening(cam: &WalkCamera, corners: &[[f32; 3]; 4], r: &CameraRect) -> Option<CameraRect> {
    opening_in(cam, corners, r, &mut OpeningScratch::default())
}

/// [`opening`] with the lists of `s`.
pub fn opening_in(
    cam: &WalkCamera,
    corners: &[[f32; 3]; 4],
    r: &CameraRect,
    s: &mut OpeningScratch,
) -> Option<CameraRect> {
    // Rev 31: the corners' clip coordinates come from the single-precision world-to-clip matrix.
    let m = WorldToClip::of(cam);
    let clip: [[f64; 3]; 4] = corners.map(|c| m.corner(c));
    let far = f64::from(cam.lens.far);
    if clip.iter().all(|c| c[2] <= PORTAL_NEAR) || clip.iter().all(|c| c[2] > far) {
        return None;
    }
    // The cut at w = 0.01 (the double nearest to 0.01), in clip coordinates: d = s(w − 0.01) per corner, a corner
    // kept when d > 0, a cut point q = s(q₁ + (q₂ − q₁)·a/(a − b)) for each of X, Y and w.
    let kept = &mut s.kept;
    kept.clear();
    for i in 0..clip.len() {
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let (da, db) = (s32(a[2] - PORTAL_NEAR), s32(b[2] - PORTAL_NEAR));
        if da > 0.0 {
            kept.push(a);
        }
        if (da > 0.0) != (db > 0.0) {
            kept.push(std::array::from_fn(|k| {
                s32(a[k] + (b[k] - a[k]) * da / (da - db))
            }));
        }
    }
    if kept.is_empty() {
        return None;
    }
    // The projection: x = s(s(X·(1/w))·h_x + c_x), y = s(s(−(Y·(1/w)))·h_y + c_y), 1/w not rounded, the centre the
    // single one of the vertex formulas.
    let (hx, hy) = cam.view.half_sizes();
    let (hx, hy) = (f64::from(hx), f64::from(hy));
    let (cx, cy) = cam.view.centre();
    let (cx, cy) = (s32(cx), s32(cy));
    s.pts.clear();
    s.pts.extend(kept.iter().map(|c| {
        let inv = 1.0 / c[2];
        [
            s32(s32(c[0] * inv) * hx + cx),
            s32(s32(-(c[1] * inv)) * hy + cy),
        ]
    }));
    let rr = [r.x0, r.y0, r.x1, r.y1].map(f64::from);
    let b = bounds(&s.pts);
    let limited = [
        b[0].max(rr[0]),
        b[1].max(rr[1]),
        b[2].min(rr[2]),
        b[3].min(rr[3]),
    ];
    if limited[0] >= limited[2] || limited[1] >= limited[3] {
        return None;
    }
    // The polygon clip to the crossed sides: right, left, bottom, top.
    let sides: [(bool, usize, f64, bool); 4] = [
        (b[2] > rr[2], 0, rr[2], false),
        (b[0] < rr[0], 0, rr[0], true),
        (b[3] > rr[3], 1, rr[3], false),
        (b[1] < rr[1], 1, rr[1], true),
    ];
    for (crossed, k, v, low) in sides {
        if !crossed {
            continue;
        }
        let inside = |p: &Pt| if low { p[k] >= v } else { p[k] <= v };
        if !s.pts.iter().any(inside) {
            return None;
        }
        clip_side(&s.pts, inside, |a, b| cross_at(a, b, k, v), &mut s.out);
        std::mem::swap(&mut s.pts, &mut s.out);
        if s.pts.len() < 3 {
            return None;
        }
    }
    let b = bounds(&s.pts);
    Some(CameraRect {
        x0: b[0].max(rr[0]) as f32,
        y0: b[1].max(rr[1]) as f32,
        x1: b[2].min(rr[2]) as f32,
        y1: b[3].min(rr[3]) as f32,
    })
}

/// How near to the plane of an opening an eye stands in it.
const SILL: f64 = 1.0;

/// Whether an eye stands in an opening. All four corners are beside or behind it there, so neither the facing test
/// nor the projection would find the room that it is about to enter.
fn stands_in(eye: [f64; 3], p: &WalkPortal) -> bool {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let (n, c) = (p.normal.map(f64::from), p.corners.map(|c| c.map(f64::from)));
    if dot(sub(eye, c[0]), n).abs() > SILL {
        return false;
    }
    // How far inside each edge it is. The sign only tells which way round the corners are listed.
    let inside: [f64; 4] = std::array::from_fn(|i| {
        let edge = sub(c[(i + 1) % 4], c[i]);
        let inward = [
            n[1] * edge[2] - n[2] * edge[1],
            n[2] * edge[0] - n[0] * edge[2],
            n[0] * edge[1] - n[1] * edge[0],
        ];
        dot(sub(eye, c[i]), inward) / dot(inward, inward).sqrt()
    });
    inside.iter().all(|v| *v >= -SILL) || inside.iter().all(|v| *v <= SILL)
}

/// The facing test of a portal: the camera is on the portal's side of its plane, the portal's normal
/// does not lie within φ/2 of the view direction, and its opening in the whole camera rectangle is not empty.
/// Rev 8: both products are sums of the component products in the order y, x, z without rounding between them; the
/// second is compared with the **game** cosine of φ/2 (a single, `camera` §2.1); a not-a-number first sum hides
/// the portal, a not-a-number second sum does not.
pub fn faces(cam: &WalkCamera, p: &WalkPortal) -> bool {
    faces_in(cam, p, &mut OpeningScratch::default())
}

/// [`faces`] with the opening's lists of `s`.
fn faces_in(cam: &WalkCamera, p: &WalkPortal, s: &mut OpeningScratch) -> bool {
    let n = p.normal.map(f64::from);
    let p0 = p.corners[0].map(f64::from);
    let c = cam.frame.pos;
    // The spec's summation order: the y product first, then x, then z.
    const ORDER: [usize; 3] = [1, 0, 2];
    let dot_yxz = |a: [f64; 3], b: [f64; 3]| ORDER.iter().fold(0.0, |acc, &k| acc + a[k] * b[k]);
    let side = dot_yxz([c[0] - p0[0], c[1] - p0[1], c[2] - p0[2]], n);
    if side.is_nan() || side < 0.0 {
        return false;
    }
    let half = super::trig::cos(cam.lens.fov_deg / 2.0);
    if dot_yxz(cam.frame.forward, n) > f64::from(half) {
        return false;
    }
    opening_in(cam, &p.corners, &cam.view, s).is_some()
}

/// The visible list of a frame: the sectors in list (draw) order with their visible rectangles.
/// `portals[s]` are the portals of sector `s` in file order; `start` is the sector that contains the camera.
pub fn sector_walk(
    portals: &[Vec<WalkPortal>],
    start: usize,
    cam: &WalkCamera,
) -> Vec<(usize, CameraRect)> {
    let mut list = Vec::new();
    sector_walk_in(portals, start, cam, &mut WalkScratch::default(), &mut list);
    list
}

/// The lists of the sector walk, kept between walks (performance phase 1c).
#[derive(Clone, Debug, Default)]
pub struct WalkScratch {
    probe: Vec<(usize, CameraRect)>,
    seen: Vec<bool>,
    /// The facing test of each portal, once computed (kept for the rest of the walk).
    facing: Vec<Vec<Option<bool>>>,
    /// The list position of each sector.
    slot: Vec<Option<usize>>,
    opening: OpeningScratch,
}

/// The tactical lens is allowed outside a room. Take the union of the
/// six views from the character's eyes, through the actual open portals.
/// Portal clips are in probe coordinates, so only membership carries
/// over to the game camera. Its own frustum and depth still clip geometry.
pub fn tactical_walk_in(
    portals: &[Vec<WalkPortal>],
    start: usize,
    origin: [f64; 3],
    view: CameraRect,
    scratch: &mut WalkScratch,
    list: &mut Vec<(usize, CameraRect)>,
) {
    list.clear();
    if start >= portals.len() {
        return;
    }
    if !portals[start].iter().any(|p| p.enabled) {
        list.push((start, view));
        return;
    }
    let mut found = std::mem::take(&mut scratch.probe);
    let mut seen = std::mem::take(&mut scratch.seen);
    seen.clear();
    seen.resize(portals.len(), false);
    let rect = CameraRect {
        x0: 0.,
        y0: 0.,
        x1: 256.,
        y1: 256.,
    };
    let x = [1., 0., 0.];
    let y = [0., 1., 0.];
    let z = [0., 0., 1.];
    let flip = |axis: [f64; 3]| axis.map(|v| -v);
    for (right, forward, up) in [
        (x, y, z),
        (flip(x), flip(y), z),
        (flip(y), x, z),
        (y, flip(x), z),
        (x, z, flip(y)),
        (x, flip(z), y),
    ] {
        let cam = WalkCamera {
            frame: CameraFrame {
                pos: origin,
                right,
                forward,
                up,
            },
            view: rect,
            lens: Lens {
                fov_deg: 92.,
                near: 0.1,
                far: 16384.,
            },
        };
        sector_walk_in(portals, start, &cam, scratch, &mut found);
        for &(i, _) in &found {
            if !std::mem::replace(&mut seen[i], true) {
                list.push((i, view));
            }
        }
        if list.len() == portals.len() {
            break;
        }
    }
    scratch.probe = found;
    scratch.seen = seen;
}

/// A film lens may stand in a room that no opening joins to the people it shows. Each of `people` is a room and
/// the place of a head in it. When the walk of `cam` has not reached that place, the room gets the whole view, and
/// so does everything that can be seen from there.
pub fn show_people_in(
    portals: &[Vec<WalkPortal>],
    cam: &WalkCamera,
    people: &[(usize, [f32; 3])],
    scratch: &mut WalkScratch,
    list: &mut Vec<(usize, CameraRect)>,
) {
    let clip = WorldToClip::of(cam);
    let (half, centre) = (cam.view.half_sizes(), cam.view.centre());
    let mut around = Vec::new();
    for &(room, head) in people {
        if room >= portals.len() {
            continue;
        }
        let c = clip.corner(head);
        let on = |v: f64, half: f32, centre: f64| (v / c[2] * f64::from(half) + centre) as f32;
        let x = on(c[0], half.0, centre.0).clamp(cam.view.x0, cam.view.x1);
        let y = on(-c[1], half.1, centre.1).clamp(cam.view.y0, cam.view.y1);
        let reached = |&(s, r): &(usize, CameraRect)| {
            s == room && (r.x0..=r.x1).contains(&x) && (r.y0..=r.y1).contains(&y)
        };
        if c[2] <= PORTAL_NEAR || list.iter().any(reached) {
            continue;
        }
        let from = head.map(f64::from);
        tactical_walk_in(portals, room, from, cam.view, scratch, &mut around);
        for &(s, view) in &around {
            match list.iter_mut().find(|e| e.0 == s) {
                Some(e) => e.1 = view,
                None => list.push((s, view)),
            }
        }
    }
}

/// [`sector_walk`] into `list` (its old contents replaced) with the lists of `scratch`.
pub fn sector_walk_in(
    portals: &[Vec<WalkPortal>],
    start: usize,
    cam: &WalkCamera,
    scratch: &mut WalkScratch,
    list: &mut Vec<(usize, CameraRect)>,
) {
    list.clear();
    if start >= portals.len() {
        return;
    }
    scratch.facing.truncate(portals.len());
    scratch.facing.resize_with(portals.len(), Vec::new);
    for (f, p) in scratch.facing.iter_mut().zip(portals) {
        f.clear();
        f.resize(p.len(), None);
    }
    scratch.slot.clear();
    scratch.slot.resize(portals.len(), None);
    let mut w = Walk {
        portals,
        cam,
        facing: &mut scratch.facing,
        slot: &mut scratch.slot,
        opening: &mut scratch.opening,
        list,
    };
    let r = start_rect(&cam.view);
    w.slot[start] = Some(0);
    w.list.push((start, r));
    w.walk(start, r);
}

struct Walk<'a> {
    portals: &'a [Vec<WalkPortal>],
    cam: &'a WalkCamera,
    facing: &'a mut [Vec<Option<bool>>],
    slot: &'a mut [Option<usize>],
    opening: &'a mut OpeningScratch,
    list: &'a mut Vec<(usize, CameraRect)>,
}

impl Walk<'_> {
    fn walk(&mut self, s: usize, rect: CameraRect) {
        for (pi, p) in self.portals[s].iter().enumerate() {
            // Rev 8: each portal of S is limited to S's rectangle as it stands at the portal's turn
            // (grown by an earlier part of this walk that led back to S).
            let rect = self.slot[s].map_or(rect, |i| self.list[i].1);
            if !p.enabled || p.target >= self.slot.len() {
                continue;
            }
            let open = if stands_in(self.cam.frame.pos, p) {
                rect
            } else {
                let seen = match self.facing[s][pi] {
                    Some(f) => f,
                    None => {
                        let f = faces_in(self.cam, p, self.opening);
                        self.facing[s][pi] = Some(f);
                        f
                    }
                };
                if !seen {
                    continue;
                }
                let Some(open) = opening_in(self.cam, &p.corners, &rect, self.opening) else {
                    continue;
                };
                open
            };
            let t = p.target;
            match self.slot[t] {
                None => {
                    if self.list.len() >= MAX_VISIBLE {
                        continue;
                    }
                    self.slot[t] = Some(self.list.len());
                    self.list.push((t, open));
                    self.walk(t, open);
                }
                Some(i) => {
                    let old = self.list[i].1;
                    let u = union(&old, &open);
                    if u != old {
                        self.list[i].1 = u;
                        self.walk(t, u);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tactical_tests {
    use super::*;
    use crate::device::TacticalSight;

    #[test]
    fn opening_keeps_flanking_walls_floor_and_background_pickable() {
        let sight = TacticalSight {
            focus: [0., 300., -300., 250.],
            actor: [0., 300., -300., 770.],
        };
        assert!(sight.cut([0., 150., -150.], [0., 1., 0.]));
        assert!(sight.cut([0., 150., -150.], [0., 0., 1.]));
        assert!(!sight.cut([22., 150., -150.], [1., 0., 0.]));
        assert!(!sight.cut([0., 150., -351.], [0., 0., 1.]));
        assert!(!sight.cut([0., 330., -200.], [0., 1., 0.]));
        assert!(!sight.cut([250., 150., -150.], [0., 1., 0.]));
        assert!(!TacticalSight::default().cut([0., 150., -150.], [0., 1., 0.]));
    }

    #[test]
    fn low_ledges_only_open_where_they_hide_the_subject() {
        let sight = TacticalSight {
            focus: [0., 300., -300., 250.],
            actor: [0., 300., -300., 770.],
        };
        // A sill and its candle sit beside the hero. An obstruction on the
        // direct ray and the ceiling above it still open at the same zoom.
        for normal in [[0., 0., 1.], [0., 0., -1.]] {
            assert!(!sight.cut([75., 278., -278.], normal));
            assert!(sight.cut([0., 278., -278.], normal));
            assert!(sight.cut([75., 160., -160.], normal));
        }
        assert!(sight.cut([75., 278., -278.], [0., 1., 0.]));
    }

    #[test]
    fn an_eye_in_a_doorway_sees_the_next_room() {
        let door = |target, side: f32| WalkPortal {
            corners: [
                [-50., 192., 0.],
                [50., 192., 0.],
                [50., 192., 180.],
                [-50., 192., 180.],
            ],
            normal: [0., side, 0.],
            enabled: true,
            target,
        };
        let map = [vec![door(1, 1.)], vec![door(0, -1.)]];
        let rect = CameraRect::from_size(0, 0, 1280, 720);
        let look = |start: usize, at: [f64; 3], way: f64| {
            let cam = WalkCamera {
                frame: CameraFrame {
                    pos: at,
                    right: [-way, 0., 0.],
                    forward: [0., -way, 0.],
                    up: [0., 0., 1.],
                },
                view: rect,
                lens: Lens {
                    fov_deg: 34.,
                    near: 1.,
                    far: 5000.,
                },
            };
            sector_walk(&map, start, &cam)
        };
        // The lens glides out of room 0 into room 1 and looks ahead. The step into the new room may be noticed late.
        let ways = [
            30., 5., 1.5, 0.9, 0.1, 0.02, 0.01, 0.005, 1e-4, 0., -1e-4, -0.005, -0.3,
        ];
        for d in ways {
            let list = look(0, [3., 192. + d, 111.], 1.);
            assert_eq!(list.len(), 2, "{d}");
            assert_eq!(list[1].0, 1);
            if d < 5. {
                assert_eq!(list[1].1, list[0].1, "{d}");
            }
        }
        // In front of the wall beside the doorway, and far behind it, nothing is open.
        assert_eq!(look(0, [60., 192., 111.], 1.).len(), 1);
        assert_eq!(look(0, [3., 192. - 4., 111.], 1.).len(), 1);
    }

    #[test]
    fn high_lens_sees_only_rooms_connected_to_the_character_through_open_portals() {
        let link = |y: f32, target, enabled| WalkPortal {
            corners: [[-4., y, -4.], [4., y, -4.], [4., y, 4.], [-4., y, 4.]],
            normal: [0., -y.signum(), 0.],
            enabled,
            target,
        };
        let mut map = vec![
            vec![link(10., 1, true), link(-10., 2, true)],
            vec![link(18., 3, false)],
            vec![],
            vec![],
        ];
        let rect = CameraRect {
            x0: 0.,
            y0: 0.,
            x1: 1280.,
            y1: 720.,
        };
        let mut scratch = WalkScratch::default();
        let mut visible = vec![];
        // A film lens in room 2 looks forward over the wall into rooms 0 and 1. Nothing leads there from it.
        let lens = WalkCamera {
            frame: CameraFrame {
                pos: [0., -14., 0.],
                right: [1., 0., 0.],
                forward: [0., 1., 0.],
                up: [0., 0., 1.],
            },
            view: rect,
            lens: Lens {
                fov_deg: 60.,
                near: 0.1,
                far: 16384.,
            },
        };
        let mut film = |people: &[(usize, [f32; 3])]| {
            sector_walk_in(&map, 2, &lens, &mut scratch, &mut visible);
            assert_eq!(visible.len(), 1);
            show_people_in(&map, &lens, people, &mut scratch, &mut visible);
            visible.iter().map(|e| e.0).collect::<Vec<_>>()
        };
        assert_eq!(film(&[]), [2]);
        assert_eq!(film(&[(2, [0., -12., 0.])]), [2]);
        assert_eq!(film(&[(0, [0., -40., 0.]), (9, [0.; 3])]), [2]);
        let mut both = film(&[(0, [0.; 3]), (1, [0., 14., 0.])]);
        both.sort_unstable();
        assert_eq!(both, [0, 1, 2]);
        assert!(visible.iter().all(|e| e.1 == rect));
        for (opened, expected) in [(false, 3), (true, 4), (false, 3)] {
            map[1][0].enabled = opened;
            tactical_walk_in(&map, 0, [0.; 3], rect, &mut scratch, &mut visible);
            assert_eq!(visible.len(), expected);
            for s in 0..expected {
                assert!(visible.contains(&(s, rect)));
            }
        }
    }
}
