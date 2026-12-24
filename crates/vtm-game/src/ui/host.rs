//! What the UI needs from outside: layouts and fonts ([`UiAssets`]) and the game's state behind the screens
//! ([`UiHost`]: settings, save slots, string texts, display and sound devices, console hooks).

use std::collections::HashMap;
use std::rc::Rc;

use vtm_formats::archive::{Resource, Resources};
use vtm_formats::config::{GameOptions, MixerSettings, RenderSettings, RenderValues};
use vtm_formats::nfd;
use vtm_formats::nui::{self, LookupResolver, Variant};
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::DataRoots;

/// Layouts and fonts.
pub trait UiAssets {
    /// The layout `file` as shipped (`mainMenu.nui`), requested as `ui\<file>`; `None` when it cannot
    /// be opened ("no pane", `menus` §2.1). `slices`: the art its soak slices read.
    fn layout(&mut self, file: &str, variant: Variant, slices: Variant) -> Option<nui::Layout>;
    /// A font by its request name (`defaultfont.nfd`, or a bare name such as `defaultFont15`).
    fn font(&mut self, name: &[u8]) -> Option<Rc<nfd::Font>>;
}

/// Layouts and fonts from the install.
pub struct InstallAssets {
    fs: GameFs,
    res: Resources,
    fonts: HashMap<Vec<u8>, Option<Rc<nfd::Font>>>,
}

impl InstallAssets {
    pub fn new(fs: GameFs) -> InstallAssets {
        let res = Resources::mount(&fs, DataRoots::configure(&fs, None, None));
        InstallAssets {
            fs,
            res,
            fonts: HashMap::new(),
        }
    }
}

fn read_all(s: &mut vtm_formats::archive::ResStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = s.read(&mut buf, 1, 8192);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    out
}

impl UiAssets for InstallAssets {
    fn layout(&mut self, file: &str, variant: Variant, slices: Variant) -> Option<nui::Layout> {
        let path = format!("ui\\{file}");
        let mut opened = self
            .res
            .open_resource(&self.fs, &Resource::UiLayout(path.as_bytes()))?;
        let mut resolver = LookupResolver::new(&self.fs, &self.res);
        Some(nui::read_with_slices(
            &mut opened.stream,
            variant,
            slices,
            &mut resolver,
        ))
    }

    fn font(&mut self, name: &[u8]) -> Option<Rc<nfd::Font>> {
        let key = name.to_ascii_lowercase();
        if let Some(f) = self.fonts.get(&key) {
            return f.clone();
        }
        let font = self
            .res
            .open_resource(&self.fs, &Resource::Font(name))
            .and_then(|mut o| nfd::parse(&read_all(&mut o.stream)).ok())
            .map(Rc::new);
        self.fonts.insert(key, font.clone());
        font
    }
}

