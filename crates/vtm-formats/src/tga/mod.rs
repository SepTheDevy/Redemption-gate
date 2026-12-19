//! Targa images as the game uses them.
//!
//! * [`Header`]: the 18-byte header fields.
//! * [`decode_texture`]: the texture path: pixel reading, the target format of the texture mode and the
//!   alpha option, the truncating conversions, row order, size reduction and the mip chain with the
//!   2x2 box filter.
//! * [`decode_ui`]: the UI image path.
//! * [`decode_rgba`]: the file's image as 8-bit RGBA, rows top to bottom (the `rgba_sha256` decoding of
//!   loaded data §5.3).
//! * [`TextureCache`]: one image per requested name, built with the first request's options.
//! * [`summary`]: the `tga` loaded-data summary.

pub mod summary;

use std::collections::HashMap;
use std::sync::Arc;

/// The header length.
pub const HEADER_LEN: usize = 18;

/// The header fields (Truevision TGA 2.0 layout; §2 says which ones the game reads).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub id_length: u8,
    pub colormap_type: u8,
    pub image_type: u8,
    pub width: u16,
    pub height: u16,
    pub depth: u8,
    pub descriptor: u8,
}

impl Header {
    /// The header of a file, `None` when the file is shorter than the header.
    pub fn parse(b: &[u8]) -> Option<Header> {
        if b.len() < HEADER_LEN {
            return None;
        }
        Some(Header {
            id_length: b[0],
            colormap_type: b[1],
            image_type: b[2],
            width: u16::from_le_bytes([b[12], b[13]]),
            height: u16::from_le_bytes([b[14], b[15]]),
            depth: b[16],
            descriptor: b[17],
        })
    }

    /// Descriptor bit 5: the top row is stored first.
    pub fn top_first(&self) -> bool {
        self.descriptor & 0x20 != 0
    }

    /// Descriptor bit 4: the rightmost pixel of a row is stored first.
    pub fn right_first(&self) -> bool {
        self.descriptor & 0x10 != 0
    }

    /// The alpha-bit count of the descriptor (bits 0..3; ignored by the game).
    pub fn alpha_bits(&self) -> u8 {
        self.descriptor & 0x0f
    }

    /// Bytes per pixel group on the texture and UI paths: 3 for depth 24, 4 for every other depth.
    pub fn group_len(&self) -> usize {
        if self.depth == 24 { 3 } else { 4 }
    }

    /// Where the pixel data starts: after the header and the id field (a colour map is not skipped, §2).
    pub fn pixel_offset(&self) -> usize {
        HEADER_LEN + usize::from(self.id_length)
    }

    pub fn pixels(&self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }
}

/// Target pixel formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    Rgb565,
    Argb4444,
    Argb1555,
    Argb8888,
    Xrgb8888,
}

