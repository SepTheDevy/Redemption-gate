//! HD texture replacement.
//!
//! When play finds PNG or TGA files in the game folder's `HD` at startup ([`startup_folder`], §2), a material
//! texture whose file resolves to an archive member
//! under `3d/materials/` or `materials/` is replaced by the corresponding PNG or uncompressed TGA when it passes the
//! checks of §5. The original image is always built first (name cache, request options and pixel format exactly as
//! without this module); the replacement only changes the pixels handed to the device: the 32-bit counterpart of the
//! original format, the rows placed as the decoded original's, the mip chain of §8. Everything a material
//! derives from its image format stays derived from the original, because the material cache never sees the HD
//! image.
//!
//! Scenario runs stay unmodified. The campaign can explicitly test an installed HD pack.

use std::path::{Path, PathBuf};

use vtm_formats::archive::{Found, Resources};
use vtm_formats::tga::{Header, Image, PixelFormat, Texture};

/// The HD folder's name inside the game folder.
pub const DEFAULT_FOLDER: &str = "HD";

/// The key prefixes of the replaced members, lower case.
pub const KEY_PREFIXES: [&str; 2] = ["3d/materials/", "materials/"];

/// The largest side of an HD image.
pub const MAX_SIDE: u32 = 2048;

/// The scale exponents k an HD image may have.
pub const SCALE_EXPONENTS: std::ops::RangeInclusive<u32> = 1..=3;

/// §6, a top-row-first original (none ships): the spec says it "takes the PNG's rows in order". `tga use` §5.3
/// reverses such a file's rows when it is decoded, so its row 0 is the bottom row as a viewer shows it, the same as for
/// a bottom-row-first file; whether the spec means the decoded original's rows or the stored ones is question Q190.
/// Default: the spec as written (rows in order).
pub const TOP_FIRST_TAKES_PNG_ROWS_IN_ORDER: bool = true;

/// The HD folder of a session: fixed for the whole session once opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HdFolder {
    dir: PathBuf,
}

/// Why an HD file is not used; the text is the reason of the log line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    BadTga,
    /// Not a readable PNG.
    NotPng(String),
    /// Rule 1: not 8 bits per channel.
    BitDepth(u8),
    /// Rule 1: a colour type other than RGB and RGBA.
    ColourType(String),
    /// Rule 1: interlaced.
    Interlaced,
    /// Rule 2: the sides are not W·2^k × H·2^k for one k in 1..3.
    Sides {
        hd: (u32, u32),
        original: (u32, u32),
    },
    /// Rule 2: a side above 2048.
    TooLarge {
        hd: (u32, u32),
    },
    /// Rule 3: the original request reduces the image.
    Reduced,
}

impl std::fmt::Display for Reject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reject::BadTga => write!(f, "invalid, truncated or unsupported HD TGA"),
            Reject::NotPng(e) => write!(f, "not a readable PNG ({e})"),
            Reject::BitDepth(b) => write!(f, "{b} bits per channel, not 8"),
            Reject::ColourType(c) => write!(f, "colour type {c}, not RGB or RGBA"),
            Reject::Interlaced => write!(f, "interlaced"),
            Reject::Sides { hd, original } => write!(
                f,
                "{}x{} is not 2x, 4x or 8x the original {}x{}",
                hd.0, hd.1, original.0, original.1
            ),
            Reject::TooLarge { hd } => write!(f, "{}x{} has a side above {MAX_SIDE}", hd.0, hd.1),
            Reject::Reduced => write!(f, "the original request reduces the image"),
        }
    }
}

