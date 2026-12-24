//! The storyteller's status bar `statusBarST` and its panes (`st panes`, `storyteller` §2, §3,
//! §14): the screens' side. The tools act through [`MpHost`] (the host's game and session); the bar and the five
//! panes show what [`MpHost::st_status`] and [`MpHost::st_lists`] give.
//!
//! - **The switch**: the multiplayer bar's `sbSTButton`, the key BACKSLASH (on the host, in either
//!   mode) and the storyteller bar's `sbSTCharacterButton`. The bar `statusBarST` replaces `statusBarMP`; the elements
//!   the two bars share (`st panes` §2 "Shared elements": the chat line, chat box, message log, their scroll bars
//!   and the four pane buttons and the map button) are added to the storyteller layout as engine elements at the same
//!   places, and their content moves with every switch. Engine choice: the six discipline slots, the current
//!   discipline slot and the quick-use slot are not shown on the storyteller bar (their boxes would cover the
//!   storyteller's own pane and pause buttons there).
//! - **The panes**: their check boxes and keys open and close them (opening one first switches to
//!   storyteller mode); the visibility groups of their layouts close the other pane of the same side.
//! - **The keys**: A, O, V, L, S, P, TAB and PERIOD in storyteller mode, BACKSLASH on the host.
//!   The event pane is never built.

use vtm_formats::config::Action;

use super::events::UiSound;
use super::host::UiHost;
use super::mp::MpHost;
use super::screens;
use super::{PaneId, Ui};

/// The storyteller's bar.
pub const BAR: &str = "statusBarST.nui";
pub const BAR_STEM: &str = "statusbarst";
/// The multiplayer bar it replaces.
pub const MP_BAR: &str = "statusBarMP.nui";

/// One storyteller pane: its layout, stem, the bar's check box and the key that toggle it.
pub struct StPane {
    pub file: &'static str,
    pub stem: &'static str,
    pub check: &'static str,
    pub key: Action,
}

/// The five panes of §1 (the event pane is never built, §8).
pub const PANES: [StPane; 5] = [
    StPane {
        file: "stActorPane.nui",
        stem: "stactorpane",
        check: "sbactorpanecheck",
        key: Action::StActors,
    },
    StPane {
        file: "stObjectPane.nui",
        stem: "stobjectpane",
        check: "sbobjectpanecheck",
        key: Action::StObjects,
    },
    StPane {
        file: "stControlPane.nui",
        stem: "stcontrolpane",
        check: "sbcontrolspanecheck",
        key: Action::StControls,
    },
    StPane {
        file: "stLocationPane.nui",
        stem: "stlocationpane",
        check: "sblocationpanecheck",
        key: Action::StLocations,
    },
    StPane {
        file: "stScenePane.nui",
        stem: "stscenepane",
        check: "sbscenepanecheck",
        key: Action::StScenes,
    },
];

/// The elements of the multiplayer bar shown on the storyteller bar too, in the multiplayer
/// layout's order.
pub const SHARED: [&str; 12] = [
    "sbtextscrollslider",
    "sbtextscrollbar",
    "sbtextbox",
    "sbchatscrollslider",
    "sbchatscrollbar",
    "sbchatbox",
    "sbchatedit",
    "sbinventorybutton",
    "sbcharacterbutton",
    "sbquestbutton",
    "sbdisciplinebutton",
    "sbmapbutton",
];

/// The HUD panes the storyteller bar's close closes too.
const HUD_CLOSED: [&str; 4] = [
    "inventoryPane.nui",
    "characterPane.nui",
    "questPane.nui",
    "disciplinePane.nui",
];

/// A slot player's line of the actor list: FF317FF4.
pub const PLAYER_BLUE: [u8; 3] = [0x31, 0x7f, 0xf4];
/// The chosen line of the actor list.
pub const CHOSEN_RED: [u8; 3] = [0xff, 0, 0];
/// Every other line of the actor list.
pub const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
/// A scene line at or below the index: FF949494.
pub const SCENE_GREY: [u8; 3] = [0x94, 0x94, 0x94];

/// One line of the actor pane's list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StActor {
    /// The actor's id.
    pub id: u32,
    /// `<name> (<UI_GENERAL_HEALTH>: <health>)`.
    pub text: Vec<u8>,
    /// A player that holds a used slot (drawn blue).
    pub player: bool,
    /// Its own description name (`stapCurrentActor`; a player's character template's).
    pub description: Vec<u8>,
    /// Its talk / neutral / enemy mode (0, 1, 2; `storyteller` §6).
    pub mode: u8,
}

