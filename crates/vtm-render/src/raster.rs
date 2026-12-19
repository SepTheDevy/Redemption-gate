//! Triangle setup on the CPU (ffp §4, §5.2, §10): vertex decoding, 1/256-pixel snapping, primitive assembly,
//! culling, attribute planes for perspective-correct interpolation, and the depth-bias offset. Also an exact
//! reference of the coverage rule (top-left rule on the snapped triangle) for tests.

use crate::device::{Cull, DrawCall, MAX_ACTIVE_STAGES, Primitive, Shade, VertexFormat};
use crate::fixed_function::{FfState, zbias_offset};

/// Sub-pixel grid of the vertex snap: 1/256 pixel.
pub const SNAP: f64 = 256.0;

/// One decoded vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    /// RGBA in 0..1.
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    /// (u, v) of the coordinate set each active stage reads.
    pub uv: [[f32; 2]; MAX_ACTIVE_STAGES],
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    b.get(o..o + 4)
        .map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .unwrap_or(0.0)
}

fn color_at(b: &[u8], o: usize) -> [f32; 4] {
    let w = b
        .get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .unwrap_or(0);
    crate::device::Argb::from_word(w).to_rgba()
}

/// Where the fields of a draw's vertices lie (byte offsets within a vertex), computed once per draw from its format
/// and the stages' coordinate-set indices, so that decoding a vertex needs no memory of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexLayout {
    rhw: bool,
    diffuse: Option<usize>,
    specular: Option<usize>,
    /// Per active stage: the offset of the coordinate set it reads and that set's number of floats; `None` when the
    /// vertex has no such set.
    uv: [Option<(usize, u8)>; MAX_ACTIVE_STAGES],
}

impl VertexLayout {
    /// The layout of `format` as the stages of `state` read it.
    pub fn new(format: &VertexFormat, state: &FfState) -> Self {
        let mut o = if format.xyzrhw { 16 } else { 12 };
        if format.normal {
            o += 12;
        }
        let diffuse = if format.diffuse {
            o += 4;
            Some(o - 4)
        } else {
            None
        };
        let specular = if format.specular {
            o += 4;
            Some(o - 4)
        } else {
            None
        };
        let mut uv = [None; MAX_ACTIVE_STAGES];
        for (s, slot) in uv.iter_mut().enumerate() {
            let set = state.stages[s].tex_coord_index as usize;
            let mut so = o;
            for (k, &n) in format.tex_sizes.iter().enumerate() {
                if k == set {
                    *slot = Some((so, n));
                    break;
                }
                so += 4 * usize::from(n);
            }
        }
        VertexLayout {
            rhw: format.xyzrhw,
            diffuse,
            specular,
            uv,
        }
    }
}

/// Decodes vertex `i` of a draw. Missing diffuse is white, missing specular RGB 0 with alpha 1 (ffp §6.1); a stage
/// reading a coordinate set the vertex does not have gets (0, 0).
pub fn decode_vertex(call: &DrawCall<'_>, state: &FfState, i: usize) -> Vertex {
    decode_vertex_in(call, &VertexLayout::new(call.format, state), i)
}

/// [`decode_vertex`] with the draw's layout computed beforehand ([`VertexLayout::new`]).
pub fn decode_vertex_in(call: &DrawCall<'_>, layout: &VertexLayout, i: usize) -> Vertex {
    let base = i * call.stride;
    let b = call.vertices;
    let x = f32_at(b, base);
    let y = f32_at(b, base + 4);
    let z = f32_at(b, base + 8);
    let rhw = if layout.rhw {
        f32_at(b, base + 12)
    } else {
        1.0
    };
    let diffuse = match layout.diffuse {
        Some(d) => color_at(b, base + d),
        None => [1.0; 4],
    };
    let specular = match layout.specular {
        Some(d) => color_at(b, base + d),
        None => [0.0, 0.0, 0.0, 1.0],
    };
    let mut uv = [[0.0f32; 2]; MAX_ACTIVE_STAGES];
    for (slot, set) in uv.iter_mut().zip(layout.uv) {
        if let Some((so, n)) = set {
            let so = base + so;
            let u = f32_at(b, so);
            let v = if n >= 2 { f32_at(b, so + 4) } else { 0.0 };
            *slot = [u, v];
        }
    }
    Vertex {
        x,
        y,
        z,
        rhw,
        diffuse,
        specular,
        uv,
    }
}

