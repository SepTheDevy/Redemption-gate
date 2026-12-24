//! Configuration values and the command line as a typed
//! [`GameConfig`].
//!
//! The stores themselves are the platform's ([`vtm_platform::cfg`]: [`Profile`]/[`Document`] for masquerade.ini,
//! [`RegistryStore`] for the emulated registry). This module adds the defaults (config §1), the order of the inputs at
//! start-up, the write moments and values and the registry values the game uses.
//!
//! Start-up order ([`GameConfig::startup`]): `[render]`/`[renderCustom]`, the command line, `[gameOptions]`, the
//! registry step (cfg §7.2), then `[mixer]` when the audio system starts (not with `-nosound`).
//!
//! Choices for points the spec leaves open: narrowed integers keep their low bits as an
//! unsigned number (`screenWidth` 70000 is 4464, a negative width becomes 65536 − |w| modulo 2^16); the render
//! sections are written only after they were read.
//! `screenDepth` is written as 16 after a windowed run.

pub mod bindings;
pub mod cmdline;

use vtm_platform::cfg::{
    Document, GAME_KEY, Profile, RegRoot, RegistryStore, TYPE_SZ, struct_text,
};
use vtm_platform::fs::roots::cd_root_path;
use vtm_platform::fs::{FsError, GameFs};

pub use bindings::{Action, Bindings};
pub use cmdline::{CmdOption, CommandLine, split_engine_switches};

/// Section names.
pub const MIXER: &[u8] = b"mixer";
pub const GAME_OPTIONS: &[u8] = b"gameOptions";
pub const RENDER: &[u8] = b"render";
pub const RENDER_CUSTOM: &[u8] = b"renderCustom";

/// A stored value of one key.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Integer setting: get-integer (unsigned 32-bit), written as the signed decimal text.
    Int(u32),
    /// Option: any non-zero integer reads as on; written `0`/`1`.
    Bool(bool),
    /// 4-byte struct holding an IEEE single.
    Float(f32),
    /// String read into a buffer of `buf` bytes (at most `buf − 1` characters).
    Str { text: Vec<u8>, buf: usize },
}

impl Value {
    /// The text a put writes (cfg §3.2, §5.3).
    pub fn stored_text(&self) -> Vec<u8> {
        match self {
            Value::Int(v) => (*v as i32).to_string().into_bytes(),
            Value::Bool(b) => {
                if *b {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                }
            }
            Value::Float(f) => struct_text(&f.to_le_bytes()),
            Value::Str { text, .. } => text.clone(),
        }
    }

    /// The value read from `doc` with `self` as the default (the value passed to the read call).
    pub fn read(&self, doc: &Document, section: &[u8], key: &[u8]) -> Value {
        match self {
            Value::Int(d) => Value::Int(doc.get_int(section, key, *d as i32)),
            Value::Bool(d) => Value::Bool(doc.get_int(section, key, i32::from(*d)) != 0),
            Value::Float(d) => {
                let mut b = [0u8; 4];
                if doc.get_struct(section, key, &mut b) {
                    Value::Float(f32::from_le_bytes(b))
                } else {
                    Value::Float(*d)
                }
            }
            Value::Str { text, buf } => {
                let mut out = vec![0u8; *buf];
                let n = doc.get_string(section, key, Some(text), &mut out);
                out.truncate(n);
                Value::Str {
                    text: out,
                    buf: *buf,
                }
            }
        }
    }

    fn int(&self) -> u32 {
        match self {
            Value::Int(v) => *v,
            Value::Bool(b) => u32::from(*b),
            Value::Float(f) => *f as u32,
            Value::Str { .. } => 0,
        }
    }

    fn float(&self) -> f32 {
        match self {
            Value::Float(f) => *f,
            other => other.int() as f32,
        }
    }

    fn bool(&self) -> bool {
        self.int() != 0
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Value::Str { text, .. } => text.clone(),
            other => other.stored_text(),
        }
    }
}

/// `[mixer]` (config §1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct MixerSettings {
    pub effects_volume: f32,
    pub music_volume: f32,
    pub speaker_type: u32,
    /// Read into a 512-byte buffer.
    pub sound_provider: Vec<u8>,
    /// Read into a 1024-byte buffer: the disabled providers' names concatenated without separator.
    pub disabled_providers: Vec<u8>,
}

impl Default for MixerSettings {
    fn default() -> Self {
        MixerSettings {
            effects_volume: 0.75,
            music_volume: 0.75,
            speaker_type: 0,
            sound_provider: b"Miles Fast 2D Positional Audio".to_vec(),
            disabled_providers: Vec::new(),
        }
    }
}

/// The keys of `[mixer]` in file order.
pub const MIXER_KEYS: [&str; 5] = [
    "effectsVolume",
    "musicVolume",
    "speakerType",
    "soundProvider",
    "disabledProviders",
];