/// One entry of the object pane's template table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StTemplate {
    /// The template name as the table holds it (lower case).
    pub name: Vec<u8>,
    /// Its description text, looked up when the table was built (the key itself when not found then).
    pub text: Vec<u8>,
    /// Modifier id 5.
    pub category: Option<i32>,
    /// Marked by the chronicle's `.nst`.
    pub short: bool,
}

/// What the bar shows every frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StStatus {
    /// Bumped by the game at every change the lists show (a selection, a possession, the viewer, a kill, a revive,
    /// a delete, a create, a travel).
    pub generation: u64,
    /// The selected thing's name (empty when none).
    pub target: Vec<u8>,
    /// The selected thing is the controlled character.
    pub possessed: bool,
    /// The selected actor's mode (none when no actor is selected).
    pub mode: Option<u8>,
    pub paused: bool,
    /// The host's options word (`0x8`, `0x80`, `0x800`).
    pub options: u32,
    /// The AI master pause bit is clear.
    pub ai: bool,
    /// The game time since the game's start, in seconds.
    pub elapsed_s: u64,
}

/// The panes' lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StLists {
    /// The actors of the selected thing's world (empty when nothing is selected).
    pub actors: Vec<StActor>,
    /// The chronicle's location names, in its order.
    pub locations: Vec<Vec<u8>>,
    /// The location the host's own game is in.
    pub here: Option<usize>,
    /// The scene list's lines `<label text> [<scene>,<subscene>]`.
    pub scenes: Vec<Vec<u8>>,
    /// The scene index (−1 … the record count).
    pub scene_index: i32,
    /// The used slots: slot and line text (`<name> (<UI_STCPSERVER>)` for the host's own).
    pub cast: Vec<(u8, Vec<u8>)>,
}

/// A storyteller tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StTool {
    /// TAB.
    Tab,
    /// PERIOD: the own player becomes the controlled and the selected thing.
    Period,
    /// `sbCharModeButton`.
    CharMode,
    /// `sbPossessButton`, key P.
    Possess,
    /// `sbReviveButton`.
    Revive,
    /// `sbDeleteObjectButton`.
    Delete,
    /// `sbSetGhostButton`.
    Ghost,
    /// `sbAdvancementButton`.
    Advancement,
    /// `sbPauseButton`.
    Pause(bool),
    /// The actor pane's buttons on the chosen actor.
    ActorSelect(u32),
    ActorPossess(u32),
    ActorRevive(u32),
    ActorMode(u32),
    ActorDelete(u32),
    ActorKill(u32),
    /// The location pane: Load and Jump all to location k.
    Load(usize),
    JumpAll(usize),
    /// The object pane's create: a template by name.
    Create(Vec<u8>),
    /// The scene pane: Advance; Skip To line k.
    Advance,
    SkipTo(usize),
    /// The control pane's boxes.
    AutoSt(bool),
    Ai(bool),
    GameLock(bool),
    CommLock(bool),
    /// The kick of a slot, after the warning's OK.
    Kick(u8),
}

/// The list kinds of the object pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectKind {
    #[default]
    Items,
    Actors,
    Props,
}

impl ObjectKind {
    /// Whether a template of category `c` shows in this kind.
    pub fn shows(self, c: Option<i32>) -> bool {
        let Some(c) = c else { return false };
        match self {
            ObjectKind::Items => matches!(c, 2 | 3 | 6..=10 | 19..=23),
            ObjectKind::Actors => matches!(c, 4 | 5 | 12 | 14),
            ObjectKind::Props => matches!(c, 11 | 15 | 16),
        }
    }
}

/// The storyteller screens' own state.
#[derive(Default)]
pub(super) struct State {
    /// Storyteller mode: `statusBarST` is the shown bar.
    pub(super) mode: bool,
    /// The game is paused by the storyteller: the host's game clock stands.
    pub(super) paused: bool,
    /// The generation of the game's state the actor list was last built from.
    built: Option<u64>,
    /// The actors of the actor list, in line order, and the chosen one.
    actors: Vec<u32>,
    actor_chosen: Option<u32>,
    /// The object pane: the list kind, the short list switched off, the template
    /// table (asked once per build of the pane) and the table entries of the lines.
    kind: ObjectKind,
    long_list: bool,
    templates: Vec<StTemplate>,
    object_lines: Vec<usize>,
    object_chosen: Option<usize>,
    /// The location pane's chosen line.
    location_chosen: Option<usize>,
    /// The scene pane's chosen line and the index of its last build.
    scene_chosen: Option<usize>,
    scene_index: i32,
    /// The control pane: the slots of the cast lines, the chosen line's slot, the cast last shown.
    cast: Vec<(u8, Vec<u8>)>,
    cast_chosen: Option<u8>,
    /// The slot whose kick the warning box asks about.
    pub(super) kick: Option<u8>,
    /// The elapsed seconds last written.
    elapsed: Option<u64>,
}

