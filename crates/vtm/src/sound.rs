//! The game's sound system on the engine mixer: the four 2D voices of the UI and key sounds,
//! the music stream, the stop and mute rules around
//! full-screen videos and the shutdown, and the `sound` stream events of
//! `neutral dump` §6.1.
//!
//! **Voice requests**: a request for a sound that already plays on three
//! voices first stops the oldest of them (`stop` event), then takes a free 2D voice or is lost (no event; the sound's
//! own playing instances give it no preference). Voice completion follows the mixer's status (the virtual clock of
//! mixer §10.2 in test mode); a voice that has finished is free and its instance gets an `end` event in the frame the
//! sound system sees it done.
//!
//! **Nominal rate**: a 2D sample's `start` record carries the file's own rate, every stream's the
//! game's nominal 22,050 while the stream plays at its file's rate.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use vtm_audio::game::{
    BusyVoice, NOMINAL_STREAM_RATE, SAME_SOUND_CAP, VoiceKind, plan_request, voice_level,
};
use vtm_audio::info::FileKind;
use vtm_audio::mixer::{Bus, Clock, Mixer, STATUS_DONE, SampleId, StreamId};
use vtm_audio::openal::BusOutput;
use vtm_formats::archive::Resource;
use vtm_formats::config::MixerSettings;
use vtm_trace::dump::{Channel, Event, SoundInst, SoundStart, Src, ThingKey};

mod mines;
use crate::data::GameData;
use crate::hooks::{Audio, Ctx, EventLog, Mode};
use crate::live::mouths::Recording;

/// The shared mixer (also the video player's sound output, video §9.1).
pub type SharedMixer = Arc<Mutex<Mixer>>;

/// The game's 2D voices.
pub const VOICES_2D: usize = 4;
/// The game's 3D voices: the 3D samples of the default provider, Miles Fast 2D (mixer §3, "16 3D samples", provider
/// attribute "Maximum supported samples" = 16). A positional request takes one of them; with all 16
/// busy it is lost (§1.1 item 5; O: `m5/thing_natives`, the 16 foley sounds of indices 28..43 play together and the
/// requests of 44.. start nothing, `foley` §9 item 2). The stock mix leaves them unpositioned. Silver Mines places each on the cave bus.
pub const VOICES_3D: usize = 16;
/// At most this many instances of one sound play at once.
pub const SAME_SOUND_MAX: usize = SAME_SOUND_CAP;
/// The bus rate the game opens.
pub const BUS_RATE: u32 = 22_050;

/// A loaded sound file.
#[derive(Clone)]
struct SoundFile {
    bytes: Arc<[u8]>,
    kind: FileKind,
    /// The resource locator, `None` when the producer cannot observe it.
    res: Option<String>,
    /// The file name with extension, lowercased (the `name` of a start event).
    name: String,
    /// The file has two channels (a positional request for it takes a 2D voice, mixer §1.1 item 4).
    stereo: bool,
}

/// Whether a sound file image has two channels.
fn is_stereo(bytes: &[u8], kind: FileKind) -> bool {
    vtm_audio::info::stream_info(bytes, kind, 0).is_ok_and(|i| i.channels == 2)
}

/// A playing sample voice (2D or 3D).
#[derive(Clone, Debug)]
struct Voice2d {
    inst: u64,
    kind: VoiceKind,
    name: String,
    /// Start order (smaller is older; among instances started in one frame the order is not defined, mixer
    /// §1.1 item 2, and start order is used).
    seq: u64,
    placed: Option<mines::Placement>,
}

/// A sector sound of the running scenes: its sound name without the extension, volume v / 100 and the
/// sectors that list it.
#[derive(Clone, Debug, PartialEq)]
pub struct SectorSound {
    pub name: String,
    pub vol: f32,
    pub sectors: Vec<u32>,
}

/// A point sound of the running scenes: as a sector sound, with its position and range (its maximum
/// distance).
#[derive(Clone, Debug, PartialEq)]
pub struct PointSound {
    pub name: String,
    pub vol: f32,
    pub pos: [f32; 3],
    pub range: f32,
    pub sectors: Vec<u32>,
}

/// The sector and point sounds of the scenes that began, with the voices that play them, and the listener's sector
/// at the previous sound update that had one.
#[derive(Clone, Debug, Default)]
struct SceneSounds {
    /// Each sector-sound record with its own voice (two records of the same sound are two voices).
    sector: Vec<(SectorSound, SectorVoice)>,
    point: Vec<(PointSound, Option<u64>)>,
    /// The minimum distances of the point sounds, in the order of `point`, for the distance
    /// law of a point sound played on a 2-D voice; a sound without one has 0.
    point_min: Vec<f32>,
    /// `None` before the first sound update with a listener sector after a scene begin (the first sector of a
    /// location counts as a change, from no sector); then the listener's sector of the last such update.
    listener: Option<Option<u32>>,
}

/// The voice of one sector-sound record: its instance while it plays, its current volume
/// (0 … the record's volume) and the fade that runs on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SectorVoice {
    inst: Option<u64>,
    vol: f32,
    fade: Fade,
}

/// A linear fade of a sector-sound voice: the volume change per second of frame time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Fade {
    #[default]
    None,
    /// Raises the volume by this much per second up to the record's volume, where it stays.
    In(f32),
    /// Lowers the volume by this much per second; the voice stops in the first update in which its volume falls
    /// below 0.
    Out(f32),
}

/// The length of a sector sound's fade in and fade out in seconds of frame time.
pub const SECTOR_SOUND_FADE_S: f32 = 1.0;

/// The layouts (lower-case stems) of the screens a running game can show that are neither the game mode nor its
/// paused form (`load` rev 17 §10, Q408: only the main menu, videos and the loading screen leave them; the
/// in-game save and load screens keep the game mode, and the main menu and videos run no world update): with one of
/// them open there is no listener sector.
pub const NO_LISTENER_SECTOR_SCREENS: [&str; 1] = ["loadscreen"];

/// The music stream.
#[derive(Clone, Debug)]
struct Music {
    id: StreamId,
    inst: u64,
    /// The requested music name (the layout's `music` value, lowercased).
    request: String,
}

/// The sound system.
pub struct SoundSystem {
    mixer: SharedMixer,
    data: Option<GameData>,
    files: HashMap<String, Option<SoundFile>>,
    /// The lip tracks of the created sounds by the key of `files` (`lipsync` §1: read once when the sound is
    /// created; `None` without a lip file).
    lips: HashMap<String, Option<Rc<vtm_formats::lipsync::Track>>>,
    /// The sample handles of the voices: the 2D voices first (`n_2d` of them), then the 3D voices.
    handles: Vec<SampleId>,
    n_2d: usize,
    cave: bool,
    party_steps: Option<mines::Footfalls>,
    voices: Vec<Option<Voice2d>>,
    music: Option<Music>,
    /// The scene's ambient loop.
    ambient: Option<Music>,
    /// The scene's ambient loop played as a sample already in the sound table, on a 2-D voice (`mixer` rev 7
    /// §1.1 item 4, `load` rev 21 §10; Q1050): its instance.
    ambient_2d: Option<u64>,
    /// The music played as a sample already in the sound table, on a 2-D voice (`mixer` rev 8 §1.1 item 4,
    /// Q1153: the scene's music and the menu music go through the table): its instance and request name.
    music_2d: Option<(u64, String)>,
    /// The samples kept in the game's sound table at use count 0 after their last user (`mixer` rev 8 §1.1
    /// item 4, Q1153): every sample the game loaded, also those of scenes that ended, except one whose last user
    /// freed it (a script's sound call or a discipline's sound that got a voice: the name is in the table only while
    /// such a voice plays). Keys: [`table_key`].
    kept_samples: std::collections::HashSet<String>,
    /// The streams kept in the sound table for the whole run: every name
    /// a scene's or a script's music or ambient request first opened as a stream (those requests never release their
    /// sound). Keys: [`table_key`]; values: the request name that opened the stream (the table's sound).
    kept_streams: HashMap<String, String>,
    /// The voices of other requests of a kept stream's name (a scene's sector sound, a plain 2-D request; rev 11):
    /// each plays on a stream voice of its own, by instance.
    table_streams: Vec<(u64, StreamId)>,
    /// The request being made frees its sound when its voice ends (the script's sound calls, rev 7 r2 precision).
    freeing: bool,
    /// The stereo position (−1 left .. +1 right) the next request starts its 2-D voice at (`natives misc` §4.2
    /// rule 4, `CreateLocal`); 0 (centre) for every other request.
    next_pan: f32,
    /// The stored music level: 1.0 before any scene sets it, then the level of
    /// the last scene that began with music (L(m), §4.5) or of the last script change. It is kept when the location
    /// is left, so the main menu's music started by the return to the main menu (`startup loop` §8, `menus`
    /// §9.2) starts at this level times the `musicVolume` setting (O: `m3/m34_scn_probe` t 85, 0.375 after the
    /// convent's music 50, where the first opening at t 0 gives 0.75).
    music_level: f32,
    /// The current ambient level: the start gain of the next ambient loop (`load` §10: 0.25 before any scene has
    /// set it).
    ambient_level: f32,
    /// The gain the playing ambient loop started with, its ceiling.
    ambient_start: f32,
    /// The playing sector and point sounds of the scene, by instance.
    scene_loops: Vec<u64>,
    /// The scene's sector and point sounds that the sound update starts.
    scene_sounds: SceneSounds,
    /// The listener position of the last sound update.
    listener_pos: Option<[f32; 3]>,
    /// The voices started at a fixed position with a maximum distance, by instance (`load` rev 14 §10: each stops
    /// in the first voice update in which the listener is farther than its maximum distance).
    fixed_range: HashMap<u64, ([f32; 3], f32)>,
    /// The sound cache size in bytes: a sound
    /// whose data is larger cannot be loaded and stays silent.
    cache_size: u64,
    /// The 3-D voices that follow a thing, by instance (`load` rev 17 / 18 §10: once the thing is removed they stay
    /// at the place they took last and are range-stopped like fixed-position voices).
    following: HashMap<u64, Following>,
    /// The 2-D voices with a place (a stereo or MP3 sound at a thing, a stereo sound at a position), by instance: their
    /// distance law.
    two_d_law: HashMap<u64, DistanceLaw>,
    /// The last place of each sample voice (by voice index), kept across its uses (`mixer` rev 9 §1.1 item
    /// 5, `load` rev 25 §10 "Point sounds", Q1455).
    voice_places: HashMap<usize, [f32; 3]>,
    /// Whether a start keeps a reused voice's last place ([`REUSED_VOICE_KEEPS_PLACE`]).
    keep_places: bool,
    /// Where a followed thing is now (by its script id), for the voice update's position step of following voices;
    /// without it a voice takes its thing's place only at the start and at the removal.
    follow_source: Option<FollowSource>,
    /// The game runs the whole sound update itself ([`SoundSystem::game_sound_update`]); the audio update then makes
    /// no voice update of its own.
    game_drives: bool,
    next_inst: u64,
    next_seq: u64,
    settings: MixerSettings,
    /// Music muted while a full-screen video plays (startup_loop §6.5).
    muted: bool,
    /// The game frame of the last update (the virtual clock's f).
    frame: u64,
    output: Option<BusOutput>,
    /// A sound provider is open: the virtual clock's mixer under test mode, or a device bus (`config` §3: the
    /// `[mixer]` section is written at the shutdown only then).
    provider_open: bool,
    /// Conversation voices: loaded streams by handle, with the playing instance.
    conv_voices: HashMap<u32, ConvVoice>,
    next_conv: u32,
}