impl MixerSettings {
    pub fn get(&self, key: &str) -> Option<Value> {
        Some(match key {
            "effectsVolume" => Value::Float(self.effects_volume),
            "musicVolume" => Value::Float(self.music_volume),
            "speakerType" => Value::Int(self.speaker_type),
            "soundProvider" => Value::Str {
                text: self.sound_provider.clone(),
                buf: 512,
            },
            "disabledProviders" => Value::Str {
                text: self.disabled_providers.clone(),
                buf: 1024,
            },
            _ => return None,
        })
    }

    pub fn set(&mut self, key: &str, v: &Value) {
        match key {
            "effectsVolume" => self.effects_volume = v.float(),
            "musicVolume" => self.music_volume = v.float(),
            "speakerType" => self.speaker_type = v.int(),
            "soundProvider" => self.sound_provider = v.bytes(),
            "disabledProviders" => self.disabled_providers = v.bytes(),
            _ => {}
        }
    }
}

/// `[gameOptions]` (config §1.2): the 12 options, in file order.
pub const GAME_OPTION_KEYS: [&str; 12] = [
    "ForceSubtitles",
    "NoBlood",
    "RepeatAttack",
    "AutoSlew",
    "MousePitch",
    "BackpackAutoLoad",
    "UseQuickDisc",
    "UseQuickItems",
    "CastHealing",
    "CastBuff",
    "CastDamage",
    "CastSpecial",
];

/// `[gameOptions]`: option states indexed like [`GAME_OPTION_KEYS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameOptions {
    pub states: [bool; 12],
    /// Engine extension. None preserves an untouched classic profile.
    pub improved_movement: Option<bool>,
    /// Engine extension, stored in `[keyBindings]`.
    pub bindings: Bindings,
}

impl Default for GameOptions {
    /// The fixed start-up states.
    fn default() -> Self {
        GameOptions {
            improved_movement: None,
            bindings: Bindings::default(),
            states: [
                false, false, true, false, true, true, false, false, true, true, true, true,
            ],
        }
    }
}

const IMPROVED_MOVEMENT: &str = "ImprovedMovement";

impl GameOptions {
    fn index(key: &str) -> Option<usize> {
        GAME_OPTION_KEYS.iter().position(|k| *k == key)
    }

    pub fn get(&self, key: &str) -> Option<bool> {
        Self::index(key).map(|i| self.states[i])
    }

    pub fn set(&mut self, key: &str, on: bool) {
        if let Some(i) = Self::index(key) {
            self.states[i] = on;
        }
    }

    pub fn no_blood(&self) -> bool {
        self.states[1]
    }
}

/// The render values shared by `[render]` and `[renderCustom]` (config §1.3).
#[derive(Clone, Debug, PartialEq)]
pub struct RenderValues {
    pub option_flags: u32,
    pub detail_flags: u32,
    pub model_lod_index: u32,
    pub model_lod_scale: f32,
    pub model_lod_min_dist: f32,
    pub model_lod_min: f32,
    pub model_lod_max: f32,
    pub max_mip_size: u32,
    pub max_mips: u32,
    pub skip_mips: u32,
    pub shadow_detail_index: u32,
    pub shadow_mode: u32,
    pub shadow_detail: f32,
    pub shadow_height: f32,
    pub shadow_max_dist: f32,
    pub shadow_full_dist: f32,
    pub max_thing_shadows: u32,
    /// Low 8 bits kept.
    pub max_thing_lights: u32,
    pub max_decals: u32,
    pub particle_lod: f32,
    pub ui_head_lod: f32,
}

impl Default for RenderValues {
    /// The `[render]` defaults; the custom preset differs only in `modelLODMin` ([`RenderValues::custom_default`]).
    fn default() -> Self {
        RenderValues {
            option_flags: 0,
            detail_flags: 0,
            model_lod_index: 6,
            model_lod_scale: 0.01,
            model_lod_min_dist: 200.0,
            model_lod_min: 0.0,
            model_lod_max: 1.0,
            max_mip_size: 256,
            max_mips: 4,
            skip_mips: 0,
            shadow_detail_index: 5,
            shadow_mode: 3,
            shadow_detail: 0.15,
            shadow_height: 3.0,
            shadow_max_dist: 3000.0,
            shadow_full_dist: 1600.0,
            max_thing_shadows: 1,
            max_thing_lights: 4,
            max_decals: 500,
            particle_lod: 1.0,
            ui_head_lod: 1.0,
        }
    }
}

/// The keys of `[renderCustom]` in file order (the shared render values).
pub const RENDER_VALUE_KEYS: [&str; 21] = [
    "optionFlags",
    "detailFlags",
    "modelLODIndex",
    "modelLODScale",
    "modelLODMinDist",
    "modelLODMin",
    "modelLODMax",
    "maxMipSize",
    "maxMips",
    "skipMips",
    "shadowDetailIndex",
    "shadowMode",
    "shadowDetail",
    "shadowHeight",
    "shadowMaxDist",
    "shadowFullDist",
    "maxThingShadows",
    "maxThingLights",
    "maxDecals",
    "particleLOD",
    "uiHeadLOD",
];

