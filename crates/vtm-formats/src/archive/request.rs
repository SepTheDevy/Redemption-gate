//! What the game asks for: every request family as a [`Resource`], which yields the lookup
//! requests (kind, name after the default-extension rule, open mode) in the order they are tried.

use vtm_platform::fs::CMode;
use vtm_platform::fs::roots::AssetKind;

use super::ext::{append, cut, replace, strip};

/// Names held in the game's 32-byte buffers keep at most this many bytes.
pub const NAME_MAX: usize = 31;

/// One lookup request: a kind (`None` = direct, no kind list), the name as looked up, and the C runtime mode a loose
/// file is opened with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub kind: Option<AssetKind>,
    pub name: Vec<u8>,
    pub mode: CMode,
}

const BINARY: CMode = CMode {
    write: false,
    text: false,
};
const TEXT: CMode = CMode {
    write: false,
    text: true,
};

/// The fixed-name rules data files (clans, disciplines, effects, particles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulesFile {
    /// `game.ncd`.
    Clans,
    /// `game.ndg`, read before `game.ndd`.
    DisciplineGroups,
    /// `game.ndd`.
    Disciplines,
    /// `effects.ned`.
    Effects,
    /// `game.npd`.
    Particles,
}

impl RulesFile {
    pub fn file_name(self) -> &'static [u8] {
        match self {
            RulesFile::Clans => b"game.ncd",
            RulesFile::DisciplineGroups => b"game.ndg",
            RulesFile::Disciplines => b"game.ndd",
            RulesFile::Effects => b"effects.ned",
            RulesFile::Particles => b"game.npd",
        }
    }
}

