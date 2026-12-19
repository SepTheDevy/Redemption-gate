//! The cursor quad.

use crate::device::Argb;

use super::mapping::{Shift, VIRTUAL_H, VIRTUAL_W, VRect};
use super::quad::{ImageId, UiQuad};

/// Where a cursor image's hot spot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotSpot {
    /// (0, 0).
    TopLeft,
    /// (w / 2, h / 2).
    Centre,
}

/// The hot spot of a shipped cursor by image name (`cursorDefault`, `cursorTalk.tga`, any case); `None` for a name
/// 2d does not list. The eight listed cursors are the only cursor images the game loads; the shipped
/// `cursorUse.tga` is never loaded and has no hot spot, so nothing may need it.
pub fn hot_spot_of(name: &str) -> Option<HotSpot> {
    let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = stem
        .rsplit_once('.')
        .map_or(stem, |(s, _)| s)
        .to_ascii_lowercase();
    match stem.as_str() {
        "cursordefault" | "cursorattack" | "cursorpickup" | "cursorscroll" => {
            Some(HotSpot::TopLeft)
        }
        "cursortalk" | "cursornegative" | "cursorselect" | "cursortarget" => Some(HotSpot::Centre),
        _ => None,
    }
}

impl HotSpot {
    /// (hx, hy) for a `w × h` image.
    pub fn offset(self, w: u32, h: u32) -> (i32, i32) {
        match self {
            HotSpot::TopLeft => (0, 0),
            HotSpot::Centre => ((w / 2) as i32, (h / 2) as i32),
        }
    }
}

/// The cursor position in virtual coordinates, limited to 0 .. 639 and 0 .. 479, starting at (320, 240).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
}

impl Default for CursorPos {
    fn default() -> Self {
        CursorPos { x: 320, y: 240 }
    }
}

impl CursorPos {
    /// A position limited to the virtual screen.
    pub fn clamped(x: i32, y: i32) -> CursorPos {
        CursorPos {
            x: x.clamp(0, VIRTUAL_W - 1),
            y: y.clamp(0, VIRTUAL_H - 1),
        }
    }
}

/// The cursor quad: the image `w × h` from (cx − hx, cy − hy) to (cx − hx + w, cy − hy + h) on the virtual screen
/// (y down), v = 0 at the bottom edge, diffuse white, mapped with the half-pixel shift.
pub fn cursor_quad(image: ImageId, size: (u32, u32), hot: (i32, i32), pos: CursorPos) -> UiQuad {
    let left = (pos.x - hot.0) as f32;
    let top = (pos.y - hot.1) as f32;
    UiQuad {
        image,
        rect: VRect {
            left,
            top,
            right: left + size.0 as f32,
            bottom: top + size.1 as f32,
        },
        u0: 0.0,
        u1: 1.0,
        v1: 1.0,
        diffuse: Argb::WHITE,
        shift: Shift::HalfPixel,
    }
}
