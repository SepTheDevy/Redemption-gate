//! The multiplayer screens of `mp screens` (rev 2): the multiplayer selection's three buttons (§3, the
//! WON button as the engine decision D3), the character select and create, the LAN lobby `mpChat` in its two
//! modes, joining from the lobby, the network load screen and the create-game pane.
//!
//! The screens' flows live here; the state behind them (the character files, the loaded character, the lobby and the
//! session) is the game's, reached through [`MpHost`] ([`UiHost::mp`]). Without a host ([`UiHost::mp`] `None`) the
//! panes open as the flows say and show nothing of a character or a lobby.

use super::events::Request;
use super::host::UiHost;
use super::screens::{self, MsgFor};
use super::text::TB_NO_CURSOR;
use super::{PaneId, Ui};

/// One row of the character select's list: a character file whose header was accepted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterRow {
    /// The file name (the base name without extension, `npf000000`).
    pub file: Vec<u8>,
    /// The character name (header offset 8).
    pub name: Vec<u8>,
    /// The clan's display name (header offset 72).
    pub clan: Vec<u8>,
}

/// The six detail texts of a character, already resolved to their display text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub name: Vec<u8>,
    pub kind: Vec<u8>,
    pub clan: Vec<u8>,
    pub generation: Vec<u8>,
    pub status: Vec<u8>,
    pub experience: Vec<u8>,
}

/// One game of the lobby's game list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameRow {
    /// The entry's identity (its source address): the chosen game stays chosen across rebuilds.
    pub key: u64,
    pub name: Vec<u8>,
    /// The advert's players count.
    pub players: u8,
    /// The string-table text of the advert's chronicle name (its title, `chronicle` §6).
    pub chronicle: Vec<u8>,
    /// The advert's option word.
    pub options: u32,
}

/// Which box of the lobby a line goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBox {
    /// `mpChatRoom` (lobby chat).
    Room,
    /// `mpChatGame` (the game chat of a forming game).
    Game,
}

/// A line for one of the lobby's boxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// Text as it is shown (a chat line `<name> text`, `name: text`).
    Text(Vec<u8>),
    /// The string-table text of a key.
    Key(String),
    /// A name, a space and the string-table text of a key (`Alpha rejected - duplicate name`).
    NameKey(Vec<u8>, String),
    /// The string-table text of a key, a space and a name (`You have joined the game Alpha's game`).
    KeyName(String, Vec<u8>),
}

/// The roster of the game the lobby is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roster {
    /// The game phase (1 forming, 2 started).
    pub phase: u8,
    /// The occupied slots in slot order: slot number 0 … 7 and the slot's name.
    pub slots: Vec<(u8, Vec<u8>)>,
}

/// Where the lobby is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LobbyState {
    /// No lobby socket: the lobby is closed.
    #[default]
    Closed,
    /// In the lobby, no game (room mode).
    Room,
    /// In a game: as host or client, the game's name, whether it is in progress (phase 2).
    Game {
        host: bool,
        name: Vec<u8>,
        in_progress: bool,
    },
}

/// What one lobby update changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyUpdate {
    /// The members' names in list order, when the people list changed.
    pub people: Option<Vec<Vec<u8>>>,
    /// The games, when the game list changed.
    pub games: Option<Vec<GameRow>>,
    /// Lines to add to the boxes, in order.
    pub lines: Vec<(LineBox, Line)>,
    /// The roster, when it changed.
    pub roster: Option<Roster>,
    /// Message boxes asked for (title key, text key), OK only.
    pub boxes: Vec<(String, String)>,
}

/// The join preconditions of `mp screens` §6 steps 1 – 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinCheck {
    /// The protocol number is not 16.
    BadProtocol,
    /// The game's chronicle is not installed.
    BadChronicle,
    /// The game has a password: the input box asks for it.
    Password,
    /// Join at once without a password.
    Ready,
}

/// A value a pane element of the menu advancement screen shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneText {
    /// The layout file (`characterPane.nui`).
    pub pane: String,
    pub element: String,
    /// The element's lines (`None`: its text is left as it is).
    pub lines: Option<Vec<(Vec<u8>, [u8; 3])>>,
    /// The element shown or hidden (`None`: left as it is).
    pub shown: Option<bool>,
    /// A progress bar's value and maximum.
    pub bar: Option<(f32, f32)>,
}

/// What a client's session gave the screens of play since the last look (`session` part 2,
/// `messages seq` §2.4, `hud` §38).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayUpdate {
    /// Chat-box lines with their colour (`None`: the box's colour).
    pub chat: Vec<(Vec<u8>, Option<[u8; 3]>)>,
    /// Message-log lines with their colour (`None`: the box's colour).
    pub log: Vec<(Vec<u8>, Option<[u8; 3]>)>,
    /// The waiting pane changed: `Some(Some(mode))` opened, `Some(None)` closed.
    pub wait: Option<Option<u8>>,
    /// The host placed the client's own player: the lobby screen closes and the location's scene begins.
    pub in_world: bool,
    /// The game ended for this side (lost, closed, the own player gone; §23): back to the lobby.
    pub ended: bool,
}

/// One drawing of the character view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewFrame {
    /// The frame's game-time step in ms (the animation's step; 0 while the game is paused).
    pub game_dt_ms: f64,
    /// The frame's real-time step in ms (the turn's step).
    pub real_dt_ms: f64,
    /// The left and the right arrow key are held.
    pub left: bool,
    pub right: bool,
}

/// The game state behind the multiplayer screens. Every method has the behaviour of a game with no character files,
/// no models and no network as its default.
pub trait MpHost {
    // ---- character files

