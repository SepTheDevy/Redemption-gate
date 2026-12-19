//! Shadows: which shadow a thing casts, its lights, strength and the quads projected
//! onto the receiving polygons, and the silhouette image drawn on the CPU.
//!
//! The draw form is normative (OBSERVED): one fan per receiving polygon piece in mode `shadow`, a grey diffuse that
//! sets the strength (the foot end f, the far end f/3), coordinates 0..1 over the 128 x 128 image. The choice, the
//! lights, the fade, the surfaces and the quad geometry are D from the spec's reading.

use super::splat::{cross, dot, frame_of, scale, sub, unit};

/// The side of the silhouette image (OBSERVED: 128 x 128 `R5G6B5`).
pub const IMAGE_SIDE: usize = 128;
/// At most this many receiving polygons per shadow.
pub const MAX_SURFACES: usize = 2048;
/// Render flags: drop shadow and full shadow.
pub const RENDER_DROPSHADOW: i32 = 4;
pub const RENDER_FULLSHADOW: i32 = 8;
/// The height above the plane at which a shadow piece is drawn.
pub const LIFT: f64 = 0.3;
/// A shadow with a fade below this is not cast.
pub const MIN_FADE: f64 = 2.0;

/// The form of a thing's shadow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drop,
    Blob,
    Silhouette,
}

/// The shadow settings: `shadowMode`, `shadowMaxDist`,
/// `shadowFullDist`, `maxThingShadows`, `shadowHeight` and `shadowDetail` (the level of detail of the silhouette
/// image's model draw; this renderer draws full detail, `world` open point 4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub mode: u32,
    pub max_dist: f32,
    pub full_dist: f32,
    pub max_shadows: u32,
    pub height: f32,
    pub detail: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: 3,
            max_dist: 3000.0,
            full_dist: 1600.0,
            max_shadows: 1,
            height: 3.0,
            detail: 0.15,
        }
    }
}

/// The shadow row of the options screen's detail presets: (mode, detail, height, full dist, max dist)
/// of row k (`shadowDetailIndex`); `None` for row 10 (sets only the index) and rows beyond.
pub fn preset(row: u32) -> Option<(u32, f32, f32, f32, f32)> {
    Some(match row {
        0 => (0, 0.0, 2.0, 500.0, 1000.0),
        1 => (1, 0.1, 2.0, 500.0, 1000.0),
        2 => (1, 0.1, 2.0, 1000.0, 2000.0),
        3 => (2, 0.15, 2.0, 1000.0, 2000.0),
        4 => (2, 0.15, 3.0, 1600.0, 3000.0),
        5 => (3, 0.15, 3.0, 1600.0, 3000.0),
        6 => (3, 0.25, 3.0, 1600.0, 3000.0),
        7 => (3, 0.5, 3.0, 2000.0, 4000.0),
        8 => (3, 0.8, 3.0, 2000.0, 4000.0),
        9 => (3, 1.0, 4.0, 3000.0, 6000.0),
        _ => return None,
    })
}

impl Settings {
    /// The settings with the five values of a preset row or of the console `shadow` command (mode, detail, height,
    /// full dist, max dist); `maxThingShadows` kept.
    pub fn with_five(self, mode: u32, detail: f32, height: f32, full: f32, max: f32) -> Settings {
        Settings {
            mode,
            detail,
            height,
            full_dist: full,
            max_dist: max,
            ..self
        }
    }
}

/// The half side of the drop shadow's square on a plane at signed distance t from P: √(r² − t²).
pub fn drop_half_side(r: f64, t: f64) -> f64 {
    (r * r - t * t).max(0.0).sqrt()
}

/// One piece of a drop shadow on a receiving polygon of the sphere query: the square of half
/// side √(r² − t²) centred on the foot point, edges along a and c of the frame of the polygon's unit normal m, texture
/// coordinates (0, 1) at −a +c, (0, 0) at +a +c, (1, 0) at +a −c and (1, 1) at −a −c, clipped to the polygon in its
/// plane, every corner raised 0.3 along m (the plane through the polygon's first vertex), white; `None` when fewer than
/// 3 corners are left or the square has no size.
pub fn drop_piece(
    r: f64,
    t: f64,
    foot: [f64; 3],
    m: [f64; 3],
    polygon: &[[f64; 3]],
) -> Option<Vec<super::effects::EffectVertex>> {
    let h = drop_half_side(r, t);
    if h <= 0.0 || polygon.len() < 3 {
        return None;
    }
    let (a, c) = frame_of(m);
    let at = |x: f64, z: f64| -> [f64; 3] {
        [
            foot[0] + a[0] * x + c[0] * z,
            foot[1] + a[1] * x + c[1] * z,
            foot[2] + a[2] * x + c[2] * z,
        ]
    };
    let square = vec![
        (at(-h, h), [0.0, 1.0]),
        (at(h, h), [0.0, 0.0]),
        (at(h, -h), [1.0, 0.0]),
        (at(-h, -h), [1.0, 1.0]),
    ];
    let piece = super::effects::clip_to_polygon(square, polygon, m)?;
    // The plane through the polygon's first vertex: each corner is put on it, then raised 0.3 along m.
    let p0 = polygon[0];
    Some(
        piece
            .into_iter()
            .map(|(p, uv)| {
                let off = dot(sub(p, p0), m);
                let on = sub(p, scale(m, off));
                super::effects::EffectVertex {
                    pos: [
                        on[0] + m[0] * LIFT,
                        on[1] + m[1] * LIFT,
                        on[2] + m[2] * LIFT,
                    ],
                    uv,
                    diffuse: 0xffff_ffff,
                }
            })
            .collect(),
    )
}

