//! User interface runtime: panes, widgets, hover, input routing, sounds and the menu flows.
//!
//! [`Ui`] holds the panes built from `.nui` layouts, the layer stack and the on-top group,
//! and runs one UI frame per [`Ui::update`]: the frame's mouse, key and character input acts on the
//! cursor pane and hover element of the previous frame, then the UI update advances fades and timed messages
//! and recomputes the cursor pane and the hover element. The frame's [`UiEvent`]s are returned: pane events of
//! the `ui` stream, sound and music requests and requests to the rest of the game.
//!
//! Drawing is not done here: [`Ui::draw_list`] describes what is shown (panes in order, element rectangles,
//! states, images and text rows, timed messages) for the 2D pass.

pub mod console;
pub mod detail;
pub mod discpane;
pub mod draw;
pub mod events;
pub mod host;
pub mod hud;
mod keybinds;
pub mod messages;
pub mod mp;
pub mod pane;
mod quality;
pub mod rollover;
mod screens;
pub mod st;
pub mod text;
pub mod world_input;

use std::collections::HashMap;

use vtm_formats::config::bindings::{Action, Context};
use vtm_formats::nui::{self, ElementKind, Variant};
use vtm_platform::input::{Dik, Trigger};

pub use draw::{
    CursorImage, DrawList, ElementDraw, IconDraw, ImageRef, MessageDraw, PaneDraw, TextRow,
    UiPresenter, image_sources,
};
pub use events::{PaneOp, PartyKey, Request, UiEvent, UiSound, UiSoundSink, forward_sounds};
pub use host::{DefaultHost, InstallAssets, UiAssets, UiHost};
pub use messages::ScreenMessage;
pub use mp::MpHost;
pub use pane::{ButtonState, Fade, Pane, Picture};
pub use rollover::{WorldHover, WorldTarget};
pub use st::{StActor, StLists, StStatus, StTemplate, StTool};

use text::Metrics;

/// Which part of the game runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Menus without a running game.
    Menu,
    /// A running game (play and conversation modes).
    Play,
}

/// A press of a key, or of a mouse button other than the primary two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    /// Either Enter key.
    Enter,
    /// Any other input. What it does in play is up to the player's key bindings.
    Other(Trigger),
}

impl From<Trigger> for Key {
    fn from(t: Trigger) -> Key {
        match t {
            Trigger::Key(Dik::ESCAPE) => Key::Escape,
            Trigger::Key(Dik::RETURN | Dik::NUMPADENTER) => Key::Enter,
            t => Key::Other(t),
        }
    }
}

/// The party system's key of an action. Regrouping is not one: it also needs the status bar and the run modifier.
fn party_key(a: Action) -> Option<PartyKey> {
    Some(match a {
        Action::NextMember => PartyKey::NextMember,
        Action::Member1 => PartyKey::Slot(0),
        Action::Member2 => PartyKey::Slot(1),
        Action::Follow => PartyKey::Follow,
        Action::StanceOffensive => PartyKey::Stance(0),
        Action::StanceNeutral => PartyKey::Stance(1),
        Action::StanceDefensive => PartyKey::Stance(2),
        Action::QuickItem1 => PartyKey::QuickUse(0),
        Action::QuickItem2 => PartyKey::QuickUse(1),
        Action::QuickItem3 => PartyKey::QuickUse(2),
        Action::QuickItem4 => PartyKey::QuickUse(3),
        Action::QuickItem5 => PartyKey::QuickUse(4),
        Action::Discipline1 => PartyKey::Discipline(1),
        Action::Discipline2 => PartyKey::Discipline(2),
        Action::Discipline3 => PartyKey::Discipline(3),
        Action::Discipline4 => PartyKey::Discipline(4),
        Action::Discipline5 => PartyKey::Discipline(5),
        Action::Discipline6 => PartyKey::Discipline(6),
        _ => return None,
    })
}

/// The input of one frame.
#[derive(Clone, Debug, Default)]
pub struct FrameInput {
    /// The new cursor position in the virtual screen (origin top left, y down), when it moved.
    pub cursor: Option<(f32, f32)>,
    /// The left button went down in this frame.
    pub left_pressed: bool,
    /// The left button went up in this frame.
    pub left_released: bool,
    /// Key presses of this frame, in order.
    pub keys: Vec<Key>,
    /// Typed characters of this frame, in order.
    pub chars: Vec<u32>,
    /// The real-time accumulator delta of this frame in ms.
    pub real_dt_ms: f64,
    /// The game's millisecond clock (text cursor blink, §5.7).
    pub game_ms: u64,
    /// The clipboard text, for Ctrl+V in edit fields.
    pub clipboard: Option<Vec<u8>>,
    /// A Shift key (left or right) is held: a Tab character is then Shift+Tab.
    pub shift_held: bool,
    /// An input of [`Action::RunModifier`] is held: regrouping then clears the follow flags.
    pub run_held: bool,
    /// The left and the right arrow key are held (`LEFT`, `RIGHT`: the keyboard device's down state in this frame,
    /// not key presses): the turn keys of the multiplayer character view.
    pub turn_keys: (bool, bool),
    /// The game-time step of this frame in ms (`startup loop` §5.3; 33 under the pinned clock, 0 while the game
    /// is paused): the character view's animation step.
    pub game_dt_ms: f64,
}

type PaneId = usize;

/// The shipped page the engine's own option pages are made from.
const ADV_PAGE: &str = "optionsDisplayAdv.nui";

/// The sound a left-button press requests for the kind of the hover element: it depends only on the kind.
pub fn press_sound(kind: ElementKind) -> Option<UiSound> {
    matches!(
        kind,
        ElementKind::Button
            | ElementKind::CheckBox
            | ElementKind::DisciplineSlot
            | ElementKind::TextListBox
            | ElementKind::ScrollBar
            | ElementKind::ScrollSlider
    )
    .then_some(UiSound::ButtonDepress)
}

/// The sound a left-button release requests for the kind of the hover element.
pub fn release_sound(kind: ElementKind) -> Option<UiSound> {
    matches!(
        kind,
        ElementKind::Button | ElementKind::CheckBox | ElementKind::DisciplineSlot
    )
    .then_some(UiSound::ButtonRelease)
}

/// What activates an element: `press`, `release`, `drag`, `press(page)`, `press(page)/release(step)`,
/// `press(select)`, `press(focus)` or `-`. `opConOKButton` and `opConCancelButton` act on the press.
pub fn activation(el: &pane::Elem) -> &'static str {
    match el.kind() {
        ElementKind::Button if screens::PRESS_BUTTONS.contains(&el.name.as_str()) => "press",
        ElementKind::Button => "release",
        ElementKind::CheckBox => "press",
        ElementKind::ScrollSlider => "drag",
        ElementKind::ScrollBar if el.stepped() => "press(page)/release(step)",
        ElementKind::ScrollBar => "press(page)",
        ElementKind::TextListBox => "press(select)",
        ElementKind::Edit => "press(focus)",
        _ => "-",
    }
}

/// Panes the game opens into the on-top group whatever their layout says, and that the cursor never hits: never the
/// cursor pane, nothing hovered, mouse events and keys go to the pane below or to gameplay as if it were not open.
const NEVER_HIT: [&str; 1] = ["subtitle"];

/// The HUD panes, which pass key presses on to the gameplay keys; the multiplayer status bar as the
/// single-player one while its chat line is not typed into.
const HUD_PANES: [&str; 15] = [
    "statusbarsp",
    "statusbarmp",
    // The storyteller's bar and panes.
    "statusbarst",
    "stactorpane",
    "stobjectpane",
    "stcontrolpane",
    "stlocationpane",
    "stscenepane",
    "statusbaradv",
    "inventorypane",
    "characterpane",
    "questpane",
    "disciplinepane",
    "buysellpane",
    "vaultpane",
];

/// The five panes whose art every scene begin chooses: built again in the other
/// art when the chronicle's flag word selects it.
const HUD_ART_PANES: [&str; 5] = [
    "inventoryPane.nui",
    "characterPane.nui",
    "questPane.nui",
    "disciplinePane.nui",
    "statusBarSP.nui",
];

/// The three builds of the status bar, chosen by the program's part in a network
/// session: none (`descLargeSP`, `statusBarSP`, `descSmall`), client (`descLargeMP`, `statusBarMP`, `descSmall`) and
/// host (the client's and the storyteller's bar `statusBarST`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarBuild {
    #[default]
    None,
    Client,
    Host,
}

impl BarBuild {
    /// The large description pane of the build.
    pub fn desc_large(self) -> &'static str {
        match self {
            BarBuild::None => rollover::DESC_LARGE,
            BarBuild::Client | BarBuild::Host => rollover::DESC_LARGE_MP,
        }
    }

    /// The layouts of the build's panes, in the order they are built.
    pub fn files(self) -> &'static [&'static str] {
        match self {
            BarBuild::None => &[
                rollover::DESC_LARGE,
                "statusBarSP.nui",
                rollover::DESC_SMALL,
            ],
            BarBuild::Client => &[
                rollover::DESC_LARGE_MP,
                "statusBarMP.nui",
                rollover::DESC_SMALL,
            ],
            BarBuild::Host => &[
                rollover::DESC_LARGE_MP,
                "statusBarMP.nui",
                st::BAR,
                rollover::DESC_SMALL,
            ],
        }
    }
}

