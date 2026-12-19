//! Light splats and the frame of a direction, as CPU geometry.
//!
//! A dynamic light of current intensity R > 50 at L splats a world polygon of plane (n, d) when its signed distance
//! s = n·L − d lies in [−0.1, R − 50] and the polygon comes within √((R − 50)² − s²) of the foot point F = L − s·n.
//! The splat redraws the polygon with texture coordinates placing a disc of radius ρ = √(R² − s²) centred on F
//! (u along the horizontal axis of the frame of −n) and one diffuse colour, the light colour × (R − s)/392.

/// The lower limit of the current intensity of a light that makes splats; also the margin of the reach.
pub const SPLAT_MARGIN: f64 = 50.0;
/// The divisor of the splat colour and of the vertex colour terms.
pub const LIGHT_SCALE: f64 = 392.0;
/// At most this many splats are made per frame (later ones are dropped).
pub const MAX_SPLATS: usize = 2048;

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    a.map(|x| x * k)
}

/// The unit vector of a (a itself when it has no length).
pub fn unit3(a: [f64; 3]) -> [f64; 3] {
    unit(a)
}

pub(crate) fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// The frame (a, e, c) of a unit vector e: a = (e × Z)/|e × Z| and c = a × e; when e is vertical,
/// c = (X × e)/|X × e| and a = e × c. Returns (a, c). For a horizontal e, a is horizontal and c points up.
/// "Vertical" means that e × Z is exactly the zero vector or not a number (rev 7); a nearly vertical e takes the
/// first form.
pub fn frame_of(e: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ez = cross(e, [0.0, 0.0, 1.0]);
    if dot(ez, ez) > 0.0 {
        let a = unit(ez);
        (a, cross(a, e))
    } else {
        let c = unit(cross([1.0, 0.0, 0.0], e));
        (cross(e, c), c)
    }
}

/// A splat disc on one plane: the signed distance s, the foot point F, the disc radius ρ, the horizontal axis a
/// (u) and the axis c (v) of the frame of −n, and the reach of the polygon test √((R − 50)² − s²).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatDisc {
    pub s: f64,
    pub foot: [f64; 3],
    pub rho: f64,
    pub a: [f64; 3],
    pub c: [f64; 3],
    pub reach: f64,
}

/// The disc of a light at `light` with current intensity `r` on the plane n·x = d (unit n), `None` when the light
/// makes no splat there (R ≤ 50 or s outside [−0.1, R − 50]).
pub fn disc(light: [f64; 3], r: f64, n: [f64; 3], d: f64) -> Option<SplatDisc> {
    if r <= SPLAT_MARGIN {
        return None;
    }
    let s = dot(n, light) - d;
    let far = r - SPLAT_MARGIN;
    if !(-0.1..=far).contains(&s) {
        return None;
    }
    let (a, c) = frame_of(scale(n, -1.0));
    Some(SplatDisc {
        s,
        foot: sub(light, scale(n, s)),
        rho: (r * r - s * s).sqrt(),
        a,
        c,
        reach: (far * far - s * s).max(0.0).sqrt(),
    })
}

impl SplatDisc {
    /// The texture coordinates of a point p: u = 1/2 + a·(p − F)/(2ρ), v = 1/2 + c·(p − F)/(2ρ).
    pub fn uv(&self, p: [f64; 3]) -> [f32; 2] {
        let r = sub(p, self.foot);
        [
            (0.5 + dot(self.a, r) / (2.0 * self.rho)) as f32,
            (0.5 + dot(self.c, r) / (2.0 * self.rho)) as f32,
        ]
    }

    /// Whether a convex polygon on the plane comes within the reach of the foot point.
    pub fn reaches(&self, poly: &[[f64; 3]]) -> bool {
        distance_to_polygon(self.foot, poly, scale(cross(self.a, self.c), 1.0)) <= self.reach
    }
}

/// The diffuse word of a splat: the light colour (0..255 scale) × (R − s)/392, each channel rounded to the nearest
/// integer and limited to 255 (implementation-defined above 255, the recommendation), alpha 255.
pub fn diffuse(colour: [f32; 3], r_minus_s: f64) -> u32 {
    let ch = |c: f32| {
        (f64::from(c) * r_minus_s / LIGHT_SCALE)
            .round()
            .clamp(0.0, 255.0) as u32
    };
    0xff00_0000 | ch(colour[0]) << 16 | ch(colour[1]) << 8 | ch(colour[2])
}

/// The distance from a point on (or near) a convex polygon's plane to the polygon, measured in the plane with the
/// normal `n`: 0 inside, else the distance to the nearest edge.
pub fn distance_to_polygon(p: [f64; 3], poly: &[[f64; 3]], n: [f64; 3]) -> f64 {
    if poly.is_empty() {
        return f64::INFINITY;
    }
    if poly.len() < 3 {
        return poly
            .iter()
            .map(|q| dot(sub(p, *q), sub(p, *q)).sqrt())
            .fold(f64::INFINITY, f64::min);
    }
    // Inside test: p on the same side of every edge (either winding).
    let mut pos = false;
    let mut neg = false;
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let side = dot(cross(sub(b, a), sub(p, a)), n);
        pos |= side > 0.0;
        neg |= side < 0.0;
        let ab = sub(b, a);
        let l2 = dot(ab, ab);
        let t = if l2 > 0.0 {
            (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
        let dq = sub(p, q);
        // Distance within the plane: drop the component along n.
        let off = sub(dq, scale(n, dot(dq, n)));
        best = best.min(dot(off, off).sqrt());
    }
    if !(pos && neg) { 0.0 } else { best }
}