/// The key of an archive member: its stored path in lower case with `\` turned into `/`; `None` for a member
/// outside the replaced directories, a name that is not text, or one with an empty, `.` or `..` component (it
/// could name a file outside the HD folder).
pub fn key(member_name: &[u8]) -> Option<String> {
    let name = std::str::from_utf8(member_name).ok()?;
    let key: String = name
        .chars()
        .map(|c| {
            if c == '\\' {
                '/'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    if !KEY_PREFIXES.iter().any(|p| key.starts_with(p)) {
        return None;
    }
    if key
        .split('/')
        .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return None;
    }
    Some(key)
}

/// The key of a resolved texture file: the archive member a lookup found, `None` for a loose file or a
/// member outside the replaced directories.
pub fn found_key(res: &Resources, found: &Found) -> Option<String> {
    let Found::Member { index, .. } = found else {
        return None;
    };
    let entry = res.archive_of(found)?.archive.entries().get(*index)?;
    key(&entry.name)
}

/// The HD file name of a key: the key with its extension replaced by `.png` (added when the last component has
/// no extension).
pub fn file_name(key: &str) -> String {
    let stem_end = match key.rfind('.') {
        Some(dot) if !key[dot..].contains('/') => dot,
        _ => key.len(),
    };
    format!("{}.png", &key[..stem_end])
}

/// What a `vtm play` session finds in its HD folder at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Startup {
    /// The folder holds at least one PNG or TGA file.
    On(PathBuf),
    /// No HD folder: off, silently (the normal case).
    Missing,
    /// The folder holds no `.png` file: off.
    NoPng,
    /// The folder cannot be read (or is not a directory): off; the text is the reason.
    Unreadable(String),
}

/// The HD folder is active when it holds at least one PNG or TGA file
/// at any depth. The search stops at the first one. The extension is compared without regard to case; files reached
/// through symbolic links count, but linked subdirectories are not entered (no loops; Q700). A subdirectory that
/// cannot be read is skipped.
pub fn startup(dir: &Path) -> Startup {
    match std::fs::metadata(dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Startup::Unreadable("not a directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Startup::Missing,
        Err(e) => return Startup::Unreadable(e.to_string()),
    }
    let mut pending = vec![dir.to_path_buf()];
    let mut top = true;
    while let Some(d) = pending.pop() {
        let entries = match std::fs::read_dir(&d) {
            Ok(entries) => entries,
            Err(e) if top => return Startup::Unreadable(e.to_string()),
            Err(_) => continue,
        };
        top = false;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            let supported = path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("png") || x.eq_ignore_ascii_case("tga"));
            if supported && std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                return Startup::On(dir.to_path_buf());
            }
        }
    }
    Startup::NoPng
}

/// A session uses `<game folder>/HD` when [`startup`] finds a supported file, else `None`
/// (off). A missing folder is silent. An empty or unreadable folder gives one log line. The line of
/// a used folder is [`HdFolder::open`]'s. `vtm run` and test mode never call this.
pub fn startup_folder(game: &Path) -> Option<PathBuf> {
    let dir = game.join(DEFAULT_FOLDER);
    match startup(&dir) {
        Startup::On(dir) => Some(dir),
        Startup::Missing => None,
        Startup::NoPng => {
            log::info!("HD textures off: {} holds no PNG or TGA", dir.display());
            None
        }
        Startup::Unreadable(e) => {
            log::warn!("HD textures off: {}: {e}", dir.display());
            None
        }
    }
}

impl HdFolder {
    /// The HD folder at `dir`: `None`, with one log line, when it is missing or cannot be read.
    pub fn open(dir: &Path) -> Option<HdFolder> {
        match std::fs::read_dir(dir) {
            Ok(_) => {
                log::info!("HD textures from {}", dir.display());
                Some(HdFolder {
                    dir: dir.to_path_buf(),
                })
            }
            Err(e) => {
                log::warn!("HD textures off: {}: {e}", dir.display());
                None
            }
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The HD file of a key.
    pub fn path(&self, key: &str) -> PathBuf {
        let mut p = self.dir.clone();
        p.extend(file_name(key).split('/'));
        p
    }

    /// The replacement of an original texture, or `None` to keep the original: no HD file (silently), or a
    /// file that fails §5 (one log line naming the key and the reason). `header` is the original file's header,
    /// `original` the texture as built from it, `nomip` the request's no-mip option.
    pub fn texture(
        &self,
        key: &str,
        header: &Header,
        original: &Texture,
        nomip: bool,
    ) -> Option<Texture> {
        let png = self.path(key);
        for path in [&png, &png.with_extension("tga")] {
            let bytes = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    log::warn!("HD texture {}: {e}", path.display());
                    continue;
                }
            };
            let result = if path == &png {
                replacement(&bytes, header, original, nomip)
            } else {
                tga_replacement(&bytes, header, original, nomip)
            };
            match result {
                Ok(tex) => {
                    let top = &tex.levels[0];
                    log::debug!(
                        "HD texture {key} {}x{} to {}x{} ({:?})",
                        header.width,
                        header.height,
                        top.width,
                        top.height,
                        tex.format
                    );
                    return Some(tex);
                }
                Err(r) => log::warn!("HD texture {}: {r}", path.display()),
            }
        }
        None
    }
}

