//! The menu runtime on the engine's [`Menus`] hook (`menus`, `startup loop` §2.4, §5.6,
//! §7, §8): the frame's input handed to [`Ui::update`], its pane events written to the `ui` stream, its sound and
//! music requests played by the [`SoundSystem`], its requests carried to the engine (quit, new game, end game, save
//! and load), the pause and cover state, scenario targets, and the draw list handed to the presenter.
//!
//! [`EngineUiHost`] is the game state behind the screens: the string tables, the credits list, the
//! `[gameOptions]`, `[render]` and `[mixer]` settings, and the host-dependent device and provider lists.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use vtm_formats::config::bindings::{Action, Context, Slots};
use vtm_formats::config::{GameConfig, GameOptions, MixerSettings, RenderValues};
use vtm_formats::strings::StringTables;
use vtm_game::ui::{
    DrawList, FrameInput, InstallAssets, Key, PartyKey, Request as UiRequest, Ui, UiAssets,
    UiEvent, UiHost,
};
use vtm_platform::cfg::Profile;
use vtm_platform::fs::GameFs;
use vtm_platform::input::{Dik, Input, MouseButton, MouseEventKind, Trigger};
use vtm_trace::dump::Src;
use vtm_trace::scenario::Target;

use crate::data::GameData;
use crate::display::{DisplayState, LightmapSetting, SharedDisplay};
use crate::hooks::{Ctx, LocationRequest, Menus, Mode, Request};
use crate::sound::SharedSound;

pub(crate) mod rollover;

/// The draw list of the last UI update, for the presenter.
pub type SharedDraw = Rc<RefCell<Option<DrawList>>>;

/// The screens that cover a running game (mode *covered*, startup_loop §5.1): the options hub and its pages.
const COVERING: [&str; 8] = [
    "options",
    "optionsgameplay",
    "optionscontrols",
    "keybindings",
    "optionsdisplay",
    "optionsdisplayadv",
    "imagequality",
    "optionssound",
];

/// The video modes the display options offer when the display reports none (a run without a window; host-dependent,
/// menus §13 item 8): the usual 32-bit modes.
const MODES: [(u32, u32); 10] = [
    (640, 480),
    (800, 600),
    (1024, 768),
    (1152, 864),
    (1280, 960),
    (1280, 1024),
    (1600, 1200),
    (1920, 1080),
    (1920, 1200),
    (2560, 1440),
];

/// `optionFlags` bit 2: 32-bit textures; a change needs a restart.
const TEXTURE_DEPTH_BIT: u32 = 2;

/// Resizes the window to a new game resolution (windowed: the window; full screen: it stays full screen).
pub type WindowResize = Box<dyn Fn((u32, u32))>;

/// The game state behind the screens of menus §10.
pub struct EngineUiHost {
    tables: StringTables,
    data: Option<GameData>,
    config: GameConfig,
    sound: SharedSound,
    /// The current display mode (the game resolution the subsystems share, [`crate::display`]).
    display: SharedDisplay,
    /// The modes the display options list.
    modes: Vec<(u32, u32)>,
    /// Whether the run is windowed (`-window`); a mode change keeps it.
    windowed: bool,
    device: Vec<u8>,
    /// Gives the window a new size, keeping it windowed or full screen (none without a window).
    window_size: Option<WindowResize>,
    /// The configuration store the display options' OK writes the render sections to.
    config_dir: Option<PathBuf>,
    /// The game's state the play-mode keys ask about (conversation, camera path).
    pub link: crate::live::UiLink,
    /// The detail levels as the run changed them, indices 0 … 4.
    levels: [Option<vtm_game::render_settings::Level>; 5],
    /// The texture depth the run keeps, set at the first apply from the words read and `-32`.
    depth_32bit: Option<bool>,
    /// The state behind the multiplayer screens; `None` without a game folder of the run.
    pub(crate) mp: Option<crate::mp::MpState>,
}

impl EngineUiHost {
    pub fn new(
        data: Option<GameData>,
        config: GameConfig,
        sound: SharedSound,
        display: (u32, u32),
        device: Vec<u8>,
    ) -> EngineUiHost {
        let tables = data
            .as_ref()
            .map(GameData::start_tables)
            .unwrap_or_default();
        let windowed = config.session.windowed;
        EngineUiHost {
            tables,
            data,
            config,
            sound,
            display: DisplayState::shared(display),
            modes: MODES.to_vec(),
            windowed,
            device,
            window_size: None,
            config_dir: None,
            link: Default::default(),
            levels: Default::default(),
            depth_32bit: None,
            mp: None,
        }
    }

    /// The state behind the multiplayer screens.
    pub fn with_multiplayer(mut self, mut mp: crate::mp::MpState) -> EngineUiHost {
        mp.set_net_link(self.link.borrow().net.clone());
        self.mp = Some(mp);
        self
    }

    /// The run's display state, shared with the presenter, the game and the input ([`crate::display`]); its size
    /// becomes the current mode.
    pub fn with_display(mut self, display: SharedDisplay) -> EngineUiHost {
        self.display = display;
        self
    }

    /// Shares the link with the game modules; the game options in force (those read from `masquerade.ini` at
    /// start-up) reach them through it ([`EngineUiHost::share_game_options`]).
    pub fn set_link(&mut self, link: crate::live::UiLink) {
        self.link = link;
        self.share_game_options();
        if let Some(mp) = &mut self.mp {
            mp.set_net_link(self.link.borrow().net.clone());
            mp.set_ui_link(Rc::clone(&self.link));
        }
    }

    /// Share the initial profile and every accepted change with the running world.
    fn share_game_options(&self) {
        let mut link = self.link.borrow_mut();
        link.bindings = self.config.options.bindings;
        link.improved_movement = self.config.options.improved_movement.unwrap_or(false);
        link.force_subtitles = self.config.options.get("ForceSubtitles").unwrap_or(false);
    }

    /// The window a mode change resizes.
    pub fn with_window(mut self, resize: WindowResize) -> EngineUiHost {
        self.window_size = Some(resize);
        self
    }

    /// The configuration store (`masquerade.ini`) the display options write to when confirmed.
    pub fn with_config_dir(mut self, dir: &Path) -> EngineUiHost {
        self.config_dir = Some(dir.to_path_buf());
        self
    }

    /// The run's display state.
    pub fn display(&self) -> &SharedDisplay {
        &self.display
    }

    /// The configuration as the display options left it.
    pub fn config(&self) -> &GameConfig {
        &self.config
    }

    /// Writes `[render]` and `[renderCustom]` to the configuration store (`config` §3: when the player confirms
    /// the display options), with the existing writer; nothing without a store.
    fn write_render(&self) {
        let Some(dir) = &self.config_dir else { return };
        let written = GameFs::new(dir).map_err(|e| e.to_string()).and_then(|fs| {
            self.config
                .write_render(&fs, &Profile::masquerade(&fs))
                .map_err(|e| e.to_string())
        });
        if let Err(e) = written {
            log::warn!("writing the render settings to {}: {e}", dir.display());
        }
    }

    /// The configuration writes of the shutdown: `[mixer]` with the current
    /// volumes and speaker type when a sound provider is open (never with `-nosound`), `[gameOptions]`, then
    /// `[render]` and `[renderCustom]`, each a put that leaves an unchanged value untouched; nothing without a store.
    pub fn write_at_quit(&self) {
        let Some(dir) = &self.config_dir else { return };
        let sound = self.sound.borrow();
        let mut config = self.config.clone();
        config.mixer.music_volume = sound.settings().music_volume;
        config.mixer.effects_volume = sound.settings().effects_volume;
        config.mixer.speaker_type = sound.settings().speaker_type;
        let written = GameFs::new(dir).map_err(|e| e.to_string()).and_then(|fs| {
            config
                .write_at_quit(&fs, &Profile::masquerade(&fs), sound.provider_open())
                .map_err(|e| e.to_string())
        });
        if let Err(e) = written {
            log::warn!(
                "writing the settings to {} at the shutdown: {e}",
                dir.display()
            );
        }
    }

    /// The console's `sky`, `lightblobs` and `vertexlight`: value `value` of
    /// `detailFlags` in the render settings in force set or cleared; written back at exit ([`Self::write_at_quit`]).
    pub fn set_detail_flag(&mut self, value: u32, set: bool) {
        let flags = &mut self.config.render.values.detail_flags;
        if set {
            *flags |= value;
        } else {
            *flags &= !value;
        }
    }

    /// Applies detail level `level` to the settings in force: the level's
    /// values replace every setting, its parameter sets included, with the clamps and the texture-depth rule; the
    /// file gets the stored 32-bit choice (rule 7). Whether the restart message opens, device aside.
    fn apply_level(&mut self, level: u32) -> bool {
        use vtm_game::render_settings::{Level, apply_level, builtin_level, restart_needed};
        let opened = self.config.render.values.clone();
        let opened_stored = opened.option_flags & TEXTURE_DEPTH_BIT != 0;
        let depth = *self.depth_32bit.get_or_insert(
            (opened.option_flags | self.config.session.option_flags) & TEXTURE_DEPTH_BIT != 0,
        );
        let i = level.min(vtm_game::ui::detail::CUSTOM) as usize;
        let mut l = match self.levels[i].take() {
            Some(l) => l,
            None if level >= vtm_game::ui::detail::CUSTOM => {
                Level::custom(self.config.custom.clone())
            }
            None => builtin_level(level).unwrap_or_else(|| Level::custom(opened.clone())),
        };
        let mut applied = apply_level(&opened, depth, &mut l);
        self.levels[i] = Some(l);
        // `vsync` rev 2 §2 (a decided rule of the extension, Q1631): a level's apply keeps value 8 of the
        // `optionFlags` in force as it was (set or clear) and replaces every other bit as `render settings` §4 rule 1
        // states (rule 1 alone would drop it).
        let no_vsync = opened.option_flags & vtm_game::render_settings::OPTION_NO_VSYNC;
        applied.values.option_flags =
            (applied.values.option_flags & !vtm_game::render_settings::OPTION_NO_VSYNC) | no_vsync;
        let restart = restart_needed(false, &applied, &opened, opened_stored);
        let mut stored = applied.values.clone();
        stored.option_flags = (stored.option_flags & !TEXTURE_DEPTH_BIT)
            | if applied.stored_32bit {
                TEXTURE_DEPTH_BIT
            } else {
                0
            };
        self.config.render.values = stored;
        // §5: every applied value is in force at once; the scene reads them from its next frame.
        self.display.set_render(applied.values);
        restart
    }

    /// The display's reported modes become the listed ones ([`listed_modes`]); with none reported the usual modes stay.
    pub fn with_modes(mut self, reported: &[(u32, u32)]) -> EngineUiHost {
        let listed = listed_modes(reported);
        if !listed.is_empty() {
            self.modes = listed;
        }
        self
    }
}

/// One journal row as drawn: its text (`None` for an unused row) and its icon image (`None`: no icon).
pub type JournalRowView = (Option<Vec<u8>>, Option<Vec<u8>>);

/// The text and icon image of each journal row: the row's key through the
/// string tables (a key they do not have gives the key itself, `strings` §4); the icon as a `.tga` image name.
pub fn journal_texts(
    rows: &[Option<vtm_game::rpg::quest::journal::JournalRow>],
    text: impl Fn(&[u8]) -> Option<Vec<u8>>,
) -> Vec<JournalRowView> {
    rows.iter()
        .map(|r| match r {
            None => (None, None),
            Some(r) => {
                let t = text(&r.text_key).unwrap_or_else(|| r.text_key.clone());
                let icon = r.icon.as_ref().filter(|i| !i.is_empty()).map(|i| {
                    if i.to_ascii_lowercase().ends_with(b".tga") {
                        i.clone()
                    } else {
                        let mut v = i.clone();
                        v.extend_from_slice(b".tga");
                        v
                    }
                });
                (Some(t), icon)
            }
        })
        .collect()
}

/// The string key of a location scene's caption: `<scene file stem>S`, the stem as the scene file
/// was named (no folder, no extension); `None` for no scene (an empty name or `null`).
pub fn caption_key(scene: &[u8]) -> Option<Vec<u8>> {
    let base = scene
        .rsplit(|&c| c == b'/' || c == b'\\')
        .next()
        .unwrap_or(scene);
    let stem = match base.iter().rposition(|&c| c == b'.') {
        Some(i) => &base[..i],
        None => base,
    };
    if stem.is_empty() || stem.eq_ignore_ascii_case(b"null") {
        return None;
    }
    let mut key = stem.to_vec();
    key.push(b'S');
    Some(key)
}

/// The text of one line of the display page's mode list (`menus` rev 13 §10.4.3: "Each line reads `W x H D BPP`";
/// O `m3/menus_main` `scn_options_display`: `640 x 480 32 BPP`). Every listed mode is a 32-bit one.
pub fn mode_line(w: u32, h: u32) -> Vec<u8> {
    format!("{w} x {h} 32 BPP").into_bytes()
}

/// The most modes the display page keeps per device.
const MAX_MODES: usize = 64;

/// The modes the display page lists: every reported mode at least 640 wide and 480
/// high, in the reported order, with no aspect-ratio or size limit and no fixed list, at most 64. (The engine always
/// draws at 32 bits per pixel, so every line is a 32-bit one.)
pub fn listed_modes(reported: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &(w, h) in reported {
        if w >= 640 && h >= 480 && !out.contains(&(w, h)) {
            out.push((w, h));
        }
    }
    out.truncate(MAX_MODES);
    out
}

impl UiHost for EngineUiHost {
    fn mp(&mut self) -> Option<&mut dyn vtm_game::ui::MpHost> {
        self.mp.as_mut().map(|m| m as &mut dyn vtm_game::ui::MpHost)
    }

    fn city_map(&self) -> Option<String> {
        let live = self.link.borrow().live.clone()?;
        city_map_of(&live)
    }