fn with_mp<H: UiHost, R>(ui: &mut Ui<H>, f: impl FnOnce(&mut dyn MpHost) -> R) -> Option<R> {
    ui.host.mp().map(f)
}

/// Whether the switch to storyteller mode is allowed now: the host of a game with option
/// bit `0x400` in play, the vault pane not open.
fn allowed<H: UiHost>(ui: &mut Ui<H>) -> bool {
    ui.mp.net_game
        && !ui.is_open("vaultPane.nui")
        && with_mp(ui, |h| h.st_allowed()).unwrap_or(false)
}

/// The side is the host of a network game in play (it shows the storyteller button and takes BACKSLASH).
fn host_side<H: UiHost>(ui: &mut Ui<H>) -> bool {
    ui.mp.net_game
        && matches!(
            with_mp(ui, |h| h.lobby_state()),
            Some(super::mp::LobbyState::Game { host: true, .. })
        )
}

/// The shared elements' state of a bar: (name, text box, edit, checked).
type Shared = Vec<(
    &'static str,
    super::text::TextBox,
    super::text::Edit,
    bool,
    i32,
)>;

fn take_shared<H: UiHost>(ui: &mut Ui<H>, stem: &str) -> Shared {
    let Some(id) = ui.find_open(stem) else {
        return Vec::new();
    };
    let pane = ui.pane_ref(id);
    SHARED
        .iter()
        .filter_map(|&n| {
            let e = pane.find(n)?;
            let el = &pane.elems[e];
            Some((
                n,
                el.text.clone(),
                el.edit.clone(),
                el.checked,
                el.bar.value,
            ))
        })
        .collect()
}

fn put_shared<H: UiHost>(ui: &mut Ui<H>, stem: &str, shared: Shared) {
    let Some(id) = ui.find_open(stem) else {
        return;
    };
    let pane = ui.pane_mut_id(id);
    for (n, text, edit, checked, value) in shared {
        let Some(e) = pane.find(n) else { continue };
        let el = &mut pane.elems[e];
        el.text = text;
        el.edit.text = edit.text;
        el.checked = checked;
        el.bar.value = value;
    }
    for n in ["sbtextbox", "sbchatbox"] {
        if let Some(e) = pane.find(n) {
            pane.sync_bar(e);
        }
    }
}

/// The switch between the two modes. Nothing when the mode is already `on`, or when
/// the switch to storyteller mode is not allowed.
pub(super) fn switch<H: UiHost>(ui: &mut Ui<H>, on: bool) {
    switch_with(ui, on, true);
}

/// [`switch`]; `close_hud`: the way back closes the character, inventory, quest and discipline panes (not when the
/// vault screen forces it: its inventory pane stays).
fn switch_with<H: UiHost>(ui: &mut Ui<H>, on: bool, close_hud: bool) {
    if ui.st.mode == on || (on && !allowed(ui)) {
        return;
    }
    let (from, to) = if on {
        ("statusbarmp", BAR)
    } else {
        (BAR_STEM, MP_BAR)
    };
    if !on {
        // §1: the bar's close closes the character, inventory, quest and discipline panes and every storyteller pane.
        for p in PANES {
            ui.close(p.file);
        }
        if close_hud {
            for f in HUD_CLOSED {
                ui.close(f);
            }
        }
    }
    let shared = take_shared(ui, from);
    if let Some(id) = ui.find_open(from) {
        ui.close_id(id);
    }
    ui.st.mode = on;
    ui.open(to);
    put_shared(ui, &super::pane::stem_of(to), shared);
    super::mp::prepare_bar(ui);
    with_mp(ui, |h| h.st_mode(on));
    ui.st.built = None;
    refresh(ui);
    screens::sync_status_bar_boxes(ui);
}

/// The storyteller bar or the multiplayer bar was opened anew by a scene begin: the bar of the current mode is ready.
pub(super) fn bar_opened<H: UiHost>(ui: &mut Ui<H>) {
    if ui.st.mode {
        ui.st.built = None;
        refresh(ui);
    }
}

/// The network game is over or begins anew.
pub(super) fn reset<H: UiHost>(ui: &mut Ui<H>) {
    // §5.2: the object pane's list kind and short / long choice last for the run.
    ui.st = State {
        kind: ui.st.kind,
        long_list: ui.st.long_list,
        ..State::default()
    };
}