/// A decoded HD image: 8-bit R, G, B, A, rows in the PNG's order (top row first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Png {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Reads a PNG and checks §5 rule 1 (8 bits per channel, RGB or RGBA, not interlaced). An RGB image gets A = 255.
pub fn read_png(bytes: &[u8]) -> Result<Png, Reject> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::IDENTITY);
    let mut r = dec.read_info().map_err(|e| Reject::NotPng(e.to_string()))?;
    let (width, height, depth, colour, interlaced) = {
        let i = r.info();
        (i.width, i.height, i.bit_depth, i.color_type, i.interlaced)
    };
    if depth != png::BitDepth::Eight {
        return Err(Reject::BitDepth(depth as u8));
    }
    if !matches!(colour, png::ColorType::Rgb | png::ColorType::Rgba) {
        return Err(Reject::ColourType(format!("{colour:?}")));
    }
    if interlaced {
        return Err(Reject::Interlaced);
    }
    let size = r
        .output_buffer_size()
        .ok_or_else(|| Reject::NotPng("image too large".into()))?;
    let mut buf = vec![0; size];
    let info = r
        .next_frame(&mut buf)
        .map_err(|e| Reject::NotPng(e.to_string()))?;
    buf.truncate(info.buffer_size());
    let rgba = match colour {
        png::ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => buf,
    };
    Ok(Png {
        width,
        height,
        rgba,
    })
}

/// §5 rule 2: the k of an HD image of `hd` sides over an original of `original` sides.
pub fn scale_exponent(hd: (u32, u32), original: (u32, u32)) -> Result<u32, Reject> {
    if hd.0 > MAX_SIDE || hd.1 > MAX_SIDE {
        return Err(Reject::TooLarge { hd });
    }
    SCALE_EXPONENTS
        .clone()
        .find(|&k| {
            u64::from(hd.0) == u64::from(original.0) << k
                && u64::from(hd.1) == u64::from(original.1) << k
        })
        .ok_or(Reject::Sides { hd, original })
}

/// The HD upload format of an original format.
pub fn upload_format(original: PixelFormat) -> PixelFormat {
    match original {
        PixelFormat::Rgb565 | PixelFormat::Xrgb8888 => PixelFormat::Xrgb8888,
        PixelFormat::Argb4444 | PixelFormat::Argb8888 | PixelFormat::Argb1555 => {
            PixelFormat::Argb8888
        }
    }
}

/// The HD alpha of a PNG alpha value for an original format.
pub fn hd_alpha(original: PixelFormat, png_alpha: u8) -> u8 {
    match original {
        PixelFormat::Rgb565 | PixelFormat::Xrgb8888 => 255,
        PixelFormat::Argb4444 | PixelFormat::Argb8888 => png_alpha,
        PixelFormat::Argb1555 => {
            if png_alpha >= 128 {
                255
            } else {
                0
            }
        }
    }
}

/// The HD texture of a PNG file for an original, or the reason it is not used.
pub fn replacement(
    bytes: &[u8],
    header: &Header,
    original: &Texture,
    nomip: bool,
) -> Result<Texture, Reject> {
    let png = read_png(bytes)?;
    let sides = (u32::from(header.width), u32::from(header.height));
    let k = scale_exponent((png.width, png.height), sides)?;
    build_texture(&png, k, header, original, nomip)
}