/// The keys of `[render]` in file order.
pub const RENDER_KEYS: [&str; 28] = [
    "curDetailLevel",
    "optionFlags",
    "useDevice",
    "detailFlags",
    "modelLODIndex",
    "modelLODScale",
    "modelLODMinDist",
    "modelLODMin",
    "modelLODMax",
    "maxMipSize",
    "maxMips",
    "skipMips",
    "shadowDetailIndex",
    "shadowMode",
    "shadowDetail",
    "shadowHeight",
    "shadowMaxDist",
    "shadowFullDist",
    "maxThingShadows",
    "maxThingLights",
    "maxDecals",
    "particleLOD",
    "uiHeadLOD",
    "gamma",
    "screenWidth",
    "screenHeight",
    "screenDepth",
    "driver",
];

impl RenderValues {
    /// The defaults of the custom preset (`modelLODMin` 0.2).
    pub fn custom_default() -> Self {
        RenderValues {
            model_lod_min: 0.2,
            ..RenderValues::default()
        }
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        use Value::{Float as F, Int as I};
        Some(match key {
            "optionFlags" => I(self.option_flags),
            "detailFlags" => I(self.detail_flags),
            "modelLODIndex" => I(self.model_lod_index),
            "modelLODScale" => F(self.model_lod_scale),
            "modelLODMinDist" => F(self.model_lod_min_dist),
            "modelLODMin" => F(self.model_lod_min),
            "modelLODMax" => F(self.model_lod_max),
            "maxMipSize" => I(self.max_mip_size),
            "maxMips" => I(self.max_mips),
            "skipMips" => I(self.skip_mips),
            "shadowDetailIndex" => I(self.shadow_detail_index),
            "shadowMode" => I(self.shadow_mode),
            "shadowDetail" => F(self.shadow_detail),
            "shadowHeight" => F(self.shadow_height),
            "shadowMaxDist" => F(self.shadow_max_dist),
            "shadowFullDist" => F(self.shadow_full_dist),
            "maxThingShadows" => I(self.max_thing_shadows),
            "maxThingLights" => I(self.max_thing_lights),
            "maxDecals" => I(self.max_decals),
            "particleLOD" => F(self.particle_lod),
            "uiHeadLOD" => F(self.ui_head_lod),
            _ => return None,
        })
    }

    /// Sets a value; narrowed settings keep their low bits.
    pub fn set(&mut self, key: &str, v: &Value) {
        let (i, f) = (v.int(), v.float());
        match key {
            "optionFlags" => self.option_flags = i,
            "detailFlags" => self.detail_flags = i,
            "modelLODIndex" => self.model_lod_index = i,
            "modelLODScale" => self.model_lod_scale = f,
            "modelLODMinDist" => self.model_lod_min_dist = f,
            "modelLODMin" => self.model_lod_min = f,
            "modelLODMax" => self.model_lod_max = f,
            "maxMipSize" => self.max_mip_size = i,
            "maxMips" => self.max_mips = i,
            "skipMips" => self.skip_mips = i,
            "shadowDetailIndex" => self.shadow_detail_index = i,
            "shadowMode" => self.shadow_mode = i,
            "shadowDetail" => self.shadow_detail = f,
            "shadowHeight" => self.shadow_height = f,
            "shadowMaxDist" => self.shadow_max_dist = f,
            "shadowFullDist" => self.shadow_full_dist = f,
            "maxThingShadows" => self.max_thing_shadows = i,
            "maxThingLights" => self.max_thing_lights = i & 0xFF,
            "maxDecals" => self.max_decals = i,
            "particleLOD" => self.particle_lod = f,
            "uiHeadLOD" => self.ui_head_lod = f,
            _ => {}
        }
    }
}

/// The `[render]` key of the anti-aliasing step (engine extension, `anti alias` rev 1 §3; not one of
/// [`RENDER_KEYS`], the original's keys).
pub const ANTI_ALIAS_KEY: &str = "antiAlias";
/// The highest anti-aliasing step (8x).
pub const ANTI_ALIAS_MAX: u32 = 3;

/// A stored `antiAlias` value as a step: 0..3 as it is, anything else (a negative value reads as a large unsigned
/// one) 0.
pub fn anti_alias_step(stored: u32) -> u32 {
    if stored <= ANTI_ALIAS_MAX { stored } else { 0 }
}

/// The `[render]` key of the DLSS step (engine extension, `dlss` rev 2 §4; not one of [`RENDER_KEYS`]).
pub const DLSS_KEY: &str = "dlss";
/// The highest DLSS step (Performance; 0 Off, 1 DLAA, 2 Quality, 3 Balanced, 4 Performance).
pub const DLSS_MAX: u32 = 4;

/// A stored `dlss` value as a step: 0..4 as it is, anything else 0.
pub fn dlss_step(stored: u32) -> u32 {
    if stored <= DLSS_MAX { stored } else { 0 }
}