/// Toggles a storyteller pane: open → closed; closed → the switch first, then the pane opens and its lists are
/// built.
fn toggle<H: UiHost>(ui: &mut Ui<H>, p: &StPane) {
    if ui.is_open(p.file) {
        ui.close(p.file);
    } else {
        switch(ui, true);
        if !ui.st.mode {
            return;
        }
        if ui.open(p.file) {
            opened(ui, p.stem);
        }
    }
    sync_boxes(ui);
}

/// A pane was opened: its lists are built.
fn opened<H: UiHost>(ui: &mut Ui<H>, stem: &str) {
    let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
    match stem {
        "stactorpane" => {
            // Closing the pane empties the list: the opening chooses line 0.
            ui.st.actor_chosen = None;
            build_actors(ui, &lists);
        }
        "stobjectpane" => {
            ui.st.templates = with_mp(ui, |h| h.st_templates()).unwrap_or_default();
            build_objects(ui);
        }
        "stlocationpane" => build_locations(ui, &lists),
        "stscenepane" => build_scenes(ui, &lists),
        "stcontrolpane" => {
            ui.st.cast_chosen = None;
            build_cast(ui, &lists);
            ui.st.elapsed = None;
        }
        _ => {}
    }
}

fn pane_of<H: UiHost>(ui: &Ui<H>, stem: &str) -> Option<PaneId> {
    ui.find_open(stem)
}

/// Fills a list box with coloured lines.
fn fill<H: UiHost>(ui: &mut Ui<H>, id: PaneId, list: &str, lines: &[(Vec<u8>, [u8; 3])]) {
    let pane = ui.pane_mut_id(id);
    let Some(e) = pane.find(list) else { return };
    pane.set_lines(e, &[]);
    for (t, c) in lines {
        pane.add_line(e, t, *c);
    }
}

fn set_box<H: UiHost>(ui: &mut Ui<H>, id: PaneId, element: &str, text: &[u8]) {
    screens::set_text(ui, id, element, &[text.to_vec()]);
}

/// The actor list: built anew; the actor chosen before is chosen again, else line 0.
fn build_actors<H: UiHost>(ui: &mut Ui<H>, lists: &super::st::StLists) {
    let Some(id) = pane_of(ui, "stactorpane") else {
        return;
    };
    let chosen = ui
        .st
        .actor_chosen
        .and_then(|a| lists.actors.iter().position(|l| l.id == a))
        .filter(|&i| i != 0)
        .unwrap_or(0);
    let lines: Vec<(Vec<u8>, [u8; 3])> = lists
        .actors
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let c = if i == chosen {
                CHOSEN_RED
            } else if a.player {
                PLAYER_BLUE
            } else {
                WHITE
            };
            (a.text.clone(), c)
        })
        .collect();
    let scroll = {
        let pane = ui.pane_ref(id);
        pane.find("stapListBox")
            .map(|e| pane.elems[e].text.scroll)
            .unwrap_or(0)
    };
    fill(ui, id, "stapListBox", &lines);
    ui.st.actors = lists.actors.iter().map(|a| a.id).collect();
    if lists.actors.is_empty() {
        ui.st.actor_chosen = None;
        set_box(ui, id, "stapCurrentActor", b"");
    } else {
        let keep = ui.st.actor_chosen.is_some() && chosen != 0;
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("stapListBox") {
            pane.select_line(e, Some(chosen));
            if keep {
                let (g, m) = (pane.elems[e].geom(), pane.elems[e].metrics.clone());
                pane.elems[e].text.set_scroll(scroll, g, &m);
                pane.sync_bar(e);
            }
        }
        choose_actor(ui, id, chosen, lists);
    }
}

fn choose_actor<H: UiHost>(ui: &mut Ui<H>, id: PaneId, line: usize, lists: &StLists) {
    let Some(a) = lists.actors.get(line) else {
        return;
    };
    ui.st.actor_chosen = Some(a.id);
    set_box(ui, id, "stapCurrentActor", &a.description);
    mode_image(ui, id, "stapCharMode", Some(a.mode));
    // The chosen line red, the others as their kind.
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("stapListBox") {
        for (i, (l, act)) in pane.elems[e]
            .text
            .lines
            .iter_mut()
            .zip(&lists.actors)
            .enumerate()
        {
            l.color = if i == line {
                CHOSEN_RED
            } else if act.player {
                PLAYER_BLUE
            } else {
                WHITE
            };
        }
    }
}

