//! Audio: the engine mixer of `mixer` and its OpenAL Soft output (loaded at run time).
//!
//! * [`mixer`]: the software mixer (2D samples, Fast 2D positional samples, streams, the fed video voice) on one
//!   stereo 16-bit bus mixed in 180-frame fragments, with the virtual clock of test mode. See the module docs for the
//!   call-timing decision (calls snap to the fragment grid).
//! * [`law`]: the integer gain law, the summed floor and the positional law.
//! * [`voice`]: loops and the rate converter with its fragment restarts.
//! * [`wav`], [`mp3`]: the decoders (PCM 16-bit WAV; MP3 through the pure-Rust `nanomp3-core`).
//! * [`assets`]: the game's sound assets on top of the decoders: the WAV chunk walk and game view,
//!   MP3 facts, decoding to the mixer's
//!   [`voice::Pcm`], the durations the game uses, and the `wav` / `mp3` loaded-data summaries.
//! * [`game`]: the game's voice requests before the library (mixer §1.1: per-sound cap, range test, allocation,
//!   nominal rate).
//! * [`info`]: the values the sound library returns to the game.
//! * [`openal`]: output of the finished bus through OpenAL Soft (`libloading`), including the loopback device for
//!   offline renders.

pub mod assets;
pub mod cave;
pub mod game;
pub mod info;
pub mod law;
pub mod mixer;
pub mod mp3;
pub mod openal;
pub mod voice;
pub mod wav;

pub use mixer::{Clock, FeedId, Mixer, Sample3dId, SampleId, StreamId};

/// Errors of the audio layer.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("bad sound file: {0}")]
    Format(String),
    #[error("audio library: {0}")]
    Library(String),
    #[error("audio device: {0}")]
    Device(String),
}