    /// The folder `Crypt` is created when it does not exist.
    fn prepare_crypt(&mut self) {}
    /// The character select's rows.
    fn character_rows(&mut self) -> Vec<CharacterRow> {
        Vec::new()
    }
    /// The loaded character's file name and character name; `None` when no character is loaded.
    fn loaded(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }
    /// The character view of §4.3 rev 4, every frame: `Some` with the frame's steps and turn keys when the character
    /// select or create screen draws it (view item 1: the loaded character's model is drawn and advanced), `None`
    /// when it is not drawn (nothing advances).
    fn character_view(&mut self, _frame: Option<ViewFrame>) {}
    /// The character view's turn is set to the identity.
    fn view_reset_turn(&mut self) {}
    /// Frees the loaded character and reads the file; false when the read failed (no character loaded).
    fn load_character(&mut self, _file: &[u8]) -> bool {
        false
    }
    /// Frees the loaded character.
    fn free_character(&mut self) {}
    /// The loaded (or made) character's details.
    fn details(&mut self) -> Option<Details> {
        None
    }
    /// `[multiplayer] lastplayer`.
    fn last_player(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// Writes `[multiplayer] lastplayer` at once.
    fn set_last_player(&mut self, _file: &[u8]) {}
    /// Deletes `Crypt\<file>.npf`.
    fn delete_character(&mut self, _file: &[u8]) {}

    // ---- character create

    /// The create screen opens: the loaded character is set aside (kept for Cancel), no character is loaded. Returns
    /// the model list's row texts and the clan list's row texts.
    fn create_begin(&mut self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        (Vec::new(), Vec::new())
    }
    /// A model row is selected: the made character is freed and a new one made from the row's template with the
    /// name, the clan row (`None`: none chosen) and the type (0 Kindred, 1 ghoul, 2 human).
    fn create_model(&mut self, _model: usize, _name: &[u8], _clan: Option<usize>, _kind: u8) {}
    /// The name field's text changed.
    fn create_name(&mut self, _name: &[u8]) {}
    /// A clan row is selected.
    fn create_clan(&mut self, _clan: usize) {}
    /// A type check box became checked.
    fn create_kind(&mut self, _kind: u8) {}
    /// Cancel: the made character is freed and the set-aside one loaded again (or none).
    fn create_cancel(&mut self) {}
    /// Create: the file name chosen, the character completed, the set-aside character freed; the
    /// made character becomes the loaded one. False when there is no made character.
    fn create_commit(&mut self) -> bool {
        false
    }
    /// What the menu advancement screen shows for the new character.
    fn advancement_texts(&mut self) -> Vec<PaneText> {
        Vec::new()
    }
    /// The discipline groups Create gave the new character, newest first, by their display names (`hud` §15.2:
    /// each is announced with `NEWDISCIPLINE` when the advancement screen's discipline pane is filled).
    fn new_groups(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// The character file of the loaded character is written.
    fn write_character(&mut self) {}

    // ---- the lobby

    /// The lobby's state.
    fn lobby_state(&self) -> LobbyState {
        LobbyState::Closed
    }
    /// The lobby opens (socket, presence) with the loaded character's name as the local player name.
    fn lobby_open(&mut self) {}
    /// The lobby closes: a game is left first, every advert and member forgotten, the loaded character freed.
    fn lobby_close(&mut self) {}
    /// One lobby update at the game's millisecond clock `now_ms`.
    fn lobby_update(&mut self, _now_ms: u64) -> LobbyUpdate {
        LobbyUpdate::default()
    }
    /// The roster of the game the lobby is in.
    fn roster(&self) -> Option<Roster> {
        None
    }
    /// A lobby chat line (the room line).
    fn room_chat(&mut self, _text: &[u8]) {}
    /// A game chat line (the game line; only in a game).
    fn game_chat(&mut self, _text: &[u8]) {}
    /// The join preconditions of the listed game `game`.
    fn join_check(&mut self, _game: usize) -> JoinCheck {
        JoinCheck::BadProtocol
    }
    /// The join of §6 step 4 (blocks the frame). `Err((title key, text key))`: the box of the failure.
    fn join(&mut self, _game: usize, _password: &[u8]) -> Result<(), (String, String)> {
        Err((
            "UI_NET_CONNECTIONERROR".to_string(),
            "UI_NET_BADADDR".to_string(),
        ))
    }
    /// The create-game pane's chronicle list: row text and row value (the name without
    /// extension).
    fn chronicles(&mut self) -> Vec<(Vec<u8>, Vec<u8>)> {
        Vec::new()
    }
    /// Hosts a game with the form's option bits (`options`: the four boxes and `0x4`; the host's options
    /// word keeps its other bits, step 3); false when it failed.
    fn host_game(
        &mut self,
        _name: &[u8],
        _chronicle: &[u8],
        _password: Option<&[u8]>,
        _options: u32,
    ) -> bool {
        false
    }
    /// The game is left; the character file is written.
    fn leave_game(&mut self) {}
    /// The start is requested.
    fn start(&mut self) {}
    // ---- play

    /// What the session's last update gave the screens of play (taken: the next call gives what came after).
    fn take_play(&mut self) -> PlayUpdate {
        PlayUpdate::default()
    }
    /// One session update while the lobby pane is closed (in play), at the game's millisecond clock `now_ms`.
    fn play_update(&mut self, _now_ms: u64) -> PlayUpdate {
        PlayUpdate::default()
    }
    /// A frame with neither the lobby update nor the play update: the sessions still closing take their leave steps.
    fn closing_update(&mut self, _now_ms: u64) {}
    /// A line typed into the status bar's chat line.
    fn play_chat(&mut self, _line: &[u8]) {}
    /// The multiplayer escape menu's revive button.
    fn revive(&mut self) {}
    /// Whether the revive button is enabled: the controlled character is the own player and is dead or has health 0.
    fn can_revive(&mut self) -> bool {
        false
    }
    /// The multiplayer save slots `SaveGames\MP<n>` 0 … 29: their titles.
    fn save_titles(&mut self) -> Vec<Option<Vec<u8>>> {
        vec![None; 30]
    }
    /// Load Saved's Load: multiplayer slot `slot` read, its world files copied into the save
    /// folder, the game hosted on the save's chronicle with option bit `0x40` and the create screen's `name`,
    /// `password` and option bits. Whether the game is hosted.
    fn host_from_save(
        &mut self,
        _slot: u32,
        _name: &[u8],
        _password: Option<&[u8]>,
        _options: u32,
    ) -> bool {
        false
    }
    /// The hosted game was hosted from a saved game.
    fn hosted_from_save(&mut self) -> bool {
        false
    }

    // ---- the storyteller

    /// Whether the switch to storyteller mode is allowed: the host of a game in play whose options word
    /// has `0x400`.
    fn st_allowed(&mut self) -> bool {
        false
    }
    /// The screens switched to storyteller mode (`on`) or back to character mode.
    fn st_mode(&mut self, _on: bool) {}
    /// What the storyteller bar shows now.
    fn st_status(&mut self) -> super::st::StStatus {
        super::st::StStatus::default()
    }
    /// The storyteller panes' lists.
    fn st_lists(&mut self) -> super::st::StLists {
        super::st::StLists::default()
    }
    /// The object pane's template table.
    fn st_templates(&mut self) -> Vec<super::st::StTemplate> {
        Vec::new()
    }
    /// A storyteller tool.
    fn st_tool(&mut self, _t: super::st::StTool) {}
}

/// The yellow of the lobby's welcome line.
const YELLOW: [u8; 3] = [255, 255, 0];
/// The edit limits of `mp screens` §5.1 and §8.1.
const CHAT_LIMIT: usize = 120;
const NAME_LIMIT: usize = 32;
/// The protocol number of the original 1.1.
pub const PROTOCOL: u32 = 16;

/// Option bits of the advert's word.
pub mod option {
    pub const PASSWORD: u32 = 0x4;
    pub const CLOSED: u32 = 0x8;
    pub const LOADED_SAVE: u32 = 0x40;
    pub const COOPERATIVE: u32 = 0x100;
    pub const TRACK_HUMANITY: u32 = 0x200;
    pub const STORYTELLER: u32 = 0x400;
    pub const AUTO_STORYTELLER: u32 = 0x800;
}

/// The lobby screen's mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Room,
    Game,
}

/// The screens' own state.
#[derive(Default)]
pub(super) struct State {
    /// The built lobby pane (kept, closed or covered, until Log Out or the loss of the character, §2).
    lobby: Option<PaneId>,
    mode: Option<Mode>,
    /// The select's rows (file names) in list order.
    rows: Vec<CharacterRow>,
    /// The game list's rows.
    games: Vec<GameRow>,
    /// The chosen game (by its identity).
    chosen: Option<u64>,
    /// The create screen's chosen clan row (kept while Human hides it) and type.
    clan: Option<usize>,
    kind: u8,
    /// The create-game pane's chronicle values.
    chronicles: Vec<Vec<u8>>,
    /// The menu advancement screen is open.
    pub(super) advancing: bool,
    /// The input box asks for the password of this game.
    pub(super) password_for: Option<usize>,
    /// The load dialog was opened by Load Saved: its list shows the multiplayer slots.
    pub(super) load_dialog: bool,
    pub(super) load_slots: Vec<u32>,
    /// A network game's location runs.
    pub(super) net_game: bool,
    /// The waiting pane that stands: its layout file.
    wait: Option<&'static str>,
}

fn with_mp<H: UiHost, R>(ui: &mut Ui<H>, f: impl FnOnce(&mut dyn MpHost) -> R) -> Option<R> {
    ui.host.mp().map(f)
}

fn loaded<H: UiHost>(ui: &mut Ui<H>) -> Option<(Vec<u8>, Vec<u8>)> {
    with_mp(ui, |h| h.loaded()).flatten()
}

/// The string-table text of `key` with `pat` replaced by `with` (`%P`, `%s`).
fn text_with<H: UiHost>(ui: &mut Ui<H>, key: &str, pat: &[u8], with: &[u8]) -> Vec<u8> {
    let t = ui.host.text(key);
    match t.windows(pat.len()).position(|w| w == pat) {
        Some(i) => {
            let mut v = t[..i].to_vec();
            v.extend_from_slice(with);
            v.extend_from_slice(&t[i + pat.len()..]);
            v
        }
        None => t,
    }
}

fn line_text<H: UiHost>(ui: &mut Ui<H>, line: &Line) -> Vec<u8> {
    match line {
        Line::Text(t) => t.clone(),
        Line::Key(k) => ui.host.text(k),
        Line::NameKey(n, k) => {
            let mut v = n.clone();
            v.push(b' ');
            v.extend(ui.host.text(k));
            v
        }
        Line::KeyName(k, n) => {
            let mut v = ui.host.text(k);
            v.push(b' ');
            v.extend_from_slice(n);
            v
        }
    }
}

/// Builds a pane anew without a pane event and frees it again: the load screens of §4.3 and §7 (built, drawn once,
/// freed; no pane event, as `neutral dump` §6.4 rev 13).
fn flash<H: UiHost>(ui: &mut Ui<H>, file: &str) {
    let n = ui.events.len();
    if let Some(id) = ui.fresh_pane(file) {
        ui.open_id(id);
        ui.close_id(id);
    }
    ui.events.truncate(n);
}

/// An OK-only box of these keys; nothing happens at its OK.
fn info_box<H: UiHost>(ui: &mut Ui<H>, title: &str, text: &str) {
    screens::message_box(ui, MsgFor::MpInfo, title, text, true, false, None);
}

fn elem_id<H: UiHost>(ui: &Ui<H>, p: PaneId, element: &str) -> Option<usize> {
    ui.pane_ref(p).find(element)
}

// -------------------------------------------------------------------------------------------------------------
// §3 the multiplayer selection
// -------------------------------------------------------------------------------------------------------------

/// `mpSelectInternet`: the WON error box; the selection stays open.
fn won_button<H: UiHost>(ui: &mut Ui<H>) {
    info_box(ui, "UI_NET_WONERROR", "UI_NET_CANTOPENWON");
}

/// `mpSelectLan`: the selection closes; the lobby opens in LAN room mode and the character select over it.
fn lan_button<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    ui.close_id(p);
    open_lobby_pane(ui);
    open_select(ui);
}