/// The screens whose opening shows a hidden mouse cursor (`conversation` §7.6 rev 4: a screen that first
/// closes all others).
const CURSOR_SHOWING: [&str; 5] = ["buysellpane", "spsave", "spload", "options", "statusbaradv"];

/// The duration of an end-game notice: two hours.
const END_NOTICE_MS: f64 = 2.0 * 3600.0 * 1000.0;

/// The UI runtime.
pub struct Ui<H: UiHost> {
    pub host: H,
    assets: Box<dyn UiAssets>,
    layouts: HashMap<String, Option<nui::Layout>>,
    /// The art of the last build of the character pane in this run: the art the next
    /// build's soak slices read; `None` before the first build (plain).
    character_art: Option<bool>,
    panes: Vec<Option<Pane>>,
    /// Panes kept for the whole run, by stem.
    persistent: HashMap<String, PaneId>,
    layers: Vec<Vec<PaneId>>,
    ontop: Vec<PaneId>,
    mode: Mode,
    frame: u64,
    real_ms: f64,
    game_ms: u64,
    cursor: (f32, f32),
    /// The mouse cursor is shown (drawn); hit tests do not depend on it (`set_cursor_shown`).
    cursor_shown: bool,
    left_held: bool,
    cursor_pane: Option<PaneId>,
    hover: Option<(PaneId, usize)>,
    /// The hover element the hint rule last saw (`hud` §13.4 rev 3: the remembered element, compared only
    /// in frames with a cursor pane).
    hint_hover: Option<(PaneId, usize)>,
    /// The item icon the hint rule last saw under the cursor inside the remembered element (`hud` rev 14 §13.4
    /// point 5: the pack's icons are elements of their own; [`UiHost::hover_item`]).
    hint_item: Option<i64>,
    /// The fade requests made now come **before** the pane update of this frame.
    before_update: bool,
    /// The real time step of this frame's UI update.
    frame_dt: f64,
    /// The game-time step of this frame's UI update ([`FrameInput::game_dt_ms`]).
    game_dt: f64,
    /// The turn keys held in this frame ([`FrameInput::turn_keys`]).
    turn_keys: (bool, bool),
    /// The description panes' shared state: shown (true) or hidden (false, at the start).
    pub(crate) descs_shown: bool,
    /// The build the status bar has: for none at the start.
    bar_build: BarBuild,
    /// The art of the five HUD panes ([`HUD_ART_PANES`]): the modern-day art when true (`menus` §2.6 rev 18
    /// "Pane art"); plain at the engine start, chosen again at every scene begin.
    art_md: bool,
    /// The art of the five changed at a scene begin and the status bar was built again in it (`hud` rev 19 §7,
    /// Q1052): taken by the HUD, whose stance radios then come up unchecked.
    pub art_changed: bool,
    /// A show request of this frame already faded the panes in (the large pane of the same request follows).
    pub(crate) descs_shown_now: bool,
    pressed: Option<(PaneId, usize)>,
    /// The slider captured by a press.
    capture: Option<(PaneId, usize)>,
    dragging: bool,
    press_move: (f32, f32),
    discard_keys: bool,
    /// A Shift key is held in this frame (Shift+Tab, §7.4).
    shift_held: bool,
    /// [`FrameInput::run_held`].
    run_held: bool,
    events: Vec<UiEvent>,
    /// The panes a fade-out's end closed, with the frame: such a close is no
    /// pane-close request, so a reopening in the same frame takes its `close` event back.
    fade_closed: Vec<(PaneId, u64)>,
    music: Option<String>,
    messages: Vec<ScreenMessage>,
    clipboard: Option<Vec<u8>>,
    screens: screens::State,
    /// The multiplayer screens' state.
    mp: mp::State,
    /// The storyteller's screens' state.
    st: st::State,
    /// The world rollover.
    rollover: rollover::RolloverState,
    /// The cursor image set by the game (`None`: the default pointer).
    pub cursor_image: Option<draw::CursorImage>,
    /// Icons the game draws before the panes (the status bar's effect icons, `hud` §5).
    pub icons: Vec<draw::IconDraw>,
}

impl<H: UiHost> Ui<H> {
    pub fn new(assets: Box<dyn UiAssets>, host: H) -> Ui<H> {
        Ui {
            host,
            assets,
            layouts: HashMap::new(),
            character_art: None,
            panes: Vec::new(),
            persistent: HashMap::new(),
            layers: vec![Vec::new()],
            ontop: Vec::new(),
            mode: Mode::Menu,
            frame: 0,
            real_ms: 0.0,
            game_ms: 0,
            cursor: (320.0, 240.0),
            cursor_shown: true,
            left_held: false,
            cursor_pane: None,
            hover: None,
            hint_hover: None,
            hint_item: None,
            before_update: false,
            frame_dt: 0.0,
            game_dt: 0.0,
            turn_keys: (false, false),
            descs_shown: false,
            bar_build: BarBuild::None,
            art_md: false,
            art_changed: false,
            descs_shown_now: false,
            pressed: None,
            capture: None,
            dragging: false,
            press_move: (0.0, 0.0),
            discard_keys: false,
            shift_held: false,
            run_held: false,
            events: Vec::new(),
            fade_closed: Vec::new(),
            music: None,
            messages: Vec::new(),
            clipboard: None,
            screens: screens::State::default(),
            mp: mp::State::default(),
            st: st::State::default(),
            rollover: rollover::RolloverState::default(),
            cursor_image: None,
            icons: Vec::new(),
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Public control
    // ---------------------------------------------------------------------------------------------------------

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// The cursor position (virtual screen).
    pub fn cursor(&self) -> (f32, f32) {
        self.cursor
    }

    /// Shows or hides the mouse cursor. Hiding only stops the cursor from being drawn: it keeps its position and moves,
    /// and the cursor pane, the hover element and the mouse events are found exactly as with a shown cursor (§3.2 rev
    /// 5, D). The conversation hides it with the answer pane; the SPACE skips of
    /// `conv_choice` with the cursor left on the subtitle strip after a pick work because the subtitle pane is never
    /// hit ([`NEVER_HIT`]).
    pub fn set_cursor_shown(&mut self, shown: bool) {
        self.cursor_shown = shown;
    }

    /// Whether the mouse cursor is shown.
    pub fn cursor_shown(&self) -> bool {
        self.cursor_shown
    }

    /// Takes the events produced outside [`Ui::update`] (by the public open/close calls between frames).
    pub fn take_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.events)
    }

    /// The sound system stopped the music the UI last requested (the main menu closed for a game start, or every
    /// voice stopped on the return to the main menu): the next music request of a screen starts it anew.
    pub fn music_stopped(&mut self) {
        self.music = None;
    }

    /// Opens the main menu: every pane of every layer closes, one layer holds only `mainMenu.nui`, its
    /// music applies and a version line is shown.
    pub fn open_main_menu(&mut self) {
        self.mp.net_game = false;
        screens::open_main_menu(self);
    }

    /// Whether the UI shows a network game: the multiplayer status bar and
    /// escape menu instead of the single-player ones.
    pub fn net_game(&self) -> bool {
        self.mp.net_game
    }

    /// A network game's location begins (true) or the network game is over (false).
    pub fn set_net_game(&mut self, on: bool) {
        if !on {
            st::reset(self);
        }
        self.mp.net_game = on;
    }

    /// Whether the host's storyteller bar is the shown bar.
    pub fn storyteller_mode(&self) -> bool {
        self.mp.net_game && self.st.mode
    }

