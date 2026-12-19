//! Video: Bink 1 playback per `video`, decoded by FFmpeg loaded at run time.
//!
//! * [`bik`]: the file header and frame index, read by the engine (frame count, rate, audio packet budgets).
//! * [`ffi`]: the FFmpeg calls (`libloading`, hand-written declarations; no binding crate).
//! * [`yuv`]: the exact integer YUV -> RGB rule of §6 and the copy of §5 (32-bit and RGB565).
//! * [`wait`]: the wait law of §7.
//! * [`bink`]: playback state, frame stepping, the game loop of §8 and the sound routed to the mixer.

pub mod bik;
pub mod bink;
pub mod ffi;
pub mod wait;
pub mod yuv;

pub use bink::{Playback, SharedMixer, Step, VideoSystem};

/// Errors of the video layer.
#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("bad video file: {0}")]
    Format(String),
    #[error("video library: {0}")]
    Library(String),
    #[error("video decode: {0}")]
    Decode(String),
}