// -------------------------------------------------------------------------------------------------------------
// §4 character select and create
// -------------------------------------------------------------------------------------------------------------

/// §4.1: the character select opens on a new layer (when it is not already open in the top layer).
fn open_select<H: UiHost>(ui: &mut Ui<H>) {
    let id = match ui.find_open_in_top_layer("mpplayerselect") {
        Some(id) => id,
        None => {
            // §4.3 rev 4 view item 6: the turn is set to the identity when the select screen is built.
            if !ui.persistent.contains_key("mpplayerselect") {
                with_mp(ui, |h| h.view_reset_turn());
            }
            ui.push_layer();
            let Some(id) = ui.pane_id("mpPlayerSelect.nui") else {
                return;
            };
            ui.open_id(id);
            id
        }
    };
    select_steps(ui, id);
}

/// §4.1 steps 2 … 6 on the open character select `id`.
fn select_steps<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    with_mp(ui, |h| h.prepare_crypt());
    fill_select(ui, id);
    if ui.mp.rows.is_empty() {
        open_create(ui);
        return;
    }
    if loaded(ui).is_some() {
        show_select_details(ui, id);
        return;
    }
    let last = with_mp(ui, |h| h.last_player()).unwrap_or_default();
    if !last.is_empty() && load(ui, &last) {
        fill_select(ui, id);
        show_select_details(ui, id);
        return;
    }
    if let Some(e) = elem_id(ui, id, "mppsPlayerList") {
        ui.pane_mut_id(id).select_line(e, Some(0));
    }
    select_row(ui, id, 0);
}

/// Loading a character file: the load screen once, then the read.
fn load<H: UiHost>(ui: &mut Ui<H>, file: &[u8]) -> bool {
    flash(ui, "LoadScreen.nui");
    with_mp(ui, |h| h.load_character(file)).unwrap_or(false)
}

/// §4.2: the list filled from the character files; the loaded character's row (by name) selected.
fn fill_select<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let rows = with_mp(ui, |h| h.character_rows()).unwrap_or_default();
    let lines: Vec<Vec<u8>> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut l = format!("{}. ", i + 1).into_bytes();
            l.extend_from_slice(&r.name);
            l.extend_from_slice(b" (");
            l.extend_from_slice(&r.clan);
            l.push(b')');
            l
        })
        .collect();
    let name = loaded(ui).map(|(_, n)| n);
    let sel = name.and_then(|n| rows.iter().position(|r| r.name.eq_ignore_ascii_case(&n)));
    ui.mp.rows = rows;
    if let Some(e) = elem_id(ui, id, "mppsPlayerList") {
        let pane = ui.pane_mut_id(id);
        pane.set_lines(e, &lines);
        pane.select_line(e, sel);
    }
}

/// §4.2 "Selecting a row".
fn select_row<H: UiHost>(ui: &mut Ui<H>, id: PaneId, line: usize) {
    let Some(file) = ui.mp.rows.get(line).map(|r| r.file.clone()) else {
        return;
    };
    let same = loaded(ui).is_some_and(|(f, _)| f.eq_ignore_ascii_case(&file));
    if !same {
        load(ui, &file);
    }
    show_select_details(ui, id);
}

fn show_select_details<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let d = with_mp(ui, |h| h.details()).flatten().unwrap_or_default();
    for (e, t) in [
        ("mppsName", d.name),
        ("mppsType", d.kind),
        ("mppsClan", d.clan),
        ("mppsGeneration", d.generation),
        ("mppsStatus", d.status),
        ("mppsExperience", d.experience),
    ] {
        screens::set_text(ui, id, e, &[t]);
    }
}

/// §4.4: the character create opens on a new layer.
fn open_create<H: UiHost>(ui: &mut Ui<H>) {
    ui.push_layer();
    let Some(id) = ui.fresh_pane("mpPlayerCreate.nui") else {
        return;
    };
    let (models, clans) = with_mp(ui, |h| h.create_begin()).unwrap_or_default();
    {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("mppcName") {
            let el = &mut pane.elems[e];
            el.edit.text.clear();
            el.edit.limit = NAME_LIMIT;
            el.edit.has_enter = true;
        }
        if let Some(e) = pane.find("mppcModelList") {
            pane.set_lines(e, &models);
            pane.select_line(e, (!models.is_empty()).then_some(0));
        }
        if let Some(e) = pane.find("mppcClanList") {
            pane.elems[e].def.textbox_flags &= !TB_NO_CURSOR;
            pane.set_lines(e, &clans);
            pane.select_line(e, (!clans.is_empty()).then_some(0));
        }
    }
    ui.mp.clan = (!clans.is_empty()).then_some(0);
    ui.mp.kind = 0;
    screens::set_checked(ui, id, "mppcKindredCheck", true);
    ui.open_id(id);
    if !models.is_empty() {
        let clan = ui.mp.clan;
        with_mp(ui, |h| h.create_model(0, b"", clan, 0));
    }
    show_create_details(ui, id);
}

fn show_create_details<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let d = with_mp(ui, |h| h.details()).flatten().unwrap_or_default();
    for (e, t) in [
        ("mppcType", d.kind),
        ("mppcClan", d.clan),
        ("mppcGeneration", d.generation),
        ("mppcStatus", d.status),
        ("mppcExperience", d.experience),
    ] {
        screens::set_text(ui, id, e, &[t]);
    }
}

fn create_name<H: UiHost>(ui: &Ui<H>, id: PaneId) -> Vec<u8> {
    let pane = ui.pane_ref(id);
    pane.find("mppcName")
        .map(|e| pane.elems[e].edit.text.clone())
        .unwrap_or_default()
}

/// A type check box became checked.
fn create_kind<H: UiHost>(ui: &mut Ui<H>, id: PaneId, kind: u8) {
    ui.mp.kind = kind;
    with_mp(ui, |h| h.create_kind(kind));
    let clan = ui.mp.clan;
    if let Some(e) = elem_id(ui, id, "mppcClanList") {
        let pane = ui.pane_mut_id(id);
        if kind == 2 {
            pane.elems[e].def.textbox_flags |= TB_NO_CURSOR;
            pane.select_line(e, None);
            pane.elems[e].text.hover_line = None;
        } else {
            pane.elems[e].def.textbox_flags &= !TB_NO_CURSOR;
            pane.select_line(e, clan);
        }
    }
    show_create_details(ui, id);
}

/// Create.
fn create<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    if create_name(ui, id).is_empty() {
        screens::message_box(
            ui,
            MsgFor::MpInfo,
            "UI_GENERAL_ERROR",
            "UI_MPPC_NONAME",
            true,
            false,
            None,
        );
        return;
    }
    if !with_mp(ui, |h| h.create_commit()).unwrap_or(false) {
        return;
    }
    ui.pop_layers_through(id);
    open_advancement(ui);
}

/// Cancel or ESCAPE on the create screen.
fn create_cancel<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    with_mp(ui, |h| h.create_cancel());
    ui.pop_layers_through(id);
    if loaded(ui).is_none() {
        // §4.4, §4.6 last point: with no character the select closes and the lobby is left.
        leave_lobby(ui);
        return;
    }
    if let Some(sid) = ui.find_open_in_top_layer("mpplayerselect") {
        fill_select(ui, sid);
        show_select_details(ui, sid);
    }
}