/// A position snapped to the 1/256 grid, in grid units.
pub fn snap(v: f32) -> i64 {
    let s = (f64::from(v) * SNAP).round();
    s.clamp(-(1i64 << 40) as f64, (1i64 << 40) as f64) as i64
}

/// The vertex triples of a primitive, in assembly order, with a flag for "winding reversed for culling" (the odd
/// triangles of a strip). Indexed draws take the vertices in index order first (ffp §4.2). As a list; the triangle
/// setup walks [`assemble_iter`] instead.
pub fn assemble(prim: Primitive, count: usize) -> Vec<AssembledTriangle> {
    assemble_iter(prim, count).collect()
}

/// One assembled triangle: its three vertex positions in the draw's order and the strip's "winding reversed" flag.
pub type AssembledTriangle = ([usize; 3], bool);

/// The triangle of each assembly step `t` of a primitive.
type AssemblyStep = fn(usize) -> AssembledTriangle;

/// The triples of [`assemble`], one by one (no list).
pub fn assemble_iter(
    prim: Primitive,
    count: usize,
) -> std::iter::Map<std::ops::Range<usize>, AssemblyStep> {
    let (n, tri): (usize, AssemblyStep) = match prim {
        Primitive::TriangleList => (count / 3, |t| ([3 * t, 3 * t + 1, 3 * t + 2], false)),
        Primitive::TriangleFan => (count.saturating_sub(2), |t| ([0, t + 1, t + 2], false)),
        Primitive::TriangleStrip => (count.saturating_sub(2), |t| ([t, t + 1, t + 2], t % 2 == 1)),
        Primitive::PointList | Primitive::LineList | Primitive::LineStrip => {
            (0, |_| ([0; 3], false))
        }
    };
    (0..n).map(tri)
}

/// Twice the signed area of a snapped triangle in grid units² (positive = clockwise on a y-down screen).
pub fn area2(p: &[[i64; 2]; 3]) -> i128 {
    let (x0, y0) = (i128::from(p[0][0]), i128::from(p[0][1]));
    let (x1, y1) = (i128::from(p[1][0]), i128::from(p[1][1]));
    let (x2, y2) = (i128::from(p[2][0]), i128::from(p[2][1]));
    (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)
}

/// Whether culling discards a triangle with signed area `a2` (after the strip flip).
pub fn culled(cull: Cull, a2: i128) -> bool {
    match cull {
        Cull::None => false,
        Cull::Cw => a2 > 0,
        Cull::Ccw => a2 < 0,
    }
}

/// Exact coverage of pixel (`px`, `py`) (centre at integer coordinates) by a snapped triangle (ffp §4.1).
pub fn covers(p: &[[i64; 2]; 3], px: i64, py: i64) -> bool {
    let a = area2(p);
    if a == 0 {
        return false;
    }
    // Clockwise order on the y-down screen.
    let v = if a > 0 {
        [p[0], p[1], p[2]]
    } else {
        [p[0], p[2], p[1]]
    };
    let c = [i128::from(px) * 256, i128::from(py) * 256];
    for e in 0..3 {
        let a0 = v[e];
        let b0 = v[(e + 1) % 3];
        let dx = i128::from(b0[0] - a0[0]);
        let dy = i128::from(b0[1] - a0[1]);
        let ef = dx * (c[1] - i128::from(a0[1])) - dy * (c[0] - i128::from(a0[0]));
        if ef < 0 {
            return false;
        }
        if ef == 0 {
            let top = dy == 0 && dx > 0;
            let left = dy < 0;
            if !(top || left) {
                return false;
            }
        }
    }
    true
}

/// Words per triangle record on the GPU.
pub const TRI_WORDS: usize = 10 + 3 * PLANES;
/// Attribute planes per triangle: rhw, z, diffuse RGBA·rhw, specular RGBA·rhw, (u·rhw, v·rhw) per active stage.
pub const PLANES: usize = 10 + 2 * MAX_ACTIVE_STAGES;

/// Words per triangle of the motion record (DLSS, `dlss` §5): the planes (c, A, B) of x′·w′·rhw, y′·w′·rhw
/// and w′·rhw, where x′, y′ are a vertex's previous screen position, w′ = 1 / rhw′ its previous homogeneous w and rhw
/// its current one, then a flag (1: the triangle has previous positions). The previous position at a pixel is the
/// quotient of the first two planes by the third: the previous homogeneous position interpolated perspective-correctly
/// (it is linear in the eye space of the current frame, where a screen position is not).
pub const MOTION_WORDS: usize = 10;

