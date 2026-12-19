//! Lightmap upload and texel expansion.
//!
//! The level file stores each lightmap cell as an `R5G6B5` word. By default the renderer uploads the words
//! unchanged as an `R5G6B5` texture: no conversion and no rounding. Where a cell's colour is needed as 8-bit channels
//! (sampling, or a device that keeps lightmaps in an 8-bit-per-channel format) the fields expand by bit replication,
//! `R = 8r + ⌊r/4⌋`, `G = 4g + ⌊g/16⌋`, `B = 8b + ⌊b/4⌋`, alpha 255; scaling and rounding MUST NOT be used.

use vtm_formats::world::nil::Lightmap;

use crate::device::{DeviceError, Rect, RenderDevice, TexelFormat, TextureDesc, TextureId};

/// The 5-, 6- and 5-bit fields (r, g, b) of a cell: red bits 15–11, green 10–5, blue 4–0.
pub fn fields(cell: u16) -> (u8, u8, u8) {
    (
        (cell >> 11) as u8,
        ((cell >> 5) & 0x3f) as u8,
        (cell & 0x1f) as u8,
    )
}

/// The 8-bit RGBA expansion of a cell by bit replication.
pub fn expand(cell: u16) -> [u8; 4] {
    let (r, g, b) = fields(cell);
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
        255,
    ]
}

/// The bytes of an `R5G6B5` upload of the cells: each word unchanged, little-endian.
pub fn upload_bytes(cells: &[u16]) -> Vec<u8> {
    cells.iter().flat_map(|c| c.to_le_bytes()).collect()
}

/// Creates the lightmap texture `id` (`width` x `height`, one level, `R5G6B5`) and uploads the cells (rows top to
/// bottom) unchanged.
pub fn upload<D: RenderDevice + ?Sized>(
    device: &mut D,
    id: TextureId,
    width: u32,
    height: u32,
    cells: &[u16],
) -> Result<(), DeviceError> {
    device.create_texture(
        id,
        TextureDesc {
            width,
            height,
            levels: 1,
            format: TexelFormat::R5G6B5,
        },
    )?;
    device.upload_texture(
        id,
        0,
        Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        },
        &upload_bytes(cells),
    )
}

/// The constrained-smoothing passes of the deband.
const DEBAND_PASSES: usize = 3;
/// The radius in cells of each box blur of a deband pass (two blurs per axis and pass, about a Gaussian of σ 2.8).
const DEBAND_RADIUS: usize = 3;

/// The quantum of each channel in 8-bit units: 255 / 31 for the 5-bit red and blue fields, 255 / 63 for the 6-bit green.
const QUANTUM: [f32; 3] = [255.0 / 31.0, 255.0 / 63.0, 255.0 / 31.0];

/// The debanded cells of a lightmap, per cell (r, g, b) on the 0..255 scale: the
/// bit-replicated colour of each cell, smoothed in [`DEBAND_PASSES`] passes, each pass a blur followed by a clamp of
/// every channel to within half a quantum of the cell's own expanded value. A cell therefore never moves by more than
/// half a quantum (so an edge larger than one quantum, a baked shadow, stays where and as sharp as it is), and the
/// steps of a smooth gradient become a ramp.
fn deband(width: usize, height: usize, cells: &[u16]) -> Vec<[f32; 3]> {
    let n = width * height;
    assert_eq!(cells.len(), n, "lightmap cells");
    let base: Vec<[f32; 3]> = cells
        .iter()
        .map(|&c| {
            let e = expand(c);
            [f32::from(e[0]), f32::from(e[1]), f32::from(e[2])]
        })
        .collect();
    let mut cur = base.clone();
    let mut tmp = vec![[0.0f32; 3]; n];
    for _ in 0..DEBAND_PASSES {
        for _ in 0..2 {
            box_blur(cells, &cur, &mut tmp, width, height, true);
            box_blur(cells, &tmp, &mut cur, width, height, false);
        }
        for (v, b) in cur.iter_mut().zip(&base) {
            for c in 0..3 {
                let h = QUANTUM[c] * 0.5;
                v[c] = v[c].clamp((b[c] - h).max(0.0), (b[c] + h).min(255.0));
            }
        }
    }
    cur
}

