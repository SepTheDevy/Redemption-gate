//! Values the sound library returns to the game (mixer §3, §4): preference defaults, the driver, the 3D provider
//! list, file kinds and stream information.

use crate::{AudioError, mp3, wav};

/// Preference defaults for indexes 0..44 (mixer §3.1). Indexes from 45 up read 0.
pub const PREFERENCE_DEFAULTS: [i32; 45] = [
    655, 64, 127, 120, 8, 127, 1, 0, 2, 0, 1536, 49152, 5, 16, 4096, 0, 32768, 44100, 0, 4096, 120,
    24, 0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 2048, 0, 8, 96, 0, 0, 0, 32768, 0, 250, 8, 1, 1,
];

/// Number of preference slots kept (0..63).
pub const PREFERENCE_COUNT: usize = 64;

/// Startup result (mixer §3.1).
pub const STARTUP_RESULT: i32 = 1;

/// The driver configuration after open (mixer §3.2).
pub const DRIVER_RATE: u32 = 22050;
/// Driver format 3 = stereo 16-bit.
pub const DRIVER_FORMAT: i32 = 3;
pub const DRIVER_NAME: &str = "DirectSound - MSS Mixer";

/// 3D providers in enumeration order with their open result (mixer §3.3). Cookies run 4..9 after each entry.
pub const PROVIDERS: [(&str, i32); 6] = [
    ("Aureal A3D Interactive (TM)", 4),
    ("Aureal A3D 2.0 (TM)", 8),
    ("DirectSound3D Hardware Support", 8),
    ("Creative Labs EAX (TM)", 8),
    ("Creative Labs EAX 2 (TM)", 8),
    ("Miles Fast 2D Positional Audio", 0),
];

/// Index in [`PROVIDERS`] of the only provider that opens.
pub const FAST_2D: usize = 5;

/// Enumerate the providers: from `cookie` (start with 0) return the next provider index and the cookie after it, or
/// None at the end.
pub fn enumerate_provider(cookie: u32) -> Option<(usize, u32)> {
    let index = if cookie == 0 {
        0
    } else {
        (cookie as usize).checked_sub(3)?
    };
    (index < PROVIDERS.len()).then_some((index, index as u32 + 4))
}

/// 3D samples available with Fast 2D, and its "Maximum supported samples" attribute.
pub const FAST_2D_SAMPLES: usize = 16;
/// Fast 2D provider attribute "Version".
pub const FAST_2D_VERSION: i32 = 257;
/// Sample attributes Fast 2D lists, all of which read 0.0.
pub const FAST_2D_SAMPLE_ATTRIBUTES: [&str; 6] = [
    "Reverb time",
    "Environment selection",
    "Damping",
    "Effect volume",
    "Predelay time",
    "Reverb Quality",
];

/// The kind of a sound file (mixer §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Wav,
    Mp3,
}

impl FileKind {
    /// MP3 when the name ends in `.mp3` (any case), else WAV.
    pub fn from_name(name: &[u8]) -> FileKind {
        if name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".mp3") {
            FileKind::Mp3
        } else {
            FileKind::Wav
        }
    }

    /// The extension hint of set file by name: `mp3`, with or without a leading dot, any case, selects MP3.
    pub fn from_hint(hint: &[u8]) -> FileKind {
        let h = hint.strip_prefix(b".").unwrap_or(hint);
        if h.eq_ignore_ascii_case(b"mp3") {
            FileKind::Mp3
        } else {
            FileKind::Wav
        }
    }
}

/// Stream information (mixer §4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    pub rate: u32,
    /// 1 = mono, 3 = stereo, plus 16 for MP3 data.
    pub kind: i32,
    /// File size (MP3) or `data` chunk size (WAV).
    pub length: u64,
    pub memory: u64,
    pub total_ms: u64,
    pub channels: u16,
}

fn round_up_4096(n: u64) -> u64 {
    n.div_ceil(4096) * 4096
}

/// `num / den` rounded to the nearest integer, halves to even.
pub fn div_round_half_even(num: u64, den: u64) -> u64 {
    let q = num / den;
    let r = num % den;
    match (2 * r).cmp(&den) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// Stream information for a file image opened with memory request `request` (0 or the game's value).
pub fn stream_info(bytes: &[u8], kind: FileKind, request: u32) -> Result<StreamInfo, AudioError> {
    let (rate, channels, length, bytes_per_sec, total_ms) = match kind {
        FileKind::Mp3 => {
            let h = mp3::header(bytes)
                .ok_or_else(|| AudioError::Format("MP3: no frame header".into()))?;
            let b = u64::from(h.kbps) * 1000;
            let length = bytes.len() as u64;
            (
                h.rate,
                h.channels,
                length,
                b / 8,
                div_round_half_even(length * 8000, b),
            )
        }
        FileKind::Wav => {
            let w = wav::parse(bytes)?;
            let length = w.data_size as u64;
            let bps = u64::from(w.avg_bytes_per_sec);
            (
                w.rate,
                w.channels,
                length,
                bps,
                div_round_half_even(length * 1000, bps.max(1)),
            )
        }
    };
    let mut memory = if request > 0 {
        round_up_4096(u64::from(request))
    } else {
        3 * round_up_4096(bytes_per_sec.div_ceil(2)).clamp(8192, 12288)
    };
    if length <= memory + 12288 {
        memory = length;
    }
    let mut code = if channels == 2 { 3 } else { 1 };
    if kind == FileKind::Mp3 {
        code += 16;
    }
    Ok(StreamInfo {
        rate,
        kind: code,
        length,
        memory,
        total_ms,
        channels,
    })
}