/// Where a followed thing is now, by its script id (`None`: gone).
pub type FollowSource = Box<dyn Fn(i32) -> Option<[f32; 3]>>;

/// The volume law of a 2-D voice with a place:
/// its start volume v₀ (limited to 0 … 1) and its minimum and maximum distance.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DistanceLaw {
    v0: f32,
    min_dist: f32,
    max_dist: f32,
}

impl DistanceLaw {
    /// v = v₀ · (1 − d / (maxDist − minDist)) at distance `d` from the listener; a result below 0 counts as 0 (and
    /// so does a result that is not a number, maxDist = minDist at d = 0, D).
    fn volume(&self, d: f64) -> f32 {
        let span = f64::from(self.max_dist) - f64::from(self.min_dist);
        let v = f64::from(self.v0) * (1.0 - d / span);
        if v >= 0.0 { v as f32 } else { 0.0 }
    }

    /// The volume a voice starts at: the law at its distance, except that with
    /// maxDist = minDist a voice at distance exactly 0 keeps its start volume (any other distance starts at 0); its
    /// updates then play at 0 at every distance ([`DistanceLaw::volume`]).
    fn start_volume(&self, d: f64) -> f32 {
        if self.max_dist == self.min_dist && d == 0.0 {
            return self.v0;
        }
        self.volume(d)
    }
}

/// A 3-D voice that follows a thing.
struct Following {
    /// The thing's key (its removal is announced by key) and script id.
    key: String,
    thing: i32,
    /// The voice's maximum distance.
    max_dist: f32,
    /// The place the voice took from its thing last.
    place: [f32; 3],
}

/// `load` rev 18 §10 (D, audit m8-audit8-4 item 7): a following voice takes its thing's position only when the
/// thing is more than this many units from the voice.
pub const FOLLOW_STEP: f64 = 2.0;

/// A conversation voice stream.
struct ConvVoice {
    id: StreamId,
    file: SoundFile,
    /// The `sound` stream instance while it plays (cleared at its end).
    inst: Option<u64>,
}

/// ⌊127 · x⌋ of x clamped to 0..1.
fn level(x: f32) -> i32 {
    (127.0 * x.clamp(0.0, 1.0)).floor() as i32
}

/// The file name of a resolved path or locator, lowercased.
fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
}

/// The place a following voice keeps when its thing is at `at`: the thing's position when it
/// is more than [`FOLLOW_STEP`] units from `place`, else `place`.
fn follow_step(place: [f32; 3], at: [f32; 3]) -> [f32; 3] {
    if distance(place, at) > FOLLOW_STEP {
        at
    } else {
        place
    }
}

/// Reuse the previous voice position for sounds starting less than two units away.
pub const REUSED_VOICE_KEEPS_PLACE: bool = true;

/// `load` rev 25 §10 "Point sounds": the place a start at `p` gets on a voice whose last place is `last`:
/// the last place when it lies less than 2 units from `p`, else `p`.
fn kept_place(last: Option<[f32; 3]>, p: [f32; 3]) -> [f32; 3] {
    match last {
        Some(l) if distance(l, p) < FOLLOW_STEP => l,
        _ => p,
    }
}

/// The distance between two positions, in double precision.
fn distance(a: [f32; 3], b: [f32; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(*x) - f64::from(y))
        .map(|d| d * d)
        .sum::<f64>()
        .sqrt()
}

impl SoundSystem {
    /// A sound system over `mixer`, loading its files from `data` (none: every sound is missing). `virtual_step`:
    /// test mode with the pinned clock's step (the mixer then runs on the virtual clock and nothing is played on a
    /// device); otherwise the bus goes to `output` when one is given.
    pub fn new(
        data: Option<GameData>,
        settings: MixerSettings,
        virtual_step: Option<u32>,
        output: Option<BusOutput>,
    ) -> SoundSystem {
        let clock = match virtual_step {
            Some(step_ms) => Clock::Virtual { step_ms },
            None => Clock::Device,
        };
        let mut mixer = Mixer::new(BUS_RATE, clock);
        let mut handles = Vec::new();
        for _ in 0..VOICES_2D {
            match mixer.alloc_sample() {
                Some(h) => {
                    mixer.init_sample(h);
                    handles.push(h);
                }
                None => break,
            }
        }
        let n_2d = handles.len();
        for _ in 0..VOICES_3D {
            match mixer.alloc_sample() {
                Some(h) => {
                    mixer.init_sample(h);
                    handles.push(h);
                }
                None => break,
            }
        }
        mixer.set_master_volume(127);
        SoundSystem {
            mixer: Arc::new(Mutex::new(mixer)),
            data,
            files: HashMap::new(),
            lips: HashMap::new(),
            voices: vec![None; handles.len()],
            handles,
            n_2d,
            cave: false,
            party_steps: None,
            music: None,
            ambient: None,
            kept_samples: Default::default(),
            kept_streams: Default::default(),
            table_streams: Vec::new(),
            freeing: false,
            next_pan: 0.0,
            ambient_2d: None,
            music_2d: None,
            music_level: 1.0,
            ambient_level: vtm_game::world::load::AMBIENT_START_LEVEL,
            ambient_start: vtm_game::world::load::AMBIENT_START_LEVEL,
            scene_loops: Vec::new(),
            scene_sounds: SceneSounds::default(),
            listener_pos: None,
            fixed_range: HashMap::new(),
            cache_size: u64::from(crate::live::console::SOUND_CACHE_START),
            following: HashMap::new(),
            two_d_law: HashMap::new(),
            voice_places: HashMap::new(),
            keep_places: REUSED_VOICE_KEEPS_PLACE,
            follow_source: None,
            game_drives: false,
            next_inst: 1,
            next_seq: 0,
            settings,
            muted: false,
            frame: 0,
            provider_open: virtual_step.is_some() || output.is_some(),
            output: if virtual_step.is_some() { None } else { output },
            conv_voices: HashMap::new(),
            next_conv: 1,
        }
    }