/// The mode button's images: talk, neutral, enemy.
fn mode_image<H: UiHost>(ui: &mut Ui<H>, id: PaneId, element: &str, mode: Option<u8>) {
    let (normal, pressed): (&[u8], &[u8]) = match mode {
        Some(0) => (b"stsbCharTalk.tga", b"stsbCharTalkDep.tga"),
        Some(1) => (b"stsbCharNeutral.tga", b"stsbCharNeutralDep.tga"),
        Some(2) => (b"stsbCharEnemy.tga", b"stsbCharEnemyDep.tga"),
        _ => return,
    };
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find(element) {
        let d = &mut pane.elems[e].def;
        d.bitmap = Some(normal.to_vec());
        d.depressed = Some(pressed.to_vec());
    }
}

/// The object list: the kind's templates, the short list's marked ones only while it is on; line 0 chosen.
fn build_objects<H: UiHost>(ui: &mut Ui<H>) {
    let Some(id) = pane_of(ui, "stobjectpane") else {
        return;
    };
    let (kind, short) = (ui.st.kind, !ui.st.long_list);
    let idx: Vec<usize> = ui
        .st
        .templates
        .iter()
        .enumerate()
        .filter(|(_, t)| kind.shows(t.category) && (!short || t.short))
        .map(|(i, _)| i)
        .collect();
    let lines: Vec<Vec<u8>> = idx
        .iter()
        .map(|&i| ui.st.templates[i].name.clone())
        .collect();
    {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("stopListBox") {
            pane.set_lines(e, &lines);
        }
        for (n, on) in [
            ("stopItemRadio", kind == ObjectKind::Items),
            ("stopActorRadio", kind == ObjectKind::Actors),
            ("stopPropRadio", kind == ObjectKind::Props),
            ("stopShortlistToggle", short),
        ] {
            if let Some(e) = pane.find(n) {
                pane.elems[e].checked = on;
            }
        }
    }
    ui.st.object_lines = idx;
    ui.st.object_chosen = None;
    if !lines.is_empty() {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("stopListBox") {
            pane.select_line(e, Some(0));
        }
        choose_object(ui, id, 0);
    } else {
        set_box(ui, id, "stopItemName", b"");
    }
}

fn choose_object<H: UiHost>(ui: &mut Ui<H>, id: PaneId, line: usize) {
    let Some(&t) = ui.st.object_lines.get(line) else {
        return;
    };
    ui.st.object_chosen = Some(line);
    let entry = &ui.st.templates[t];
    let text = if entry.text.is_empty() {
        entry.name.clone()
    } else {
        entry.text.clone()
    };
    set_box(ui, id, "stopItemName", &text);
}

/// Whether element `e` of pane `p` is the object pane's list.
pub(super) fn is_object_list<H: UiHost>(ui: &Ui<H>, p: PaneId, e: usize) -> bool {
    ui.pane_ref(p).stem == "stobjectpane" && ui.elem(p, e).name == "stoplistbox"
}

/// §5.2: pointing at a line of the object list shows the entry's text in `stopItemName` (its name when the text is
/// empty) and its text in the large description pane while the cursor rests on the line; pointing at no line (or at
/// an entry without a text) closes that pane. Run when the list becomes the hover element and when its line under the
/// cursor changes.
pub(super) fn object_list_rollover<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let entry = ui
        .elem(p, e)
        .text
        .hover_line
        .and_then(|l| ui.st.object_lines.get(l).copied())
        .map(|t| {
            (
                ui.st.templates[t].name.clone(),
                ui.st.templates[t].text.clone(),
            )
        });
    match entry {
        Some((name, text)) => {
            set_box(
                ui,
                p,
                "stopItemName",
                if text.is_empty() { &name } else { &text },
            );
            if text.is_empty() {
                screens::fade_out_descs(ui);
            } else {
                screens::show_large_text(ui, &text);
            }
        }
        None => screens::fade_out_descs(ui),
    }
}

/// The location list: every location of the chronicle, the host's own marked ` *` and chosen.
fn build_locations<H: UiHost>(ui: &mut Ui<H>, lists: &StLists) {
    let Some(id) = pane_of(ui, "stlocationpane") else {
        return;
    };
    let lines: Vec<Vec<u8>> = lists
        .locations
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mut l = n.clone();
            if lists.here == Some(i) {
                l.extend_from_slice(b" *");
            }
            l
        })
        .collect();
    {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("stlpListBox") {
            pane.set_lines(e, &lines);
            pane.select_line(e, lists.here);
        }
    }
    ui.st.location_chosen = lists.here;
    let name = lists
        .here
        .and_then(|i| lists.locations.get(i))
        .cloned()
        .unwrap_or_default();
    set_box(ui, id, "stlpLocationName", &name);
}

