//! Clocks: the monotonic millisecond / microsecond clock, the local date and time, the Java wall clock, and frame
//! stepping, each either real or pinned for test mode.
//!
//! Test mode (scenario format §3, §4.1): the engine never sees real time. Every frame advances game time by exactly
//! `step_ms`; the millisecond clock returns `ms_base + step_ms × F + k`, where `F` is the game frame number and `k`
//! counts the clock reads already made during the current frame; the local date and time are fixed; the Java wall clock
//! returns the fixed local time as epoch milliseconds plus `step_ms × F`.

mod civil;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::trace::{Subsystem, Trace};

pub use civil::{days_from_civil, weekday_from_days};

/// A calendar date and time of day (the fields the game reads).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct LocalTime {
    pub year: u16,
    /// 1..=12
    pub month: u8,
    /// 1..=31
    pub day: u8,
    /// 0 = Sunday .. 6 = Saturday
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    /// 0..=59 (a leap second reads as 59)
    pub second: u8,
    pub millisecond: u16,
}

impl LocalTime {
    /// A date and time, with the weekday computed from the date.
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Self {
        let days = days_from_civil(i64::from(year), u32::from(month), u32::from(day));
        LocalTime {
            year,
            month,
            day,
            weekday: weekday_from_days(days),
            hour,
            minute,
            second,
            millisecond: 0,
        }
    }

    /// Milliseconds since 1970-01-01T00:00:00, reading this date and time as UTC.
    pub fn epoch_ms(&self) -> i64 {
        let days = days_from_civil(
            i64::from(self.year),
            u32::from(self.month),
            u32::from(self.day),
        );
        let secs = days * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second);
        secs * 1000 + i64::from(self.millisecond)
    }

    /// The UTC date and time of a point given as milliseconds since 1970-01-01T00:00:00 UTC.
    pub fn from_epoch_ms(ms: i64) -> Self {
        let days = ms.div_euclid(86_400_000);
        let in_day = ms.rem_euclid(86_400_000);
        let (year, month, day) = civil::civil_from_days(days);
        let clamp = |v: i64| u8::try_from(v).unwrap_or(u8::MAX);
        LocalTime {
            year: u16::try_from(year).unwrap_or(0),
            month: clamp(i64::from(month)),
            day: clamp(i64::from(day)),
            weekday: weekday_from_days(days),
            hour: clamp(in_day / 3_600_000),
            minute: clamp(in_day / 60_000 % 60),
            second: clamp(in_day / 1000 % 60),
            millisecond: u16::try_from(in_day % 1000).unwrap_or(0),
        }
    }

    /// `YYYY-MM-DDTHH:MM:SS.mmm`
    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millisecond
        )
    }
}

/// Test-mode clock settings (scenario `test_mode.clock`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockPins {
    /// Game milliseconds per frame (`clock.step_ms`).
    pub step_ms: u32,
    /// Millisecond clock value at frame 0 (`clock.ms_base`).
    pub ms_base: u32,
    /// The fixed local date and time (`clock.local_time`, `clock.weekday`).
    pub local_time: LocalTime,
}