    /// The mixer (shared with the video player).
    pub fn mixer(&self) -> SharedMixer {
        Arc::clone(&self.mixer)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn inst(&mut self) -> u64 {
        let i = self.next_inst;
        self.next_inst += 1;
        i
    }

    /// A 2D sound file by its name (`Resource::Sound`: the WAV in the sound effects, else the MP3). Its creation makes
    /// the sound's lip-file request.
    fn sound_file(&mut self, name: &str) -> Option<SoundFile> {
        let name = true_name(name);
        let key = format!("sfx:{}", name.to_ascii_lowercase());
        if let Some(f) = self.files.get(&key) {
            return f.clone();
        }
        let limit = self.cache_size;
        let mut lip = None;
        let f = self.data.as_ref().and_then(|d| {
            let (bytes, res) = d.read(&Resource::Sound(name.as_bytes()))?;
            // `console` rev 5 §7 `soundcache`: data larger than the cache size is not loaded (silent).
            if bytes.len() as u64 > limit {
                log::warn!(
                    "sound {name}: {} bytes, more than the sound cache size {limit}",
                    bytes.len()
                );
                return None;
            }
            lip = crate::live::conv::lip_file(&d.res, &d.fs, &Resource::Sound(name.as_bytes()));
            let kind = if bytes.starts_with(b"RIFF") {
                FileKind::Wav
            } else {
                FileKind::Mp3
            };
            let name = res
                .as_deref()
                .map_or_else(|| name.to_ascii_lowercase(), file_name);
            Some(SoundFile {
                stereo: is_stereo(&bytes, kind),
                bytes: bytes.into(),
                kind,
                res,
                name,
            })
        });
        if f.is_none() {
            log::warn!("sound {name} not found");
        }
        self.lips.insert(key.clone(), lip);
        self.files.insert(key, f.clone());
        f
    }

    /// A streamed sound file (`Resource::StreamedSound`: a loose MP3, else the WAV; mp3 use §2). Its creation makes
    /// the sound's lip-file request.
    fn stream_file(&mut self, name: &str) -> Option<SoundFile> {
        let key = format!("stream:{}", name.to_ascii_lowercase());
        if let Some(f) = self.files.get(&key) {
            return f.clone();
        }
        let mut lip = None;
        let f = self.data.as_ref().and_then(|d| {
            let (bytes, res) = d
                .read_media(&Resource::StreamedSound(name.as_bytes()))
                // Some story lines (e.g. Cappa1) ship as ordinary PCM in Local_Eng.
                .or_else(|| {
                    d.read(&Resource::Sound(name.as_bytes()))
                        .filter(|(b, _)| b.starts_with(b"RIFF"))
                })?;
            lip = crate::live::conv::lip_file(
                &d.res,
                &d.fs,
                &Resource::StreamedSound(name.as_bytes()),
            );
            let kind = if bytes.starts_with(b"RIFF") {
                FileKind::Wav
            } else {
                FileKind::Mp3
            };
            let name = res
                .as_deref()
                .map_or_else(|| name.to_ascii_lowercase(), file_name);
            Some(SoundFile {
                stereo: is_stereo(&bytes, kind),
                bytes: bytes.into(),
                kind,
                res,
                name,
            })
        });
        if f.is_none() {
            log::warn!("streamed sound {name} not found");
        }
        self.lips.insert(key.clone(), lip);
        self.files.insert(key, f.clone());
        f
    }

    /// The lip track of sound `name` (`lipsync` §1: every sound the game creates is given a lip file, the direct
    /// request of its resolved path with the extension replaced by `NLP`, read once when the sound is created and kept
    /// with it): the sound is created first when it is not yet; `None` for a sound without a lip file or not found.
    /// `streamed`: the streamed-sound lookup (voices, music), else the sound-effect lookup.
    pub fn lip_track(
        &mut self,
        name: &str,
        streamed: bool,
    ) -> Option<Rc<vtm_formats::lipsync::Track>> {
        let key = if streamed {
            self.stream_file(name)?;
            format!("stream:{}", name.to_ascii_lowercase())
        } else {
            self.sound_file(name)?;
            format!("sfx:{}", true_name(name).to_ascii_lowercase())
        };
        self.lips.get(&key).cloned().flatten()
    }

    /// Frees the voices whose sound has finished: an `end` event each.
    fn reap(&mut self, events: &mut EventLog, t: u64) {
        let done: Vec<(u64, StreamId)> = self
            .table_streams
            .iter()
            .copied()
            .filter(|&(_, id)| self.lock().stream_status(id) == STATUS_DONE)
            .collect();
        for (inst, id) in done {
            self.table_streams.retain(|x| x.0 != inst);
            self.lock().close_stream(id);
            events.push(Event::End(SoundInst {
                t,
                src: Src::Engine,
                inst,
            }));
        }
        for v in self.conv_voices.values_mut() {
            if let Some(inst) = v.inst
                && self
                    .mixer
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .stream_status(v.id)
                    == STATUS_DONE
            {
                v.inst = None;
                events.push(Event::End(SoundInst {
                    t,
                    src: Src::Engine,
                    inst,
                }));
            }
        }
        for i in 0..self.voices.len() {
            if self.voices[i].is_none() {
                continue;
            }
            let done = self.lock().sample_status(self.handles[i]) == STATUS_DONE;
            if done && let Some(v) = self.voices[i].take() {
                events.push(Event::End(SoundInst {
                    t,
                    src: Src::Engine,
                    inst: v.inst,
                }));
            }
        }
    }

    fn stop_voice(&mut self, i: usize, events: &mut EventLog, t: u64) {
        if let Some(v) = self.voices[i].take() {
            self.lock().end_sample(self.handles[i]);
            events.push(Event::Stop(SoundInst {
                t,
                src: Src::Engine,
                inst: v.inst,
            }));
        }
    }

    /// A 2D sound request at volume `vol` in frame `t`.
    pub fn play_2d(&mut self, events: &mut EventLog, t: u64, name: &str, vol: f32) {
        self.request_2d(events, t, name, vol, 1);
    }

    /// A request for a 2D sample voice playing `name` `loops` times (0 = endlessly) at volume `vol` in frame `t`.
    /// Returns the started instance, or `None` when the request is lost (or the sound is missing).
    pub fn request_2d(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
    ) -> Option<u64> {
        self.request(
            events,
            t,
            name,
            vol,
            loops,
            Channel::TwoD,
            None,
            None,
            None,
            None,
        )
    }

    /// A script sound at a thing or position: a `3d` start with the position and the thing
    /// it follows. Only Silver Mines opts into the cave mix.
    #[allow(clippy::too_many_arguments)]
    pub fn request_3d(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
        pos: [f32; 3],
        by: Option<String>,
    ) -> Option<u64> {
        self.request(
            events,
            t,
            name,
            vol,
            loops,
            Channel::ThreeD,
            Some(pos),
            by,
            None,
            None,
        )
    }

    /// As [`SoundSystem::request_3d`] for a request that carries the distances (min, max) of the distance law that a
    /// 2-D voice with a place takes: when the request plays on a 2-D voice (a stereo sound, or
    /// an MP3 sound at a thing, `mixer` §1.1 item 4) the law of [`SoundSystem::set_distance_law`] is applied at
    /// its start (its `start` record carries that volume) and in every voice update after.
    #[allow(clippy::too_many_arguments)]
    pub fn request_3d_law(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
        pos: [f32; 3],
        by: Option<String>,
        law: (f32, f32),
    ) -> Option<u64> {
        self.request(
            events,
            t,
            name,
            vol,
            loops,
            Channel::ThreeD,
            Some(pos),
            by,
            None,
            Some(law),
        )
    }

    /// As [`SoundSystem::request_3d`] with the game's range test of a positional request (`mixer` §1.1 item 3, the
    /// foley's own test, D): after the per-sound cap, nothing starts when the source is farther than `max_dist` from
    /// the listener position `listener`; at exactly `max_dist` it starts. `law` as in
    /// [`SoundSystem::request_3d_law`]: the (min, max) distances of the law a 2-D voice with a place takes, applied
    /// at its start.
    #[allow(clippy::too_many_arguments)]
    pub fn request_3d_in_range(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
        pos: [f32; 3],
        by: Option<String>,
        listener: [f32; 3],
        max_dist: f32,
        law: Option<(f32, f32)>,
    ) -> Option<u64> {
        let range = Some((listener, max_dist));
        self.request(
            events,
            t,
            name,
            vol,
            loops,
            Channel::ThreeD,
            Some(pos),
            by,
            range,
            law,
        )
    }

    /// Whether a sound effect of this name exists (archive_lookup §6).
    pub fn has_sound(&mut self, name: &str) -> bool {
        self.sound_file(name).is_some()
    }

    /// Loads a sector or point sound of a scene file as a sample (`load` §3.2 "scene sounds", rev 23; rev 25 §10,
    /// Q1453: the sector sounds too): it stays in the sound table from then on,
    /// also when its scene never begins (a location made resident at a chronicle start and entered later or never).
    pub fn load_point_sound(&mut self, name: &str) {
        // `load` rev 27 §10: a name already in the table as a stream (an earlier music or ambient
        // request opened it) is that stream; the scene's reading makes no sample of it and searches nothing.
        if self.stream_in_table(name) {
            return;
        }
        if self.has_sound(name) {
            self.kept_samples.insert(table_key(name));
        }
    }

    /// The duration in ms the game uses for a sound effect started as a sample (`lipsync` §3: the length of a WAV;
    /// an MP3 sample has none) or, for an MP3 that a thing's voice streams, its stream length; `None` without the
    /// sound.
    pub fn sample_duration_ms(&mut self, name: &str) -> Option<u64> {
        let file = self.sound_file(name)?;
        let load = match file.kind {
            FileKind::Wav => vtm_audio::assets::Load::Sample,
            FileKind::Mp3 => vtm_audio::assets::Load::Stream,
        };
        vtm_audio::assets::duration_ms(&file.bytes, file.kind, load).ok()
    }

    #[allow(clippy::too_many_arguments)]
    fn request(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
        ch: Channel,
        pos: Option<[f32; 3]>,
        by: Option<String>,
        range: Option<([f32; 3], f32)>,
        law: Option<(f32, f32)>,
    ) -> Option<u64> {
        // A request whose sound is not freed by its voice's end (or that gets no voice) leaves the sample in the table.
        let keep = !std::mem::take(&mut self.freeing);
        let pan = std::mem::take(&mut self.next_pan);
        self.reap(events, t);
        // `mixer` rev 11 §1.1 item 4: a name the music or the ambient loop opened as a stream stays
        // that stream for the run; a 2-D request of it (a scene's sector sound, a plain foley entry) plays on a stream
        // voice (O `m5/quest_chronicle` t 1017).
        if ch == Channel::TwoD
            && pos.is_none()
            && let Some(opened) = self.kept_streams.get(&table_key(name)).cloned()
        {
            return self.request_table_stream(events, t, &opened, vol, loops);
        }
        // `mixer` rev 8 §1.1 item 4: a name in the table as a stream stays a stream; asked for by a
        // positional request it plays nothing (after the per-sound cap and the range test). Rev 12: that
        // request searches and opens no file: it takes the table's stream (opened by the request that made it).
        let stream_named = ch == Channel::ThreeD && self.stream_in_table(name);
        let file = if stream_named {
            let opened = self.table_stream_request(name)?;
            self.stream_file(&opened)?
        } else {
            self.sound_file(name)?
        };
        let table = table_key(name);
        let started = self.request_file(
            events,
            t,
            file,
            vol,
            loops,
            ch,
            pos,
            by,
            range,
            law,
            stream_named,
            pan,
        );
        if keep || started.is_none() {
            self.kept_samples.insert(table);
        }
        started
    }

    /// A 2-D request of a name kept in the table as a stream: a stream voice of
    /// its own over the table's sound (`name`: the request that opened it; no new search), centred, `loops` times
    /// (0 = endlessly) at `vol` (scaled by the `effectsVolume` setting).
    fn request_table_stream(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        loops: u32,
    ) -> Option<u64> {
        let file = self.stream_file(name)?;
        let volume = voice_level(vol, self.settings.effects_volume, false);
        let id = {
            let mut m = self.lock();
            let id = match m.open_stream(Arc::clone(&file.bytes), file.kind, 0) {
                Ok(id) => id,
                Err(e) => {
                    log::warn!("stream {name}: {e}");
                    return None;
                }
            };
            m.set_stream_loops(id, loops);
            m.set_stream_bus(
                id,
                if loops == 0 {
                    Bus::Ambience
                } else {
                    Bus::Effects
                },
            );
            m.set_stream_pan(id, 64);
            m.set_stream_volume(id, if self.muted { 0 } else { volume });
            m.start_stream(id);
            id
        };
        let inst = self.inst();
        self.table_streams.push((inst, id));
        events.push(Event::Start(SoundStart {
            t,
            src: Src::Engine,
            inst,
            ch: Channel::Stream,
            name: file.name,
            res: file.res,
            vol: f64::from(vol),
            pan: 0.0,
            rate: NOMINAL_STREAM_RATE,
            loops,
            pos: None,
            by: None,
        }));
        Some(inst)
    }

    /// Stops the stream voice of a kept stream's request playing `inst` (a `stop` event); false when none plays it.
    fn stop_table_stream(&mut self, events: &mut EventLog, t: u64, inst: u64) -> bool {
        let Some(i) = self.table_streams.iter().position(|x| x.0 == inst) else {
            return false;
        };
        let (_, id) = self.table_streams.remove(i);
        self.lock().close_stream(id);
        events.push(Event::Stop(SoundInst {
            t,
            src: Src::Engine,
            inst,
        }));
        true
    }

    /// [`SoundSystem::request`] once the sound file is found.
    #[allow(clippy::too_many_arguments)]
    fn request_file(
        &mut self,
        events: &mut EventLog,
        t: u64,
        file: SoundFile,
        vol: f32,
        loops: u32,
        ch: Channel,
        pos: Option<[f32; 3]>,
        by: Option<String>,
        range: Option<([f32; 3], f32)>,
        law: Option<(f32, f32)>,
        stream_named: bool,
        pan: f32,
    ) -> Option<u64> {
        let name = file.name.clone();
        let vol = if let (Some(mix), Some(at), Channel::ThreeD) = (&self.party_steps, pos, ch) {
            vol * mix.gain(&name, by.as_deref(), at)?
        } else {
            vol
        };
        let placed = (self.cave && ch == Channel::ThreeD && pos.is_some()).then(|| {
            mines::Placement::new(
                &name,
                by.as_deref(),
                loops,
                law.map(|v| v.1).or(range.map(|v| v.1)),
            )
        });
        // A single arm motion can carry two swing tags, and the original
        // runtime weapon may not match the tactical weapon. The Mines dispatch
        // the appropriate sound once, just before contact, including on misses.
        if placed.is_some() && by.is_some() && name.starts_with("swing_") {
            return None;
        }
        // §1.1 item 4: a positional request takes a 3D voice, except a stereo sound and an MP3 sound that follows a
        // thing, which take a 2D voice.
        let kind = if placed.is_some()
            || ch == Channel::ThreeD
                && !file.stereo
                && !(by.is_some() && file.kind == FileKind::Mp3)
        {
            VoiceKind::ThreeD
        } else {
            VoiceKind::TwoD
        };
        let slots = match kind {
            VoiceKind::ThreeD => self.n_2d..self.handles.len(),
            _ => 0..self.n_2d,
        };
        let busy = self.busy_voices();
        let plan = plan_request(&busy, &file.name, kind, slots.len(), true);
        // The per-sound cap stops the oldest instance first, also when the request then fails.
        if let Some(i) = plan.stop {
            self.stop_voice(i, events, t);
        }
        // §1.1 item 3: the range test of a positional request, after the cap.
        if let (Some(p), Some((l, max))) = (pos, range) {
            let d = p
                .iter()
                .zip(l)
                .map(|(a, b)| f64::from(*a) - f64::from(b))
                .map(|x| x * x)
                .sum::<f64>()
                .sqrt();
            if d > f64::from(max) {
                return None;
            }
        }
        if !plan.start {
            log::debug!("t={t}: {name}: no free {kind:?} voice, request lost");
            return None;
        }
        if stream_named {
            log::debug!("t={t}: {name}: a stream asked for at a place plays nothing");
            return None;
        }
        let slot = slots.clone().find(|&i| self.voices[i].is_none())?;
        let h = self.handles[slot];
        // `mixer` rev 9 §1.1 item 5, `load` rev 25 §10 "Point sounds": the request took the first
        // free voice of its kind in voice order; a start at a thing or a position less than 2 units from that voice's
        // last place keeps the last place (its `start` record carries it), else the voice is placed there.
        let pos = pos.map(|p| {
            if self.keep_places {
                kept_place(self.voice_places.get(&slot).copied(), p)
            } else {
                p
            }
        });
        if let Some(p) = pos {
            self.voice_places.insert(slot, p);
        }
        // A positional request on a 2-D voice (item 4) is a `2d` start without a position (`neutral dump` §6.1:
        // `pos` only for `3d`); with its distance law it starts at the law's volume for the
        // distance from its place to the listener.
        let placed_2d = ch == Channel::ThreeD && kind == VoiceKind::TwoD;
        let placed_law = law
            .filter(|_| placed_2d)
            .map(|(min_dist, max_dist)| DistanceLaw {
                v0: vol.clamp(0.0, 1.0),
                min_dist,
                max_dist,
            });
        let vol = match (placed_law, pos, self.listener_pos) {
            (Some(l), Some(p), Some(at)) => l.start_volume(distance(p, at)),
            _ => vol,
        };
        let (ch, pos) = if placed_2d {
            (Channel::TwoD, None)
        } else {
            (ch, pos)
        };
        let rate = {
            let mut m = self.lock();
            m.init_sample(h);
            if m.set_sample_file(h, Arc::clone(&file.bytes), file.kind) == 0 {
                log::warn!("{name}: not a playable sound");
                return None;
            }
            m.set_sample_volume(h, voice_level(vol, self.settings.effects_volume, false));
            // `natives misc` §4.2 rule 4: the stereo position −1 … +1 on the mixer's pan scale 0 … 127 (centre 64;
            // the scale's mapping of a script pan is this engine's: only the position is recorded).
            m.set_sample_pan(h, (64.0 + 63.0 * pan).round() as i32);
            m.set_sample_loops(h, loops);
            m.set_sample_bus(
                h,
                if loops == 0 {
                    Bus::Ambience
                } else {
                    Bus::Effects
                },
            );
            m.start_sample(h);
            // The nominal rate is the file's own, the sample's playback rate after the file is set.
            vtm_audio::game::nominal_rate(VoiceKind::TwoD, m.sample_settings(h).map_or(0, |s| s.2))
        };
        let inst = self.inst();
        if let Some(l) = placed_law {
            self.two_d_law.insert(inst, l);
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.voices[slot] = Some(Voice2d {
            inst,
            kind,
            name: file.name.clone(),
            seq,
            placed,
        });
        events.push(Event::Start(SoundStart {
            t,
            src: Src::Engine,
            inst,
            ch,
            name: file.name,
            res: file.res,
            vol: f64::from(vol),
            pan: f64::from(pan),
            rate,
            loops,
            pos: pos.map(|p| p.map(|v| (f64::from(v) * 1000.0).round() / 1000.0)),
            by: by.map(ThingKey),
        }));
        Some(inst)
    }

    /// Place a short speech sample in the scene and route it through the same
    /// user volume control as conversation. The sound manager still owns it.
    pub(crate) fn combat_voice(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        gain: f32,
        at: [f32; 3],
    ) -> Option<u64> {
        let inst = self.request_3d(events, t, name, gain, 1, at, None)?;
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            self.lock().set_sample_bus(self.handles[i], Bus::Dialogue);
        }
        Some(inst)
    }

    /// A short sound of the Gate interface with a level of its own. `loud` counts
    /// to 127, and the first `skip` ms of the file are silence nobody waits for.
    pub(crate) fn interface_sound(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        loud: u8,
        skip: u16,
    ) -> Option<u64> {
        // The files of the original game that are used here all have this rate.
        const RATE: u64 = 22_050;
        // Half a step more, so that rounding down gives exactly `loud`.
        let vol = (f32::from(loud) + 0.5) / 127.;
        let inst = self.request_2d(events, t, name, vol, 1)?;
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            let mut mixer = self.lock();
            mixer.set_sample_bus(self.handles[i], Bus::Interface);
            mixer.set_sample_offset(self.handles[i], u64::from(skip) * RATE / 1000);
        }
        Some(inst)
    }