/// The scene list: the lines at or below the index grey.
fn build_scenes<H: UiHost>(ui: &mut Ui<H>, lists: &StLists) {
    let Some(id) = pane_of(ui, "stscenepane") else {
        return;
    };
    let lines: Vec<(Vec<u8>, [u8; 3])> = {
        let pane = ui.pane_ref(id);
        let normal = pane
            .find("stspListBox")
            .map_or(WHITE, |e| pane.text_color(e));
        lists
            .scenes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let grey = (i as i32) <= lists.scene_index;
                (s.clone(), if grey { SCENE_GREY } else { normal })
            })
            .collect()
    };
    fill(ui, id, "stspListBox", &lines);
    ui.st.scene_index = lists.scene_index;
    ui.st.scene_chosen = None;
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("stspListBox") {
        pane.select_line(e, None);
    }
}

/// The cast list: one line per used slot; no line chosen after a build.
fn build_cast<H: UiHost>(ui: &mut Ui<H>, lists: &StLists) {
    let Some(id) = pane_of(ui, "stcontrolpane") else {
        return;
    };
    let lines: Vec<Vec<u8>> = lists.cast.iter().map(|(_, t)| t.clone()).collect();
    {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("stcpCastList") {
            pane.set_lines(e, &lines);
            pane.select_line(e, None);
        }
    }
    ui.st.cast = lists.cast.clone();
}

/// The bar's and panes' boxes from the game's state, the elapsed time and,
/// when the game's state changed, the actor list.
pub(super) fn refresh<H: UiHost>(ui: &mut Ui<H>) {
    if !ui.st.mode {
        return;
    }
    let Some(s) = with_mp(ui, |h| h.st_status()) else {
        return;
    };
    ui.st.paused = s.paused;
    if let Some(bar) = pane_of(ui, BAR_STEM) {
        set_box(ui, bar, "sbCurrentTarget", &s.target);
        screens::set_checked(ui, bar, "sbPossessButton", s.possessed);
        screens::set_checked(ui, bar, "sbPauseButton", s.paused);
        mode_image(ui, bar, "sbCharModeButton", s.mode);
    }
    if let Some(cp) = pane_of(ui, "stcontrolpane") {
        screens::set_checked(ui, cp, "stcpAutoST", s.options & 0x800 != 0);
        screens::set_checked(ui, cp, "stcpAICheck", s.ai);
        screens::set_checked(ui, cp, "stcpGameLock", s.options & 0x8 != 0);
        screens::set_checked(ui, cp, "stcpCommLock", s.options & 0x80 != 0);
        if ui.st.elapsed != Some(s.elapsed_s) {
            ui.st.elapsed = Some(s.elapsed_s);
            let t = format!(
                "{:02} : {:02} : {:02}",
                s.elapsed_s / 3600,
                s.elapsed_s / 60 % 60,
                s.elapsed_s % 60
            );
            set_box(ui, cp, "stcpElapsedTime", t.as_bytes());
        }
    }
    if ui.st.built != Some(s.generation) {
        ui.st.built = Some(s.generation);
        let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
        build_actors(ui, &lists);
        // §7: the cast list follows the players joining and leaving while the pane is open.
        if ui.st.cast != lists.cast {
            build_cast(ui, &lists);
        }
    }
    sync_boxes(ui);
}

/// The bar's five pane boxes show their panes' open state.
fn sync_boxes<H: UiHost>(ui: &mut Ui<H>) {
    let Some(bar) = pane_of(ui, BAR_STEM) else {
        return;
    };
    let open: Vec<bool> = PANES.iter().map(|p| ui.is_open(p.file)).collect();
    let pane = ui.pane_mut_id(bar);
    for (p, on) in PANES.iter().zip(open) {
        if let Some(e) = pane.find(p.check) {
            pane.elems[e].checked = on;
        }
    }
}

/// One frame of the storyteller screens.
pub(super) fn tick<H: UiHost>(ui: &mut Ui<H>) {
    if !ui.st.mode {
        return;
    }
    if !ui.mp.net_game || ui.find_open(BAR_STEM).is_none() && ui.find_open("statusbarmp").is_some()
    {
        // The bar was replaced outside the switch (the game is over): character mode.
        if !ui.mp.net_game {
            reset(ui);
        }
        return;
    }
    // §2 point 3: the vault pane's opening forces character mode.
    if ui.is_open("vaultPane.nui") {
        switch_with(ui, false, false);
        return;
    }
    refresh(ui);
}

fn tool<H: UiHost>(ui: &mut Ui<H>, t: StTool) {
    with_mp(ui, |h| h.st_tool(t));
    refresh(ui);
}