/// Memory the triangle setup reuses from draw to draw (kept by the device): the per-draw cache of decoded vertices.
/// Once it has grown to the largest draw, a draw allocates nothing.
#[derive(Debug, Default)]
pub struct SetupScratch {
    cache: Vec<Option<Vertex>>,
}

/// Builds the GPU records of a draw's triangles into `out` (`TRI_WORDS` words each, layout in `shaders.rs`);
/// returns the number of triangles added.
pub fn setup_draw(
    call: &DrawCall<'_>,
    state: &FfState,
    draw_id: u32,
    out: &mut Vec<u32>,
    scratch: &mut SetupScratch,
) -> usize {
    setup_draw_motion(call, state, draw_id, out, None, scratch)
}

/// The motion input and output of [`setup_draw_motion`]: the previous positions (x, y, rhw by vertex index, see
/// [`crate::device::RenderDevice::set_motion`]) and the records.
pub type MotionOut<'a> = (Option<&'a [[f32; 3]]>, &'a mut Vec<u32>);

/// [`setup_draw`] with the motion records of DLSS: with `motion` given, one record of [`MOTION_WORDS`] words is
/// appended to its vector for every triangle added, from the previous screen positions `prev` (by vertex index; a
/// triangle with a vertex beyond `prev`, or no `prev`, gets a record whose flag is 0: no motion). The triangle records
/// are the same as without it.
pub fn setup_draw_motion(
    call: &DrawCall<'_>,
    state: &FfState,
    draw_id: u32,
    out: &mut Vec<u32>,
    mut motion: Option<MotionOut<'_>>,
    scratch: &mut SetupScratch,
) -> usize {
    let n = match call.indices {
        Some(ix) => ix.len(),
        None => call.vertex_count,
    };
    let fetch = |k: usize| -> usize {
        match call.indices {
            Some(ix) => usize::from(ix[k]),
            None => k,
        }
    };
    let max_vertex = call.vertices.len() / call.stride.max(1);
    let layout = VertexLayout::new(call.format, state);
    let cache = &mut scratch.cache;
    cache.clear();
    cache.resize(max_vertex, None);
    let mut added = 0;
    for (tri, flip) in assemble_iter(call.primitive, n) {
        let mut v = [Vertex::default(); 3];
        let mut vis = [0usize; 3];
        let mut ok = true;
        for c in 0..3 {
            let vi = fetch(tri[c]);
            if vi >= max_vertex {
                ok = false;
                break;
            }
            vis[c] = vi;
            v[c] = *cache[vi].get_or_insert_with(|| decode_vertex_in(call, &layout, vi));
        }
        if !ok {
            continue;
        }
        let p = [0, 1, 2].map(|c| [snap(v[c].x), snap(v[c].y)]);
        let mut a2 = area2(&p);
        if a2 == 0 {
            continue;
        }
        if flip {
            a2 = -a2;
        }
        if culled(state.cull, a2) {
            continue;
        }
        push_triangle(&v, &p, state, draw_id, out);
        if let Some((prev, mout)) = motion.as_mut() {
            let pv = prev.and_then(|pr| {
                let a = pr.get(vis[0])?;
                let b = pr.get(vis[1])?;
                let c = pr.get(vis[2])?;
                Some([*a, *b, *c])
            });
            push_motion(&v, &p, pv, mout);
        }
        added += 1;
    }
    added
}

