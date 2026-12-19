//! The wait law of video spec §7.1: whether it is too early to show the current frame.

/// The wait clock of one playback: restart point (T, D_T, o) and the facts its restart rules need.
#[derive(Clone, Debug)]
pub struct WaitClock {
    /// Frame period P = 1000 · den / num ms, kept as the exact fraction.
    num: i128,
    den: i128,
    /// Clock reading at the open.
    open_clock: i64,
    t: i64,
    d_t: u64,
    o: u64,
    /// Number of wait calls so far.
    calls: u64,
    /// Clock read by the first wait call.
    first_clock: Option<i64>,
    /// Current frame number at the previous wait call.
    last_frame: Option<u32>,
    /// Due time computed by the last call (after its restart check).
    last_due: i64,
}

/// What one wait call decided (for diagnostics and the vectors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitResult {
    /// 1 = too early, 0 = show the frame.
    pub wait: i32,
    /// The due time after the restart check of the call.
    pub due: i64,
    /// A restart happened at the start of the call (first wait, second wait, wrap) or because the frame was late.
    pub restarted: bool,
}

impl WaitClock {
    /// A wait clock for frame rate `rate_num / rate_den`, opened at clock reading `open_clock`.
    pub fn new(rate_num: u32, rate_den: u32, open_clock: i64) -> WaitClock {
        WaitClock {
            num: i128::from(rate_num.max(1)),
            den: i128::from(rate_den),
            open_clock,
            t: 0,
            d_t: 0,
            o: 0,
            calls: 0,
            first_clock: None,
            last_frame: None,
            last_due: 0,
        }
    }

    fn restart(&mut self, now: i64, decoded: u64) {
        self.t = now;
        self.d_t = decoded;
        self.o = u64::from(decoded > 0);
    }

    /// The restart point (T, D_T, o).
    pub fn restart_point(&self) -> (i64, u64, u64) {
        (self.t, self.d_t, self.o)
    }

    pub fn last_due(&self) -> i64 {
        self.last_due
    }

    /// One wait call at clock reading `now`, with `decoded` frames decoded so far (D) and current frame `frame`.
    pub fn wait(&mut self, now: i64, decoded: u64, frame: u32) -> WaitResult {
        self.calls += 1;
        let mut restarted = false;
        let wrapped = self.last_frame.is_some_and(|last| frame < last);
        if self.calls == 1
            || (self.calls == 2 && self.first_clock == Some(self.open_clock))
            || wrapped
        {
            self.restart(now, decoded);
            restarted = true;
        }
        if self.calls == 1 {
            self.first_clock = Some(now);
        }
        self.last_frame = Some(frame);
        // due = T + ⌊(D − D_T + o) · P⌋, P = 1000 · den / num.
        let steps = i128::from(decoded) - i128::from(self.d_t) + i128::from(self.o);
        let due = i128::from(self.t) + (steps * 1000 * self.den).div_euclid(self.num);
        let due = due as i64;
        self.last_due = due;
        if now < due {
            return WaitResult {
                wait: 1,
                due,
                restarted,
            };
        }
        // Late by more than 2 periods: (now − due) > 2 · 1000 · den / num.
        if i128::from(now - due) * self.num > 2000 * self.den {
            self.restart(now, decoded);
            return WaitResult {
                wait: 0,
                due,
                restarted: true,
            };
        }
        WaitResult {
            wait: 0,
            due,
            restarted,
        }
    }
}