impl PixelFormat {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            PixelFormat::Rgb565 | PixelFormat::Argb4444 | PixelFormat::Argb1555 => 2,
            PixelFormat::Argb8888 | PixelFormat::Xrgb8888 => 4,
        }
    }

    /// The short names of the vector files: `565`, `4444`, `1555`, `8888`, `x888`.
    pub fn short_name(self) -> &'static str {
        match self {
            PixelFormat::Rgb565 => "565",
            PixelFormat::Argb4444 => "4444",
            PixelFormat::Argb1555 => "1555",
            PixelFormat::Argb8888 => "8888",
            PixelFormat::Xrgb8888 => "x888",
        }
    }

    /// True for the formats that give a material the derived *alpha* property.
    pub fn has_alpha_property(self) -> bool {
        matches!(self, PixelFormat::Argb4444 | PixelFormat::Argb8888)
    }

    /// Channel widths (alpha, red, green, blue) and shifts of the pixel word.
    fn layout(self) -> [(u32, u32); 4] {
        match self {
            PixelFormat::Rgb565 => [(0, 0), (5, 11), (6, 5), (5, 0)],
            PixelFormat::Argb4444 => [(4, 12), (4, 8), (4, 4), (4, 0)],
            PixelFormat::Argb1555 => [(1, 15), (5, 10), (5, 5), (5, 0)],
            PixelFormat::Argb8888 | PixelFormat::Xrgb8888 => [(8, 24), (8, 16), (8, 8), (8, 0)],
        }
    }

    /// One pixel from its 8-bit B, G, R, A values by the truncating conversions of §5.2.
    pub fn convert(self, bgra: [u8; 4]) -> u32 {
        let [b, g, r, a] = bgra.map(u32::from);
        match self {
            PixelFormat::Rgb565 => (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3),
            PixelFormat::Argb4444 => (a >> 4) << 12 | (r >> 4) << 8 | (g >> 4) << 4 | (b >> 4),
            PixelFormat::Argb1555 => (a >> 7) << 15 | (r >> 3) << 10 | (g >> 3) << 5 | (b >> 3),
            PixelFormat::Argb8888 | PixelFormat::Xrgb8888 => a << 24 | r << 16 | g << 8 | b,
        }
    }

    fn put(self, out: &mut Vec<u8>, word: u32) {
        match self.bytes_per_pixel() {
            2 => out.extend_from_slice(&(word as u16).to_le_bytes()),
            _ => out.extend_from_slice(&word.to_le_bytes()),
        }
    }

    fn get(self, data: &[u8], index: usize) -> u32 {
        match self.bytes_per_pixel() {
            2 => u32::from(u16::from_le_bytes([data[2 * index], data[2 * index + 1]])),
            _ => {
                let i = 4 * index;
                u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]])
            }
        }
    }
}

/// One image level: pixels row-major, row 0 first, in the §4.4 layout of its format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub format: PixelFormat,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Image {
    /// The image halved by the 2x2 box filter of §7.4: `floor(w/2)` × `floor(h/2)`, each output pixel the average of
    /// the source pixels with linear indices a, a+1, a+w, a+w+1 where a = k·(w + 2·floor(w/2)) + 2x (the drift of odd
    /// widths included). Channels average as floor((sum + 2) / 4) on their stored value; the ARGB1555 alpha bit is 1
    /// exactly when all four source bits are 1.
    pub fn halve(&self) -> Image {
        let (w, h) = (self.width, self.height);
        let (nw, nh) = (w / 2, h / 2);
        let f = self.format;
        let layout = f.layout();
        let mut data = Vec::with_capacity(nw * nh * f.bytes_per_pixel());
        for k in 0..nh {
            for x in 0..nw {
                let a = k * (w + 2 * nw) + 2 * x;
                let px = [a, a + 1, a + w, a + w + 1].map(|i| f.get(&self.data, i));
                let mut word = 0u32;
                for (ci, &(bits, shift)) in layout.iter().enumerate() {
                    if bits == 0 {
                        continue;
                    }
                    let mask = (1u32 << bits) - 1;
                    let ch = px.map(|p| (p >> shift) & mask);
                    let v = if ci == 0 && bits == 1 {
                        u32::from(ch.iter().all(|&c| c == 1))
                    } else {
                        (ch.iter().sum::<u32>() + 2) / 4
                    };
                    word |= v << shift;
                }
                f.put(&mut data, word);
            }
        }
        Image {
            format: f,
            width: nw,
            height: nh,
            data,
        }
    }
}

/// A texture: its levels, level 0 the largest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub format: PixelFormat,
    pub levels: Vec<Image>,
}

/// The texture mode of a session: 16-bit unless the game was started with `-32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextureMode {
    #[default]
    Bits16,
    Bits32,
}

/// The effective size-reduction and mip settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MipSettings {
    pub max_mip_size: usize,
    pub skip_mips: usize,
    pub max_mips: usize,
}