/// The `[render]` key of the ray-tracing step (engine extension, `raytracing` rev 1 §5; not one of
/// [`RENDER_KEYS`]).
pub const RAY_TRACING_KEY: &str = "rayTracing";
/// The highest ray-tracing step (Ultra; 0 Off, 1 Shadows, 2 Lights, 3 High, 4 Ultra).
pub const RAY_TRACING_MAX: u32 = 4;

/// A stored `rayTracing` value as a step: 0..4 as it is, anything else 0.
pub fn ray_tracing_step(stored: u32) -> u32 {
    if stored <= RAY_TRACING_MAX { stored } else { 0 }
}

/// The smallest output (width, height) at which the DLSS control offers the upscaling steps Quality, Balanced and
/// Performance; below it only Off and DLAA.
pub const DLSS_UPSCALING_MIN: (u32, u32) = (2560, 1440);

/// Whether an output of `size` offers the upscaling steps: at least 2560 wide and at
/// least 1440 high.
pub fn dlss_upscaling(size: (u32, u32)) -> bool {
    size.0 >= DLSS_UPSCALING_MIN.0 && size.1 >= DLSS_UPSCALING_MIN.1
}

/// The step a `dlss` value is treated as at an output of `size`: an upscaling step
/// (2..4) below [`DLSS_UPSCALING_MIN`] is treated as 1 (DLAA); the value itself is kept as it is. A value outside 0..4
/// is 0.
pub fn dlss_step_at(stored: u32, size: (u32, u32)) -> u32 {
    match dlss_step(stored) {
        s if s >= 2 && !dlss_upscaling(size) => 1,
        s => s,
    }
}

/// Independent image settings. Zeroes reproduce the legacy behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageQuality {
    pub native: bool,
    pub classic_aspect: bool,
    /// 0 = off, 1 = twice the pixels, 2 = four times the pixels.
    pub supersampling: u32,
    /// Baked lighting at original precision (0), debanded (1), or also enlarged (2 = 2x, 3 = 4x).
    pub lightmaps: u32,
    /// 0 follows MSAA selection, then off, 2x, 4x, 8x and 16x.
    pub filtering: u32,
    /// Adaptive sharpening in ten percent steps.
    pub sharpening: u32,
    pub disable_hd: bool,
    pub all_dlss_modes: bool,
}

pub const VISUALS_MAX: u32 = 3;
const VISUALS_KEY: &str = "visuals";

impl ImageQuality {
    fn entries(self) -> [(&'static str, u32); 7] {
        [
            ("nativeOutput", self.native.into()),
            ("classicAspect", self.classic_aspect.into()),
            ("superSampling", self.supersampling),
            ("anisotropicFilter", self.filtering),
            ("sharpening", self.sharpening),
            ("disableHD", self.disable_hd.into()),
            ("allDlssModes", self.all_dlss_modes.into()),
        ]
    }
    fn read(doc: &Document) -> Self {
        let read = |key: &str, max| {
            let v = doc.get_int(RENDER, key.as_bytes(), 0);
            if v <= max { v } else { 0 }
        };
        Self {
            native: read("nativeOutput", 1) != 0,
            classic_aspect: read("classicAspect", 1) != 0,
            lightmaps: read(VISUALS_KEY, VISUALS_MAX),
            supersampling: read("superSampling", 2),
            filtering: read("anisotropicFilter", 5),
            sharpening: read("sharpening", 10),
            disable_hd: read("disableHD", 1) != 0,
            all_dlss_modes: read("allDlssModes", 1) != 0,
        }
    }

    pub fn anisotropy(self, aa_enabled: bool) -> u16 {
        match self.filtering {
            0 if aa_enabled => 16,
            2..=5 => 1 << (self.filtering - 1),
            _ => 1,
        }
    }
}

/// `[render]` (config §1.3).
#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub cur_detail_level: u32,
    /// 3D device index, low 8 bits kept. Default 1; the renderer replaces an index that names no device by 0
    /// ([`GameConfig::resolve_device`]).
    pub use_device: u32,
    pub values: RenderValues,
    pub gamma: f32,
    /// Low 16 bits kept.
    pub screen_width: u32,
    /// Low 16 bits kept.
    pub screen_height: u32,
    /// Low 8 bits kept.
    pub screen_depth: u32,
    /// Renderer driver name (32-byte buffer: at most 31 bytes).
    pub driver: Vec<u8>,
    /// `antiAlias` (engine extension, `anti alias` rev 1 §3; the original has no such key and ignores it): the
    /// anti-aliasing step of the advanced display page, 0 off, 1 2x, 2 4x, 3 8x. A missing key or a value outside
    /// 0..3 reads as 0.
    pub anti_alias: u32,
    /// Whether the file held `antiAlias` when it was read (or it was written since): the key is written then, or
    /// when it is not 0, so that a run that never sets it writes the original's file unchanged.
    pub anti_alias_stored: bool,
    /// `dlss` (engine extension, `dlss` rev 2 §4): the DLSS step of the advanced display page, 0 Off, 1 DLAA,
    /// 2 Quality, 3 Balanced, 4 Performance. A missing key or a value outside 0..4 reads as 0. Kept as stored where
    /// DLSS is unavailable (the engine then draws as with 0).
    pub dlss: u32,
    /// Whether the file held `dlss` when it was read (or it was written since): written under the rule of
    /// [`RenderSettings::anti_alias_stored`].
    pub dlss_stored: bool,
    /// `rayTracing` (engine extension, `raytracing` rev 1 §5): the ray-tracing step of the advanced
    /// display page, 0 Off, 1 Shadows, 2 Lights, 3 High, 4 Ultra. A missing key or a value outside 0..4 reads as 0.
    /// Kept as stored where ray tracing is unavailable (the engine then draws as with 0).
    pub ray_tracing: u32,
    /// Whether the file held `rayTracing` when it was read (or it was written since): written under the rule of
    /// [`RenderSettings::anti_alias_stored`].
    pub ray_tracing_stored: bool,
    pub quality: ImageQuality,
    pub quality_stored: bool,
    pub visuals_stored: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            cur_detail_level: 2,
            use_device: 1,
            values: RenderValues::default(),
            gamma: 1.4,
            screen_width: 640,
            screen_height: 480,
            screen_depth: 16,
            driver: b"rldirect.dll".to_vec(),
            anti_alias: 0,
            anti_alias_stored: false,
            dlss: 0,
            dlss_stored: false,
            ray_tracing: 0,
            ray_tracing_stored: false,
            quality: ImageQuality::default(),
            quality_stored: false,
            visuals_stored: false,
        }
    }
}

