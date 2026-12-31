//! The engine mixer: 2D samples, Fast 2D positional samples, streams and fed voices mixed
//! on one stereo 16-bit bus, in fragments of 180 frames.
//!
//! **Call timing (decision for the open point "do call times snap to the 180-frame grid?"): yes.** The mixer only
//! ever mixes whole fragments, and every call (start, end, volume, pan, master, position, listener, ...) changes state
//! that the *next unmixed* fragment reads. A call therefore takes effect at bus frame ⌈t / 180⌉ · 180, the first
//! fragment boundary at or after the bus position of the call, never in the middle of a fragment. This is what the
//! original does in DirectSound mode (it mixes 180-frame fragments ahead of the play position and a call takes effect
//! at the write position, mixer §5.4), it keeps the down-sampling restart grid and the per-fragment 3D state
//! well defined, and the loopback scenes (event times are multiples of 180) are unaffected. In test mode the
//! game-visible values do not depend on it: voice status and stream position follow the virtual clock formula of
//! §10.2 (frames since the start call on the clock), not the snapped mixing position.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::cave::{self, Emitter, Room};
use crate::info::{self, FileKind, StreamInfo};
use crate::law::{self, Listener, Vec3};
use crate::voice::{Out, Pcm, Play, Source};
use crate::{AudioError, mp3, wav};

/// Frames per mixer fragment (mixer §5.4).
pub const FRAGMENT: u64 = 180;

/// Voice status values (mixer §10.1).
pub const STATUS_DONE: i32 = 2;
pub const STATUS_PLAYING: i32 = 4;
/// A paused stream (rev 3; the game never pauses one).
pub const STATUS_STOPPED: i32 = 8;

/// How the mixer's time advances (mixer §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// The mixer follows the output device: frames are mixed when the output asks for them.
    Device,
    /// Test mode: the virtual clock. At game frame f the mixer has advanced to output frame
    /// N(f) = ⌊f · step_ms · rate / 1000⌋.
    Virtual { step_ms: u32 },
}

/// A 2D sample handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SampleId(pub usize);
/// A Fast 2D (3D) sample handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sample3dId(pub usize);
/// A stream handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StreamId(pub usize);
/// A fed voice (the video sound; not game-visible).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeedId(pub usize);

/// Per-voice positional state of a 3D sample.
#[derive(Clone, Copy, Debug)]
struct Placement {
    position: Vec3,
    min: f32,
    max: f32,
    effects: f32,
}

/// Playback groups sit above the authored gain, distance and ducking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bus {
    #[default]
    Effects,
    Music,
    Ambience,
    Dialogue,
    /// Touches of the Redemption Gate interface.
    Interface,
}

/// Percentage levels for the live output, independent of sample position
/// and game clocks. At unity the original integer mix is bit-exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub master: u8,
    pub effects: u8,
    pub music: u8,
    pub ambience: u8,
    pub dialogue: u8,
    pub interface: u8,
}
impl Default for Levels {
    fn default() -> Self {
        Self {
            master: 100,
            effects: 100,
            music: 100,
            ambience: 100,
            dialogue: 100,
            interface: 100,
        }
    }
}
impl Levels {
    fn gains(self, bus: Bus, pair: [i64; 2]) -> [i64; 2] {
        let factor = match bus {
            Bus::Effects => self.effects,
            Bus::Music => self.music,
            Bus::Ambience => self.ambience,
            Bus::Dialogue => self.dialogue,
            Bus::Interface => self.interface,
        };
        if factor >= 100 {
            pair
        } else {
            pair.map(|v| v * i64::from(factor) / 100)
        }
    }
}

/// The state shared by every kind of voice.
struct Voice {
    bus: Bus,
    source: Option<Source>,
    rate: u32,
    volume: i32,
    pan: i32,
    loops: u32,
    play: Option<Play>,
    /// Virtual clock: N at the start call.
    started_at: Option<u64>,
    /// Virtual clock: frames of the closed hold intervals (3D voice out of range, paused stream), from call to call
    /// on the virtual clock; they do not count in n of §10.2 (rev 3).
    held: u64,
    /// Virtual clock: N at the call that began the current hold, while the voice is held.
    held_since: Option<u64>,
    paused: bool,
    /// 3D voice out of range: silent, play position paused. Decided by calls, not continuously.
    out_of_range: bool,
    placement: Option<Placement>,
    emitter: Option<Emitter>,
    /// Total ms of the file (mixer §4.3: the same value as the stream's total ms).
    total_ms: u64,
}

impl Voice {
    fn new(volume: i32, rate: u32) -> Voice {
        Voice {
            bus: Bus::Effects,
            source: None,
            rate,
            volume,
            pan: 64,
            loops: 1,
            play: None,
            started_at: None,
            held: 0,
            held_since: None,
            paused: false,
            out_of_range: false,
            placement: None,
            emitter: None,
            total_ms: 0,
        }
    }

    fn stop(&mut self) {
        self.play = None;
        self.started_at = None;
        self.paused = false;
        self.out_of_range = false;
        self.held = 0;
        self.held_since = None;
    }

