//! Bink playback (video spec §4-§9): the playback state, frame stepping, copy, the wait clock and the sound routed
//! to the engine mixer.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use vtm_audio::{FeedId, Mixer};

use crate::VideoError;
use crate::bik::BinkHeader;
use crate::ffi::{Demuxer, Ffmpeg, Unit};
use crate::wait::WaitClock;
use crate::yuv::{self, Picture, Terms};

/// The engine mixer shared with the video player (its sound is a fed voice of the mixer, §9.1).
pub type SharedMixer = Arc<Mutex<Mixer>>;

/// The SDK value of "no frame decoded yet".
pub const NO_FRAME: u32 = u32::MAX;

/// Open flag the game passes for some in-bitmap playbacks (preload); it changes no observable result.
pub const OPEN_PRELOAD: u32 = 0x2000;

/// Float → signed 16-bit sample: clamp(round_half_away(32768 · x), −32768, 32767).
pub fn sample_to_s16(x: f32) -> i16 {
    (f64::from(x) * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

/// One decoded frame in file order: its picture (None for a header-only source) and the played sound of its audio
/// packet (interleaved 16-bit, already cut to the packet budget of §9.2).
pub struct DecodedFrame {
    pub picture: Option<Picture>,
    pub sound: Vec<i16>,
}

/// Where decoded frames come from.
pub trait FrameSource: Send {
    /// Decode the next frame in file order; None after the last one.
    fn next_frame(&mut self) -> Result<Option<DecodedFrame>, VideoError>;
    /// Back to frame 1 with both decoders reset.
    fn rewind(&mut self) -> Result<(), VideoError>;
}

/// Frames decoded by FFmpeg's Bink decoders.
pub struct FfmpegSource {
    ff: Arc<Ffmpeg>,
    path: PathBuf,
    header: BinkHeader,
    with_sound: bool,
    demuxer: Demuxer,
    /// Index (0-based) of the next frame.
    next: usize,
}

impl FfmpegSource {
    pub fn open(
        ff: Arc<Ffmpeg>,
        path: &Path,
        header: BinkHeader,
        with_sound: bool,
    ) -> Result<FfmpegSource, VideoError> {
        let ch = with_sound.then(|| {
            header
                .tracks
                .first()
                .map_or(1, |t| usize::from(t.channels()))
        });
        let demuxer = Demuxer::open(ff.clone(), path, ch)?;
        Ok(FfmpegSource {
            ff,
            path: path.to_path_buf(),
            header,
            with_sound,
            demuxer,
            next: 0,
        })
    }
}

impl FrameSource for FfmpegSource {
    fn next_frame(&mut self) -> Result<Option<DecodedFrame>, VideoError> {
        let mut sound = Vec::new();
        let mut packets = 0;
        loop {
            match self.demuxer.next_unit()? {
                None => return Ok(None),
                Some(Unit::Audio { samples, channels }) => {
                    // Only the first B sample frames of the decoder's output for the packet are played.
                    let budget = if packets == 0 {
                        self.header.audio_budget(self.next)
                    } else {
                        0
                    };
                    let take = (budget * channels).min(samples.len());
                    sound.extend(samples[..take].iter().map(|&x| sample_to_s16(x)));
                    packets += 1;
                }
                Some(Unit::Video(picture)) => {
                    self.next += 1;
                    return Ok(Some(DecodedFrame {
                        picture: Some(picture),
                        sound,
                    }));
                }
            }
        }
    }

    fn rewind(&mut self) -> Result<(), VideoError> {
        let ch = self.with_sound.then(|| {
            self.header
                .tracks
                .first()
                .map_or(1, |t| usize::from(t.channels()))
        });
        self.demuxer = Demuxer::open(self.ff.clone(), &self.path, ch)?;
        self.next = 0;
        Ok(())
    }
}

/// A header-only source: steps through the frames without decoding (the frame pacing can be run without FFmpeg).
pub struct HeaderOnly {
    frames: u32,
    next: u32,
}

impl HeaderOnly {
    pub fn new(frames: u32) -> HeaderOnly {
        HeaderOnly { frames, next: 0 }
    }
}

impl FrameSource for HeaderOnly {
    fn next_frame(&mut self) -> Result<Option<DecodedFrame>, VideoError> {
        if self.next >= self.frames {
            return Ok(None);
        }
        self.next += 1;
        Ok(Some(DecodedFrame {
            picture: None,
            sound: Vec::new(),
        }))
    }

    fn rewind(&mut self) -> Result<(), VideoError> {
        self.next = 0;
        Ok(())
    }
}

/// What one game frame of the game's loop did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// wait() was non-zero: nothing more this game frame.
    Wait,
    /// Frame `frame` was decoded and is ready to copy; `last` = it was frame N of a non-looping playback (the
    /// caller closes the playback after copying it).
    Show { frame: u32, last: bool },
}

/// One playback.
pub struct Playback {
    frames: u32,
    width: u32,
    height: u32,
    rate: (u32, u32),
    source: Box<dyn FrameSource>,
    current: u32,
    last_decoded: Option<u32>,
    /// Frames taken from the source in the current pass.
    source_pos: u32,
    picture: Option<Picture>,
    decoded: u64,
    clock: WaitClock,
    sound: Option<(SharedMixer, FeedId)>,
    terms: Arc<Terms>,
}

impl Playback {
    /// A playback over `source` for a file with header values `frames`, size and rate, opened at clock reading
    /// `open_clock`. With `sound`, the frames' sound is queued on a fed voice of that mixer.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: Box<dyn FrameSource>,
        frames: u32,
        width: u32,
        height: u32,
        rate: (u32, u32),
        open_clock: i64,
        sound: Option<(SharedMixer, FeedId)>,
        terms: Arc<Terms>,
    ) -> Playback {
        Playback {
            frames,
            width,
            height,
            rate,
            source,
            current: 1,
            last_decoded: None,
            source_pos: 0,
            picture: None,
            decoded: 0,
            clock: WaitClock::new(rate.0, rate.1, open_clock),
            sound,
            terms,
        }
    }

    /// (width, height).
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// (rate numerator, rate denominator).
    pub fn rate(&self) -> (u32, u32) {
        self.rate
    }

    /// (current frame number, frame count N).
    pub fn frame_info(&self) -> (u32, u32) {
        (self.current, self.frames)
    }

    /// The last decoded frame number, or [`NO_FRAME`].
    pub fn last_decoded(&self) -> u32 {
        self.last_decoded.unwrap_or(NO_FRAME)
    }

    /// D of §7: frames decoded so far by this playback.
    pub fn decoded_count(&self) -> u64 {
        self.decoded
    }

    /// The wait clock (for diagnostics).
    pub fn wait_clock(&self) -> &WaitClock {
        &self.clock
    }

    /// The decoded picture of the last decoded frame.
    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    /// Do frame: decode the current frame unless it is already the decoded one. Returns 0.
    pub fn do_frame(&mut self) -> Result<i32, VideoError> {
        if self.last_decoded == Some(self.current) {
            return Ok(0);
        }
        if self.current <= self.source_pos {
            // After a wrap: decoding restarts at frame 1 with both decoders reset; the sound of the new pass is
            // played like the first pass.
            self.source.rewind()?;
            self.source_pos = 0;
            if let Some((mixer, feed)) = &self.sound {
                mixer
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .feed_pass(*feed);
            }
        }
        while self.source_pos < self.current {
            let Some(f) = self.source.next_frame()? else {
                return Err(VideoError::Decode(format!(
                    "frame {} missing",
                    self.source_pos + 1
                )));
            };
            self.source_pos += 1;
            if let Some((mixer, feed)) = &self.sound
                && !f.sound.is_empty()
            {
                mixer
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .feed(*feed, &f.sound);
            }
            if f.picture.is_some() {
                self.picture = f.picture;
            }
        }
        self.last_decoded = Some(self.current);
        self.decoded += 1;
        Ok(0)
    }

    /// Next frame: current + 1, wrapping to 1 after frame N.
    pub fn next_frame(&mut self) {
        self.current = if self.current >= self.frames {
            1
        } else {
            self.current + 1
        };
    }

    /// Wait: 1 = too early to show the current frame, 0 = show it.
    pub fn wait(&mut self, now: i64) -> i32 {
        self.clock.wait(now, self.decoded, self.current).wait
    }

    /// Copy to buffer. Returns 0 and writes nothing before the first decode, for a surface format other than
    /// 3 or 10, or for a negative position; 1 when it copied.
    pub fn copy(
        &self,
        dest: &mut [u8],
        pitch: usize,
        dest_height: usize,
        x: i64,
        y: i64,
        flags: u32,
    ) -> i32 {
        match &self.picture {
            Some(p) if self.last_decoded.is_some() => {
                yuv::copy(&self.terms, p, dest, pitch, dest_height, x, y, flags)
            }
            _ => 0,
        }
    }

    /// One game frame of the game's loop: wait; when it is time, do frame and step (next frame, or report
    /// the last frame of a non-looping playback). The caller copies [`Playback::picture`] on `Show`.
    pub fn game_step(&mut self, now: i64, looping: bool) -> Result<Step, VideoError> {
        if self.wait(now) != 0 {
            return Ok(Step::Wait);
        }
        self.do_frame()?;
        let frame = self.current;
        let last = frame == self.frames && !looping;
        if !last {
            self.next_frame();
        }
        Ok(Step::Show { frame, last })
    }

    /// The fed voice of the playback's sound, if any.
    pub fn sound_voice(&self) -> Option<FeedId> {
        self.sound.as_ref().map(|s| s.1)
    }

    /// Close: the playback ends and its sound stops at once (queued sound is dropped).
    pub fn close(self) {}
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Some((mixer, feed)) = self.sound.take() {
            mixer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .close_feed(feed);
        }
    }
}