/// §4.5 step 3: the advancement screen for the new character, in the menus with no party.
fn open_advancement<H: UiHost>(ui: &mut Ui<H>) {
    ui.push_layer();
    for f in [
        "characterPane.nui",
        "disciplinePane.nui",
        "statusBarADV.nui",
    ] {
        if let Some(id) = ui.pane_id(f) {
            ui.open_id(id);
        }
    }
    // `hud` §15.2 (O `mp_screens_640x480` t 231: three `ui_newdiscipline.wav` for a new Tremere): each new group
    // requests `NEWDISCIPLINE`.
    let groups = with_mp(ui, |h| h.new_groups()).unwrap_or_default();
    for _ in &groups {
        ui.sound(super::UiSound::NewDiscipline);
    }
    // `party` §5.2: of the character pane's "+" buttons only the shown player's are shown (the host names
    // them below).
    if let Some(id) = ui.find_open("characterpane") {
        for el in &mut ui.pane_mut_id(id).elems {
            if el.name.starts_with("adv") {
                el.hidden = true;
            }
        }
    }
    let texts = with_mp(ui, |h| h.advancement_texts()).unwrap_or_default();
    for t in texts {
        let Some(id) = ui.find_open(&super::pane::stem_of(&t.pane)) else {
            continue;
        };
        let pane = ui.pane_mut_id(id);
        let Some(e) = pane.find(&t.element) else {
            continue;
        };
        if let Some(lines) = &t.lines {
            pane.set_lines(e, &[]);
            for (l, c) in lines {
                pane.add_line(e, l, *c);
            }
        }
        if let Some(on) = t.shown {
            pane.elems[e].hidden = !on;
        }
        if let Some((value, max)) = t.bar {
            let el = &mut pane.elems[e];
            el.hidden = false;
            el.progress = (
                f64::from((value * 1000.0).round()),
                0.0,
                f64::from((max * 1000.0).round()),
            );
        }
    }
    ui.mp.advancing = true;
}

/// §4.5 step 4: the advancement screen closes; the character file is written (outside a game) and the select shows
/// again with the new character.
fn close_advancement<H: UiHost>(ui: &mut Ui<H>) {
    ui.mp.advancing = false;
    for s in [
        "characterpane",
        "disciplinepane",
        "statusbaradv",
        "descsmall",
    ] {
        if let Some(id) = ui.find_open_in_top_layer(s) {
            ui.close_id(id);
        }
    }
    ui.close_empty_layer();
    let in_game = matches!(
        with_mp(ui, |h| h.lobby_state()),
        Some(LobbyState::Game { .. })
    );
    if !in_game {
        with_mp(ui, |h| h.write_character());
    }
    if let Some(sid) = ui.find_open_in_top_layer("mpplayerselect") {
        fill_select(ui, sid);
        show_select_details(ui, sid);
    }
}

/// §4.6 OK or either Enter on the select.
fn select_ok<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    if let Some((file, _)) = loaded(ui) {
        with_mp(ui, |h| h.set_last_player(&file));
    }
    ui.pop_layers_through(id);
    let lobby_open = ui.mp.lobby.is_some_and(|l| ui.live(Some(l)).is_some());
    if lobby_open
        && loaded(ui).is_some()
        && with_mp(ui, |h| h.lobby_state()) == Some(LobbyState::Closed)
    {
        with_mp(ui, |h| h.lobby_open());
        set_mode(ui, Mode::Room);
    }
}

/// §4.6 the delete button: the warning box with the row's character name.
fn delete_button<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let Some(e) = elem_id(ui, id, "mppsPlayerList") else {
        return;
    };
    let Some(line) = ui.elem(id, e).text.selected else {
        return;
    };
    let Some(row) = ui.mp.rows.get(line).cloned() else {
        return;
    };
    if ui.screens.msgbox.is_some() {
        return;
    }
    let Some(bid) = ui.fresh_pane("messageBox.nui") else {
        return;
    };
    let title = ui.host.text("UI_WARNING");
    let text = text_with(ui, "UI_MPPS_DELETE", b"%s", &row.name);
    screens::show_message_box(ui, bid, MsgFor::MpDelete, title, text, true, true);
}

/// The delete box's OK: the loaded character freed, the selected row's file deleted, the select opened again.
pub(super) fn delete_ok<H: UiHost>(ui: &mut Ui<H>) {
    let Some(sid) = ui.find_open("mpplayerselect") else {
        return;
    };
    let file = elem_id(ui, sid, "mppsPlayerList")
        .and_then(|e| ui.elem(sid, e).text.selected)
        .and_then(|l| ui.mp.rows.get(l))
        .map(|r| r.file.clone());
    let Some(file) = file else {
        return;
    };
    with_mp(ui, |h| {
        h.free_character();
        h.delete_character(&file);
    });
    select_steps(ui, sid);
}

// -------------------------------------------------------------------------------------------------------------
// §5 the lobby
// -------------------------------------------------------------------------------------------------------------

/// §5.1: the lobby pane (built when needed: limits, room mode, the welcome line), the lobby opened when a character
/// is loaded, then the pane opens.
fn open_lobby_pane<H: UiHost>(ui: &mut Ui<H>) {
    let built = ui.mp.lobby.filter(|&id| ui.panes[id].is_some());
    let id = match built {
        Some(id) => id,
        None => {
            let Some(id) = ui.fresh_pane("mpChat.nui") else {
                return;
            };
            ui.mp.lobby = Some(id);
            ui.mp.mode = None;
            ui.mp.games.clear();
            ui.mp.chosen = None;
            {
                let pane = ui.pane_mut_id(id);
                for f in ["mpChatRoomEdit", "mpChatGameEdit"] {
                    if let Some(e) = pane.find(f) {
                        pane.elems[e].edit.limit = CHAT_LIMIT;
                        pane.elems[e].edit.has_enter = true;
                    }
                }
            }
            set_mode(ui, Mode::Room);
            let welcome = ui.host.text("UI_NET_WELCOME");
            if let Some(e) = elem_id(ui, id, "mpChatRoom") {
                ui.pane_mut_id(id).add_line(e, &welcome, YELLOW);
            }
            id
        }
    };
    if loaded(ui).is_some() && with_mp(ui, |h| h.lobby_state()) == Some(LobbyState::Closed) {
        with_mp(ui, |h| h.lobby_open());
        set_mode(ui, Mode::Room);
    }
    ui.open_id(id);
}

/// §5.2: a mode change rebuilds the buttons and boxes.
fn set_mode<H: UiHost>(ui: &mut Ui<H>, mode: Mode) {
    let Some(id) = ui.mp.lobby.filter(|&id| ui.panes[id].is_some()) else {
        return;
    };
    ui.mp.mode = Some(mode);
    for e in [
        "mpChatChangeRoomButton",
        "mpChatLogOutButton",
        "mpChatJoinGameButton",
        "mpChatCreateGameButton",
        "mpChatLeaveGameButton",
        "mpChatStartButton",
        "mpChatGameEdit",
        "mpChatGameChatTitle",
    ] {
        screens::set_hidden(ui, id, e, true);
    }
    let shown: &[&str] = match mode {
        Mode::Room => &[
            "mpChatLogOutButton",
            "mpChatJoinGameButton",
            "mpChatCreateGameButton",
        ],
        Mode::Game => &[
            "mpChatLeaveGameButton",
            "mpChatStartButton",
            "mpChatGameEdit",
            "mpChatGameChatTitle",
        ],
    };
    for e in shown {
        screens::set_hidden(ui, id, e, false);
    }
    set_disabled(ui, id, "mpChatPlayerSetupButton", mode == Mode::Game);
    if mode == Mode::Game {
        set_disabled(ui, id, "mpChatStartButton", true);
    }
    let title = match mode {
        Mode::Room => ui.host.text("UI_NET_LANCHAT"),
        Mode::Game => {
            let name = match with_mp(ui, |h| h.lobby_state()) {
                Some(LobbyState::Game { name, .. }) => name,
                _ => Vec::new(),
            };
            let mut t = ui.host.text("UI_NET_INGAME");
            t.push(b' ');
            t.extend(name);
            t
        }
    };
    screens::set_text(ui, id, "mpChatTitle", &[title]);
    if let Some(e) = elem_id(ui, id, "mpChatGame") {
        let pane = ui.pane_mut_id(id);
        pane.set_lines(e, &[]);
        match mode {
            Mode::Room => pane.elems[e].def.textbox_flags &= !TB_NO_CURSOR,
            Mode::Game => {
                pane.elems[e].def.textbox_flags |= TB_NO_CURSOR;
                pane.elems[e].text.hover_line = None;
            }
        }
    }
    screens::set_text(ui, id, "mpChatGameStatus", &[]);
    ui.mp.chosen = None;
    match mode {
        Mode::Room => {
            let games = std::mem::take(&mut ui.mp.games);
            show_games(ui, id, games);
        }
        Mode::Game => {
            let roster = with_mp(ui, |h| h.roster()).flatten();
            if let Some(r) = roster {
                show_roster(ui, id, &r);
            }
        }
    }
}

fn set_disabled<H: UiHost>(ui: &mut Ui<H>, p: PaneId, element: &str, disabled: bool) {
    let pane = ui.pane_mut_id(p);
    if let Some(e) = pane.find(element) {
        pane.elems[e].disabled = disabled;
    }
}

