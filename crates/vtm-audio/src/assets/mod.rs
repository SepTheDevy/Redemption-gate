//! The game's sound assets on top of the decoders of [`crate::wav`] and [`crate::mp3`]:
//!
//! * [`wav`]: the full RIFF chunk walk, the game's view of a WAV and the `wav` summary;
//! * [`mp3`]: the frame facts of an MP3 (mixer §11.1) and the `mp3` summary;
//! * [`decode`]: a sound file to the mixer's [`Pcm`] (WAV played in place from the game's memory image, MP3 through
//!   the standard decoder, every MPEG frame counted);
//! * [`duration_ms`]: the length the game uses for a sound.

pub mod mp3;
pub mod wav;

use std::collections::BTreeMap;

use serde_json::Value;

use crate::info::{self, FileKind};
use crate::voice::Pcm;
use crate::{AudioError, mp3 as mp3_dec, wav as wav_dec};

/// A loaded-data summary: field name to JSON value.
pub type Summary = BTreeMap<String, Value>;

fn status(s: &str) -> Summary {
    let mut m = Summary::new();
    m.insert("status".into(), s.into());
    m
}

/// A decoded sound: interleaved 16-bit samples and the sample rate.
#[derive(Clone, Debug)]
pub struct Decoded {
    pub pcm: Pcm,
    pub rate: u32,
}

impl Decoded {
    /// Sample frames.
    pub fn frames(&self) -> u64 {
        self.pcm.frames()
    }
}

/// Decodes a sound file image. A WAV is read from the memory image the game hands to the sound library (the file up
/// to the end of the `data` chunk, `wav subset` §3 item 4); an MP3 is decoded frame by frame (mixer §11.1).
pub fn decode(bytes: &[u8], kind: FileKind) -> Result<Decoded, AudioError> {
    match kind {
        FileKind::Wav => {
            let image = wav::game_image(bytes)?;
            let w = wav_dec::parse(image)?;
            Ok(Decoded {
                pcm: Pcm {
                    samples: wav_dec::samples(image, &w).into(),
                    channels: w.channels,
                },
                rate: w.rate,
            })
        }
        FileKind::Mp3 => {
            let (walk, samples) = mp3_dec::decode_all(bytes)?;
            Ok(Decoded {
                pcm: Pcm {
                    samples: samples.into(),
                    channels: walk.first.channels,
                },
                rate: walk.first.rate,
            })
        }
    }
}

/// How a sound is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// Loaded into memory as a sample (sound effects).
    Sample,
    /// Streamed (music, ambient, spoken lines, narration).
    Stream,
}

/// The length in ms the game uses for a sound (lip synchronisation end, subtitle time): a sample WAV has the
/// duration of `wav subset` §5, a sample MP3 has none (0, `mp3 use` §2), a stream has the library's total
/// length (mixer §4.3).
pub fn duration_ms(bytes: &[u8], kind: FileKind, load: Load) -> Result<u64, AudioError> {
    match (load, kind) {
        (Load::Sample, FileKind::Wav) => Ok(wav_dec::parse(wav::game_image(bytes)?)?.duration_ms()),
        (Load::Sample, FileKind::Mp3) => Ok(0),
        (Load::Stream, _) => Ok(info::stream_info(bytes, kind, 0)?.total_ms),
    }
}

/// The loaded-data summary of a sound file by kind.
pub fn summary(bytes: &[u8], kind: FileKind) -> Summary {
    match kind {
        FileKind::Wav => wav::summary(bytes),
        FileKind::Mp3 => mp3::summary(bytes),
    }
}
