//! Durations, voice volumes and level arithmetic of conversations (spec `conversation` §2.2, §3.1, §4.2,
//! §5.1, §6, §7.1, §10.1).

/// An offered answer is followed by the next node after this many ms.
pub const OFFER_MS: i64 = 50;
/// A `JUMP` continues after this many ms.
pub const JUMP_MS: i64 = 1;
/// A skip makes the conversation due this many ms after the frame's game time.
pub const SKIP_MS: i64 = 1;
/// Added to the stream length of a line with a sound, and to the estimate of a line without one.
pub const TAIL_MS: i64 = 500;
/// The estimate: this many ms per word ...
pub const MS_PER_WORD: i64 = 350;
/// ... plus this many ms.
pub const ESTIMATE_BASE_MS: i64 = 500;
/// Words are counted in the first this many bytes of the text.
pub const WORD_SCAN_BYTES: usize = 1023;
/// Node FLAGS bit: the duration is EXTRA_MS alone.
pub const FLAG_FIXED_DURATION: i32 = 16;
/// Node FLAGS bits choosing the voice volume percent, tested in this order.
pub const VOLUME_BITS: [(i32, u32); 4] = [(1, 50), (2, 63), (4, 87), (8, 100)];
/// The voice volume percent without a volume bit.
pub const DEFAULT_VOLUME_PERCENT: u32 = 75;

/// The number of words of a text: maximal runs of bytes other than SPACE, TAB, CR and LF in its first 1,023 bytes.
pub fn word_count(text: &[u8]) -> i64 {
    let scan = &text[..text.len().min(WORD_SCAN_BYTES)];
    scan.split(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .filter(|w| !w.is_empty())
        .count() as i64
}

/// The estimate E = 350 × W + 500 ms of a text.
pub fn estimate_ms(text: &[u8]) -> i64 {
    MS_PER_WORD * word_count(text) + ESTIMATE_BASE_MS
}

/// The duration of a `LINE` or an answer: EXTRA_MS alone with FLAGS bit 16; else the stream length + 500 +
/// EXTRA_MS with a sound; else the estimate of `text` (the voice-table text, or the key for an unknown key) + 500 +
/// EXTRA_MS.
pub fn node_duration_ms(flags: i32, extra_ms: i32, sound_ms: Option<u64>, text: &[u8]) -> i64 {
    let extra = i64::from(extra_ms);
    if flags & FLAG_FIXED_DURATION != 0 {
        return extra;
    }
    match sound_ms {
        Some(len) => i64::try_from(len).unwrap_or(i64::MAX / 2) + TAIL_MS + extra,
        None => estimate_ms(text) + TAIL_MS + extra,
    }
}

/// The voice volume of a line or answer: P × f32(0.01) with P chosen by the first volume bit of FLAGS.
pub fn voice_volume(flags: i32) -> f32 {
    let p = VOLUME_BITS
        .iter()
        .find(|(bit, _)| flags & bit != 0)
        .map_or(DEFAULT_VOLUME_PERCENT, |&(_, p)| p);
    p as f32 * 0.01f32
}

/// A music or ambient level cut to a whole percent, as the duck does on every switch on and off (§2.2, §7.6 revision
/// 2): P = ⌊100 × L⌋ of the stored single-precision level, kept as P × f32(0.01).
pub fn cut_level(level: f32) -> f32 {
    let p = (100.0 * f64::from(level)).floor();
    p as f32 * 0.01f32
}

/// The gain factor of a music or ambient voice while ducked: half of its level.
pub fn ducked_level(level: f32) -> f32 {
    level * 0.5
}

/// The number of frames a wait of `d_ms` that begins in a frame lasts under a fixed frame step: ⌈d / step⌉;
/// a wait of 0 ends at the next frame's update.
pub fn wait_frames(d_ms: i64, step_ms: i64) -> i64 {
    if d_ms <= 0 {
        return 1;
    }
    (d_ms + step_ms - 1) / step_ms
}