/// A request family of §6 with the name the data or the program supplies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resource<'a> {
    /// Level `.nil`: as given.
    Level(&'a [u8]),
    /// The scene of a level: level name cut to 31 bytes, extension replaced by `NSD`.
    SceneOfLevel(&'a [u8]),
    /// A scene named by a chronicle location: as given.
    Scene(&'a [u8]),
    /// A scene named by a save: `NSD` appended.
    SceneOfSave(&'a [u8]),
    /// Camera path: `Paths\` + name, direct.
    CameraPath(&'a [u8]),
    /// Model: append `NOD`.
    Model(&'a [u8]),
    /// Keyframe animation: append `nad`.
    KeyframeAnim(&'a [u8]),
    /// Motion set: append `NMS`.
    MotionSet(&'a [u8]),
    /// Material: replace `NAM`.
    Material(&'a [u8]),
    /// The bitmap of a material without `.nam`, and every texture: append `TGA`.
    Texture(&'a [u8]),
    /// UI bitmaps (icons, discipline and clan icons): as given.
    UiBitmap(&'a [u8]),
    /// Font: cut to 31 bytes, extension stripped, append `nfd`.
    Font(&'a [u8]),
    /// UI layout: the path as the program gives it (e.g. `ui\MainMenu.nui`), direct, text mode.
    UiLayout(&'a [u8]),
    /// Thing templates: append `NOT`.
    Templates(&'a [u8]),
    /// Character: append `npc`, text mode.
    Character(&'a [u8]),
    /// The fixed-name rules data files.
    Rules(RulesFile),
    /// Treasure tables: `game` + append `ntt`, text mode.
    TreasureTables,
    /// AI class: lower-cased, cut to 31 bytes, as given.
    Ai(&'a [u8]),
    /// Foley set: lower-cased, cut to 31 bytes, as given (sound effects kind).
    Foley(&'a [u8]),
    /// Explosion: append `nex`, text mode.
    Explosion(&'a [u8]),
    /// Store: as given.
    Store(&'a [u8]),
    /// Conversation: append `nco`, text mode.
    Conversation(&'a [u8]),
    /// Quest: append `nqd`.
    Quest(&'a [u8]),
    /// String table: lower-cased, cut to 31 bytes, append `nls`, text mode.
    StringTable(&'a [u8]),
    /// The credits string table `credits.nls`.
    Credits,
    /// Episode text `.ntx`: as given.
    EpisodeText(&'a [u8]),
    /// Voice table: lower-cased, cut to 31 bytes, append `nvo`, text mode.
    VoiceTable(&'a [u8]),
    /// Chronicle: replace `NSC`.
    Chronicle(&'a [u8]),
    /// Chronicle manifest: replace `NMF`.
    Manifest(&'a [u8]),
    /// Chronicle scene list: replace `NSS`.
    SceneList(&'a [u8]),
    /// Storyteller list: append `nst`, text mode.
    StorytellerList(&'a [u8]),
    /// "Does this chronicle exist": as given.
    ChronicleExists(&'a [u8]),
    /// A sound that is not streamed: n = the name lower-cased, cut to 31 bytes, extension stripped; `n` + `.WAV` in
    /// sound effects, then n with extension replaced by `MP3` in streamed audio.
    Sound(&'a [u8]),
    /// A streamed sound: n (as for [`Resource::Sound`]) with extension replaced by `MP3` in streamed audio, then
    /// replaced by `WAV` in sound effects (opened by resolved path).
    StreamedSound(&'a [u8]),
    /// The sample data of a loaded WAV: its resolved path, direct.
    WavData(&'a [u8]),
    /// The lip-sync file of a sound: its resolved path with the extension replaced by `NLP`, direct.
    LipSync(&'a [u8]),
    /// Full-screen video: as given (opened by resolved path).
    Video(&'a [u8]),
    /// Any other direct request (save files): the path as given.
    Direct(&'a [u8]),
}

fn lower_cut(name: &[u8]) -> Vec<u8> {
    cut(name, NAME_MAX).to_ascii_lowercase()
}

impl Resource<'_> {
    /// The lookup requests of the family, in the order they are tried (two for sounds, one otherwise).
    pub fn requests(&self) -> Vec<Request> {
        use AssetKind as K;
        let one = |kind: Option<AssetKind>, name: Vec<u8>, mode: CMode| {
            vec![Request { kind, name, mode }]
        };
        match *self {
            Resource::Level(n) => one(Some(K::Levels), n.to_vec(), BINARY),
            Resource::SceneOfLevel(n) => {
                one(Some(K::Scenes), replace(cut(n, NAME_MAX), b"NSD"), BINARY)
            }
            Resource::Scene(n) => one(Some(K::Scenes), n.to_vec(), BINARY),
            Resource::SceneOfSave(n) => one(Some(K::Scenes), append(n, b"NSD"), BINARY),
            Resource::CameraPath(n) => {
                let mut p = b"Paths\\".to_vec();
                p.extend_from_slice(n);
                one(None, p, BINARY)
            }
            Resource::Model(n) => one(Some(K::Models), append(n, b"NOD"), BINARY),
            Resource::KeyframeAnim(n) => one(Some(K::KeyframeAnims), append(n, b"nad"), BINARY),
            Resource::MotionSet(n) => one(Some(K::Motions), append(n, b"NMS"), BINARY),
            Resource::Material(n) => one(Some(K::Materials), replace(n, b"NAM"), BINARY),
            Resource::Texture(n) => one(Some(K::Materials), append(n, b"TGA"), BINARY),
            Resource::UiBitmap(n) => one(Some(K::Interface), n.to_vec(), BINARY),
            Resource::Font(n) => one(
                Some(K::Interface),
                append(&strip(cut(n, NAME_MAX)), b"nfd"),
                BINARY,
            ),
            Resource::UiLayout(n) => one(None, n.to_vec(), TEXT),
            Resource::Templates(n) => one(Some(K::Templates), append(n, b"NOT"), BINARY),
            Resource::Character(n) => one(Some(K::RulesData), append(n, b"npc"), TEXT),
            Resource::Rules(f) => one(Some(K::RulesData), f.file_name().to_vec(), BINARY),
            Resource::TreasureTables => one(Some(K::TreasureTables), append(b"game", b"ntt"), TEXT),
            Resource::Ai(n) => one(Some(K::Ai), lower_cut(n), BINARY),
            Resource::Foley(n) => one(Some(K::SoundEffects), lower_cut(n), BINARY),
            Resource::Explosion(n) => one(Some(K::Explosions), append(n, b"nex"), TEXT),
            Resource::Store(n) => one(Some(K::Stores), n.to_vec(), BINARY),
            Resource::Conversation(n) => one(Some(K::Conversations), append(n, b"nco"), TEXT),
            Resource::Quest(n) => one(Some(K::Quests), append(n, b"nqd"), BINARY),
            Resource::StringTable(n) => {
                one(Some(K::StringTables), append(&lower_cut(n), b"nls"), TEXT)
            }
            Resource::Credits => one(Some(K::StringTables), b"credits.nls".to_vec(), TEXT),
            Resource::EpisodeText(n) => one(Some(K::StringTables), n.to_vec(), BINARY),
            Resource::VoiceTable(n) => {
                one(Some(K::VoiceTables), append(&lower_cut(n), b"nvo"), TEXT)
            }
            Resource::Chronicle(n) => one(Some(K::Chronicles), replace(n, b"NSC"), BINARY),
            Resource::Manifest(n) => one(Some(K::Chronicles), replace(n, b"NMF"), BINARY),
            Resource::SceneList(n) => one(Some(K::Chronicles), replace(n, b"NSS"), BINARY),
            Resource::StorytellerList(n) => one(Some(K::Chronicles), append(n, b"nst"), TEXT),
            Resource::ChronicleExists(n) => one(Some(K::Chronicles), n.to_vec(), BINARY),
            Resource::Sound(n) => {
                let base = strip(&lower_cut(n));
                let mut wav = base.clone();
                wav.extend_from_slice(b".WAV");
                vec![
                    Request {
                        kind: Some(K::SoundEffects),
                        name: wav,
                        mode: BINARY,
                    },
                    Request {
                        kind: Some(K::StreamedAudio),
                        name: replace(&base, b"MP3"),
                        mode: BINARY,
                    },
                ]
            }
            Resource::StreamedSound(n) => {
                let base = strip(&lower_cut(n));
                vec![
                    Request {
                        kind: Some(K::StreamedAudio),
                        name: replace(&base, b"MP3"),
                        mode: BINARY,
                    },
                    Request {
                        kind: Some(K::SoundEffects),
                        name: replace(&base, b"WAV"),
                        mode: BINARY,
                    },
                ]
            }
            Resource::WavData(p) => one(None, p.to_vec(), BINARY),
            Resource::LipSync(p) => one(None, replace(p, b"NLP"), BINARY),
            Resource::Video(n) => one(Some(K::Video), n.to_vec(), BINARY),
            Resource::Direct(p) => one(None, p.to_vec(), BINARY),
        }
    }

    /// Whether the family is opened by its resolved path by a player that reads only real files (videos, every MP3
    /// sound and every streamed sound, §5.2 item 1): such a resource found only as an archive member cannot be played.
    pub fn needs_loose_file(&self, request: &Request) -> bool {
        match self {
            Resource::Video(_) | Resource::StreamedSound(_) => true,
            Resource::Sound(_) => request.kind == Some(AssetKind::StreamedAudio),
            _ => false,
        }
    }
}