    /// Whether the voice is playing (started and not finished).
    fn playing(&self) -> bool {
        self.play.as_ref().is_some_and(|p| !p.finished)
    }

    /// Whether the voice is held (silent, play position paused).
    fn is_held(&self) -> bool {
        self.paused || self.out_of_range
    }

    /// Change the held state (mixing: from the next fragment; virtual clock: from N = `at`).
    fn set_held(&mut self, paused: bool, out_of_range: bool, at: u64) {
        let was = self.is_held();
        self.paused = paused;
        self.out_of_range = out_of_range;
        match (was, self.is_held()) {
            (false, true) => self.held_since = Some(at),
            (true, false) => {
                if let Some(s) = self.held_since.take() {
                    self.held += at.saturating_sub(s);
                }
            }
            _ => {}
        }
    }

    /// Held frames up to output frame `now`.
    fn held_frames(&self, now: u64) -> u64 {
        self.held + self.held_since.map_or(0, |s| now.saturating_sub(s))
    }
}

/// The range test of §8.2 (rev 3), made by a position, distance or listener-position call: out of range when d > max;
/// max = 0 is silent at every distance.
fn out_of_range(listener: &Listener, v: &Voice) -> bool {
    let Some(pl) = v.placement else { return false };
    pl.max == 0.0 || law::positional(listener, pl.position, v.volume, pl.min, pl.max).out_of_range
}

/// A stream: a voice plus its file information.
struct Stream {
    voice: Voice,
    info: StreamInfo,
}

/// The Fast 2D provider while it is open.
struct Provider {
    room_type: i32,
    listener: Listener,
    samples: Vec<Option<Voice>>,
}

/// The engine mixer.
pub struct Mixer {
    rate: u32,
    clock: Clock,
    /// Bus frames mixed so far (a multiple of [`FRAGMENT`]).
    bus_frame: u64,
    /// Virtual clock: the current N(f).
    now: u64,
    /// Mixed frames not yet taken by the output (interleaved stereo).
    queue: VecDeque<i16>,
    /// Cap on the queue in virtual mode when nobody drains it (frames).
    queue_cap: usize,
    master: i32,
    levels: Levels,
    prefs: [i32; info::PREFERENCE_COUNT],
    samples: Vec<Option<Voice>>,
    provider: Option<Provider>,
    streams: Vec<Option<Stream>>,
    feeds: Vec<Option<Voice>>,
    room: Option<Room>,
    /// The air around the voices of a scene where no room of its own rings.
    air: Option<Room>,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer::new(info::DRIVER_RATE, Clock::Device)
    }
}

/// Decode a file image into a voice source; also returns its total ms (mixer §4.3).
fn load_source(bytes: Arc<[u8]>, kind: FileKind) -> Result<(Source, u64), AudioError> {
    let total_ms = info::stream_info(&bytes, kind, 0)?.total_ms;
    Ok((load_pcm_or_mp3(bytes, kind)?, total_ms))
}

fn load_pcm_or_mp3(bytes: Arc<[u8]>, kind: FileKind) -> Result<Source, AudioError> {
    match kind {
        FileKind::Wav => {
            let size = wav::image_size(&bytes);
            let image = &bytes[..size];
            let w = wav::parse(image)?;
            let samples = wav::samples(image, &w);
            Ok(Source::Pcm {
                pcm: Pcm {
                    samples: samples.into(),
                    channels: w.channels,
                },
                rate: w.rate,
            })
        }
        FileKind::Mp3 => {
            let info = mp3::walk(&bytes)?;
            Ok(Source::Mp3 {
                bytes,
                info: Arc::new(info),
            })
        }
    }
}

impl Mixer {
    /// Open the driver at bus rate `rate` (the game opens 22,050 Hz, mixer §1).
    pub fn new(rate: u32, clock: Clock) -> Mixer {
        let mut prefs = [0; info::PREFERENCE_COUNT];
        prefs[..info::PREFERENCE_DEFAULTS.len()].copy_from_slice(&info::PREFERENCE_DEFAULTS);
        Mixer {
            rate,
            clock,
            bus_frame: 0,
            now: 0,
            queue: VecDeque::new(),
            queue_cap: rate as usize * 4,
            master: 127,
            levels: Levels::default(),
            prefs,
            samples: Vec::new(),
            provider: None,
            streams: Vec::new(),
            feeds: Vec::new(),
            room: None,
            air: None,
        }
    }