/// §5.3 the people list.
fn show_people<H: UiHost>(ui: &mut Ui<H>, id: PaneId, people: &[Vec<u8>]) {
    let player = ui.host.text("UI_NET_PLAYER");
    let lines: Vec<Vec<u8>> = people
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mut l = player.clone();
            l.extend_from_slice(format!(" {i}: ").as_bytes());
            l.extend_from_slice(n);
            l
        })
        .collect();
    screens::set_text(ui, id, "mpChatRoomStatus", &lines);
}

/// §5.3 the game list (room mode), the chosen game kept chosen.
fn show_games<H: UiHost>(ui: &mut Ui<H>, id: PaneId, games: Vec<GameRow>) {
    let chosen = ui.mp.chosen;
    let sel = chosen.and_then(|k| games.iter().position(|g| g.key == k));
    ui.mp.games = games;
    if ui.mp.mode != Some(Mode::Room) {
        return;
    }
    let lines: Vec<Vec<u8>> = ui
        .mp
        .games
        .iter()
        .map(|g| {
            let mut l = g.name.clone();
            l.extend_from_slice(format!(" ({})", g.players).as_bytes());
            l
        })
        .collect();
    if let Some(e) = elem_id(ui, id, "mpChatGame") {
        let pane = ui.pane_mut_id(id);
        pane.set_lines(e, &lines);
        pane.select_line(e, sel);
    }
    if sel.is_none() {
        ui.mp.chosen = None;
    }
    show_game_details(ui, id);
}

/// §5.3: the chosen game's details in `mpChatGameStatus` (emptied first).
fn show_game_details<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let game = ui
        .mp
        .chosen
        .and_then(|k| ui.mp.games.iter().find(|g| g.key == k).cloned());
    let Some(g) = game else {
        screens::set_text(ui, id, "mpChatGameStatus", &[]);
        return;
    };
    let mut lines = Vec::new();
    let mut l = ui.host.text("UI_NET_GAMENAME");
    l.push(b' ');
    l.extend_from_slice(&g.name);
    lines.push(l);
    let mut l = ui.host.text("UI_NET_CHRONICLE");
    l.extend_from_slice(b": ");
    l.extend_from_slice(&g.chronicle);
    lines.push(l);
    let mut words = Vec::new();
    if g.options & option::PASSWORD != 0 {
        words.push("UI_MPCREATEGAME_PW");
    }
    if g.options & option::STORYTELLER != 0 {
        words.push("UI_NET_STORYTELLER");
    }
    if g.options & option::CLOSED != 0 {
        words.push("UI_NET_CLOSED");
    }
    if g.options & option::COOPERATIVE == 0 {
        words.push("UI_NET_COMBATIVE");
    }
    if !words.is_empty() {
        let mut l = ui.host.text("UI_MPCREATEGAME_OPTIONS");
        l.extend_from_slice(b": ");
        for w in words {
            l.extend(ui.host.text(w));
            l.push(b' ');
        }
        lines.push(l);
    }
    screens::set_text(ui, id, "mpChatGameStatus", &lines);
}

/// §5.5 the roster in `mpChatGameStatus`; `mp save` §5.1: empty on the host of a game hosted from a save.
fn show_roster<H: UiHost>(ui: &mut Ui<H>, id: PaneId, r: &Roster) {
    if with_mp(ui, |h| h.hosted_from_save()).unwrap_or(false) {
        screens::set_text(ui, id, "mpChatGameStatus", &[]);
        return;
    }
    let mut lines = vec![ui.host.text(if r.phase >= 2 {
        "UI_NET_INPROGRESS"
    } else {
        "UI_NET_FORMING"
    })];
    lines.push(ui.host.text("UI_NET_PLAYERSINGAME"));
    let player = ui.host.text("UI_NET_PLAYER");
    for (slot, name) in &r.slots {
        let mut l = player.clone();
        l.extend_from_slice(format!(" {} : ", u32::from(*slot) + 1).as_bytes());
        l.extend_from_slice(name);
        lines.push(l);
    }
    screens::set_text(ui, id, "mpChatGameStatus", &lines);
}

fn add_box_line<H: UiHost>(ui: &mut Ui<H>, id: PaneId, target: LineBox, line: &Line) {
    let text = line_text(ui, line);
    let element = match target {
        LineBox::Room => "mpChatRoom",
        LineBox::Game => "mpChatGame",
    };
    if let Some(e) = elem_id(ui, id, element) {
        let pane = ui.pane_mut_id(id);
        let color = pane.text_color(e);
        pane.add_line(e, &text, color);
    }
}

/// §5.6 Log Out, and §5.7 step 1: the lobby closed, the pane freed, the main menu opens.
fn leave_lobby<H: UiHost>(ui: &mut Ui<H>) {
    with_mp(ui, |h| h.lobby_close());
    if let Some(id) = ui.mp.lobby.take()
        && ui.panes[id].is_some()
    {
        ui.close_id(id);
        ui.panes[id] = None;
    }
    ui.mp.mode = None;
    ui.mp.games.clear();
    ui.mp.chosen = None;
    ui.mp.advancing = false;
    screens::open_main_menu(ui);
}

/// §5.7: the lobby update, every frame while the lobby pane is open (also under the select, the create screen and
/// the create-game pane). False when no update was made.
fn lobby_update<H: UiHost>(ui: &mut Ui<H>) -> bool {
    let Some(id) = ui.mp.lobby.filter(|&id| ui.live(Some(id)).is_some()) else {
        return false;
    };
    if ui.host.mp().is_none() {
        return false;
    }
    if loaded(ui).is_none() {
        leave_lobby(ui);
        return false;
    }
    let now = ui.game_ms;
    let u = with_mp(ui, |h| h.lobby_update(now)).unwrap_or_default();
    let play = with_mp(ui, |h| h.take_play()).unwrap_or_default();
    if let Some(people) = &u.people {
        show_people(ui, id, people);
    }
    if let Some(games) = u.games {
        show_games(ui, id, games);
    }
    for (b, l) in &u.lines {
        add_box_line(ui, id, *b, l);
    }
    for (t, m) in &u.boxes {
        info_box(ui, t, m);
    }
    let state = with_mp(ui, |h| h.lobby_state()).unwrap_or(LobbyState::Closed);
    let mode = match state {
        LobbyState::Game { .. } => Mode::Game,
        _ => Mode::Room,
    };
    if ui.mp.mode != Some(mode) {
        set_mode(ui, mode);
    } else if mode == Mode::Game
        && let Some(r) = &u.roster
    {
        show_roster(ui, id, r);
    }
    if let LobbyState::Game {
        host, in_progress, ..
    } = state
    {
        set_disabled(ui, id, "mpChatStartButton", !(host || in_progress));
    }
    apply_play(ui, play);
    true
}

// -------------------------------------------------------------------------------------------------------------
// Play: the client's status bar, waiting panes, escape menu and the return to the lobby
// -------------------------------------------------------------------------------------------------------------

/// The chat line of the multiplayer status bar.
const CHAT_EDIT: &str = "sbChatEdit";
/// The chat box and the message log.
const CHAT_BOX: &str = "sbChatbox";
const LOG_BOX: &str = "sbTextbox";

fn rgb(c: Option<[u8; 3]>, pane: &super::Pane, e: usize) -> [u8; 3] {
    c.unwrap_or_else(|| pane.text_color(e))
}

/// What the session gave the screens of play.
fn apply_play<H: UiHost>(ui: &mut Ui<H>, play: PlayUpdate) {
    if play.in_world {
        // §18.4, `messages seq` §8.1: the lobby screen closes (its `close` event) and the scene begins.
        if let Some(id) = ui.mp.lobby.filter(|&id| ui.live(Some(id)).is_some()) {
            ui.close_id(id);
        }
        ui.request(Request::NetEnter);
    }
    if let Some(bar) = ui
        .find_open("statusbarmp")
        .or_else(|| ui.find_open(super::st::BAR_STEM))
    {
        let pane = ui.pane_mut_id(bar);
        if let Some(e) = pane.find(CHAT_BOX) {
            for (t, c) in &play.chat {
                let c = rgb(*c, pane, e);
                pane.add_line(e, t, c);
            }
        }
        if let Some(e) = pane.find(LOG_BOX) {
            for (t, c) in &play.log {
                let c = rgb(*c, pane, e);
                pane.add_line(e, t, c);
            }
        }
    }
    if let Some(w) = play.wait {
        wait_pane(ui, w);
    }
    if play.ended && ui.mp.net_game {
        ui.request(Request::NetLeave);
    }
}

