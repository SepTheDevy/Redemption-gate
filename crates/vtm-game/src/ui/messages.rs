//! Timed text messages: the version line of the main menu and the credit lines. Their
//! image, alpha law and motion on screen are `2d` §9; this module only creates them and ages them on the
//! real-time accumulator.

/// One screen message.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenMessage {
    pub text: Vec<u8>,
    /// Font request name (`defaultFont15`, `morpheus20`, ...).
    pub font: Vec<u8>,
    /// Layout position of the box (y = its bottom edge above the bottom of the screen, y up).
    pub x: i32,
    pub y: i32,
    pub duration_ms: f64,
    pub fade_in_ms: f64,
    pub fade_out_ms: f64,
    /// Vertical speed in pixels per second (0 = fixed).
    pub speed: f64,
    /// The maximum number of lines `m` its creator gives: the image is (m + 1) rows high.
    /// 1 for the version line and the credit lines.
    pub max_lines: i32,
    /// Real-time accumulator time since creation.
    pub age_ms: f64,
    /// Lines added to the message's box after it was created (the hint line of an end-game notice, `2d` §9); they
    /// do not change its size.
    pub more_lines: Vec<Vec<u8>>,
}

/// The credits state.
#[derive(Clone, Debug, Default)]
pub struct Credits {
    /// (LABEL, TEXT) records in file order.
    pub records: Vec<(Vec<u8>, Vec<u8>)>,
    /// The next record to use.
    pub next: usize,
    /// The reference time of the next record.
    pub reference_ms: f64,
    /// When the last record was used (the credits close more than 21000 ms after it); `None` before the first.
    pub last_used_ms: Option<f64>,
}

/// A spacer record shows nothing.
pub const SPACER: &[u8] = b"<>";

impl Credits {
    /// The record due at real time `now`, if any (one per frame at most): its index and lateness e (ms).
    pub fn due(&self, now: f64) -> Option<(usize, f64)> {
        if self.next >= self.records.len() {
            return None;
        }
        let e = now - self.reference_ms;
        (e > 1200.0).then_some((self.next, e))
    }

    /// Marks the due record used at `now`.
    pub fn use_record(&mut self, now: f64) {
        let spacer = self.records[self.next].1 == SPACER;
        self.next += 1;
        self.last_used_ms = Some(now);
        self.reference_ms = if spacer { now + 300.0 } else { now };
    }

    /// Whether every record is used and more than 21000 ms have passed since the last one. With an empty list (rev 3
    /// of menus §10.6) the same rule runs from the opening: more than 21000 ms after it (`reference_ms` is the
    /// opening time until a record is used).
    pub fn finished(&self, now: f64) -> bool {
        if self.next < self.records.len() {
            return false;
        }
        let since = self.last_used_ms.unwrap_or(self.reference_ms);
        (self.last_used_ms.is_some() || self.records.is_empty()) && now - since > 21000.0
    }

    /// The message of a shown record with lateness `e`: font by LABEL, centred x, y and duration from e.
    pub fn message(label: &[u8], text: &[u8], e: f64, width: i64) -> ScreenMessage {
        let title = label.windows(5).any(|w| w == b"TITLE");
        ScreenMessage {
            text: text.to_vec(),
            font: if title {
                b"morpheus20".to_vec()
            } else {
                b"morpheus15".to_vec()
            },
            x: ((640 - width) / 2) as i32,
            y: (40.0 + 0.02 * (e - 1200.0)) as i32,
            duration_ms: 20000.0 - e,
            fade_in_ms: 2000.0,
            fade_out_ms: 2000.0,
            speed: 20.0,
            max_lines: 1,
            age_ms: 0.0,
            more_lines: Vec::new(),
        }
    }
}

/// The version line: `UI_VERSION`, a space and the program version, in `defaultFont15`.
pub fn version_line(text: Vec<u8>, width: i64) -> ScreenMessage {
    ScreenMessage {
        text,
        font: b"defaultFont15".to_vec(),
        x: ((640 - width) / 2) as i32,
        y: 5,
        duration_ms: 10000.0,
        fade_in_ms: 2000.0,
        fade_out_ms: 2000.0,
        speed: 0.0,
        max_lines: 1,
        age_ms: 0.0,
        more_lines: Vec::new(),
    }
}