/// One RGB565 step in red or blue can be two steps in green on a neutral ramp.
/// Split the blur at larger jumps in *any* channel, using the original words
/// throughout so a later pass cannot move a shadow or recolour either side.
fn hard_edge(a: u16, b: u16) -> bool {
    let (r, g, b1) = fields(a);
    let (s, h, b2) = fields(b);
    r.abs_diff(s) > 1 || g.abs_diff(h) > 2 || b1.abs_diff(b2) > 1
}

/// Separable box filter with the same clamp rule at map and shadow edges.
fn box_blur(
    cells: &[u16],
    src: &[[f32; 3]],
    dst: &mut [[f32; 3]],
    w: usize,
    h: usize,
    horizontal: bool,
) {
    let r = DEBAND_RADIUS as isize;
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: usize| {
        if horizontal {
            line * w + i
        } else {
            i * w + line
        }
    };
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut start = 0;
        while start < len {
            let mut end = start + 1;
            while end < len && !hard_edge(cells[at(line, end - 1)], cells[at(line, end)]) {
                end += 1;
            }
            if end == start + 1 {
                let i = at(line, start);
                dst[i] = src[i];
            } else {
                let tap =
                    |i: isize| src[at(line, i.clamp(start as isize, end as isize - 1) as usize)];
                let mut sum = [0.0f32; 3];
                for i in -r..=r {
                    let t = tap(start as isize + i);
                    for c in 0..3 {
                        sum[c] += t[c];
                    }
                }
                for i in start..end {
                    dst[at(line, i)] = sum.map(|v| v * norm);
                    let (add, sub) = (tap(i as isize + r + 1), tap(i as isize - r));
                    for c in 0..3 {
                        sum[c] += add[c] - sub[c];
                    }
                }
            }
            start = end;
        }
    }
}

/// The Catmull-Rom weights of the four taps around a sample at fraction `t` (0..1) past the second tap.
fn catmull_rom(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ]
}

/// The source position of output texel `o` of an upsampling by `k`, texel centres aligned: the integer tap left
/// of it and the fraction past that tap.
fn source_pos(o: usize, k: usize) -> (isize, f32) {
    let x = (o as f32 + 0.5) / k as f32 - 0.5;
    let i = x.floor();
    (i as isize, x - i)
}

