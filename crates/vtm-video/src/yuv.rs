//! YUV 4:2:0 -> RGB, exactly per video spec §6, and the copy into the caller's surface.
//!
//! Every output channel is a sum of separately rounded integer terms: a floored luma term (0 below Y = 16) shared
//! by R, G and B, and chroma terms rounded toward zero; only the sum is clamped. The coefficients are the exact
//! decimals of §6.2, evaluated in exact integer arithmetic.

/// Surface format 3: 32-bit, bytes B, G, R, 0.
pub const SURFACE_32: u32 = 3;
/// Surface format 10: RGB565, little-endian words.
pub const SURFACE_565: u32 = 10;
/// The SDK's "copy all lines" flag.
pub const COPY_ALL: u32 = 0x8000_0000;

/// The precomputed integer terms of §6.2.
pub struct Terms {
    luma: [i32; 256],
    r_v: [i32; 256],
    g_u: [i32; 256],
    g_v: [i32; 256],
    b_u: [i32; 256],
}

impl Terms {
    pub fn new() -> Terms {
        let mut t = Terms {
            luma: [0; 256],
            r_v: [0; 256],
            g_u: [0; 256],
            g_v: [0; 256],
            b_u: [0; 256],
        };
        for x in 0..256i64 {
            let i = x as usize;
            // L(Y) = ⌊1.16438 · (Y − 16)⌋ for Y ≥ 16, else 0.
            t.luma[i] = if x >= 16 {
                (116_438 * (x - 16)).div_euclid(100_000) as i32
            } else {
                0
            };
            let c = x - 128;
            // Chroma terms: trunc(c · coefficient); Rust's integer division truncates toward zero.
            t.r_v[i] = (1_596 * c / 1_000) as i32;
            t.g_u[i] = (-3_918 * c / 10_000) as i32;
            t.g_v[i] = (-813 * c / 1_000) as i32;
            t.b_u[i] = (20_173 * c / 10_000) as i32;
        }
        t
    }

    /// (R, G, B) of one (Y, U, V) triple.
    #[inline]
    pub fn rgb(&self, y: u8, u: u8, v: u8) -> [u8; 3] {
        let l = self.luma[usize::from(y)];
        let c = |x: i32| x.clamp(0, 255) as u8;
        [
            c(l + self.r_v[usize::from(v)]),
            c(l + self.g_u[usize::from(u)] + self.g_v[usize::from(v)]),
            c(l + self.b_u[usize::from(u)]),
        ]
    }
}

impl Default for Terms {
    fn default() -> Self {
        Terms::new()
    }
}

/// The RGB565 word of an 8-bit colour: truncation of each channel.
#[inline]
pub fn rgb565(rgb: [u8; 3]) -> u16 {
    (u16::from(rgb[0] >> 3) << 11) | (u16::from(rgb[1] >> 2) << 5) | u16::from(rgb[2] >> 3)
}

/// A decoded picture: Y at full size, U and V at half size (rounded up).
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

impl Picture {
    pub fn chroma_width(&self) -> usize {
        self.width.div_ceil(2)
    }
}

/// Copy `pic` into `dest`: `pitch` bytes per row, `dest_height` rows, at (x, y), surface `flags & 0xF`.
/// Returns 1 when it copied, 0 (nothing written) for another surface format or a negative position. Rows written:
/// min(height, dest_height − y). The caller's buffer must hold every byte written.
#[allow(clippy::too_many_arguments)]
pub fn copy(
    terms: &Terms,
    pic: &Picture,
    dest: &mut [u8],
    pitch: usize,
    dest_height: usize,
    x: i64,
    y: i64,
    flags: u32,
) -> i32 {
    let surface = flags & 0xF;
    if (surface != SURFACE_32 && surface != SURFACE_565) || x < 0 || y < 0 {
        return 0;
    }
    let (x, y) = (x as usize, y as usize);
    let rows = pic.height.min(dest_height.saturating_sub(y));
    let bpp = if surface == SURFACE_32 { 4 } else { 2 };
    let cw = pic.chroma_width();
    for j in 0..rows {
        let start = (y + j) * pitch + x * bpp;
        let Some(line) = dest.get_mut(start..start + pic.width * bpp) else {
            break;
        };
        let yrow = &pic.y[j * pic.width..(j + 1) * pic.width];
        let urow = &pic.u[(j / 2) * cw..(j / 2) * cw + cw];
        let vrow = &pic.v[(j / 2) * cw..(j / 2) * cw + cw];
        if bpp == 4 {
            for (i, px) in line.chunks_exact_mut(4).enumerate() {
                let [r, g, b] = terms.rgb(yrow[i], urow[i / 2], vrow[i / 2]);
                px.copy_from_slice(&[b, g, r, 0]);
            }
        } else {
            for (i, px) in line.chunks_exact_mut(2).enumerate() {
                let w = rgb565(terms.rgb(yrow[i], urow[i / 2], vrow[i / 2]));
                px.copy_from_slice(&w.to_le_bytes());
            }
        }
    }
    1
}