impl Default for ClockPins {
    /// The values of every shipped scenario: 33 ms per frame, base 1000000, Friday 2000-06-30T12:00:00.
    fn default() -> Self {
        ClockPins {
            step_ms: 33,
            ms_base: 1_000_000,
            local_time: LocalTime::new(2000, 6, 30, 12, 0, 0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Real { start: Instant },
    Pinned(ClockPins),
}

/// The engine's clock. Owned by the main loop; [`Clock::java_clock`] hands out a handle for other threads.
#[derive(Debug)]
pub struct Clock {
    mode: Mode,
    /// Game frame number `F`, shared with the Java clock handles.
    frame: Arc<AtomicU64>,
    /// Millisecond-clock reads made during the current frame (`k`).
    reads: u64,
    trace: Trace,
}

impl Clock {
    /// The real clocks: monotonic time since this call, the system's local time.
    pub fn real() -> Self {
        Self::with_mode(Mode::Real {
            start: Instant::now(),
        })
    }

    /// The pinned test-mode clocks.
    pub fn pinned(pins: ClockPins) -> Self {
        Self::with_mode(Mode::Pinned(pins))
    }

    fn with_mode(mode: Mode) -> Self {
        Clock {
            mode,
            frame: Arc::new(AtomicU64::new(0)),
            reads: 0,
            trace: Trace::off(),
        }
    }

    pub fn set_trace(&mut self, trace: Trace) {
        self.trace = trace;
    }

    /// The test-mode settings, `None` for the real clocks.
    pub fn pins(&self) -> Option<ClockPins> {
        match self.mode {
            Mode::Pinned(p) => Some(p),
            Mode::Real { .. } => None,
        }
    }

    pub fn is_pinned(&self) -> bool {
        self.pins().is_some()
    }

    /// The game frame number `F`.
    pub fn frame(&self) -> u64 {
        self.frame.load(Ordering::Relaxed)
    }

    /// Start the next frame: `F += 1`, and the per-frame read counter restarts. Returns the new `F`.
    pub fn step_frame(&mut self) -> u64 {
        self.reads = 0;
        self.frame.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Set `F` (a save-game load continues from the frame number stored in the save). Restarts the read counter.
    pub fn set_frame(&mut self, frame: u64) {
        self.reads = 0;
        self.frame.store(frame, Ordering::Relaxed);
    }

    /// The millisecond clock (wraps at 2^32). Pinned: `ms_base + step_ms × F + k`, and the read is counted.
    pub fn ms(&mut self) -> u32 {
        match self.mode {
            Mode::Real { start } => {
                // Truncation is the wrap-around at 2^32.
                let r = start.elapsed().as_millis() as u32;
                self.trace
                    .emit(Subsystem::Time, "ms", || format!("-> timing:ms={r}"));
                r
            }
            Mode::Pinned(p) => {
                let r = pinned_ms(&p, self.frame(), self.reads);
                self.reads += 1;
                self.trace
                    .emit(Subsystem::Time, "ms", || format!("-> ms={r}"));
                r
            }
        }
    }

    /// The microsecond clock. Pinned: the millisecond clock × 1000 (it counts as one millisecond-clock read).
    pub fn us(&mut self) -> u64 {
        match self.mode {
            Mode::Real { start } => {
                let r = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
                self.trace
                    .emit(Subsystem::Time, "us", || format!("-> timing:us={r}"));
                r
            }
            Mode::Pinned(_) => u64::from(self.ms()) * 1000,
        }
    }

    /// The local date and time. Pinned: the fixed value.
    pub fn local_time(&self) -> LocalTime {
        match self.mode {
            Mode::Real { .. } => {
                let t = real_local_time();
                self.trace.emit(Subsystem::Time, "local_time", || {
                    format!("-> timing:t={}", t.iso())
                });
                t
            }
            Mode::Pinned(p) => {
                let t = p.local_time;
                self.trace.emit(Subsystem::Time, "local_time", || {
                    format!("-> t={}", t.iso())
                });
                t
            }
        }
    }

    /// The Java wall clock (`System.currentTimeMillis`), on the main thread.
    pub fn java_ms(&self) -> i64 {
        self.java_clock().now_ms()
    }

    /// A handle to the Java wall clock for any thread; it follows this clock's frame number.
    pub fn java_clock(&self) -> JavaClock {
        JavaClock {
            pins: self.pins(),
            frame: Arc::clone(&self.frame),
        }
    }

    /// Give up the CPU for at least `ms` milliseconds (`0` = yield). Pinned: never waits, since no clock the game
    /// reads would show the pause.
    pub fn sleep(&self, ms: u32) {
        match self.mode {
            Mode::Real { .. } if ms > 0 => std::thread::sleep(Duration::from_millis(u64::from(ms))),
            _ => std::thread::yield_now(),
        }
    }
}

/// The pinned millisecond value for frame `frame` after `reads` earlier reads in that frame (wrapping at 2^32).
pub fn pinned_ms(pins: &ClockPins, frame: u64, reads: u64) -> u32 {
    let v = u64::from(pins.ms_base)
        .wrapping_add(u64::from(pins.step_ms).wrapping_mul(frame))
        .wrapping_add(reads);
    v as u32
}

/// The Java wall clock, usable from any thread (`Send + Sync`, cheap to clone).
#[derive(Clone, Debug)]
pub struct JavaClock {
    pins: Option<ClockPins>,
    frame: Arc<AtomicU64>,
}

impl JavaClock {
    /// Milliseconds since 1970-01-01T00:00:00 UTC. Pinned: the fixed local time as epoch milliseconds + `step_ms × F`.
    pub fn now_ms(&self) -> i64 {
        match &self.pins {
            Some(p) => {
                let f = i64::try_from(self.frame.load(Ordering::Relaxed)).unwrap_or(i64::MAX);
                p.local_time
                    .epoch_ms()
                    .saturating_add(i64::from(p.step_ms).saturating_mul(f))
            }
            None => match SystemTime::now().duration_since(UNIX_EPOCH) {
                Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
                Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
            },
        }
    }
}

/// The system's local date and time.
#[cfg(feature = "sdl")]
fn real_local_time() -> LocalTime {
    use sdl3::sys::time::{SDL_DateTime, SDL_GetCurrentTime, SDL_TimeToDateTime};
    let mut ticks = 0;
    let mut dt = SDL_DateTime::default();
    // SAFETY: both pointers refer to live locals of the types SDL expects; neither call keeps them.
    let ok = unsafe { SDL_GetCurrentTime(&mut ticks) && SDL_TimeToDateTime(ticks, &mut dt, true) };
    if !ok {
        log::warn!("time: SDL local time unavailable, using UTC");
        return utc_now();
    }
    let narrow = |v: i32| u8::try_from(v).unwrap_or(0);
    LocalTime {
        year: u16::try_from(dt.year).unwrap_or(0),
        month: narrow(dt.month),
        day: narrow(dt.day),
        weekday: narrow(dt.day_of_week),
        hour: narrow(dt.hour),
        minute: narrow(dt.minute),
        second: narrow(dt.second.min(59)),
        millisecond: u16::try_from(dt.nanosecond / 1_000_000).unwrap_or(0),
    }
}

/// The system's local date and time (without SDL: UTC).
#[cfg(not(feature = "sdl"))]
fn real_local_time() -> LocalTime {
    utc_now()
}

fn utc_now() -> LocalTime {
    LocalTime::from_epoch_ms(
        JavaClock {
            pins: None,
            frame: Arc::default(),
        }
        .now_ms(),
    )
}