/// The form of a thing's shadow, `None` when it casts none. `distance` is the camera's
/// distance from the thing; the caller checks the sector and the sorting conditions.
pub fn kind(settings: &Settings, render_flags: i32, distance: f64) -> Option<Kind> {
    let full = render_flags & RENDER_FULLSHADOW != 0;
    let drop = render_flags & RENDER_DROPSHADOW != 0;
    if !(full || drop)
        || settings.mode == 0
        || settings.max_shadows == 0
        || distance > f64::from(settings.max_dist)
    {
        return None;
    }
    let k = match (settings.mode, full) {
        (1, _) => Some(Kind::Drop),
        (2, _) => Some(Kind::Blob),
        (3, true) => Some(Kind::Silhouette),
        (_, true) => None,
        (_, false) => Some(Kind::Blob),
    };
    if full && settings.mode >= 3 && distance > f64::from(settings.full_dist) {
        return Some(Kind::Blob);
    }
    k
}

/// A light as the shadow sees it: its type, position, direction and reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowLight {
    pub light_type: u32,
    pub pos: [f64; 3],
    pub dir: [f64; 3],
    pub reach: f64,
}

/// The stand-in light of a thing with no chosen light: a point light at (x − 50, y + 50, z + 100), reach 350.
pub fn stand_in(thing: [f64; 3]) -> ShadowLight {
    ShadowLight {
        light_type: 0,
        pos: [thing[0] - 50.0, thing[1] + 50.0, thing[2] + 100.0],
        dir: [0.0; 3],
        reach: 350.0,
    }
}

/// The light point of a shadow: 32 units from the thing against a directional light's direction, else the light's
/// position raised to z + h when it is lower.
pub fn light_point(light: &ShadowLight, thing: [f64; 3], h: f64) -> [f64; 3] {
    if light.light_type == 2 {
        sub(thing, scale(unit(light.dir), 32.0))
    } else {
        let mut p = light.pos;
        p[2] = p[2].max(thing[2] + h);
        p
    }
}

/// The fade f of a shadow: for a directional light 150 minus the fades already cast by the thing
/// this frame (at most 255); otherwise 255·(1 − x), x = (D − ρ)/reach limited to 0..1.
pub fn fade(light: &ShadowLight, distance: f64, radius: f64, cast_so_far: f64) -> f64 {
    if light.light_type == 2 {
        (150.0 - cast_so_far).min(255.0)
    } else {
        let x = if light.reach > 0.0 {
            ((distance - radius) / light.reach).clamp(0.0, 1.0)
        } else {
            1.0
        };
        255.0 * (1.0 - x)
    }
}

/// The grey word (alpha 255) of a fade value, rounded to the nearest integer.
pub fn grey(f: f64) -> u32 {
    let v = f.round().clamp(0.0, 255.0) as u32;
    0xff00_0000 | v << 16 | v << 8 | v
}

/// A corner of a shadow quad: its world position, texture coordinates and grey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadCorner {
    pub pos: [f64; 3],
    pub uv: [f32; 2],
    pub fade: f64,
}