    /// Stops the 2D voice playing instance `inst` (a `stop` event); nothing when it no longer plays.
    pub fn stop_instance(&mut self, events: &mut EventLog, t: u64, inst: u64) {
        self.reap(events, t);
        if self.stop_table_stream(events, t, inst) {
            return;
        }
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            self.stop_voice(i, events, t);
        }
    }

    /// Whether the sound instance `inst` still plays on a sample voice (its data not yet done on the mixer's clock,
    /// `mixer` §10.2); no event is written.
    pub fn instance_playing(&self, inst: u64) -> bool {
        if let Some(&(_, id)) = self.table_streams.iter().find(|x| x.0 == inst) {
            return self.lock().stream_status(id) != STATUS_DONE;
        }
        self.voices.iter().enumerate().any(|(i, v)| {
            v.as_ref().is_some_and(|v| v.inst == inst)
                && self.lock().sample_status(self.handles[i]) != STATUS_DONE
        })
    }

    /// The file of a loaded conversation voice.
    pub(crate) fn voice_recording(&self, h: u32) -> Option<Recording> {
        let f = &self.conv_voices.get(&h)?.file;
        Some((Arc::clone(&f.bytes), f.kind))
    }

    /// The name and the file of the sound that plays as the sample voice `inst`.
    pub(crate) fn sample_recording(&self, inst: u64) -> Option<(String, Recording)> {
        let v = self.voices.iter().flatten().find(|v| v.inst == inst)?;
        let f = self.files.values().flatten().find(|f| f.name == v.name)?;
        Some((f.name.clone(), (Arc::clone(&f.bytes), f.kind)))
    }

    /// The busy sample voices as the request rule sees them, keyed by slot.
    fn busy_voices(&self) -> Vec<BusyVoice<usize>> {
        self.voices
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                v.as_ref().map(|v| BusyVoice {
                    key: i,
                    kind: v.kind,
                    sound: v.name.clone(),
                    started: v.seq,
                })
            })
            .collect()
    }

    /// The per-sound cap on its own: when `name` already
    /// plays on [`SAME_SOUND_MAX`] voices, the oldest of them stops (a `stop` event), whatever the start that follows
    /// does (it may then fail for range or for lack of a voice). Nothing happens for a missing sound. Returns the
    /// stopped instance.
    pub fn make_room(&mut self, events: &mut EventLog, t: u64, name: &str) -> Option<u64> {
        self.reap(events, t);
        let file = self.sound_file(name)?;
        let busy = self.busy_voices();
        // The cap does not depend on the voice kind or the capacity: only `stop` is used.
        let i = plan_request(&busy, &file.name, VoiceKind::TwoD, 0, true).stop?;
        let inst = self.voices[i].as_ref().map(|v| v.inst);
        self.stop_voice(i, events, t);
        inst
    }

    /// Loads a conversation voice:
    /// its handle, length in ms and resource locator; `None` when no such sound exists.
    pub fn load_voice(&mut self, name: &str) -> Option<(u32, u64, String)> {
        let file = self.stream_file(name)?;
        let (id, ms) = {
            let mut m = self.lock();
            let id = m.open_stream(Arc::clone(&file.bytes), file.kind, 0).ok()?;
            m.set_stream_loops(id, 1);
            m.set_stream_pan(id, 64);
            (id, m.stream_info(id).map_or(0, |i| i.total_ms))
        };
        let h = self.next_conv;
        self.next_conv += 1;
        let locator = file.res.clone().unwrap_or_else(|| file.name.clone());
        self.conv_voices.insert(
            h,
            ConvVoice {
                id,
                file,
                inst: None,
            },
        );
        Some((h, ms, locator))
    }

    /// Starts a loaded conversation voice: 2D, centred, streamed, at `vol`.
    pub fn play_voice(&mut self, events: &mut EventLog, t: u64, h: u32, vol: f32) {
        self.play_voice_from(events, t, h, vol, Src::Engine);
    }

    /// Starts a loaded voice stream for `src` (a conversation's, or a script's `PlayVoice`, natives_misc §4.6).
    pub fn play_voice_from(&mut self, events: &mut EventLog, t: u64, h: u32, vol: f32, src: Src) {
        let effects = self.settings.effects_volume;
        let Some(v) = self.conv_voices.get(&h) else {
            return;
        };
        let (id, file) = (v.id, v.file.clone());
        {
            let mut m = self.lock();
            m.set_stream_bus(id, Bus::Dialogue);
            m.set_stream_volume(id, voice_level(vol, effects, false));
            m.start_stream(id);
        }
        let inst = self.inst();
        if let Some(v) = self.conv_voices.get_mut(&h) {
            v.inst = Some(inst);
        }
        events.push(Event::Start(SoundStart {
            t,
            src,
            inst,
            ch: Channel::Stream,
            name: file.name,
            res: file.res,
            vol: f64::from(vol),
            pan: 0.0,
            rate: NOMINAL_STREAM_RATE,
            loops: 1,
            pos: None,
            by: None,
        }));
    }

    /// Gives a conversation voice its place in the picture of a scene. `answer` is how long the place rings, in ms.
    pub(crate) fn place_voice(
        &mut self,
        h: u32,
        speech: vtm_audio::cave::Speech,
        answer: Option<f32>,
    ) {
        let Some(id) = self.conv_voices.get(&h).map(|v| v.id) else {
            return;
        };
        let mut mixer = self.lock();
        mixer.place_stream(id, speech);
        if let Some(ms) = answer {
            mixer.air_decay(ms);
        }
    }

    /// Stops a conversation voice and frees it: a `stop` only while it still plays (a voice that ran out showed its
    /// `end`, §10.1 rev 2).
    pub fn stop_voice_stream(&mut self, events: &mut EventLog, t: u64, h: u32) {
        self.reap(events, t);
        if let Some(v) = self.conv_voices.remove(&h) {
            self.lock().close_stream(v.id);
            if let Some(inst) = v.inst {
                events.push(Event::Stop(SoundInst {
                    t,
                    src: Src::Engine,
                    inst,
                }));
            }
        }
    }

    /// Frees a conversation voice that was never played.
    pub fn release_voice(&mut self, h: u32) {
        if let Some(v) = self.conv_voices.remove(&h) {
            self.lock().close_stream(v.id);
        }
    }

    /// The number of busy 2D voices.
    pub fn busy_2d(&self) -> usize {
        self.voices[..self.n_2d]
            .iter()
            .filter(|v| v.is_some())
            .count()
    }

    /// Plays `name` as the game's music stream (looping, centred), replacing the current music (menus §9.2; the
    /// "same music already playing" rule is the caller's). The voice starts at the stored music level times the
    /// `musicVolume` setting: 0.75 at the first opening
    /// of the main menu, the last scene's level times 0.75 after a return from a game.
    pub fn play_music(&mut self, events: &mut EventLog, t: u64, name: &str) {
        self.stop_music(events, t);
        // `mixer` rev 8 §1.1 item 4: a music name already in the sound table as a sample plays from
        // memory on a 2-D voice, looping.
        if self.sample_in_table(name) {
            let vol = self.music_gain();
            self.play_music_sample(events, t, name, vol);
            return;
        }
        let Some(file) = self.stream_file(name) else {
            return;
        };
        let vol = self.music_gain();
        let id = {
            let mut m = self.lock();
            let id = match m.open_stream(Arc::clone(&file.bytes), file.kind, 0) {
                Ok(id) => id,
                Err(e) => {
                    log::warn!("music {name}: {e}");
                    return;
                }
            };
            m.set_stream_loops(id, 0);
            m.set_stream_pan(id, 64);
            m.set_stream_bus(id, Bus::Music);
            m.set_stream_volume(id, if self.muted { 0 } else { level(vol) });
            m.start_stream(id);
            id
        };
        let inst = self.inst();
        self.music = Some(Music {
            id,
            inst,
            request: name.to_ascii_lowercase(),
        });
        events.push(Event::Start(SoundStart {
            t,
            src: Src::Engine,
            inst,
            ch: Channel::Stream,
            name: file.name,
            res: file.res,
            vol: f64::from(vol),
            pan: 0.0,
            // The game's nominal stream rate, whatever the file's; it plays at its own rate.
            rate: NOMINAL_STREAM_RATE,
            loops: 0,
            pos: None,
            by: None,
        }));
    }

    /// Opens a looping, centred stream at `gain` (recorded as the game's requested gain); the voice's volume is
    /// scaled by the `effectsVolume` setting unless it is the music, whose gain already carries the `musicVolume`
    /// setting.
    fn open_loop(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        gain: f32,
        music: bool,
    ) -> Option<Music> {
        let volume = voice_level(gain, self.settings.effects_volume, music);
        let file = self.stream_file(name)?;
        let id = {
            let mut m = self.lock();
            let id = match m.open_stream(Arc::clone(&file.bytes), file.kind, 0) {
                Ok(id) => id,
                Err(e) => {
                    log::warn!("stream {name}: {e}");
                    return None;
                }
            };
            m.set_stream_loops(id, 0);
            m.set_stream_pan(id, 64);
            m.set_stream_bus(id, if music { Bus::Music } else { Bus::Ambience });
            m.set_stream_volume(id, if self.muted { 0 } else { volume });
            m.start_stream(id);
            id
        };
        let inst = self.inst();
        events.push(Event::Start(SoundStart {
            t,
            src: Src::Engine,
            inst,
            ch: Channel::Stream,
            name: file.name,
            res: file.res,
            vol: f64::from(gain),
            pan: 0.0,
            rate: NOMINAL_STREAM_RATE,
            loops: 0,
            pos: None,
            by: None,
        }));
        Some(Music {
            id,
            inst,
            request: name.to_ascii_lowercase(),
        })
    }

    /// The scene's music and ambient when a location's scene begins: the music stream at
    /// `music_gain` replaces the current music; the ambient loop starts at the current ambient level (0.25 before any
    /// scene has set it), then the level becomes the scene's `ambient_level` and the loop follows it down but never
    /// above its start gain. Its voice is scaled by the `effectsVolume` setting like
    /// every voice but the music. A name that does not load changes nothing.
    pub fn play_scene_streams(
        &mut self,
        events: &mut EventLog,
        t: u64,
        music: Option<(&str, f32)>,
        ambient: Option<(&str, f32)>,
    ) {
        // `load` rev 25 §10: the music is requested first, then the ambient.
        if let Some((name, gain)) = music {
            // Rev 8 §1.1 item 4: the scene's music goes through the sound table as the ambient loop does.
            if self.sample_in_table(name) {
                self.stop_music(events, t);
                self.play_music_sample(events, t, name, gain);
            } else if self.stream_file(name).is_some() {
                self.stop_music(events, t);
                self.music = self.open_loop(events, t, name, gain, true);
                self.keep_stream(name);
            }
        }
        if let Some((name, level)) = ambient {
            self.stop_ambient(events, t);
            let start = self.ambient_level;
            // `mixer` rev 7 §1.1 item 4: the name is looked up in the sound table first; one already
            // loaded as a sample (a point sound of the scene, a foley or script sound) plays as that sample on a 2-D
            // voice, looping; only a name not yet loaded is opened as a stream (O `c1/c1_disc_newyork` t 95).
            if self.sample_in_table(name) {
                self.ambient_2d = self.request(
                    events,
                    t,
                    name,
                    start,
                    0,
                    Channel::TwoD,
                    None,
                    None,
                    None,
                    None,
                );
            } else {
                self.ambient = self.open_loop(events, t, name, start, false);
                self.keep_stream(name);
            }
            self.ambient_start = start;
            self.ambient_level = level;
            let gain = vtm_game::world::load::ambient_gain(start, level);
            if let Some(inst) = self.ambient_2d
                && !self.muted
            {
                self.set_instance_volume(inst, gain);
            }
            if let Some(a) = &self.ambient
                && !self.muted
            {
                let v = voice_level(gain, self.settings.effects_volume, false);
                let id = a.id;
                self.lock().set_stream_volume(id, v);
            }
        }
    }

    /// `mixer` rev 11 §1.1 item 4: a scene's or a script's music or ambient request takes a use of
    /// its sound and never releases it, so a name it opened as a stream stays in the table as that stream for the
    /// run (the main menu's own music is let go when it changes, [`SoundSystem::play_music`]).
    fn keep_stream(&mut self, name: &str) {
        let opened = [&self.music, &self.ambient]
            .into_iter()
            .flatten()
            .any(|m| table_key(&m.request) == table_key(name));
        if opened {
            self.kept_streams
                .entry(table_key(name))
                .or_insert_with(|| name.to_string());
        }
    }

    /// The music as a sample of the sound table on a 2-D voice, looping, centred.
    /// Rev 12: that voice is the music voice in every respect: it plays at the music's gain (the level times
    /// `musicVolume`), exempt from `effectsVolume`, and follows every later change of the music's volume
    /// ([`SoundSystem::follow_music_volume`]).
    fn play_music_sample(&mut self, events: &mut EventLog, t: u64, name: &str, gain: f32) {
        let inst = self.request(
            events,
            t,
            name,
            gain,
            0,
            Channel::TwoD,
            None,
            None,
            None,
            None,
        );
        self.music_2d = inst.map(|i| (i, name.to_ascii_lowercase()));
        self.set_music_2d_volume(gain);
    }

    /// The music voice played as a sample at `gain` without the `effectsVolume` setting (0 while muted).
    fn set_music_2d_volume(&mut self, gain: f32) {
        let Some((inst, _)) = self.music_2d.as_ref() else {
            return;
        };
        let inst = *inst;
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            let v = if self.muted { 0 } else { level(gain) };
            let h = self.handles[i];
            let mut mixer = self.lock();
            mixer.set_sample_bus(h, Bus::Music);
            mixer.set_sample_volume(h, v);
        }
    }

    /// `mixer` rev 12 §1.1 item 4, `natives misc` §4.4: a change of the music's volume (the
    /// `musicVolume` option, the script's music level, the duck's cut, a video's mute and its end) reaches the playing
    /// music voice: the stream's and the sample voice's alike, at the level times `musicVolume`.
    fn follow_music_volume(&mut self) {
        let gain = self.music_gain();
        if let Some(m) = &self.music {
            let id = m.id;
            let v = if self.muted { 0 } else { level(gain) };
            self.lock().set_stream_volume(id, v);
        }
        self.set_music_2d_volume(gain);
    }

    /// The stored ambient level changes (`SetAmbientVolume`, the level a `StartAmbient` sets after its start, a
    /// duck switch's cut; `natives misc` §4.4 rules 1–3): the next ambient loop starts at it, and the playing loop
    /// follows it, never above its start gain. The change of a playing voice writes no `set` event.
    pub fn set_ambient_level(&mut self, level: f32) {
        self.ambient_level = level;
        if let Some(inst) = self.ambient_2d
            && !self.muted
        {
            let gain = vtm_game::world::load::ambient_gain(self.ambient_start, level);
            self.set_instance_volume(inst, gain);
        }
        if let Some(a) = &self.ambient
            && !self.muted
        {
            let gain = vtm_game::world::load::ambient_gain(self.ambient_start, level);
            let v = voice_level(gain, self.settings.effects_volume, false);
            let id = a.id;
            self.lock().set_stream_volume(id, v);
        }
    }

    /// The stored music level changes (a scene that begins with music, `load` §10 and `natives misc` §4.5; a
    /// script's `SetMusicVolume`, the level a `StartMusic` sets after its start, a duck switch's cut; §4.4 rules 1,
    /// 2): the next music the menus start starts at it; the playing music voice follows (§4.4
    /// `SetMusicVolume`, `mixer` rev 12 Q1400).
    pub fn set_music_level(&mut self, level: f32) {
        self.music_level = level;
        self.follow_music_volume();
    }

    /// The stored music level ([`SoundSystem::set_music_level`]).
    pub fn music_level(&self) -> f32 {
        self.music_level
    }

    /// The stored ambient level ([`SoundSystem::set_ambient_level`]): 0.25 at program start, then the last one set,
    /// cut by every duck switch since.
    pub fn ambient_level(&self) -> f32 {
        self.ambient_level
    }

    /// The cut of a duck or mute switch on the stored music level (`natives misc` §4.4 rule 2: P = ⌊100 × level⌋,
    /// the level L(P), limited to [0, 1]); the playing music voice follows.
    pub fn cut_music_level(&mut self) {
        self.music_level =
            vtm_game::rpg::conversation::timing::cut_level(self.music_level).clamp(0.0, 1.0);
        self.follow_music_volume();
    }

    /// The end of the running location (`load` rev 24 §10, Q1251: every location change, an exit, `Jump`, a
    /// chronicle change): the music voice and the ambient voice stop and their sounds are forgotten; neither level
    /// changes.
    pub fn location_ended(&mut self, events: &mut EventLog, t: u64) {
        self.stop_music(events, t);
        self.stop_ambient(events, t);
    }

    /// The music voice's gain: the stored level times the `musicVolume` setting.
    fn music_gain(&self) -> f32 {
        self.music_level * self.settings.music_volume
    }

    /// The cut of a duck or mute switch made by a location change (`natives misc` §4.4 rule 2; `neutral dump`
    /// rev 15 §6.1: an exit, a jump or a save-game load, D): the stored ambient level becomes L(⌊100 × level⌋), so
    /// the scene's ambient loop of the next location start starts at the cut level (O: `stream_vol.tsv`, 0.19 = the
    /// cut of L(20) at every later `CNVT_3_1` start; the default 0.25 is kept).
    pub fn cut_ambient_level(&mut self) {
        self.ambient_level = vtm_game::rpg::conversation::timing::cut_level(self.ambient_level);
    }

    /// A sector sound (`pos` `None`, a 2D voice) or point sound (a 3D voice at `pos`) of the scene, looping until
    /// [`SoundSystem::stop_scene_loops`].
    pub fn scene_loop(
        &mut self,
        events: &mut EventLog,
        t: u64,
        name: &str,
        vol: f32,
        pos: Option<[f32; 3]>,
    ) {
        let inst = match pos {
            None => self.request_2d(events, t, name, vol, 0),
            Some(p) => self.request_3d(events, t, name, vol, 0, p, None),
        };
        self.scene_loops.extend(inst);
    }

    /// Stops the scene's sector and point sounds that still play.
    pub fn stop_scene_loops(&mut self, events: &mut EventLog, t: u64) {
        for inst in std::mem::take(&mut self.scene_loops) {
            self.stop_instance(events, t, inst);
        }
        let started: Vec<u64> = self
            .scene_sounds
            .sector
            .iter()
            .filter_map(|x| x.1.inst)
            .chain(self.scene_sounds.point.iter().filter_map(|x| x.1))
            .collect();
        for inst in started {
            self.stop_instance(events, t, inst);
            self.fixed_range.remove(&inst);
        }
        self.scene_sounds = SceneSounds::default();
    }

    /// A scene begins: the sector and point sounds of both scenes replace the previous ones
    /// (those still playing stop); none starts now: the sound updates of the frames start them.
    pub fn set_scene_sounds(
        &mut self,
        events: &mut EventLog,
        t: u64,
        sector: Vec<SectorSound>,
        point: Vec<PointSound>,
    ) {
        self.stop_scene_loops(events, t);
        // `mixer` rev 8 §1.1 item 4: the point sounds a scene loads stay in the sound table after the
        // scene ends.
        let old: Vec<String> = self
            .scene_sounds
            .point
            .iter()
            .map(|(p, _)| table_key(&p.name))
            .collect();
        self.kept_samples.extend(old);
        self.scene_sounds = SceneSounds {
            sector: sector
                .into_iter()
                .map(|x| (x, SectorVoice::default()))
                .collect(),
            point: point.into_iter().map(|x| (x, None)).collect(),
            point_min: Vec::new(),
            listener: None,
        };
    }

    /// The minimum distances of the scene's point sounds, in the order [`SoundSystem::set_scene_sounds`]
    /// got them: the distance law of a stereo point sound, which plays on a 2-D voice (`mixer` §1.1 item 4,
    /// `load` rev 19 §10), runs from minimum to maximum distance.
    pub fn set_point_sound_min(&mut self, min: Vec<f32>) {
        self.scene_sounds.point_min = min;
    }

    /// The scene part of the frame's sound update with the listener at `pos` in `sector`, in
    /// a mode with a listener sector: [`SoundSystem::scene_listener_update`] with `Some(sector)`.
    pub fn scene_sound_update(
        &mut self,
        events: &mut EventLog,
        t: u64,
        pos: [f32; 3],
        sector: Option<u32>,
    ) {
        self.scene_listener_update(events, t, pos, Some(sector));
    }

    /// The scene part of the frame's sound update, before the voice update of the same
    /// frame ([`SoundSystem::voice_update`]) and the requests carried out at the end of the frame. The listener is at
    /// `pos` (the viewer's position); `sector` is the listener sector (the viewer's sector, itself `None` when the
    /// viewer is in no sector), `None` outside the game mode and its paused form, where no sector change is noticed
    /// and no point sound starts.
    ///
    /// At a change of the listener sector (the first one after a scene begin counts as a change from no sector):
    /// (a) the voice of every record of the old sector that the new sector does not list starts fading out; (b) for
    /// every record the new sector lists, a voice that does not play starts (2-D, looping, centred, at the record's
    /// volume, which is at once set to 0) and fades in; one that plays (also while it fades out) fades in from the
    /// volume it has. Then every point sound of the listener sector whose voice does not play starts when the
    /// listener is strictly closer than its maximum distance (positional, looping, the record's volume).
    pub fn scene_listener_update(
        &mut self,
        events: &mut EventLog,
        t: u64,
        pos: [f32; 3],
        sector: Option<Option<u32>>,
    ) {
        self.listener_pos = Some(pos);
        let Some(sector) = sector else {
            return;
        };
        let lists = |sectors: &[u32]| sector.is_some_and(|s| sectors.contains(&s));
        if self.scene_sounds.listener != Some(sector) {
            let old = self.scene_sounds.listener.flatten();
            self.scene_sounds.listener = Some(sector);
            let rate = |dv: f32| dv / SECTOR_SOUND_FADE_S;
            for i in 0..self.scene_sounds.sector.len() {
                let (x, v) = self.scene_sounds.sector[i].clone();
                let playing = v.inst.is_some_and(|k| self.instance_playing(k));
                let voice = &mut self.scene_sounds.sector[i].1;
                if !playing {
                    *voice = SectorVoice::default();
                }
                if lists(&x.sectors) {
                    if playing {
                        voice.fade = Fade::In(rate(x.vol - voice.vol));
                    } else if let Some(k) = self.request_2d(events, t, &x.name, x.vol, 0) {
                        self.set_instance_volume(k, 0.0);
                        self.scene_sounds.sector[i].1 = SectorVoice {
                            inst: Some(k),
                            vol: 0.0,
                            fade: Fade::In(rate(x.vol)),
                        };
                    }
                } else if playing && old.is_some_and(|s| x.sectors.contains(&s)) {
                    voice.fade = Fade::Out(rate(voice.vol));
                }
            }
        }
        for i in 0..self.scene_sounds.point.len() {
            let (x, inst) = self.scene_sounds.point[i].clone();
            if !lists(&x.sectors) || inst.is_some_and(|k| self.instance_playing(k)) {
                continue;
            }
            if distance(pos, x.pos) < f64::from(x.range) {
                // `mixer` §1.1 item 4: a stereo point sound plays on a 2-D voice, with the distance law of a 2-D
                // voice at a position.
                let min = self.scene_sounds.point_min.get(i).copied().unwrap_or(0.0);
                let law = (min, x.range);
                let started = self.request_3d_law(events, t, &x.name, x.vol, 0, x.pos, None, law);
                if let Some(k) = started {
                    self.fixed_range.insert(k, (x.pos, x.range));
                }
                self.scene_sounds.point[i].1 = started;
            }
        }
    }

    /// `soundcache n`: the loaded sound data is released
    /// (nothing plays any more) and the cache size becomes `size` bytes. The released sounds' lip files go with them.
    pub fn set_cache_size(&mut self, size: u64) {
        self.files.retain(|k, _| !k.starts_with("sfx:"));
        self.lips.retain(|k, _| !k.starts_with("sfx:"));
        self.cache_size = size;
    }

    /// Registers the voice playing `inst`, started at the fixed position `pos`, for the range stop of the voice update
    ///
    pub fn stop_beyond_range(&mut self, inst: u64, pos: [f32; 3], max_dist: f32) {
        let pos = self.voice_place(inst).unwrap_or(pos);
        self.fixed_range.insert(inst, (pos, max_dist));
    }

    /// Registers the voice playing `inst`, started at `pos`, the place of the thing `key` (script id `thing`) it
    /// follows, with the maximum distance `max_dist`, so that it becomes a fixed-position voice with the range stop
    /// when the thing is removed ([`SoundSystem::thing_removed`]). `load` rev 25 §10: the voice's place is
    /// the one its start took (with [`REUSED_VOICE_KEEPS_PLACE`]: a reused voice's kept place). A 2-D
    /// voice at a thing follows it by the same rule.
    pub fn follows_thing(
        &mut self,
        inst: u64,
        key: &str,
        thing: i32,
        max_dist: f32,
        pos: [f32; 3],
    ) {
        // Rev 25: the place the start took (a reused voice's kept place).
        let place = self.voice_place(inst).unwrap_or(pos);
        self.following.insert(
            inst,
            Following {
                key: key.to_owned(),
                thing,
                max_dist,
                place,
            },
        );
    }

    /// The place of the sample voice playing `inst` (its start's place or the place it took last).
    fn voice_place(&self, inst: u64) -> Option<[f32; 3]> {
        let i = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))?;
        self.voice_places.get(&i).copied()
    }

    /// The sample voice playing `inst` takes `place` (kept after its end for its next use).
    fn set_voice_place(&mut self, inst: u64, place: [f32; 3]) {
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            self.voice_places.insert(i, place);
        }
    }

    /// Gives the voice playing `inst` the distance law of a 2-D voice with a place: when
    /// it plays on a 2-D voice (a stereo sound, or an MP3 sound at a thing: `natives misc` §4.2 rule 6; an MP3
    /// sound plays from memory on a 2-D sample voice), its volume becomes v₀ · (1 − d / (maxDist − minDist)) with d
    /// the distance from `place` (its thing's position, or its fixed position) to the listener now, and the voice
    /// update applies the law again every time to the distance from the voice's place (the place a following voice
    /// took last, the fixed place of a voice at a position or of one whose thing was removed). The voice takes its
    /// place at its start (the engine places a voice exactly where it is started, which §10 allows), so the law runs
    /// from its first update on. A 3-D voice is left to the mixer's law.
    pub fn set_distance_law(
        &mut self,
        inst: u64,
        v0: f32,
        min_dist: f32,
        max_dist: f32,
        place: [f32; 3],
    ) {
        let two_d = self
            .voices
            .iter()
            .flatten()
            .any(|v| v.inst == inst && v.kind == VoiceKind::TwoD);
        if !two_d {
            return;
        }
        let law = DistanceLaw {
            v0: v0.clamp(0.0, 1.0),
            min_dist,
            max_dist,
        };
        self.two_d_law.insert(inst, law);
        let place = self.voice_place(inst).unwrap_or(place);
        if let Some(l) = self.listener_pos {
            self.set_instance_volume(inst, law.start_volume(distance(place, l)));
        }
    }

    /// The distance law of the 2-D voices with a place in the voice update, after their place
    /// step; a voice that no longer plays is forgotten.
    fn distance_law_update(&mut self) {
        let Some(l) = self.listener_pos else {
            return;
        };
        let mut insts: Vec<u64> = self.two_d_law.keys().copied().collect();
        insts.sort_unstable();
        for inst in insts {
            if !self.instance_playing(inst) {
                self.two_d_law.remove(&inst);
                continue;
            }
            let place = self
                .following
                .get(&inst)
                .map(|f| f.place)
                .or_else(|| self.fixed_range.get(&inst).map(|r| r.0));
            if let (Some(place), Some(law)) = (place, self.two_d_law.get(&inst).copied()) {
                self.set_instance_volume(inst, law.start_volume(distance(place, l)));
            }
        }
    }

    /// Sets where the voice update finds the followed things (by script id; `None`: the thing is gone), once.
    pub fn set_follow_source(&mut self, source: impl FnOnce() -> FollowSource) {
        if self.follow_source.is_none() {
            self.follow_source = Some(source());
        }
    }

    /// The thing `key` is removed at `pos`: its 3-D voices stay at the
    /// place they took last and are from now on fixed-position voices, stopped in the first voice update in which the
    /// listener is farther than their maximum distance. Rev 18 (D): that place may lie up to 2 units from `pos`;
    /// without a source of the things' places (no voice update took one) the place is taken by the same step now.
    pub fn thing_removed(&mut self, key: &str, pos: [f32; 3]) {
        let mut moved: Vec<u64> = self
            .following
            .iter()
            .filter(|(_, f)| f.key == key)
            .map(|(&i, _)| i)
            .collect();
        moved.sort_unstable();
        for inst in moved {
            let Some(f) = self.following.remove(&inst) else {
                continue;
            };
            let place = if self.follow_source.is_none() {
                follow_step(f.place, pos)
            } else {
                f.place
            };
            if self.instance_playing(inst) {
                self.fixed_range.insert(inst, (place, f.max_dist));
                self.set_voice_place(inst, place);
            }
        }
    }

    /// The position step of the following voices in the voice update: each takes its thing's
    /// position when the thing is more than 2 units away; a voice that no longer plays is forgotten (audit
    /// m8-audit8-4 note 9).
    fn follow_update(&mut self) {
        let mut insts: Vec<u64> = self.following.keys().copied().collect();
        insts.sort_unstable();
        for inst in insts {
            if !self.instance_playing(inst) {
                self.following.remove(&inst);
                continue;
            }
            let Some(source) = self.follow_source.as_ref() else {
                continue;
            };
            let Some(f) = self.following.get(&inst) else {
                continue;
            };
            if let Some(at) = source(f.thing) {
                let place = follow_step(f.place, at);
                if let Some(f) = self.following.get_mut(&inst) {
                    f.place = place;
                }
                self.set_voice_place(inst, place);
            }
        }
    }

    /// The sound update forgets the sector it saw last (`load` rev 16 §10 "Sector sounds": at a return from the
    /// paused form and every other switch into the game mode): its next update with a listener sector is a change
    /// from no sector, which fades nothing out.
    pub fn forget_listener_sector(&mut self) {
        self.scene_sounds.listener = None;
    }

    /// Sets the listener position, for the next sound update.
    pub fn set_listener_position(&mut self, pos: [f32; 3]) {
        self.listener_pos = Some(pos);
    }

    /// The whole sound update of a frame of a running game:
    /// the scene part ([`SoundSystem::scene_listener_update`]) at the listener position last set
    /// ([`SoundSystem::set_listener_position`]) with the listener sector `sector` (`None`: no listener sector), then
    /// the voice update by `dt_s` seconds of frame time. From the first call on, the audio update makes no voice
    /// update of its own.
    pub fn game_sound_update(
        &mut self,
        events: &mut EventLog,
        t: u64,
        sector: Option<Option<u32>>,
        dt_s: f32,
    ) {
        self.game_drives = true;
        if let Some(pos) = self.listener_pos {
            self.scene_listener_update(events, t, pos, sector);
        }
        self.voice_update(events, t, dt_s);
    }

    /// The voice update of the frame's sound update, after its scene part, also in a
    /// frame without a listener sector: every sector-sound fade takes its step of `dt_s` seconds of frame time (the
    /// real-time step, neither paused nor scaled); a fade-in that reaches the record's volume stays there, a
    /// fade-out stops its voice in the first update in which its volume falls below 0; and every voice started at a
    /// fixed position with a maximum distance stops when the listener is farther than that distance (strictly).
    pub fn voice_update(&mut self, events: &mut EventLog, t: u64, dt_s: f32) {
        self.follow_update();
        for i in 0..self.scene_sounds.sector.len() {
            let (x, v) = self.scene_sounds.sector[i].clone();
            let Some(k) = v.inst else { continue };
            if !self.instance_playing(k) {
                self.scene_sounds.sector[i].1 = SectorVoice::default();
                continue;
            }
            let mut v = v;
            match v.fade {
                Fade::None => continue,
                Fade::In(r) => {
                    v.vol += r * dt_s;
                    if v.vol >= x.vol {
                        v.vol = x.vol;
                        v.fade = Fade::None;
                    }
                }
                Fade::Out(r) => {
                    v.vol -= r * dt_s;
                    if v.vol < 0.0 {
                        self.stop_instance(events, t, k);
                        self.scene_sounds.sector[i].1 = SectorVoice::default();
                        continue;
                    }
                }
            }
            self.set_instance_volume(k, v.vol);
            self.scene_sounds.sector[i].1 = v;
        }
        self.distance_law_update();
        let Some(l) = self.listener_pos else {
            return;
        };
        let mut fixed: Vec<(u64, ([f32; 3], f32))> =
            self.fixed_range.iter().map(|(k, v)| (*k, *v)).collect();
        fixed.sort_by_key(|x| x.0);
        for (k, (p, max)) in fixed {
            if !self.instance_playing(k) {
                self.fixed_range.remove(&k);
            } else if distance(l, p) > f64::from(max) {
                self.stop_instance(events, t, k);
                self.fixed_range.remove(&k);
            }
        }
    }

    /// Sets the volume of the sample voice playing `inst` (0 … 1 before the `effectsVolume` setting); no event (a
    /// playing voice's volume change writes none, `neutral dump` rev 15 §6.1).
    fn set_instance_volume(&mut self, inst: u64, vol: f32) {
        if let Some(&(_, id)) = self.table_streams.iter().find(|x| x.0 == inst) {
            let level = voice_level(vol, self.settings.effects_volume, false);
            self.lock().set_stream_volume(id, level);
            return;
        }
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.inst == inst))
        {
            let level = voice_level(vol, self.settings.effects_volume, false);
            let h = self.handles[i];
            self.lock().set_sample_volume(h, level);
        }
    }

    /// Whether sound `name` is in the game's sound table as a loaded sample (`mixer` rev 7 §1.1 item 4: one
    /// sound per name, the name lower-cased without path and extension).
    fn sample_in_table(&self, name: &str) -> bool {
        // Rev 8: the samples stay in the table after their last user, a scene's end included: the point and
        // sector sounds of every scene that began (loaded with the scene, before its ambient starts), every foley,
        // interface or scene sound loaded. A sample a script's sound call played leaves the table when its voice ends
        // (rev 7 r2 precision): it is in the table only while such a voice plays it.
        let want = table_key(name);
        // Rev 11: a name kept as a stream is never a sample (a name keeps the kind of its first request).
        if self.kept_streams.contains_key(&want) {
            return false;
        }
        self.kept_samples.contains(&want)
            || self
                .scene_sounds
                .point
                .iter()
                .any(|(p, _)| table_key(&p.name) == want)
            || self
                .voices
                .iter()
                .flatten()
                .any(|v| table_key(&v.name) == want)
    }

    /// Whether sound `name` is in the game's sound table as a stream (rev 8 §1.1 item 4): the music or the ambient
    /// loop opened as a stream and still open.
    fn stream_in_table(&self, name: &str) -> bool {
        let want = table_key(name);
        if self.kept_streams.contains_key(&want) {
            return true;
        }
        !self.sample_in_table(name)
            && [&self.music, &self.ambient]
                .into_iter()
                .flatten()
                .any(|m| table_key(&m.request) == want)
    }

    /// The request that opened the stream the table holds for `name` ([`SoundSystem::stream_in_table`]): its file is
    /// the one already read, so a later request finds it without a new search.
    fn table_stream_request(&self, name: &str) -> Option<String> {
        let want = table_key(name);
        if let Some(opened) = self.kept_streams.get(&want) {
            return Some(opened.clone());
        }
        [&self.music, &self.ambient]
            .into_iter()
            .flatten()
            .find(|m| table_key(&m.request) == want)
            .map(|m| m.request.clone())
    }

    /// The next request is a script's sound call: its sample is freed when its voice ends (rev 7 r2 precision).
    pub fn next_request_frees(&mut self) {
        self.freeing = true;
    }

    /// The next request starts its voice at stereo position `pan` (−1 left .. +1 right; `natives misc` §4.2 rule
    /// 4: a script's `CreateLocal`); its `start` record carries it.
    pub fn next_request_pans(&mut self, pan: f32) {
        self.next_pan = pan.clamp(-1.0, 1.0);
    }

    /// Stops the ambient loop.
    pub fn stop_ambient(&mut self, events: &mut EventLog, t: u64) {
        if let Some(inst) = self.ambient_2d.take() {
            self.stop_instance(events, t, inst);
        }
        if let Some(m) = self.ambient.take() {
            self.lock().close_stream(m.id);
            events.push(Event::Stop(SoundInst {
                t,
                src: Src::Engine,
                inst: m.inst,
            }));
        }
    }

    /// The music being played (its request name), if any.
    pub fn music(&self) -> Option<&str> {
        self.music
            .as_ref()
            .map(|m| m.request.as_str())
            .or(self.music_2d.as_ref().map(|(_, n)| n.as_str()))
    }

    /// Stops the music stream (or the music played as a sample, Q1153).
    pub fn stop_music(&mut self, events: &mut EventLog, t: u64) {
        if let Some((inst, _)) = self.music_2d.take() {
            self.stop_instance(events, t, inst);
        }
        if let Some(m) = self.music.take() {
            self.lock().close_stream(m.id);
            events.push(Event::Stop(SoundInst {
                t,
                src: Src::Engine,
                inst: m.inst,
            }));
        }
    }

    /// A full-screen video starts: every playing game sound stops and the music is muted (startup_loop §6.5). The
    /// music played as a sample is the music voice: muted, not stopped.
    pub fn video_started(&mut self, events: &mut EventLog, t: u64) {
        let music = self.music_2d.as_ref().map(|m| m.0);
        for i in 0..self.voices.len() {
            if music.is_some() && self.voices[i].as_ref().map(|v| v.inst) == music {
                continue;
            }
            self.stop_voice(i, events, t);
        }
        for (inst, _) in self.table_streams.clone() {
            self.stop_table_stream(events, t, inst);
        }
        self.muted = true;
        self.follow_music_volume();
    }

    /// The video ended or was skipped: the music mute is lifted.
    pub fn video_ended(&mut self) {
        self.muted = false;
        self.follow_music_volume();
    }

    /// One frame: the mixer advances to game frame `frame` (virtual clock) and finished voices end.
    pub fn update(&mut self, events: &mut EventLog, t: u64, frame: u64) {
        self.frame = frame;
        self.lock().set_game_frame(frame);
        self.reap(events, t);
        if let Some(out) = self.output.as_mut() {
            let mut m = self.mixer.lock().unwrap_or_else(|e| e.into_inner());
            out.pump(&mut m);
        }
    }

    /// Stops every voice still playing, the music included (the shutdown, startup_loop §8).
    pub fn stop_all(&mut self, events: &mut EventLog, t: u64) {
        self.reap(events, t);
        for i in 0..self.voices.len() {
            self.stop_voice(i, events, t);
        }
        // The voice streams of conversations and of a script's `PlayVoice` still playing are voices too
        // (`startup loop` §8: every voice still playing is stopped; O `m5/quest_takeexit` t 201: the
        // `PlayVoice` line of t 177 stopped at the quit).
        let mut playing: Vec<u32> = self
            .conv_voices
            .iter()
            .filter(|(_, v)| v.inst.is_some())
            .map(|(&h, _)| h)
            .collect();
        playing.sort_unstable();
        for h in playing {
            self.stop_voice_stream(events, t, h);
        }
        for (inst, _) in self.table_streams.clone() {
            self.stop_table_stream(events, t, inst);
        }
        self.stop_music(events, t);
        self.stop_ambient(events, t);
    }

    /// The `[mixer]` settings in effect.
    pub fn settings(&self) -> &MixerSettings {
        &self.settings
    }

    /// Whether a sound provider is open.
    pub fn provider_open(&self) -> bool {
        self.provider_open
    }

    /// Sets the music volume option (applies to the playing music at once, menus §10.4.4; its gain is the stored
    /// music level times the option, `natives misc` §4.4 rule 2).
    pub fn set_music_volume(&mut self, v: f32) {
        self.settings.music_volume = v;
        self.follow_music_volume();
    }

    /// Sets the effects volume option (applies to sounds started afterwards).
    pub fn set_effects_volume(&mut self, v: f32) {
        self.settings.effects_volume = v;
    }

    pub fn set_speaker_type(&mut self, t: u32) {
        self.settings.speaker_type = t;
    }
}