    /// The status bar's layout of the running game: `statusBarMP.nui` in a network game, else `statusBarSP.nui`.
    pub fn status_bar_file(&self) -> &'static str {
        if self.mp.net_game && self.st.mode {
            st::BAR
        } else if self.mp.net_game {
            "statusBarMP.nui"
        } else {
            "statusBarSP.nui"
        }
    }

    /// The status bar's lower-case stem ([`Ui::status_bar_file`]).
    pub fn status_bar_stem(&self) -> &'static str {
        if self.mp.net_game && self.st.mode {
            st::BAR_STEM
        } else if self.mp.net_game {
            "statusbarmp"
        } else {
            "statusbarsp"
        }
    }

    /// A network game was left for the lobby: every pane closes and the lobby opens again
    /// in LAN room mode.
    pub fn open_lobby_after_game(&mut self) {
        mp::lobby_after_game(self);
    }

    /// The multiplayer status bar was opened by a scene begin: its chat line takes ENTER and the
    /// storyteller button is hidden on a client.
    pub fn prepare_mp_bar(&mut self) {
        mp::prepare_bar(self);
    }

    /// Opens the credits on a new layer, as `mmCreditsButton` does (the end of the game opens them over the
    /// main menu, `natives seq` §6.4).
    pub fn open_credits(&mut self) {
        screens::open_credits(self);
    }

    /// A scene begins (§2.6 rev 6 "Scene begin": a location start or entry, a scene change inside a location, the
    /// scene start after a load), before the new scene's start scripts: every open pane of every layer closes and
    /// the layers are removed, the on-top group staying as it is; then the status-bar pane `status_bar` opens in the
    /// new bottom layer. The closes write no event (as the goldens show); the open always writes its `open` event,
    /// also when the bar was open before. Returns false when the status-bar layout does not exist.
    /// Q1253 (`neutral dump` rev 27 §6.4: the `close descsmall` of `c1/c1_stage3_vienna_prague2` t 149 is a
    /// real pane change): an open description pane (`descSmall.nui`, `descLargeSP.nui`) is closed with its `close`
    /// event (every golden scene begin that finds one open writes it:
    /// `c1/c1_stage2_prague_vienna` t 167, `c1/c1_stage3_vienna_prague2` t 149, `m6/teleport_probe18` t 235).
    pub fn scene_begin_panes(&mut self, status_bar: &str) -> bool {
        // `menus` rev 19 §2.6 "Stream form": an art change frees the five HUD panes as the scene begin's
        // first step, before step 1; a pane open when it is freed closes the ordinary way, with its `close` event. Rev
        // 20: freed in the order inventory, character, quest, discipline, status bar, all of them before any is
        // built again (the art is taken by [`Self::choose_art`] after the closes).
        if self.host.md_art() != self.art_md {
            for file in self.art_panes() {
                if let Some(id) = self.find_open(&pane::stem_of(file)) {
                    self.close_id(id);
                }
            }
        }
        for file in [rollover::DESC_SMALL, self.desc_large_file()] {
            if let Some(id) = self.find_open(&pane::stem_of(file)) {
                self.close_id(id);
            }
        }
        let mark = self.events.len();
        let layered: Vec<PaneId> = self.layers.iter().flatten().copied().collect();
        for id in layered.into_iter().rev() {
            self.close_id(id);
        }
        self.events.truncate(mark);
        self.layers = vec![Vec::new()];
        // `hud` §13.4 rev 3: the closing of all HUD panes sets the description panes' state hidden; rev 21 §13.2:
        // it ends a running 1.5 s mode.
        self.descs_shown = false;
        self.rollover.cancel_large();
        // `menus` §2.6 rev 18 "Pane art": the art of the five is chosen at the scene begin's first step;
        // the order inside the begin makes no visible difference here.
        self.choose_art();
        match self.pane_id(status_bar) {
            Some(id) => {
                self.open_id(id);
                true
            }
            None => false,
        }
    }

    /// The build the status bar has.
    pub fn bar_build(&self) -> BarBuild {
        self.bar_build
    }

    /// The large description pane of the bar's build: `descLargeMP.nui` in a network build,
    /// `descLargeSP.nui` in the build for none.
    pub fn desc_large_file(&self) -> &'static str {
        self.bar_build.desc_large()
    }

    /// The start of every scene begin, before the pane-art choice and before
    /// [`Ui::scene_begin_panes`]: the program's part (`part`) is compared with the bar's build; when they differ every
    /// pane of the old build is freed (an open one closing the ordinary way first) and the bar is built anew for the
    /// part, with the descriptions state hidden and no 1.5 s mode running (point 5: so no description pane opens at
    /// an entry by itself); when they are equal nothing is built. Whether the build changed.
    pub fn scene_build(&mut self, part: BarBuild) -> bool {
        if part == self.bar_build {
            return false;
        }
        for file in self.bar_build.files() {
            if let Some(id) = self.find_open(&pane::stem_of(file)) {
                self.close_id(id);
            }
        }
        self.bar_build = part;
        for file in part.files() {
            // A pane of a former build of the same name (a later session's change) is built anew in its place.
            let stem = pane::stem_of(file);
            match self.persistent.get(&stem).copied() {
                Some(id) => {
                    if let Some(p) = self.build_pane(file) {
                        self.panes[id] = Some(p);
                    }
                }
                None => {
                    let _ = self.pane_id(file);
                }
            }
        }
        self.descs_shown = false;
        self.rollover.cancel_large();
        // Point 2: the host's build ends by showing the multiplayer bar (character mode, `storyteller` §2); the
        // scene begin's step 1 closes it without an event and step 2 opens it again (O: two `open statusbarmp` in
        // the tick on every original host, one on every client).
        if part == BarBuild::Host
            && let Some(id) = self.pane_id("statusBarMP.nui")
        {
            self.open_id(id);
        }
        true
    }

    /// Opens the save dialog at once.
    pub fn open_save_dialog(&mut self) {
        screens::open_save(self);
    }

    /// Requests the save dialog as the script call `CodexSequence.SaveGame` does: it opens at the end of
    /// the frame, after the frame's UI update ([`Ui::end_of_frame`], §2.4 rev 9).
    pub fn request_save_dialog(&mut self) {
        screens::request_save(self);
    }

    /// The end of a frame, after its UI update (pane update, description-pane rules, world rollover):
    /// the save or load dialog requested in the frame (escape menu Save / Load, `CodexSequence.SaveGame`) opens now,
    /// so the panes it covers were still updated in this frame and are covered from the next. Its events are taken
    /// with [`Ui::take_events`] and carry this frame's tick.
    pub fn end_of_frame(&mut self) {
        screens::end_of_frame(self);
    }

    /// Sets the status bar's four pane check boxes from their panes as they stand now, and
    /// hides them and the map button while the trade or vault screen is open. Done in every UI update; the host
    /// calls it again before it takes the draw list, after the scripts of the frame.
    pub fn sync_status_bar_boxes(&mut self) {
        screens::sync_status_bar_boxes(self);
    }

    /// Closes the reset set of `menus` §10.4.1 (the escape menu, the save dialog, the console, the city map, the
    /// shop, the vault, the advancement screen); the vault screen's opening does this.
    pub fn close_reset_set(&mut self) {
        screens::close_reset_set(self);
    }

    /// Opens the reading screen `file`: every open pane closes, then the screen opens.
    /// Whether the game's status bar ([`Ui::status_bar_file`]) was open at this moment is kept for the screen's close
    /// ([`Ui::reading_screen_closed`]). Returns false when the layout does not exist.
    pub fn open_reading_screen(&mut self, file: &str) -> bool {
        let bar = self.is_open(self.status_bar_file());
        for stem in self.open_panes() {
            self.close(&stem);
        }
        self.screens.reading_bar = Some(bar);
        self.open(file)
    }

    /// The reading screen opened by [`Ui::open_reading_screen`] has closed (its OK button, the cancel key or any other
    /// way). The status bar of the game's build opens again when it
    /// was open at the moment the screen opened; the other panes the opening closed stay closed, and a bar that was
    /// closed then (after a conversation, in a cutscene) stays closed. In a network game the bar opens again in either
    /// case (engine choice Q2900, kept). Nothing opens outside a running game (a return to the main menu closed the
    /// screen) or when the bar is open already (a scene begin or a load closed the screen and opened it). Returns
    /// whether the bar opened (its `open` event is in [`Ui::take_events`]).
    pub fn reading_screen_closed(&mut self) -> bool {
        let Some(was_open) = self.screens.reading_bar.take() else {
            return false;
        };
        let bar = self.status_bar_file();
        if !(was_open || self.mp.net_game) || self.mode != Mode::Play || self.is_open(bar) {
            return false;
        }
        self.open(bar)
    }

    /// Opens a pane by its layout file (into the top layer or the on-top group, §2.2). Returns false when the
    /// layout does not exist. For panes owned by other specs (HUD, inventory, shop, ...).
    pub fn open(&mut self, file: &str) -> bool {
        match self.pane_id(file) {
            Some(id) => {
                self.open_id(id);
                true
            }
            None => false,
        }
    }

    /// Starts a new layer for a screen the engine opens pane by pane (`menus` rev 21 §2.2, Q2010: the advancement
    /// screen): the panes opened next go into it and cover the layer below, whose panes are neither drawn nor
    /// updated (their fades stand still) until the layer closes again ([`Ui::close_empty_layer`]).
    pub fn push_screen_layer(&mut self) {
        self.push_layer();
    }

    /// Closes the top layer when the panes of its screen have all closed: the layer below is the top layer
    /// again, its panes drawn and updated, their fades going on from where they stopped. Nothing when the top layer
    /// still holds a pane or is the only one.
    pub fn close_empty_layer(&mut self) {
        if self.layers.len() > 1 && self.layers.last().is_some_and(|l| l.is_empty()) {
            self.pop_layer();
            // The pane of the uncovered layer under the cursor is the cursor pane at once (the screen's close in the
            // UI update leaves the status bar, not the world, under the cursor: no world rollover in that frame).
            self.cursor_pane = self.compute_cursor_pane();
        }
    }

    /// Closes a pane by its layout file (no event when it is closed).
    pub fn close(&mut self, file: &str) {
        if let Some(id) = self.find_open(&pane::stem_of(file)) {
            self.close_id(id);
        }
    }

    /// Whether a pane (by file or stem, any case) is open.
    pub fn is_open(&self, file: &str) -> bool {
        pane::with_stem(file, |stem| self.find_open(stem).is_some())
    }

    /// The stems of the open panes, sorted (the `ui.panes` checkpoint field, `neutral dump` §5.9).
    pub fn open_panes(&self) -> Vec<String> {
        let mut v = Vec::new();
        self.open_panes_into(&mut v);
        v
    }

    /// [`Ui::open_panes`] into a kept list (its strings reused; performance phase 2d).
    pub fn open_panes_into(&self, out: &mut Vec<String>) {
        let mut n = 0;
        let open = self
            .layers
            .iter()
            .flatten()
            .chain(self.ontop.iter())
            .filter_map(|&id| self.panes[id].as_ref());
        for p in open {
            match out.get_mut(n) {
                Some(s) => s.clone_from(&p.stem),
                None => out.push(p.stem.clone()),
            }
            n += 1;
        }
        out.truncate(n);
        out.sort();
    }

    /// Whether the menu advancement screen of a new multiplayer character is open.
    pub fn mp_advancing(&self) -> bool {
        self.mp.advancing
    }

    /// Whether the open screens pause a running single-player game.
    pub fn pauses_game(&self) -> bool {
        // `party` §5.1: the advancement screen pauses the game, also the menu one of a new multiplayer
        // character (O `mp_screens_640x480`: `game_ms` stands from t 232 to the screen's close at t 258).
        // `storyteller` §4: the storyteller's pause holds the host's game clock.
        // `mp save` §3.2: the save and load dialogs do not pause a network game.
        let dialogs: &[&str] = if self.mp.net_game {
            &[]
        } else {
            &["spsave", "spload"]
        };
        self.st.paused
            || self.mp_advancing()
            || dialogs.iter().any(|s| self.find_open(s).is_some())
            || [
            "escapemenu",
            "options",
            "optionsgameplay",
            "optionscontrols",
            "keybindings",
            "optionsdisplay",
            "optionsdisplayadv",
            "imagequality",
            "optionssound",
        ]
        .iter()
        .any(|s| self.find_open(s).is_some())
            // `hud` rev 8 §21.3: the city map pauses the game while it is open.
            || self
                .host
                .city_map()
                .is_some_and(|m| self.find_open(&pane::stem_of(&m)).is_some())
    }

    /// The pane of an open layout (by file or stem).
    pub fn pane(&self, file: &str) -> Option<&Pane> {
        let stem = pane::stem_of(file);
        let id = self
            .find_open(&stem)
            .or_else(|| self.persistent.get(&stem).copied())?;
        self.panes[id].as_ref()
    }

    /// Mutable access to a pane (for the screens of other specs: list contents, images, progress values).
    pub fn pane_mut(&mut self, file: &str) -> Option<&mut Pane> {
        let stem = pane::stem_of(file);
        let id = self
            .find_open(&stem)
            .or_else(|| self.persistent.get(&stem).copied())?;
        self.panes[id].as_mut()
    }

    /// Builds (without opening) a persistent pane, e.g. to inspect its layout.
    pub fn build(&mut self, file: &str) -> Option<&Pane> {
        let id = self.pane_id(file)?;
        self.panes[id].as_ref()
    }

    /// The scenario target point of an element of an open pane.
    pub fn element_centre(&self, file: &str, element: &str) -> Option<(i32, i32)> {
        let p = self.pane(file).filter(|p| p.open)?;
        let e = p.find(element)?;
        Some(p.centre(e))
    }

    /// The scenario target point of a list line at its current scroll position.
    pub fn list_line_centre(&self, file: &str, element: &str, line: usize) -> Option<(i32, i32)> {
        let p = self.pane(file).filter(|p| p.open)?;
        let e = p.find(element)?;
        let el = &p.elems[e];
        let placed = el.text.layout(el.geom(), &el.metrics);
        let pl = placed.get(line)?;
        let r = el.rect();
        let left = p.pos.0 + r.x;
        // Lowest row of the line in the virtual screen; the line occupies box rows [y, y + height).
        let bottom = 479 - p.pos.1 - (r.y + pl.y + el.text.scroll);
        Some((left + r.w / 2, bottom - pl.height / 2))
    }

    /// The cursor pane of the last update (its stem).
    pub fn cursor_pane(&self) -> Option<&str> {
        self.cursor_pane
            .and_then(|id| self.panes[id].as_ref())
            .map(|p| p.stem.as_str())
    }

    /// The hover element of the last update: (pane stem, element name).
    pub fn hover(&self) -> Option<(&str, &str)> {
        let (p, e) = self.hover?;
        let p = self.panes[p].as_ref()?;
        Some((p.stem.as_str(), p.elems[e].name.as_str()))
    }

    /// The timed text messages on screen.
    pub fn messages(&self) -> &[ScreenMessage] {
        &self.messages
    }

    /// Removes every screen message at once.
    pub fn clear_messages(&mut self) {
        self.messages.clear();
    }

    /// A location's scene begins (`2d` §9 "Removal of all messages": every screen message is removed before the
    /// caption is created), then the location caption of `load` §10 shows `caption` when given: `morpheus20`,
    /// one line, centred at layout y 400, 8 s with 2 s fades, fixed.
    pub fn scene_begins(&mut self, caption: Option<&[u8]>) {
        self.messages.clear();
        let Some(text) = caption.filter(|t| !t.starts_with(b"<>")) else {
            return;
        };
        let width = self
            .assets
            .font(b"morpheus20")
            .map_or(0, |f| f.text_width(text));
        self.messages.push(ScreenMessage {
            text: text.to_vec(),
            font: b"morpheus20".to_vec(),
            x: ((640 - width) / 2) as i32,
            y: 400,
            duration_ms: 8000.0,
            fade_in_ms: 2000.0,
            fade_out_ms: 2000.0,
            speed: 0.0,
            max_lines: 1,
            age_ms: 0.0,
            more_lines: Vec::new(),
        });
    }

    // ---------------------------------------------------------------------------------------------------------
    // The frame
    // ---------------------------------------------------------------------------------------------------------

    /// Typed characters delivered between two frames: they reach the focus element
    /// as the operating system delivers them, before the next frame reads its clock, so what they bring about (the
    /// advancement screen of the create screen's Enter and its game pause) holds for that frame already. Returns
    /// their events.
    pub fn typed(&mut self, chars: &[u32]) -> Vec<UiEvent> {
        for &c in chars {
            self.char(c);
        }
        std::mem::take(&mut self.events)
    }

    /// Runs one UI frame and returns its events.
    pub fn update(&mut self, input: &FrameInput) -> Vec<UiEvent> {
        self.update_stepped(input, &mut |_| None)
    }

    /// [`Ui::update`] with the frame's extra clock steps: after the frame's
    /// input, when the lobby pane is to be updated, `step(n)` makes the n extra steps of the game's clock and returns
    /// the clock after them (game time in ms, the last real-time and game-time steps in ms); the pane update and
    /// everything after it see the last step.
    pub fn update_stepped(
        &mut self,
        input: &FrameInput,
        step: &mut dyn FnMut(u32) -> Option<(u64, f64, f64)>,
    ) -> Vec<UiEvent> {
        self.frame += 1;
        self.frame_dt = input.real_dt_ms;
        self.game_dt = input.game_dt_ms;
        self.turn_keys = input.turn_keys;
        self.descs_shown_now = false;
        self.real_ms += input.real_dt_ms;
        self.game_ms = input.game_ms;
        self.discard_keys = false;
        self.shift_held = input.shift_held;
        self.run_held = input.run_held;
        if input.clipboard.is_some() {
            self.clipboard = input.clipboard.clone();
        }
        for m in &mut self.messages {
            m.age_ms += input.real_dt_ms;
        }
        self.messages.retain(|m| m.age_ms < m.duration_ms);

        // Cursor movement and drags.
        if let Some((x, y)) = input.cursor {
            let (x, y) = (x.clamp(0.0, 640.0), y.clamp(0.0, 480.0));
            let (dx, dy) = (x - self.cursor.0, y - self.cursor.1);
            self.cursor = (x, y);
            if self.left_held {
                self.press_move.0 += dx;
                self.press_move.1 += dy;
                if !self.dragging
                    && self.capture.is_some()
                    && (self.press_move.0.abs() > 2.0 || self.press_move.1.abs() > 2.0)
                {
                    self.dragging = true;
                    let (mx, my) = self.press_move;
                    self.drag(mx, my);
                } else if self.dragging {
                    self.drag(dx, dy);
                }
            }
        }
        if input.left_pressed {
            self.left_held = true;
            self.mouse_press();
        }
        if input.left_released {
            self.left_held = false;
            self.mouse_release();
        }
        for &k in &input.keys {
            if self.discard_keys {
                break;
            }
            self.key(k);
        }
        for &c in &input.chars {
            self.char(c);
        }
        let mut dt = input.real_dt_ms;
        let n = mp::lobby_clock_steps(self);
        if n > 0
            && let Some((game_ms, real_dt, game_dt)) = step(n)
        {
            self.game_ms = game_ms;
            self.frame_dt = real_dt;
            self.game_dt = game_dt;
            dt = real_dt;
        }
        self.sync_status_bar_boxes();
        self.ui_update(dt);
        std::mem::take(&mut self.events)
    }

    fn mouse_press(&mut self) {
        keybinds::stop(self);
        self.press_move = (0.0, 0.0);
        self.dragging = false;
        self.capture = None;
        if self.live(self.cursor_pane).is_none() {
            self.pressed = None;
            return;
        }
        let hover = self.hover.filter(|&(p, _)| self.live(Some(p)).is_some());
        self.pressed = hover;
        let Some((p, e)) = hover else { return };
        if let Some(s) = press_sound(self.elem(p, e).kind()) {
            self.sound(s);
        }
        screens::press(self, p, e);
    }

    fn mouse_release(&mut self) {
        let was_drag = self.dragging;
        self.dragging = false;
        if let Some((p, e)) = self.capture.take()
            && let Some(pane) = self.panes[p].as_mut()
            && let Some(bar) = pane.elems[e].parent
        {
            pane.elems[bar].bar.drag = None;
            pane.place_slider(bar);
        }
        let pressed = self.pressed.take();
        if self.live(self.cursor_pane).is_none() {
            return;
        }
        let hover = self.hover.filter(|&(p, _)| self.live(Some(p)).is_some());
        let Some((p, e)) = hover else { return };
        if let Some(s) = release_sound(self.elem(p, e).kind()) {
            self.sound(s);
        }
        if pressed == Some((p, e)) && !was_drag {
            screens::release(self, p, e);
        }
    }

    /// Moves a captured slider by a cursor movement.
    fn drag(&mut self, dx: f32, dy: f32) {
        let Some((p, s)) = self.capture else { return };
        let Some(pane) = self.panes[p].as_mut() else {
            return;
        };
        let Some(bar) = pane.elems[s].parent else {
            return;
        };
        let t = pane.travel(bar);
        let vertical = pane.elems[bar].def.vertical;
        let along = if vertical { -dy } else { dx };
        if pane.elems[bar].stepped() {
            // Move to the previous or next step as soon as the cursor lies within that step's slider position.
            let cursor_x = {
                let (lx, _) = pane.local(self.cursor.0, self.cursor.1);
                lx - pane.elems[bar].def.pos.0
            };
            let n = pane.elems[bar].def.quanta;
            let sw = pane.elems[s].def.size.0;
            let v = pane.elems[bar].bar.value;
            for nv in [v - 1, v + 1] {
                if (0..=n).contains(&nv) {
                    let off = ((t as f32) / n as f32 * nv as f32) as i32;
                    if off <= cursor_x && cursor_x <= off + sw {
                        if pane.set_bar_value(bar, nv) {
                            screens::bar_changed(self, p, bar);
                        }
                        break;
                    }
                }
            }
            return;
        }
        let cur = pane.elems[bar]
            .bar
            .drag
            .unwrap_or(f64::from(pane.slider_offset(bar)));
        let off = (cur + f64::from(along)).clamp(0.0, f64::from(t.max(0)));
        pane.elems[bar].bar.drag = Some(off);
        pane.place_slider(bar);
        let b = &pane.elems[bar].bar;
        let value = if t > 0 {
            (f64::from(b.min) + f64::from(b.max - b.min) * off / f64::from(t)) as i32
        } else {
            b.min
        };
        if value != b.value {
            pane.elems[bar].bar.value = value;
            if let Some(tb) = pane.elems[bar].bar.linked {
                pane.scroll_box(tb, -value);
            }
            screens::bar_changed(self, p, bar);
        }
    }

    /// The action of a key press in play. In storyteller mode the storyteller's own keys win over the ordinary ones.
    pub(crate) fn action(&self, k: Key) -> Option<Action> {
        let Key::Other(t) = k else { return None };
        let b = self.host.game_options().bindings;
        let storyteller = (self.st.mode && self.mp.net_game)
            .then(|| b.action(t, Context::Storyteller))
            .flatten();
        storyteller.or_else(|| b.action(t, Context::Play))
    }

    /// The party system's key a press in play stands for.
    pub fn party_key(&self, k: Key) -> Option<PartyKey> {
        self.action(k).and_then(party_key)
    }

    /// The party keys among `keys` that reach the gameplay keys of §7.2 as the pane update would route them now (no
    /// cursor pane or a HUD pane under the cursor, in play, neither the advancement screen nor a trade screen open),
    /// for the frame's input step: quick use before the thing updates (`animation` rev 19 §6.3, `items` §5 rev 6), a
    /// discipline before the frame's target search (`hud` rev 17 §13.1 point 3), a member switch before the thing and
    /// camera updates (`party` rev 14 §2.4). The keys stay in the input.
    pub fn party_keys(&self, keys: &[Key]) -> Vec<PartyKey> {
        if !self.keys_reach_gameplay() {
            return Vec::new();
        }
        keys.iter().filter_map(|&k| self.party_key(k)).collect()
    }

    /// Whether the key bindings page waits for the input to bind, which then does nothing else.
    pub fn capturing_key(&self) -> bool {
        self.screens.keys.listening()
    }

    /// Whether typed characters go to a text field.
    pub fn typing(&self) -> bool {
        self.live(self.cursor_pane).is_some_and(|p| {
            let pane = self.pane_ref(p);
            pane.focus
                .is_some_and(|f| pane.elems[f].kind() == ElementKind::Edit && !pane.is_hidden(f))
        })
    }

    /// Whether a key pressed now reaches the gameplay keys of §7.2 as the pane update would route it (no cursor
    /// pane or a HUD pane under the cursor, in play, neither the advancement screen nor a trade screen open).
    fn keys_reach_gameplay(&self) -> bool {
        if self.mode != Mode::Play
            || self.find_open("statusbaradv").is_some()
            || screens::trade_screen_open(self).is_some()
        {
            return false;
        }
        match self.live(self.cursor_pane) {
            None => true,
            Some(id) => self.panes[id]
                .as_ref()
                .is_some_and(|p| HUD_PANES.contains(&p.stem.as_str())),
        }
    }

    fn key(&mut self, k: Key) {
        if keybinds::capture(self, k) {
            return;
        }
        let target = self.live(self.cursor_pane);
        match target {
            None => {
                if self.mode == Mode::Play {
                    screens::gameplay_key(self, k);
                }
            }
            Some(id) => {
                let (stem, opened) = {
                    let p = self.panes[id].as_ref().expect("live pane");
                    (p.stem.clone(), p.opened_frame)
                };
                if self.mode == Mode::Play
                    && HUD_PANES.contains(&stem.as_str())
                    && !mp::typing(self, id)
                {
                    screens::gameplay_key(self, k);
                } else if opened != self.frame && !matches!(k, Key::Other(Trigger::Mouse(_))) {
                    screens::key(self, id, k);
                }
            }
        }
    }

    fn char(&mut self, c: u32) {
        let Some(p) = self.live(self.cursor_pane) else {
            return;
        };
        let Some(f) = self.panes[p].as_ref().and_then(|p| p.focus) else {
            return;
        };
        if self.elem(p, f).kind() != ElementKind::Edit || self.pane_ref(p).is_hidden(f) {
            return;
        }
        let clip = self.clipboard.clone();
        let effect = self.elem_mut(p, f).edit.char(c, clip.as_deref());
        match effect {
            text::CharEffect::Tab => {
                // Shift+Tab (rev 3): as Tab when the next element is visible; when it is hidden the backward search
                // starts there and finds the focus element itself, so the focus stays.
                let back = self.shift_held;
                let pane = self.pane_mut_id(p);
                pane.focus = pane.next_focus(Some(f), back);
            }
            text::CharEffect::Enter => screens::edit_enter(self, p, f),
            text::CharEffect::Edited => {}
        }
        if self.live(Some(p)).is_some() {
            screens::char(self, p, f, c);
        }
    }

    /// The UI update of a frame, after the frame's input (and, in the engine, its simulation
    /// and scripts).
    fn ui_update(&mut self, dt: f64) {
        // §2.4 rev 9 "Place in the frame": the pane update takes the layers as they stand now. A layer closed by an
        // input of this frame is gone, and the panes it uncovered are updated in this frame, fades included (O
        // `m6/saveload_world`: the OK click of frame 87 that closes the save dialog advances the description panes'
        // fade in that frame, closes 89 / 90); a layer opened during the input or the scripts covers the panes below
        // it from this update on, and the panes of a covered layer are not updated, so their fades stand still (§2.2,
        // §9.1 point 3).
        // Fades of the description panes: a pane that closes in this update stops the update of the
        // panes of its layer (or of the on-top group) opened after it, for this frame.
        let groups: Vec<Vec<PaneId>> = self
            .layers
            .last()
            .cloned()
            .into_iter()
            .chain(std::iter::once(self.ontop.clone()))
            .collect();
        for group in groups {
            for id in group {
                if !self.panes[id].as_ref().is_some_and(|p| p.open) {
                    continue;
                }
                let frame = self.frame;
                if self.pane_mut_id(id).update_fade(frame, dt) {
                    self.close_by_fade(id);
                    break;
                }
            }
        }
        screens::tick(self);

        self.cursor_pane = self.compute_cursor_pane();
        self.hover = self.moved_box_hover().or_else(|| {
            self.cursor_pane.and_then(|id| {
                let p = self.panes[id].as_ref()?;
                let (lx, ly) = p.local(self.cursor.0, self.cursor.1);
                p.hover_at(lx, ly).map(|e| (id, e))
            })
        });

        let (cx, cy) = self.cursor;
        let held = self.left_held;
        let hover = self.hover;
        // `hud` rev 14 §13.4 point 5: when the trade list is the hover element, its line under the cursor as the
        // previous update left it (none while the list was not the hover element).
        // `st panes` §5.2: the storyteller's object list follows the line under the cursor the same way.
        let list_line_before = hover
            .filter(|&(p, e)| screens::is_trade_list(self, p, e) || st::is_object_list(self, p, e))
            .map(|(p, e)| (p, e, self.elem(p, e).text.hover_line));
        for id in self.shown() {
            let p = self.panes[id].as_mut().expect("shown pane");
            let (lx, ly) = p.local(cx, cy);
            for e in 0..p.elems.len() {
                let is_hover = hover == Some((id, e));
                let el = &mut p.elems[e];
                match el.def.kind {
                    ElementKind::Button => {
                        el.button = if el.disabled {
                            ButtonState::Greyed
                        } else if el.button == ButtonState::Depressed && is_hover && held {
                            ButtonState::Depressed
                        } else if is_hover {
                            ButtonState::Rollover
                        } else {
                            ButtonState::Normal
                        };
                    }
                    ElementKind::TextListBox => {
                        el.text.hover_line = if is_hover
                            && !el.disabled
                            && el.def.textbox_flags & text::TB_NO_CURSOR == 0
                        {
                            let r = ly - el.pos.1;
                            let _ = lx;
                            el.text.line_at(r, el.geom(), &el.metrics)
                        } else {
                            None
                        };
                    }
                    _ => {}
                }
            }
        }

        // `hud` rev 14 §13.4 point 5: the trade list finds the line under the
        // cursor itself, in its own update within the pane update, while it is the hover element; a change of that
        // line (also from no line, or back onto the line it left) shows the line's offer rollover, or hides when the
        // line has none (its empty part, a line's edge rows). The description panes are updated after it, so the
        // fade is first advanced in this frame. Leaving the list is not seen by the list (point 2 below).
        if self.mode == Mode::Play
            && let Some((p, e, before)) = list_line_before
            && self.elem(p, e).text.hover_line != before
        {
            if st::is_object_list(self, p, e) {
                self.before_update(|ui| st::object_list_rollover(ui, p, e));
            } else {
                self.before_update(|ui| screens::trade_list_rollover(ui, p, e));
            }
        }

        // §5.1 hint rule: the hover element changed while there is a cursor pane, also when it becomes none (the
        // cursor pane closed under it: an item rollover fades out when the inventory pane closes, O `ranged` t 65).
        // The element the hint rule last saw: a pane closed under the cursor resets the hover itself, which is still a
        // change for this rule.
        // `hud` §13.4 rev 3: in a frame without a cursor pane nothing is compared and the
        // remembered element stays.
        self.compare_hover();
    }

    /// The compare of `hud` §13.4 point 2 in the UI update: the hover element against the remembered element,
    /// in a frame with a cursor pane. Rev 14 / 16 point 5: an item icon of an icon grid is an element of its own, so the icon
    /// under the cursor (none, or another one) is part of the compare.
    fn compare_hover(&mut self) {
        if self.cursor_pane.is_none() {
            return;
        }
        let item = self.hover_item();
        let seen = std::mem::replace(&mut self.hint_hover, self.hover);
        let seen_item = std::mem::replace(&mut self.hint_item, item);
        // The menu advancement screen of a new multiplayer character runs the rule as the
        // advancement screen does in play (O `mp_screens_640x480` t 254: `descsmall` opens on `ADVokButton`).
        let play = self.mode == Mode::Play || self.mp_advancing();
        if play && (self.hover != seen || item != seen_item) {
            screens::hint(self);
        }
    }

    /// The item icon under the cursor inside the hover element, for the elements whose icons are elements of their
    /// own ([`UiHost::hover_item`]).
    fn hover_item(&mut self) -> Option<i64> {
        let (p, e) = self.hover?;
        let (stem, name) = (self.pane_ref(p).stem.clone(), self.elem(p, e).name.clone());
        let local = screens::element_local(self, p, e);
        self.host.hover_item(&stem, &name, local)
    }

    /// Runs `f` with its description-pane fade requests made before this frame's pane update.
    fn before_update(&mut self, f: impl FnOnce(&mut Ui<H>)) {
        let was = std::mem::replace(&mut self.before_update, true);
        f(self);
        self.before_update = was;
    }

    /// A fade request of a description pane: made in the UI update (first advanced in the next frame), or, inside
    /// [`Ui::before_update`], before this frame's pane update (first advanced in this frame; `menus` rev 15 §9.1).
    pub(crate) fn request_desc_fade(&mut self, id: PaneId, f: pane::Fade) {
        if !self.before_update {
            self.pane_mut_id(id).request_fade(f);
            return;
        }
        let (frame, dt) = (self.frame, self.frame_dt);
        if self
            .pane_mut_id(id)
            .request_fade_before_update(f, frame, dt)
        {
            self.close_by_fade(id);
        }
    }

    /// The rollover of the hover element run again by an input of this frame that the engine carries out after the
    /// UI update (`hud` rev 14 §13.4 point 5: a press on a worn slot, placing the carried item or taking the worn
    /// one onto the cursor): the slot's item shown, or a hide when the slot is now empty. The original makes it in
    /// the input, before the pane update, so its fade is first advanced in this frame.
    pub fn rerun_hover_rollover(&mut self) {
        if self.mode != Mode::Play || self.live(self.cursor_pane).is_none() {
            return;
        }
        self.before_update(|ui| screens::rerun_rollover(ui));
    }

    /// The rollover of the hover element run again by a press that the engine carries out in the frame's input step,
    /// before this frame's UI update (`hud` rev 14 §13.4 point 5: a press on a worn slot; `animation`
    /// rev 19 §6.3): an ordinary request, first advanced by this frame's pane update.
    pub fn rerun_hover_rollover_in_input(&mut self) {
        if self.mode != Mode::Play || self.live(self.cursor_pane).is_none() {
            return;
        }
        screens::rerun_rollover(self);
    }

    /// The compare of `hud` §13.4 point 2 made again after an input of this frame that the engine carries out
    /// after the UI update and that changes the icon under the cursor (rev 14 point 5: a pack icon picked up onto the
    /// cursor or dropped from it). The original sees it in this frame's UI update, so its fade is first advanced in
    /// the next frame.
    pub fn compare_hover_again(&mut self) {
        self.compare_hover();
    }

    /// `party` rev 11 §5.1 "Message box" (VERIFICATION Q461): while the advancement screen is the cursor pane,
    /// the status bar's message box, its scroll bar and the bar's slider are elements of the screen at their layout
    /// places (no element of the screen's own file lies under them): the topmost of them under the cursor is the hover
    /// element, as an element of the status bar (a press on the bar pages, the slider drags, as in the status bar).
    fn moved_box_hover(&self) -> Option<(PaneId, usize)> {
        let adv = self.find_open(draw::ADVANCEMENT_BAR)?;
        if self.cursor_pane != Some(adv) {
            return None;
        }
        let sb = self.find_open(self.status_bar_stem())?;
        let p = self.panes[sb].as_ref()?;
        let (lx, ly) = p.local(self.cursor.0, self.cursor.1);
        draw::MOVED_MESSAGE_BOX
            .iter()
            .filter_map(|name| p.find(name))
            .find(|&e| !p.is_hidden(e) && p.elems[e].rect().contains(lx, ly))
            .map(|e| (sb, e))
    }

    /// Whether the pane is one that the cursor never hits ([`NEVER_HIT`]).
    fn never_hit(&self, id: PaneId) -> bool {
        self.panes[id]
            .as_ref()
            .is_some_and(|p| NEVER_HIT.contains(&p.stem.as_str()))
    }

    fn compute_cursor_pane(&self) -> Option<PaneId> {
        let (cx, cy) = self.cursor;
        let contains = |id: PaneId| {
            let p = self.panes[id].as_ref().expect("open pane");
            let (lx, ly) = p.local(cx, cy);
            p.area_contains(lx, ly)
        };
        if let Some(&d) = self
            .ontop
            .iter()
            .rev()
            .find(|&&id| self.panes[id].as_ref().is_some_and(|p| p.dialog))
        {
            return Some(d);
        }
        if let Some(&o) = self
            .ontop
            .iter()
            .rev()
            .find(|&&id| contains(id) && !self.never_hit(id))
        {
            return Some(o);
        }
        let top = self.layers.last()?;
        top.iter().rev().find(|&&id| contains(id)).copied()
    }

    // ---------------------------------------------------------------------------------------------------------
    // Panes and layers
    // ---------------------------------------------------------------------------------------------------------

    /// Whether pane `file` is built in the alternate ("MD") art now: the art of
    /// the five HUD panes; the advancement screen and the trade pane are built in
    /// it when they open, the vault pane too, whose pictures its opening then sets by `CHRON_FLAG_MODERNDAY` alone.
    /// Every other layout is read plain.
    fn md_wanted(&self, file: &str) -> bool {
        nui::has_md_variant(file) && self.art_md
    }

    /// The scene begin's art choice: the art the chronicle's flag word
    /// selects now ([`UiHost::md_art`]) is compared with that of the five HUD panes; when they differ, the five are
    /// built again from their layout files in the new art (built now when they were not built yet, so their pictures
    /// load in this frame: O the C1 goldens' `loaded` records of `inventorypane01md.tga` … at t 95); when they are the
    /// same, nothing is built.
    pub fn choose_art(&mut self) {
        let want = self.host.md_art();
        if want == self.art_md {
            return;
        }
        self.art_md = want;
        self.art_changed = true;
        for file in self.art_panes() {
            if let Some(id) = self.pane_id(file) {
                self.sync_art(id);
            }
        }
    }

    /// The panes the art choice applies to: the five of [`HUD_ART_PANES`]; the fifth, the single-player status bar,
    /// only in the build for none.
    fn art_panes(&self) -> &'static [&'static str] {
        if self.bar_build == BarBuild::None {
            &HUD_ART_PANES
        } else {
            &HUD_ART_PANES[..4]
        }
    }

    /// A built pane of the eight takes the art now selected: its quads and the elements' definitions (slice bitmaps)
    /// are read again from the layout of that art; the pane's state (open, texts, values) stays.
    fn sync_art(&mut self, id: PaneId) {
        let Some(Some(p)) = self.panes.get(id) else {
            return;
        };
        let file = p.file.clone();
        let want = self.md_wanted(&file);
        if p.md == want {
            return;
        }
        let Some(layout) = self.layout_in(&file, want) else {
            return;
        };
        let p = self.pane_mut_id(id);
        p.md = want;
        if layout.elements.len() == p.elems.len() {
            for (e, d) in p.elems.iter_mut().zip(layout.elements.iter()) {
                e.def = d.clone();
            }
        }
        p.quads = layout.quads;
    }

    /// The layout of a pane being built in the art `md`. A build of the character pane reads its soak slices in the
    /// art of the character pane built before it
    /// and makes its own art the one the next build's slices read.
    fn layout_in(&mut self, file: &str, md: bool) -> Option<nui::Layout> {
        if pane::stem_of(file) == "imagequality" {
            let variant = if md { Variant::Md } else { Variant::Normal };
            let base = self.assets.layout(ADV_PAGE, variant, variant)?;
            return quality::layout(base, &self.host);
        }
        if pane::stem_of(file) == "keybindings" {
            let base = self
                .assets
                .layout(ADV_PAGE, Variant::Normal, Variant::Normal)?;
            return keybinds::layout(base);
        }
        let mut key = file.to_ascii_lowercase();
        if md {
            key.push_str("#md");
        }
        let character = pane::stem_of(file) == "characterpane";
        let slices_md = character && self.character_art == Some(true);
        if character {
            self.character_art = Some(md);
        }
        if slices_md {
            key.push_str("#slicesmd");
        }
        // The advanced page's DLSS control depends on the output size: its layout is
        // kept per kind of control, so that the page is built anew with the other kind when the size changes.
        let adv = pane::stem_of(file) == "optionsdisplayadv";
        let dlss = adv && self.host.dlss_available();
        let upscaling = dlss && self.host.dlss_upscaling();
        if dlss {
            key.push_str(if upscaling { "#dlss5" } else { "#dlss2" });
        }
        // The ray-tracing control exists only where ray tracing is available.
        let rt = adv && self.host.rt_available();
        if rt {
            key.push_str("#rt");
        }
        if !self.layouts.contains_key(&key) {
            let variant = if md { Variant::Md } else { Variant::Normal };
            let slices = if slices_md {
                Variant::Md
            } else {
                Variant::Normal
            };
            let mut l = self.assets.layout(file, variant, slices);
            // `st panes` §2: the elements the multiplayer bar shares with the storyteller bar.
            if let Some(l) = l.as_mut()
                && pane::stem_of(file) == st::BAR_STEM
                && let Some(mp) = self.assets.layout(st::MP_BAR, variant, slices)
            {
                st::add_shared(l, &mp);
            }
            if let Some(l) = l.as_mut()
                && pane::stem_of(file) == "optionscontrols"
            {
                screens::add_movement_control(l);
                // The arrow of its key bindings button is the advanced page's.
                if let Some(adv) = self.assets.layout(ADV_PAGE, variant, slices) {
                    keybinds::add_button(l, &adv);
                }
            }
            // The engine's anti-aliasing control (`detail::add_anti_alias_control`; not in the shipped layout).
            if let Some(l) = l.as_mut()
                && adv
            {
                detail::add_anti_alias_control(l);
                // The DLSS control where DLSS is available, its steps by the output size.
                if dlss {
                    detail::add_dlss_control(l, upscaling);
                }
                // The vsync control, after the other added rows.
                detail::add_vsync_control(l);
                // The ray-tracing control where ray tracing is available, last.
                if rt {
                    detail::add_ray_tracing_control(l);
                }
                quality::add_button(l);
            }
            self.layouts.insert(key.clone(), l);
        }
        self.layouts[&key].clone()
    }

    fn build_pane(&mut self, file: &str) -> Option<Pane> {
        let md = self.md_wanted(file);
        let layout = self.layout_in(file, md)?;
        let assets = &mut self.assets;
        let mut font = |name: &[u8]| Metrics {
            font: assets.font(name),
        };
        let mut p = Pane::build(file, &layout, &mut font);
        p.md = md;
        Some(p)
    }

    /// The pane of a persistent layout, built on first use.
    fn pane_id(&mut self, file: &str) -> Option<PaneId> {
        let stem = pane::stem_of(file);
        if let Some(&id) = self.persistent.get(&stem) {
            return Some(id);
        }
        let p = self.build_pane(file)?;
        let id = self.panes.len();
        self.panes.push(Some(p));
        self.persistent.insert(stem, id);
        Some(id)
    }

    /// A pane built anew (destroyed when it closes).
    fn fresh_pane(&mut self, file: &str) -> Option<PaneId> {
        let mut p = self.build_pane(file)?;
        p.transient = true;
        let id = self.panes.len();
        self.panes.push(Some(p));
        Some(id)
    }

    /// An open pane of the top layer by stem.
    fn find_open_in_top_layer(&self, stem: &str) -> Option<PaneId> {
        self.layers
            .last()
            .into_iter()
            .flatten()
            .copied()
            .find(|&id| self.panes[id].as_ref().is_some_and(|p| p.stem == stem))
    }

    fn find_open(&self, stem: &str) -> Option<PaneId> {
        self.layers
            .iter()
            .flatten()
            .chain(self.ontop.iter())
            .copied()
            .find(|&id| self.panes[id].as_ref().is_some_and(|p| p.stem == stem))
    }

    fn live(&self, id: Option<PaneId>) -> Option<PaneId> {
        id.filter(|&i| self.panes[i].as_ref().is_some_and(|p| p.open))
    }

    fn pane_ref(&self, id: PaneId) -> &Pane {
        self.panes[id].as_ref().expect("pane exists")
    }

    fn pane_mut_id(&mut self, id: PaneId) -> &mut Pane {
        self.panes[id].as_mut().expect("pane exists")
    }

    fn elem(&self, p: PaneId, e: usize) -> &pane::Elem {
        &self.pane_ref(p).elems[e]
    }

    fn elem_mut(&mut self, p: PaneId, e: usize) -> &mut pane::Elem {
        &mut self.pane_mut_id(p).elems[e]
    }

    /// The panes shown and updated: the top layer, then the on-top group.
    /// The panes drawn in this frame: the top layer, then the on-top group.
    pub fn shown_panes(&self) -> Vec<&Pane> {
        self.shown_panes_iter().collect()
    }

    /// [`Ui::shown_panes`] without a list (performance phase 2d).
    pub fn shown_panes_iter(&self) -> impl Iterator<Item = &Pane> + '_ {
        self.shown_ids().map(|id| self.pane_ref(id))
    }

    fn shown(&self) -> Vec<PaneId> {
        self.shown_ids().collect()
    }

    /// [`Ui::shown`] without a list (performance phase 2d).
    fn shown_ids(&self) -> impl Iterator<Item = PaneId> + '_ {
        self.layers
            .last()
            .into_iter()
            .flatten()
            .chain(self.ontop.iter())
            .copied()
    }

    fn emit_pane(&mut self, op: PaneOp, id: PaneId) {
        let stem = self.pane_ref(id).stem.clone();
        self.events.push(UiEvent::Pane { op, pane: stem });
    }

    fn sound(&mut self, s: UiSound) {
        self.events.push(UiEvent::Sound(s));
    }

    fn request(&mut self, r: Request) {
        self.events.push(UiEvent::Request(r));
    }

    /// Plays a music unless the same music is already playing.
    fn play_music(&mut self, name: &str) {
        if self.music.as_deref() == Some(name) {
            return;
        }
        self.music = Some(name.to_string());
        self.events.push(UiEvent::Music(name.to_string()));
    }

    /// Opens a pane: no effect when it is open; into the on-top group with `dialog` or `ontop`, else into
    /// the top layer; a non-zero `visgroup` closes the oldest open pane of the same group first.
    fn open_id(&mut self, id: PaneId) {
        let (open, visgroup, top_group) = {
            let p = self.pane_ref(id);
            (
                p.open,
                p.visgroup,
                p.dialog || p.ontop || NEVER_HIT.contains(&p.stem.as_str()),
            )
        };
        if open {
            return;
        }
        self.sync_art(id);
        if visgroup != 0 {
            let group: Vec<PaneId> = if top_group {
                self.ontop.clone()
            } else {
                self.layers.last().cloned().unwrap_or_default()
            };
            if let Some(&old) = group
                .iter()
                .find(|&&o| self.pane_ref(o).visgroup == visgroup)
            {
                self.close_id(old);
            }
        }
        let frame = self.frame;
        // `menus` rev 21 §2.6: a pane whose fade-out ended in this frame and that
        // is opened again in it writes the `open` alone (the open state did not change between the tick points).
        if let Some(k) = self
            .fade_closed
            .iter()
            .position(|&(p, f)| p == id && f == frame)
        {
            self.fade_closed.remove(k);
            let stem = self.pane_ref(id).stem.clone();
            match self.events.iter().rposition(
                |e| matches!(e, UiEvent::Pane { op: PaneOp::Close, pane } if *pane == stem),
            ) {
                Some(i) => {
                    self.events.remove(i);
                }
                None => self.events.push(UiEvent::FadeCloseUndone { pane: stem }),
            }
        }
        let p = self.pane_mut_id(id);
        p.open = true;
        p.opened_frame = frame;
        p.opacity = 1.0;
        p.fade = Fade::None;
        p.fade_from = 1.0;
        p.fade_elapsed = 0.0;
        p.fade_before = None;
        p.focus = p.next_focus(None, false);
        for e in &mut p.elems {
            if e.def.kind == ElementKind::Button && e.button != ButtonState::Greyed {
                e.button = ButtonState::Normal;
            }
        }
        let music = p.music.clone();
        if top_group {
            self.ontop.push(id);
        } else {
            if self.layers.is_empty() {
                self.layers.push(Vec::new());
            }
            self.layers.last_mut().expect("a layer").push(id);
        }
        self.emit_pane(PaneOp::Open, id);
        // `conversation` §7.6 rev 4: a screen that first closes all others (a shop, the save or load screen,
        // the options, the advancement screen) shows a hidden cursor again (O: `conv_choice`, the shop the owner opens
        // in the end ticks t = 165 and 301).
        if CURSOR_SHOWING.contains(&self.pane_ref(id).stem.as_str()) {
            self.cursor_shown = true;
        }
        if let Some(m) = music {
            self.play_music(&m);
        }
    }

    /// A fade-out's end closes the pane in the pane update: no pane-close request, so
    /// the reference sees it only as a change of the open state between tick points. Its `close` event is written as
    /// for any close, and taken back when the pane is opened again in the same frame ([`Ui::open_id`]).
    fn close_by_fade(&mut self, id: PaneId) {
        let open = self.panes[id].as_ref().is_some_and(|p| p.open);
        self.close_id(id);
        if open && self.panes[id].is_some() {
            let frame = self.frame;
            self.fade_closed.retain(|&(p, f)| p != id && f == frame);
            self.fade_closed.push((id, frame));
        }
    }

    /// Closes a pane (no event when it is closed); a pane built anew is destroyed.
    fn close_id(&mut self, id: PaneId) {
        if !self.panes[id].as_ref().is_some_and(|p| p.open) {
            return;
        }
        for l in &mut self.layers {
            l.retain(|&x| x != id);
        }
        self.ontop.retain(|&x| x != id);
        self.pane_mut_id(id).open = false;
        // `hud` rev 21 §13.2: the status bar pane's own close ends a running 1.5 s mode.
        if matches!(
            self.pane_ref(id).stem.as_str(),
            "statusbarsp" | "statusbarmp"
        ) {
            self.rollover.cancel_large();
        }
        self.emit_pane(PaneOp::Close, id);
        if self.hover.is_some_and(|(p, _)| p == id) {
            self.hover = None;
        }
        if self.cursor_pane == Some(id) {
            self.cursor_pane = None;
        }
        if self.capture.is_some_and(|(p, _)| p == id) {
            self.capture = None;
            self.dragging = false;
        }
        if self.pane_ref(id).transient {
            self.panes[id] = None;
        }
    }

    /// Starts a new layer.
    fn push_layer(&mut self) {
        self.layers.push(Vec::new());
    }

    /// Closes the top layer: every pane of it closes and the layer below becomes the top layer; its music applies.
    fn pop_layer(&mut self) {
        let Some(top) = self.layers.last().cloned() else {
            return;
        };
        for &id in top.iter().rev() {
            self.close_id(id);
        }
        if self.layers.len() > 1 {
            self.layers.pop();
        }
        let music = self.layers.last().and_then(|l| {
            l.iter()
                .rev()
                .find_map(|&id| self.panes[id].as_ref().and_then(|p| p.music.clone()))
        });
        if let Some(m) = music {
            self.play_music(&m);
        }
    }

    /// Closes the layers from the top down to and including the one that holds `id`.
    fn pop_layers_through(&mut self, id: PaneId) {
        let Some(at) = self.layers.iter().position(|l| l.contains(&id)) else {
            return;
        };
        while self.layers.len() > at {
            let before = self.layers.len();
            self.pop_layer();
            if self.layers.len() == before {
                break;
            }
        }
    }

    /// An end-game notice: `defaultFont15`, two lines, at layout
    /// (20, 430), 2 hours, fade-in 0.5 s, no fade-out, fixed; sized by `text` (at most 640 wide), the hint line added
    /// to its box afterwards. An empty text creates no message.
    pub fn end_game_notice(&mut self, text: &[u8], hint: &[u8]) {
        if text.is_empty() {
            return;
        }
        // `party` §2.4 rev 6: the notice first removes every screen message; duration
        // 7,200,000 ms, fade-in 500 ms, no fade-out, speed 0, at most 2 lines, at (20, 430).
        self.messages.clear();
        self.messages.push(ScreenMessage {
            text: text.to_vec(),
            font: b"defaultFont15".to_vec(),
            x: 20,
            y: 430,
            duration_ms: END_NOTICE_MS,
            fade_in_ms: 500.0,
            fade_out_ms: 0.0,
            speed: 0.0,
            max_lines: 2,
            age_ms: 0.0,
            more_lines: vec![hint.to_vec()],
        });
    }

    /// The console's `revive`: the end notice that stands is removed, only that
    /// screen message (the others stay).
    pub fn remove_end_notice(&mut self) {
        self.messages.retain(|m| {
            !(m.duration_ms == END_NOTICE_MS && m.x == 20 && m.y == 430 && !m.more_lines.is_empty())
        });
    }

    /// The draw list of the current frame.
    pub fn draw_list(&self) -> DrawList {
        draw::build(self)
    }

    /// The draw list of the current frame into a kept one (performance phase 2d: the last frame's list is reused,
    /// an unchanged part is not copied again); equal to [`Ui::draw_list`].
    pub fn draw_list_into(&self, out: &mut DrawList) {
        draw::build_into(self, out);
    }
}
