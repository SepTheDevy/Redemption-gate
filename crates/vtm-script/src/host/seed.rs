//! The seed native of the java.base patch: `Math.random()`'s generator is created by the
//! patched holder class at the first call and seeded with the engine's Java wall clock read at that moment. The seed
//! is taken once; every later `Math.random()` call of every script continues the one sequence (§6.3, revision 4:
//! e.g. the level's `StingerSound` draws interleave with discipline draws).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use jni::sys::{self, jclass, jlong};
use vtm_platform::time::JavaClock;

/// Binary name (dots) of the patched holder class, as `Class.forName` takes it.
pub const HOLDER_CLASS: &std::ffi::CStr = c"java.lang.Math$RandomNumberGeneratorHolder";
/// The seed native declared by the patch source (`tools/jre/patch`): `private static native long hostSeedMillis()`.
pub const SEED_METHOD: &std::ffi::CStr = c"hostSeedMillis";
/// Its descriptor.
pub const SEED_DESCRIPTOR: &std::ffi::CStr = c"()J";

static CLOCK: OnceLock<JavaClock> = OnceLock::new();
static SEED_TAKEN: AtomicBool = AtomicBool::new(false);
static SEED: AtomicI64 = AtomicI64::new(0);

/// Install the clock the seed is read from (once per process, with the VM). Returns `false` when one was set already.
pub(crate) fn install_clock(clock: JavaClock) -> bool {
    CLOCK.set(clock).is_ok()
}

/// The seed native: the Java wall clock in ms now (pinned in test mode).
pub(crate) extern "system" fn host_seed_millis(_env: *mut sys::JNIEnv, _class: jclass) -> jlong {
    let ms = CLOCK.get().map_or_else(real_ms, JavaClock::now_ms);
    SEED.store(ms, Ordering::Relaxed);
    SEED_TAKEN.store(true, Ordering::Release);
    ms
}

fn real_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

/// The seed `Math.random()`'s generator was created with, once the first call has happened (`None` before it).
pub fn seed_taken() -> Option<i64> {
    SEED_TAKEN
        .load(Ordering::Acquire)
        .then(|| SEED.load(Ordering::Relaxed))
}

/// The generator of `java.util.Random`, as an engine-side model of `Math.random()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lcg48 {
    state: u64,
}

impl Lcg48 {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;

    /// Seed with a 64-bit value: state = (seed XOR multiplier) mod 2^48.
    pub fn new(seed: i64) -> Lcg48 {
        Lcg48 {
            state: (seed as u64 ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// One step, returning the top `bits` bits of the new state.
    pub fn next(&mut self, bits: u32) -> u32 {
        self.state = self.state.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB) & Self::MASK;
        (self.state >> (48 - bits)) as u32
    }

    /// `nextDouble()`: (next26 × 2^27 + next27) / 2^53, also returning the two outputs.
    pub fn next_double_parts(&mut self) -> (f64, u32, u32) {
        let hi = self.next(26);
        let lo = self.next(27);
        let n = (u64::from(hi) << 27) + u64::from(lo);
        (n as f64 / (1u64 << 53) as f64, hi, lo)
    }

    /// `nextDouble()`.
    pub fn next_double(&mut self) -> f64 {
        self.next_double_parts().0
    }
}