impl RenderSettings {
    pub fn get(&self, key: &str) -> Option<Value> {
        Some(match key {
            "curDetailLevel" => Value::Int(self.cur_detail_level),
            "useDevice" => Value::Int(self.use_device),
            "gamma" => Value::Float(self.gamma),
            "screenWidth" => Value::Int(self.screen_width),
            "screenHeight" => Value::Int(self.screen_height),
            "screenDepth" => Value::Int(self.screen_depth),
            "driver" => Value::Str {
                text: self.driver.clone(),
                buf: 32,
            },
            ANTI_ALIAS_KEY => Value::Int(self.anti_alias),
            DLSS_KEY => Value::Int(self.dlss),
            RAY_TRACING_KEY => Value::Int(self.ray_tracing),
            k => return self.values.get(k),
        })
    }

    /// Sets a value; narrowed settings keep their low bits.
    pub fn set(&mut self, key: &str, v: &Value) {
        match key {
            "curDetailLevel" => self.cur_detail_level = v.int(),
            "useDevice" => self.use_device = v.int() & 0xFF,
            "gamma" => self.gamma = v.float(),
            "screenWidth" => self.screen_width = v.int() & 0xFFFF,
            "screenHeight" => self.screen_height = v.int() & 0xFFFF,
            "screenDepth" => self.screen_depth = v.int() & 0xFF,
            "driver" => self.driver = v.bytes(),
            ANTI_ALIAS_KEY => self.anti_alias = anti_alias_step(v.int()),
            DLSS_KEY => self.dlss = dlss_step(v.int()),
            RAY_TRACING_KEY => self.ray_tracing = ray_tracing_step(v.int()),
            k => self.values.set(k, v),
        }
    }
}

/// Run-only state set by the command line (cmdline §3: effects marked "run only").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// `-window` / `-full` (default fullscreen).
    pub windowed: bool,
    /// Render option bits set for this run only (`-32` sets 2).
    pub option_flags: u32,
    /// `-devmode`.
    pub debug_keys: bool,
    /// `-nosound`.
    pub audio_off: bool,
    /// `-nocutscenes`.
    pub videos_off: bool,
    /// The template of a party member created without a template name (`player`, or `christofmod` with `-md`).
    pub default_player_template: Vec<u8>,
    /// `-user DIR` (cut to 127 bytes).
    pub user_dir: Option<Vec<u8>>,
    /// `-level NAME`, `-scene NAME`, `-chron NAME` (cut to 31 bytes).
    pub level: Option<Vec<u8>>,
    pub scene: Option<Vec<u8>>,
    pub chron: Option<Vec<u8>>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            windowed: false,
            option_flags: 0,
            debug_keys: false,
            audio_off: false,
            videos_off: false,
            default_player_template: b"player".to_vec(),
            user_dir: None,
            level: None,
            scene: None,
            chron: None,
        }
    }
}

/// The registry values the game uses (config §4), after the start-up step of cfg §7.2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryValues {
    /// `InstallType` (default 2).
    pub install_type: u32,
    /// `CDDrive` (empty when absent).
    pub cd_drive: Vec<u8>,
    /// `NoBlood` (default 0).
    pub no_blood: u32,
}

impl Default for RegistryValues {
    fn default() -> Self {
        RegistryValues {
            install_type: 2,
            cd_drive: Vec::new(),
            no_blood: 0,
        }
    }
}