/// The sound system as the hooks share it (the menu runtime requests sounds, the audio hook advances it).
pub type SharedSound = Rc<RefCell<SoundSystem>>;

/// The sound system on the engine's [`Audio`] hook.
pub struct GameAudio(pub SharedSound);

impl Audio for GameAudio {
    fn update(&mut self, ctx: &mut Ctx) {
        let mut s = self.0.borrow_mut();
        if ctx.mode == Mode::Video {
            // Only the mixer's time runs on (the video's own sound plays).
            s.frame = ctx.clock.frame();
            s.lock().set_game_frame(s.frame);
            return;
        }
        // `load` rev 14 / 15 §10: the voice update of the sound update, after its scene part (the world update's
        // `scene_sound_update`), by the frame's real-time step, unless the game makes the whole sound update itself.
        if !s.game_drives {
            let dt_s = (ctx.real_dt_ms.max(0.0) / 1000.0) as f32;
            s.voice_update(ctx.events, ctx.t, dt_s);
        }
        s.update(ctx.events, ctx.t, ctx.clock.frame());
    }

    fn stop_all(&mut self, ctx: &mut Ctx) {
        self.0.borrow_mut().stop_all(ctx.events, ctx.t);
    }

    fn video_started(&mut self, ctx: &mut Ctx) {
        self.0.borrow_mut().video_started(ctx.events, ctx.t);
    }

    fn video_ended(&mut self, _ctx: &mut Ctx) {
        self.0.borrow_mut().video_ended();
    }
}

/// The sound table's key of a name: lower-cased, without path and extension.
fn table_key(n: &str) -> String {
    let n = n.rsplit(['/', '\\']).next().unwrap_or(n);
    let n = n.rsplit_once('.').map_or(n, |(stem, _)| stem);
    n.to_ascii_lowercase()
}

/// The random screams of the Tremere laboratories ask for two files by names that the game never had.
fn true_name(name: &str) -> &str {
    if name.eq_ignore_ascii_case("Screams_Anezka_tk8.wav") {
        "Anezka_Scream_8.wav"
    } else if name.eq_ignore_ascii_case("Screams_Anezka_tk10.wav") {
        "Anezka_Scream_10.wav"
    } else {
        name
    }
}
