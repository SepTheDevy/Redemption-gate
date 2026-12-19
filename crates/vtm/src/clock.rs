//! The frame clock: one millisecond reading at the start of every frame, the
//! game time and the real-time accumulator derived from it, the time scale, the game pause and the location-start
//! re-base. The readings come from [`vtm_platform::time::Clock`], real or pinned.

use vtm_platform::time::{Clock, JavaClock, pinned_ms};

/// Upper limit of one frame's game-time and real-time delta.
pub const MAX_FRAME_DELTA_MS: u32 = 1000;

/// The difference between two millisecond readings: a reading lower than the previous one counts as a clock
/// wrap, Δ = this − previous − 1 modulo 2^32.
pub fn reading_delta(previous: u32, now: u32) -> u32 {
    if now < previous {
        now.wrapping_sub(previous).wrapping_sub(1)
    } else {
        now - previous
    }
}

/// One frame's game-time delta: ⌊Δ × scale⌋ limited to 1 ... 1000 ms, 0 while the game is paused.
pub fn game_delta(delta: u32, scale: f32, paused: bool) -> u32 {
    if paused {
        return 0;
    }
    let scaled = (f64::from(delta) * f64::from(scale)).floor();
    if scaled >= f64::from(MAX_FRAME_DELTA_MS) {
        MAX_FRAME_DELTA_MS
    } else if scaled >= 1.0 {
        // In range 1 ..< 1000: the conversion is exact.
        scaled as u32
    } else {
        1
    }
}

/// One frame's real-time accumulator delta: Δ limited to 1 ... 1000 ms, never paused, no scale.
pub fn real_delta(delta: u32) -> u32 {
    delta.clamp(1, MAX_FRAME_DELTA_MS)
}

/// A time scale as `CodexSystem.SetTimeScale` and the console set it: negative or not-a-number values become 0.
pub fn sanitise_scale(scale: f32) -> f32 {
    if scale.is_nan() || scale < 0.0 {
        0.0
    } else {
        scale
    }
}

/// What the start of a frame measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTimes {
    /// The frame's millisecond reading.
    pub reading: u32,
    /// Δ since the previous reading (≥ 1).
    pub delta: u32,
    /// Game time added by this frame.
    pub game_delta: u32,
    /// Real time added by this frame.
    pub real_delta: u32,
}

/// The clock state a save game stores: the frame counter, game time, the real-time accumulator,
/// the time scale, the pause state and the previous clock reading. The byte form belongs to the save-game spec.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockState {
    pub frame: u64,
    pub game_ms: u64,
    pub real_ms: u64,
    pub scale: f32,
    pub paused: bool,
    pub previous: u32,
}

/// The engine's frame clock.
#[derive(Debug)]
pub struct FrameClock {
    clock: Clock,
    previous: u32,
    game_ms: u64,
    real_ms: u64,
    scale: f32,
    paused: bool,
}

impl FrameClock {
    /// The clock start: the first reading, taken during the engine start (frame counter 0).
    pub fn start(mut clock: Clock) -> FrameClock {
        let previous = clock.ms();
        FrameClock {
            clock,
            previous,
            game_ms: 0,
            real_ms: 0,
            scale: 1.0,
            paused: false,
        }
    }

    /// The start of a frame: the game's frame counter is increased, then the clock is read; the
    /// frame does not begin until the reading has moved on from the previous one.
    pub fn begin_frame(&mut self) -> FrameTimes {
        self.clock.step_frame();
        let (reading, delta) = loop {
            let now = self.clock.ms();
            let d = reading_delta(self.previous, now);
            if d >= 1 {
                break (now, d);
            }
            self.clock.sleep(0);
        };
        self.previous = reading;
        let g = game_delta(delta, self.scale, self.paused);
        let r = real_delta(delta);
        self.game_ms += u64::from(g);
        self.real_ms += u64::from(r);
        FrameTimes {
            reading,
            delta,
            game_delta: g,
            real_delta: r,
        }
    }

    /// The location-start re-base: the previous reading is replaced by a fresh one. Under test
    /// mode the re-base reading is `ms_base + step × F + 1` (the second main-thread reading since the last frame's
    /// clock reading), so the next frame adds `step − 1` ms.
    pub fn rebase(&mut self) {
        self.previous = match self.clock.pins() {
            Some(p) => pinned_ms(&p, self.clock.frame(), 1),
            None => self.clock.ms(),
        };
    }

    /// The game time starts again at 0.
    pub fn restart_game_time(&mut self) {
        self.game_ms = 0;
    }

    /// The clock state to store in a save game.
    pub fn state(&self) -> ClockState {
        ClockState {
            frame: self.clock.frame(),
            game_ms: self.game_ms,
            real_ms: self.real_ms,
            scale: self.scale,
            paused: self.paused,
            previous: self.previous,
        }
    }

    /// A save-game load: restores every stored value, then the location start that follows
    /// re-bases the clock and lifts the game pause. Because the frame counter has changed, the re-base reading is
    /// the first read at that counter value (k = 0 under test mode, scenario format §3 "When k restarts"), so the
    /// first frame after a load adds a full step of game time.
    pub fn restore_and_rebase(&mut self, s: &ClockState) {
        self.clock.set_frame(s.frame);
        self.game_ms = s.game_ms;
        self.real_ms = s.real_ms;
        self.scale = s.scale;
        self.paused = false;
        self.previous = self.clock.ms();
    }

    /// The game time (`game_ms`).
    pub fn game_ms(&self) -> u64 {
        self.game_ms
    }

    /// The real-time accumulator.
    pub fn real_ms(&self) -> u64 {
        self.real_ms
    }

    /// The last frame's (or the clock start's, or the re-base's) reading.
    pub fn last_reading(&self) -> u32 {
        self.previous
    }

    /// The game's frame counter `F`.
    pub fn frame(&self) -> u64 {
        self.clock.frame()
    }

    /// Sets the frame counter (a save-game load, §5.5).
    pub fn set_frame(&mut self, frame: u64) {
        self.clock.set_frame(frame);
    }

    /// The time scale.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Sets the time scale.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = sanitise_scale(scale);
    }

    /// Whether game time is paused.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Pauses or resumes game time; takes effect from the next frame start.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Java's wall clock as the scripts see it now (scenario format §3: pinned, `962366400000 + step × F`).
    pub fn java_ms(&self) -> i64 {
        self.clock.java_ms()
    }

    /// A handle to Java's wall clock for the script VM (any thread).
    pub fn java_clock(&self) -> JavaClock {
        self.clock.java_clock()
    }

    /// Whether the clocks are pinned (test mode).
    pub fn is_pinned(&self) -> bool {
        self.clock.is_pinned()
    }

    /// The underlying clocks (for other main-thread readers).
    pub fn clock_mut(&mut self) -> &mut Clock {
        &mut self.clock
    }
}