/// The game state behind the screens of §10. Every method has the behaviour of a headless game with the default
/// configuration as its default, so a host overrides only what it has.
pub trait UiHost {
    /// A released control of the advancement screen (`adv<Stat>`, `advDisc<n>`, `ADVresetButton`, `ADVokButton`;
    /// `party` §5.3, §5.7, §5.8; element name in lower case): the party carries it out. True when the screen
    /// closed (OK on its last member).
    fn advancement_click(&mut self, _element: &str) -> bool {
        false
    }
    /// The hover text of an advancement "+" button: its lines and whether it is red; `None`
    /// leaves the element to the hint rule.
    fn advancement_hover(&mut self, _element: &str) -> Option<(Vec<Vec<u8>>, bool)> {
        None
    }
    /// The description popup of journal row `row` of the quest pane: its title and
    /// body texts for the row's text (`icon` false) or icon; `None` for an empty row or an icon without bit 4.
    /// Rev 26: the title comes with its colour (blue when complete, else white).
    fn quest_popup(
        &mut self,
        _row: usize,
        _icon: bool,
    ) -> Option<(super::rollover::Line, Vec<u8>)> {
        None
    }
    /// The item rollover of an element of the inventory and trade panes when the hover
    /// element changes: `Some(Some(lines))` shows the item's rollover lines (`hud` §13.5 rev 4: line 1 in the
    /// small pane, the others in the large one) in both description panes (a store list line or an item icon under
    /// the cursor), `Some(None)` keeps them as they are (an element of those screens without an item under the
    /// cursor), `None` leaves the element to the hint rule. `local` is the cursor point relative to the
    /// element's top-left corner (virtual screen, y down); `line` the list line under the cursor.
    fn item_rollover(
        &mut self,
        _pane: &str,
        _element: &str,
        _local: (f32, f32),
        _line: Option<usize>,
    ) -> Option<Option<Vec<super::rollover::Line>>> {
        None
    }
    /// The item icon under the cursor inside an element whose icons are elements of their own by the spec,
    /// as an identity for the hover compare of
    /// §13.4 point 2; `None` for no icon and for every other element. `local` as in [`UiHost::item_rollover`].
    fn hover_item(&mut self, _pane: &str, _element: &str, _local: (f32, f32)) -> Option<i64> {
        None
    }
    /// The rollover of the portrait hotspot `statusHotspot<k>`: the two lines
    /// of the small pane (the member's name; the health, blood and frenzy line of a kindred, or health, mana and
    /// faith of a human); `None` when slot k has no member (the element is left to the hint rule).
    fn portrait_rollover(&mut self, _slot: usize) -> Option<[Vec<u8>; 2]> {
        None
    }
    /// The string-table text of a key.
    fn text(&mut self, key: &str) -> Vec<u8> {
        key.as_bytes().to_vec()
    }
    /// The program version shown after `UI_VERSION`: the release
    /// version and the original's version, `<x.y.z> (Based on 1.1)`, in every mode.
    fn program_version(&self) -> Vec<u8> {
        vtm_platform::release::menu_version().into_bytes()
    }
    /// Whether the alternate ("MD") art of `nui` §5 is selected for the panes that have it.
    fn md_art(&self) -> bool {
        false
    }
    /// The titles of the save slots 0 (autosave) to 29; `None` = no save in that slot.
    fn save_titles(&mut self) -> Vec<Option<Vec<u8>>> {
        vec![None; 30]
    }
    /// The save-name proposal "<scene name> (hh:mm:ss)".
    fn save_name_proposal(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// The credits list (`credits.nls`, `strings` §5) as (LABEL, TEXT) records, read anew at each opening.
    fn credits(&mut self) -> Vec<(Vec<u8>, Vec<u8>)> {
        Vec::new()
    }
    /// `[gameOptions]`.
    fn game_options(&self) -> GameOptions {
        GameOptions::default()
    }
    fn set_game_options(&mut self, _options: GameOptions) {}
    /// What the player's keyboard prints on a key; `None` leaves the name to the UI.
    fn key_label(&self, _key: vtm_platform::input::Dik) -> Option<String> {
        None
    }
    /// Whether the registry forces `NoBlood` (the blood box is then hidden, §10.4.2).
    fn registry_forces_no_blood(&self) -> bool {
        false
    }
    /// Display devices (names) and the current one.
    fn display_devices(&mut self) -> (Vec<Vec<u8>>, usize) {
        (Vec::new(), 0)
    }
    /// The video modes of a device and the line of the current full-screen mode (`None` in a windowed run).
    fn video_modes(&mut self, _device: usize) -> (Vec<Vec<u8>>, Option<usize>) {
        (Vec::new(), None)
    }
    /// The current detail level 0..4 (very low, low, normal, high, custom).
    fn detail_level(&self) -> u32 {
        RenderSettings::default().cur_detail_level
    }
    /// The stored (single-precision) gamma.
    fn gamma(&self) -> f32 {
        RenderSettings::default().gamma
    }
    /// Sets the display gamma at once.
    fn set_gamma(&mut self, _gamma: f32) {}
    /// Whether the display can change its gamma (otherwise the gamma slider is hidden).
    fn can_set_gamma(&self) -> bool {
        true
    }
    /// Applies the display page's OK; returns whether the change needs a restart.
    fn apply_display(&mut self, _device: usize, _mode: Option<usize>, _detail: u32) -> bool {
        false
    }
    /// The custom detail settings (`[renderCustom]`, `config` §1.3; before that section is read they equal the
    /// Normal level), which the advanced page shows for the custom level.
    fn custom_detail(&self) -> RenderValues {
        RenderValues::custom_default()
    }
    /// Stores the advanced page's controls as the custom settings.
    fn store_custom_detail(&mut self, _values: RenderValues) {}
    /// The anti-aliasing step 0..3 (Off, 2x, 4x, 8x) of the engine's control on the advanced page (`antiAlias`; engine
    /// extension, `anti alias` rev 1).
    fn anti_alias(&self) -> u32 {
        0
    }
    /// Sets the anti-aliasing step; the renderer follows at once, as with a resolution change.
    fn set_anti_alias(&mut self, _step: u32) {}
    /// Keeps the anti-aliasing step: writes it with the other display settings (the advanced page's OK).
    fn store_anti_alias(&mut self) {}
    fn lightmaps_available(&self) -> bool {
        false
    }
    fn image_quality(&self) -> vtm_formats::config::ImageQuality {
        Default::default()
    }
    fn set_image_quality(&mut self, _settings: vtm_formats::config::ImageQuality) {}
    fn store_image_quality(&mut self) {}
    fn quality_output(&self, _settings: vtm_formats::config::ImageQuality) -> Option<(u32, u32)> {
        None
    }
    fn hd_available(&self) -> bool {
        false
    }
    /// Whether NVIDIA DLSS is available (engine extension, `dlss` §2): the advanced page's DLSS control is
    /// added only then.
    fn dlss_available(&self) -> bool {
        false
    }
    /// Whether the output size in force offers DLSS's upscaling steps (`dlss` rev 2 §3: at least
    /// 2560 x 1440): the advanced page's DLSS control then has five steps, else two (Off, DLAA).
    fn dlss_upscaling(&self) -> bool {
        false
    }
    /// The stored DLSS step 0..4 (Off, DLAA, Quality, Balanced, Performance; `dlss`, §4) the advanced page shows (as
    /// DLAA when the control has two steps and the step is an upscaling one).
    fn dlss(&self) -> u32 {
        0
    }
    /// Sets the DLSS step; the renderer follows at once.
    fn set_dlss(&mut self, _step: u32) {}
    /// Keeps the DLSS step: writes it with the other display settings (the advanced page's OK).
    fn store_dlss(&mut self) {}
    /// Whether hardware ray tracing is available (engine extension, `raytracing` rev 1 §2): the
    /// advanced page's ray-tracing control is added only then.
    fn rt_available(&self) -> bool {
        false
    }
    /// The stored ray-tracing step 0..4 (Off, Shadows, Lights, High, Ultra; `rayTracing`, §5) the advanced page shows.
    fn ray_tracing(&self) -> u32 {
        0
    }
    /// Sets the ray-tracing step; the renderer follows at once.
    fn set_ray_tracing(&mut self, _step: u32) {}
    /// Keeps the ray-tracing step: writes it with the other display settings (the advanced page's OK).
    fn store_ray_tracing(&mut self) {}
    /// Whether the advanced page's vsync row reads on (engine extension, `vsync` §2): value 8 of the
    /// `optionFlags` in force is clear.
    fn vsync(&self) -> bool {
        true
    }
    /// Sets the vsync row's state: value 8 of `optionFlags` cleared (on) or set (off), every other bit unchanged; the
    /// window's present mode follows at once.
    fn set_vsync(&mut self, _on: bool) {}
    /// Keeps the vsync state: writes `optionFlags` with the other display settings (the advanced page's OK).
    fn store_vsync(&mut self) {}
    /// The game state behind the multiplayer screens; `None`: the screens open and show
    /// no character, list or lobby.
    fn mp(&mut self) -> Option<&mut dyn super::mp::MpHost> {
        None
    }
    /// The enabled 3D sound providers and the current one.
    fn sound_providers(&mut self) -> (Vec<Vec<u8>>, Option<usize>) {
        (Vec::new(), None)
    }
    /// Opens a provider; false when it fails (the host then reopens the previous one).
    fn open_provider(&mut self, _index: usize) -> bool {
        true
    }
    /// `[mixer]`.
    fn mixer(&self) -> MixerSettings {
        MixerSettings::default()
    }
    fn set_music_volume(&mut self, _v: f32) {}
    fn set_effects_volume(&mut self, _v: f32) {}
    fn set_speaker_type(&mut self, _t: u32) {}
    /// `[` / `]` in the console: the history line to show, or `None` (the stepping order is the console
    /// spec's).
    fn console_recall(&mut self, _history: &[Vec<u8>], _ch: u8) -> Option<Vec<u8>> {
        None
    }
    /// TAB in the console with a non-empty line: the command name that replaces it (followed by a space), or `None`.
    fn console_complete(&mut self, _line: &[u8]) -> Option<Vec<u8>> {
        None
    }
    /// Whether a conversation is running (ESCAPE aborts it instead of opening the escape menu).
    fn conversation_running(&self) -> bool {
        false
    }
    /// Whether ESCAPE ends the running conversation (`CONV_XFLAG_ALLOWABORT`): the key presses of the frame after it
    /// are then discarded.
    fn conversation_abortable(&self) -> bool {
        false
    }
    /// Whether a camera path plays: a conversation skip then requests no BUTTONDEPRESS.
    fn camera_path_playing(&self) -> bool {
        false
    }
    /// Whether the camera is in follow mode: a conversation skip by SPACE then also keeps the key's play-mode meaning,
    /// which requests a second BUTTONDEPRESS.
    fn camera_follow_mode(&self) -> bool {
        false
    }
    /// The city map layout of the current location (`<map name>.nui`), when it has one.
    fn city_map(&self) -> Option<String> {
        None
    }
    /// The chronicle's locations in location order as the city map's location markers read them (`hud` rev 10
    /// §21.3): each location's MAP_MARKER and flag word, and the index of the current location. Empty without a
    /// chronicle.
    fn map_locations(&self) -> (Vec<(Vec<u8>, u32)>, Option<usize>) {
        (Vec::new(), None)
    }
}

/// A host with every default.
#[derive(Default)]
pub struct DefaultHost;

impl UiHost for DefaultHost {}
