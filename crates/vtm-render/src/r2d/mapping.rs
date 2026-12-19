//! Layout space -> virtual screen -> output pixels.

/// Width of the layout space and of the virtual screen.
pub const VIRTUAL_W: i32 = 640;
/// Height of the layout space and of the virtual screen.
pub const VIRTUAL_H: i32 = 480;

/// A rectangle on the virtual screen (origin top left, y down): left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl VRect {
    /// The rectangle covered by a layout-space area at `(x, y)` (bottom left, y up) of size `w × h`.
    pub fn from_layout(x: f32, y: f32, w: f32, h: f32) -> VRect {
        let top_y = VIRTUAL_H as f32;
        VRect {
            left: x,
            right: x + w,
            top: top_y - (y + h),
            bottom: top_y - y,
        }
    }

    /// The rectangle moved by `(dx, dy)` in layout space (y up).
    pub fn moved_layout(self, dx: f32, dy: f32) -> VRect {
        VRect {
            left: self.left + dx,
            right: self.right + dx,
            top: self.top - dy,
            bottom: self.bottom - dy,
        }
    }
}

/// Whether a vertex position gets the half-pixel shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// x = round32(round32(X · sx) − 0.5): every UI quad but the power icons.
    HalfPixel,
    /// x = round32(X · sx): the icons of active powers (the exception of §3.2).
    None,
}

/// The output size and its two scale factors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub sx: f32,
    pub sy: f32,
}

impl Output {
    /// sx = W · r640, sy = H · r480, with r640, r480 and both products rounded to single precision. No letterbox and
    /// no aspect correction.
    pub fn new(width: u32, height: u32) -> Output {
        let r640 = 1.0f32 / VIRTUAL_W as f32;
        let r480 = 1.0f32 / VIRTUAL_H as f32;
        Output {
            width,
            height,
            sx: width as f32 * r640,
            sy: height as f32 * r480,
        }
    }

    /// The vertex position of virtual point `(x, y)`, each step rounded to single precision.
    pub fn vertex(&self, x: f32, y: f32, shift: Shift) -> [f32; 2] {
        let (vx, vy) = (x * self.sx, y * self.sy);
        match shift {
            Shift::HalfPixel => [vx - 0.5, vy - 0.5],
            Shift::None => [vx, vy],
        }
    }
}
