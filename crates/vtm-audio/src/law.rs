//! The mixing laws of `mixer`: per-voice gain, the summed floor and the
//! "Fast 2D" positional law.

/// Unit of the per-side gains: an output sample is `⌊x · g / GAIN_ONE⌋`.
pub const GAIN_ONE: i64 = 2048;

/// Clamp a volume, pan or master volume to the mixed range 0..127.
pub fn clamp127(v: i32) -> i32 {
    v.clamp(0, 127)
}

/// A(n) of §5.2: n below 127, 128 at 127.
fn amp(n: i32) -> i32 {
    if n == 127 { 128 } else { n }
}

/// Left and right gains of a voice in 1/2048 units, for volume `v`, pan `p` and master volume `m` (each
/// clamped to 0..127 here).
pub fn side_gains(v: i32, p: i32, m: i32) -> [i64; 2] {
    let (v, p, m) = (clamp127(v), clamp127(p), clamp127(m));
    if v == 127 && m == 127 {
        // Path a.
        let g = if p == 63 || p == 64 {
            [2048, 2048]
        } else if p <= 62 {
            [2047, 127 * p / 4]
        } else {
            [127 * (127 - p) / 4, 2047]
        };
        return [i64::from(g[0]), i64::from(g[1])];
    }
    // Path b.
    let vv = amp(v) * amp(m) / 127;
    let pb = if p == 63 || p == 64 {
        [2048, 2048]
    } else if p <= 62 {
        [2048, 32 * p]
    } else {
        [32 * (127 - p), 2048]
    };
    [i64::from(vv * pb[0] / 128), i64::from(vv * pb[1] / 128)]
}

/// The bus sample of one channel from the sum of all voices' products `Σ x · g`: one floor on the sum, then
/// saturation.
pub fn bus_sample(sum: i64) -> i16 {
    sum.div_euclid(GAIN_ONE).clamp(-32768, 32767) as i16
}

/// A 3-component vector as the game passes it (single precision).
pub type Vec3 = [f32; 3];

/// The listener of the 3D provider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub position: Vec3,
    pub front: Vec3,
    pub up: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Listener {
            position: [0.0; 3],
            front: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
        }
    }
}

/// The result of the positional law for one voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Positional {
    /// v′ of §8.2.
    pub volume: i32,
    /// p′ of §8.3.
    pub pan: i32,
    /// Beyond the maximum distance: silent, play position paused.
    pub out_of_range: bool,
}

/// Distance attenuation constant c of §8.2.
const DISTANCE_BIAS: f64 = 0.625;
/// Pan bias δ of §8.3.
const PAN_BIAS: f64 = 0.0065;

/// The "Miles Fast 2D Positional Audio" law for a source at `pos` with volume `volume`, minimum and
/// maximum distance `min` / `max`. F and U are used as passed (not normalised).
pub fn positional(l: &Listener, pos: Vec3, volume: i32, min: f32, max: f32) -> Positional {
    let f = l.front.map(f64::from);
    let u = l.up.map(f64::from);
    let r = [
        f64::from(pos[0]) - f64::from(l.position[0]),
        f64::from(pos[1]) - f64::from(l.position[1]),
        f64::from(pos[2]) - f64::from(l.position[2]),
    ];
    // right = U × F
    let right = [
        u[1] * f[2] - u[2] * f[1],
        u[2] * f[0] - u[0] * f[2],
        u[0] * f[1] - u[1] * f[0],
    ];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let lx = dot(r, right);
    let ly = dot(r, u);
    let lz = dot(r, f);
    let d = dot(r, r).sqrt();
    let v = clamp127(volume);
    let (min, max) = (f64::from(min), f64::from(max));

    let v1 = if d <= min {
        v
    } else {
        (f64::from(v) * min / d + DISTANCE_BIAS).floor() as i32
    };
    // Behind factor 0.71, exact decimal: ⌊71 · v1 / 100⌋.
    let vol = if lz < 0.0 {
        (71 * v1).div_euclid(100)
    } else {
        v1
    };

    let pan = if lx == 0.0 {
        64
    } else {
        let a = lx.abs().atan2((ly * ly + lz * lz).sqrt()).to_degrees();
        let step = 63.5 * a / 90.0;
        let exact = if lx > 0.0 { 63.5 + step } else { 63.5 - step };
        ((exact + PAN_BIAS).floor() as i32).clamp(0, 127)
    };
    Positional {
        volume: vol.clamp(0, 127),
        pan,
        out_of_range: d > max,
    }
}
