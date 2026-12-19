//! Single-precision arithmetic of the animation rules.
//!
//! The rules name stored values (frame, speed, dt, fade weight) as the single nearest to an exactly computed sum or
//! product. Plain `f64` arithmetic can round twice (once to double, once to single), so these helpers compute the
//! exact value as an unevaluated pair of doubles and round that pair once.

/// The sum `a + b` as `(s, e)` with `s` the double nearest to the sum and `e` the exact remainder.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

/// The product `a · b` as `(p, e)` with `p` the double nearest to the product and `e` the exact remainder.
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    (p, a.mul_add(b, -p))
}

/// The single nearest to the exact value `hi + lo`, where `hi` is the double nearest to that value (ties to even).
fn round_pair(hi: f64, lo: f64) -> f32 {
    let r = hi as f32;
    if lo == 0.0 || !hi.is_finite() {
        return r;
    }
    let rd = f64::from(r);
    if rd == hi {
        // `hi` is a single; `lo` is below half a double ulp of it, far below half a single ulp.
        return r;
    }
    let other = if rd < hi { r.next_up() } else { r.next_down() };
    let mid = (rd + f64::from(other)) / 2.0;
    if hi != mid {
        // The exact value lies on the same side of every single midpoint as `hi`.
        return r;
    }
    // `hi` is exactly a midpoint: the remainder decides the side.
    if (lo > 0.0) == (f64::from(other) > rd) {
        other
    } else {
        r
    }
}

/// The single nearest to the exact sum of two doubles.
pub fn sum_to_f32(a: f64, b: f64) -> f32 {
    let (s, e) = two_sum(a, b);
    round_pair(s, e)
}

/// The single nearest to the exact product of two doubles.
pub fn product_to_f32(a: f64, b: f64) -> f32 {
    let (p, e) = two_prod(a, b);
    round_pair(p, e)
}

/// The scale s of §1: the single nearest to 0.001.
pub const MS_SCALE: f32 = 0.001;

/// dt of a frame: the single nearest to (game delta in ms) × s, the product exact. 0 for a paused frame.
pub fn dt_from_ms(ms: u32) -> f32 {
    product_to_f32(f64::from(ms), f64::from(MS_SCALE))
}

/// The step of a layer: speed × dt stored as a single (the σ of the tag window).
pub fn step(speed: f32, dt: f32) -> f32 {
    // A product of two singles is exact in double precision.
    (f64::from(speed) * f64::from(dt)) as f32
}

/// The frame step of §5.2: the single nearest to (frame + speed·dt), one rounding.
pub fn advance(frame: f32, speed: f32, dt: f32) -> f32 {
    sum_to_f32(f64::from(frame), f64::from(speed) * f64::from(dt))
}

/// The fade weight after an update: the single nearest to (w − 5·dt), and whether the exact result is
/// negative (then the weight becomes 0 and the "keep root rotation" mark is cleared).
pub fn fade_step(w: f32, dt: f32) -> (f32, bool) {
    let (s, e) = two_sum(f64::from(w), -5.0 * f64::from(dt));
    let negative = s < 0.0 || (s == 0.0 && e < 0.0);
    if negative {
        (0.0, true)
    } else {
        (round_pair(s, e), false)
    }
}

/// The unclamped fade weight value w − 5·dt as a single (the `fade_weight_after_one_update` of `dt.tsv`).
pub fn fade_value(w: f32, dt: f32) -> f32 {
    sum_to_f32(f64::from(w), -5.0 * f64::from(dt))
}

/// K of §4.3 and §8.1: 32769 / 2^30, the single nearest to 1/32767.
pub const K_NUM: u64 = 32769;
pub const K_SHIFT: u32 = 30;

/// The speed factor of a `variable` clip for random value r: 1 + r·K/2 − 1/4, exact.
pub fn variable_factor(r: u32) -> f64 {
    let r = u64::from(r & 0x7fff);
    // (3·2^29 + r·32769) / 2^31 is exact in a double (numerator below 2^32).
    ((3u64 << 29) + r * K_NUM) as f64 / (1u64 << 31) as f64
}

/// The speed of a `variable` clip: s · factor, computed exactly and stored as the nearest single.
pub fn variable_speed(speed: f32, r: u32) -> f32 {
    product_to_f32(f64::from(speed), variable_factor(r))
}

/// The speed limit of §4.3: [0, 300]; a negative or not-a-number speed becomes 0.
pub fn limit_speed(speed: f32) -> f32 {
    if speed.is_nan() || speed < 0.0 {
        0.0
    } else {
        speed.min(300.0)
    }
}

/// The offset in a run of n entries for random value r: ⌊r·n·K⌋ (r = 32767 gives n − 1).
pub fn run_offset(r: u32, n: usize) -> usize {
    let v = u128::from(r & 0x7fff) * n as u128 * u128::from(K_NUM);
    ((v >> K_SHIFT) as usize).min(n.saturating_sub(1))
}