    // ---- library and driver -------------------------------------------------------------------------------------

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }

    /// Preference value (0 for indexes outside 0..63).
    pub fn preference(&self, index: u32) -> i32 {
        self.prefs.get(index as usize).copied().unwrap_or(0)
    }

    /// Set a preference; returns the previous value.
    pub fn set_preference(&mut self, index: u32, value: i32) -> i32 {
        match self.prefs.get_mut(index as usize) {
            Some(p) => std::mem::replace(p, value),
            None => 0,
        }
    }

    /// The driver's configuration: (rate, format, name) (mixer §3.2).
    pub fn configuration(&self) -> (u32, i32, &'static str) {
        (self.rate, info::DRIVER_FORMAT, info::DRIVER_NAME)
    }

    /// Master volume as set (it reads back the value set; it mixes clamped to 0..127).
    pub fn master_volume(&self) -> i32 {
        self.master
    }

    pub fn set_master_volume(&mut self, v: i32) {
        self.master = v;
    }

    // ---- 2D samples ---------------------------------------------------------------------------------------------

    /// Allocate a 2D sample handle (at most preference 1 = 64 of them); None when none is left.
    pub fn alloc_sample(&mut self) -> Option<SampleId> {
        let limit = self.preference(1).max(0) as usize;
        let vol = law::clamp127(self.preference(2));
        if let Some(i) = self.samples.iter().position(Option::is_none) {
            self.samples[i] = Some(Voice::new(vol, 11025));
            return Some(SampleId(i));
        }
        if self.samples.len() >= limit {
            return None;
        }
        self.samples.push(Some(Voice::new(vol, 11025)));
        Some(SampleId(self.samples.len() - 1))
    }

    /// Release a handle; releasing a null handle (None) has no effect.
    pub fn release_sample(&mut self, id: Option<SampleId>) {
        if let Some(slot) = id.and_then(|id| self.samples.get_mut(id.0)) {
            *slot = None;
        }
    }

    fn sample(&mut self, id: SampleId) -> Option<&mut Voice> {
        self.samples.get_mut(id.0)?.as_mut()
    }

    /// Init: volume 127, pan 64, playback rate 11,025, loop count 1, status done (mixer §4.1).
    pub fn init_sample(&mut self, id: SampleId) {
        let vol = law::clamp127(self.preference(2));
        if let Some(v) = self.sample(id) {
            *v = Voice::new(vol, 11025);
        }
    }

    /// Set file (memory image). Sets the playback rate to the file's rate; returns 1 on success, 0 otherwise.
    pub fn set_sample_file(&mut self, id: SampleId, bytes: Arc<[u8]>, kind: FileKind) -> i32 {
        let Ok((src, total_ms)) = load_source(bytes, kind) else {
            return 0;
        };
        match self.sample(id) {
            Some(v) => {
                v.stop();
                v.rate = src.rate();
                v.source = Some(src);
                v.total_ms = total_ms;
                1
            }
            None => 0,
        }
    }

    pub fn set_levels(&mut self, levels: Levels) {
        self.levels = levels;
    }

    pub fn levels(&self) -> Levels {
        self.levels
    }

    pub fn set_sample_bus(&mut self, id: SampleId, bus: Bus) {
        if let Some(v) = self.sample(id) {
            v.bus = bus;
        }
    }

    pub fn set_stream_bus(&mut self, id: StreamId, bus: Bus) {
        if let Some(s) = self.stream(id) {
            s.voice.bus = bus;
        }
    }

    pub fn set_sample_volume(&mut self, id: SampleId, vol: i32) {
        if let Some(v) = self.sample(id) {
            v.volume = law::clamp127(vol);
        }
    }

    pub fn set_sample_pan(&mut self, id: SampleId, pan: i32) {
        if let Some(v) = self.sample(id) {
            v.pan = law::clamp127(pan);
        }
    }

    pub fn set_sample_rate(&mut self, id: SampleId, rate: u32) {
        if let Some(v) = self.sample(id) {
            v.rate = rate;
        }
    }

    pub fn set_sample_loops(&mut self, id: SampleId, loops: u32) {
        if let Some(v) = self.sample(id) {
            v.loops = loops;
        }
    }

    /// (volume, pan, playback rate, loop count).
    pub fn sample_settings(&self, id: SampleId) -> Option<(i32, i32, u32, u32)> {
        let v = self.samples.get(id.0)?.as_ref()?;
        Some((v.volume, v.pan, v.rate, v.loops))
    }

    pub fn start_sample(&mut self, id: SampleId) {
        let now = self.now;
        if let Some(v) = self.sample(id) {
            start_voice(v, now);
        }
    }

    pub fn end_sample(&mut self, id: SampleId) {
        if let Some(v) = self.sample(id) {
            v.stop();
        }
    }

    pub fn sample_status(&self, id: SampleId) -> i32 {
        self.samples
            .get(id.0)
            .and_then(Option::as_ref)
            .map_or(STATUS_DONE, |v| self.status_of(v))
    }

    /// (current ms, total ms) of a 2D sample.
    pub fn sample_ms(&self, id: SampleId) -> (u64, u64) {
        self.samples
            .get(id.0)
            .and_then(Option::as_ref)
            .map_or((0, 0), |v| self.ms_of(v))
    }

    /// Start offset in source frames of a playing 2D sample (applied before its first output frame).
    pub fn set_sample_offset(&mut self, id: SampleId, frames: u64) {
        let rate = self.rate;
        if let Some(p) = self.sample(id).and_then(|v| v.play.as_mut()) {
            p.skip(frames, rate);
        }
    }

    // ---- 3D provider and samples --------------------------------------------------------------------------------

    /// Open provider `index` of [`info::PROVIDERS`]; returns the open result (0 = success, only Fast 2D).
    pub fn open_provider(&mut self, index: usize) -> i32 {
        let Some(&(_, result)) = info::PROVIDERS.get(index) else {
            return -1;
        };
        if index == info::FAST_2D && self.provider.is_none() {
            self.provider = Some(Provider {
                room_type: 0,
                listener: Listener::default(),
                samples: Vec::new(),
            });
        }
        result
    }

    pub fn close_provider(&mut self) {
        self.provider = None;
    }

    /// Room type (−1 while the provider is not open, mixer §9).
    pub fn room_type(&self) -> i32 {
        self.provider.as_ref().map_or(-1, |p| p.room_type)
    }

    pub fn set_room_type(&mut self, room: i32) {
        if let Some(p) = self.provider.as_mut() {
            p.room_type = room;
        }
    }

    /// Speaker type: −1 (mixer §3.3).
    pub fn speaker_type(&self) -> i32 {
        -1
    }

    /// Provider attribute by name ("Maximum supported samples", "Version").
    pub fn provider_attribute(&self, name: &str) -> Option<i32> {
        match name {
            "Maximum supported samples" => Some(info::FAST_2D_SAMPLES as i32),
            "Version" => Some(info::FAST_2D_VERSION),
            _ => None,
        }
    }

    /// 3D sample attribute by name: the listed ones read 0.0; an unknown name gives None (output left untouched).
    pub fn sample3d_attribute(&self, name: &str) -> Option<f32> {
        info::FAST_2D_SAMPLE_ATTRIBUTES
            .contains(&name)
            .then_some(0.0)
    }

    /// Set the listener position; every playing 3D voice makes the range test of §8.2 (rev 3).
    pub fn set_listener_position(&mut self, pos: Vec3) {
        let at = self.now;
        if let Some(p) = self.provider.as_mut() {
            p.listener.position = pos;
            for v in p.samples.iter_mut().flatten() {
                retest_range(&p.listener, v, at);
            }
        }
    }

    /// Set the listener orientation. It does not change d and makes no range test (mixer §14 item 3: the engine
    /// re-tests on the three calls of §8.2 only).
    pub fn set_listener_orientation(&mut self, front: Vec3, up: Vec3) {
        if let Some(p) = self.provider.as_mut() {
            p.listener.front = front;
            p.listener.up = up;
        }
    }

    /// Allocate a 3D sample (16 with Fast 2D; none while the provider is not open).
    pub fn alloc_sample3d(&mut self) -> Option<Sample3dId> {
        let p = self.provider.as_mut()?;
        let mut v = Voice::new(127, 22050);
        v.placement = Some(Placement {
            position: [0.0; 3],
            min: 0.0,
            max: 0.0,
            effects: 0.0,
        });
        if let Some(i) = p.samples.iter().position(Option::is_none) {
            p.samples[i] = Some(v);
            return Some(Sample3dId(i));
        }
        if p.samples.len() >= info::FAST_2D_SAMPLES {
            return None;
        }
        p.samples.push(Some(v));
        Some(Sample3dId(p.samples.len() - 1))
    }

    pub fn release_sample3d(&mut self, id: Sample3dId) {
        if let Some(slot) = self.provider.as_mut().and_then(|p| p.samples.get_mut(id.0)) {
            *slot = None;
        }
    }

    fn sample3d(&mut self, id: Sample3dId) -> Option<&mut Voice> {
        self.provider.as_mut()?.samples.get_mut(id.0)?.as_mut()
    }

    pub fn set_sample3d_file(&mut self, id: Sample3dId, bytes: Arc<[u8]>, kind: FileKind) -> i32 {
        let Ok((src, total_ms)) = load_source(bytes, kind) else {
            return 0;
        };
        match self.sample3d(id) {
            Some(v) => {
                v.stop();
                v.rate = src.rate();
                v.source = Some(src);
                v.total_ms = total_ms;
                1
            }
            None => 0,
        }
    }

    /// Set the position; a playing voice makes the range test of §8.2 (rev 3) from the fragment of the call.
    pub fn set_sample3d_position(&mut self, id: Sample3dId, pos: Vec3) {
        self.place3d(id, |pl| pl.position = pos);
    }

    /// Set the distances; a playing voice makes the range test of §8.2 (rev 3) from the fragment of the call.
    pub fn set_sample3d_distances(&mut self, id: Sample3dId, max: f32, min: f32) {
        self.place3d(id, |pl| {
            pl.max = max;
            pl.min = min;
        });
    }

    fn place3d(&mut self, id: Sample3dId, f: impl FnOnce(&mut Placement)) {
        let at = self.now;
        let Some(p) = self.provider.as_mut() else {
            return;
        };
        let Some(v) = p.samples.get_mut(id.0).and_then(Option::as_mut) else {
            return;
        };
        if let Some(pl) = v.placement.as_mut() {
            f(pl);
        }
        retest_range(&p.listener, v, at);
    }

    /// Whether a playing 3D voice is out of range (silent, play position paused; §8.2 rev 3).
    pub fn sample3d_out_of_range(&self, id: Sample3dId) -> Option<bool> {
        let v = self.provider.as_ref()?.samples.get(id.0)?.as_ref()?;
        Some(v.playing() && v.out_of_range)
    }

    /// (max, min) distances.
    pub fn sample3d_distances(&self, id: Sample3dId) -> Option<(f32, f32)> {
        let pl = self
            .provider
            .as_ref()?
            .samples
            .get(id.0)?
            .as_ref()?
            .placement?;
        Some((pl.max, pl.min))
    }

    pub fn set_sample3d_volume(&mut self, id: Sample3dId, vol: i32) {
        if let Some(v) = self.sample3d(id) {
            v.volume = law::clamp127(vol);
        }
    }

    pub fn set_sample3d_loops(&mut self, id: Sample3dId, loops: u32) {
        if let Some(v) = self.sample3d(id) {
            v.loops = loops;
        }
    }

    /// Effects level (kept; no reverb is produced for the game's settings, mixer §9).
    pub fn set_sample3d_effects(&mut self, id: Sample3dId, level: f32) {
        if let Some(pl) = self.sample3d(id).and_then(|v| v.placement.as_mut()) {
            pl.effects = level;
        }
    }

    /// (volume, playback rate, loop count).
    pub fn sample3d_settings(&self, id: Sample3dId) -> Option<(i32, u32, u32)> {
        let v = self.provider.as_ref()?.samples.get(id.0)?.as_ref()?;
        Some((v.volume, v.rate, v.loops))
    }

    /// Start a 3D sample at the call (design of §8.5 rev 3). A start makes no range test: the voice is in range
    /// whatever its distance until the next call of §8.2, except that max = 0 is silent from the start.
    pub fn start_sample3d(&mut self, id: Sample3dId) {
        let now = self.now;
        if let Some(v) = self.sample3d(id) {
            start_voice(v, now);
            if v.play.is_some() && v.placement.is_some_and(|pl| pl.max == 0.0) {
                v.set_held(false, true, now);
            }
        }
    }

    pub fn end_sample3d(&mut self, id: Sample3dId) {
        if let Some(v) = self.sample3d(id) {
            v.stop();
        }
    }

    pub fn sample3d_status(&self, id: Sample3dId) -> i32 {
        self.provider
            .as_ref()
            .and_then(|p| p.samples.get(id.0))
            .and_then(Option::as_ref)
            .map_or(STATUS_DONE, |v| self.status_of(v))
    }

    /// Start offset in source frames of a playing 3D sample (applied before its first output frame).
    pub fn set_sample3d_offset(&mut self, id: Sample3dId, frames: u64) {
        let rate = self.rate;
        if let Some(p) = self.sample3d(id).and_then(|v| v.play.as_mut()) {
            p.skip(frames, rate);
        }
    }

    /// Move a playing 3D sample to source frame `frame` of its first pass (a comparison aid for the play-position
    /// offset of §8.5; not a game call). The virtual clock's n is not changed.
    pub fn seek_sample3d(&mut self, id: Sample3dId, frame: u64) {
        let rate = self.rate;
        if let Some(v) = self.sample3d(id) {
            let (Some(src), Some(old)) = (v.source.as_ref(), v.play.as_ref()) else {
                return;
            };
            if old.finished {
                return;
            }
            let mut play = Play::new(src, v.loops);
            play.skip(frame, rate);
            v.play = Some(play);
        }
    }

    /// The source frame the next output frame of a 3D sample reads (within its pass).
    pub fn sample3d_source_frame(&self, id: Sample3dId) -> Option<u64> {
        let v = self.provider.as_ref()?.samples.get(id.0)?.as_ref()?;
        Some(v.play.as_ref()?.source_frame(self.rate))
    }

    /// The left and right gains (1/2048 units) a 3D sample mixes with in the next fragment; (0, 0) when silent or not
    /// playing.
    pub fn sample3d_gains(&self, id: Sample3dId) -> Option<[i64; 2]> {
        let p = self.provider.as_ref()?;
        let v = p.samples.get(id.0)?.as_ref()?;
        let pl = v.placement?;
        if v.play.as_ref().is_none_or(|p| p.finished) {
            return Some([0, 0]);
        }
        if v.out_of_range {
            return Some([0, 0]);
        }
        let pos = law::positional(&p.listener, pl.position, v.volume, pl.min, pl.max);
        Some(law::side_gains(pos.volume, pos.pan, self.master))
    }

    // ---- streams ------------------------------------------------------------------------------------------------

    /// Open a stream from a file image with memory request `request` (mixer §4.3). Status 2, volume 127, pan 64,
    /// loop count 1.
    pub fn open_stream(
        &mut self,
        bytes: Arc<[u8]>,
        kind: FileKind,
        request: u32,
    ) -> Result<StreamId, AudioError> {
        let info = info::stream_info(&bytes, kind, request)?;
        let src = load_pcm_or_mp3(bytes, kind)?;
        let mut voice = Voice::new(127, src.rate());
        voice.source = Some(src);
        voice.total_ms = info.total_ms;
        let s = Some(Stream { voice, info });
        if let Some(i) = self.streams.iter().position(Option::is_none) {
            self.streams[i] = s;
            return Ok(StreamId(i));
        }
        self.streams.push(s);
        Ok(StreamId(self.streams.len() - 1))
    }

    pub fn close_stream(&mut self, id: StreamId) {
        if let Some(slot) = self.streams.get_mut(id.0) {
            *slot = None;
        }
    }

    fn stream(&mut self, id: StreamId) -> Option<&mut Stream> {
        self.streams.get_mut(id.0)?.as_mut()
    }

    pub fn stream_info(&self, id: StreamId) -> Option<StreamInfo> {
        Some(self.streams.get(id.0)?.as_ref()?.info)
    }

    pub fn set_stream_volume(&mut self, id: StreamId, vol: i32) {
        if let Some(s) = self.stream(id) {
            s.voice.volume = law::clamp127(vol);
        }
    }

    pub fn set_stream_pan(&mut self, id: StreamId, pan: i32) {
        if let Some(s) = self.stream(id) {
            s.voice.pan = law::clamp127(pan);
        }
    }

    pub fn set_stream_loops(&mut self, id: StreamId, loops: u32) {
        if let Some(s) = self.stream(id) {
            s.voice.loops = loops;
        }
    }

    /// (volume, pan, loop count).
    pub fn stream_settings(&self, id: StreamId) -> Option<(i32, i32, u32)> {
        let s = self.streams.get(id.0)?.as_ref()?;
        Some((s.voice.volume, s.voice.pan, s.voice.loops))
    }

    /// Start: complete passes from decoded frame 0 (mixer §6.2).
    pub fn start_stream(&mut self, id: StreamId) {
        let now = self.now;
        if let Some(s) = self.stream(id) {
            start_voice(&mut s.voice, now);
        }
    }

    /// Pause (true) or resume (false) a started stream (the game never pauses one, mixer §1; §10.2 rev 3: status 8
    /// while paused, current ms frozen, paused frames not counted in n). Takes effect from the next fragment.
    pub fn pause_stream(&mut self, id: StreamId, on: bool) {
        let at = self.now;
        if let Some(s) = self.stream(id)
            && s.voice.play.is_some()
        {
            s.voice.set_held(on, false, at);
        }
    }

    pub fn stream_status(&self, id: StreamId) -> i32 {
        self.streams
            .get(id.0)
            .and_then(Option::as_ref)
            .map_or(STATUS_DONE, |s| {
                let st = self.status_of(&s.voice);
                if s.voice.paused && st == STATUS_PLAYING {
                    STATUS_STOPPED
                } else {
                    st
                }
            })
    }

    /// (current ms, total ms): current = ⌊frames consumed in the current loop · 1000 / f⌋ (mixer §4.3).
    pub fn stream_ms(&self, id: StreamId) -> (u64, u64) {
        self.streams
            .get(id.0)
            .and_then(Option::as_ref)
            .map_or((0, 0), |s| {
                let (cur, _) = self.ms_of(&s.voice);
                (cur, s.info.total_ms)
            })
    }

    // ---- fed voices (video sound) -------------------------------------------------------------------------------

    /// Open a fed 2D voice at `rate` with 1 or 2 channels, volume 127, pan 64 (video spec §9.1).
    pub fn open_feed(&mut self, rate: u32, channels: u16) -> FeedId {
        let mut v = Voice::new(127, rate);
        v.play = Some(Play::new_feed(channels.clamp(1, 2)));
        if let Some(i) = self.feeds.iter().position(Option::is_none) {
            self.feeds[i] = Some(v);
            return FeedId(i);
        }
        self.feeds.push(Some(v));
        FeedId(self.feeds.len() - 1)
    }

    /// Queue interleaved samples on a fed voice.
    pub fn feed(&mut self, id: FeedId, samples: &[i16]) {
        if let Some(p) = self
            .feeds
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .and_then(|v| v.play.as_mut())
        {
            p.feed.extend(samples.iter().copied());
        }
    }

    /// The samples queued from now on on a fed voice are a new pass (a looping video wrapped, video spec §9.6).
    pub fn feed_pass(&mut self, id: FeedId) {
        if let Some(p) = self
            .feeds
            .get_mut(id.0)
            .and_then(Option::as_mut)
            .and_then(|v| v.play.as_mut())
        {
            p.mark_pass();
        }
    }

    /// Samples queued and not yet mixed.
    pub fn feed_queued(&self, id: FeedId) -> usize {
        self.feeds
            .get(id.0)
            .and_then(Option::as_ref)
            .and_then(|v| v.play.as_ref())
            .map_or(0, |p| p.feed.len())
    }

    /// Close a fed voice: it stops at once and its queued sound is dropped.
    pub fn close_feed(&mut self, id: FeedId) {
        if let Some(slot) = self.feeds.get_mut(id.0) {
            *slot = None;
        }
    }

    // ---- status and the virtual clock ---------------------------------------------------------------------------

    /// Test mode: the game is at frame `f`; the mixer advances to N(f), mixing whole fragments into the
    /// output queue.
    pub fn set_game_frame(&mut self, f: u64) {
        if let Clock::Virtual { step_ms } = self.clock {
            self.now = f * u64::from(step_ms) * u64::from(self.rate) / 1000;
            while self.bus_frame < self.now {
                self.mix_fragment();
            }
            let cap = self.queue_cap * 2;
            if self.queue.len() > cap {
                let drop = self.queue.len() - cap;
                self.queue.drain(..drop);
            }
        }
    }

    /// The virtual clock's current output frame N(f).
    pub fn virtual_frame(&self) -> u64 {
        self.now
    }

    fn status_of(&self, v: &Voice) -> i32 {
        let Some(play) = v.play.as_ref() else {
            return STATUS_DONE;
        };
        match self.clock {
            Clock::Device => {
                if play.finished {
                    STATUS_DONE
                } else {
                    STATUS_PLAYING
                }
            }
            Clock::Virtual { .. } => {
                let Some(start) = v.started_at else {
                    return STATUS_DONE;
                };
                if v.loops == 0 {
                    return STATUS_PLAYING;
                }
                let n = self
                    .now
                    .saturating_sub(start)
                    .saturating_sub(v.held_frames(self.now));
                let len = play.frames_per_pass();
                if u128::from(n) * u128::from(v.rate)
                    < u128::from(len) * u128::from(v.loops) * u128::from(self.rate)
                {
                    STATUS_PLAYING
                } else {
                    STATUS_DONE
                }
            }
        }
    }

    fn ms_of(&self, v: &Voice) -> (u64, u64) {
        let Some(src) = v.source.as_ref() else {
            return (0, 0);
        };
        let f = u64::from(src.rate().max(1));
        let total = v.total_ms;
        let Some(play) = v.play.as_ref() else {
            return (0, total);
        };
        let frame = match (self.clock, v.started_at) {
            (Clock::Virtual { .. }, Some(start)) => {
                let n = self
                    .now
                    .saturating_sub(start)
                    .saturating_sub(v.held_frames(self.now));
                let t = n * u64::from(v.rate) / u64::from(self.rate);
                t % play.frames_per_pass().max(1)
            }
            _ => play.source_frame(self.rate),
        };
        (frame * 1000 / f, total)
    }

    // ---- mixing -------------------------------------------------------------------------------------------------

    /// Bus frames mixed so far (calls take effect at this frame).
    pub fn bus_frame(&self) -> u64 {
        self.bus_frame
    }

    /// Mixed frames waiting in the output queue.
    pub fn queued_frames(&self) -> usize {
        self.queue.len() / 2
    }

    /// Take up to `out.len() / 2` stereo frames. In device mode fragments are mixed as needed and the rest of the
    /// last fragment stays queued; in virtual mode only the frames mixed by the clock are returned. Returns the
    /// number of frames written.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        let want = out.len() / 2 * 2;
        if self.clock == Clock::Device {
            while self.queue.len() < want {
                self.mix_fragment();
            }
        }
        let n = want.min(self.queue.len());
        for (o, s) in out.iter_mut().zip(self.queue.drain(..n)) {
            *o = s;
        }
        n / 2
    }

    /// Mix `frames` bus frames (device mode) and return them.
    pub fn render(&mut self, frames: usize) -> Vec<i16> {
        let mut out = vec![0; frames * 2];
        let n = self.read(&mut out);
        out.truncate(n * 2);
        out
    }

    /// Enter a new cave. Forget the previous space and any unconsumed frames.
    /// The normal engine never calls this and retains its exact integer mix.
    pub fn begin_cave(&mut self) {
        self.queue.clear();
        self.air = None;
        self.room = Some(Room::new(self.rate));
        for v in self.samples.iter_mut().flatten() {
            if v.emitter.take().is_some() {
                v.stop();
            }
        }
    }

    /// Flush outstanding cave reflections and resume the standard room mix.
    pub fn chamber_decay(&mut self, millis: f32) {
        if let Some(room) = &mut self.room {
            room.set_decay(millis);
        }
    }

    pub fn leave_cave(&mut self) {
        self.room = None;
        self.air = None;
        self.queue.clear();
        for v in self.samples.iter_mut().flatten() {
            if v.emitter.take().is_some() {
                v.stop();
            }
        }
    }

    pub(crate) fn cave_active(&self) -> bool {
        self.room.is_some()
    }

    /// Reuse the voice's filter and delay history between position updates.
    pub fn place_sample(&mut self, id: SampleId, p: cave::Source) {
        let rate = self.rate;
        if let Some(v) = self.sample(id) {
            match &mut v.emitter {
                Some(e) => e.aim(p, rate),
                None => v.emitter = Some(Emitter::new(p, rate)),
            }
        }
    }

    /// Give a stream a place in the picture. Streams without one stay centred
    /// and dry, as the original engine plays them.
    pub fn place_stream(&mut self, id: StreamId, p: cave::Speech) {
        let rate = self.rate;
        let Some(s) = self.stream(id) else { return };
        match &mut s.voice.emitter {
            Some(e) => e.aim_speech(p, rate),
            None => s.voice.emitter = Some(Emitter::speech(p, rate)),
        }
        if self.room.is_none() && self.air.is_none() {
            self.air = Some(Room::new(rate));
        }
    }

    /// How long the place answers a voice of a scene.
    pub fn air_decay(&mut self, millis: f32) {
        if let Some(air) = &mut self.air {
            air.set_decay(millis);
        }
    }

    /// Mix one fragment of [`FRAGMENT`] frames into the output queue.
    fn mix_fragment(&mut self) {
        let mut field = [[0f32; 3]; FRAGMENT as usize];
        let mut acc = [[0i64; 2]; FRAGMENT as usize];
        let (rate, base, master) = (self.rate, self.bus_frame, self.master);
        for v in self.samples.iter_mut().flatten() {
            let g = self
                .levels
                .gains(v.bus, law::side_gains(v.volume, v.pan, master));
            if v.emitter.is_some() && self.room.is_some() {
                if !v.playing() {
                    continue;
                }
                let mut local = [[0i64; 2]; FRAGMENT as usize];
                mix_voice(v, g, &mut local, rate, base);
                if let Some(e) = &mut v.emitter {
                    for (sample, out) in local.into_iter().zip(&mut field) {
                        e.place(sample, out);
                    }
                }
            } else {
                mix_voice(v, g, &mut acc, rate, base);
            }
        }
        if let Some(p) = self.provider.as_mut() {
            for v in p.samples.iter_mut().flatten() {
                let Some(pl) = v.placement else { continue };
                if !v.playing() || v.out_of_range {
                    continue;
                }
                let pos = law::positional(&p.listener, pl.position, v.volume, pl.min, pl.max);
                let g = self
                    .levels
                    .gains(v.bus, law::side_gains(pos.volume, pos.pan, master));
                mix_voice(v, g, &mut acc, rate, base);
            }
        }
        for s in self.streams.iter_mut().flatten() {
            if s.voice.paused {
                continue;
            }
            let g = self.levels.gains(
                s.voice.bus,
                law::side_gains(s.voice.volume, s.voice.pan, master),
            );
            if s.voice.emitter.is_none() {
                mix_voice(&mut s.voice, g, &mut acc, rate, base);
                continue;
            }
            if !s.voice.playing() {
                continue;
            }
            let mut local = [[0i64; 2]; FRAGMENT as usize];
            mix_voice(&mut s.voice, g, &mut local, rate, base);
            if let Some(e) = &mut s.voice.emitter {
                for (sample, out) in local.into_iter().zip(&mut field) {
                    e.place(sample, out);
                }
            }
        }
        for v in self.feeds.iter_mut().flatten() {
            let g = self
                .levels
                .gains(v.bus, law::side_gains(v.volume, v.pan, master));
            mix_voice(v, g, &mut acc, rate, base);
        }
        if let Some(room) = self.room.as_mut().or(self.air.as_mut()) {
            for (direct, sound) in acc.iter_mut().zip(field) {
                room.add(direct, sound);
            }
        }
        // Master is last, so mute also silences existing cave reflections.
        let output = i64::from(self.levels.master.min(100));
        for a in acc {
            for side in a {
                self.queue.push_back(law::bus_sample(if output == 100 {
                    side
                } else {
                    side * output / 100
                }));
            }
        }
        self.bus_frame += FRAGMENT;
    }
}

fn start_voice(v: &mut Voice, now: u64) {
    let Some(src) = v.source.as_ref() else { return };
    let play = Play::new(src, v.loops);
    v.stop();
    v.play = Some(play);
    v.started_at = Some(now);
}

/// The range test of a position, distance or listener-position call for a playing 3D voice; it takes
/// effect from the next fragment (virtual clock: from N = `at`).
fn retest_range(listener: &Listener, v: &mut Voice, at: u64) {
    if v.playing() {
        let out = out_of_range(listener, v);
        v.set_held(false, out, at);
    }
}

fn mix_voice(
    v: &mut Voice,
    g: [i64; 2],
    acc: &mut [[i64; 2]; FRAGMENT as usize],
    rate: u32,
    base: u64,
) {
    let Some(play) = v.play.as_mut() else { return };
    for (n, a) in acc.iter_mut().enumerate() {
        match play.next_output(v.rate, rate, base + n as u64, FRAGMENT) {
            Out::Frame(x) => {
                a[0] += i64::from(x[0]) * g[0];
                a[1] += i64::from(x[1]) * g[1];
            }
            Out::Starved => {}
            Out::Finished => break,
        }
    }
}