/// The quad of a silhouette or blob shadow in the frame of d at the light point P, corners in the
/// order top left, bottom left, bottom right, top right. Returns the quad and, for the silhouette, the mapping of the
/// image (a and c axes, the a and c extents).
pub fn quad(
    kind: Kind,
    p: [f64; 3],
    d: [f64; 3],
    radius: f64,
    h: f64,
    f: f64,
) -> Option<([QuadCorner; 4], [f64; 3], [f64; 3])> {
    let (a, c) = frame_of(d);
    let (w, dd, c0, c1, uvs) = match kind {
        Kind::Silhouette => (
            4.0 * radius,
            -4.0 * radius,
            -radius,
            1.5 * h - radius,
            [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        ),
        Kind::Blob => (
            2.5 * radius,
            0.0,
            -8.0,
            h - 8.0,
            [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        ),
        Kind::Drop => return None,
    };
    let at = |sa: f64, cc: f64| {
        let mut q = p;
        for k in 0..3 {
            q[k] += a[k] * sa * w / 2.0 + d[k] * dd + c[k] * cc;
        }
        q
    };
    let far = f / 3.0;
    Some((
        [
            QuadCorner {
                pos: at(-1.0, c1),
                uv: uvs[0],
                fade: far,
            },
            QuadCorner {
                pos: at(-1.0, c0),
                uv: uvs[1],
                fade: f,
            },
            QuadCorner {
                pos: at(1.0, c0),
                uv: uvs[2],
                fade: f,
            },
            QuadCorner {
                pos: at(1.0, c1),
                uv: uvs[3],
                fade: far,
            },
        ],
        a,
        c,
    ))
}

/// Projects a quad along d onto the plane n·x = d0 (the plane must face the light: d·n < 0), clips it to the convex
/// polygon and lifts the result 0.3 along n. `None` when a corner's ray does not meet the plane in front of it or
/// nothing remains.
pub fn project_onto(
    corners: &[QuadCorner; 4],
    d: [f64; 3],
    n: [f64; 3],
    d0: f64,
    poly: &[[f64; 3]],
) -> Option<Vec<QuadCorner>> {
    project_onto_in(corners, d, n, d0, poly, &mut ClipScratch::default()).map(<[_]>::to_vec)
}

/// The two corner lists of the polygon clip, kept between calls (performance phase 1c: no list per clip edge).
#[derive(Clone, Debug, Default)]
pub struct ClipScratch {
    pts: Vec<QuadCorner>,
    out: Vec<QuadCorner>,
}

/// [`project_onto`] into `scratch`: the piece is a slice of it (valid until its next use).
pub fn project_onto_in<'s>(
    corners: &[QuadCorner; 4],
    d: [f64; 3],
    n: [f64; 3],
    d0: f64,
    poly: &[[f64; 3]],
    scratch: &'s mut ClipScratch,
) -> Option<&'s [QuadCorner]> {
    let dn = dot(d, n);
    if dn >= 0.0 {
        return None;
    }
    scratch.pts.clear();
    for q in corners {
        let t = (d0 - dot(n, q.pos)) / dn;
        if t < 0.0 {
            return None;
        }
        scratch.pts.push(QuadCorner {
            pos: [
                q.pos[0] + d[0] * t,
                q.pos[1] + d[1] * t,
                q.pos[2] + d[2] * t,
            ],
            ..*q
        });
    }
    clip_to_polygon(scratch, poly, n);
    if scratch.pts.len() < 3 {
        return None;
    }
    for q in &mut scratch.pts {
        q.pos = [
            q.pos[0] + n[0] * LIFT,
            q.pos[1] + n[1] * LIFT,
            q.pos[2] + n[2] * LIFT,
        ];
    }
    Some(&scratch.pts)
}

/// Sutherland–Hodgman clip of a planar polygon (`scratch.pts`, the result left there) against the edges of a convex
/// polygon in the same plane (normal n); texture coordinates and fade interpolate.
fn clip_to_polygon(scratch: &mut ClipScratch, poly: &[[f64; 3]], n: [f64; 3]) {
    if poly.len() < 3 {
        scratch.pts.clear();
        return;
    }
    // Orientation of the clip polygon about n.
    let mut area = [0.0; 3];
    for i in 0..poly.len() {
        let c = cross(poly[i], poly[(i + 1) % poly.len()]);
        for k in 0..3 {
            area[k] += c[k];
        }
    }
    let sign = if dot(area, n) >= 0.0 { 1.0 } else { -1.0 };
    for i in 0..poly.len() {
        if scratch.pts.is_empty() {
            break;
        }
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let inward = scale(cross(n, sub(b, a)), sign);
        let dist = |p: [f64; 3]| dot(sub(p, a), inward);
        let (pts, out) = (&scratch.pts, &mut scratch.out);
        out.clear();
        for j in 0..pts.len() {
            let cur = pts[j];
            let nxt = pts[(j + 1) % pts.len()];
            let dc = dist(cur.pos);
            let dnx = dist(nxt.pos);
            if dc >= 0.0 {
                out.push(cur);
            }
            if (dc > 0.0 && dnx < 0.0) || (dc < 0.0 && dnx > 0.0) {
                let t = dc / (dc - dnx);
                let mix = |p: f64, q: f64| p + t * (q - p);
                out.push(QuadCorner {
                    pos: std::array::from_fn(|k| mix(cur.pos[k], nxt.pos[k])),
                    uv: std::array::from_fn(|k| {
                        mix(f64::from(cur.uv[k]), f64::from(nxt.uv[k])) as f32
                    }),
                    fade: mix(cur.fade, nxt.fade),
                });
            }
        }
        std::mem::swap(&mut scratch.pts, &mut scratch.out);
    }
}

