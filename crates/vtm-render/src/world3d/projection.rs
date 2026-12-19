//! World camera projection.
//!
//! A world point becomes eye coordinates through the camera frame, then a device vertex through the camera
//! rectangle's focal length and screen centre. The camera rectangle has single-precision edges that need not be
//! integers; the device viewport is its integer part. The focal length uses the game tangent of
//! `camera` §2.3. The projection matrix record follows the single-precision rules of §3.2 bit for bit;
//! the vertex arithmetic is `f64` on those single inputs.

use super::trig;

/// A camera rectangle in output pixels with single-precision edges: left `x0`, top `y0`, right `x1`, bottom `y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// The integer device viewport of a camera rectangle: origin and size in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceViewport {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The UI scale factors of an output size: `Ws` times the single nearest 1/640 and `Hs` times the single
/// nearest 1/480, each rounded to a single.
pub fn ui_scale(ws: u32, hs: u32) -> (f32, f32) {
    let one_640 = (1.0f64 / 640.0) as f32;
    let one_480 = (1.0f64 / 480.0) as f32;
    (
        (f64::from(ws as f32) * f64::from(one_640)) as f32,
        (f64::from(hs as f32) * f64::from(one_480)) as f32,
    )
}

/// The product of two singles rounded to a single.
fn mul32(a: f32, b: f32) -> f32 {
    (f64::from(a) * f64::from(b)) as f32
}

/// The world views and panels of §3.1's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// The world view over the full output.
    Full,
    /// The world view above the status bar (364/480 of the height).
    AboveStatusBar,
    /// The left half above the status bar (a pane covers the right half).
    LeftHalf,
    /// The right half above the status bar (a pane covers the left half).
    RightHalf,
    /// The status-bar portrait.
    Portrait,
    /// The pane character view.
    PaneCharacter,
}

impl CameraRect {
    /// A rectangle with integer origin and size.
    pub fn from_size(x0: u32, y0: u32, w: u32, h: u32) -> CameraRect {
        CameraRect {
            x0: x0 as f32,
            y0: y0 as f32,
            x1: (x0 + w) as f32,
            y1: (y0 + h) as f32,
        }
    }

    /// The camera rectangle of a view at output size `ws` x `hs`: the status-bar height is the single
    /// nearest 364/480 times `Hs`, the panels are their 640x480 rectangles times the UI scale factors, each edge
    /// rounded to a single.
    pub fn of_view(view: View, ws: u32, hs: u32) -> CameraRect {
        let (w, h) = (ws as f32, hs as f32);
        let bar = mul32((364.0f64 / 480.0) as f32, h);
        let (sx, sy) = ui_scale(ws, hs);
        let panel = |x0: f32, y0: f32, x1: f32, y1: f32| CameraRect {
            x0: mul32(x0, sx),
            y0: mul32(y0, sy),
            x1: mul32(x1, sx),
            y1: mul32(y1, sy),
        };
        let half = w / 2.0;
        match view {
            View::Full => CameraRect {
                x0: 0.0,
                y0: 0.0,
                x1: w,
                y1: h,
            },
            View::AboveStatusBar => CameraRect {
                x0: 0.0,
                y0: 0.0,
                x1: w,
                y1: bar,
            },
            View::LeftHalf => CameraRect {
                x0: 0.0,
                y0: 0.0,
                x1: half,
                y1: bar,
            },
            View::RightHalf => CameraRect {
                x0: half,
                y0: 0.0,
                x1: w,
                y1: bar,
            },
            View::Portrait => panel(160.0, 390.0, 480.0, 478.0),
            View::PaneCharacter => panel(72.0, 360.0, 152.0, 448.0),
        }
    }

    /// Width `W = x1 − x0`, formed in single precision.
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    /// Height `H = y1 − y0`, formed in single precision.
    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    /// Half sizes `h_x = (W + 1) / 2` and `h_y = (H + 1) / 2`, each rounded to a single.
    pub fn half_sizes(&self) -> (f32, f32) {
        let half = |s: f32| ((f64::from(s) + 1.0) / 2.0) as f32;
        (half(self.width()), half(self.height()))
    }

    /// Screen centre `c = (x0 + h_x, y0 + h_y)`.
    pub fn centre(&self) -> (f64, f64) {
        let (hx, hy) = self.half_sizes();
        (
            f64::from(self.x0) + f64::from(hx),
            f64::from(self.y0) + f64::from(hy),
        )
    }

    /// The device viewport: `⌊x0⌋`, `⌊y0⌋`, `⌊x1 − x0⌋`, `⌊y1 − y0⌋`, the differences formed in single precision.
    /// Negative parts become 0.
    pub fn device_viewport(&self) -> DeviceViewport {
        let floor = |v: f32| v.floor().max(0.0) as u32;
        DeviceViewport {
            x: floor(self.x0),
            y: floor(self.y0),
            w: floor(self.width()),
            h: floor(self.height()),
        }
    }
}

/// Lens of a camera: horizontal field of view in degrees and the near and far distances, as singles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub fov_deg: f32,
    pub near: f32,
    pub far: f32,
}