    fn map_locations(&self) -> (Vec<(Vec<u8>, u32)>, Option<usize>) {
        let Some(live) = self.link.borrow().live.clone() else {
            return (Vec::new(), None);
        };
        let st = live.st();
        let Some(chron) = st.chron.as_ref() else {
            return (Vec::new(), None);
        };
        let Some(section) = chron.section.as_ref() else {
            return (Vec::new(), None);
        };
        // The markers from the chronicle's records, the flag words as they stand now (entering a location sets bit
        // 8, scripts may set others, `natives seq` `SetLocationFlags`).
        let locations = section
            .locations
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let flags = chron.locs.flags(i).map_or(l.flags, |f| f as u32);
                (l.map_marker.text().to_vec(), flags)
            })
            .collect();
        (locations, chron.locs.current())
    }

    fn quest_popup(
        &mut self,
        row: usize,
        icon: bool,
    ) -> Option<(vtm_game::ui::rollover::Line, Vec<u8>)> {
        use vtm_game::rpg::quest::journal::{hover_icon, hover_text};
        let live = self.link.borrow().live.clone()?;
        let popup = {
            let st = live.st();
            let log = st.sys.misc.quest.log();
            if icon {
                hover_icon(log, row)
            } else {
                hover_text(log, row)
            }
        }?;
        let text = |k: &[u8]| live.string_table(k).unwrap_or_else(|| k.to_vec());
        Some((
            (text(&popup.title_key), popup.title_rgb),
            text(&popup.body_key),
        ))
    }

    fn advancement_click(&mut self, element: &str) -> bool {
        let Some(rpg) = self.link.borrow().live.clone().and_then(|h| h.rpg()) else {
            return false;
        };
        let closed = rpg.party.click(element) == vtm_game::rpg::party::Outcome::Closed;
        if closed {
            // `party` §5.8: a set-up with n ≥ 0 sends the party to its location in the next frame.
            rpg.advance.borrow_mut().closed();
        }
        self.link.borrow_mut().dirty = true;
        closed
    }

    fn advancement_hover(&mut self, element: &str) -> Option<(Vec<Vec<u8>>, bool)> {
        let rpg = self.link.borrow().live.clone()?.rpg()?;
        let h = rpg.party.hover_text(element)?;
        Some((h.lines.into_iter().map(String::into_bytes).collect(), h.red))
    }

    fn item_rollover(
        &mut self,
        pane: &str,
        element: &str,
        local: (f32, f32),
        line: Option<usize>,
    ) -> Option<Option<Vec<vtm_game::ui::rollover::Line>>> {
        let live = self.link.borrow().live.clone()?;
        let actor = vtm_game::services::misc::Party::current_player(&live);
        let rpg = live.rpg()?;
        let items = &rpg.items;
        // `hud` §13.5 rev 4: the item rollover lines of an icon or a trade-list line.
        let of_item = |g: Option<i32>| g.and_then(|g| rollover::item_lines(&live, actor, g));
        match (pane, element) {
            ("buysellpane", "bsdonebutton") => None,
            // `hud` rev 6 §13.4 point 2: a move onto the list's empty part hides (no line: the hint rule).
            ("buysellpane", "bsstorelist") => line.map(|l| trade_line_lines(&live, actor, l)),
            // Rev 6 §13.5: the display box shows the selected inventory item (item form), else the selected line
            // (offer form); nothing without a selection.
            ("buysellpane", "bsdisplaybox") => {
                use vtm_game::rpg::items::trade::Selection;
                let sel = items.trade().map(|t| (t.selection, t.keeper));
                Some(match sel {
                    Some((Selection::Item(g), _)) => of_item(Some(g)),
                    Some((Selection::Line(entry), keeper)) => items
                        .shop(keeper)
                        .and_then(|s| s.listed().iter().position(|&x| x == entry))
                        .and_then(|l| trade_line_lines(&live, actor, l)),
                    _ => None,
                })
            }
            // `hud` rev 14 §13.4 points 2 and 6: every other element of the trade screen is left to the hint rule
            // (the Buy and Sell buttons' hints, a greyed button doing nothing; the scroll bar and the Done button,
            // without a hint, hide).
            // `hud` rev 14 §13.4 point 5: the pack's icons are elements of their own, so the pack grid without an
            // icon under the cursor is no element with a rollover: the hint rule hides (an icon picked up onto the
            // cursor).
            ("inventorypane", "invinventory") => of_item(grid_item_at(
                items,
                actor,
                vtm_game::rpg::items::Loc::Pack,
                local,
            ))
            .map(Some),
            // Rev 16 §13.4 point 5: the belt's and the vault stash's icons are elements of their own too, so
            // over an empty cell the grid, which has neither a hint nor a rollover, hides.
            ("statusbarsp" | "statusbarmp", "sbquickuse")
                if self.link.borrow().open.iter().any(|p| p == "inventorypane") =>
            {
                of_item(grid_item_at(
                    items,
                    actor,
                    vtm_game::rpg::items::Loc::Belt,
                    local,
                ))
                .map(Some)
            }
            ("vaultpane", "vaultgrid") => of_item(grid_item_at(
                items,
                actor,
                vtm_game::rpg::items::Loc::Vault,
                local,
            ))
            .map(Some),
            // Rev 14 §13.4 point 5: a worn slot's rollover shows the slot's item, or hides when the slot is empty.
            ("inventorypane", el) => {
                let (_, slot) = WORN_SLOTS.iter().find(|(n, _)| *n == el)?;
                of_item(worn_item(items, actor, *slot)).map(Some)
            }
            // `hud` §13.4 point 2: the status bar's discipline slots have a rollover of their screen; a slot
            // without a discipline does nothing (no hide, the descriptions state stays; O `m6/hud_probe9` case C,
            // `m6/party_advance2` t 311, 358).
            ("statusbarsp" | "statusbarmp", el)
                if el == "sbcurrentdiscipline" || el.starts_with("sbdiscipline") =>
            {
                let (slots, current) = live.hud_discipline_slots(actor);
                let shown = match el.strip_prefix("sbdiscipline") {
                    Some(k) => k
                        .parse::<usize>()
                        .ok()
                        .and_then(|k| slots.get(k).cloned().flatten()),
                    None => current,
                };
                if shown.is_none() { Some(None) } else { None }
            }
            _ => None,
        }
    }

    /// `hud` rev 17 §13.4 point 7: the portrait hotspot of slot k shows its member's two lines.
    fn portrait_rollover(&mut self, slot: usize) -> Option<[Vec<u8>; 2]> {
        let live = self.link.borrow().live.clone()?;
        let members = hud_members_of(&live)?;
        let member = members.get(slot).filter(|_| slot < 4)?;
        Some(rollover::portrait_lines(&live, member))
    }

    /// `hud` rev 16 §13.4 point 5: the item icons of every icon grid (the pack, the status bar's belt, the
    /// vault's stash) are elements of their own for the hover compare.
    fn hover_item(&mut self, pane: &str, element: &str, local: (f32, f32)) -> Option<i64> {
        use vtm_game::rpg::items::Loc;
        let loc = match (pane, element) {
            ("inventorypane", "invinventory") => Loc::Pack,
            ("statusbarsp" | "statusbarmp", "sbquickuse") => Loc::Belt,
            ("vaultpane", "vaultgrid") => Loc::Vault,
            _ => return None,
        };
        let live = self.link.borrow().live.clone()?;
        let actor = vtm_game::services::misc::Party::current_player(&live);
        let rpg = live.rpg()?;
        grid_item_at(&rpg.items, actor, loc, local).map(i64::from)
    }

    /// The console pane's history keys from the console of the run.
    fn console_recall(&mut self, _history: &[Vec<u8>], ch: u8) -> Option<Vec<u8>> {
        let live = self.link.borrow().live.clone()?;
        live.console_recall(ch)
    }

    /// TAB completion.
    fn console_complete(&mut self, line: &[u8]) -> Option<Vec<u8>> {
        vtm_game::ui::console::complete(line).map(|n| n.as_bytes().to_vec())
    }

    fn conversation_running(&self) -> bool {
        let c = self.link.borrow().conv.clone();
        c.is_some_and(|c| c.is_running())
    }

    fn conversation_abortable(&self) -> bool {
        let c = self.link.borrow().conv.clone();
        c.is_some_and(|c| c.abortable())
    }

    fn camera_path_playing(&self) -> bool {
        self.link.borrow().path_playing
    }

    fn camera_follow_mode(&self) -> bool {
        self.link.borrow().follow_camera
    }

    /// `menus` §2.6 rev 18 "Pane art": the alternate art of `nui` §5 is selected while the running
    /// chronicle's flag word has `CHRON_FLAG_MODERNDAY` (1) set and `CHRON_FLAG_MULTIPLAYER` (2) clear; the developer
    /// start (no chronicle, word 0) selects the plain art.
    fn md_art(&self) -> bool {
        const CHRON_FLAG_MULTIPLAYER: i32 = 2;
        let Some(live) = self.link.borrow().live.clone() else {
            return false;
        };
        let st = live.st();
        st.chron.as_ref().is_some_and(|c| {
            c.flag_word & vtm_script::natives::seq::CHRON_FLAG_MODERNDAY != 0
                && c.flag_word & CHRON_FLAG_MULTIPLAYER == 0
        })
    }

    fn text(&mut self, key: &str) -> Vec<u8> {
        self.tables.lookup(key.as_bytes())
    }

    /// The slot titles from the save tree (no file is opened: the save dialog's list; the load dialog's reads are
    /// made when it opens, `saveload` §1).
    fn save_titles(&mut self) -> Vec<Option<Vec<u8>>> {
        let live = self.link.borrow().live.clone();
        live.map_or_else(|| vec![None; 30], |l| l.save_titles())
    }

    /// "<scene name> (hh:mm:ss)": the scene's title key `<scene file stem>S` looked
    /// up in the string tables (an unknown key yields itself), the game time.
    fn save_name_proposal(&mut self) -> Vec<u8> {
        let live = self.link.borrow().live.clone();
        let Some(live) = live else {
            return Vec::new();
        };
        let game_ms = live.st().game_ms.max(0) as u64;
        live.autosave_title(game_ms)
    }

    fn credits(&mut self) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.data
            .as_ref()
            .map(GameData::credits)
            .unwrap_or_default()
    }

    fn game_options(&self) -> GameOptions {
        self.config.options.clone()
    }

    fn set_game_options(&mut self, options: GameOptions) {
        // `ai` §7.2 rev 10: applying the options sets the party cast-group bits and the two quick-use bits of the
        // AI flag word.
        let live = self.link.borrow().live.clone();
        if let Some(live) = live {
            live.apply_ai_options(&options);
        }
        self.config.options = options;
        self.share_game_options();
    }

    fn key_label(&self, key: Dik) -> Option<String> {
        vtm_platform::window::key_label(key)
    }

    fn registry_forces_no_blood(&self) -> bool {
        self.config.registry.no_blood != 0
    }

    fn display_devices(&mut self) -> (Vec<Vec<u8>>, usize) {
        (vec![self.device.clone()], 0)
    }

    fn video_modes(&mut self, _device: usize) -> (Vec<Vec<u8>>, Option<usize>) {
        let lines = self.modes.iter().map(|&(w, h)| mode_line(w, h)).collect();
        // No line is selected in a windowed run; a full-screen run selects its mode.
        let size = self.display.size();
        let current = (!self.windowed)
            .then(|| self.modes.iter().position(|&m| m == size))
            .flatten();
        (lines, current)
    }

    fn detail_level(&self) -> u32 {
        self.config.render.cur_detail_level
    }

    fn gamma(&self) -> f32 {
        self.config.render.gamma
    }

    /// `opDisOKButton`: the chosen mode applies at once (the window, the back buffer, the input
    /// and the scene follow the display state; no line selected keeps the size), the detail level's values become
    /// the current render settings by `render settings` §4 and reach the scene at once, and the
    /// render sections are written. The restart message opens by §4 (another device, a texture
    /// depth difference, or another `maxMipSize`, `maxMips` or stored 32-bit choice); the advanced page's changes are
    /// added by the page itself.
    fn apply_display(&mut self, device: usize, mode: Option<usize>, detail: u32) -> bool {
        let (_, current_device) = self.display_devices();
        let mut restart = device != current_device;
        if let Some((w, h)) = crate::display::mode_size(&self.modes, mode) {
            if self.display.set_size((w, h)) {
                log::info!("display options: {w}x{h}");
                if let Some(resize) = &self.window_size {
                    resize((w, h));
                }
            }
            self.config.render.screen_width = w & 0xFFFF;
            self.config.render.screen_height = h & 0xFFFF;
        }
        let level = detail.min(vtm_game::ui::detail::CUSTOM);
        restart |= self.apply_level(level);
        self.config.render.cur_detail_level = level;
        self.write_render();
        restart
    }

    fn custom_detail(&self) -> RenderValues {
        self.config.custom.clone()
    }

    fn store_custom_detail(&mut self, values: RenderValues) {
        // Read back as written for the rest of the run (scenario_format §3 "Configuration store").
        self.config.custom = values;
        self.levels[vtm_game::ui::detail::CUSTOM as usize] = None;
    }

    fn set_gamma(&mut self, gamma: f32) {
        self.config.render.gamma = gamma;
    }

    fn anti_alias(&self) -> u32 {
        self.config.render.anti_alias
    }

    /// The advanced page's anti-aliasing slider (engine extension, `anti alias` §2): the step applies at
    /// once (the presenter's device makes its scene targets anew before the next frame, as at a resolution change).
    fn set_anti_alias(&mut self, step: u32) {
        let step = vtm_formats::config::anti_alias_step(step);
        self.config.render.anti_alias = step;
        self.display.set_anti_alias(step);
    }

    /// The advanced page's OK with another anti-aliasing step: written with the other display settings
    /// (`[render]` `antiAlias`).
    fn store_anti_alias(&mut self) {
        self.config.render.anti_alias_stored = true;
        self.write_render();
    }

    fn lightmaps_available(&self) -> bool {
        self.display.lightmaps.get() != LightmapSetting::Disabled
    }

    fn image_quality(&self) -> vtm_formats::config::ImageQuality {
        let mut settings = self.config.render.quality;
        if self.lightmaps_available() {
            settings.lightmaps = self.display.selected_lightmaps();
        }
        settings
    }

    fn set_image_quality(&mut self, mut settings: vtm_formats::config::ImageQuality) {
        self.display.set_quality(settings);
        // Keep the command-line choice out of unrelated writes, including quit.
        if matches!(self.display.lightmaps.get(), LightmapSetting::Override(_)) {
            settings.lightmaps = self.config.render.quality.lightmaps;
        }
        self.config.render.quality = settings;
    }

    fn store_image_quality(&mut self) {
        if let LightmapSetting::Override(initial) = self.display.lightmaps.get()
            && initial != self.display.selected_lightmaps()
        {
            self.config.render.quality.lightmaps = self.display.selected_lightmaps();
            self.display.lightmaps.set(LightmapSetting::Stored);
        }
        self.config.render.quality_stored = true;
        self.config.render.visuals_stored |= self.config.render.quality.lightmaps != 0;
        self.write_render();
    }

    fn quality_output(&self, settings: vtm_formats::config::ImageQuality) -> Option<(u32, u32)> {
        Some(self.display.output_for(settings))
    }

    fn hd_available(&self) -> bool {
        self.display.hd_available.get()
    }

    fn dlss_available(&self) -> bool {
        self.display.dlss_available()
    }

    /// `dlss` rev 2 §3: the upscaling steps at an output (game resolution) of at least 2560 x 1440.
    fn dlss_upscaling(&self) -> bool {
        self.display.dlss_upscaling()
    }

    /// The stored DLSS step: what the advanced page shows, whatever F11 or `--dlss` do.
    fn dlss(&self) -> u32 {
        self.config.render.dlss
    }

    /// The advanced page's DLSS bar: the step applies at once (the presenter's device makes the
    /// feature and its targets anew before the next frame) and becomes the session's step.
    fn set_dlss(&mut self, step: u32) {
        let step = vtm_formats::config::dlss_step(step);
        self.config.render.dlss = step;
        self.display.set_dlss_step(step);
    }

    /// The advanced page's OK with another DLSS step: written with the other display settings (`[render]` `dlss`).
    fn store_dlss(&mut self) {
        self.config.render.dlss_stored = true;
        self.write_render();
    }

    fn rt_available(&self) -> bool {
        self.display.rt_available()
    }

    /// The stored ray-tracing step: what the advanced page shows, whatever F9 or `--rt`
    /// do.
    fn ray_tracing(&self) -> u32 {
        self.config.render.ray_tracing
    }

    /// The advanced page's ray-tracing bar: the step applies at once (the presenter's
    /// device follows before the next frame) and becomes the session's step.
    fn set_ray_tracing(&mut self, step: u32) {
        let step = vtm_formats::config::ray_tracing_step(step);
        self.config.render.ray_tracing = step;
        self.display.set_rt_step(step);
    }

    /// The advanced page's OK with another ray-tracing step: written with the other display settings (`[render]`
    /// `rayTracing`).
    fn store_ray_tracing(&mut self) {
        self.config.render.ray_tracing_stored = true;
        self.write_render();
    }

    /// `vsync` §2: on while value 8 of the `optionFlags` in force is clear (`-novsync` sets it for the run).
    fn vsync(&self) -> bool {
        vtm_game::ui::detail::vsync_on(self.config.effective_option_flags())
    }

    /// The advanced page's vsync bar: value 8 of `[render]` `optionFlags` set or cleared, every
    /// other bit unchanged; the window's present mode follows before the next frame (`vtm play` only).
    fn set_vsync(&mut self, on: bool) {
        let flags = &mut self.config.render.values.option_flags;
        *flags = vtm_game::ui::detail::with_vsync(*flags, on);
        self.display.set_vsync(on);
    }

    /// The advanced page's OK with another vsync state: `optionFlags` written with the other display settings.
    fn store_vsync(&mut self) {
        self.write_render();
    }

    fn sound_providers(&mut self) -> (Vec<Vec<u8>>, Option<usize>) {
        let disabled = &self.config.mixer.disabled_providers;
        let names: Vec<Vec<u8>> = vtm_audio::info::PROVIDERS
            .iter()
            .map(|(n, _)| n.as_bytes().to_vec())
            .filter(|n| {
                disabled.is_empty() || !disabled.windows(n.len()).any(|w| w == n.as_slice())
            })
            .collect();
        let current = names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(&self.config.mixer.sound_provider));
        (names, current)
    }

    fn open_provider(&mut self, index: usize) -> bool {
        // Only Fast 2D opens.
        let (names, _) = self.sound_providers();
        names.get(index).is_some_and(|n| {
            n.as_slice()
                == vtm_audio::info::PROVIDERS[vtm_audio::info::FAST_2D]
                    .0
                    .as_bytes()
        })
    }

    fn mixer(&self) -> MixerSettings {
        self.sound.borrow().settings().clone()
    }

    fn set_music_volume(&mut self, v: f32) {
        self.config.mixer.music_volume = v;
        self.sound.borrow_mut().set_music_volume(v);
    }

    fn set_effects_volume(&mut self, v: f32) {
        self.config.mixer.effects_volume = v;
        self.sound.borrow_mut().set_effects_volume(v);
    }

    fn set_speaker_type(&mut self, t: u32) {
        self.config.mixer.speaker_type = t;
        self.sound.borrow_mut().set_speaker_type(t);
    }
}

/// The frame's key and button presses for the UI, left in the input.
fn pressed_keys(input: &Input) -> Vec<Key> {
    input
        .presses()
        .filter(|t| !matches!(t, Trigger::Mouse(MouseButton::Left | MouseButton::Right)))
        .map(Key::from)
        .collect()
}

/// The load screen layout.
pub const LOAD_SCREEN: &str = "LoadScreen.nui";

/// The feeding bar's layout and its progress bar.
const FEED_BAR: &str = "feedBar.nui";
const FEED_PROGRESS: &str = "feedProgress";

/// The blood drain loop for a victim's blood fraction r = blood / blood pool: below
/// 0.25 slow, below 0.5 medium, else fast; a fraction that is not a number counts as below both limits.
pub(crate) fn drain_loop(r: f32) -> &'static str {
    if r.is_nan() || r < 0.25 {
        "blood_drain_slow_lp.wav"
    } else if r < 0.5 {
        "blood_drain_medium_lp.wav"
    } else {
        "blood_drain_fast_lp.wav"
    }
}

/// The feeding bar's layout position: just above the open status bar's main art, else
/// near the bottom edge.
pub(crate) fn feed_bar_pos(status_bar_open: bool) -> (i32, i32) {
    if status_bar_open { (2, 131) } else { (2, 4) }
}

/// What the frame's input step carried out before the thing updates (`animation` rev 19 §6.3,
/// [`Menus::input_step`]), so that the frame's UI update does not do it again.
#[derive(Clone, Copy, Debug, Default)]
struct EarlyInput {
    /// The quick-use keys F1 … F5.
    quick_use: bool,
    /// The discipline keys `1` … `6`.
    discipline: bool,
    /// The party switch keys TAB, F6 and F7.
    switch: bool,
    /// A left press on a worn slot of the inventory pane (`hud` rev 14 §13.4 point 5, `animation`
    /// rev 19 §6.3).
    worn_slot: bool,
}

/// The menu runtime.
pub struct UiMenus {
    ui: Ui<EngineUiHost>,
    sound: SharedSound,
    draw: SharedDraw,
    /// The game size, for device input (game pixels to the virtual screen).
    game_size: (u32, u32),
    /// The last virtual cursor position handed to the UI.
    cursor: (f32, f32),
    /// Commands from the scripts and the panes reported back to them.
    link: crate::live::UiLink,
    /// Lines of the conversation's answer list.
    answers: usize,
    /// The status bar's portraits and whether the bar was open in the last frame.
    hud: vtm_game::ui::hud::Hud,
    hud_was_open: bool,
    /// The negative cursor flash of the inventory and trade panes.
    flash: vtm_game::rpg::items::grid::NegativeFlash,
    /// The right button went down in this frame.
    right_pressed: bool,
    /// The trade list's lines as last written (text, colour).
    trade_lines: Vec<(Vec<u8>, [u8; 3])>,
    /// The trade screen's Done button was clicked: it closes in the next frame.
    done_clicked: bool,
    /// A conversation callback ran in the frame's input step: the input aborted the running conversation by its key
    /// or picked an answer (rev 15, Q1823; `convchosen`), so
    /// what the owner's handler asked of the UI belongs to the input step.
    conv_callback_in_input: bool,
    /// What the frame's input step ([`Menus::input_step`]) already carried out.
    early: EarlyInput,
    /// The small description pane was open when the advancement screen opened.
    descs_before_adv: bool,
    /// No pane held the cursor in this frame's pane update ([`UiMenus::handle_input`]).
    no_cursor_pane: bool,
    /// The advancement screen was open at the end of the last frame.
    advancing: bool,
    /// What the status bar's discipline slots show: the member they were drawn for, the six hot
    /// slot images and the current slot image; redrawn only at the refreshes of §4.1.
    hud_slots: Option<(i32, [Option<String>; 6], Option<String>)>,
    /// The disciplines the six hot slots show (by catalogue name), drawn with [`Self::hud_slots`]: a click selects and
    /// a drop replaces the discipline a slot shows.
    hud_slot_names: [Option<String>; 6],
    /// Clicks on the discipline slots and the carry of a discipline.
    disc_drag: vtm_game::ui::discpane::DiscDrag,
    /// This frame's device mouse movement in virtual pixels; none for a position a
    /// scenario's `mouse_move` placed.
    disc_move: (f32, f32),
    /// The player the open discipline pane was last filled for.
    disc_filled: Option<i32>,
    /// The character the open vault screen's name box was last filled for.
    vault_filled: Option<i32>,
    /// The vault pane's picture names as its layout gives them (the modern-day set is derived from them).
    vault_pictures: Option<Vec<Vec<u8>>>,
    /// Panes the scripts asked to open at the end of this frame.
    frame_end_panes: Vec<String>,
    /// The `src` of the pane events of the scripts' UI commands being carried out: the scripts', or the scenario's
    /// while a scenario's call is finished within its tick point ([`Menus::scenario_call_done`]).
    command_src: Src,
    /// The character pane's damage field.
    char_damage: vtm_game::rpg::party::DamageField,
    /// The picture each worn slot of the inventory pane remembers.
    worn_pictures: vtm_game::rpg::items::WornPictures,
    /// A location started: the character pane is filled for the controlled character once the game screen is up.
    char_fill_at_start: bool,
    /// The character pane was open in the last frame (its opening fills it, `party` rev 10 §6.3).
    char_was_open: bool,
    /// The party system changed the panes' values in this frame (a purchase, a reset, the next member).
    panes_changed_now: bool,
    /// The message log lines the status bar's text box shows (natives_codex §17.1).
    log_shown: Vec<(Vec<u8>, Option<u32>)>,
    /// The input box is open for the inventory pane's gold button.
    dropcash: bool,
    /// A purchase was made: the trade list is rebuilt and its line selected again.
    trade_bought: bool,
    /// The trade screen's Buy or Sell button pressed (its element name), acting at the release.
    trade_pressed: Option<String>,
    /// A click on a stance radio or the regroup button.
    radios_clicked: bool,
    /// The controlled member and the members when the radios were blanked (a change refreshes them).
    radios_members: Option<(i32, Vec<i32>)>,
    /// The trade list's build count last seen.
    trade_builds: u32,
    /// The thing drawn with the world rollover's highlight, by thing index.
    highlighted: Option<usize>,
    /// The remaining time R (ms) of a script voice line's subtitle strip.
    voice_until: Option<f64>,
    /// The lines heard from other players' conversations since the subtitle pane opened.
    overheard_lines: usize,
    /// The camera's shot mode hides the cursor until a release or a location start.
    shot_hidden: bool,
    /// The previous UI update ended outside the plain game mode ([`UiMenus::paused_form`]).
    paused_form_was: bool,
    /// What the world rollover of this frame found: the target a click acts on and its interaction,
    /// a search ended by a blocking thing, the target's kind for the cursor image, a dismissable effect icon.
    world_pick: rollover::Picked,
    /// The cursor image of the game view in the last UI update.
    world_cursor: Option<vtm_game::ui::CursorImage>,
    /// The blood drain loop of the feeding bar that plays: its file and instance.
    feed_loop: Option<(&'static str, u64)>,
    /// The real-time clock of the UI (its start-up is program start) and the period of the console's frame-rate line.
    real_start: std::time::Instant,
    frame_rate: vtm_game::ui::console::framerate::FrameRateLine,
}

impl UiMenus {
    pub fn new(
        assets: Box<dyn UiAssets>,
        host: EngineUiHost,
        sound: SharedSound,
        draw: SharedDraw,
        game_size: (u32, u32),
    ) -> UiMenus {
        let ui = Ui::new(assets, host);
        let cursor = ui.cursor();
        UiMenus {
            ui,
            sound,
            draw,
            game_size,
            cursor,
            link: Default::default(),
            answers: 0,
            hud: Default::default(),
            hud_was_open: false,
            flash: Default::default(),
            right_pressed: false,
            trade_lines: Vec::new(),
            done_clicked: false,
            conv_callback_in_input: false,
            early: EarlyInput::default(),
            descs_before_adv: false,
            no_cursor_pane: false,
            advancing: false,
            hud_slots: None,
            hud_slot_names: Default::default(),
            disc_drag: Default::default(),
            disc_move: (0.0, 0.0),
            disc_filled: None,
            vault_filled: None,
            vault_pictures: None,
            frame_end_panes: Vec::new(),
            command_src: Src::Script,
            char_damage: Default::default(),
            worn_pictures: Default::default(),
            char_fill_at_start: false,
            char_was_open: false,
            panes_changed_now: false,
            log_shown: Vec::new(),
            dropcash: false,
            highlighted: None,
            trade_bought: false,
            trade_pressed: None,
            radios_clicked: false,
            radios_members: None,
            trade_builds: 0,
            voice_until: None,
            overheard_lines: 0,
            shot_hidden: false,
            paused_form_was: false,
            world_pick: Default::default(),
            world_cursor: None,
            feed_loop: None,
            real_start: std::time::Instant::now(),
            frame_rate: vtm_game::ui::console::framerate::FrameRateLine::new(0),
        }
    }

    /// The frame-rate line of the console's `framerate` switch: while the switch is on,
    /// the UI update of each frame looks at the real-time clock; when more than one second has gone by since the
    /// previous line, the frame adds one message-log line with the frame rate and the counters of the most recent
    /// world drawing. (The developer key set of `-devmode` that flips the switch in the original has no keys in this
    /// build; the console's `framerate` command does.)
    fn frame_rate_line(&mut self) {
        let Some(live) = self.link.borrow().live.clone() else {
            return;
        };
        let on = live
            .0
            .console_settings
            .borrow()
            .switch(vtm_game::ui::console::Switch::FrameRate);
        let now = self.real_start.elapsed().as_millis() as u64;
        if let Some(rate) = self.frame_rate.frame(now, on) {
            let counts = crate::scene3d::last_world_draw();
            let text = vtm_game::ui::console::framerate::line_text(rate, &counts);
            vtm_game::services::codex::MessageLog::print(&live, text.as_bytes(), None);
            self.link.borrow_mut().dirty = true;
        }
    }

    /// The party members' values that the status bar shows: health, blood, mana, frenzy and
    /// faith with their ranges, the actor type and the follow flag, in party order. The controlled member is the
    /// first (the camera follows the party's first member in this build).
    fn hud_members(&self) -> Option<Vec<vtm_game::ui::hud::Member>> {
        let h = self.link.borrow().live.clone()?;
        hud_members_of(&h)
    }