/// `session` §21: a waiting pane opens (when none stands) or the standing one closes.
fn wait_pane<H: UiHost>(ui: &mut Ui<H>, mode: Option<u8>) {
    match mode {
        Some(m) => {
            if ui.mp.wait.is_some() {
                return;
            }
            let file = if m == 0 {
                "NetworkLoadScreen.nui"
            } else {
                "pauseMenu.nui"
            };
            if ui.open(file) {
                ui.mp.wait = Some(file);
            }
        }
        None => {
            if let Some(file) = ui.mp.wait.take()
                && ui.is_open(file)
            {
                ui.close(file);
            }
        }
    }
}

/// The play update of a client whose lobby pane is closed (every frame of a network game's location). False when
/// no update was made.
fn play_tick<H: UiHost>(ui: &mut Ui<H>) -> bool {
    if !ui.mp.net_game || ui.mp.lobby.is_some_and(|id| ui.live(Some(id)).is_some()) {
        return false;
    }
    let now = ui.game_ms;
    let play = with_mp(ui, |h| h.play_update(now)).unwrap_or_default();
    apply_play(ui, play);
    true
}

/// A network game's location runs and this side is a client of it.
pub(super) fn net_client<H: UiHost>(ui: &mut Ui<H>) -> bool {
    ui.mp.net_game
        && matches!(
            with_mp(ui, |h| h.lobby_state()),
            Some(LobbyState::Game { host: false, .. })
        )
}

/// The multiplayer status bar opened: its chat line takes ENTER, typing has not started, the
/// storyteller button is shown on the host and hidden on a client.
pub(super) fn prepare_bar<H: UiHost>(ui: &mut Ui<H>) {
    if let Some(id) = ui.find_open(super::st::BAR_STEM) {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find(CHAT_EDIT) {
            pane.elems[e].edit.has_enter = true;
            pane.elems[e].edit.limit = CHAT_LIMIT;
        }
        if pane.focus.is_some_and(|f| pane.find(CHAT_EDIT) == Some(f)) {
            pane.focus = None;
        }
        super::st::bar_opened(ui);
    }
    let Some(id) = ui.find_open("statusbarmp") else {
        return;
    };
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find(CHAT_EDIT) {
        pane.elems[e].edit.has_enter = true;
        pane.elems[e].edit.limit = CHAT_LIMIT;
    }
    if pane.focus.is_some_and(|f| pane.find(CHAT_EDIT) == Some(f)) {
        pane.focus = None;
    }
    let host = matches!(
        with_mp(ui, |h| h.lobby_state()),
        Some(LobbyState::Game { host: true, .. })
    );
    screens::set_hidden(ui, id, "sbSTButton", !host);
}

/// Whether the player types into the multiplayer status bar's chat line.
pub(super) fn typing<H: UiHost>(ui: &Ui<H>, id: PaneId) -> bool {
    let p = ui.pane_ref(id);
    (p.stem == "statusbarmp" || p.stem == super::st::BAR_STEM)
        && p.focus.is_some()
        && p.focus == p.find(CHAT_EDIT)
}

/// ENTER in the chat line: the text goes out as a chat line, the field empties and typing ends.
fn play_chat_enter<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let text = std::mem::take(&mut ui.elem_mut(p, e).edit.text);
    ui.pane_mut_id(p).focus = None;
    if !text.is_empty() {
        with_mp(ui, |h| h.play_chat(&text));
    }
}

/// ESCAPE in a network game: `escapeMenuMP.nui` opens; the save button is greyed on a
/// client, the revive button unless the controlled character is the own player and dead or at health 0.
pub(super) fn open_escape_menu<H: UiHost>(ui: &mut Ui<H>) {
    if !ui.open("escapeMenuMP.nui") {
        return;
    }
    let Some(id) = ui.find_open("escapemenump") else {
        return;
    };
    let revive = with_mp(ui, |h| h.can_revive()).unwrap_or(false);
    // `mp save` §3.2, §3.3: the save button is enabled on the host and greyed on a client.
    let host = matches!(
        with_mp(ui, |h| h.lobby_state()),
        Some(LobbyState::Game { host: true, .. })
    );
    set_disabled(ui, id, "emmpSaveButton", !host);
    set_disabled(ui, id, "emmpReviveButton", !revive);
}

/// A button of the multiplayer escape menu: each closes the menu first.
fn escape_button<H: UiHost>(ui: &mut Ui<H>, p: PaneId, n: &str) {
    ui.close_id(p);
    match n {
        "emoptionsbutton" => screens::open_options(ui),
        "emmprevivebutton" => with_mp(ui, |h| h.revive()).unwrap_or(()),
        // `menus` §10.3.1, `mp save` §3.2: the host's save dialog, as `emSaveButton` (the end of the
        // frame opens it).
        "emmpsavebutton" => {
            if matches!(
                with_mp(ui, |h| h.lobby_state()),
                Some(LobbyState::Game { host: true, .. })
            ) {
                screens::request_save(ui);
            }
        }
        // §10.3.1 `emQuitButton`: a client leaves the game and returns to the lobby.
        "emquitbutton" => {
            with_mp(ui, |h| h.leave_game());
            ui.request(Request::NetLeave);
        }
        _ => {}
    }
}

/// `mp screens` §5.8: after a network game the panes of play close and the lobby opens again in LAN room mode.
pub(super) fn lobby_after_game<H: UiHost>(ui: &mut Ui<H>) {
    ui.mp.net_game = false;
    super::st::reset(ui);
    ui.mp.wait = None;
    while ui.layers.len() > 1 {
        ui.pop_layer_silent();
    }
    let base: Vec<PaneId> = ui.layers.last().cloned().unwrap_or_default();
    for id in base.into_iter().rev() {
        ui.close_id(id);
    }
    ui.layers = vec![Vec::new()];
    if ui.mp.lobby.is_some_and(|id| ui.panes[id].is_some()) {
        open_lobby_pane(ui);
        set_mode(ui, Mode::Room);
        if with_mp(ui, |h| h.lobby_state()) == Some(LobbyState::Closed) {
            with_mp(ui, |h| h.lobby_open());
        }
    } else {
        open_lobby_pane(ui);
    }
}

/// `mpChatJoinGameButton`.
fn join_button<H: UiHost>(ui: &mut Ui<H>) {
    if with_mp(ui, |h| h.lobby_state()) != Some(LobbyState::Room) {
        return;
    }
    let Some(k) = ui.mp.chosen else {
        return;
    };
    let Some(game) = ui.mp.games.iter().position(|g| g.key == k) else {
        return;
    };
    match with_mp(ui, |h| h.join_check(game)).unwrap_or(JoinCheck::BadProtocol) {
        JoinCheck::BadProtocol => info_box(ui, "UI_NET_CONNECTIONERROR", "UI_NET_BADPROTOCOL"),
        JoinCheck::BadChronicle => info_box(ui, "UI_NET_CONNECTIONERROR", "UI_NET_BADCHRON"),
        JoinCheck::Password => password_box(ui, game),
        JoinCheck::Ready => join(ui, game, b""),
    }
}

/// §6 step 3: the password input box.
fn password_box<H: UiHost>(ui: &mut Ui<H>, game: usize) {
    if ui.screens.inputbox.is_some() {
        return;
    }
    let Some(id) = ui.fresh_pane("inputBox.nui") else {
        return;
    };
    let title = ui.host.text("UI_NET_ENTERGAMEPASSWORD");
    screens::set_text(ui, id, "ibTitle", &[title]);
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("ibEdit") {
        pane.elems[e].edit.text.clear();
        pane.elems[e].edit.limit = NAME_LIMIT;
        pane.elems[e].edit.password = true;
    }
    ui.open_id(id);
    ui.screens.inputbox = Some(id);
    ui.mp.password_for = Some(game);
}

/// The password box's OK (true) or Cancel.
pub(super) fn password_result<H: UiHost>(ui: &mut Ui<H>, ok: bool, text: Vec<u8>) {
    let Some(game) = ui.mp.password_for.take() else {
        return;
    };
    if ok {
        join(ui, game, &text);
    }
}

/// §6 step 4: the network load screen, then the join.
fn join<H: UiHost>(ui: &mut Ui<H>, game: usize, password: &[u8]) {
    flash(ui, "NetworkLoadScreen.nui");
    match with_mp(ui, |h| h.join(game, password)) {
        Some(Ok(())) => {
            if let Some(id) = ui.mp.lobby {
                let games = std::mem::take(&mut ui.mp.games);
                show_games(ui, id, games);
            }
        }
        Some(Err((t, m))) => info_box(ui, &t, &m),
        None => {}
    }
}