impl RegistryValues {
    /// The CD root's path when it is a data root (`InstallType` not 2, fs §10.2): `<CDDrive>\Setup`. With an empty
    /// `CDDrive` the original asks the drives A: to Z: for the first CD-ROM drive; the engine has no CD-ROM
    /// drives to ask, so no CD root is configured then.
    pub fn cd_root(&self) -> Option<Vec<u8>> {
        (self.install_type != 2 && !self.cd_drive.is_empty())
            .then(|| cd_root_path(Some(&self.cd_drive)))
    }
}

/// The registry step of cfg §7.2 on the emulated registry: create the game key, wipe it when its `Version` differs
/// from `0.1`, set `Version` to `0.1` (3 bytes), read `InstallType`, `CDDrive` and `NoBlood`.
pub fn registry_startup(fs: &GameFs, store: &mut RegistryStore) -> RegistryValues {
    let root = RegRoot::LocalMachine;
    let mut out = RegistryValues::default();
    if store.create_key(fs, root, GAME_KEY).is_err() {
        return out;
    }
    let mut buf = [0u8; 128];
    if let Ok(info) = store.query_value(root, GAME_KEY, b"Version", Some(&mut buf)) {
        let data = &buf[..info.size];
        let text = &data[..data.iter().position(|&b| b == 0).unwrap_or(data.len())];
        if text != b"0.1" && store.delete_key(fs, root, GAME_KEY).is_ok() {
            let _ = store.create_key(fs, root, GAME_KEY);
        }
    }
    let _ = store.set_value(fs, root, GAME_KEY, b"Version", TYPE_SZ, b"0.1");
    let mut dword = [0u8; 4];
    if store
        .query_value(root, GAME_KEY, b"InstallType", Some(&mut dword))
        .is_ok()
    {
        out.install_type = u32::from_le_bytes(dword);
    }
    let mut drive = [0u8; 128];
    if let Ok(info) = store.query_value(root, GAME_KEY, b"CDDrive", Some(&mut drive)) {
        let data = &drive[..info.size];
        out.cd_drive = data[..data.iter().position(|&b| b == 0).unwrap_or(data.len())].to_vec();
    }
    let mut dword = [0u8; 4];
    if store
        .query_value(root, GAME_KEY, b"NoBlood", Some(&mut dword))
        .is_ok()
    {
        out.no_blood = u32::from_le_bytes(dword);
    }
    out
}

/// The game's configuration: masquerade.ini sections, command-line effects and registry values.
#[derive(Clone, Debug, PartialEq)]
pub struct GameConfig {
    pub mixer: MixerSettings,
    pub options: GameOptions,
    pub render: RenderSettings,
    pub custom: RenderValues,
    pub session: Session,
    pub registry: RegistryValues,
    /// Whether `[render]`/`[renderCustom]` were read (they are written only then, §3 and §7.2).
    render_read: bool,
    /// Whether `[mixer]` was read.
    mixer_read: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        GameConfig {
            mixer: MixerSettings::default(),
            options: GameOptions::default(),
            render: RenderSettings::default(),
            custom: RenderValues::custom_default(),
            session: Session::default(),
            registry: RegistryValues::default(),
            render_read: false,
            mixer_read: false,
        }
    }
}

impl GameConfig {
    /// The whole start-up sequence of §2 over masquerade.ini, the command line and the registry. `[mixer]` is read
    /// here as well unless audio is off (`-nosound`); an engine that starts its audio system later can call
    /// [`GameConfig::read_mixer`] itself instead.
    pub fn startup(
        fs: &GameFs,
        profile: &Profile,
        registry: &mut RegistryStore,
        command_line: &CommandLine,
    ) -> GameConfig {
        let mut cfg = GameConfig::default();
        cfg.read_render(&profile.load(fs));
        cfg.apply_command_line(command_line);
        cfg.read_game_options(&profile.load(fs));
        let reg = registry_startup(fs, registry);
        cfg.apply_registry(reg);
        if !cfg.session.audio_off {
            cfg.read_mixer(&profile.load(fs));
        }
        cfg
    }