/// A finite non-negative single as m·2^e.
fn decompose(x: f32) -> (u128, i32) {
    let bits = x.to_bits();
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = u128::from(bits & 0x7f_ffff);
    if exp == 0 {
        (frac, -149)
    } else {
        (frac | 0x80_0000, exp - 150)
    }
}

/// ⌊a / b⌋ for a = ma·2^ea, b = mb·2^eb (mb > 0), saturating at `u128::MAX >> 8`.
fn floor_div_scaled(ma: u128, ea: i32, mb: u128, eb: i32) -> u128 {
    let e = ea - eb;
    if ma == 0 {
        return 0;
    }
    if e >= 0 {
        let lz = ma.leading_zeros() as i32;
        if e > lz - 9 {
            return u128::MAX >> 8;
        }
        (ma << e) / mb
    } else {
        let s = -e;
        if s > 100 {
            return 0;
        }
        let lz = mb.leading_zeros() as i32;
        if s > lz - 1 {
            return 0;
        }
        ma / (mb << s)
    }
}

/// The play time of §2 in whole milliseconds: ⌊(D / speed) × 1000⌋ truncated toward zero, exactly. `None` for a
/// speed of 0 or not a number (the original divides by zero), a non-finite duration or a result beyond `i32`.
pub fn play_time_exact(duration: f32, speed: f32) -> Option<i32> {
    if speed == 0.0 || !speed.is_finite() || !duration.is_finite() {
        return None;
    }
    let neg = (duration < 0.0) != (speed < 0.0);
    let (md, ed) = decompose(duration.abs());
    let (ms, es) = decompose(speed.abs());
    let q = floor_div_scaled(md * 1000, ed, ms, es);
    let q = i32::try_from(q).ok()?;
    Some(if neg { -q } else { q })
}

/// A value rounded to a 64-bit significand (ties to even): m (with bit 63 set, or 0) and e, value = m·2^e.
#[derive(Clone, Copy, Debug)]
struct Ext {
    m: u128,
    e: i32,
}

impl Ext {
    /// Rounds the exact value (n + sticky)·2^e, sticky meaning "a non-zero remainder below 1 unit", to 64 bits.
    fn round(n: u128, e: i32, sticky: bool) -> Ext {
        if n == 0 {
            return Ext { m: 0, e: 0 };
        }
        let bits = 128 - n.leading_zeros() as i32;
        if bits <= 64 {
            // Exact (a sticky remainder below one unit of a value with at most 64 bits cannot happen here: the
            // callers always supply at least 66 significant bits when they have a remainder).
            return Ext {
                m: n << (64 - bits),
                e: e - (64 - bits),
            };
        }
        let drop = bits - 64;
        let kept = n >> drop;
        let rem = n & ((1u128 << drop) - 1);
        let half = 1u128 << (drop - 1);
        let round_up = rem > half || (rem == half && (sticky || kept & 1 == 1));
        let mut m = kept + u128::from(round_up);
        let mut e = e + drop;
        if m >> 64 != 0 {
            m >>= 1;
            e += 1;
        }
        Ext { m, e }
    }

    fn floor(self) -> u128 {
        if self.e >= 0 {
            if self.e > 60 {
                u128::MAX >> 8
            } else {
                self.m << self.e
            }
        } else if -self.e >= 128 {
            0
        } else {
            self.m >> -self.e
        }
    }
}

/// The play time of §2 as the original computes it: the quotient D / speed and then the product with 1000 each
/// rounded to a 64-bit significand, then truncated toward zero. Equal to [`play_time_exact`] except that an exact
/// integer result can come out one less.
pub fn play_time_extended(duration: f32, speed: f32) -> Option<i32> {
    if speed == 0.0 || !speed.is_finite() || !duration.is_finite() {
        return None;
    }
    let neg = (duration < 0.0) != (speed < 0.0);
    let (md, ed) = decompose(duration.abs());
    let (ms, es) = decompose(speed.abs());
    if md == 0 {
        return Some(0);
    }
    // Quotient with at least 66 significant bits: (md << 90) / ms.
    let num = md << 90;
    let q = num / ms;
    let sticky = num % ms != 0;
    let quot = Ext::round(q, ed - 90 - es, sticky);
    let prod = Ext::round(quot.m * 1000, quot.e, false);
    let v = i32::try_from(prod.floor()).ok()?;
    Some(if neg { -v } else { v })
}

/// The play time of a request: the exact truncation at speed 30 (MUST), the 64-bit-significand computation of
/// the original at other speeds (SHOULD).
pub fn play_time_ms(duration: f32, speed: f32) -> Option<i32> {
    if speed == 30.0 {
        play_time_exact(duration, speed)
    } else {
        play_time_extended(duration, speed)
    }
}

/// The value of a frame as the dump writes it: rounded to 1/100, ties to even on the exact binary value (neutral
/// dump §3).
pub fn round_frame(frame: f32) -> f64 {
    vtm_trace::json::round_dec(f64::from(frame), 2)
}