/// The Enter character of the lobby's two chat lines.
fn chat_enter<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize, game: bool) {
    let text = std::mem::take(&mut ui.elem_mut(p, e).edit.text);
    if text.is_empty() {
        return;
    }
    if game {
        if matches!(
            with_mp(ui, |h| h.lobby_state()),
            Some(LobbyState::Game { .. })
        ) {
            with_mp(ui, |h| h.game_chat(&text));
        }
    } else {
        with_mp(ui, |h| h.room_chat(&text));
    }
}

/// `mpChatLeaveGameButton`.
fn leave_button<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    if !matches!(
        with_mp(ui, |h| h.lobby_state()),
        Some(LobbyState::Game { .. })
    ) {
        return;
    }
    with_mp(ui, |h| h.leave_game());
    add_box_line(
        ui,
        p,
        LineBox::Room,
        &Line::Key("UI_NET_YOULEFTGAME".to_string()),
    );
}

// -------------------------------------------------------------------------------------------------------------
// §8 create game
// -------------------------------------------------------------------------------------------------------------

/// §8.1: the create-game pane opens in the lobby's layer.
fn open_create_game<H: UiHost>(ui: &mut Ui<H>) {
    if with_mp(ui, |h| h.lobby_state()) != Some(LobbyState::Room) {
        return;
    }
    let Some(id) = ui.fresh_pane("mpCreateGame.nui") else {
        return;
    };
    screens::set_checked(ui, id, "mpcgPWProtectCheck", false);
    let chronicles = with_mp(ui, |h| h.chronicles()).unwrap_or_default();
    let (titles, values): (Vec<Vec<u8>>, Vec<Vec<u8>>) = chronicles.into_iter().unzip();
    ui.mp.chronicles = values;
    let name = loaded(ui).map(|(_, n)| n).unwrap_or_default();
    let default = text_with(ui, "UI_NET_DEFAULTGAME", b"%P", &name);
    {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("mpcgChronicleList") {
            pane.set_lines(e, &titles);
            pane.select_line(e, (!titles.is_empty()).then_some(0));
        }
        for (f, star) in [
            ("mpcgNameEdit", false),
            ("mpcgPW", true),
            ("mpcgPWConfirm", true),
        ] {
            if let Some(e) = pane.find(f) {
                let ed = &mut pane.elems[e].edit;
                ed.limit = NAME_LIMIT;
                ed.password = star;
                ed.text.clear();
            }
        }
        if let Some(e) = pane.find("mpcgNameEdit") {
            pane.elems[e].edit.text = default.into_iter().take(NAME_LIMIT).collect();
        }
    }
    ui.open_id(id);
    for b in [
        "mpcgCoOpCombative",
        "mpcgTrackHumanity",
        "mpcgSTmoderation",
        "mpcgAutoStoryteller",
    ] {
        screens::set_checked(ui, id, b, true);
    }
    // §8.1: the focus goes to the name field.
    if let Some(e) = elem_id(ui, id, "mpcgNameEdit") {
        ui.pane_mut_id(id).focus = Some(e);
    }
}

fn edit_text<H: UiHost>(ui: &Ui<H>, p: PaneId, element: &str) -> Vec<u8> {
    let pane = ui.pane_ref(p);
    pane.find(element)
        .map(|e| pane.elems[e].edit.text.clone())
        .unwrap_or_default()
}

/// Create Game.
fn create_game<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    let Some(row) = elem_id(ui, p, "mpcgChronicleList").and_then(|e| ui.elem(p, e).text.selected)
    else {
        return;
    };
    let Some(chronicle) = ui.mp.chronicles.get(row).cloned() else {
        return;
    };
    let Some((name, password, options)) = create_form(ui, p) else {
        return;
    };
    let hosted = with_mp(ui, |h| {
        h.host_game(&name, &chronicle, password.as_deref(), options)
    })
    .unwrap_or(false);
    if hosted {
        ui.close_id(p);
    }
}

/// The create screen's form: the game name, the password and the option bits; `None` (and the
/// box shown) for an empty name or a password mismatch.
fn create_form<H: UiHost>(ui: &mut Ui<H>, p: PaneId) -> Option<(Vec<u8>, Option<Vec<u8>>, u32)> {
    let name = edit_text(ui, p, "mpcgNameEdit");
    if name.is_empty() {
        info_box(ui, "UI_NET_CREATEGAMEERROR", "UI_NET_PLEASEENTERNAME");
        return None;
    }
    let protect = screens::is_checked(ui, p, "mpcgPWProtectCheck");
    let pw = edit_text(ui, p, "mpcgPW");
    let confirm = edit_text(ui, p, "mpcgPWConfirm");
    if protect && !pw.is_empty() && confirm != pw {
        info_box(ui, "UI_NET_CREATEGAMEERROR", "UI_NET_PWMISMATCH");
        return None;
    }
    // §8.3 step 3: the bits the form sets; the host's options word keeps its other bits (the host's side merges
    // them, `MpHost::host_game`).
    let mut options = 0;
    for (b, bit) in [
        ("mpcgCoOpCombative", option::COOPERATIVE),
        ("mpcgTrackHumanity", option::TRACK_HUMANITY),
        ("mpcgSTmoderation", option::STORYTELLER),
        ("mpcgAutoStoryteller", option::AUTO_STORYTELLER),
    ] {
        if screens::is_checked(ui, p, b) {
            options |= bit;
        }
    }
    let password: Option<Vec<u8>> =
        (protect && !pw.is_empty()).then(|| pw.into_iter().take(31).collect());
    if password.is_some() {
        options |= option::PASSWORD;
    }
    let name: Vec<u8> = name.into_iter().take(31).collect();
    Some((name, password, options))
}

/// Load Saved: the load dialog over the create pane, listing the multiplayer slots.
fn load_saved<H: UiHost>(ui: &mut Ui<H>) {
    if ui.find_open("spload").is_some() {
        return;
    }
    ui.push_layer();
    let Some(id) = ui.pane_id("spLoad.nui") else {
        return;
    };
    ui.open_id(id);
    let titles = with_mp(ui, |h| h.save_titles()).unwrap_or_else(|| vec![None; 30]);
    let slot_text = ui.host.text("UI_SPLOADSAVE_SLOT");
    let auto = ui.host.text("UI_SPLOADSAVE_AUTOSAVE");
    let mut lines = Vec::new();
    let mut slots = Vec::new();
    for (slot, t) in titles.iter().enumerate().take(30) {
        let Some(t) = t else { continue };
        let mut l = if slot == 0 {
            auto.clone()
        } else {
            screens::substitute(&slot_text, slot as u32)
        };
        l.push(b'\n');
        l.extend_from_slice(t);
        lines.push(l);
        slots.push(slot as u32);
    }
    ui.mp.load_dialog = true;
    ui.mp.load_slots = slots;
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("spLoadList") {
        pane.set_lines(e, &lines);
        pane.select_line(e, (!lines.is_empty()).then_some(0));
    }
    ui.discard_keys = true;
}

/// The multiplayer load dialog closes (Cancel, ESCAPE, Load): only the dialog's layer.
pub(super) fn close_load_dialog<H: UiHost>(ui: &mut Ui<H>, load: bool) {
    ui.mp.load_dialog = false;
    if load {
        // `mp save` §5.1: the selected slot read and hosted with the create screen's form; on success the
        // dialog closes, the create pane is freed and the lobby is in the game as host. When the hosting fails the
        // dialog stays open.
        ui.mp.load_dialog = true;
        let Some(dlg) = ui.find_open("spload") else {
            return;
        };
        let line = ui
            .pane_ref(dlg)
            .find("spLoadList")
            .and_then(|e| ui.pane_ref(dlg).elems[e].text.selected);
        let Some(slot) = line.and_then(|l| ui.mp.load_slots.get(l).copied()) else {
            return;
        };
        let Some(create) = ui.find_open("mpcreategame") else {
            return;
        };
        let Some((name, password, options)) = create_form(ui, create) else {
            return;
        };
        let hosted = with_mp(ui, |h| {
            h.host_from_save(slot, &name, password.as_deref(), options)
        })
        .unwrap_or(false);
        if hosted {
            ui.mp.load_dialog = false;
            ui.pop_layers_through(dlg);
            if let Some(c) = ui.find_open("mpcreategame") {
                ui.close_id(c);
            }
        }
        return;
    }
    if let Some(id) = ui.find_open("spload") {
        ui.pop_layers_through(id);
    }
}

/// Whether the open load dialog is the lobby's (its list the multiplayer slots, `mp save` §3.1).
pub fn lobby_load_dialog<H: UiHost>(ui: &Ui<H>) -> bool {
    ui.mp.load_dialog
}

