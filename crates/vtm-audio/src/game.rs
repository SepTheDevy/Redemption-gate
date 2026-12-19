//! The game's voice requests: how a request to play a sound becomes a voice
//! before the library is involved, the volume it is given, and the nominal rate a started voice carries.
//!
//! Order of one request:
//! 1. **per-sound cap**: when the sound already plays on [`SAME_SOUND_CAP`] voices (of any kind), the oldest of them is
//!    stopped first, also when the request then fails;
//! 2. **range test** for positional requests ([`in_range`]): farther than the request's maximum distance from the
//!    listener, nothing starts (at exactly the maximum it starts);
//! 3. **allocation**: a free voice of the request's kind ([`VoiceKind`]), or the request is lost (no `start`, no
//!    `stop`); the sound's own playing instances give it no preference.
//!
//! The take-over request of `natives misc` §4.2 rule 7 is not modelled here. Levels (item 7) are the percent law
//! of `natives misc` §4.5, owned there.

/// At most this many voices play one sound; a further request stops the oldest of them first.
pub const SAME_SOUND_CAP: usize = 3;

/// The nominal rate of every stream voice, written as `rate` in the `sound` stream's `start` record whatever the
/// file's rate; the stream itself plays at its file's rate.
pub const NOMINAL_STREAM_RATE: u32 = 22_050;

/// The kind of voice a request takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoiceKind {
    /// One of the game's four 2D sample voices (2D requests; stereo positional sounds; MP3 sounds following a thing).
    TwoD,
    /// A positional (3D) sample voice.
    ThreeD,
    /// A stream voice (music, ambience).
    Stream,
}

/// The voice kind of a request: `positional` (at a position or following a thing), `stereo` (the
/// sound has two channels), `follows_mp3` (an MP3 sound following a thing), `stream` (a streamed sound).
pub fn voice_kind(positional: bool, stereo: bool, follows_mp3: bool, stream: bool) -> VoiceKind {
    if stream {
        VoiceKind::Stream
    } else if positional && !stereo && !follows_mp3 {
        VoiceKind::ThreeD
    } else {
        VoiceKind::TwoD
    }
}

/// The nominal rate of a started voice: [`NOMINAL_STREAM_RATE`] for a stream, the file's own sample
/// rate for a 2D or 3D sample. (A foley entry's rate factor is applied by the caller; no golden starts a sample whose
/// nominal rate is not its file's, mixer open point 6.)
pub fn nominal_rate(kind: VoiceKind, file_rate: u32) -> u32 {
    match kind {
        VoiceKind::Stream => NOMINAL_STREAM_RATE,
        VoiceKind::TwoD | VoiceKind::ThreeD => file_rate,
    }
}

/// The library volume of a voice the game requests: ⌊127 · x⌋ of x clamped to 0..1, where x is the
/// voice's own volume times the `effectsVolume` setting, except for the music voice (`music`), whose own volume
/// already carries the `musicVolume` setting. Every other voice of the game's requests is scaled: the ambient loop,
/// UI, foley, conversation speech and script sounds. (The video voice is not one of the game's requests: it plays at
/// 127 under the master volume only, video spec §9.)
pub fn voice_level(own: f32, effects_volume: f32, music: bool) -> i32 {
    let x = if music { own } else { own * effects_volume };
    (127.0 * x.clamp(0.0, 1.0)).floor() as i32
}

/// The game's range test of a positional request: the source starts when its distance from the
/// listener position is at most `max_distance`.
pub fn in_range(listener: [f32; 3], source: [f32; 3], max_distance: f32) -> bool {
    let d2: f32 = (0..3).map(|i| (source[i] - listener[i]).powi(2)).sum();
    d2 <= max_distance * max_distance
}

/// A busy voice as the request rule sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusyVoice<K> {
    /// The caller's key of the voice (its slot).
    pub key: K,
    pub kind: VoiceKind,
    /// The sound it plays (file name, lowercased).
    pub sound: String,
    /// Start order: smaller is older.
    pub started: u64,
}

/// What a request does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan<K> {
    /// The voice the per-sound cap stops first (a `stop` event), if any.
    pub stop: Option<K>,
    /// Whether the request finds a voice of its kind (after the stop): `false` = lost.
    pub start: bool,
}

/// Plans a request for `sound` on a voice of `kind`, with `busy` the voices playing now and `capacity` the number of
/// voices of that kind. `in_range`: the result of the range test (always `true` for non-positional requests).
pub fn plan_request<K: Clone + PartialEq>(
    busy: &[BusyVoice<K>],
    sound: &str,
    kind: VoiceKind,
    capacity: usize,
    in_range: bool,
) -> Plan<K> {
    let same: Vec<&BusyVoice<K>> = busy
        .iter()
        .filter(|v| v.sound.eq_ignore_ascii_case(sound))
        .collect();
    let stop = if same.len() >= SAME_SOUND_CAP {
        same.iter().min_by_key(|v| v.started).map(|v| v.key.clone())
    } else {
        None
    };
    let busy_kind = busy
        .iter()
        .filter(|v| v.kind == kind && stop.as_ref() != Some(&v.key))
        .count();
    Plan {
        stop,
        start: in_range && busy_kind < capacity,
    }
}