impl Lens {
    /// `Q = f / (f − n)` from the single `f` and `n`, unrounded.
    pub fn q(&self) -> f64 {
        let (n, f) = (f64::from(self.near), f64::from(self.far));
        f / (f - n)
    }

    /// The game tangent of half the field of view. At the last table step of a quadrant, which no
    /// camera field of view reaches, the exact tangent stands in (implementation-defined).
    pub fn tan_half_fov(&self) -> f32 {
        let half = self.fov_deg / 2.0;
        trig::tan(half).unwrap_or_else(|| f64::from(half).to_radians().tan() as f32)
    }

    /// Focal length `F = h_x / tan_g(φ / 2)` of the rectangle, rounded to a single.
    pub fn focal(&self, rect: &CameraRect) -> f32 {
        let (hx, _) = rect.half_sizes();
        (f64::from(hx) / f64::from(self.tan_half_fov())) as f32
    }
}

/// Camera placement: position `C` and the axes **r**, **f** and **u**. The axes are used as given, neither
/// normalised nor orthogonalised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFrame {
    pub pos: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub forward: [f64; 3],
}

impl CameraFrame {
    /// Eye coordinates `(r·(P − C), u·(P − C), f·(P − C))` of a world point.
    pub fn eye(&self, p: [f64; 3]) -> [f64; 3] {
        let d = [p[0] - self.pos[0], p[1] - self.pos[1], p[2] - self.pos[2]];
        [dot(self.right, d), dot(self.up, d), dot(self.forward, d)]
    }
}

/// The device vertex position fields of a projected point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub rhw: f64,
}

/// Projects eye coordinates with the camera rectangle and the lens. Returns `None` when `z_e <= 0` (behind the
/// camera).
pub fn project(eye: [f64; 3], rect: &CameraRect, lens: &Lens) -> Option<Vertex> {
    let [xe, ye, ze] = eye;
    if ze <= 0.0 {
        return None;
    }
    let (cx, cy) = rect.centre();
    let f = f64::from(lens.focal(rect));
    let q = lens.q();
    Some(Vertex {
        x: cx + f * xe / ze,
        y: cy - f * ye / ze,
        z: q * (1.0 - f64::from(lens.near) / ze),
        rhw: 1.0 / ze,
    })
}

/// Clip coordinates `(X, Y, Z, w) = (F·x_e/h_x, F·y_e/h_y, Q·z_e − Q·n, z_e)`.
pub fn clip_coords(eye: [f64; 3], rect: &CameraRect, lens: &Lens) -> [f64; 4] {
    let [xe, ye, ze] = eye;
    let (hx, hy) = rect.half_sizes();
    let f = f64::from(lens.focal(rect));
    let q = lens.q();
    [
        f * xe / f64::from(hx),
        f * ye / f64::from(hy),
        q * ze - q * f64::from(lens.near),
        ze,
    ]
}

/// The projection matrix record of §3.2 (the entries that are not 0), as singles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectionRecord {
    pub m11: f32,
    pub m22: f32,
    pub m31: f32,
    pub m32: f32,
    pub m33: f32,
    pub m34: f32,
    pub m43: f32,
}

/// The projection matrix record of a camera whose full rectangle is `full` and whose (possibly narrowed) current
/// rectangle is `rect`: `F`, `h` and `c` come from `full`, `h'` and `c'` from `rect`. `h`, `F`, `m11` and
/// `m22` are each rounded to a single; `Q` stays unrounded for `m43 = single(−Q·n)` and `m33 = single(Q)`. The two
/// centre terms differ in precision: for m31 both x centres are exact sums of the single edges and half sizes,
/// `m31 = −single((c′_x − c_x)/h′_x)`; for m32 the camera rectangle's y centre is rounded to a single,
/// `c′_y = single(y0′ + h′_y)` (the `c_y` of the vertex formulas of §3.1), while the full rectangle's stays an exact
/// sum, `m32 = single((c′_y − c_y)/h′_y)`.
pub fn projection_record(full: &CameraRect, rect: &CameraRect, lens: &Lens) -> ProjectionRecord {
    let f = f64::from(lens.focal(full));
    let (cx, cy) = full.centre();
    let (hx2, hy2) = rect.half_sizes();
    let (hx2, hy2) = (f64::from(hx2), f64::from(hy2));
    let (cx2, cy2) = rect.centre();
    let cy2 = f64::from(cy2 as f32);
    let q = lens.q();
    ProjectionRecord {
        m11: (f / hx2) as f32,
        m22: (f / hy2) as f32,
        m31: -(((cx2 - cx) / hx2) as f32),
        m32: ((cy2 - cy) / hy2) as f32,
        m33: q as f32,
        m34: 1.0,
        m43: (-q * f64::from(lens.near)) as f32,
    }
}

/// Dot product of two 3-vectors.
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Cross product of two 3-vectors.
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The forward vector predicted by a dump's yaw ψ and pitch θ (degrees): `(−sin ψ cos θ, cos ψ cos θ, sin θ)`.
pub fn forward_from_angles(yaw_deg: f64, pitch_deg: f64) -> [f64; 3] {
    let (ys, yc) = yaw_deg.to_radians().sin_cos();
    let (ps, pc) = pitch_deg.to_radians().sin_cos();
    [-ys * pc, yc * pc, ps]
}