/// The silhouette image: 128 x 128 cells, white where a triangle covers the cell centre (row 0 at the top). The
/// triangles are given in image coordinates (x right, y down, 0..128).
///
/// This is the reference form of the coverage test; the scene draws [`silhouette_into`], which gives the same image
/// as `texels(&rasterize(tris))` (the test `direct_texels_equal_the_reference`).
pub fn rasterize(tris: &[[[f64; 2]; 3]]) -> Vec<bool> {
    let n = IMAGE_SIDE;
    let mut img = vec![false; n * n];
    for t in tris {
        let [p0, p1, p2] = *t;
        let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        let xs = [p0[0], p1[0], p2[0]];
        let ys = [p0[1], p1[1], p2[1]];
        let lo = |v: [f64; 3]| (v[0].min(v[1]).min(v[2]).floor().max(0.0)) as usize;
        let hi = |v: [f64; 3]| (v[0].max(v[1]).max(v[2]).ceil().min(n as f64)) as usize;
        let (x0, x1, y0, y1) = (lo(xs), hi(xs), lo(ys), hi(ys));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let e = |a: [f64; 2], b: [f64; 2]| {
                    ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) * area.signum()
                };
                if e(p0, p1) >= 0.0 && e(p1, p2) >= 0.0 && e(p2, p0) >= 0.0 {
                    img[y * n + x] = true;
                }
            }
        }
    }
    img
}

/// The image as `R5G6B5` texels (white silhouette on black).
pub fn texels(img: &[bool]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 * img.len());
    for &w in img {
        out.extend_from_slice(if w { &[0xff, 0xff] } else { &[0, 0] });
    }
    out
}

/// The texel of a covered cell and of an empty one (`R5G6B5`, little-endian): white and black.
const WHITE: [u8; 2] = [0xff, 0xff];

/// The silhouette image of [`rasterize`] written straight into `R5G6B5` texels (`out`: its old contents replaced, its
/// capacity kept; performance phase 2a). The coverage test per cell is the same expression on the same values: the
/// edge differences of a triangle and the row and column factors `(py − a_y)` and `(b_y − a_y)·(px − a_x)` are
/// computed once per triangle, row and column instead of once per cell, and a covered cell's texel is written
/// directly. So the image is byte for byte `texels(&rasterize(tris))` on every platform (no reordered expression,
/// rules R2 / R4).
pub fn silhouette_into(tris: &[[[f64; 2]; 3]], out: &mut Vec<u8>) {
    let n = IMAGE_SIDE;
    out.clear();
    out.resize(2 * n * n, 0);
    // Per column of the triangle's box, per edge: (b_y − a_y)·(px − a_x).
    let mut cols = [[0.0f64; 3]; IMAGE_SIDE];
    for t in tris {
        let [p0, p1, p2] = *t;
        let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        if area == 0.0 || !area.is_finite() {
            continue;
        }
        let xs = [p0[0], p1[0], p2[0]];
        let ys = [p0[1], p1[1], p2[1]];
        let lo = |v: [f64; 3]| (v[0].min(v[1]).min(v[2]).floor().max(0.0)) as usize;
        let hi = |v: [f64; 3]| (v[0].max(v[1]).max(v[2]).ceil().min(n as f64)) as usize;
        let (x0, x1, y0, y1) = (lo(xs), hi(xs), lo(ys), hi(ys));
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let sign = area.signum();
        // The edges p0 → p1, p1 → p2, p2 → p0: their start a and the differences b − a.
        let edges = [(p0, p1), (p1, p2), (p2, p0)];
        let starts = edges.map(|(a, _)| a);
        let dx = edges.map(|(a, b)| b[0] - a[0]);
        let dy = edges.map(|(a, b)| b[1] - a[1]);
        for (x, col) in (x0..x1).zip(cols.iter_mut()) {
            let px = x as f64 + 0.5;
            *col = std::array::from_fn(|k| dy[k] * (px - starts[k][0]));
        }
        for y in y0..y1 {
            let py = y as f64 + 0.5;
            let rows: [f64; 3] = std::array::from_fn(|k| dx[k] * (py - starts[k][1]));
            let line = &mut out[2 * (y * n + x0)..2 * (y * n + x1)];
            for (texel, col) in line.chunks_exact_mut(2).zip(&cols) {
                if (rows[0] - col[0]) * sign >= 0.0
                    && (rows[1] - col[1]) * sign >= 0.0
                    && (rows[2] - col[2]) * sign >= 0.0
                {
                    texel.copy_from_slice(&WHITE);
                }
            }
        }
    }
}