/// The video player: FFmpeg, the sound output and the colour tables.
pub struct VideoSystem {
    ff: Option<Arc<Ffmpeg>>,
    sound: Option<SharedMixer>,
    terms: Arc<Terms>,
}

impl VideoSystem {
    /// A player decoding with `ff` (None: only header-only playbacks can be opened).
    pub fn new(ff: Option<Arc<Ffmpeg>>) -> VideoSystem {
        VideoSystem {
            ff,
            sound: None,
            terms: Arc::new(Terms::new()),
        }
    }

    /// Set sound output to the game's digital driver (the engine mixer). Returns 1. Playbacks opened afterwards
    /// play their first audio track.
    pub fn set_sound_output(&mut self, mixer: SharedMixer) -> i32 {
        self.sound = Some(mixer);
        1
    }

    /// Open a `.bik` file (flags 0 or [`OPEN_PRELOAD`]) at clock reading `now`. Fails when the file cannot be read
    /// or is not Bink 1.
    pub fn open(&self, path: &Path, flags: u32, now: i64) -> Result<Playback, VideoError> {
        let _ = flags;
        let bytes = std::fs::read(path)
            .map_err(|e| VideoError::Format(format!("{}: {e}", path.display())))?;
        let header = BinkHeader::parse(&bytes)?;
        let ff = self
            .ff
            .clone()
            .ok_or_else(|| VideoError::Library("FFmpeg not loaded".into()))?;
        let track = header
            .tracks
            .first()
            .copied()
            .filter(|t| (1..=2).contains(&t.channels()));
        let sound = match (&self.sound, track) {
            (Some(m), Some(t)) => {
                let feed = m
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .open_feed(t.rate, t.channels());
                Some((m.clone(), feed))
            }
            _ => None,
        };
        let (frames, w, h, rate) = (
            header.frames,
            header.width,
            header.height,
            (header.rate_num, header.rate_den),
        );
        let source = FfmpegSource::open(ff, path, header, sound.is_some())?;
        Ok(Playback::new(
            Box::new(source),
            frames,
            w,
            h,
            rate,
            now,
            sound,
            self.terms.clone(),
        ))
    }

    /// Open a playback that steps through the header's frames without decoding (frame pacing only).
    pub fn open_header_only(&self, header: &BinkHeader, now: i64) -> Playback {
        Playback::new(
            Box::new(HeaderOnly::new(header.frames)),
            header.frames,
            header.width,
            header.height,
            (header.rate_num, header.rate_den),
            now,
            None,
            self.terms.clone(),
        )
    }
}