impl Default for MipSettings {
    /// The values of every detail preset and of the shipped `masquerade.ini`: 256, 0, 4.
    fn default() -> Self {
        MipSettings {
            max_mip_size: 256,
            skip_mips: 0,
            max_mips: 4,
        }
    }
}

/// The options of a texture-path request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TextureOptions {
    /// 4-bit alpha (else 1-bit alpha).
    pub alpha4: bool,
    /// No mip levels (and no size reduction).
    pub nomip: bool,
}

/// The pixel groups of a file in stored order as B, G, R, A: `width × height` groups of 3 bytes (depth 24,
/// A = 255) or 4 bytes (any other depth) after the header and the id field. A group for which fewer bytes remain is
/// not read: it and every later pixel repeat the previous group's bytes (zero bytes before the first group).
pub fn read_groups(bytes: &[u8], h: &Header) -> Vec<[u8; 4]> {
    let n = h.group_len();
    let mut pos = h.pixel_offset();
    let mut last = [0u8; 4];
    let mut out = Vec::with_capacity(h.pixels());
    for _ in 0..h.pixels() {
        if pos + n <= bytes.len() {
            let g = &bytes[pos..pos + n];
            last = [g[0], g[1], g[2], if n == 3 { 255 } else { g[3] }];
            pos += n;
        } else {
            pos = bytes.len();
        }
        out.push(last);
    }
    out
}

/// Converts groups (stored order) to a level of `format`, with the rows reversed when the file stores the top row
/// first.
fn convert_groups(groups: &[[u8; 4]], h: &Header, format: PixelFormat) -> Image {
    let (w, ht) = (usize::from(h.width), usize::from(h.height));
    let mut data = Vec::with_capacity(w * ht * format.bytes_per_pixel());
    for row in 0..ht {
        let src = if h.top_first() { ht - 1 - row } else { row };
        for g in &groups[src * w..(src + 1) * w] {
            format.put(&mut data, format.convert(*g));
        }
    }
    Image {
        format,
        width: w,
        height: ht,
        data,
    }
}

/// The texture-path format of a file.
pub fn texture_format(h: &Header, alpha4: bool, mode: TextureMode) -> PixelFormat {
    match (mode, h.depth == 24) {
        (TextureMode::Bits16, true) => PixelFormat::Rgb565,
        (TextureMode::Bits16, false) if alpha4 => PixelFormat::Argb4444,
        (TextureMode::Bits16, false) => PixelFormat::Argb1555,
        (TextureMode::Bits32, true) => PixelFormat::Xrgb8888,
        (TextureMode::Bits32, false) => PixelFormat::Argb8888,
    }
}

/// The number of mip levels of a `w × h` level 0: `min(maxMips, 1 + floor(log2(min(w, h))))`, at least 1.
pub fn mip_levels(w: usize, h: usize, max_mips: usize) -> usize {
    let side = w.min(h);
    if side == 0 {
        return 1;
    }
    let log2 = (usize::BITS - 1 - side.leading_zeros()) as usize;
    (1 + log2).min(max_mips).max(1)
}

/// Decodes a file on the texture path: `None` when the file is shorter than its header.
pub fn decode_texture(
    bytes: &[u8],
    opts: TextureOptions,
    mode: TextureMode,
    settings: &MipSettings,
) -> Option<Texture> {
    let h = Header::parse(bytes)?;
    let format = texture_format(&h, opts.alpha4, mode);
    let mut level = convert_groups(&read_groups(bytes, &h), &h, format);
    if opts.nomip {
        return Some(Texture {
            format,
            levels: vec![level],
        });
    }
    // §7.2: halve until both sides are at most maxMipSize and skipMips halvings are done, or a side is below 2.
    let mut n = 0;
    while !(level.width <= settings.max_mip_size
        && level.height <= settings.max_mip_size
        && n >= settings.skip_mips)
    {
        if level.width < 2 || level.height < 2 {
            break;
        }
        level = level.halve();
        n += 1;
    }
    let count = mip_levels(level.width, level.height, settings.max_mips);
    let mut levels = vec![level];
    while levels.len() < count {
        let next = levels[levels.len() - 1].halve();
        levels.push(next);
    }
    Some(Texture { format, levels })
}