/// An enhanced lightmap: the debanded cells ([`deband`]) upsampled by `k` on each side
/// with Catmull-Rom, texel centres aligned so that the normalised lightmap coordinates of the level (`nil` §6.4,
/// 0 ≤ u, v < 1) address the same places, edges clamped; every output channel is clamped to the range of the 2 × 2
/// cells around it (no overshoot halo at a sharp edge) and rounded to 8 bits. Returns the `X8R8G8B8` bytes (B, G, R, X;
/// rows top to bottom) of the `width·k` × `height·k` texture.
fn enhance(width: usize, height: usize, cells: &[u16], k: usize) -> Vec<u8> {
    let src = deband(width, height, cells);
    if k == 1 {
        return src
            .into_iter()
            .flat_map(|[r, g, b]| [b.round() as u8, g.round() as u8, r.round() as u8, 255])
            .collect();
    }
    let (ow, oh) = (width * k, height * k);
    let tap = |x: isize, y: isize| {
        src[y.clamp(0, height as isize - 1) as usize * width
            + x.clamp(0, width as isize - 1) as usize]
    };
    let xs: Vec<(isize, [f32; 4])> = (0..ow)
        .map(|o| {
            let (i, t) = source_pos(o, k);
            (i, catmull_rom(t))
        })
        .collect();
    // Horizontal pass: `oh` stays the source height.
    let mut rows = vec![[0.0f32; 3]; ow * height];
    for y in 0..height {
        for (ox, (i, wt)) in xs.iter().enumerate() {
            let mut v = [0.0f32; 3];
            for (j, w) in wt.iter().enumerate() {
                let t = tap(i + j as isize - 1, y as isize);
                for c in 0..3 {
                    v[c] += w * t[c];
                }
            }
            rows[y * ow + ox] = v;
        }
    }
    let mut out = Vec::with_capacity(ow * oh * 4);
    for oy in 0..oh {
        let (iy, ty) = source_pos(oy, k);
        let wy = catmull_rom(ty);
        for (ox, (ix, _)) in xs.iter().enumerate() {
            let mut v = [0.0f32; 3];
            for (j, w) in wy.iter().enumerate() {
                let r = (iy + j as isize - 1).clamp(0, height as isize - 1) as usize;
                let t = rows[r * ow + ox];
                for c in 0..3 {
                    v[c] += w * t[c];
                }
            }
            let corners = [
                tap(*ix, iy),
                tap(ix + 1, iy),
                tap(*ix, iy + 1),
                tap(ix + 1, iy + 1),
            ];
            let mut px = [0u8; 3];
            for c in 0..3 {
                let lo = corners.iter().map(|p| p[c]).fold(f32::INFINITY, f32::min);
                let hi = corners
                    .iter()
                    .map(|p| p[c])
                    .fold(f32::NEG_INFINITY, f32::max);
                px[c] = v[c].clamp(lo, hi).round().clamp(0.0, 255.0) as u8;
            }
            out.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    out
}

/// A complete, validated upload. Never submit an empty buffer after a failed job.
pub struct Enhanced {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

impl Enhanced {
    fn prepare(map: &Lightmap, k: usize) -> Option<Self> {
        let (w, h) = (usize::from(map.width), usize::from(map.height));
        // Bound temporary memory even for custom levels. The largest shipped
        // maps are 256². An oversized map can still use the original path.
        if w == 0
            || h == 0
            || w * h != map.cells.len()
            || w * h > 256 * 256
            || w * k > 2048
            || h * k > 2048
        {
            return None;
        }
        Some(Self {
            width: (w * k) as u32,
            height: (h * k) as u32,
            bytes: enhance(w, h, &map.cells, k),
        })
    }

    pub fn upload(&self, device: &mut dyn RenderDevice, id: TextureId) -> Result<(), DeviceError> {
        let (w, h) = (self.width, self.height);
        device.create_texture(
            id,
            TextureDesc {
                width: w,
                height: h,
                levels: 1,
                format: TexelFormat::X8R8G8B8,
            },
        )?;
        if let Err(e) = device.upload_texture(id, 0, Rect { x: 0, y: 0, w, h }, &self.bytes) {
            device.release_texture(id);
            return Err(e);
        }
        Ok(())
    }
}

/// Process a bounded batch at a time. Upload on the render thread in file
/// order so texture IDs stay deterministic regardless of worker scheduling.
/// Missing entries fall back to ordinary on-demand uploads.
pub fn prepare_level(maps: &[Lightmap], step: u32, mut ready: impl FnMut(usize, Enhanced)) {
    let k = match step {
        1 => 1,
        2 => 2,
        3 => 4,
        _ => return,
    };
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    for (batch, chunk) in maps.chunks(workers).enumerate() {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = chunk
                .iter()
                .map(|map| {
                    if chunk.len() == 1 {
                        return None;
                    }
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || Enhanced::prepare(map, k))
                        .ok()
                })
                .collect();
            for (i, job) in jobs.into_iter().enumerate() {
                let index = batch * workers + i;
                let image = match job {
                    Some(handle) => handle.join().unwrap_or_else(|_| {
                        log::warn!("lightmap {index}: enhancement worker failed");
                        None
                    }),
                    None => Enhanced::prepare(&chunk[i], k),
                };
                if let Some(image) = image {
                    ready(index, image);
                }
            }
        });
    }
}