    /// The thing under the cursor in the running game view: only without a cursor pane, in the
    /// game mode (not covered, not a menu).
    fn world_rollover(&mut self, ctx: &Ctx) {
        let live = self.link.borrow().live.clone();
        let hover = match live {
            Some(h)
                if matches!(ctx.mode, Mode::Game | Mode::Covered)
                    && !self.covers_game()
                    && self.ui.mode() == vtm_game::ui::Mode::Play
                    && self.no_cursor_pane =>
            {
                let view = self.world_view();
                let conversation = self.ui.host.conversation_running();
                let icons_shown = !conversation
                    && !["disciplinePane.nui", "inventoryPane.nui", "buySellPane.nui"]
                        .iter()
                        .any(|p| self.ui.is_open(p));
                rollover::world_hover(
                    &h,
                    self.ui.cursor(),
                    self.game_size,
                    view,
                    icons_shown,
                    &mut self.highlighted,
                    &mut self.world_pick,
                )
            }
            Some(h) => {
                let mut none = self.highlighted.take();
                rollover::clear_highlight(&h, &mut none);
                self.world_pick = Default::default();
                vtm_game::ui::WorldHover::Skip
            }
            None => {
                self.world_pick = Default::default();
                vtm_game::ui::WorldHover::Skip
            }
        };
        if log::log_enabled!(target: "vtm::rollover", log::Level::Debug) {
            let kind = match &hover {
                vtm_game::ui::WorldHover::Skip => "skip".to_string(),
                vtm_game::ui::WorldHover::Nothing => "nothing".to_string(),
                vtm_game::ui::WorldHover::EffectIcon(_) => "icon".to_string(),
                vtm_game::ui::WorldHover::Target(t) => format!("target {}", t.key),
            };
            log::debug!(target: "vtm::rollover", "rollover t={} kind={kind} pane={:?}", self.link.borrow().live.as_ref().map_or(0, |h| h.st().t), self.ui.cursor_pane());
        }
        self.ui.world_hover(hover);
    }

    /// What the player's world input of the next game frame needs (`crate::live::clicks`, `hud` §13.6): whether
    /// presses reach the world (the game view runs, no pane holds the cursor after this UI update, no screen covers
    /// the game; the follow camera is tested by the input itself), the rollover's target, the blocking-thing refusal,
    /// a dismissable effect icon, the cursor and the view.
    fn publish_click_context(&mut self, ctx: &Ctx) {
        let live = self.link.borrow().live.clone();
        let Some(h) = live else { return };
        let playing = ctx.mode == Mode::Game
            && self.no_cursor_pane
            && !self.covers_game()
            && self.ui.mode() == vtm_game::ui::Mode::Play;
        let context = playing.then(|| crate::live::clicks::ClickContext {
            target: self.world_pick.target,
            blocked: self.world_pick.blocked,
            effect_icon: self.world_pick.effect_icon,
            cursor: self.ui.cursor(),
            size: self.game_size,
            view: self.world_view(),
            repeat_attack: self
                .ui
                .host
                .game_options()
                .get("RepeatAttack")
                .unwrap_or(true),
            devmode: ctx.options.debug_keys,
        });
        h.st().sys.input.context = context;
    }

    /// The status bar's portraits of this frame: refreshed when the bar opens or the party
    /// changes, bars following their values otherwise, written into the pane.
    fn update_hud(&mut self) {
        let open = self.ui.is_open(self.ui.status_bar_file());
        let opened = open && !self.hud_was_open;
        self.hud_was_open = open;
        if !open {
            return;
        }
        let Some(members) = self.hud_members() else {
            return;
        };
        self.hud.observe(&members, opened);
        // `hud` rev 19 §7: a status bar built again in the other art at a scene begin shows no radio
        // checked until the next refresh: a stance key, a radio click, a change of the controlled member, a member
        // made active or inactive, the regroup button.
        if std::mem::take(&mut self.ui.art_changed) {
            self.hud.radios_blank = true;
            self.radios_members = None;
        }
        let refresh_key = std::mem::take(&mut self.link.borrow_mut().radios_refresh);
        if std::mem::take(&mut self.radios_clicked) || refresh_key {
            self.hud.radios_blank = false;
        }
        // The controlled member's indicator and the stance radios from the party system.
        let party = self.link.borrow().live.as_ref().and_then(|h| h.rpg());
        match party {
            Some(rpg) if !rpg.party.members().is_empty() => {
                let cur = rpg.party.current();
                if self.hud.radios_blank {
                    let now = (cur, rpg.party.members().to_vec());
                    match &self.radios_members {
                        Some(before) if *before != now => self.hud.radios_blank = false,
                        Some(_) => {}
                        None => self.radios_members = Some(now),
                    }
                }
                self.hud.controlled = rpg.party.slot_of(cur);
                use vtm_game::ai::Stance as S;
                use vtm_game::ui::hud::Stance as H;
                self.hud.stance = Some(match rpg.party.stance(cur) {
                    S::Attack => H::Attack,
                    S::Neutral => H::Neutral,
                    S::Defend => H::Defense,
                });
            }
            _ => self.hud.controlled = (!members.is_empty()).then_some(0),
        }
        if let Some(p) = self.ui.pane_mut(self.ui.status_bar_file()) {
            self.hud.apply(p);
        }
        self.update_hud_slots(opened);
    }

    /// The feeding bar and the blood drain loops, every frame in the UI update
    /// with a viewer (the controlled character, which the camera and the input follow): when the viewer does not feed
    /// the pane closes and its loop stops; when it feeds on an actor or player the pane opens, placed by this update
    /// at layout (2, 131) while the status bar is open (just above its main art) and (2, 4) otherwise (`menus`
    /// rev 16 §2.1), its bar shows the victim's blood B out of its blood pool P as they are (not rounded: the fill is
    /// trunc(B / P × 107) columns, rev 16 "Fill", `feed_bar_place.tsv`) and the loop follows the victim's blood
    /// fraction.
    fn update_feed_bar(&mut self, ctx: &mut Ctx) {
        use vtm_game::rpg::disciplines::rules::stat;
        use vtm_game::rpg::disciplines::world::DisciplineWorld;
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let viewer = rpg.party.current();
        if viewer == 0 {
            return;
        }
        let Some(feed) = rpg.disc.feed_of(viewer) else {
            // Point 1: not feeding.
            if self.ui.is_open(FEED_BAR) {
                self.ui.close(FEED_BAR);
                let ev = self.ui.take_events();
                self.dispatch(ctx, ev);
            }
            if let Some((_, inst)) = self.feed_loop.take() {
                self.sound
                    .borrow_mut()
                    .stop_instance(ctx.events, ctx.t, inst);
            }
            return;
        };
        // Point 2: a victim that is not there, or not an actor or player, changes nothing this frame.
        let v = feed.victim;
        if v == 0 || !h.exists(v) || !h.is_actor(v) {
            return;
        }
        let (blood, pool) = (h.stat(v, stat::BLOOD), h.stat(v, stat::BLOOD_POOL));
        if !self.ui.is_open(FEED_BAR) {
            self.ui.open(FEED_BAR);
            let ev = self.ui.take_events();
            self.dispatch(ctx, ev);
        }
        let hud_open = self.ui.is_open(self.ui.status_bar_file());
        if let Some(p) = self.ui.pane_mut(FEED_BAR) {
            p.pos = feed_bar_pos(hud_open);
            if let Some(e) = p.find(FEED_PROGRESS) {
                p.elems[e].progress = (f64::from(blood), 0.0, f64::from(pool));
            }
        }
        let want = drain_loop(blood / pool);
        if self.feed_loop.is_none_or(|(name, _)| name != want) {
            let mut snd = self.sound.borrow_mut();
            if let Some((_, inst)) = self.feed_loop.take() {
                snd.stop_instance(ctx.events, ctx.t, inst);
            }
            // A 2-D loop, volume 1, centred; a start that fails is tried again in the next frame.
            self.feed_loop = snd
                .request_2d(ctx.events, ctx.t, want, 1.0, 0)
                .map(|inst| (want, inst));
        }
    }

    /// The status bar's discipline hot slots and current slot: the controlled member's pictures,
    /// redrawn when the bar opens, the controlled member changes, it selects a discipline, or the advancement screen
    /// changes its disciplines; a script's `SetActorDisciplineSlot` alone leaves the old pictures.
    fn update_hud_slots(&mut self, opened: bool) {
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let cur = vtm_game::services::misc::Party::current_player(&h);
        let (dirty, changed) = {
            let mut l = self.link.borrow_mut();
            (
                std::mem::take(&mut l.hud_slots_dirty),
                std::mem::take(&mut l.panes_changed),
            )
        };
        self.panes_changed_now = changed;
        let advancing = rpg.party.advancing().is_some();
        let refresh = opened
            || dirty
            || (changed && advancing)
            || self.hud_slots.as_ref().map(|s| s.0) != Some(cur);
        if refresh {
            let (slots, current) = h.hud_discipline_slots(cur);
            self.hud_slots = Some((cur, slots, current));
            self.hud_slot_names = h.hud_slot_names(cur);
        }
        let Some((_, slots, current)) = self.hud_slots.clone() else {
            return;
        };
        let Some(p) = self.ui.pane_mut(self.ui.status_bar_file()) else {
            return;
        };
        let picture = |image: &Option<String>| {
            image
                .iter()
                .map(|i| vtm_game::ui::Picture {
                    image: i.clone().into_bytes(),
                    x: 0,
                    y: 0,
                    crop: None,
                })
                .collect::<Vec<_>>()
        };
        for (q, img) in slots.iter().enumerate() {
            if let Some(e) = p.find(&format!("sbdiscipline{q}")) {
                p.elems[e].pictures = picture(img);
            }
        }
        if let Some(e) = p.find("sbcurrentdiscipline") {
            p.elems[e].pictures = picture(&current);
        }
    }

    /// The active-effect icons of the controlled member: in start order per row, row 0 from x = 609
    /// leftwards in steps of 31, row 1 36 higher; blinking in the last 5 s of a timed effect by the frame clock; none
    /// while the discipline or inventory pane or a shop is open or a conversation runs.
    fn update_effect_icons(&mut self, now_ms: i64) {
        self.ui.icons.clear();
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let cur = vtm_game::services::misc::Party::current_player(&h);
        let hidden = cur == 0
            || self.ui.is_open("disciplinePane.nui")
            || self.ui.is_open("inventoryPane.nui")
            || self.ui.is_open("buySellPane.nui")
            || self.ui.host.conversation_running();
        if hidden || h.st().running.is_none() {
            return;
        }
        let bar = self.ui.is_open(self.ui.status_bar_file());
        let mut count = [0usize; 2];
        for (icon, row, flags, left) in h.effect_icons(cur, now_ms) {
            let r = usize::from(row >= 1);
            let (x, y) = vtm_game::ui::hud::icon_place(r as u8, count[r], bar);
            count[r] += 1;
            self.ui.icons.push(vtm_game::ui::IconDraw {
                image: icon.into_bytes(),
                x,
                y,
                w: 27,
                h: 32,
                alpha: vtm_game::ui::hud::icon_alpha(now_ms, left, flags),
            });
        }
    }

    /// The quest pane's rows: while the pane is open, row n's text box
    /// `questText<n>` shows the text of its entry's key (a quest's short key, an item's name key) and its icon
    /// `questIcon<n>` the entry's icon image when bit 4 is set; unused rows are empty, without an icon. The rows always
    /// show the current log.
    fn update_journal(&mut self) {
        const PANE: &str = "questPane.nui";
        let Some(live) = self.link.borrow().live.clone() else {
            return;
        };
        // `quests chronicle` §3.4: the status-bar quest button shows its red-framed look (the `flash` image of
        // `sbQuestButton`, `menus` §5.1 "Flash") while the flash is in that phase at this tick point.
        let framed = {
            let st = live.st();
            st.sys.misc.quest.button_look(st.t) == vtm_game::rpg::quest::journal::ButtonLook::Framed
        };
        if let Some(p) = self.ui.pane_mut(self.ui.status_bar_file())
            && let Some(e) = p.find("sbquestbutton")
        {
            p.elems[e].flash_on = framed;
        }
        if !self.ui.is_open(PANE) {
            return;
        }
        let rows = {
            let st = live.st();
            vtm_game::rpg::quest::journal::rows(st.sys.misc.quest.log())
        };
        let rows = journal_texts(&rows, |k| live.string_table(k));
        let Some(p) = self.ui.pane_mut(PANE) else {
            return;
        };
        for (n, (text, icon)) in rows.into_iter().enumerate() {
            if let Some(e) = p.find(&format!(
                "{}{n}",
                vtm_game::rpg::quest::journal::QUEST_TEXT_PREFIX
            )) {
                let lines: Vec<Vec<u8>> = text.into_iter().collect();
                if p.elems[e]
                    .text
                    .lines
                    .iter()
                    .map(|l| &l.text)
                    .ne(lines.iter())
                {
                    p.set_lines(e, &lines);
                }
            }
            if let Some(e) = p.find(&format!(
                "{}{n}",
                vtm_game::rpg::quest::journal::QUEST_ICON_PREFIX
            )) {
                p.elems[e].pictures = icon
                    .into_iter()
                    .map(|image| vtm_game::ui::Picture {
                        image,
                        x: 0,
                        y: 0,
                        crop: None,
                    })
                    .collect();
            }
        }
    }

