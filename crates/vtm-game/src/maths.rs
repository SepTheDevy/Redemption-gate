//! Platform-independent maths for the simulation and the values a save writes (`P5 RESULTS` finding P1:
//! a Linux run and a Windows run must write the same save bytes).
//!
//! The specs give the game's own trigonometry where the original has it: the quarter-wave tables of `camera` §2.1
//! and `load` §8.1 (sin(k·δ) and tan(k·δ) rounded to 6 decimals) and the series arcsine of `load` §8.2. Where a
//! spec states exact trigonometry (the facing yaw atan2(dy, dx) − 90° of `movement` §1, the heading rotation of
//! `natives thing` §6.2 `LookAtPos`, the turn of a direction about z), the platform's C library must not supply it:
//! its sine, cosine and arctangent differ between platforms in the last bit, and the bits reach the walkers' rotation
//! matrices that a save writes. These functions are the pure-Rust `libm` port (the same bits on every target), with
//! the degree conversions of the standard library (plain multiplications). The square root needs no replacement: IEEE
//! 754 makes it correctly rounded on every platform.

/// The sine and cosine of `deg` degrees, the same bits on every platform.
pub fn sin_cos_deg(deg: f64) -> (f64, f64) {
    let r = deg.to_radians();
    (libm::sin(r), libm::cos(r))
}

/// The sine of `rad` radians, the same bits on every platform.
pub fn sin(rad: f64) -> f64 {
    libm::sin(rad)
}

/// The tangent of `rad` radians, the same bits on every platform.
pub fn tan(rad: f64) -> f64 {
    libm::tan(rad)
}

/// atan2(y, x) in degrees, the same bits on every platform.
pub fn atan2_deg(y: f64, x: f64) -> f64 {
    libm::atan2(y, x).to_degrees()
}