    /// Step 1: `[render]` and `[renderCustom]`.
    pub fn read_render(&mut self, doc: &Document) {
        for key in RENDER_KEYS {
            if let Some(d) = self.render.get(key) {
                let v = d.read(doc, RENDER, key.as_bytes());
                self.render.set(key, &v);
            }
        }
        for key in RENDER_VALUE_KEYS {
            if let Some(d) = self.custom.get(key) {
                let v = d.read(doc, RENDER_CUSTOM, key.as_bytes());
                self.custom.set(key, &v);
            }
        }
        // The engine's own key, after the original's (a file without it reads as off).
        let stored = doc.get_int(RENDER, ANTI_ALIAS_KEY.as_bytes(), -1);
        self.render.anti_alias_stored = stored != u32::MAX;
        self.render.set(
            ANTI_ALIAS_KEY,
            &Value::Int(if self.render.anti_alias_stored {
                stored
            } else {
                0
            }),
        );
        let stored = doc.get_int(RENDER, DLSS_KEY.as_bytes(), -1);
        self.render.dlss_stored = stored != u32::MAX;
        self.render.set(
            DLSS_KEY,
            &Value::Int(if self.render.dlss_stored { stored } else { 0 }),
        );
        let stored = doc.get_int(RENDER, RAY_TRACING_KEY.as_bytes(), -1);
        self.render.ray_tracing_stored = stored != u32::MAX;
        self.render.set(
            RAY_TRACING_KEY,
            &Value::Int(if self.render.ray_tracing_stored {
                stored
            } else {
                0
            }),
        );
        self.render.quality = ImageQuality::read(doc);
        self.render.visuals_stored = doc.get_int(RENDER, VISUALS_KEY.as_bytes(), -1) != u32::MAX;
        self.render.quality_stored = self
            .render
            .quality
            .entries()
            .iter()
            .any(|(key, _)| doc.get_int(RENDER, key.as_bytes(), -1) != u32::MAX);
        self.render_read = true;
    }

    /// Step 2: the command line.
    pub fn apply_command_line(&mut self, cl: &CommandLine) {
        for opt in &cl.options {
            opt.apply(self);
        }
    }

    /// Step 3: `[gameOptions]` (defaults: the start-up states) and `[keyBindings]`.
    pub fn read_game_options(&mut self, doc: &Document) {
        self.options.bindings = Bindings::read(doc);
        self.options.improved_movement =
            match doc.get_int(GAME_OPTIONS, IMPROVED_MOVEMENT.as_bytes(), -1) {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            };
        for key in GAME_OPTION_KEYS {
            let d = Value::Bool(self.options.get(key).unwrap_or(false));
            self.options
                .set(key, d.read(doc, GAME_OPTIONS, key.as_bytes()).bool());
        }
    }

    /// Step 4: the registry values; a non-zero `NoBlood` forces the no-blood option on.
    pub fn apply_registry(&mut self, reg: RegistryValues) {
        if reg.no_blood != 0 {
            self.options.set("NoBlood", true);
        }
        self.registry = reg;
    }

    /// Step 5: `[mixer]`, when the audio system starts (not with `-nosound`).
    pub fn read_mixer(&mut self, doc: &Document) {
        for key in MIXER_KEYS {
            if let Some(d) = self.mixer.get(key) {
                let v = d.read(doc, MIXER, key.as_bytes());
                self.mixer.set(key, &v);
            }
        }
        self.mixer_read = true;
    }

    /// The render option flags in effect for this run: the stored value plus the run-only bits (`-32`).
    pub fn effective_option_flags(&self) -> u32 {
        self.render.values.option_flags | self.session.option_flags
    }

    /// The renderer's device check: an index that names no device of the renderer's list becomes 0.
    pub fn resolve_device(&mut self, device_count: usize) {
        if self.render.use_device as usize >= device_count {
            self.render.use_device = 0;
        }
    }

    /// The `[mixer]` entries a write stores, in file order.
    pub fn mixer_entries(&self) -> Vec<(&'static str, Value)> {
        MIXER_KEYS
            .iter()
            .filter_map(|k| Some((*k, self.mixer.get(k)?)))
            .collect()
    }

    /// The `[gameOptions]` entries a write stores, in file order.
    pub fn game_option_entries(&self) -> Vec<(&'static str, Value)> {
        GAME_OPTION_KEYS
            .iter()
            .map(|k| (*k, Value::Bool(self.options.get(k).unwrap_or(false))))
            .chain(
                self.options
                    .improved_movement
                    .map(|on| (IMPROVED_MOVEMENT, Value::Bool(on))),
            )
            .collect()
    }

