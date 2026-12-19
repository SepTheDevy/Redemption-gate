//! MP3 assets: the per-file facts of mixer §11.1 (`mixer_mp3.tsv`) plus the layer, as the `mp3`
//! loaded-data summary. No sample hash: decoded samples differ between decoders.

use serde_json::Value;

use super::{Summary, status};
use crate::AudioError;
use crate::mp3::{Mp3Info, walk};

/// The layer of every accepted frame (the frame walk accepts layer III only).
pub const LAYER: u32 = 3;

/// The facts of one MP3 file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mp3Facts {
    pub walk: Mp3Info,
}

impl Mp3Facts {
    /// The MPEG version as the summary writes it: 1, 2 or 2.5.
    pub fn mpeg_value(&self) -> Value {
        match self.walk.first.mpeg {
            25 => serde_json::Number::from_f64(2.5).map_or(Value::Null, Value::Number),
            v => v.into(),
        }
    }

    /// PCM frames: MPEG frames × samples per frame.
    pub fn pcm_frames(&self) -> u64 {
        self.walk.pcm_frames()
    }
}

/// Walks the frames of an MP3 image.
pub fn facts(b: &[u8]) -> Result<Mp3Facts, AudioError> {
    Ok(Mp3Facts { walk: walk(b)? })
}

/// The `mp3` summary: `mpeg`, `layer`, `rate`, `channels`, `kbps` (first frame), `frames`, `samples_per_frame`,
/// `truncated_last`, `pcm_frames`; `rejected` without a frame header at offset 0.
pub fn summary(b: &[u8]) -> Summary {
    let Ok(f) = facts(b) else {
        return status("rejected");
    };
    let h = f.walk.first;
    let mut s = status("ok");
    s.insert("mpeg".into(), f.mpeg_value());
    s.insert("layer".into(), LAYER.into());
    s.insert("rate".into(), h.rate.into());
    s.insert("channels".into(), h.channels.into());
    s.insert("kbps".into(), h.kbps.into());
    s.insert("frames".into(), f.walk.frames.len().into());
    s.insert("samples_per_frame".into(), h.samples_per_frame.into());
    s.insert("truncated_last".into(), f.walk.truncated_last.into());
    s.insert("pcm_frames".into(), f.pcm_frames().into());
    s
}