/// Read the supplied TGA directly. Validate sizes before decoding because
/// the original game's decoder tolerates truncated data. In this pack some
/// small images use a 16x scale. PNG compatibility rules are unchanged.
pub fn tga_replacement(
    bytes: &[u8],
    header: &Header,
    original: &Texture,
    nomip: bool,
) -> Result<Texture, Reject> {
    let h = Header::parse(bytes).ok_or(Reject::BadTga)?;
    let size = (u32::from(h.width), u32::from(h.height));
    if h.colormap_type != 0
        || !matches!((h.image_type, h.depth), (2, 24 | 32) | (3, 8))
        || size.0 == 0
        || size.1 == 0
        || size.0.max(size.1) > MAX_SIDE
        || bytes.len() < h.pixel_offset() + h.pixels() * usize::from(h.depth / 8)
    {
        return Err(Reject::BadTga);
    }
    let sides = (u32::from(header.width), u32::from(header.height));
    let k = if size == (sides.0 * 16, sides.1 * 16) {
        4
    } else {
        scale_exponent(size, sides)?
    };
    let (_, rgba) = vtm_formats::tga::decode_rgba(bytes).ok_or(Reject::BadTga)?;
    let pixels = Png {
        width: size.0,
        height: size.1,
        rgba,
    };
    build_texture(&pixels, k, header, original, nomip)
}

fn build_texture(
    png: &Png,
    k: u32,
    header: &Header,
    original: &Texture,
    nomip: bool,
) -> Result<Texture, Reject> {
    // Rule 3: level 0 of the original has the file's sides unless §7.2 halved it.
    let level0 = original.levels.first().ok_or(Reject::Reduced)?;
    if (level0.width, level0.height) != (usize::from(header.width), usize::from(header.height)) {
        return Err(Reject::Reduced);
    }
    let format = upload_format(original.format);
    let level = hd_level(png, original.format, header.top_first());
    let count = if nomip {
        1
    } else {
        original.levels.len() + k as usize
    };
    let mut levels = vec![level];
    while levels.len() < count {
        let next = levels[levels.len() - 1].halve();
        levels.push(next);
    }
    Ok(Texture { format, levels })
}