    /// The `[render]` entries a write stores, in file order: the current settings with the command-line overrides,
    /// without the run-only `-32` bit, `screenDepth` 16 after a windowed run; then the engine's `antiAlias` when it
    /// is not 0 or the file already holds it or the page set it (`anti alias` §3: a run that never sets it
    /// writes the original's keys only), its `dlss` under the same rule, and its `rayTracing`.
    pub fn render_entries(&self) -> Vec<(&'static str, Value)> {
        let mut out: Vec<(&'static str, Value)> = RENDER_KEYS
            .iter()
            .filter_map(|k| {
                let v = if *k == "screenDepth" && self.session.windowed {
                    Value::Int(16)
                } else {
                    self.render.get(k)?
                };
                Some((*k, v))
            })
            .collect();
        if self.render.anti_alias != 0 || self.render.anti_alias_stored {
            out.push((ANTI_ALIAS_KEY, Value::Int(self.render.anti_alias)));
        }
        // `dlss` §4: `dlss` after them, under the same rule.
        if self.render.dlss != 0 || self.render.dlss_stored {
            out.push((DLSS_KEY, Value::Int(self.render.dlss)));
        }
        // `raytracing` §5: `rayTracing` after `dlss`, under the same rule.
        if self.render.ray_tracing != 0 || self.render.ray_tracing_stored {
            out.push((RAY_TRACING_KEY, Value::Int(self.render.ray_tracing)));
        }
        // Preserve the separate key of earlier enhanced-visuals builds. Merely
        // opening an old image-quality profile must not add an Off entry.
        if self.render.visuals_stored || self.render.quality.lightmaps != 0 {
            out.push((VISUALS_KEY, Value::Int(self.render.quality.lightmaps)));
        }
        let entries = self.render.quality.entries();
        if self.render.quality_stored || entries.iter().any(|&(_, v)| v != 0) {
            out.extend(entries.map(|(key, v)| (key, Value::Int(v))));
        }
        out
    }

    /// The `[renderCustom]` entries a write stores, in file order.
    pub fn render_custom_entries(&self) -> Vec<(&'static str, Value)> {
        RENDER_VALUE_KEYS
            .iter()
            .filter_map(|k| Some((*k, self.custom.get(k)?)))
            .collect()
    }

    /// Writes `[mixer]` (§3: when the audio system shuts down with a sound provider open; never with `-nosound`).
    pub fn write_mixer(&self, fs: &GameFs, profile: &Profile) -> Result<(), FsError> {
        if self.session.audio_off {
            return Ok(());
        }
        put_all(fs, profile, MIXER, &self.mixer_entries())
    }

    /// Writes `[gameOptions]` and the changed entries of `[keyBindings]`.
    pub fn write_game_options(&self, fs: &GameFs, profile: &Profile) -> Result<(), FsError> {
        put_all(fs, profile, GAME_OPTIONS, &self.game_option_entries())?;
        for (key, v) in self.options.bindings.entries(&profile.load(fs)) {
            profile.write_string(fs, bindings::KEY_BINDINGS, key.as_bytes(), v.as_bytes())?;
        }
        Ok(())
    }

    /// Writes `[render]` then `[renderCustom]`,
    /// only after they were read.
    pub fn write_render(&self, fs: &GameFs, profile: &Profile) -> Result<(), FsError> {
        if !self.render_read {
            return Ok(());
        }
        put_all(fs, profile, RENDER, &self.render_entries())?;
        put_all(fs, profile, RENDER_CUSTOM, &self.render_custom_entries())
    }

    /// The writes of a normal quit in order: `[mixer]` (only when `provider_open`), `[gameOptions]`, then the
    /// render sections.
    pub fn write_at_quit(
        &self,
        fs: &GameFs,
        profile: &Profile,
        provider_open: bool,
    ) -> Result<(), FsError> {
        if provider_open {
            self.write_mixer(fs, profile)?;
        }
        self.write_game_options(fs, profile)?;
        self.write_render(fs, profile)
    }
}

/// One put per entry (cfg §5.1: an unchanged value leaves the file untouched).
fn put_all(
    fs: &GameFs,
    profile: &Profile,
    section: &[u8],
    entries: &[(&'static str, Value)],
) -> Result<(), FsError> {
    for (k, v) in entries {
        profile.write_string(fs, section, k.as_bytes(), &v.stored_text())?;
    }
    Ok(())
}

/// Applies puts to a parsed document instead of a file (the same rules, for tests and tools).
pub fn put_all_doc(doc: &mut Document, section: &[u8], entries: &[(&'static str, Value)]) {
    for (k, v) in entries {
        doc.put_string(section, k.as_bytes(), &v.stored_text());
    }
}

#[test]
fn improved_movement_profile() {
    let mut cfg = GameConfig::default();
    let mut doc = Document::default();
    cfg.read_game_options(&doc);
    assert_eq!(cfg.options.improved_movement, None);
    assert_eq!(cfg.game_option_entries().len(), GAME_OPTION_KEYS.len());
    for enabled in [true, false] {
        cfg.options.improved_movement = Some(enabled);
        put_all_doc(&mut doc, GAME_OPTIONS, &cfg.game_option_entries());
        let mut loaded = GameConfig::default();
        loaded.read_game_options(&doc);
        assert_eq!(loaded.options, cfg.options);
    }
}

#[test]
fn key_bindings_survive_a_restart() {
    use vtm_platform::input::{Dik, Trigger};
    let dir = std::env::temp_dir().join(format!("vtm-key-bindings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fs = GameFs::new(&dir).unwrap();
    let profile = Profile::masquerade(&fs);
    let mut cfg = GameConfig::default();
    cfg.write_game_options(&fs, &profile).unwrap();
    let read = || std::fs::read_to_string(dir.join("masquerade.ini")).unwrap();
    assert!(!read().contains("keyBindings"));
    let t = Trigger::Key(Dik::T);
    cfg.options.bindings.bind(Action::Inventory, 0, t).unwrap();
    cfg.write_game_options(&fs, &profile).unwrap();
    assert!(read().contains("Inventory=T,NONE"));
    let mut loaded = GameConfig::default();
    loaded.read_game_options(&profile.load(&fs));
    assert_eq!(loaded.options, cfg.options);
    std::fs::remove_dir_all(&dir).unwrap();
}