/// A button of the storyteller bar or a pane. True when handled.
pub(super) fn activate<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str) -> bool {
    match (s, n) {
        ("statusbarmp", "sbstbutton") => switch(ui, true),
        (BAR_STEM, "sbstcharacterbutton") => switch(ui, false),
        (BAR_STEM, "sbcharmodebutton") => tool(ui, StTool::CharMode),
        (BAR_STEM, "sbrevivebutton") => tool(ui, StTool::Revive),
        (BAR_STEM, "sbdeleteobjectbutton") => tool(ui, StTool::Delete),
        (BAR_STEM, "sbsetghostbutton") => tool(ui, StTool::Ghost),
        (BAR_STEM, "sbadvancementbutton") => tool(ui, StTool::Advancement),
        ("stactorpane", b) => {
            let Some(a) = ui.st.actor_chosen else {
                return true;
            };
            let t = match b {
                "stapselect" => StTool::ActorSelect(a),
                "stappossess" => StTool::ActorPossess(a),
                "staprevive" => StTool::ActorRevive(a),
                "stapcharmode" => StTool::ActorMode(a),
                "stapdelete" => StTool::ActorDelete(a),
                "stapkill" => StTool::ActorKill(a),
                _ => return false,
            };
            let rebuild = matches!(
                t,
                StTool::ActorRevive(_) | StTool::ActorDelete(_) | StTool::ActorKill(_)
            );
            tool(ui, t);
            if rebuild {
                let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
                build_actors(ui, &lists);
            }
            if n == "stapcharmode"
                && let Some(id) = pane_of(ui, "stactorpane")
            {
                let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
                if let Some(i) = lists.actors.iter().position(|l| l.id == a) {
                    mode_image(ui, id, "stapCharMode", Some(lists.actors[i].mode));
                }
            }
        }
        ("stobjectpane", "stopcreate") => {
            if let Some(&t) = ui.st.object_chosen.and_then(|l| ui.st.object_lines.get(l)) {
                let name = ui.st.templates[t].name.clone();
                tool(ui, StTool::Create(name));
            }
        }
        ("stlocationpane", "stlpload") => {
            if let Some(l) = ui.st.location_chosen {
                tool(ui, StTool::Load(l));
            }
        }
        ("stlocationpane", "stlpjumpall") => {
            if let Some(l) = ui.st.location_chosen {
                tool(ui, StTool::JumpAll(l));
            }
        }
        ("stscenepane", "stspadvance") => {
            tool(ui, StTool::Advance);
            rebuild_scenes(ui);
        }
        ("stscenepane", "stspskipto") => {
            if let Some(l) = ui.st.scene_chosen {
                tool(ui, StTool::SkipTo(l));
                rebuild_scenes(ui);
            }
        }
        ("stcontrolpane", "stcpkickbutton") => kick_question(ui, p),
        _ => return false,
    }
    let _ = p;
    true
}

fn rebuild_scenes<H: UiHost>(ui: &mut Ui<H>) {
    let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
    build_scenes(ui, &lists);
}

/// `stcpKickButton` with a cast line chosen: the warning box with OK and Cancel.
fn kick_question<H: UiHost>(ui: &mut Ui<H>, _p: PaneId) {
    let Some(k) = ui.st.cast_chosen else {
        return;
    };
    let Some(name) = ui
        .st
        .cast
        .iter()
        .find(|(s, _)| *s == k)
        .map(|(_, n)| n.clone())
    else {
        return;
    };
    if ui.screens.msgbox.is_some() {
        return;
    }
    let Some(id) = ui.fresh_pane("messageBox.nui") else {
        return;
    };
    let title = ui.host.text("UI_WARNING");
    let mut text = ui.host.text("UI_STCPKICKQUESTION");
    text.extend_from_slice(&name);
    text.push(b'?');
    ui.st.kick = Some(k);
    screens::show_message_box(ui, id, screens::MsgFor::StKick, title, text, true, true);
}

/// The warning box's answer: OK kicks the slot.
pub(super) fn kick_answer<H: UiHost>(ui: &mut Ui<H>, ok: bool) {
    let Some(k) = ui.st.kick.take() else { return };
    if ok {
        tool(ui, StTool::Kick(k));
        let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
        build_cast(ui, &lists);
    }
}