    /// The status bar's message log (natives_codex §17.1) into its text box `sbTextbox`: new lines are added at the
    /// bottom (the box keeps its `maxitems` newest), an emptied log empties the box.
    fn update_message_log(&mut self) {
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let log = h.st().sys.codex.log.clone();
        if log == self.log_shown {
            return;
        }
        let Some(p) = self.ui.pane_mut(self.ui.status_bar_file()) else {
            return;
        };
        let Some(e) = p.find("sbtextbox") else { return };
        // The lines shown are the log's older lines when the log only grew (its oldest lines may have dropped).
        let shown = &self.log_shown;
        let grown = (0..=shown.len()).find(|&k| {
            let rest = &shown[k..];
            rest.len() <= log.len() && log[..rest.len()] == *rest
        });
        let new: &[(Vec<u8>, Option<u32>)] = match grown {
            Some(k) if k < shown.len() => &log[shown.len() - k..],
            _ => {
                p.set_lines(e, &[]);
                &log
            }
        };
        let default = p.text_color(e);
        for (text, color) in new {
            let c = color.map_or(default, |c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
            p.add_line(e, text, c);
        }
        self.log_shown = log;
    }

    /// The live state and the controlled character (the inventory panes show its items).
    fn items_actor(&self) -> Option<(crate::live::Handle, i32)> {
        let h = self.link.borrow().live.clone()?;
        let a = vtm_game::services::misc::Party::current_player(&h);
        (a != 0).then_some((h, a))
    }

    /// The virtual-screen top-left corner of an element of an open pane (the element spans the virtual rows
    /// `479 − pane y − element y − height` … `479 − pane y − element y`, as [`vtm_game::ui::Pane::centre`] reads them).
    fn element_top_left(&self, file: &str, element: &str) -> Option<(f32, f32)> {
        let p = self.ui.pane(file).filter(|p| p.open)?;
        let e = p.find(element)?;
        let r = p.elems[e].rect();
        Some(((p.pos.0 + r.x) as f32, (479 - p.pos.1 - r.y - r.h) as f32))
    }

    /// The height of an element of an open pane, in pixels.
    fn element_height(&self, file: &str, element: &str) -> Option<f32> {
        let p = self.ui.pane(file).filter(|p| p.open)?;
        let e = p.find(element)?;
        Some(p.elems[e].rect().h as f32)
    }

    /// The centre of an item's icon in the inventory panes (a grid cell rectangle or its worn slot).
    fn icon_point(&self, owner: i32, item: crate::hooks::ItemSel<'_>) -> Option<(f32, f32)> {
        use vtm_game::rpg::items::Place;
        let h = self.link.borrow().live.clone()?;
        let rpg = h.rpg()?;
        let items = &rpg.items;
        let id = match item {
            crate::hooks::ItemSel::Thing(g) => g,
            crate::hooks::ItemSel::Template(t) => {
                let mut v: Vec<(u8, u8, usize, i32)> = items
                    .inventory(owner)
                    .into_iter()
                    .filter_map(|g| {
                        let it = items.item(g)?;
                        if !it.template.name.eq_ignore_ascii_case(t.as_bytes()) {
                            return None;
                        }
                        match it.place {
                            Place::Grid { loc, cell, .. } => {
                                let k = ITEM_GRIDS.iter().position(|x| x.2 == loc)?;
                                Some((cell.1, cell.0, k, g))
                            }
                            _ => None,
                        }
                    })
                    .collect();
                v.sort_by_key(|&(r, c, k, _)| (k, r, c));
                v.first()?.3
            }
        };
        let it = items.item(id)?;
        match it.place {
            Place::Grid {
                owner: o,
                loc,
                cell,
            } if o == owner => {
                let (file, el, _) = ITEM_GRIDS.iter().find(|x| x.2 == loc)?;
                let (x0, y0) = self.element_top_left(file, el)?;
                let grid_h = self.element_height(file, el)?;
                let (w, hgt) = it.template.cells();
                // `items` rev 14 §3.1: row 0 is the grid's bottom row, the cell the icon's lower-left one.
                Some((
                    x0 + CELL_PX.0 * (f32::from(cell.0) + f32::from(w) / 2.0),
                    y0 + grid_h - CELL_PX.1 * (f32::from(cell.1) + f32::from(hgt) / 2.0),
                ))
            }
            Place::Worn { owner: o, slot } if o == owner => {
                let (el, _) = WORN_SLOTS.iter().find(|x| x.1 == slot)?;
                self.ui
                    .element_centre("inventoryPane.nui", el)
                    .map(|(x, y)| (x as f32, y as f32))
            }
            _ => None,
        }
    }

    /// The centre of the topmost list line that is fully visible in the list's box (scenario format §6.4).
    fn first_visible_line(&self, file: &str, element: &str) -> Option<(i32, i32)> {
        let p = self.ui.pane(file).filter(|p| p.open)?;
        let e = p.find(element)?;
        let el = &p.elems[e];
        let placed = el.text.layout(el.geom(), &el.metrics);
        let r = el.rect();
        let (top, bottom) = (479 - p.pos.1 - r.y - r.h, 479 - p.pos.1 - r.y);
        let mut best: Option<(i32, (i32, i32))> = None;
        for (k, pl) in placed.iter().enumerate() {
            let Some(c) = self.ui.list_line_centre(file, element, k) else {
                continue;
            };
            let (lt, lb) = (c.1 - pl.height / 2, c.1 - pl.height / 2 + pl.height);
            if lt >= top && lb <= bottom + 1 && best.is_none_or(|(y, _)| lt < y) {
                best = Some((lt, c));
            }
        }
        best.map(|(_, c)| c)
    }

    /// The left press on a worn slot of [`Menus::input_step`]: whether it was carried out.
    fn worn_slot_press_in_input(&mut self, ctx: &mut Ctx) -> bool {
        use vtm_game::rpg::items::world::Target as Drop;
        let pressed = ctx
            .input
            .mouse_events()
            .any(|e| matches!(e.kind, MouseEventKind::Button(MouseButton::Left, true)));
        // `hud` rev 21 §13.4 point 5: the press is delivered to the previous frame's hover element
        // also when the cursor moves in this frame.
        if !pressed || !self.ui.is_open("inventoryPane.nui") {
            return false;
        }
        if self.ui.is_open("inputBox.nui") && self.dropcash {
            return false;
        }
        let Some(slot) = self.ui.hover().and_then(|(stem, name)| {
            (stem == "inventorypane")
                .then(|| WORN_SLOTS.iter().find(|(el, _)| name == *el).map(|x| x.1))
                .flatten()
        }) else {
            return false;
        };
        let Some((h, actor)) = self.items_actor() else {
            return false;
        };
        let Some(rpg) = h.rpg() else { return false };
        let items = &rpg.items;
        if items.hand(actor).is_some() {
            items.pane_place(actor, Drop::Slot(slot));
        } else if let Some(item) = worn_item(items, actor, slot) {
            items.pane_pick(actor, item);
        } else {
            return false;
        }
        self.link.borrow_mut().dirty = true;
        self.ui.rerun_hover_rollover_in_input();
        true
    }

    /// The inventory and trade panes' clicks of this frame, on the element under the
    /// cursor; refusals flash the negative cursor.
    fn item_clicks(&mut self, left: bool, released: bool, right: bool, now_ms: u64) {
        use vtm_game::rpg::items::world::Target as Drop;
        // `menus` §8 "Activation": the trade screen's Buy and Sell buttons act on the release, when the button
        // pressed is still the hover element (O `c1/c1_haven_newyork` t = 765: the sale at the release).
        if released && let Some(pressed) = self.trade_pressed.take() {
            let hover = self.ui.hover().map(|(p, e)| (p.to_string(), e.to_string()));
            if let Some((h, _)) = self.items_actor()
                && let Some(rpg) = h.rpg()
                && rpg.items.trade_open()
                && self.ui.is_open("inventoryPane.nui")
                && hover.is_some_and(|(stem, name)| stem == "buysellpane" && name == pressed)
            {
                match pressed.as_str() {
                    "bsbuybutton" => {
                        if rpg.items.trade_buy() {
                            self.trade_bought = true;
                        }
                    }
                    "bssellbutton" => {
                        rpg.items.trade_sell();
                    }
                    _ => {}
                }
            }
        }
        if left {
            self.trade_pressed = None;
        }
        if !(left || right) {
            self.flash.cursor_update(now_ms);
            return;
        }
        let Some((h, actor)) = self.items_actor() else {
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let items = &rpg.items;
        let hover = self.ui.hover().map(|(p, e)| (p.to_string(), e.to_string()));
        // `hud` rev 14 §13.4 point 5: what the press changed under the cursor.
        let (mut icons_changed, mut worn_press) = (false, false);
        if self.ui.is_open("inputBox.nui") && self.dropcash {
            self.flash.cursor_update(now_ms);
            return;
        }
        // `items` §5: the belt is the status bar's quick-use row, shown without the inventory pane; a right click on
        // one of its icons uses the item (as the keys F1 … F5 do). Rev 19: whatever is on the cursor (it stays
        // there); refused only while the trade screen is open.
        if !self.ui.is_open("inventoryPane.nui")
            && right
            && let Some((stem, name)) = hover.as_ref()
            && matches!(stem.as_str(), "statusbarsp" | "statusbarmp")
            && name == "sbquickuse"
            && !items.trade_open()
            && let Some(origin) = self.element_top_left(self.ui.status_bar_file(), "sbquickuse")
        {
            let point = (self.cursor.0 - origin.0, self.cursor.1 - origin.1);
            if let Some(item) = grid_item_at(items, actor, vtm_game::rpg::items::Loc::Belt, point)
                && !h.cast_on_item(actor, item)
            {
                items.pane_use(actor, item);
            }
        } else if let Some((stem, name)) = hover
            && self.ui.is_open("inventoryPane.nui")
        {
            if stem == "buysellpane" && left && items.trade_open() {
                match name.as_str() {
                    "bsstorelist" => {
                        let line = self.ui.pane("buySellPane.nui").and_then(|p| {
                            let e = p.find("bsstorelist")?;
                            p.elems[e].text.selected
                        });
                        if let Some(line) = line {
                            items.trade_click_line(line);
                        }
                    }
                    "bsbuybutton" | "bssellbutton" => {
                        self.trade_pressed = Some(name.clone());
                    }
                    "bsdonebutton" => {
                        // The screen closes in the next frame (O `shop_ui` t 199 / 200); the trade ends when its
                        // pane has closed.
                        self.done_clicked = true;
                    }
                    _ => {}
                }
            } else if let Some((file, el, loc)) = ITEM_GRIDS
                .iter()
                .find(|(f, el, _)| stem == vtm_game::ui::pane::stem_of(f) && name == *el)
                && let Some(origin) = self.element_top_left(file, el)
                && let Some(grid_h) = self.element_height(file, el)
            {
                let point = (self.cursor.0 - origin.0, self.cursor.1 - origin.1);
                // `items` rev 14 §11: the cursor point from the grid's lower-left corner, y up.
                let up = (point.0, grid_h - point.1);
                if items.hand(actor).is_some() {
                    if left {
                        match items.pane_cell(actor, up, CELL_PX, self.flash.current()) {
                            Some(cell) => {
                                items.pane_place(actor, Drop::Cell(*loc, cell));
                                icons_changed = true;
                            }
                            None => vtm_game::rpg::items::ItemHost::negative(&items.host),
                        }
                    } else if right
                        && *loc != vtm_game::rpg::items::Loc::Vault
                        && !items.trade_open()
                        && let Some(item) = grid_item_at(items, actor, *loc, point)
                    {
                        // `items` rev 19 §5: the right click uses the item whatever is on the cursor.
                        if !h.cast_on_item(actor, item) {
                            items.pane_use(actor, item);
                        }
                    }
                } else if let Some(item) = grid_item_at(items, actor, *loc, point) {
                    if left {
                        items.pane_pick(actor, item);
                        icons_changed = true;
                    } else if right && *loc != vtm_game::rpg::items::Loc::Vault {
                        // `items` §5 rev 6: a right click on a belt icon refills the belt as the keys do.
                        if !h.cast_on_item(actor, item) {
                            items.pane_use(actor, item);
                        }
                    } else if right {
                        // `items` rev 12 §11.1: a right click on a stash item is not settled (open).
                        log::debug!("vault stash item {item}: {VAULT_RIGHT_CLICK_DEFAULT}");
                    }
                }
            } else if stem == "inventorypane"
                && let Some((_, slot)) = WORN_SLOTS.iter().find(|(el, _)| name == *el)
            {
                // A left press on a worn slot is the input step's (`Menus::input_step`, `hud` rev 21 §13.4 point 5,
                // Q2100): it is delivered there to the previous frame's hover element, so the press of the frame that
                // brings the cursor onto the slot went to the element it came from. Only a press the input step
                // leaves to the dropped-money box is made here.
                let left = left
                    && !self.early.worn_slot
                    && self.ui.is_open("inputBox.nui")
                    && self.dropcash;
                if items.hand(actor).is_some() {
                    if left {
                        items.pane_place(actor, Drop::Slot(*slot));
                        worn_press = true;
                    } else if right
                        && !items.trade_open()
                        && let Some(item) = worn_item(items, actor, *slot)
                    {
                        // `items` rev 19 §5: whatever is on the cursor.
                        if !h.cast_on_item(actor, item) {
                            items.use_item(actor, item);
                        }
                    }
                } else if let Some(item) = worn_item(items, actor, *slot) {
                    if left {
                        items.pane_pick(actor, item);
                        worn_press = true;
                    } else if right && !h.cast_on_item(actor, item) {
                        items.use_item(actor, item);
                    }
                }
            }
        }
        if std::mem::take(&mut self.link.borrow_mut().negative) {
            self.flash.refuse(now_ms);
        }
        self.flash.cursor_update(now_ms);
        // `hud` rev 14 §13.4 point 5. The original carries these presses out in the input of the frame: a press
        // on a worn slot runs the slot's rollover again at once (its fade first advanced in this frame); a pack icon
        // picked up or dropped is a hover change that this frame's UI update sees (first advanced in the next frame).
        if worn_press {
            self.ui.rerun_hover_rollover();
        } else if icons_changed {
            self.ui.compare_hover_again();
        }
    }

    /// The inventory pane's gold button and its input box: the button opens the input box
    /// `UI_INV_DROPCASH` when there is money (with none it does nothing); OK with a positive integer not above the
    /// money drops that much beside the character, Cancel closes the box. Whether the click was one of these.
    ///
    /// Both act on the button's release (as the input box of the save dialog, `menus` §10.5.1; O `m6/items_probe`:
    /// the box opens at t 490 and the money item is made at t 501, the release frames of the two clicks), before the
    /// frame's pane events are dispatched.
    fn dropcash_clicks(&mut self, released: bool) -> bool {
        if self.dropcash && !self.ui.is_open("inputBox.nui") {
            self.dropcash = false;
        }
        if !released {
            return false;
        }
        let Some((h, actor)) = self.items_actor() else {
            return false;
        };
        let Some((stem, name)) = self.ui.hover().map(|(p, e)| (p.to_string(), e.to_string()))
        else {
            return false;
        };
        let Some(rpg) = h.rpg() else { return false };
        match (stem.as_str(), name.as_str()) {
            ("inputbox", "ibokbutton" | "ibcancelbutton") if self.dropcash => {
                let text = self
                    .ui
                    .pane("inputBox.nui")
                    .and_then(|p| p.find("ibedit").map(|e| p.elems[e].edit.text.clone()))
                    .unwrap_or_default();
                self.ui.close("inputBox.nui");
                self.dropcash = false;
                if name == "ibokbutton"
                    && let Some(n) = std::str::from_utf8(&text)
                        .ok()
                        .and_then(|t| t.trim().parse::<i32>().ok())
                {
                    rpg.items.drop_money(actor, n);
                }
                self.link.borrow_mut().dirty = true;
                true
            }
            // `hud` rev 8 §21.4: the gold button is disabled while the trade or vault screen is open.
            ("inventorypane", "invgoldbutton")
                if !self.dropcash
                    && rpg.items.trade_view().is_none()
                    && !self.ui.is_open(crate::live::seq::VAULT_PANE)
                    && rpg.items.hand(actor).is_none() =>
            {
                if rpg.items.money() <= 0 || !self.ui.open("inputBox.nui") {
                    return true;
                }
                let title = h
                    .string_table(b"UI_INV_DROPCASH")
                    .unwrap_or_else(|| b"UI_INV_DROPCASH".to_vec());
                if let Some(p) = self.ui.pane_mut("inputBox.nui") {
                    if let Some(e) = p.find("ibtitle") {
                        p.set_lines(e, &[title]);
                    }
                    if let Some(e) = p.find("ibedit") {
                        p.elems[e].edit.text.clear();
                        p.elems[e].edit.limit = 9;
                    }
                }
                self.dropcash = true;
                true
            }
            _ => false,
        }
    }

    /// The status bar's party controls: the regroup button (right click or Shift: the
    /// follow flags are cleared), the follow check boxes `statusParty<k>`, the stance radios; and the portrait hotspots
    /// `statusHotspot<k>`: left and right, handled in that
    /// order. A refusal of this frame starts the negative flash.
    fn party_clicks(&mut self, left: bool, right: bool, shift: bool, now_ms: u64) {
        if !(left || right) {
            return;
        }
        let Some((stem, name)) = self.ui.hover().map(|(p, e)| (p.to_string(), e.to_string()))
        else {
            return;
        };
        if stem != "statusbarsp" && stem != "statusbarmp" {
            return;
        }
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let Some(rpg) = h.rpg() else {
            return;
        };
        use vtm_game::ai::Stance as S;
        if matches!(
            name.as_str(),
            "sbregroupbutton" | "sbattackradio" | "sbneutralradio" | "sbdefenseradio"
        ) {
            self.radios_clicked = true;
        }
        match name.as_str() {
            "sbregroupbutton" => rpg.party.regroup_click(right, shift),
            "sbattackradio" if left => rpg.party.stance_button(S::Attack, shift),
            "sbneutralradio" if left => rpg.party.stance_button(S::Neutral, shift),
            "sbdefenseradio" if left => rpg.party.stance_button(S::Defend, shift),
            n => {
                if let Some(k) = n
                    .strip_prefix("statushotspot")
                    .and_then(|k| k.parse::<usize>().ok())
                {
                    // `hud` §3.4: a left click on a portrait's hotspot makes that member the controlled member,
                    // without a sound (O `m6/hud_probe` `scn_hotspot2`); its selection shell is drawn from the press
                    // frame. With an item on the cursor it hands the item over;
                    // a right click casts a TARGET HEAD discipline on the member.
                    if left {
                        h.portrait_press(k, false);
                    }
                    if right {
                        h.portrait_press(k, true);
                    }
                } else if !left {
                    return;
                } else if let Some(k) = n.strip_prefix("statusparty").and_then(|k| k.parse().ok()) {
                    rpg.party.follow_box(k);
                }
            }
        }
        if std::mem::take(&mut self.link.borrow_mut().negative) {
            self.flash.refuse(now_ms);
        }
        self.link.borrow_mut().dirty = true;
    }

    /// The fillings of the character pane since the last frame, open
    /// or closed: the location start (for the controlled character, once the game screen is up), the opening (for the
    /// player the pane shows), and the events the game queued (a change of the controlled character in play or map
    /// mode, the advancement screen, a rank-up, the death of the current player, `SetPlayerName`, `SetActorClan`).
    /// Their lasting effect is the clan box: a filling for a human (actor type 2) or clanless player hides it and its
    /// image for good; one for a clan member selects that clan's image while the box is shown. A filling for the player
    /// the open pane shows writes its damage field anew (rev 7). Returns whether the shown player was filled.
    fn character_pane_fillings(&mut self, char_open: bool) -> bool {
        let Some(h) = self.link.borrow().live.clone() else {
            return false;
        };
        let mut fills = std::mem::take(&mut self.link.borrow_mut().char_fills);
        let Some(rpg) = h.rpg() else { return false };
        if self.char_fill_at_start {
            let c = rpg.party.current();
            if c != 0 {
                fills.insert(0, c);
                self.char_fill_at_start = false;
            }
        }
        let shown = rpg.party.pane_player();
        if char_open
            && !self.char_was_open
            && let Some(p) = shown
        {
            fills.push(p);
        }
        self.char_was_open = char_open;
        use vtm_game::services::actor::{ActorRecord, IntField};
        let mut shown_filled = false;
        for p in fills {
            shown_filled |= char_open && Some(p) == shown;
            let human = ActorRecord::int_field(&h, p, IntField::Type) == 2;
            let clan = h.pane_inputs(p).clan;
            let Some(pane) = self.ui.pane_mut("characterPane.nui") else {
                continue;
            };
            let Some(e) = pane.find("charclanbox") else {
                continue;
            };
            let el = &mut pane.elems[e];
            match clan.filter(|_| !human) {
                None => {
                    el.hidden = true;
                    el.pictures.clear();
                }
                Some((_, icon)) if !el.hidden => {
                    el.pictures = (!icon.is_empty())
                        .then(|| vtm_game::ui::Picture {
                            image: icon.into_bytes(),
                            x: 0,
                            y: 0,
                            crop: None,
                        })
                        .into_iter()
                        .collect();
                }
                Some(_) => {}
            }
        }
        shown_filled
    }

    /// The character pane's and the discipline pane's values for the player they show:
    /// texts, bars, shown and hidden elements, the clan icon, the "+" buttons of the advancement screen; the discipline
    /// pane's tabs (checked: the current one; the group's tab icon), group name, slots (icon, display name) and "+"
    /// buttons.
    fn update_party_panes(&mut self) {
        use vtm_game::rpg::party::{Control, PaneValue};
        let char_open = self.ui.is_open("characterPane.nui");
        let disc_open = self.ui.is_open("disciplinePane.nui");
        if !disc_open {
            self.disc_filled = None;
        }
        // `party` rev 10 §6.3: the pane is filled at its events only, open or closed.
        let shown_filled = self.character_pane_fillings(char_open);
        if !char_open {
            self.char_damage.reset();
        }
        if !char_open && !disc_open {
            return;
        }
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let Some(player) = rpg.party.pane_player() else {
            return;
        };
        let advancing = rpg.party.advancing().is_some();
        if char_open {
            let mut inputs = h.pane_inputs(player);
            // `party` §6.3 rev 7: the damage field is written when the pane is filled for a player (its own
            // weapon) and whenever the controlled character's weapon changes (whatever player the pane shows); a
            // weapon change of any other character leaves it as it was.
            // A purchase, a reset or the next member refills the pane: the field shows the shown
            // player's own weapon again.
            if self.panes_changed_now || shown_filled {
                self.char_damage.refill();
            }
            let ctrl = rpg.party.current();
            let state = (ctrl != 0).then(|| h.weapon_state(ctrl));
            (inputs.damage, inputs.damage_type) =
                self.char_damage
                    .update(player, (inputs.damage, inputs.damage_type), ctrl, state);
            let values = rpg.party.character_pane(player, &inputs);
            let buttons = if advancing {
                rpg.party.stat_buttons(player)
            } else {
                Vec::new()
            };
            if let Some(p) = self.ui.pane_mut("characterPane.nui") {
                for (name, v) in values {
                    let Some(e) = p.find(&name) else { continue };
                    match v {
                        PaneValue::Text(t) => set_text(p, e, t.into_bytes()),
                        PaneValue::Bar { value, max } => {
                            let el = &mut p.elems[e];
                            el.hidden = false;
                            el.progress = (
                                f64::from((value * 1000.0).round()),
                                0.0,
                                f64::from((max * 1000.0).round()),
                            );
                        }
                        PaneValue::Shown(on) => p.elems[e].hidden = !on,
                        // `party` §6.3 rev 6: the slice image `<sliceprefix><k>` of the element, bottom-left at
                        // the element's corner, keyed over what lies below.
                        PaneValue::Slice(k) => {
                            let image = p.elems[e].def.slices.get(usize::from(k)).cloned();
                            p.elems[e].pictures = image
                                .into_iter()
                                .map(|image| vtm_game::ui::Picture {
                                    image,
                                    x: 0,
                                    y: 0,
                                    crop: None,
                                })
                                .collect();
                        }
                        PaneValue::Image(name) => {
                            p.elems[e].pictures = vec![vtm_game::ui::Picture {
                                image: crate::live::party::with_tga(&name).into_bytes(),
                                x: 0,
                                y: 0,
                                crop: None,
                            }];
                        }
                    }
                }
                // `party` rev 8 §6.3: once a filling for a human or clanless player has hidden the box, a clan
                // member's filling selects its image without showing it; the hidden box keeps the image it had when
                // it was hidden (none after the human Christof).
                if let Some(e) = p.find("charclanbox")
                    && p.elems[e].hidden
                {
                    p.elems[e].pictures.clear();
                } else if let Some(e) = p.find("charclanbox") {
                    p.elems[e].pictures = inputs
                        .clan
                        .iter()
                        .filter(|(_, icon)| !icon.is_empty())
                        .map(|(_, icon)| vtm_game::ui::Picture {
                            image: icon.clone().into_bytes(),
                            x: 0,
                            y: 0,
                            crop: None,
                        })
                        .collect();
                }
                for e in 0..p.elems.len() {
                    if !p.elems[e].name.starts_with("adv") {
                        continue;
                    }
                    let shown = matches!(Control::of_element(&p.elems[e].name),
                        Some(Control::Stat(s)) if buttons.contains(&s));
                    p.elems[e].hidden = !shown;
                }
            }
        }
        if disc_open {
            // `hud` §15.2 rev 3: a filling of the open pane (it opened, shows another player, or the advancement
            // screen changed it) lists the player's new instances, newest first: each requests `NEWDISCIPLINE` and adds
            // `RPG_DISCIPLINELEARNED` in yellow with the group's display name.
            let fill = self.disc_filled != Some(player) || self.panes_changed_now;
            self.disc_filled = Some(player);
            if fill {
                for group in h.take_new_disciplines(player) {
                    h.ui_nag_sound("NEWDISCIPLINE");
                    let text = h
                        .string_table(b"RPG_DISCIPLINELEARNED")
                        .map(|t| String::from_utf8_lossy(&t).into_owned())
                        .unwrap_or_else(|| "RPG_DISCIPLINELEARNED".to_owned())
                        .replacen("%d", &h.display_text(&group), 1);
                    let [r, g, b] = vtm_game::ui::hud::line_colour("RPG_DISCIPLINELEARNED")
                        .unwrap_or(vtm_game::ui::hud::LOG_BOX_COLOUR);
                    h.log_print(
                        text.as_bytes(),
                        Some(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
                    );
                }
            }
            let tabs = rpg.party.visible_tabs();
            let all_tabs = rpg.party.pane_tabs();
            let st = rpg.party.pane_state();
            let slots = rpg.party.pane_slots();
            let group = all_tabs
                .get(st.tab.min(all_tabs.len().saturating_sub(1)))
                .cloned();
            let tab_icons: Vec<Option<String>> = tabs.iter().map(|g| h.group_icon(g)).collect();
            // `discipline pane` §2 point 1: outside the advancement screen a pane slot shows the ringed
            // `<icon>_R` image for the controlled member's current discipline, as a hot slot does.
            let current = (!advancing)
                .then(|| h.current_discipline_name(player))
                .flatten();
            let shown: Vec<Option<(String, Option<String>)>> = (0..5)
                .map(|n| {
                    slots.get(st.first_slot + n).map(|(d, _)| {
                        let ringed = current.as_ref().is_some_and(|c| c.eq_ignore_ascii_case(d));
                        (
                            h.display_text(d),
                            h.discipline_icon(d).map(|i| {
                                crate::live::party::with_tga(&vtm_game::ui::hud::hot_slot_image(
                                    &i, ringed,
                                ))
                            }),
                        )
                    })
                })
                .collect();
            let levels: Vec<Option<i32>> = (0..5)
                .map(|n| slots.get(st.first_slot + n).map(|(_, l)| *l))
                .collect();
            let group_text = group.as_deref().map(|g| h.display_text(g));
            let Some(p) = self.ui.pane_mut("disciplinePane.nui") else {
                return;
            };
            let pic = |i: &Option<String>| {
                i.iter()
                    .map(|i| vtm_game::ui::Picture {
                        image: i.clone().into_bytes(),
                        x: 0,
                        y: 0,
                        crop: None,
                    })
                    .collect::<Vec<_>>()
            };
            for k in 0..5 {
                if let Some(e) = p.find(&format!("disctab{k}")) {
                    p.elems[e].hidden = k >= tabs.len();
                    p.elems[e].checked = k < tabs.len() && st.first_tab + k == st.tab;
                }
                if let Some(e) = p.find(&format!("disctabicon{k}")) {
                    p.elems[e].pictures = pic(&tab_icons.get(k).cloned().flatten());
                }
            }
            // The scroll buttons are greyed when they cannot scroll (O: `advance`, four tabs and four slots).
            for (el, off) in [
                ("disctabscroll1", st.first_tab == 0),
                ("disctabscroll2", st.first_tab + 5 >= all_tabs.len()),
                ("discscroll1", st.first_slot == 0),
                ("discscroll2", st.first_slot + 5 >= slots.len()),
            ] {
                if let Some(e) = p.find(el) {
                    p.elems[e].disabled = off;
                }
            }
            if let Some(e) = p.find("discgroupname") {
                set_text(p, e, group_text.unwrap_or_default().into_bytes());
            }
            for (n, slot) in shown.iter().enumerate() {
                // `party` §5.2 rev 6: the level marks `discLevels<k>`, k = level + 1 (0 for an empty slot).
                if let Some(e) = p.find(&format!("slot{n}dots")) {
                    let image = vtm_game::rpg::party::discpane::marks_image(
                        levels.get(n).copied().flatten(),
                    );
                    p.elems[e].pictures = vec![vtm_game::ui::Picture {
                        image: format!("{image}.tga").into_bytes(),
                        x: 0,
                        y: 0,
                        crop: None,
                    }];
                }
                if let Some(e) = p.find(&format!("slot{n}")) {
                    p.elems[e].pictures = pic(&slot.as_ref().and_then(|s| s.1.clone()));
                }
                if let Some(e) = p.find(&format!("slot{n}text")) {
                    let text = slot.as_ref().map(|s| s.0.clone()).unwrap_or_default();
                    set_text(p, e, text.into_bytes());
                }
                if let Some(e) = p.find(&format!("advdisc{n}")) {
                    p.elems[e].hidden = !(advancing && slot.is_some());
                }
            }
        }
    }

    /// The item pictures: every item's icon in the pack grid and the belt (its top-left
    /// cell's corner), worn items in their slots, the selected offer's icon centred in the trade screen's display
    /// box; the cursor image: the negative cursor while it flashes, else the carried item's icon with its hot spot at
    /// its centre, else the default pointer.
    fn update_item_pictures(&mut self) {
        use vtm_game::rpg::items::Place;
        let Some((h, actor)) = self.items_actor() else {
            self.ui.cursor_image = None;
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let items = &rpg.items;
        let owned: Vec<_> = items
            .inventory(actor)
            .into_iter()
            .filter_map(|g| items.item(g))
            .collect();
        let icon = |t: &vtm_game::rpg::items::ItemTemplate| image_name(&t.icon);
        for (file, el, loc) in ITEM_GRIDS {
            let Some(grid_h) = self.element_height(file, el) else {
                continue;
            };
            // `items` rev 14 §3.1 "Drawing the grid": the icon under the cursor while the grid is the hover
            // element shows its `<name>_r` picture.
            let hovered = self
                .ui
                .hover()
                .filter(|&(p, e)| p == vtm_game::ui::pane::stem_of(file) && e == el)
                .and_then(|_| {
                    let origin = self.element_top_left(file, el)?;
                    let point = (self.cursor.0 - origin.0, self.cursor.1 - origin.1);
                    grid_item_at(items, actor, loc, point)
                });
            let pics: Vec<vtm_game::ui::Picture> = owned
                .iter()
                .filter_map(|it| match it.place {
                    Place::Grid { loc: l, cell, .. }
                        if l == loc && !it.template.icon.is_empty() =>
                    {
                        // `items` rev 14 §3.1: row 0 is the grid's bottom row and the cell is the
                        // icon's lower-left one; like the display box only the icon's cell-size block from the
                        // picture's lower-left corner is drawn (a 2 × 3 broadsword is 54 × 96 of a 64 × 128 picture).
                        Some(grid_icon_picture(
                            grid_h as i32,
                            cell,
                            it.template.cells(),
                            &it.template.icon,
                            hovered == Some(it.id),
                        ))
                    }
                    _ => None,
                })
                .collect();
            if let Some(p) = self.ui.pane_mut(file)
                && let Some(e) = p.find(el)
            {
                p.elems[e].pictures = pics;
            }
        }
        // `items` rev 15 §11 "Worn slots": a worn slot shows the item it holds (a TWOHANDED item in both
        // slots of its pair), its `_r` picture by the remembered choice of each slot, updated in the UI update of every
        // frame in which the pane is open (the slot under the cursor, the pair's other slot holding the same item).
        let holder = |slot: vtm_game::rpg::items::Loc| {
            owned
                .iter()
                .find(|it| it.place == Place::Worn { owner: actor, slot })
                .or_else(|| {
                    let other = slot.linked()?;
                    owned.iter().find(|it| {
                        it.place
                            == Place::Worn {
                                owner: actor,
                                slot: other,
                            }
                            && it.flags & vtm_game::rpg::items::flag::TWOHANDED != 0
                    })
                })
        };
        let slots: Vec<vtm_game::rpg::items::Loc> = WORN_SLOTS.iter().map(|&(_, l)| l).collect();
        if self.ui.is_open("inventoryPane.nui") {
            let under = self
                .ui
                .hover()
                .filter(|&(p, _)| p == "inventorypane")
                .and_then(|(_, e)| WORN_SLOTS.iter().find(|(el, _)| *el == e).map(|&(_, l)| l));
            self.worn_pictures
                .update(&slots, |s| holder(s).map(|it| it.id), under);
        }
        if let Some(p) = self.ui.pane_mut("inventoryPane.nui") {
            for (el, slot) in WORN_SLOTS {
                let Some(e) = p.find(el) else { continue };
                let size = (p.elems[e].def.size.0, p.elems[e].def.size.1);
                // The block of the icon's cell size from the picture's lower-left corner, centred in the slot,
                // opaque pixels only, as the display box.
                let hover = self.worn_pictures.shows_hover(slot);
                let pics = holder(slot)
                    .filter(|it| !it.template.icon.is_empty())
                    .map(|it| {
                        let (x, y, bw, bh) = display_box_block(size, it.template.cells());
                        vtm_game::ui::Picture {
                            image: if hover {
                                hover_icon_name(&it.template.icon)
                            } else {
                                icon(&it.template)
                            },
                            x,
                            y,
                            crop: Some((bw, bh)),
                        }
                    })
                    .into_iter()
                    .collect();
                p.elems[e].pictures = pics;
            }
        }
        let display = items
            .trade_view()
            .and_then(|v| v.display)
            .and_then(|t| vtm_game::rpg::items::ItemData::item_template(&items.data, &t));
        if let Some(p) = self.ui.pane_mut("buySellPane.nui")
            && let Some(e) = p.find("bsdisplaybox")
        {
            let (w, hgt) = (p.elems[e].def.size.0, p.elems[e].def.size.1);
            // `items` rev 13 §10 "The display box picture": the inventory icon picture (not `<icon>_r`);
            // only its lower-left block of the icon's cell size (27 × 32 per cell) is drawn, pixel for pixel and keyed,
            // at ((54 − w) / 2, (96 − h) / 2), each rounded towards zero.
            p.elems[e].pictures = display
                .filter(|t| !t.icon.is_empty())
                .map(|t| {
                    let (x, y, bw, bh) = display_box_block((w, hgt), t.cells());
                    vtm_game::ui::Picture {
                        image: image_name(&t.icon),
                        x,
                        y,
                        crop: Some((bw, bh)),
                    }
                })
                .into_iter()
                .collect();
        }
        // `hud` §13.7: the negative flash, then the carried item's icon (hot spot at its centre), then the image of
        // this frame's target (`vtm_game::ui::world_input::cursor_image`; over a friend the last image stays).
        use vtm_game::ui::world_input::{CursorChoice, cursor_image};
        let carried = items.hand(actor).and_then(|g| items.item(g));
        let choice = cursor_image(
            self.flash.current(),
            carried.is_some(),
            self.world_pick.cursor,
        );
        self.ui.cursor_image = match choice {
            CursorChoice::Negative => {
                let hot = vtm_game::rpg::items::grid::NEGATIVE_HOT_SPOT;
                Some(vtm_game::ui::CursorImage {
                    image: b"cursorNegative.tga".to_vec(),
                    hot: (hot.0 as i32, hot.1 as i32),
                    block_height: None,
                })
            }
            CursorChoice::Carried => carried.filter(|it| !it.template.icon.is_empty()).map(|it| {
                let hot = vtm_game::rpg::items::grid::icon_hot_spot(it.template.cells());
                vtm_game::ui::CursorImage {
                    image: image_name(&it.template.icon),
                    hot: (hot.0 as i32, hot.1 as i32),
                    block_height: Some(display_box_block((0, 0), it.template.cells()).3),
                }
            }),
            CursorChoice::Unchanged => self.world_cursor.clone(),
            // The default pointer is the UI's own cursor image.
            CursorChoice::Image(vtm_game::ui::world_input::CURSOR_DEFAULT) => None,
            CursorChoice::Image(name) => {
                render::r2d::cursor::hot_spot_of(name).map(|hot| vtm_game::ui::CursorImage {
                    image: name.as_bytes().to_vec(),
                    hot: hot.offset(32, 32),
                    block_height: None,
                })
            }
        };
        if !matches!(choice, CursorChoice::Negative | CursorChoice::Carried) {
            self.world_cursor = self.ui.cursor_image.clone();
        }
    }

    /// The discipline slot that is the UI's hover element, if any.
    fn disc_slot_hovered(&self) -> Option<vtm_game::ui::discpane::DiscSlot> {
        let (p, e) = self.ui.hover()?;
        vtm_game::ui::discpane::DiscSlot::of(p, e)
    }

    /// The discipline a slot shows for the controlled member `cur`: a pane slot the
    /// pane's discipline in it (outside the advancement screen the controlled member's), a hot slot the picture it
    /// was last drawn with, the current slot nothing (it is no source).
    fn disc_slot_shows(
        &self,
        h: &crate::live::Handle,
        cur: i32,
        slot: vtm_game::ui::discpane::DiscSlot,
    ) -> Option<String> {
        use vtm_game::ui::discpane::DiscSlot;
        match slot {
            DiscSlot::Pane(n) => h.rpg()?.party.visible_discipline(n),
            DiscSlot::Hot(q) => self
                .hud_slots
                .as_ref()
                .filter(|s| s.0 == cur)
                .and_then(|_| self.hud_slot_names.get(q as usize).cloned().flatten()),
            DiscSlot::Current => None,
        }
    }

    /// The discipline slots' mouse handling of a frame, after the UI's own (whose
    /// release requested the release sound): a change of the controlled member ends a carry; the movement
    /// with the button held may start a carry from the slot under the cursor (§3.1; not with an item on the cursor,
    /// not on the advancement screen); at the release a carry dropped on a hot slot assigns its quick slot, and
    /// a release on the slot of the press selects that slot's discipline with the select sound. The
    /// slots are redrawn in this frame. `held`: the left button was down before this frame; `at`: the slot the
    /// frame's press and release act on.
    fn disc_slot_mouse(&mut self, released: bool, at: Option<vtm_game::ui::discpane::DiscSlot>) {
        let Some(h) = self.link.borrow().live.clone() else {
            if released {
                self.disc_drag.release(None, true);
            }
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        let cur = vtm_game::services::misc::Party::current_player(&h);
        self.disc_drag.controlled(i64::from(cur));
        let advancing = rpg.party.advancing().is_some();
        // `discipline pane` rev 2 §3.1: the test is made once per frame after the frame's button events:
        // the frame of the press sums its whole movement, every frame with the button down sums its movement, and the
        // frame of the release sums nothing (the button is already up).
        if self.disc_drag.held() && !released && self.disc_move != (0.0, 0.0) {
            let under = self.disc_slot_hovered();
            let shows = under.and_then(|s| self.disc_slot_shows(&h, cur, s));
            let item = rpg.items.hand(cur).is_some();
            self.disc_drag.motion(
                self.disc_move,
                under.map(|s| (s, shows.as_deref())),
                item || advancing,
                i64::from(cur),
            );
        }
        if !released {
            return;
        }
        let r = self.disc_drag.release(at, advancing);
        let mut redraw = false;
        if let Some((carried, q)) = r.drop {
            let shown = self.disc_slot_shows(&h, cur, vtm_game::ui::discpane::DiscSlot::Hot(q));
            for (name, slot) in vtm_game::ui::discpane::drop_changes(shown.as_deref(), &carried, q)
            {
                rpg.disc.set_discipline_slot(cur, &name, slot);
            }
            // §4 point 4: the slots are redrawn in this frame (a click on this slot, §5 point 2, sees the new
            // picture) and the description of the element under the cursor is refreshed.
            self.hud_slot_names = h.hud_slot_names(cur);
            self.ui.rerun_hover_rollover();
            redraw = true;
        }
        if let Some(s) = r.click
            && let Some(d) = self.disc_slot_shows(&h, cur, s)
            && rpg.disc.select_named(&h, cur, &d)
        {
            redraw = true;
        }
        if redraw {
            let mut l = self.link.borrow_mut();
            l.hud_slots_dirty = true;
            l.dirty = true;
        }
    }

    /// The cursor image while a discipline is carried: the discipline's icon (the
    /// unringed one), its 27 × 32 block with the hot spot at its centre, in place of the normal image.
    fn disc_carry_cursor(&mut self) {
        let Some(c) = self.disc_drag.carry() else {
            return;
        };
        let Some(h) = self.link.borrow().live.clone() else {
            return;
        };
        let Some(icon) = h.discipline_icon(&c.discipline) else {
            return;
        };
        let (w, hgt) = vtm_game::ui::discpane::CARRY_ICON_SIZE;
        self.ui.cursor_image = Some(vtm_game::ui::CursorImage {
            image: crate::live::party::with_tga(&icon).into_bytes(),
            hot: (w / 2, hgt / 2),
            block_height: Some(hgt as u32),
        });
    }

    /// Writes the trade screen's and the inventory pane's values into their panes.
    fn update_item_panes(&mut self) {
        let Some((h, _)) = self.items_actor() else {
            return;
        };
        let Some(rpg) = h.rpg() else { return };
        if let Some(p) = self.ui.pane_mut("inventoryPane.nui")
            && p.open
            && let Some(e) = p.find("invgold")
        {
            let text = rpg.items.money().to_string().into_bytes();
            if p.elems[e].text.lines.first().map(|l| &l.text) != Some(&text) {
                p.set_lines(e, &[text]);
            }
        }
        let Some(view) = rpg.items.trade_view() else {
            self.trade_lines.clear();
            return;
        };
        let Some(p) = self.ui.pane_mut("buySellPane.nui").filter(|p| p.open) else {
            return;
        };
        // `items` §10 rev 6: white (255, 255, 255) when the money covers the price, grey (148, 148, 148)
        // otherwise, the selected line red.
        let white = [255, 255, 255];
        let lines: Vec<(Vec<u8>, [u8; 3])> = view
            .lines
            .iter()
            .map(|l| {
                let c = if l.red {
                    [255, 0, 0]
                } else if l.affordable {
                    white
                } else {
                    [148, 148, 148]
                };
                (l.text.clone(), c)
            })
            .collect();
        let bought = std::mem::take(&mut self.trade_bought);
        // `items` rev 14 §10: every build of the list (opening, purchase, sale, a manipulation change) selects
        // line 0 and scrolls the list by the select-line rule (to its top).
        let builds = rpg.items.trade().map_or(0, |t| t.builds);
        let built = builds != std::mem::replace(&mut self.trade_builds, builds);
        if let Some(e) = p.find("bsstorelist") {
            let texts_changed = lines.len() != self.trade_lines.len()
                || lines.iter().zip(&self.trade_lines).any(|(a, b)| a.0 != b.0);
            if texts_changed || bought || built {
                p.set_lines(e, &[]);
                for (t, c) in &lines {
                    p.add_line(e, t, *c);
                }
                // After a purchase the same line is selected again and the list scrolls by the select-line rule of
                // `menus` §5.5 (rev 5: a line in the first box height comes to the top, a later one gives the
                // top of the list); otherwise the rebuilt list shows its first line.
                match view.lines.iter().position(|l| l.red) {
                    Some(k) if bought => p.select_line(e, Some(k)),
                    _ => p.scroll_box(e, 0),
                }
            } else if lines != self.trade_lines {
                for (k, (_, c)) in lines.iter().enumerate() {
                    if let Some(l) = p.elems[e].text.lines.get_mut(k) {
                        l.color = *c;
                    }
                }
            }
        }
        self.trade_lines = lines;
        let set_text = |p: &mut vtm_game::ui::Pane, el: &str, text: Vec<u8>| {
            if let Some(e) = p.find(el)
                && p.elems[e].text.lines.first().map(|l| &l.text) != Some(&text)
            {
                if text.is_empty() {
                    p.set_lines(e, &[]);
                } else {
                    p.set_lines(e, &[text]);
                }
            }
        };
        set_text(p, "bsstorename", view.title.clone());
        set_text(
            p,
            "bsvalue",
            view.value
                .map_or(Vec::new(), |(v, _)| v.to_string().into_bytes()),
        );
        for (el, on) in [
            ("bsbuybutton", view.buy_enabled),
            ("bssellbutton", view.sell_enabled),
        ] {
            if let Some(e) = p.find(el) {
                p.elems[e].disabled = !on;
            }
        }
    }

    /// Shares the link with the game modules (script pane commands).
    pub fn with_link(mut self, link: crate::live::UiLink) -> UiMenus {
        self.ui.host.set_link(Rc::clone(&link));
        self.link = link;
        self
    }

    /// The reading screen: every open pane closes, then `ReadTextBox.nui` opens with
    /// the text's title in `mpReadTextTitle` (nothing for an empty title) and each paragraph as one entry of
    /// `readTextBox`, in file order and in the paragraph's own colour, the list shown from its top (one word-wrapped
    /// entry each, `live::story::reading_lines`); its pane events are the scripts'.
    fn open_reading(&mut self, ctx: &mut Ctx, title: &[u8], paragraphs: &[(Vec<u8>, [u8; 3])]) {
        use crate::live::story::{READING_PANE, READING_TEXT, READING_TITLE};
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        // Every open pane closes; whether the status bar was open is kept for the close.
        self.ui.open_reading_screen(READING_PANE);
        if let Some(p) = self.ui.pane_mut(READING_PANE) {
            if let Some(e) = p.find(READING_TITLE) {
                let lines: Vec<Vec<u8>> = if title.is_empty() {
                    Vec::new()
                } else {
                    vec![title.to_vec()]
                };
                p.set_lines(e, &lines);
            }
            if let Some(e) = p.find(READING_TEXT) {
                p.set_lines(e, &[]);
                for (text, colour) in paragraphs {
                    p.add_line(e, text, *colour);
                }
                p.scroll_box(e, 0);
            }
        }
        for e in self.ui.take_events() {
            match e {
                UiEvent::Pane { op, pane } => ctx.events.pane(
                    ctx.t,
                    self.command_src,
                    op == vtm_game::ui::PaneOp::Open,
                    &pane,
                ),
                other => self.dispatch(ctx, vec![other]),
            }
        }
    }

    /// The vault screen: the reset set closes, the
    /// vault pane opens with the picture set the modern-day bit selects (every picture name of its `quad` lines with
    /// the suffix `md`, else as the layout gives it), then the inventory pane; the name box is filled for the
    /// controlled character ([`UiMenus::update_vault`]). The game is not paused.
    fn open_vault(&mut self, ctx: &mut Ctx, modern_day: bool) {
        use crate::live::seq::VAULT_PANE;
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        self.ui.close_reset_set();
        self.ui.open(VAULT_PANE);
        if let Some(p) = self.ui.pane_mut(VAULT_PANE) {
            let base = self
                .vault_pictures
                .get_or_insert_with(|| p.quads.iter().map(|q| q.texture.clone()).collect());
            for (q, b) in p.quads.iter_mut().zip(base.iter()) {
                q.texture = vault_picture(b, modern_day);
            }
        }
        self.ui.open("inventoryPane.nui");
        self.vault_filled = None;
        self.update_vault();
        for e in self.ui.take_events() {
            match e {
                UiEvent::Pane { op, pane } => ctx.events.pane(
                    ctx.t,
                    self.command_src,
                    op == vtm_game::ui::PaneOp::Open,
                    &pane,
                ),
                other => self.dispatch(ctx, vec![other]),
            }
        }
    }

    /// The open vault screen follows the character the inventory pane shows: its
    /// `vaultCurrentChar` shows that character's name (the grid is drawn from that character's stash by
    /// [`ITEM_GRIDS`]).
    fn update_vault(&mut self) {
        use crate::live::seq::VAULT_PANE;
        if !self.ui.is_open(VAULT_PANE) {
            self.vault_filled = None;
            return;
        }
        let Some(live) = self.link.borrow().live.clone() else {
            return;
        };
        let actor = vtm_game::services::misc::Party::current_player(&live);
        if self.vault_filled == Some(actor) {
            return;
        }
        self.vault_filled = Some(actor);
        let name = vtm_game::services::misc::PlayerRecord::player_name(&live, actor);
        if let Some(p) = self.ui.pane_mut(VAULT_PANE)
            && let Some(e) = p.find("vaultCurrentChar")
        {
            p.set_lines(e, &[name.into_bytes()]);
        }
    }

    /// The story screens a script opened have closed: the reading screen (`natives codex` §9.1:
    /// its sound stops, the duck ends, `textended`) and the vault screen (`natives seq` §6.4; its inventory pane
    /// closes with it, as the trade screen's does, Q75).
    fn story_screens_closed(&mut self, ctx: &mut Ctx) {
        let Some(live) = self.link.borrow().live.clone() else {
            return;
        };
        if live.reading_open() && !self.ui.is_open(crate::live::story::READING_PANE) {
            // `natives codex` §9.1: the sound stops, the duck ends, `textended` (unchanged by the bar below).
            live.reading_closed();
            // The status bar comes back when it was open at the
            // opening, whatever closed the screen (OK, the cancel key); the other panes the opening closed stay
            // closed. In a network game it comes back in either case (engine choice Q2900 (m11-st): the storyteller's
            // and the players' later clicks on it need it, O `stplay`), with the network bar's preparation.
            if self.ui.reading_screen_closed() {
                if self.ui.net_game() {
                    self.ui.prepare_mp_bar();
                }
                let events = self.ui.take_events();
                self.dispatch(ctx, events);
            }
        }
        if live.vault_screen().is_some() && !self.ui.is_open(crate::live::seq::VAULT_PANE) {
            live.vault_closed();
            self.ui.close("inventoryPane.nui");
            let events = self.ui.take_events();
            self.dispatch(ctx, events);
        }
    }

    /// Delivers `buysellended` when the trade screen the scripts opened has closed (natives_codex §8: every way of
    /// closing it passes aborted = true), in the frame it closed; its inventory pane closes with it.
    fn shop_closed(&mut self, ctx: &mut Ctx) {
        let open = self.ui.is_open("buySellPane.nui");

        let owner = {
            let mut l = self.link.borrow_mut();
            match l.shop {
                Some((owner, shown)) if shown && !open => {
                    l.shop = None;
                    Some(owner)
                }
                Some((owner, false)) if open => {
                    l.shop = Some((owner, true));
                    None
                }
                _ => None,
            }
        };
        let Some(owner) = owner else { return };
        self.ui.close("inventoryPane.nui");
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        // The item system closes the trade (the shop forgets its customer; `buysellended` with WANTFEEDBACK).
        let live = self.link.borrow().live.clone();
        match live.and_then(|h| h.rpg()) {
            Some(rpg) => {
                if rpg.items.trade_open() {
                    rpg.items.trade_close();
                }
            }
            None => {
                let host = self.link.borrow().host.clone();
                if let (Some(h), Some(owner)) = (host, owner) {
                    h.deliver(&vtm_script::events::Event::buysellended(owner, true));
                    self.link.borrow_mut().dirty = true;
                }
            }
        }
    }

    /// A conversation screen operation (`conversation` §12; the operations of
    /// `vtm_game::rpg::conversation::screen`), its pane events the scripts'.
    fn conv_op(&mut self, ctx: &mut Ctx, op: crate::live::conv::ConvOp) {
        use crate::live::conv::ConvOp;
        use vtm_game::rpg::conversation::screen::CLOSED_AT_START;
        use vtm_game::rpg::conversation::{
            ANSWER_LIST, CONVERSATION_PANE, SUBTITLE_BOX, SUBTITLE_PANE,
        };
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        let ui = &mut self.ui;
        let set_list = |ui: &mut Ui<EngineUiHost>, pane: &str, el: &str| {
            if let Some(p) = ui.pane_mut(pane)
                && let Some(e) = p.find(el)
            {
                p.set_lines(e, &[]);
            }
        };
        match op {
            ConvOp::Begin => {
                self.voice_until = None;
                for file in CLOSED_AT_START {
                    ui.close(file);
                }
                // `hud` §38.5: a network build's large description pane is `descLargeMP`.
                ui.close(vtm_game::ui::rollover::DESC_LARGE_MP);
                ui.build(CONVERSATION_PANE);
                ui.open(SUBTITLE_PANE);
                set_list(ui, SUBTITLE_PANE, SUBTITLE_BOX);
            }
            ConvOp::Subtitle(text, color) => {
                if let Some(p) = ui.pane_mut(SUBTITLE_PANE)
                    && let Some(e) = p.find(SUBTITLE_BOX)
                {
                    p.add_line(e, &text, color);
                }
            }
            ConvOp::Overheard(text, ms) => {
                // `conversation` §25.3: the subtitle pane opened when closed, the line added (white and
                // AFAFAF alternating), the showing time extended (kept within 0 … 25,000 ms).
                if !ui.is_open(SUBTITLE_PANE) {
                    ui.open(SUBTITLE_PANE);
                    set_list(ui, SUBTITLE_PANE, SUBTITLE_BOX);
                    self.overheard_lines = 0;
                }
                let color = if self.overheard_lines.is_multiple_of(2) {
                    [255, 255, 255]
                } else {
                    [0xaf, 0xaf, 0xaf]
                };
                self.overheard_lines += 1;
                if let Some(p) = ui.pane_mut(SUBTITLE_PANE)
                    && let Some(e) = p.find(SUBTITLE_BOX)
                {
                    p.add_line(e, &text, color);
                }
                let left = self.voice_until.unwrap_or(0.0).max(0.0) + ms as f64;
                self.voice_until = Some(left.clamp(0.0, 25_000.0));
            }
            ConvOp::Answer(text) => {
                self.answers += 1;
                ui.open(CONVERSATION_PANE);
                ui.set_cursor_shown(true);
                if let Some(p) = ui.pane_mut(CONVERSATION_PANE)
                    && let Some(e) = p.find(ANSWER_LIST)
                {
                    let color = p.text_color(e);
                    p.add_line(e, &text, color);
                }
            }
            ConvOp::ClearAnswers | ConvOp::End => {
                self.answers = 0;
                self.link.borrow_mut().list_complete = false;
                set_list(ui, CONVERSATION_PANE, ANSWER_LIST);
                ui.close(CONVERSATION_PANE);
                // A pick hides the cursor with the list. The end returns only the cursor's
                // image to normal (the carried item's icon, else the default pointer, which the cursor image already
                // follows) and does not change whether it is shown: a cursor hidden by the last pick or
                // by shot or path mode stays hidden until an answer list, the end of a shot or path, a return to
                // follow mode or a location's camera reset, or a screen that closes all others shows it (O
                // `m6/conv_cursor_probe10`: no cursor at t = 167 … 185, shown after the `Release` of t = 187).
                if op == ConvOp::ClearAnswers {
                    ui.set_cursor_shown(false);
                } else {
                    ui.close(SUBTITLE_PANE);
                }
            }
        }
        for e in self.ui.take_events() {
            match e {
                UiEvent::Pane { op, pane } => ctx.events.pane(
                    ctx.t,
                    self.command_src,
                    op == vtm_game::ui::PaneOp::Open,
                    &pane,
                ),
                other => self.dispatch(ctx, vec![other]),
            }
        }
    }

    /// The subtitle strip of a script voice line: the strip shows the text alone,
    /// replacing what it showed, until `ms` of game time have passed (the pane opens as a script request; the
    /// engine closes it at the end of the time, [`UiMenus::voice_subtitle_end`]).
    fn voice_subtitle(&mut self, ctx: &mut Ctx, text: &[u8], ms: u64) {
        use vtm_game::rpg::conversation::{SUBTITLE_BOX, SUBTITLE_PANE};
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        self.ui.open(SUBTITLE_PANE);
        if let Some(p) = self.ui.pane_mut(SUBTITLE_PANE)
            && let Some(e) = p.find(SUBTITLE_BOX)
        {
            p.set_lines(e, &[]);
            let color = p.text_color(e);
            p.add_line(e, text, color);
        }
        for e in self.ui.take_events() {
            match e {
                UiEvent::Pane { op, pane } => ctx.events.pane(
                    ctx.t,
                    self.command_src,
                    op == vtm_game::ui::PaneOp::Open,
                    &pane,
                ),
                other => self.dispatch(ctx, vec![other]),
            }
        }
        // `natives misc` §4.6 rule 3 rev 5: the strip keeps a remaining time R = d + 1250 ms, set when the line
        // starts (a later line sets it again) and counted down in the UI update of every frame it is open, the
        // line's own frame first ([`UiMenus::voice_subtitle_end`]).
        self.voice_until = Some(ms as f64);
    }

    /// The end of a voice line's subtitle time: the engine closes the strip. A
    /// conversation that holds the strip cancels the time.
    /// Rev 5: in the frame's UI update, after its scripts, R is reduced by the frame's real-time accumulator delta
    /// (the line's own frame counts as the first: for a call made at a tick point that is the frame that follows);
    /// the strip closes in the first frame in which less than 1 ms is left (pinned clock: frame t₀ + ⌈(d + 1250) /
    /// 33⌉ − 1, t 129 for the line of t 66 in `container`, `lv_otdy`, `m4/anim_tags`, `m6/ai_guard`).
    fn voice_subtitle_end(&mut self, ctx: &mut Ctx) {
        use vtm_game::rpg::conversation::SUBTITLE_PANE;
        let Some(left) = self.voice_until.as_mut() else {
            return;
        };
        *left -= ctx.real_dt_ms;
        if *left >= 1.0 {
            return;
        }
        self.voice_until = None;
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        self.ui.close(SUBTITLE_PANE);
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
    }

    /// Carries out the UI commands queued before the last [`crate::live::UiCommand::SceneBegins`] mark (the old
    /// scene's end, `menus` rev 16 §2.6); those after it stay queued for the scene begin's own step.
    fn old_scene_end_commands(&mut self, ctx: &mut Ctx) {
        let rest = {
            let mut l = self.link.borrow_mut();
            let Some(k) = l
                .commands
                .iter()
                .rposition(|c| matches!(c, crate::live::UiCommand::SceneBegins))
            else {
                return;
            };
            l.commands.split_off(k + 1)
        };
        self.script_commands(ctx);
        self.link.borrow_mut().commands.splice(0..0, rest);
    }

    /// Carries out the scripts' UI commands (their pane events are the scripts', `src` script) and reports the open
    /// panes back.
    fn script_commands(&mut self, ctx: &mut Ctx) {
        let commands = std::mem::take(&mut self.link.borrow_mut().commands);
        for c in commands {
            match c {
                crate::live::UiCommand::Conv(op) => self.conv_op(ctx, op),
                crate::live::UiCommand::EndNotice { text, hint } => {
                    self.ui.end_game_notice(&text, &hint);
                }
                crate::live::UiCommand::RemoveEndNotice => self.ui.remove_end_notice(),
                crate::live::UiCommand::ScreenDescClose => {
                    // `party` §5.8: the screen's close takes an open `descSmall` with it; `menus` rev 19
                    // §2.6 (O `c1/c1_stage2_prague_vienna` t 166 / 167): one that was open before the screen opened
                    // (the world rollover's pane of the frame of the request) stays open, and the next scene begin
                    // closes it with its event.
                    if !std::mem::take(&mut self.descs_before_adv) {
                        let before = self.ui.take_events();
                        self.dispatch(ctx, before);
                        self.ui.close("descSmall.nui");
                        // `menus` rev 21 §2.2: the screen's layer closes with its last pane.
                        self.ui.close_empty_layer();
                        for e in self.ui.take_events() {
                            match e {
                                UiEvent::Pane { op, pane } => ctx.events.pane(
                                    ctx.t,
                                    self.command_src,
                                    op == vtm_game::ui::PaneOp::Open,
                                    &pane,
                                ),
                                other => self.dispatch(ctx, vec![other]),
                            }
                        }
                    }
                }
                // `natives codex` §12, `2d` §9: `ClearAllFloatTexts` removes every screen message.
                crate::live::UiCommand::ClearMessages => self.ui.clear_messages(),
                crate::live::UiCommand::SceneBegins => {}
                crate::live::UiCommand::DetailFlag { value, set } => {
                    self.ui.host.set_detail_flag(value, set);
                }
                crate::live::UiCommand::Cursor(shown) => {
                    self.shot_hidden = !shown;
                    self.ui.set_cursor_shown(shown);
                }
                crate::live::UiCommand::VoiceSubtitle { text, ms } => {
                    self.voice_subtitle(ctx, &text, ms)
                }
                crate::live::UiCommand::SaveDialog => {
                    // `menus` §2.4 rev 9: `CodexSequence.SaveGame` requests the save dialog; it opens at the end
                    // of the frame, after the UI update (`Ui::end_of_frame` below).
                    self.ui.request_save_dialog();
                }
                crate::live::UiCommand::PaneAtFrameEnd { file } => {
                    self.frame_end_panes.push(file);
                }
                crate::live::UiCommand::Reading { title, paragraphs } => {
                    self.open_reading(ctx, &title, &paragraphs)
                }
                crate::live::UiCommand::Vault { modern_day } => self.open_vault(ctx, modern_day),
                // `hud` rev 15 §29: the feeding bar follows the viewer's own feeding in the UI update
                // ([`UiMenus::update_feed_bar`]); the feed's own pane requests are not used.
                crate::live::UiCommand::Pane { file, .. }
                    if file.eq_ignore_ascii_case(FEED_BAR) => {}
                crate::live::UiCommand::Pane { file, open } => {
                    let before = self.ui.take_events();
                    self.dispatch(ctx, before);
                    if open {
                        self.ui.open(&file);
                    } else {
                        self.ui.close(&file);
                        // `menus` rev 21 §2.2: the advancement screen's OK closes its layer again.
                        if file.eq_ignore_ascii_case("statusBarADV.nui") {
                            self.ui.close_empty_layer();
                        }
                    }
                    for e in self.ui.take_events() {
                        match e {
                            UiEvent::Pane { op, pane } => ctx.events.pane(
                                ctx.t,
                                self.command_src,
                                op == vtm_game::ui::PaneOp::Open,
                                &pane,
                            ),
                            other => self.dispatch(ctx, vec![other]),
                        }
                    }
                }
            }
        }
        let open: Vec<String> = self
            .ui
            .open_panes()
            .iter()
            .map(|p| p.to_ascii_lowercase())
            .collect();
        // The journal's view of the panes (quests_chronicle §3.4): the quest pane ends the flash, the flash clock runs
        // while the status bar is open.
        let live = self.link.borrow().live.clone();
        if let Some(live) = live {
            let quest = open.iter().any(|p| p == "questpane");
            let bar = open
                .iter()
                .any(|p| p == "statusbarsp" || p == "statusbarmp");
            live.with_quests(|q, _| {
                if q.pane_open() != quest {
                    q.set_pane_open(quest);
                }
                q.set_status_bar_open(bar);
            });
        }
        let covered = self.covered_halves();
        // The screen-edge strip test uses the UI's cursor of the frame before while a
        // pane holds the cursor.
        let cursor_pane = self.ui.cursor_pane().is_some();
        let mouse_pitch_off = !self
            .ui
            .host
            .game_options()
            .get("MousePitch")
            .unwrap_or(true);
        let cursor = self.cursor;
        let mut link = self.link.borrow_mut();
        link.open = open;
        link.covered = covered;
        link.cursor_pane = cursor_pane;
        link.cursor = cursor;
        link.mouse_pitch_off = mouse_pitch_off;
    }

    /// The covered mode, the paused form of the game mode (`startup loop` rev 6 §5.1 "Covered mode",
    /// `load` §10): the options and the city map ([`Menus::covers_game`]), the advancement screen, the trade
    /// screen, the vault screen, or a pane of the left half and one of the right half open together beside the status
    /// bar (the world view has no width). The world is not drawn (O: no torch triple and no particle draw in
    /// `advance` from t 77, `m6/party_advance2` from t 51, `shop_ui` t 94 … 199, the frames the screens are drawn in).
    /// The escape menu, the inventory pane alone and the save and load screens do not enter it.
    fn world_hidden(&self) -> bool {
        let halves = self.covered_halves();
        self.covers_game()
            || [
                "statusBarADV.nui",
                "buySellPane.nui",
                crate::live::seq::VAULT_PANE,
            ]
            .iter()
            .any(|p| self.ui.is_open(p))
            || (self.ui.is_open(self.ui.status_bar_file())
                && halves.contains(&crate::scene3d::Half::Left)
                && halves.contains(&crate::scene3d::Half::Right))
    }

    /// Hands the frame's [`UiMenus::world_hidden`] as the screens stood at the world drawing (`hidden`) to the scene
    /// (`SceneState::world_hidden`): screens opened later in the frame (the conversation's step, the advancement
    /// screen at the end of the frame) hide the world from the next frame on (O `m6/party_advance2`: the torch draws
    /// of t 50, none from t 51).
    fn publish_world_hidden(&self, hidden: bool) {
        // `render settings` §2: the `detailFlags` in force (the display options' and the console's).
        let flags = self.ui.host.config().render.values.detail_flags;
        let live = self.link.borrow().live.clone();
        if let Some(h) = live {
            h.run(|r, _| {
                r.scene.world_hidden = hidden;
                r.scene.detail_flags = flags;
            });
        }
    }

    /// The game mode is in its paused form (`load` rev 16 §10 "Sector sounds"; `startup loop` rev 6 §5.1:
    /// the covered mode, [`UiMenus::world_hidden`]) or left for the loading screen (rev 17, Q408: the save and load
    /// screens keep the game mode).
    fn paused_form(&self) -> bool {
        self.world_hidden()
            || crate::sound::NO_LISTENER_SECTOR_SCREENS
                .iter()
                .any(|s| self.ui.is_open(s))
    }

    /// `load` rev 16 §10 "Sector sounds" (D): at the return from the paused form (or another switch) into
    /// the game mode the sound update forgets the sector it saw last, so its first update after the return, in this
    /// frame, is a change from no sector (nothing fades out; the listener sector's records start or fade in from the
    /// volume they have).
    fn sound_sector_at_return(&mut self) {
        let now = self.paused_form();
        if std::mem::replace(&mut self.paused_form_was, now) && !now {
            self.sound.borrow_mut().forget_listener_sector();
        }
    }

    /// The halves of the screen the shown panes cover.
    fn covered_halves(&self) -> Vec<crate::scene3d::Half> {
        self.covered_halves_iter().collect()
    }

    /// [`Self::covered_halves`] without a list (performance phase 2d).
    fn covered_halves_iter(&self) -> impl Iterator<Item = crate::scene3d::Half> + '_ {
        self.ui
            .shown_panes_iter()
            .filter_map(|p| crate::scene3d::pane_half(p.pos, &p.quads))
    }

    /// The world view of the frame.
    fn world_view(&self) -> render::world3d::projection::View {
        crate::scene3d::world_view(
            self.ui.is_open(self.ui.status_bar_file()),
            self.covered_halves(),
        )
    }

    /// Layouts and fonts of an install.
    pub fn install_assets(dir: &std::path::Path) -> Option<Box<dyn UiAssets>> {
        let fs = vtm_platform::fs::GameFs::new(dir).ok()?;
        Some(Box::new(InstallAssets::new(fs)))
    }

    /// The UI runtime.
    pub fn ui(&self) -> &Ui<EngineUiHost> {
        &self.ui
    }

    /// `items` §5 rev 6: the belt refill follows the gameplay option (default on).
    fn backpack_option(&mut self) {
        self.link.borrow_mut().backpack_autoload_off = !self
            .ui
            .host
            .game_options()
            .get("BackpackAutoLoad")
            .unwrap_or(true);
    }

    /// The UI's handling of a frame's input: the screens' ESCAPE, the pane update with its clicks and keys, the
    /// display change it applied, the cash box's clicks, the events to the streams and the engine, then the
    /// inventory, trade, party and hot-slot clicks. The world rollover and the click context of the next game frame
    /// follow the conversation's step ([`Menus::update`]).
    fn handle_input(&mut self, ctx: &mut Ctx, mut input: FrameInput) {
        // The trade screen a script opened is a dialog pane: ESCAPE closes it (natives_codex §8; the trade screen's
        // own behaviour is the items system's, M6).
        if self.ui.is_open("buySellPane.nui") && input.keys.contains(&Key::Escape) {
            input.keys.retain(|k| *k != Key::Escape);
            self.ui.close("buySellPane.nui");
        }
        // `menus` §7.2: while the vault screen is open, ESCAPE closes it instead of acting as a gameplay key.
        if self.ui.is_open(crate::live::seq::VAULT_PANE) && input.keys.contains(&Key::Escape) {
            input.keys.retain(|k| *k != Key::Escape);
            self.ui.close(crate::live::seq::VAULT_PANE);
        }
        let mut events = self.ui.take_events();
        // `discipline pane` §1 "Click": the press and the release act on the hover element of the last update,
        // as the UI's own press and release do.
        let disc_at = self.disc_slot_hovered();
        if input.left_pressed {
            self.disc_drag.press(disc_at);
        }
        // `mp screens` rev 4 §5.7 item 3, §8.5: the lobby's own work advances the game's clock once more
        // in a frame in which the lobby pane is updated, and the create-game pane's once more again
        // (`vtm_game::ui::mp::lobby_clock_steps`, after the frame's input): each extra step is a frame start's clock
        // step (frame counter, reading, deltas with the pause and the time scale); everything later in the frame sees
        // the last one.
        let clock = &mut *ctx.clock;
        let mut steps: Option<crate::clock::FrameTimes> = None;
        events.extend(self.ui.update_stepped(&input, &mut |n| {
            for _ in 0..n {
                steps = Some(clock.begin_frame());
            }
            steps.map(|f| {
                (
                    clock.game_ms(),
                    f64::from(f.real_delta),
                    f64::from(f.game_delta),
                )
            })
        }));
        if let Some(f) = steps {
            ctx.real_dt_ms = f64::from(f.real_delta);
            ctx.game_dt_ms = f.game_delta;
        }
        // The cursor pane as this frame's pane update found it: the world rollover and the click context, which follow
        // the conversation's step, are made only in a frame without one, whatever that step and the
        // commands after it open or close (O `m6/hud_probe9` t 208: the advancement screen closed by ENTER, no hide).
        self.no_cursor_pane = !self.ui.has_cursor_pane();
        // A display mode the display options applied in this update reaches the input and the
        // rollover at once; the scene and the presenter take it before this frame is drawn.
        self.follow_display(ctx);
        if self.dropcash_clicks(input.left_released) {
            events.extend(self.ui.take_events());
        }
        self.dispatch(ctx, events);
        // The multiplayer character files written in this update (`files` stream, `neutral dump` §6.5).
        if let Some(mp) = &mut self.ui.host.mp {
            crate::live::save::push_opens(ctx.events, ctx.t, mp.take_opens());
        }
        // The inventory and trade panes' clicks, after the UI's own handling.
        let right = std::mem::take(&mut self.right_pressed);
        self.item_clicks(
            input.left_pressed,
            input.left_released,
            right,
            input.game_ms,
        );
        self.party_clicks(input.left_pressed, right, input.run_held, input.game_ms);
        self.disc_slot_mouse(input.left_released, disc_at);
    }

    /// The frame's input for the UI: left-button presses and releases, key presses, typed
    /// characters, and the cursor position in the virtual screen (scenario_format §6.4: an injected position as
    /// given; device movement from the game-pixel position).
    fn frame_input(&mut self, ctx: &mut Ctx) -> FrameInput {
        let bindings = self.ui.host.config.options.bindings;
        let mut input = FrameInput {
            keys: pressed_keys(ctx.input),
            run_held: bindings.down(ctx.input, Action::RunModifier),
            ..FrameInput::default()
        };
        let mouse = ctx.input.take_mouse_events();
        let mut moved = false;
        let mut counts = (0i64, 0i64);
        for e in &mouse.events {
            match e.kind {
                MouseEventKind::Button(MouseButton::Left, true) => input.left_pressed = true,
                MouseEventKind::Button(MouseButton::Left, false) => input.left_released = true,
                MouseEventKind::Button(MouseButton::Right, true) => self.right_pressed = true,
                MouseEventKind::MoveX(d) => {
                    moved = true;
                    counts.0 += i64::from(d);
                }
                MouseEventKind::MoveY(d) => {
                    moved = true;
                    counts.1 += i64::from(d);
                }
                _ => {}
            }
        }
        let _ = ctx.input.take_mouse_delta();
        // `discipline pane` rev 2 §3.1: the drag detector sums the device's own relative movement counts,
        // unscaled (one count, one virtual pixel, at every resolution); a position a scenario's `mouse_move` placed
        // is no movement.
        self.disc_move = if ctx.cursor.is_some() {
            (0.0, 0.0)
        } else {
            (counts.0 as f32, counts.1 as f32)
        };
        // A scenario's relative movement that no look mode took moves the cursor from where it is, one game pixel
        // per count, kept on the screen.
        let (rx, ry) = ctx.input.take_relative();
        if let Some(v) = ctx.cursor.take() {
            input.cursor = Some(v);
        } else if (rx, ry) != (0, 0) {
            let (w, h) = (
                self.game_size.0.max(1) as f32,
                self.game_size.1.max(1) as f32,
            );
            let (sx, sy) = (640.0 / w, 480.0 / h);
            let x = (self.cursor.0 + rx as f32 * sx).clamp(0.0, (w - 1.0) * sx);
            let y = (self.cursor.1 + ry as f32 * sy).clamp(0.0, (h - 1.0) * sy);
            input.cursor = Some((x, y));
        } else if moved {
            input.cursor = Some(game_to_virtual(ctx.input, self.game_size));
        }
        if let Some(c) = input.cursor {
            self.cursor = c;
        }
        let _ = ctx.input.take_key_events();
        input.chars = ctx
            .input
            .take_chars()
            .events
            .iter()
            .map(|&c| u32::from(c))
            .collect();
        input.shift_held = ctx.input.key_down(Dik::LSHIFT) || ctx.input.key_down(Dik::RSHIFT);
        // `mp screens` rev 4 §4.3 view item 6: the turn keys as the keyboard device holds them in this frame.
        input.turn_keys = (
            ctx.input.key_down(Dik::LEFT),
            ctx.input.key_down(Dik::RIGHT),
        );
        input.real_dt_ms = ctx.real_dt_ms;
        input.game_dt_ms = f64::from(ctx.game_dt_ms);
        input.game_ms = ctx.clock.game_ms();
        input
    }

    /// Hands the UI's events of a frame (or of an opening between frames) to the streams, the sound system and the
    /// engine.
    fn dispatch(&mut self, ctx: &mut Ctx, events: Vec<UiEvent>) {
        for e in events {
            match e {
                UiEvent::Pane { op, pane } => {
                    let open = op == vtm_game::ui::PaneOp::Open;
                    // saveload §1: opening the load dialog reads the title of every existing slot.
                    if open && pane.eq_ignore_ascii_case("spload") {
                        let live = self.link.borrow().live.clone();
                        if let Some(live) = live {
                            // `mp save` §3.1: the lobby's load dialog reads the multiplayer slots.
                            let opens = if vtm_game::ui::mp::lobby_load_dialog(&self.ui) {
                                live.read_mp_slot_titles()
                            } else {
                                live.read_slot_titles()
                            };
                            crate::live::save::push_opens(ctx.events, ctx.t, opens);
                        }
                    }
                    ctx.events.pane(ctx.t, Src::Engine, open, &pane)
                }
                UiEvent::Sound(s) => {
                    self.sound
                        .borrow_mut()
                        .play_2d(ctx.events, ctx.t, s.file(), s.volume())
                }
                UiEvent::Music(m) => self.sound.borrow_mut().play_music(ctx.events, ctx.t, &m),
                UiEvent::Request(r) => self.request(ctx, r),
                UiEvent::FadeCloseUndone { pane } => ctx.events.undo_pane_close(ctx.t, &pane),
            }
        }
    }

    fn request(&mut self, ctx: &mut Ctx, r: UiRequest) {
        match r {
            UiRequest::Quit => ctx.requests.post(Request::CloseWindow),
            UiRequest::NewGame => {
                // The main-menu music stops (startup_loop §6.4); the chronicle start is the game modules'.
                self.sound.borrow_mut().stop_music(ctx.events, ctx.t);
                ctx.requests
                    .post(Request::Location(LocationRequest::NewGame));
            }
            UiRequest::EndGame => {
                // Return to the main menu (startup_loop §8, revision 2): every playing voice stops in the request
                // frame; the main menu's music, requested by the UI after this request, starts afresh.
                self.sound.borrow_mut().stop_all(ctx.events, ctx.t);
                // menus §10.3 rev 14: the main menu opens when the request is carried out, after this frame's
                // drawing (the frame of the click is drawn as a game frame).
                ctx.requests.post(Request::ReturnToMainMenu);
            }
            UiRequest::SkipConversation | UiRequest::AbortConversation => {
                let (conv, now) = {
                    let l = self.link.borrow();
                    (l.conv.clone(), l.game_ms)
                };
                if let Some(c) = conv {
                    if r == UiRequest::SkipConversation {
                        c.skip(now);
                    } else if c.abort_key() {
                        self.conv_callback_in_input = true;
                    }
                    self.link.borrow_mut().dirty = true;
                }
            }
            UiRequest::PickAnswer(line) => {
                // The press picks the answer at once: its callbacks run in this frame.
                let (conv, now) = {
                    let l = self.link.borrow();
                    (l.conv.clone(), l.game_ms)
                };
                if let Some(c) = conv {
                    // `startup loop` rev 15 §5.1: the pick plays the answer and calls the owner's
                    // `convchosen` inside the input step, so a screen that handler opens changes the mode of the same
                    // frame, as the escape abort's `convended` does (a skip calls nothing there).
                    if c.pick(line, now) {
                        self.conv_callback_in_input = true;
                    }
                    self.link.borrow_mut().dirty = true;
                }
            }
            UiRequest::SaveGame { slot, title } => {
                // saveload §2.2: written in the frame the input box's OK is released.
                let live = self.link.borrow().live.clone();
                if let Some(live) = live {
                    let clock = ctx.clock.state();
                    let opens = live.save_game(slot, &title, &clock);
                    crate::live::save::push_opens(ctx.events, ctx.t, opens);
                    self.link.borrow_mut().dirty = true;
                }
            }
            // `session` §18.4, `messages seq` §8.1: the host placed the client's player; its location
            // (built at the location message) begins at the end of the frame.
            UiRequest::NetEnter => ctx
                .requests
                .post(Request::Location(LocationRequest::Network)),
            // `menus` §10.3.1, `mp screens` §5.8: back to the lobby after the frame's drawing.
            UiRequest::NetLeave => ctx.requests.post(Request::ReturnToLobby),
            UiRequest::LoadGame { slot } => {
                ctx.requests
                    .post(Request::Location(LocationRequest::LoadSave {
                        save: slot.to_string(),
                    }))
            }
            UiRequest::PartyKey(k) => {
                let live = self.link.borrow().live.clone();
                if let Some(live) = live {
                    live.party_key(k);
                    self.link.borrow_mut().dirty = true;
                }
            }
            UiRequest::AdvancementReset | UiRequest::AdvancementOk => {
                let live = self.link.borrow().live.clone();
                if let Some(rpg) = live.and_then(|h| h.rpg()) {
                    if r == UiRequest::AdvancementReset {
                        rpg.party.reset();
                    } else if rpg.party.ok() == vtm_game::rpg::party::Outcome::Closed {
                        rpg.advance.borrow_mut().closed();
                    }
                    self.link.borrow_mut().dirty = true;
                }
            }
            UiRequest::ConsoleCommand(line) => {
                let live = self.link.borrow().live.clone();
                if let Some(live) = live {
                    live.console_line(&line);
                    self.link.borrow_mut().dirty = true;
                }
            }
            UiRequest::MessageLog(key) => {
                // menus §10.5.1 (the save flow writes `SPLOADSAVE_GAMESAVED`), hud §15.1: the line goes to
                // the message log in the box colour, after the save the UI requested before it.
                let live = self.link.borrow().live.clone();
                if let Some(live) = live {
                    message_log_key(&live, key.as_bytes());
                    self.link.borrow_mut().dirty = true;
                }
            }
        }
    }

    /// Puts the UI's draw list of the frame into the shared slot, into the list already there (performance phase 2d:
    /// the last frame's list is reused).
    fn put_draw_list(&self) {
        let mut slot = self.draw.borrow_mut();
        match slot.as_mut() {
            Some(list) => self.ui.draw_list_into(list),
            None => *slot = Some(self.ui.draw_list()),
        }
    }

    fn publish_draw_list(&mut self) {
        // The status bar's pane boxes follow the panes the scripts of this frame opened or closed.
        self.ui.sync_status_bar_boxes();
        self.put_draw_list();
        // `menus` rev 15 §2.4: a screen closed by an input of the frame (the trade screen's Done closes the trade
        // and inventory panes, O `shop_ui` `frame_200`) is not drawn in that frame: the scene of the frame takes the
        // open panes and the covered halves as the UI drew them, not as the scripts' pane commands left them. Both
        // lists are refilled in place (performance phase 2d).
        let mut link = self.link.borrow_mut();
        self.ui.open_panes_into(&mut link.open);
        for p in &mut link.open {
            p.make_ascii_lowercase();
        }
        link.covered.clear();
        link.covered.extend(self.covered_halves_iter());
        // The frame is drawn next: a shell given from now on belongs to the next frame's model update.
        if let Some(h) = link.live.clone() {
            drop(link);
            h.st().sys.thing.frame_drawn();
        }
    }
}

/// The city map of the current location: the map pane its chronicle names for it,
/// `None` without a chronicle (a developer start) or without a name.
fn city_map_of(live: &crate::live::Handle) -> Option<String> {
    let st = live.st();
    let chron = st.chron.as_ref()?;
    let loc = chron.locs.current()?;
    let rec = chron.section.as_ref()?.locations.get(loc)?;
    let name = rec.map_pane.text();
    (!name.is_empty()).then(|| String::from_utf8_lossy(name).into_owned())
}

fn is_quick_use(k: &PartyKey) -> bool {
    matches!(k, PartyKey::QuickUse(_))
}

fn is_discipline(k: &PartyKey) -> bool {
    matches!(k, PartyKey::Discipline(_))
}

fn is_switch(k: &PartyKey) -> bool {
    matches!(k, PartyKey::NextMember | PartyKey::Slot(_))
}

impl UiMenus {
    /// Process comparison keys in press order before a pane can consume them.
    fn graphics_keys(&self, keys: &mut Vec<Key>) {
        if self.ui.capturing_key() {
            return;
        }
        let bindings = self.ui.host.config.options.bindings;
        let display = &self.ui.host.display;
        let typing = self.ui.typing();
        keys.retain(|key| {
            let Key::Other(t) = *key else { return true };
            if typing && t.may_type() {
                return true;
            }
            match bindings.action(t, Context::Play) {
                Some(Action::RayTracing) => {
                    display.flip_rt();
                }
                Some(Action::Dlss) => {
                    display.flip_dlss();
                }
                Some(Action::Enhancements) => display.flip_enhancements(),
                _ => return true,
            }
            false
        });
    }

    /// The inputs that toggle the performance overlay now: none while the key bindings page waits for one, and none
    /// that would swallow typed text.
    fn overlay_keys(&self) -> Slots {
        let typing = self.ui.typing();
        let slots = self
            .ui
            .host
            .config
            .options
            .bindings
            .slots(Action::FrameRate);
        slots.map(|t| t.filter(|t| !self.ui.capturing_key() && !(typing && t.may_type())))
    }

    /// The presenter applies a flip at the end of the frame. Report the
    /// resulting modes to the message log on the next frame.
    fn graphics_lines(&mut self) {
        let mut lines = self.ui.host.display.take_sampling_lines();
        lines.extend(self.ui.host.display.take_rt_lines());
        if lines.is_empty() {
            return;
        }
        let live = self.link.borrow().live.clone();
        for text in lines {
            log::info!("{text}");
            if let Some(live) = &live {
                vtm_game::services::codex::MessageLog::print(live, text.as_bytes(), None);
                self.link.borrow_mut().dirty = true;
            }
        }
    }
}

/// A message-log line the UI asks for by string-table key (`hud` §15.1: added without a colour of its own, so
/// drawn in the box colour). The key's text; a key the tables do not have gives the key itself.
fn message_log_key(live: &crate::live::Handle, key: &[u8]) {
    let text = live.string_table(key).unwrap_or_else(|| key.to_vec());
    vtm_game::services::codex::MessageLog::print(live, &text, None);
}

/// Named default: a right click on an item of the vault's stash does nothing (§5 uses
/// items from the inventory pane and the belt only).
const VAULT_RIGHT_CLICK_DEFAULT: &str = "a right click on a stash item does nothing";

/// A picture of the vault pane's `quad` lines in the set the modern-day bit selects (`items` rev 12 §11.1:
/// `VaultPane01` → `VaultPane01MD.tga`): with the bit, the layout's picture name gets the suffix `md` before its
/// extension; without it, the layout's own name.
fn vault_picture(texture: &[u8], modern_day: bool) -> Vec<u8> {
    // The pane may already be built in the MD art: its names end in
    // `md` then, and the native's bit decides only whether they keep it.
    let mut stem = vtm_formats::archive::ext::strip(texture);
    let was_md = stem.len() > 2 && stem[stem.len() - 2..].eq_ignore_ascii_case(b"md");
    if was_md {
        stem.truncate(stem.len() - 2);
    }
    match (modern_day, was_md) {
        (false, false) => texture.to_vec(),
        (false, true) => {
            stem.extend_from_slice(b".tga");
            stem
        }
        (true, _) => {
            stem.extend_from_slice(b"md.tga");
            stem
        }
    }
}

/// The inventory grids the panes show (pane file, element, location; `items` §3.1, §11; the vault pane's
/// stash, `natives seq` §6.4).
const ITEM_GRIDS: [(&str, &str, vtm_game::rpg::items::Loc); 3] = [
    (
        "inventoryPane.nui",
        "invinventory",
        vtm_game::rpg::items::Loc::Pack,
    ),
    (
        "statusBarSP.nui",
        "sbquickuse",
        vtm_game::rpg::items::Loc::Belt,
    ),
    (
        crate::live::seq::VAULT_PANE,
        "vaultgrid",
        vtm_game::rpg::items::Loc::Vault,
    ),
];

/// The status bar's members in slot order with the values their bars and rollover show.
fn hud_members_of(h: &crate::live::Handle) -> Option<Vec<vtm_game::ui::hud::Member>> {
    use vtm_game::services::actor::*;
    let (guids, consts) = h.run(|r, install| {
        let v = |n: &str| install.codex.actor_stat.value_of(n);
        (
            r.world
                .party
                .iter()
                .map(|&ti| r.guid(ti))
                .collect::<Vec<_>>(),
            [
                v("ACTOR_STAT_BLOOD"),
                v("ACTOR_STAT_BLOODPOOL"),
                v("ACTOR_STAT_MANA"),
                v("ACTOR_STAT_MANAPOOL"),
                v("ACTOR_STAT_FRENZY"),
                v("ACTOR_STAT_FAITH"),
            ],
        )
    })?;
    let stat = |g, k: Option<i32>| k.map_or(0.0, |k| h.stat(g, Layer::Current, k).max(0.0));
    Some(
        guids
            .into_iter()
            .map(|g| vtm_game::ui::hud::Member {
                key: i64::from(g),
                // `ACTOR_TYPE_HUMAN` is 2.
                human: h.int_field(g, IntField::Type) == 2,
                health: h.health(g),
                max_health: h.max_health(g),
                blood: stat(g, consts[0]),
                blood_pool: stat(g, consts[1]),
                mana: stat(g, consts[2]),
                mana_pool: stat(g, consts[3]),
                frenzy: stat(g, consts[4]),
                faith: stat(g, consts[5]),
                follow: h.int_field(g, IntField::Flags2) & vtm_game::ui::hud::FOLLOW_FLAG != 0,
            })
            .collect(),
    )
}

/// The worn slots of the inventory pane (element, slot).
const WORN_SLOTS: [(&str, vtm_game::rpg::items::Loc); 9] = {
    use vtm_game::rpg::items::Loc::*;
    [
        ("invhead", Head),
        ("invneck", Neck),
        ("invbody", Body),
        ("invrightweapon", RightWeapon),
        ("invleftweapon", LeftWeapon),
        ("invrightarm", RightArm),
        ("invleftarm", LeftArm),
        ("invrighthand", RightHand),
        ("invlefthand", LeftHand),
    ]
};

/// One inventory cell in pixels.
const CELL_PX: (f32, f32) = (27.0, 32.0);

/// The block of an item's icon picture the trade screen's display box draws: w × h, the
/// icon's cell size (27 across and 32 down per cell), taken from the picture's lower-left corner, its top-left at
/// ((W − w) / 2, (H − h) / 2) in the `W × H` box, each rounded towards zero: (x, y, w, h).
fn display_box_block(box_size: (i32, i32), cells: (u8, u8)) -> (i32, i32, u32, u32) {
    let w = CELL_PX.0 as i32 * i32::from(cells.0);
    let h = CELL_PX.1 as i32 * i32::from(cells.1);
    (
        (box_size.0 - w) / 2,
        (box_size.1 - h) / 2,
        w.max(0) as u32,
        h.max(0) as u32,
    )
}

/// The item whose icon covers the point (relative to the grid's top-left corner, y down) in a grid of the actor. Rows
/// count up from the grid's bottom row, the grid being its rows × 32 pixels high.
fn grid_item_at(
    items: &crate::live::items::Items,
    actor: i32,
    loc: vtm_game::rpg::items::Loc,
    point: (f32, f32),
) -> Option<i32> {
    use vtm_game::rpg::items::Place;
    let rows = loc.grid_size()?.1;
    let up = f32::from(rows) * CELL_PX.1 - point.1;
    if point.0 < 0.0 || up < 0.0 {
        return None;
    }
    let (cx, cy) = ((point.0 / CELL_PX.0) as i32, (up / CELL_PX.1) as i32);
    items.inventory(actor).into_iter().find(|&g| {
        items.item(g).is_some_and(|it| match it.place {
            Place::Grid { loc: l, cell, .. } if l == loc => {
                let (w, h) = it.template.cells();
                let (x, y) = (i32::from(cell.0), i32::from(cell.1));
                (x..x + i32::from(w)).contains(&cx) && (y..y + i32::from(h)).contains(&cy)
            }
            _ => false,
        })
    })
}

/// The rollover lines of a trade-list offer: the offer of
/// the listed stock entry with the values of its (rolled) template, identified; its weapon lines from the template
/// (the flags of id 238, the magazine size of id 160); the red name by the restriction rule alone.
fn trade_line_lines(
    live: &crate::live::Handle,
    viewer: i32,
    line: usize,
) -> Option<Vec<vtm_game::ui::rollover::Line>> {
    use vtm_game::rpg::items::rollover::{FirstMode, Form, Sources, lines};
    use vtm_game::rpg::items::{Item, ItemData, Place, flag};
    let rpg = live.rpg()?;
    let items = &rpg.items;
    let t = items.trade()?;
    let shop = items.shop(t.keeper)?;
    let entry = *shop.listed().get(line)?;
    let rolled = shop.entries.get(entry)?.offer.as_ref()?.rolled.clone();
    let item = Item {
        id: 0,
        flags: rolled.template.flags | flag::IDENTIFIED,
        amount: rolled.amount,
        effects: rolled.all_effects(),
        template: rolled.template.clone(),
        place: Place::Loose,
    };
    let weapon = (item.template.thing_type == Some(vtm_game::rpg::items::data::thing_type::WEAPON))
        .then(|| {
            live.run(|_, install| {
                vtm_game::world::modifiers::collect_template(
                    &item.template.name,
                    &install.tables.templates,
                )
                .ok()
                .map(|m| vtm_game::rpg::combat::data::WeaponData::from_mods(&m))
            })
            .flatten()
        })
        .flatten();
    let can_use = items.offer_restrictions_allow(viewer, &item.template);
    let text = |k: &str| live.string_table(k.as_bytes());
    let effect = |n: &[u8]| items.data.effect(n).cloned();
    let src = Sources {
        text: &text,
        effect: &effect,
    };
    Some(lines(
        &item,
        can_use,
        weapon.as_ref().map(FirstMode::offer),
        &src,
        Form::Offer,
    ))
}

/// The item worn in a slot of the actor (a TWOHANDED item fills its linked slot too, §3.2).
fn worn_item(
    items: &crate::live::items::Items,
    actor: i32,
    slot: vtm_game::rpg::items::Loc,
) -> Option<i32> {
    use vtm_game::rpg::items::{Place, flag};
    let worn = |s| {
        items.inventory(actor).into_iter().find(|&g| {
            items.item(g).is_some_and(|it| {
                it.place
                    == Place::Worn {
                        owner: actor,
                        slot: s,
                    }
            })
        })
    };
    worn(slot).or_else(|| {
        let other = worn(slot.linked()?)?;
        (items.flags(other) & flag::TWOHANDED != 0).then_some(other)
    })
}

/// The picture of a grid icon in a grid
/// element `grid_h` pixels high: row 0 is the grid's bottom row and the cell the icon's lower-left one, so the icon's
/// top-left lies 27 c across and 32 (r + h) above the grid's bottom edge; only the cell-size block from the picture's
/// lower-left corner is drawn; the hover element shows its `<name>_r` picture.
fn grid_icon_picture(
    grid_h: i32,
    cell: (u8, u8),
    cells: (u8, u8),
    icon: &[u8],
    hovered: bool,
) -> vtm_game::ui::Picture {
    let (_, _, bw, bh) = display_box_block((0, 0), cells);
    vtm_game::ui::Picture {
        image: if hovered {
            hover_icon_name(icon)
        } else {
            image_name(icon)
        },
        x: i32::from(cell.0) * CELL_PX.0 as i32,
        y: grid_h - i32::from(cell.1) * CELL_PX.1 as i32 - bh as i32,
        crop: Some((bw, bh)),
    }
}

/// The hover picture of an icon: `<name>_r` (with the extension of the icon's picture).
/// A missing picture draws nothing.
fn hover_icon_name(name: &[u8]) -> Vec<u8> {
    let full = image_name(name);
    let dot = full.iter().rposition(|&b| b == b'.').unwrap_or(full.len());
    [&full[..dot], b"_r", &full[dot..]].concat()
}

/// An image request name: the name with `.tga` added when it has no extension.
fn image_name(name: &[u8]) -> Vec<u8> {
    if name.contains(&b'.') {
        name.to_vec()
    } else {
        [name, b".tga"].concat()
    }
}

/// Sets a text box's text (one line, none for an empty text) when it changed.
fn set_text(p: &mut vtm_game::ui::Pane, e: usize, text: Vec<u8>) {
    let now = p.elems[e].text.lines.first().map(|l| &l.text);
    if text.is_empty() {
        if now.is_some() {
            p.set_lines(e, &[]);
        }
    } else if now != Some(&text) || p.elems[e].text.lines.len() != 1 {
        p.set_lines(e, &[text]);
    }
}

impl UiMenus {
    /// The game size of the run's display state: the input's game size (the cursor kept at its place) and the size
    /// the rollover and the world clicks map the cursor with.
    fn follow_display(&mut self, ctx: &mut Ctx) {
        let size = self.ui.host.display().output_size();
        if size != self.game_size {
            self.game_size = size;
            ctx.input.set_game_size(size.0, size.1);
        }
    }
}

/// The cursor's game-pixel position in the virtual screen.
fn game_to_virtual(input: &Input, game: (u32, u32)) -> (f32, f32) {
    let (x, y) = input.cursor();
    let sx = 640.0 / game.0.max(1) as f32;
    let sy = 480.0 / game.1.max(1) as f32;
    (x as f32 * sx, y as f32 * sy)
}

impl Menus for UiMenus {
    fn scenario_call_done(&mut self, ctx: &mut Ctx) {
        // `camera` rev 11 §6.1, `conversation` rev 7 §2.2, `natives codex` rev 11 §16.2: the panes a
        // scenario's call asks for (a `Release`'s status bar, a conversation start's screen, the pane setters) are
        // open within the call: a checkpoint after it in the same tick point lists them, and their `ui` events
        // carry the caller's `src` (`scenario`).
        self.command_src = Src::Scenario;
        self.script_commands(ctx);
        self.command_src = Src::Script;
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
    }

    fn open_main_menu(&mut self, ctx: &mut Ctx, _first: bool) {
        self.ui.set_mode(vtm_game::ui::Mode::Menu);
        self.ui.open_main_menu();
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        self.publish_draw_list();
    }

    fn open_lobby(&mut self, ctx: &mut Ctx) {
        self.ui.set_mode(vtm_game::ui::Mode::Menu);
        self.ui.open_lobby_after_game();
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        self.publish_draw_list();
    }

    fn session_end(&mut self, ctx: &mut Ctx) {
        // `menus` rev 14 §2.6 "Session end" (O, V16): the side panes and the description panes close when open,
        // and so does the subtitle pane of a cutscene (the status bar hidden); every other pane stays and writes
        // nothing. Then the pane changes of the scripts run as the location was left.
        let before = self.ui.take_events();
        self.dispatch(ctx, before);
        let cutscene = !self.ui.is_open(self.ui.status_bar_file());
        for file in [
            "inventoryPane.nui",
            "characterPane.nui",
            vtm_game::ui::rollover::DESC_SMALL,
            vtm_game::ui::rollover::DESC_LARGE,
            vtm_game::ui::rollover::DESC_LARGE_MP,
        ] {
            if self.ui.is_open(file) {
                self.ui.close(file);
            }
        }
        if cutscene && self.ui.is_open(vtm_game::rpg::conversation::SUBTITLE_PANE) {
            self.ui.close(vtm_game::rpg::conversation::SUBTITLE_PANE);
        }
        // Only the pane changes are written.
        let events: Vec<UiEvent> = self
            .ui
            .take_events()
            .into_iter()
            .filter(|e| matches!(e, UiEvent::Pane { .. }))
            .collect();
        self.dispatch(ctx, events);
        self.script_commands(ctx);
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
    }

    fn close_main_menu(&mut self, ctx: &mut Ctx) {
        self.ui.close("mainMenu.nui");
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        self.sound.borrow_mut().stop_music(ctx.events, ctx.t);
        // The theme is stopped: a later opening of the main menu (end of a game) starts it anew.
        self.ui.music_stopped();
        self.publish_draw_list();
    }

    fn main_menu_open(&self) -> bool {
        self.ui.is_open("mainMenu.nui")
    }

    fn load_screen(&mut self, ctx: &mut Ctx) -> bool {
        let before = self.ui.take_events();
        if !self.ui.open(LOAD_SCREEN) {
            self.dispatch(ctx, before);
            return false;
        }
        self.put_draw_list();
        self.ui.close(LOAD_SCREEN);
        // The load screen is not a pane: its open and close write no event.
        let after: Vec<UiEvent> = self
            .ui
            .take_events()
            .into_iter()
            .filter(|e| !matches!(e, UiEvent::Pane { pane, .. } if pane.eq_ignore_ascii_case("loadscreen")))
            .collect();
        self.dispatch(ctx, before);
        self.dispatch(ctx, after);
        true
    }

    /// The HUD opens at every level start. Its contents
    /// (portraits, bars, message log) belong to the HUD spec and are not drawn by this build.
    fn location_started(&mut self, ctx: &mut Ctx, request: &LocationRequest) {
        // `menus` rev 16 §2.6 "The old scene's end comes first" (O `m5/quest_chronicle` t 1311: the path a
        // `convended` handler starts at the chronicle change does not close the new status bar): the UI requests of
        // the old scene's end, queued before the new scene began, are carried out before steps 1 and 2.
        self.old_scene_end_commands(ctx);
        // camera §5: the scene's begin resets the camera to follow, out of any shot mode, so a hidden cursor
        // shows again (`conversation` §7.6 rev 4: "a new location's camera reset" also shows a cursor the
        // last pick of a conversation hid; the start's own scripts may enter a shot again, carried out below).
        self.shot_hidden = false;
        self.ui.set_cursor_shown(true);
        // `party` rev 10 §6.3: every location start fills the character pane for the controlled character.
        self.char_fill_at_start = true;
        // load §10: a location scene shows the string of key `<scene file stem>S` (a key the tables do not have
        // gives the key itself, `strings` §4: the developer start loads no chronicle string tables). Every
        // location start has its scene: a new game's first location and a loaded save's live location as well
        // (O: `m5/newgame` `frame_100` "That evening within the Convent...", `m4/saveload_endpause` after the load).
        let live = self.link.borrow().live.clone();
        let scene: Option<Vec<u8>> = match request {
            LocationRequest::DeveloperStart { scene, .. }
            | LocationRequest::SceneChange { scene, .. } => Some(scene.as_bytes().to_vec()),
            LocationRequest::NewGame
            | LocationRequest::LoadSave { .. }
            | LocationRequest::Network => live.as_ref().and_then(|l| l.live_location_scene()),
        };
        // `hud` §38, `menus` §10.3.1: a network game's location shows the multiplayer status bar and
        // escape menu (on the host also every later location its own travels begin, `session` §19 step 4).
        let hosting = live.as_ref().is_some_and(|l| l.0.net_host.get());
        self.ui
            .set_net_game(matches!(request, LocationRequest::Network) || hosting);
        let caption = scene.as_deref().and_then(caption_key).map(|key| {
            live.as_ref()
                .and_then(|l| l.string_table(&key))
                .unwrap_or(key)
        });
        self.ui.scene_begins(caption.as_deref());
        self.ui.set_mode(vtm_game::ui::Mode::Play);
        // saveload §4.2: a load closes the open panes (the status bar closes and opens again in the load tick).
        if matches!(request, LocationRequest::LoadSave { .. }) {
            for p in self.ui.open_panes() {
                self.ui.close(&format!("{p}.nui"));
            }
        }
        // menus §2.6 rev 6 "Scene begin": the layered panes close without events and the status bar opens with
        // an `open statusbarsp` event, whether or not it was open (O: `m5/newgame` t = 1201 and 3112).
        // `hud` rev 25 §38.6 point 2: the scene begin starts by building the bar for the program's part when its
        // build differs (a client at its first entry, a host at its own start, single player after a session).
        let part = if hosting {
            vtm_game::ui::BarBuild::Host
        } else if matches!(request, LocationRequest::Network) {
            vtm_game::ui::BarBuild::Client
        } else {
            vtm_game::ui::BarBuild::None
        };
        self.ui.scene_build(part);
        let bar = self.ui.status_bar_file();
        if !self.ui.scene_begin_panes(bar) {
            log::warn!("{bar} not found");
        }
        if self.ui.net_game() {
            self.ui.prepare_mp_bar();
        }
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        // The scene's `beginscene` scripts ran before the HUD opened; their pane requests follow it.
        self.script_commands(ctx);
        self.hud_was_open = false;
        self.update_hud();
        self.update_message_log();
        self.publish_draw_list();
    }

    fn input_step(&mut self, ctx: &mut Ctx) {
        self.early = EarlyInput::default();
        if ctx.mode != Mode::Game {
            return;
        }
        let keys = self.ui.party_keys(&pressed_keys(ctx.input));
        let of = |wanted: fn(&PartyKey) -> bool| -> Vec<PartyKey> {
            keys.iter().copied().filter(wanted).collect()
        };
        // The quick-use keys that reach the gameplay keys.
        let slots = of(is_quick_use);
        if !slots.is_empty() {
            let live = self.link.borrow().live.clone();
            if let Some(live) = live {
                for k in slots {
                    live.party_key(k);
                }
                self.link.borrow_mut().dirty = true;
            }
            self.early.quick_use = true;
        }
        // `hud` rev 17 §13.1 point 3: the discipline keys `1` … `6` are taken here too, before the UI update,
        // so the frame's target search tests the discipline they select.
        // Rev 21 §4.2: the discipline keys are handled only here, never by the UI update; they select a
        // discipline only while the world camera is in follow mode (the gameplay keys' condition).
        let discs = of(is_discipline);
        if !discs.is_empty() {
            let live = self.link.borrow().live.clone();
            if let Some(live) = live
                && discipline_keys_select(
                    live.run(|r, _| r.camera.mode())
                        .unwrap_or(vtm_game::camera::CameraMode::Other),
                )
            {
                for k in discs {
                    live.party_key(k);
                }
                self.link.borrow_mut().dirty = true;
            }
            self.early.discipline = true;
        }
        // `party` rev 14 §2.4, `camera` rev 12 §6.2: a switch by TAB or an F-key is complete in the
        // input step, so the released member's AI step, the new member's control and the camera's follow (blend or
        // not) all start in the key's frame, as `SetCurrentPlayer` at that tick point.
        let switches = of(is_switch);
        if !switches.is_empty() {
            let live = self.link.borrow().live.clone();
            if let Some(live) = live {
                for k in switches {
                    live.party_key(k);
                }
                self.link.borrow_mut().dirty = true;
            }
            self.early.switch = true;
        }
        // `animation` rev 19 §6.3, `hud` rev 14 §13.4 point 5 (V46, Q582): a left press on a worn slot
        // of the inventory pane is carried out in the input of the frame, before the thing updates, so a weapon it
        // wears is in place when they run (its clip and its blade trail in this frame's pose); the slot's rollover
        // follows at once, before this frame's pane update. Rev 21: every press goes to the hover element as
        // the last update found it, whether or not the cursor moved in this frame.
        self.early.worn_slot = self.worn_slot_press_in_input(ctx);
    }

    fn typed_chars(&mut self, ctx: &mut Ctx) {
        let chars: Vec<u32> = ctx
            .input
            .take_chars()
            .events
            .iter()
            .map(|&c| u32::from(c))
            .collect();
        if chars.is_empty() {
            return;
        }
        let events = self.ui.typed(&chars);
        self.dispatch(ctx, events);
        // The multiplayer character files a typed character wrote (`files` stream, `neutral dump` §6.5).
        if let Some(mp) = &mut self.ui.host.mp {
            crate::live::save::push_opens(ctx.events, ctx.t, mp.take_opens());
        }
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.ui.set_mode(match ctx.mode {
            Mode::Game | Mode::Covered => vtm_game::ui::Mode::Play,
            _ => vtm_game::ui::Mode::Menu,
        });
        // `startup loop` rev 11 §5.1: the frame's mode is fixed once, after its input step; a screen
        // opened or closed later in the frame (by the scripts' commands of the thing updates, carried out here, a
        // conversation's step, a UI callback) changes it from the next frame (O `c1/c1_haven_newyork` t 422: the
        // vault screen of a use order, the world drawn in that frame); one the input opens or closes changes the
        // frame itself. The trade screen's Done close (the input of the release frame, O `shop_ui` t 200) is input.
        let hidden_at_start = self.world_hidden();
        if !self.ui.is_open("descSmall.nui") {
            self.descs_before_adv = false;
        }
        self.frame_rate_line();
        let done = std::mem::take(&mut self.done_clicked);
        if done {
            self.link
                .borrow_mut()
                .commands
                .push(crate::live::UiCommand::Pane {
                    file: "buySellPane.nui".to_owned(),
                    open: false,
                });
        }
        self.script_commands(ctx);
        let hidden_after_scripts = self.world_hidden();
        let done_closed = done && hidden_at_start && !hidden_after_scripts;
        self.backpack_option();
        let mut input = self.frame_input(ctx);
        ctx.input.set_overlay(self.overlay_keys());
        if matches!(ctx.mode, Mode::Game | Mode::Covered) {
            self.graphics_lines();
            self.graphics_keys(&mut input.keys);
        }
        let early = std::mem::take(&mut self.early);
        // The worn-slot press of the input step is read again by this frame's item clicks.
        self.early.worn_slot = early.worn_slot;
        // What the input step carried out does not act again.
        let ui = &self.ui;
        input.keys.retain(|&k| {
            !ui.party_key(k).is_some_and(|p| {
                early.quick_use && is_quick_use(&p)
                    || early.discipline && is_discipline(&p)
                    || early.switch && is_switch(&p)
            })
        });
        self.handle_input(ctx, input);
        // `startup loop` rev 14 §5.1 (V63; O `conv_choice` t 178): a conversation aborted by the escape key
        // ends inside the input step, its owner's `convended` runs there, and a screen that handler opens (the trade
        // screen of `ExecuteBuySell`) changes the mode of the same frame: its commands are carried out now. Rev 15:
        // likewise an answer picked by click or key, whose `convchosen` runs in the input step.
        if std::mem::take(&mut self.conv_callback_in_input) {
            self.script_commands(ctx);
        }
        // `startup loop` rev 6 §5.1: whether this frame draws the world, as the screens stand at the world
        // drawing: after the input of the frame (O `m5/ui_specmaint3_probe`: the character pane a key opens at t 107
        // beside the inventory pane, no torch draw from t 107) and before the conversation's step, whose screens open
        // after the drawing (O `m6/cutscene_weapon_probe18`: the trade screen a conversation's end opens at t 237, the
        // torch draws of t 237, none from t 238).
        let hidden_after_input = self.world_hidden();
        let hidden_at_draw = if done_closed || hidden_after_input != hidden_after_scripts {
            hidden_after_input
        } else {
            hidden_at_start
        };
        // The conversation's step of the game frame.
        if matches!(ctx.mode, Mode::Game | Mode::Covered) {
            let (conv, now) = {
                let l = self.link.borrow();
                (l.conv.clone(), l.game_ms)
            };
            if let Some(c) = conv {
                c.update(now);
                self.link.borrow_mut().dirty = true;
                let live = self.link.borrow().live.clone();
                if let Some(h) = live {
                    h.take_dialogue();
                }
            }
        }
        self.script_commands(ctx);
        // The world rollover, after the pane update of this frame and after the conversation's
        // step: the conversation update runs before the world is drawn and the UI update after it,
        // so a camera release and a status bar opened
        // by a conversation's end (its `convended`) are in place for this frame's target search (O
        // `c1/c1_stage2_prague_vienna` t 157, `lv_hhx1` t 159: `open descsmall` in the frame of the release).
        self.world_rollover(ctx);
        let events = self.ui.take_events();
        if !events.is_empty() {
            self.dispatch(ctx, events);
        }
        // The player's clicks on the game view are taken by the next game frame on this frame's
        // rollover target, while the mouse belongs to gameplay.
        self.publish_click_context(ctx);
        self.voice_subtitle_end(ctx);
        self.shop_closed(ctx);
        self.story_screens_closed(ctx);
        self.update_hud();
        self.update_feed_bar(ctx);
        self.update_item_panes();
        self.update_party_panes();
        self.update_vault();
        self.update_item_pictures();
        self.disc_carry_cursor();
        self.update_message_log();
        self.update_journal();
        self.update_effect_icons(ctx.clock.game_ms() as i64);
        self.advancing = self
            .link
            .borrow()
            .live
            .as_ref()
            .and_then(|h| h.rpg())
            .is_some_and(|r| r.party.advancing().is_some());
        self.publish_draw_list();
        // A screen closed later in the update (the advancement screen's OK or ENTER, O `m6/party_advance2` t 232,
        // `m5/ui_specmaint3_probe` t 92: torch draws in the closing frame) no longer covers the drawing.
        let hidden = hidden_at_draw && self.world_hidden();
        self.publish_world_hidden(hidden);
        self.sound_sector_at_return();
        // `menus` §2.4 rev 9: the save or load dialog requested in this frame (escape menu Save / Load,
        // `CodexSequence.SaveGame`) opens at the end of the frame; the panes it covers were updated in this frame.
        self.ui.end_of_frame();
        let events = self.ui.take_events();
        if !events.is_empty() {
            self.dispatch(ctx, events);
        }
        // `menus` §2.4 rev 10, `hud` §13.4 point 4: the advancement screen requested in this frame opens
        // now; its `open` events carry this frame's tick, its elements are first compared in the next frame. The
        // opened panes are filled at once (their "+" buttons are shown for that compare). Rev 11 (`natives seq`
        // rev 6 §1.4, also for a driver's call at a tick point): it opens after this frame is drawn, so the draw list
        // of this frame, published above, stays without the screen; the screen is first drawn in the next frame.
        let opened = !self.frame_end_panes.is_empty();
        // `menus` rev 19 §2.6: a small description pane open when the advancement screen opens is not the
        // screen's (it stays open at the screen's close, [`UiCommand::ScreenDescClose`]).
        if !self.ui.is_open("descSmall.nui") {
            self.descs_before_adv = false;
        } else if self.frame_end_panes.iter().any(|f| f == "statusBarADV.nui")
            && !self.ui.is_open("statusBarADV.nui")
        {
            self.descs_before_adv = true;
        }
        // `menus` rev 21 §2.2: the advancement screen starts a new layer; its panes open in it, so a
        // description pane opened before it (the world rollover's of this frame) is a pane of the covered status-bar
        // layer: not drawn, not updated, its fade standing still, a hide doing nothing to it, until the OK closes the
        // layer again.
        if self.frame_end_panes.iter().any(|f| f == "statusBarADV.nui")
            && !self.ui.is_open("statusBarADV.nui")
        {
            self.ui.push_screen_layer();
        }
        for file in std::mem::take(&mut self.frame_end_panes) {
            self.ui.open(&file);
            for e in self.ui.take_events() {
                match e {
                    UiEvent::Pane { op, pane } => {
                        ctx.events
                            .pane(ctx.t, Src::Script, op == vtm_game::ui::PaneOp::Open, &pane)
                    }
                    other => self.dispatch(ctx, vec![other]),
                }
            }
        }
        if opened {
            self.update_party_panes();
        }
    }

    fn pauses_game(&self) -> bool {
        // The advancement screen pauses a single-player game from the frame after the one it
        // opened in (it opens at the end of its request frame; O `advance`: game_ms advances in the request frame).
        // The reading screen pauses the game until it closes.
        // `messages seq` §9.3: in a network game the reading screen does not pause the game.
        self.ui.pauses_game()
            || self.advancing
            || (self.ui.is_open(crate::live::story::READING_PANE) && !self.ui.net_game())
    }

    fn shutdown(&mut self, _ctx: &mut Ctx) {
        self.ui.host.write_at_quit();
        if let Some(mp) = &mut self.ui.host.mp {
            mp.finish_sessions();
        }
    }

    fn closing(&mut self, ctx: &mut Ctx) {
        // `mp save` §6.1 item 2: a program closed while in a session writes its character file.
        if let Some(mp) = &mut self.ui.host.mp {
            mp.program_closing();
            crate::live::save::push_opens(ctx.events, ctx.t, mp.take_opens());
        }
    }

    fn open_credits(&mut self, ctx: &mut Ctx) {
        // natives_seq §6.4: the end of the game shows the credits over the main menu just opened (`menus` §10.6:
        // a new layer, music `DA_Boss_2`; closed by the button, a key or by time, back to the main menu).
        self.ui.open_credits();
        let events = self.ui.take_events();
        self.dispatch(ctx, events);
        self.publish_draw_list();
    }

    fn covers_game(&self) -> bool {
        // `hud` rev 9 §21.3: the open city map covers the world too.
        COVERING.iter().any(|s| self.ui.is_open(s))
            || self
                .link
                .borrow()
                .live
                .as_ref()
                .and_then(city_map_of)
                .is_some_and(|m| self.ui.is_open(&m))
    }

    fn open_panes(&self) -> Vec<String> {
        self.ui.open_panes()
    }

    fn pane_open(&self, layout_file: &str) -> bool {
        self.ui.is_open(layout_file)
    }

    fn resolve_target(&self, target: &Target) -> Option<(f32, f32)> {
        match target {
            Target::Element { element, offset } => {
                let (x, y) = self.ui.element_centre(&element.pane, &element.name)?;
                // scenario_format §6.4 (revision 6): the offset may carry a fraction, handed on in single precision.
                let (dx, dy) = offset.map_or((0.0, 0.0), |o| (o[0], o[1]));
                let (x, y) = (f64::from(x) + dx, f64::from(y) + dy);
                (x.is_finite() && y.is_finite()).then_some((x as f32, y as f32))
            }
            Target::ListLine { list_line } => self
                .ui
                .list_line_centre(&list_line.pane, &list_line.name, list_line.line as usize)
                .map(|(x, y)| (x as f32, y as f32)),
            Target::ListFirstVisible { list_first_visible } => self
                .first_visible_line(&list_first_visible.pane, &list_first_visible.name)
                .map(|(x, y)| (x as f32, y as f32)),
            _ => None,
        }
    }

    fn cursor_carries_item(&self) -> bool {
        self.items_actor()
            .is_some_and(|(h, a)| h.rpg().is_some_and(|r| r.items.hand(a).is_some()))
    }

    fn item_icon(&self, owner: i32, item: crate::hooks::ItemSel<'_>) -> Option<(f32, f32)> {
        self.icon_point(owner, item)
    }

    fn answer_list_shown(&self) -> bool {
        use vtm_game::rpg::conversation::{ANSWER_LIST, CONVERSATION_PANE};
        let _ = ANSWER_LIST;
        self.ui.is_open(CONVERSATION_PANE) && self.answers > 0 && self.link.borrow().list_complete
    }
}

/// `hud` rev 21 §4.2: whether the discipline keys of the input step (taken there, never by the UI
/// update) select a discipline with the world camera in `mode`: only in follow mode.
fn discipline_keys_select(mode: vtm_game::camera::CameraMode) -> bool {
    mode == vtm_game::camera::CameraMode::Follow
}
