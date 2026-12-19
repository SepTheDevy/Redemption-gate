//! PNG files through the workspace `png` crate: writing an image, and reading one back with its header facts.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use crate::image::Img;

pub use png::Compression;

/// Writes `img` (1 channel: grey, 3: RGB, 4: RGBA; 8 bits per channel, not interlaced) to `path`. The file is
/// written under a temporary name next to it and renamed, so a half-written PNG never carries the final name.
pub fn write_png(path: &Path, img: &Img, compression: Compression) -> Result<(), String> {
    let color = match img.channels {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        4 => png::ColorType::Rgba,
        n => return Err(format!("cannot write a {n}-channel PNG")),
    };
    let width = u32::try_from(img.width).map_err(|_| "image too wide".to_string())?;
    let height = u32::try_from(img.height).map_err(|_| "image too high".to_string())?;
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let result = (|| -> Result<(), String> {
        let f = File::create(&part).map_err(|e| format!("create {}: {e}", part.display()))?;
        let mut enc = png::Encoder::new(BufWriter::new(f), width, height);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(compression);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.data).map_err(|e| e.to_string())?;
        w.finish().map_err(|e| e.to_string())?;
        std::fs::rename(&part, path).map_err(|e| format!("rename to {}: {e}", path.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// The header facts of a PNG that §5 rule 1 tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
    pub color: png::ColorType,
    pub depth: png::BitDepth,
    pub interlaced: bool,
}

impl PngInfo {
    /// §5 rule 1: 8 bits per channel, colour type RGB or RGBA, not interlaced.
    pub fn rule1(&self) -> bool {
        self.depth == png::BitDepth::Eight
            && matches!(self.color, png::ColorType::Rgb | png::ColorType::Rgba)
            && !self.interlaced
    }
}

/// Reads and fully decodes a PNG (every chunk and the whole image stream are checked by the decoder). The image is
/// returned only for 8-bit RGB and RGBA files (`None` otherwise).
pub fn read_png(path: &Path) -> Result<(PngInfo, Option<Img>), String> {
    let f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(BufReader::new(f))
        .read_info()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let i = reader.info();
    let info = PngInfo {
        width: i.width,
        height: i.height,
        color: i.color_type,
        depth: i.bit_depth,
        interlaced: i.interlaced,
    };
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| format!("{}: image too large", path.display()))?;
    let mut buf = vec![0u8; size];
    let out = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    buf.truncate(out.buffer_size());
    let channels = match (out.color_type, out.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return Ok((info, None)),
    };
    let (w, h) = (out.width as usize, out.height as usize);
    if buf.len() != w * h * channels {
        return Err(format!("{}: unexpected image data length", path.display()));
    }
    Ok((info, Some(Img::new(w, h, channels, buf))))
}