/// A check box of the storyteller bar or a pane changed.
pub(super) fn checkbox_changed<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str) {
    let checked = screens::is_checked(ui, p, n);
    match (s, n) {
        (BAR_STEM, "sbpossessbutton") => tool(ui, StTool::Possess),
        (BAR_STEM, "sbpausebutton") => tool(ui, StTool::Pause(checked)),
        (BAR_STEM, b) => {
            if let Some(pane) = PANES.iter().find(|x| x.check == b) {
                toggle(ui, pane);
            }
        }
        ("stobjectpane", "stopitemradio") => set_kind(ui, ObjectKind::Items),
        ("stobjectpane", "stopactorradio") => set_kind(ui, ObjectKind::Actors),
        ("stobjectpane", "stoppropradio") => set_kind(ui, ObjectKind::Props),
        ("stobjectpane", "stopshortlisttoggle") => {
            ui.st.long_list = !checked;
            build_objects(ui);
        }
        ("stcontrolpane", "stcpautost") => tool(ui, StTool::AutoSt(checked)),
        ("stcontrolpane", "stcpaicheck") => tool(ui, StTool::Ai(checked)),
        ("stcontrolpane", "stcpgamelock") => tool(ui, StTool::GameLock(checked)),
        ("stcontrolpane", "stcpcommlock") => tool(ui, StTool::CommLock(checked)),
        _ => {}
    }
}

fn set_kind<H: UiHost>(ui: &mut Ui<H>, k: ObjectKind) {
    ui.st.kind = k;
    build_objects(ui);
}

/// A line of a storyteller list was pressed.
pub(super) fn list_selected<H: UiHost>(ui: &mut Ui<H>, p: PaneId, s: &str, n: &str, line: usize) {
    match (s, n) {
        ("stactorpane", "staplistbox") => {
            let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
            if lists.actors.get(line).map(|a| a.id) != ui.st.actors.get(line).copied() {
                // The list no longer matches the game: rebuilt at its next refresh.
                ui.st.built = None;
            }
            choose_actor(ui, p, line, &lists);
        }
        ("stobjectpane", "stoplistbox") => choose_object(ui, p, line),
        ("stlocationpane", "stlplistbox") => {
            ui.st.location_chosen = Some(line);
            let lists = with_mp(ui, |h| h.st_lists()).unwrap_or_default();
            let name = lists.locations.get(line).cloned().unwrap_or_default();
            set_box(ui, p, "stlpLocationName", &name);
        }
        ("stscenepane", "stsplistbox") => {
            // §6: the lines at or below the index of the last build cannot be chosen.
            if (line as i32) <= ui.st.scene_index {
                let before = ui.st.scene_chosen;
                let pane = ui.pane_mut_id(p);
                if let Some(e) = pane.find("stspListBox") {
                    pane.select_line(e, before);
                }
            } else {
                ui.st.scene_chosen = Some(line);
            }
        }
        ("stcontrolpane", "stcpcastlist") => {
            // §7: the host's own line cannot be chosen.
            match ui.st.cast.get(line) {
                Some((k, name)) if *k != 0 => {
                    ui.st.cast_chosen = Some(*k);
                    let name = name.clone();
                    set_box(ui, p, "stcpSelectedBox", &name);
                }
                _ => {
                    let before = ui
                        .st
                        .cast_chosen
                        .and_then(|k| ui.st.cast.iter().position(|(s, _)| *s == k));
                    let pane = ui.pane_mut_id(p);
                    if let Some(e) = pane.find("stcpCastList") {
                        pane.select_line(e, before);
                    }
                }
            }
        }
        _ => {}
    }
}

/// The storyteller's keys, from the gameplay keys. True when the key was taken.
pub(super) fn key<H: UiHost>(ui: &mut Ui<H>, a: Action) -> bool {
    if !ui.mp.net_game {
        return false;
    }
    match a {
        Action::StMode => {
            if !host_side(ui) {
                return false;
            }
            ui.sound(UiSound::ButtonDepress);
            let on = !ui.st.mode;
            switch(ui, on);
            true
        }
        _ if !ui.st.mode => false,
        Action::StPossess => {
            ui.sound(UiSound::ButtonDepress);
            tool(ui, StTool::Possess);
            true
        }
        Action::StNextPlayer => {
            ui.sound(UiSound::ButtonDepress);
            tool(ui, StTool::Tab);
            true
        }
        Action::StOwnPlayer => {
            ui.sound(UiSound::ButtonDepress);
            tool(ui, StTool::Period);
            true
        }
        a => {
            let Some(p) = PANES.iter().find(|p| p.key == a) else {
                return false;
            };
            ui.sound(UiSound::ButtonDepress);
            toggle(ui, p);
            true
        }
    }
}

/// The shared elements of the multiplayer bar added to the storyteller bar's layout, as engine elements.
pub(super) fn add_shared(st: &mut vtm_formats::nui::Layout, mp: &vtm_formats::nui::Layout) {
    let mut added = 0;
    for n in SHARED {
        if st.elements.iter().any(|e| e.name == n.as_bytes()) {
            continue;
        }
        if let Some(e) = mp.elements.iter().find(|e| e.name == n.as_bytes()) {
            st.elements.push(e.clone());
            added += 1;
        }
    }
    st.engine_elements += added;
}