/// Level 0 of an HD texture: the PNG's rows placed as the decoded original's (for a bottom-row-first
/// original the PNG's last row is row 0), each pixel in the upload format's §4.4 layout (bytes B, G, R, A) with the
/// alpha of the §7 table.
pub fn hd_level(png: &Png, original: PixelFormat, top_first: bool) -> Image {
    let (w, h) = (png.width as usize, png.height as usize);
    let format = upload_format(original);
    let mut data = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        let src = if top_first && TOP_FIRST_TAKES_PNG_ROWS_IN_ORDER {
            row
        } else {
            h - 1 - row
        };
        for p in png.rgba[src * w * 4..(src + 1) * w * 4].chunks_exact(4) {
            data.extend_from_slice(&[p[2], p[1], p[0], hd_alpha(original, p[3])]);
        }
    }
    Image {
        format,
        width: w,
        height: h,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_formats::tga::{MipSettings, TextureMode, TextureOptions, decode_texture};

    fn image(side: u8, depth: u8, origin: u8) -> Vec<u8> {
        let mut bytes = vec![0; 18];
        bytes[2] = if depth == 8 { 3 } else { 2 };
        bytes[12] = side;
        bytes[14] = side;
        bytes[16] = depth;
        bytes[17] = origin;
        bytes.resize(18 + (side as usize).pow(2) * usize::from(depth / 8), 37);
        bytes
    }

    fn original(bytes: &[u8]) -> (Header, Texture) {
        let h = Header::parse(bytes).unwrap();
        let texture = decode_texture(
            bytes,
            TextureOptions::default(),
            TextureMode::Bits16,
            &MipSettings::default(),
        )
        .unwrap();
        (h, texture)
    }

    #[test]
    fn tga_origins_alpha_and_mips() {
        let (h, mut tex) = original(&image(1, 32, 8));
        tex.format = PixelFormat::Argb4444;
        let mut bytes = image(2, 32, 40);
        bytes[18..].copy_from_slice(&[
            11, 12, 13, 14, 21, 22, 23, 24, 31, 32, 33, 34, 41, 42, 43, 44,
        ]);
        let result = tga_replacement(&bytes, &h, &tex, false).unwrap();
        assert_eq!(result.format, PixelFormat::Argb8888);
        assert_eq!(result.levels.len(), 2);
        assert_eq!(
            result.levels[0].data,
            [
                31, 32, 33, 34, 41, 42, 43, 44, 11, 12, 13, 14, 21, 22, 23, 24
            ]
        );
        assert_eq!(result.levels[1].width, 1);
        bytes[17] = 8;
        tex.format = PixelFormat::Argb1555;
        bytes[25] = 128;
        let level = tga_replacement(&bytes, &h, &tex, true).unwrap();
        assert_eq!(level.levels.len(), 1);
        assert_eq!(
            &level.levels[0].data[..8],
            &[11, 12, 13, 0, 21, 22, 23, 255]
        );
    }

    #[test]
    fn tga_sixteen_times_and_grayscale() {
        let (h, tex) = original(&image(1, 24, 0));
        let result = tga_replacement(&image(16, 8, 32), &h, &tex, false).unwrap();
        assert_eq!(result.levels.len(), 5);
        assert_eq!(result.levels[0].width, 16);
        assert_eq!(&result.levels[0].data[..4], &[37, 37, 37, 255]);
        assert_eq!(result.levels[4].width, 1);
    }

    #[test]
    fn tga_rejects_bad_headers_scales_and_short_pixels() {
        let (h, tex) = original(&image(1, 24, 0));
        let mut bytes = image(2, 24, 32);
        for bad in [&bytes[..15], &bytes[..bytes.len() - 1]] {
            assert!(matches!(
                tga_replacement(bad, &h, &tex, false),
                Err(Reject::BadTga)
            ));
        }
        bytes[2] = 10;
        assert!(matches!(
            tga_replacement(&bytes, &h, &tex, false),
            Err(Reject::BadTga)
        ));
        assert!(matches!(
            tga_replacement(&image(3, 24, 0), &h, &tex, false),
            Err(Reject::Sides { .. })
        ));
    }

    #[test]
    #[ignore = "Requires the local Neural Redemption v1.0 pack and game archives in VTM_DATA"]
    fn neural_redemption_pack() {
        let game = PathBuf::from(std::env::var_os("VTM_DATA").unwrap());
        let installed = vtm_game::world::Install::open(&game).unwrap();
        let hd = HdFolder::open(&startup_folder(&game).unwrap()).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        let mut scales = [0; 5];
        for (_, mount) in installed.res.all_archives() {
            for (index, entry) in mount.archive.entries().iter().enumerate() {
                let Some(name) = key(&entry.name) else {
                    continue;
                };
                if !name.ends_with(".tga")
                    || !hd.dir().join(&name).is_file()
                    || !seen.insert(name.clone())
                {
                    continue;
                }
                let bytes = mount.archive.member_bytes(index).unwrap();
                let (h, tex) = original(&bytes);
                let full = hd
                    .texture(&name, &h, &tex, false)
                    .unwrap_or_else(|| panic!("Rejected {name}"));
                let first = &full.levels[0];
                let scale = first.width / usize::from(h.width);
                assert_eq!(first.height, usize::from(h.height) * scale, "{name}");
                let added = scale.ilog2() as usize;
                assert_eq!(full.levels.len(), tex.levels.len() + added, "{name}");
                assert_eq!(full.levels[added].width, tex.levels[0].width, "{name}");
                assert_eq!(first.data.len(), first.width * first.height * 4, "{name}");
                scales[added] += 1;
            }
        }
        assert_eq!(seen.len(), 3139);
        assert_eq!(scales, [0, 546, 1839, 749, 5]);
    }
}