/// Decodes a file on the UI image path in the format the caller names: `None` for an image type other
/// than 2 or a file shorter than its header. A 32-bit file asked for as XRGB8888 (no pixels written by §4.3)
/// is decoded as ARGB8888 with the alpha byte forced to 255.
pub fn decode_ui(bytes: &[u8], format: PixelFormat) -> Option<Image> {
    let h = Header::parse(bytes)?;
    if h.image_type != 2 {
        return None;
    }
    let mut groups = read_groups(bytes, &h);
    if format == PixelFormat::Xrgb8888 {
        for g in &mut groups {
            g[3] = 255;
        }
    }
    Some(convert_groups(&groups, &h, format))
}

/// The file's image as 8-bit R, G, B, A, rows from top to bottom and pixels from left to right (the descriptor's
/// origin applied): 24-bit pixels get A = 255, 32-bit pixels keep their A, 8-bit grey (type 3) gives R = G = B = the
/// value and A = 255; other depths are read as 4-byte groups as on the texture path. Pixels for which the file holds
/// too few bytes repeat the previous pixel (as in §5.1).
pub fn decode_rgba(bytes: &[u8]) -> Option<(Header, Vec<u8>)> {
    let h = Header::parse(bytes)?;
    let (w, ht) = (usize::from(h.width), usize::from(h.height));
    let groups: Vec<[u8; 4]> = if h.image_type == 3 && h.depth == 8 {
        let mut pos = h.pixel_offset();
        let mut last = [0, 0, 0, 255];
        (0..h.pixels())
            .map(|_| {
                if let Some(&v) = bytes.get(pos) {
                    last = [v, v, v, 255];
                    pos += 1;
                }
                last
            })
            .collect()
    } else {
        read_groups(bytes, &h)
    };
    let mut out = Vec::with_capacity(w * ht * 4);
    for row in 0..ht {
        let src_row = if h.top_first() { row } else { ht - 1 - row };
        for col in 0..w {
            let src_col = if h.right_first() { w - 1 - col } else { col };
            let [b, g, r, a] = groups[src_row * w + src_col];
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    Some((h, out))
}

/// One texture-path image per requested name: names compared without regard to case, exactly as requested
/// (before `.tga` is appended); a later request gets the image as first built, whatever options it asks for. A
/// request whose file is missing (or shorter than a header) fails and caches nothing.
#[derive(Debug, Default)]
pub struct TextureCache {
    pub mode: TextureMode,
    pub settings: MipSettings,
    entries: HashMap<Vec<u8>, Arc<Texture>>,
}

impl TextureCache {
    pub fn new(mode: TextureMode, settings: MipSettings) -> TextureCache {
        TextureCache {
            mode,
            settings,
            entries: HashMap::new(),
        }
    }

    /// Requests `name` with `opts`; `load` reads the file (the request family "texture" of the lookup) when the name
    /// is not cached yet.
    pub fn request(
        &mut self,
        name: &[u8],
        opts: TextureOptions,
        load: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Option<Arc<Texture>> {
        let key = name.to_ascii_lowercase();
        if let Some(t) = self.entries.get(&key) {
            return Some(t.clone());
        }
        let bytes = load(name)?;
        let tex = Arc::new(decode_texture(&bytes, opts, self.mode, &self.settings)?);
        self.entries.insert(key, tex.clone());
        Some(tex)
    }

    /// The cached image of a name, if any.
    pub fn get(&self, name: &[u8]) -> Option<&Arc<Texture>> {
        self.entries.get(&name.to_ascii_lowercase())
    }
}