/// Whether the open load dialog is the multiplayer one.
pub(super) fn load_dialog<H: UiHost>(ui: &Ui<H>) -> bool {
    ui.mp.load_dialog
}

// -------------------------------------------------------------------------------------------------------------
// Dispatch from the screens
// -------------------------------------------------------------------------------------------------------------

/// A button's action on a multiplayer screen; true when it was one.
pub(super) fn activate<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str) -> bool {
    match (s, n) {
        ("mpselect", "mpselectinternet") => won_button(ui),
        ("mpselect", "mpselectlan") => lan_button(ui, p),
        ("mpplayerselect", "mppsokbutton") => select_ok(ui, p),
        ("mpplayerselect", "mppscreatenewbutton") => open_create(ui),
        ("mpplayerselect", "mppsdeleteplayerbutton") => delete_button(ui, p),
        ("mpplayercreate", "mppccreatebutton") => create(ui, p),
        ("mpplayercreate", "mppccancelbutton") => create_cancel(ui, p),
        ("mpchat", "mpchatlogoutbutton") => leave_lobby(ui),
        ("escapemenump", b) => escape_button(ui, p, b),
        ("mpchat", "mpchatplayersetupbutton") => {
            if ui.mp.mode != Some(Mode::Game) {
                open_select(ui);
            }
        }
        ("mpchat", "mpchatcreategamebutton") => open_create_game(ui),
        ("mpchat", "mpchatjoingamebutton") => join_button(ui),
        ("mpchat", "mpchatleavegamebutton") => leave_button(ui, p),
        ("mpchat", "mpchatstartbutton") => {
            if matches!(
                with_mp(ui, |h| h.lobby_state()),
                Some(LobbyState::Game { .. })
            ) {
                with_mp(ui, |h| h.start());
                set_disabled(ui, p, "mpChatStartButton", true);
            }
        }
        ("mpcreategame", "mpcgcreategamebutton") => create_game(ui, p),
        ("mpcreategame", "mpcgcancelbutton") => ui.close_id(p),
        ("mpcreategame", "mpcgloadsavedbutton") => load_saved(ui),
        ("characterpane" | "disciplinepane" | "statusbaradv", "advokbutton") if ui.mp.advancing => {
            close_advancement(ui)
        }
        ("characterpane" | "disciplinepane" | "statusbaradv", b)
            if ui.mp.advancing && b.starts_with("adv") => {}
        _ => return false,
    }
    true
}

/// A key on a multiplayer screen (the cursor pane's key handling); true when it was one.
pub(super) fn key<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, k: super::Key) -> bool {
    use super::Key;
    match (s, k) {
        // §3.1: ESCAPE on the selection as its main-menu button.
        ("mpselect", Key::Escape) => {
            ui.close_id(p);
            screens::open_main_menu(ui);
        }
        ("mpplayerselect", Key::Enter) => select_ok(ui, p),
        ("mpplayercreate", Key::Escape) => create_cancel(ui, p),
        ("mpcreategame", Key::Escape) => ui.close_id(p),
        ("mpcreategame", Key::Enter) => create_game(ui, p),
        ("characterpane" | "disciplinepane" | "statusbaradv", Key::Enter) if ui.mp.advancing => {
            close_advancement(ui)
        }
        // ESCAPE resets the advanced player: the menu screen has nothing bought to reset.
        ("characterpane" | "disciplinepane" | "statusbaradv", Key::Escape) if ui.mp.advancing => {}
        // `menus` §10.3.1: ESCAPE closes the multiplayer escape menu.
        ("escapemenump", Key::Escape) => ui.close_id(p),
        // `hud` §38.2: ESCAPE in the chat line ends typing.
        ("statusbarmp" | "statusbarst", Key::Escape) => ui.pane_mut_id(p).focus = None,
        // ESCAPE does nothing on the select and on the lobby.
        ("mpplayerselect" | "mpchat", _) => {}
        _ => return false,
    }
    true
}

/// A list row chosen on a multiplayer screen.
pub(super) fn list_selected<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str, line: usize) {
    match (s, n) {
        ("mpplayerselect", "mppsplayerlist") => select_row(ui, p, line),
        ("mpplayercreate", "mppcmodellist") => {
            let name = create_name(ui, p);
            let (clan, kind) = (ui.mp.clan, ui.mp.kind);
            with_mp(ui, |h| h.create_model(line, &name, clan, kind));
            show_create_details(ui, p);
        }
        ("mpplayercreate", "mppcclanlist") => {
            ui.mp.clan = Some(line);
            with_mp(ui, |h| h.create_clan(line));
            show_create_details(ui, p);
        }
        ("mpchat", "mpchatgame") if ui.mp.mode == Some(Mode::Room) => {
            ui.mp.chosen = ui.mp.games.get(line).map(|g| g.key);
            show_game_details(ui, p);
        }
        _ => {}
    }
}

/// A check box changed on a multiplayer screen.
pub(super) fn checkbox_changed<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str) {
    if s != "mpplayercreate" {
        return;
    }
    let pane = ui.pane_ref(p);
    let Some(e) = pane.find(n) else { return };
    if !pane.elems[e].checked {
        return;
    }
    let kind = match n {
        "mppckindredcheck" => 0,
        "mppcghoulcheck" => 1,
        "mppchumancheck" => 2,
        _ => return,
    };
    create_kind(ui, p, kind);
}

/// The Enter character of an edit field on a multiplayer screen; true when it was one.
pub(super) fn edit_enter<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize, s: &str, n: &str) -> bool {
    match (s, n) {
        ("mpchat", "mpchatroomedit") => chat_enter(ui, p, e, false),
        ("mpchat", "mpchatgameedit") => chat_enter(ui, p, e, true),
        ("statusbarmp" | "statusbarst", "sbchatedit") => play_chat_enter(ui, p, e),
        ("mpplayercreate", "mppcname") => create(ui, p),
        _ => return false,
    }
    true
}

/// A typed character after the field handled it: the create screen's name follows its field.
pub(super) fn char<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str) {
    if (s, n) == ("mpplayercreate", "mppcname") {
        let name: Vec<u8> = create_name(ui, p).into_iter().take(31).collect();
        with_mp(ui, |h| h.create_name(&name));
    }
}

/// The extra clock steps of a frame: the lobby's own work advances the game's clock
/// once more in a frame in which the lobby pane is updated (open in the top layer, a character loaded), and the
/// create-game pane's update, which runs the same work, once more again. Counted as the screens stand after the
/// frame's input, when the panes are updated (O `mp_screens_640x480` `game_ms` from checkpoint to checkpoint: the
/// frame of the select's OK, t 734, already runs two steps, the frame of the create-game opening, t 753, three, the
/// hosting frame, t 777, two and the Log Out frame, t 1163, one).
pub fn lobby_clock_steps<H: UiHost>(ui: &mut Ui<H>) -> u32 {
    let Some(id) = ui.mp.lobby.filter(|&id| ui.live(Some(id)).is_some()) else {
        return 0;
    };
    if ui.find_open_in_top_layer("mpchat") != Some(id) || loaded(ui).is_none() {
        return 0;
    }
    if ui.find_open_in_top_layer("mpcreategame").is_some() {
        2
    } else {
        1
    }
}

/// The screens' per-frame work: the lobby update and the storyteller-option rule of the create-game pane.
pub(super) fn tick<H: UiHost>(ui: &mut Ui<H>) {
    if let Some(id) = ui.find_open("mpcreategame")
        && !screens::is_checked(ui, id, "mpcgSTmoderation")
        && !screens::is_checked(ui, id, "mpcgAutoStoryteller")
    {
        screens::set_checked(ui, id, "mpcgAutoStoryteller", true);
    }
    let lobby = lobby_update(ui);
    let play = play_tick(ui);
    if !lobby && !play {
        let now = ui.game_ms;
        with_mp(ui, |h| h.closing_update(now));
    }
    // §4.3 rev 4 view item 1: the character view is drawn while the select or the create screen is in the top layer
    // (also under a message box of the on-top group); another layer (the advancement screen, a load screen) covers
    // it. The turn keys are read by the view itself, whatever pane holds the cursor or the keyboard (item 6).
    let shown = !ui.mp.advancing
        && (ui.find_open_in_top_layer("mpplayerselect").is_some()
            || ui.find_open_in_top_layer("mpplayercreate").is_some());
    let frame = shown.then_some(ViewFrame {
        game_dt_ms: ui.game_dt,
        real_dt_ms: ui.frame_dt,
        left: ui.turn_keys.0,
        right: ui.turn_keys.1,
    });
    with_mp(ui, |h| h.character_view(frame));
}