/// The motion record of a triangle (see [`MOTION_WORDS`]): planes of x′·w′·rhw, y′·w′·rhw and w′·rhw for the previous
/// positions (x′, y′, rhw′ = 1 / w′) of its vertices, over the same snapped positions as its attribute planes.
fn push_motion(
    v: &[Vertex; 3],
    p: &[[i64; 2]; 3],
    prev: Option<[[f32; 3]; 3]>,
    out: &mut Vec<u32>,
) {
    let Some(prev) =
        prev.filter(|q| q.iter().flatten().all(|c| c.is_finite()) && q.iter().all(|c| c[2] > 0.0))
    else {
        out.extend_from_slice(&[0; MOTION_WORDS]);
        return;
    };
    let pos = p.map(|q| [q[0] as f64 / SNAP, q[1] as f64 / SNAP]);
    let (x0, y0) = (pos[0][0], pos[0][1]);
    let (dx1, dy1) = (pos[1][0] - x0, pos[1][1] - y0);
    let (dx2, dy2) = (pos[2][0] - x0, pos[2][1] - y0);
    let det = dx1 * dy2 - dx2 * dy1;
    let plane = |a: [f64; 3]| -> [f64; 3] {
        let (d1, d2) = (a[1] - a[0], a[2] - a[0]);
        [
            a[0],
            (d1 * dy2 - d2 * dy1) / det,
            (d2 * dx1 - d1 * dx2) / det,
        ]
    };
    // w′·rhw per vertex: the previous homogeneous w over the current one (1 for a vertex at the same depth).
    let ww: [f64; 3] = std::array::from_fn(|k| f64::from(v[k].rhw) / f64::from(prev[k][2]));
    let px = plane(std::array::from_fn(|k| f64::from(prev[k][0]) * ww[k]));
    let py = plane(std::array::from_fn(|k| f64::from(prev[k][1]) * ww[k]));
    let pw = plane(ww);
    let f = |x: f64| (x as f32).to_bits();
    out.extend_from_slice(&[
        f(px[0]),
        f(px[1]),
        f(px[2]),
        f(py[0]),
        f(py[1]),
        f(py[2]),
        f(pw[0]),
        f(pw[1]),
        f(pw[2]),
        1,
    ]);
}

fn push_triangle(
    v: &[Vertex; 3],
    p: &[[i64; 2]; 3],
    state: &FfState,
    draw_id: u32,
    out: &mut Vec<u32>,
) {
    let pos = p.map(|q| [q[0] as f64 / SNAP, q[1] as f64 / SNAP]);
    let (x0, y0) = (pos[0][0], pos[0][1]);
    let (dx1, dy1) = (pos[1][0] - x0, pos[1][1] - y0);
    let (dx2, dy2) = (pos[2][0] - x0, pos[2][1] - y0);
    let det = dx1 * dy2 - dx2 * dy1;
    // Plane a = c + A·(x − x0) + B·(y − y0) through the three vertex values.
    let plane = |a: [f64; 3]| -> [f64; 3] {
        let (d1, d2) = (a[1] - a[0], a[2] - a[0]);
        [
            a[0],
            (d1 * dy2 - d2 * dy1) / det,
            (d2 * dx1 - d1 * dx2) / det,
        ]
    };
    let flat = state.shade == Shade::Flat;
    let rhw = v.map(|q| f64::from(q.rhw));
    let mut planes = [[0.0f64; 3]; PLANES];
    planes[0] = plane(rhw);
    let zp = plane(v.map(|q| f64::from(q.z)));
    planes[1] = zp;
    for ch in 0..4 {
        let vals: [f64; 3] = std::array::from_fn(|k| {
            let c = if flat {
                v[0].diffuse[ch]
            } else {
                v[k].diffuse[ch]
            };
            f64::from(c) * rhw[k]
        });
        planes[2 + ch] = plane(vals);
    }
    for ch in 0..4 {
        // FLAT keeps the first vertex's specular RGB; the specular alpha (fog factor) is still interpolated.
        let vals: [f64; 3] = std::array::from_fn(|k| {
            let c = if flat && ch < 3 {
                v[0].specular[ch]
            } else {
                v[k].specular[ch]
            };
            f64::from(c) * rhw[k]
        });
        planes[6 + ch] = plane(vals);
    }
    for s in 0..MAX_ACTIVE_STAGES {
        for ch in 0..2 {
            let vals: [f64; 3] = std::array::from_fn(|k| f64::from(v[k].uv[s][ch]) * rhw[k]);
            planes[10 + 2 * s + ch] = plane(vals);
        }
    }
    let slope = zp[1].abs().max(zp[2].abs());
    let bias = zbias_offset(state.z_bias, slope);

    let f = |x: f64| (x as f32).to_bits();
    for q in &pos {
        out.push(f(q[0]));
        out.push(f(q[1]));
    }
    out.push(f(x0));
    out.push(f(y0));
    out.push(draw_id);
    out.push(f(bias));
    for pl in &planes {
        out.extend(pl.iter().map(|&x| f(x)));
    }
    debug_assert_eq!(out.len() % TRI_WORDS, 0);
}
