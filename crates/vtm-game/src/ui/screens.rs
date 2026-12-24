//! The screens of `menus` §10 (main menu, single player, escape menu, options and their pages, save and load
//! dialogs, message and input boxes, credits, console, multiplayer selection), the gameplay keys of §7.2 / §8.2
//! and the hint rule of §5.1. Every action is keyed by pane stem and element name as the layouts write them.

use vtm_formats::config::Action;
use vtm_formats::nui::ElementKind;

use super::detail;
use super::events::{PartyKey, Request, UiSound};
use super::host::UiHost;
use super::messages::{self, Credits};
use super::pane::Fade;
use super::text;
use super::{Key, PaneId, Ui};

/// What a message box was opened for (its OK / Cancel go back to the opener).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MsgFor {
    /// `spNewButton` with an autosave.
    NewGame,
    /// `spSaveSaveButton` on a used slot.
    SaveOverwrite,
    /// The input box OK with an empty name.
    SaveEmptyName,
    /// `opDisOKButton` when a restart is needed.
    DisplayRestart,
    /// A 3D provider that does not open.
    ProviderFailed,
    /// A box of the multiplayer screens whose OK does nothing more.
    MpInfo,
    /// The character select's delete warning.
    MpDelete,
    /// The storyteller's kick warning.
    StKick,
}

/// Screen state kept between frames.
#[derive(Default)]
pub(super) struct State {
    pub(super) msgbox: Option<(PaneId, MsgFor)>,
    pub(super) inputbox: Option<PaneId>,
    /// The slot of each line of the save / load list.
    save_slots: Vec<u32>,
    load_slots: Vec<u32>,
    /// Display page: the device list's devices, the gamma when the page opened, the detail level shown.
    device: usize,
    mode: Option<usize>,
    gamma_open: f32,
    /// The anti-aliasing step the advanced page opened with (Cancel and ESCAPE put it back).
    aa_open: u32,
    /// The DLSS step the advanced page opened with.
    dlss_open: u32,
    /// The vsync state the advanced page opened with.
    vsync_open: bool,
    /// The ray-tracing step the advanced page opened with.
    rt_open: u32,
    quality_open: vtm_formats::config::ImageQuality,
    pub(super) draft: super::quality::Draft,
    pub(super) keys: super::keybinds::Draft,
    detail: u32,
    adv_changed: bool,
    credits: Option<(PaneId, Credits)>,
    console_history: Vec<Vec<u8>>,
    /// The save (true) or load (false) dialog requested in this frame, opened at its end.
    pending_dialog: Option<bool>,
    /// The reading screen opened by `Ui::open_reading_screen` and not yet closed: whether the status bar was open when
    /// it opened.
    pub(super) reading_bar: Option<bool>,
}

const DETAIL_KEYS: [&str; 5] = [
    "UI_DETAIL_VERYLOW",
    "UI_DETAIL_LOW",
    "UI_DETAIL_NORMAL",
    "UI_DETAIL_HIGH",
    "UI_DETAIL_CUSTOM",
];
const CUSTOM: u32 = 4;
/// The buttons whose screen acts on the press: the controls page's two, and the character create screen's
/// two (`mp screens` §4.5: O `mp_screens_640x480`, Create acts in the press frame, t 87 and t 231; Cancel, not
/// observed, as the screen's other button, VERIFICATION Q2645).
pub(super) const PRESS_BUTTONS: [&str; 4] = [
    "opconokbutton",
    "opconcancelbutton",
    "mppccreatebutton",
    "mppccancelbutton",
];
const HISTORY: usize = 32;

fn stem<H: UiHost>(ui: &Ui<H>, p: PaneId) -> String {
    ui.pane_ref(p).stem.clone()
}

fn name<H: UiHost>(ui: &Ui<H>, p: PaneId, e: usize) -> String {
    ui.pane_ref(p).elems[e].name.clone()
}

pub(super) fn set_text<H: UiHost>(ui: &mut Ui<H>, p: PaneId, element: &str, lines: &[Vec<u8>]) {
    let pane = ui.pane_mut_id(p);
    if let Some(e) = pane.find(element) {
        pane.set_lines(e, lines);
    }
}

pub(super) fn set_hidden<H: UiHost>(ui: &mut Ui<H>, p: PaneId, element: &str, hidden: bool) {
    let pane = ui.pane_mut_id(p);
    if let Some(e) = pane.find(element) {
        pane.elems[e].hidden = hidden;
        if hidden && pane.focus == Some(e) {
            pane.focus = pane.next_focus(Some(e), false);
        }
    }
}

pub(super) fn set_checked<H: UiHost>(ui: &mut Ui<H>, p: PaneId, element: &str, on: bool) {
    let pane = ui.pane_mut_id(p);
    if let Some(e) = pane.find(element) {
        check(pane, e, on);
    }
}

pub(super) fn is_checked<H: UiHost>(ui: &Ui<H>, p: PaneId, element: &str) -> bool {
    let pane = ui.pane_ref(p);
    pane.find(element).is_some_and(|e| pane.elems[e].checked)
}

/// Sets a check box; a radio button checks itself and unchecks the others of its group.
fn check(pane: &mut super::Pane, e: usize, on: bool) {
    let group = pane.elems[e].def.radio_group;
    if group != 0 {
        if on {
            for (i, el) in pane.elems.iter_mut().enumerate() {
                if el.def.kind == ElementKind::CheckBox && el.def.radio_group == group {
                    el.checked = i == e;
                }
            }
        }
    } else {
        pane.elems[e].checked = on;
    }
}

pub(super) fn substitute(text: &[u8], n: u32) -> Vec<u8> {
    match text.windows(2).position(|w| w == b"%d") {
        Some(i) => {
            let mut v = text[..i].to_vec();
            v.extend_from_slice(n.to_string().as_bytes());
            v.extend_from_slice(&text[i + 2..]);
            v
        }
        None => text.to_vec(),
    }
}

// -------------------------------------------------------------------------------------------------------------
// Opening screens
// -------------------------------------------------------------------------------------------------------------

/// §10.1.
pub(super) fn open_main_menu<H: UiHost>(ui: &mut Ui<H>) {
    while ui.layers.len() > 1 {
        ui.pop_layer_silent();
    }
    let base: Vec<PaneId> = ui.layers.last().cloned().unwrap_or_default();
    for id in base.into_iter().rev() {
        ui.close_id(id);
    }
    ui.layers = vec![Vec::new()];
    ui.screens.credits = None;
    // A reading screen closed by the return to the main menu brings no status bar back.
    ui.screens.reading_bar = None;
    // `hud` rev 21 §13.2: the closing of all HUD panes ends a running 1.5 s mode.
    ui.rollover.cancel_large();
    if let Some(id) = ui.pane_id("mainMenu.nui") {
        ui.open_id(id);
    }
    // The version line.
    let mut text = ui.host.text("UI_VERSION");
    text.push(b' ');
    text.extend(ui.host.program_version());
    let width = ui
        .assets
        .font(b"defaultFont15")
        .map_or(0, |f| f.text_width(&text));
    ui.messages.push(messages::version_line(text, width));
}

/// The reset set of §10.4.1: the escape menu, the save dialog, the console, the city map, the shop, the vault and
/// the advancement screen (`statusBarADV.nui`, rev 3).
pub(crate) fn close_reset_set<H: UiHost>(ui: &mut Ui<H>) {
    for s in [
        "escapemenu",
        "console",
        "buysellpane",
        "vaultpane",
        "statusbaradv",
    ] {
        if let Some(id) = ui.find_open(s) {
            ui.close_id(id);
        }
    }
    if let Some(map) = ui.host.city_map()
        && let Some(id) = ui.find_open(&super::pane::stem_of(&map))
    {
        ui.close_id(id);
    }
    if let Some(id) = ui.find_open("spsave") {
        ui.pop_layers_through(id);
    }
}

/// §10.4.1.
pub(super) fn open_options<H: UiHost>(ui: &mut Ui<H>) {
    close_reset_set(ui);
    ui.push_layer();
    if let Some(id) = ui.fresh_pane("options.nui") {
        ui.open_id(id);
    }
    ui.discard_keys = true;
}

/// §10.5.1.
pub(super) fn open_save<H: UiHost>(ui: &mut Ui<H>) {
    if ui.find_open("spsave").is_some() {
        return;
    }
    close_reset_set(ui);
    ui.push_layer();
    let Some(id) = ui.pane_id("spSave.nui") else {
        return;
    };
    ui.open_id(id);
    let titles = ui.host.save_titles();
    let slot_text = ui.host.text("UI_SPLOADSAVE_SLOT");
    let unused = ui.host.text("UI_SPLOADSAVE_UNUSEDSLOT");
    let mut lines = Vec::new();
    let mut slots = Vec::new();
    for slot in 1..30u32 {
        let mut l = substitute(&slot_text, slot);
        l.push(b'\n');
        match titles.get(slot as usize).cloned().flatten() {
            Some(t) => l.extend(t),
            None => l.extend_from_slice(&unused),
        }
        lines.push(l);
        slots.push(slot);
    }
    ui.screens.save_slots = slots;
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("spSaveList") {
        pane.set_lines(e, &lines);
        pane.select_line(e, Some(0));
    }
    ui.discard_keys = true;
}

/// §2.4 rev 9: requests the save dialog (`CodexSequence.SaveGame`): it opens at the end of the frame.
pub(super) fn request_save<H: UiHost>(ui: &mut Ui<H>) {
    ui.screens.pending_dialog = Some(true);
}

/// §2.4 rev 9: the end of the frame opens the save or load dialog requested in it.
pub(super) fn end_of_frame<H: UiHost>(ui: &mut Ui<H>) {
    match ui.screens.pending_dialog.take() {
        Some(true) => open_save(ui),
        Some(false) => open_load(ui),
        None => {}
    }
}

/// §10.5.2.
fn open_load<H: UiHost>(ui: &mut Ui<H>) {
    if ui.find_open("spload").is_some() {
        return;
    }
    close_reset_set(ui);
    ui.push_layer();
    let Some(id) = ui.pane_id("spLoad.nui") else {
        return;
    };
    ui.open_id(id);
    let titles = ui.host.save_titles();
    let slot_text = ui.host.text("UI_SPLOADSAVE_SLOT");
    let auto = ui.host.text("UI_SPLOADSAVE_AUTOSAVE");
    let mut lines = Vec::new();
    let mut slots = Vec::new();
    for (slot, t) in titles.iter().enumerate().take(30) {
        let Some(t) = t else { continue };
        let mut l = if slot == 0 {
            auto.clone()
        } else {
            substitute(&slot_text, slot as u32)
        };
        l.push(b'\n');
        l.extend_from_slice(t);
        lines.push(l);
        slots.push(slot as u32);
    }
    ui.screens.load_slots = slots;
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("spLoadList") {
        pane.set_lines(e, &lines);
        let first = (!lines.is_empty()).then_some(0);
        pane.select_line(e, first);
    }
    ui.discard_keys = true;
}

/// A message box: at most one at a time.
pub(super) fn message_box<H: UiHost>(
    ui: &mut Ui<H>,
    purpose: MsgFor,
    title: &str,
    message: &str,
    ok: bool,
    cancel: bool,
    pos: Option<(i32, i32)>,
) {
    if ui.screens.msgbox.is_some() {
        return;
    }
    let Some(id) = ui.fresh_pane("messageBox.nui") else {
        return;
    };
    if let Some(p) = pos {
        ui.pane_mut_id(id).pos = p;
    }
    let t = ui.host.text(title);
    let m = ui.host.text(message);
    show_message_box(ui, id, purpose, t, m, ok, cancel);
}

pub(super) fn show_message_box<H: UiHost>(
    ui: &mut Ui<H>,
    id: PaneId,
    purpose: MsgFor,
    t: Vec<u8>,
    m: Vec<u8>,
    ok: bool,
    cancel: bool,
) {
    set_text(ui, id, "mbTitle", &[t]);
    set_text(ui, id, "mbTextBox", &[m]);
    set_hidden(ui, id, "mbOkButton", !ok);
    set_hidden(ui, id, "mbCancelButton", !cancel);
    ui.open_id(id);
    ui.screens.msgbox = Some((id, purpose));
}

/// The input box of the save flow.
fn input_box<H: UiHost>(ui: &mut Ui<H>) {
    if ui.screens.inputbox.is_some() {
        return;
    }
    let Some(id) = ui.fresh_pane("inputBox.nui") else {
        return;
    };
    let title = ui.host.text("UI_SPLOADSAVE_ENTERNAME");
    set_text(ui, id, "ibTitle", &[title]);
    let proposal = ui.host.save_name_proposal();
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("ibEdit") {
        pane.elems[e].edit.limit = 120;
        pane.elems[e].edit.text = proposal.into_iter().take(120).collect();
    }
    ui.open_id(id);
    ui.screens.inputbox = Some(id);
}

fn close_msgbox<H: UiHost>(ui: &mut Ui<H>) -> Option<MsgFor> {
    let (id, purpose) = ui.screens.msgbox.take()?;
    ui.close_id(id);
    Some(purpose)
}

fn close_inputbox<H: UiHost>(ui: &mut Ui<H>) {
    if let Some(id) = ui.screens.inputbox.take() {
        ui.close_id(id);
    }
}

/// A message box's result goes back to its opener.
fn msgbox_result<H: UiHost>(ui: &mut Ui<H>, ok: bool) {
    let Some(purpose) = close_msgbox(ui) else {
        return;
    };
    match (purpose, ok) {
        (MsgFor::NewGame, true) => {
            ui.close("sp.nui");
            ui.request(Request::NewGame);
        }
        (MsgFor::NewGame, false) => {
            ui.close("sp.nui");
            open_main_menu(ui);
        }
        (MsgFor::SaveOverwrite, true) => input_box(ui),
        (MsgFor::MpDelete, true) => super::mp::delete_ok(ui),
        (MsgFor::StKick, ok) => super::st::kick_answer(ui, ok),
        (MsgFor::DisplayRestart, true) => close_page(ui, "optionsdisplay"),
        _ => {}
    }
}

/// The input box's OK / Cancel.
fn inputbox_result<H: UiHost>(ui: &mut Ui<H>, ok: bool) {
    let Some(id) = ui.screens.inputbox else {
        return;
    };
    if !ok {
        close_inputbox(ui);
        if ui.mp.password_for.is_some() {
            super::mp::password_result(ui, false, Vec::new());
        }
        return;
    }
    let pane = ui.pane_ref(id);
    let text = pane
        .find("ibEdit")
        .map(|e| pane.elems[e].edit.text.clone())
        .unwrap_or_default();
    close_inputbox(ui);
    if ui.mp.password_for.is_some() {
        super::mp::password_result(ui, true, text);
        return;
    }
    if text.is_empty() {
        message_box(
            ui,
            MsgFor::SaveEmptyName,
            "UI_GENERAL_ERROR",
            "UI_NET_PLEASEENTERNAME",
            true,
            false,
            None,
        );
        return;
    }
    let slot = selected_slot(ui, "spsave", "spSaveList", true).unwrap_or(1);
    ui.request(Request::SaveGame {
        slot,
        title: text.into_iter().take(119).collect(),
    });
    ui.request(Request::MessageLog("SPLOADSAVE_GAMESAVED".into()));
    if let Some(sid) = ui.find_open("spsave") {
        ui.pop_layers_through(sid);
    }
}

fn selected_slot<H: UiHost>(ui: &Ui<H>, stem: &str, list: &str, save: bool) -> Option<u32> {
    let id = ui.find_open(stem)?;
    let pane = ui.pane_ref(id);
    let e = pane.find(list)?;
    let line = pane.elems[e].text.selected?;
    let slots = if save {
        &ui.screens.save_slots
    } else {
        &ui.screens.load_slots
    };
    slots.get(line).copied()
}

fn save_action<H: UiHost>(ui: &mut Ui<H>) {
    let Some(slot) = selected_slot(ui, "spsave", "spSaveList", true) else {
        return;
    };
    let used = ui
        .host
        .save_titles()
        .get(slot as usize)
        .is_some_and(Option::is_some);
    if used {
        message_box(
            ui,
            MsgFor::SaveOverwrite,
            "UI_WARNING",
            "UI_SPLOADSAVE_OVERWRITESAVE",
            true,
            true,
            None,
        );
    } else {
        input_box(ui);
    }
}

fn load_action<H: UiHost>(ui: &mut Ui<H>) {
    let Some(slot) = selected_slot(ui, "spload", "spLoadList", false) else {
        return;
    };
    if let Some(id) = ui.find_open("spload") {
        ui.pop_layers_through(id);
    }
    ui.request(Request::LoadGame { slot });
}

fn close_layer_of<H: UiHost>(ui: &mut Ui<H>, stem: &str) {
    if let Some(id) = ui.find_open(stem) {
        ui.pop_layers_through(id);
    }
}

/// Closes an options page: its layer (back to the hub or to the display page).
fn close_page<H: UiHost>(ui: &mut Ui<H>, stem: &str) {
    close_layer_of(ui, stem);
}

const MOVEMENT_BOX: &str = "opconimprovedmovement";
const MOVEMENT_LABEL: &str = "opconmovementlabel";

/// Extend the first group by one row, sliding its decorative foot into the gap above Coterie AI.
pub(super) fn add_movement_control(layout: &mut vtm_formats::nui::Layout) {
    use vtm_formats::nui::{BackgroundPatch, Element};
    let Some(mut check) = layout
        .elements
        .iter()
        .find(|e| e.name == b"opconautoquickslot")
        .cloned()
    else {
        return;
    };
    if layout
        .elements
        .iter()
        .any(|e| e.name == MOVEMENT_BOX.as_bytes())
    {
        return;
    }
    check.name = MOVEMENT_BOX.as_bytes().to_vec();
    check.pos.1 -= 16;
    let mut label = Element::new(ElementKind::TextBox);
    label.name = MOVEMENT_LABEL.as_bytes().to_vec();
    label.pos = (193, check.pos.1);
    label.size = (237, 16);
    label.font = Some(b"defaultfont.nfd".to_vec());
    label.flags = super::pane::FLAG_BACKDROP;
    label.textbox_flags = text::TB_CENTRE | text::TB_FIXED | text::TB_NO_CURSOR;
    layout.elements.extend([label, check]);
    layout.engine_elements += 2;
    let patch = |src, dst| BackgroundPatch {
        src,
        dst,
        key: None,
    };
    // Reuse the checkbox column and a strip of blank fill from the repeat attack row.
    layout.engine_patches.extend([
        patch((181, 312, 278, 40), (181, 296)),
        patch((181, 368, 278, 16), (181, 336)),
    ]);
    for x in (238..388).step_by(50) {
        layout
            .engine_patches
            .push(patch((194, 368, 50, 16), (x, 336)));
    }
}

/// Opens an options page on a new layer and fills it from the settings.
fn open_page<H: UiHost>(ui: &mut Ui<H>, file: &str) {
    ui.push_layer();
    let Some(id) = ui.fresh_pane(file) else {
        return;
    };
    match super::pane::stem_of(file).as_str() {
        "optionsgameplay" => {
            let o = ui.host.game_options();
            set_checked(ui, id, "opgpBloodOn", o.get("NoBlood").unwrap_or(false));
            set_checked(
                ui,
                id,
                "opgpSubtitling",
                o.get("ForceSubtitles").unwrap_or(false),
            );
            let forced = ui.host.registry_forces_no_blood();
            set_hidden(ui, id, "opgpBloodOn", forced);
        }
        "optionscontrols" => {
            let o = ui.host.game_options();
            set_checked(ui, id, MOVEMENT_BOX, o.improved_movement.unwrap_or(false));
            let pane = ui.pane_mut_id(id);
            if let Some(e) = pane.find(MOVEMENT_LABEL) {
                pane.add_line(e, b"improved movement", [255, 207, 97]);
            }
            super::keybinds::label_button(ui, id);
            for (b, k) in CONTROL_BOXES {
                set_checked(ui, id, b, o.get(k).unwrap_or(false));
            }
        }
        "optionsdisplay" => {
            let (devices, cur) = ui.host.display_devices();
            ui.screens.device = cur;
            let pane = ui.pane_mut_id(id);
            if let Some(e) = pane.find("opdisDeviceList") {
                pane.set_lines(e, &devices);
                pane.select_line(e, (cur < devices.len()).then_some(cur));
            }
            fill_modes(ui, id);
            ui.screens.detail = ui.host.detail_level().min(CUSTOM);
            show_detail(ui, id, "opdisDetailString");
            let gamma = ui.host.gamma();
            ui.screens.gamma_open = gamma;
            let can = ui.host.can_set_gamma();
            let pane = ui.pane_mut_id(id);
            if let Some(b) = pane.find("opdisGammaScroll") {
                pane.set_bar_range(b, 5, 20);
                pane.set_bar_value(b, (f64::from(gamma) * 10.0) as i32);
            }
            set_hidden(ui, id, "opdisGammaSlider", !can);
            ui.screens.adv_changed = false;
        }
        "optionsdisplayadv" => {
            ui.screens.quality_open = ui.host.image_quality();
            set_text(ui, id, "qualitytitle", &[b"Image Quality".to_vec()]);
            show_detail(ui, id, "opdaDetailString");
            load_adv_controls(ui, id);
            load_anti_alias(ui, id);
            load_dlss(ui, id);
            load_vsync(ui, id);
            load_ray_tracing(ui, id);
        }
        "imagequality" => super::quality::load(ui, id),
        "keybindings" => super::keybinds::load(ui, id),
        "optionssound" => {
            let (providers, cur) = ui.host.sound_providers();
            let pane = ui.pane_mut_id(id);
            if let Some(e) = pane.find("opso3dProviderList") {
                pane.set_lines(e, &providers);
                pane.select_line(e, cur.filter(|&c| c < providers.len()));
            }
            let m = ui.host.mixer();
            let speaker = SPEAKERS
                .iter()
                .find(|(_, t)| *t == m.speaker_type)
                .map(|(b, _)| *b);
            if let Some(b) = speaker {
                set_checked(ui, id, b, true);
            }
            let pane = ui.pane_mut_id(id);
            for (bar, v) in [
                ("opsoMusicScroll", m.music_volume),
                ("opsoSoundScroll", m.effects_volume),
            ] {
                if let Some(b) = pane.find(bar) {
                    pane.set_bar_range(b, 0, 100);
                    pane.set_bar_value(b, (f64::from(v) * 100.0) as i32);
                }
            }
        }
        _ => {}
    }
    ui.open_id(id);
}

/// The settings the advanced page shows for the current detail level: the built-in values of
/// Very low .. High, the custom settings for the custom level.
fn adv_values<H: UiHost>(ui: &Ui<H>) -> vtm_formats::config::RenderValues {
    detail::builtin_level(ui.screens.detail).unwrap_or_else(|| ui.host.custom_detail())
}

/// Loads the advanced page's controls from the settings of the current detail level (at the opening, and when
/// `opdaDetailLess` / `opdaDetailMore` change the level).
fn load_adv_controls<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let v = adv_values(ui);
    for b in &detail::BOXES {
        set_checked(ui, id, b.element, detail::box_checked(b, &v));
    }
    let pane = ui.pane_mut_id(id);
    for (bar, setting) in detail::SLIDERS {
        if let Some(b) = pane.find(bar) {
            let n = pane.elems[b].def.quanta;
            pane.set_bar_range(b, 0, n);
            if let Some(step) = detail::shown_step(setting, &v, n) {
                pane.set_bar_value(b, step);
            }
        }
    }
}

/// The engine's anti-aliasing control at the opening of the advanced page: the current step (its caption and labels
/// are art patches of the layout, `detail::aa_patches`). It is not a detail-level setting, so a change of the level
/// leaves it alone.
fn load_anti_alias<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let step = ui.host.anti_alias().min(detail::AA_STEPS as u32);
    ui.screens.aa_open = step;
    let pane = ui.pane_mut_id(id);
    if let Some(b) = pane.find(detail::AA_BAR) {
        pane.set_bar_range(b, 0, pane.elems[b].def.quanta);
        pane.set_bar_value(b, step as i32);
    }
}

/// The engine's DLSS control at the opening of the advanced page: the stored step,
/// whatever F11 did; with the two-step control (an output below 2560 x 1440) a stored upscaling step shows as DLAA and
/// stays stored as it is (Cancel puts it back; OK stores only a step the bar was moved to). Like the anti-aliasing
/// control it is not a detail-level setting.
fn load_dlss<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let stored = ui.host.dlss().min(detail::DLSS_STEPS as u32);
    ui.screens.dlss_open = stored;
    let pane = ui.pane_mut_id(id);
    if let Some(b) = pane.find(detail::DLSS_BAR) {
        let quanta = pane.elems[b].def.quanta;
        pane.set_bar_range(b, 0, quanta);
        pane.set_bar_value(b, (stored as i32).min(quanta));
    }
}

/// The engine's vsync control at the opening of the advanced page: on (step 1) while value 8
/// of the `optionFlags` in force is clear, off (step 0) while it is set. Like the anti-aliasing control it is not a
/// detail-level setting.
fn load_vsync<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let on = ui.host.vsync();
    ui.screens.vsync_open = on;
    let pane = ui.pane_mut_id(id);
    if let Some(b) = pane.find(detail::VSYNC_BAR) {
        pane.set_bar_range(b, 0, pane.elems[b].def.quanta);
        pane.set_bar_value(b, i32::from(on));
    }
}

/// The engine's ray-tracing control at the opening of the advanced page: the
/// stored step, whatever F9 did. Like the anti-aliasing control it is not a detail-level setting.
fn load_ray_tracing<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let stored = ui.host.ray_tracing().min(detail::RT_STEPS as u32);
    ui.screens.rt_open = stored;
    let pane = ui.pane_mut_id(id);
    if let Some(b) = pane.find(detail::RT_BAR) {
        pane.set_bar_range(b, 0, pane.elems[b].def.quanta);
        pane.set_bar_value(b, stored as i32);
    }
}

/// The advanced page closes without OK (Cancel, ESCAPE): the anti-aliasing, DLSS and ray-tracing steps and the vsync
/// state it opened with come back.
fn adv_cancel<H: UiHost>(ui: &mut Ui<H>) {
    if ui.host.image_quality() != ui.screens.quality_open {
        ui.host.set_image_quality(ui.screens.quality_open);
    }
    let open = ui.screens.aa_open;
    if ui.host.anti_alias() != open {
        ui.host.set_anti_alias(open);
    }
    let open = ui.screens.dlss_open;
    if ui.host.dlss_available() && ui.host.dlss() != open {
        ui.host.set_dlss(open);
    }
    let open = ui.screens.vsync_open;
    if ui.host.vsync() != open {
        ui.host.set_vsync(open);
    }
    let open = ui.screens.rt_open;
    if ui.host.rt_available() && ui.host.ray_tracing() != open {
        ui.host.set_ray_tracing(open);
    }
    close_page(ui, "optionsdisplayadv");
}

/// OK on the advanced page after a control was changed: the controls become the custom settings.
fn store_adv_controls<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    let mut v = ui.host.custom_detail();
    for b in detail::BOXES.iter().filter(|b| b.stored) {
        detail::store_box(b, is_checked(ui, p, b.element), &mut v);
    }
    let pane = ui.pane_ref(p);
    for (bar, setting) in detail::SLIDERS {
        if let Some(b) = pane.find(bar) {
            detail::store_step(setting, pane.elems[b].bar.value, &mut v);
        }
    }
    ui.host.store_custom_detail(v);
}

const CONTROL_BOXES: [(&str, &str); 10] = [
    ("opConMousePitch", "MousePitch"),
    ("opConCameraSlew", "AutoSlew"),
    ("opConRepeatAttack", "RepeatAttack"),
    ("opConAutoQuickSlot", "BackpackAutoLoad"),
    ("opConQuickDisc", "UseQuickDisc"),
    ("opConQuickItems", "UseQuickItems"),
    ("opConHealing", "CastHealing"),
    ("opConBuff", "CastBuff"),
    ("opConDamage", "CastDamage"),
    ("opConSpecial", "CastSpecial"),
];

const SPEAKERS: [(&str, u32); 4] = [
    ("opso2speakers", 0),
    ("opsoHeadphones", 1),
    ("opsoSurround", 2),
    ("opso4speakers", 3),
];

fn fill_modes<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let (modes, cur) = ui.host.video_modes(ui.screens.device);
    ui.screens.mode = cur;
    let pane = ui.pane_mut_id(id);
    if let Some(e) = pane.find("opdisVideoModeList") {
        pane.set_lines(e, &modes);
        pane.select_line(e, cur.filter(|&c| c < modes.len()));
    }
}

fn show_detail<H: UiHost>(ui: &mut Ui<H>, id: PaneId, element: &str) {
    let t = ui.host.text(DETAIL_KEYS[ui.screens.detail as usize]);
    set_text(ui, id, element, &[t]);
}

/// Shows the current detail level in both detail texts (the display page and the advanced page).
fn show_details<H: UiHost>(ui: &mut Ui<H>) {
    for (s, e) in [
        ("optionsdisplay", "opdisDetailString"),
        ("optionsdisplayadv", "opdaDetailString"),
    ] {
        if let Some(id) = ui.find_open(s) {
            show_detail(ui, id, e);
        }
    }
}

pub(super) fn open_credits<H: UiHost>(ui: &mut Ui<H>) {
    // Rev 3: opening the credits removes every screen message, the
    // version line included, before the first credit line.
    ui.messages.clear();
    ui.push_layer();
    let Some(id) = ui.fresh_pane("credits.nui") else {
        return;
    };
    ui.open_id(id);
    let records = ui.host.credits();
    let now = ui.real_ms;
    ui.screens.credits = Some((
        id,
        Credits {
            records,
            next: 0,
            reference_ms: now,
            last_used_ms: None,
        },
    ));
}

/// Closes the credits, whichever way (button, key press, end by time): every screen message is removed (the credit
/// lines still showing); the main menu uncovered creates no new version line (rev 3, §10.6).
fn close_credits<H: UiHost>(ui: &mut Ui<H>) {
    if let Some((id, _)) = ui.screens.credits.take() {
        ui.messages.clear();
        ui.pop_layers_through(id);
    }
}

fn close_options<H: UiHost>(ui: &mut Ui<H>) {
    if let Some(id) = ui.find_open("options") {
        ui.pop_layers_through(id);
    }
}

fn close_console<H: UiHost>(ui: &mut Ui<H>, clear: bool) {
    if let Some(id) = ui.find_open("console") {
        if clear {
            let pane = ui.pane_mut_id(id);
            if let Some(e) = pane.find("consoleEdit") {
                pane.elems[e].edit.text.clear();
            }
        }
        ui.close_id(id);
    }
}

// -------------------------------------------------------------------------------------------------------------
// Element events
// -------------------------------------------------------------------------------------------------------------

/// A press on the hover element. The press sound is already requested.
pub(super) fn press<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let (kind, disabled) = {
        let el = ui.elem(p, e);
        (el.kind(), el.disabled)
    };
    // `party` rev 8 §5.2 "Tab press": a press on a visible discipline tab, its check box `discTab<k>` or the
    // icon `discTabIcon<k>` lying over it, makes that tab current (on the advancement screen and outside it).
    if !disabled && stem(ui, p) == "disciplinepane" {
        let n = name(ui, p, e).to_ascii_lowercase();
        if n.starts_with("disctab") && !n.starts_with("disctabscroll") {
            ui.host.advancement_click(&n);
        }
    }
    match kind {
        ElementKind::Button => {
            if disabled {
                return;
            }
            ui.elem_mut(p, e).button = super::ButtonState::Depressed;
            let n = name(ui, p, e);
            if PRESS_BUTTONS.contains(&n.as_str()) {
                activate(ui, p, e);
            }
        }
        ElementKind::CheckBox => {
            if disabled {
                return;
            }
            let pane = ui.pane_mut_id(p);
            let on = pane.elems[e].def.radio_group != 0 || !pane.elems[e].checked;
            check(pane, e, on);
            checkbox_changed(ui, p, e);
        }
        ElementKind::TextListBox => {
            let el = ui.elem(p, e);
            if disabled || el.def.textbox_flags & text::TB_NO_CURSOR != 0 {
                return;
            }
            let Some(line) = el.text.hover_line else {
                return;
            };
            ui.elem_mut(p, e).text.selected = Some(line);
            list_selected(ui, p, e, line);
        }
        ElementKind::ScrollSlider => {
            let pane = ui.pane_ref(p);
            let Some(bar) = pane.elems[e].parent else {
                return;
            };
            let ok = match pane.elems[bar].bar.linked {
                None => true,
                Some(tb) => {
                    let t = &pane.elems[tb];
                    t.text.has_scrolled_out(t.geom(), &t.metrics)
                }
            };
            if ok && !disabled {
                ui.capture = Some((p, e));
            }
        }
        ElementKind::ScrollBar => {
            if disabled {
                return;
            }
            let (cx, cy) = ui.cursor;
            let pane = ui.pane_mut_id(p);
            let Some(tb) = pane.elems[e].bar.linked else {
                return;
            };
            let (_, ly) = pane.local(cx, cy);
            let above = match pane.elems[e].bar.slider {
                Some(s) if pane.elems[e].def.vertical => {
                    let r = pane.elems[s].rect();
                    ly > r.y + r.h
                }
                Some(s) => {
                    let (lx, _) = pane.local(cx, cy);
                    lx < pane.elems[s].rect().x
                }
                None => false,
            };
            let h = pane.elems[tb].def.size.1;
            let s = pane.elems[tb].text.scroll;
            pane.scroll_box(tb, if above { s - h } else { s + h });
        }
        ElementKind::Edit => {
            ui.pane_mut_id(p).focus = Some(e);
        }
        _ => {}
    }
}

/// A release on the pressed element. The release sound is already requested.
pub(super) fn release<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let el = ui.elem(p, e);
    match el.kind() {
        ElementKind::Button => {
            if el.disabled || el.button != super::ButtonState::Depressed {
                return;
            }
            let n = name(ui, p, e);
            if !PRESS_BUTTONS.contains(&n.as_str()) {
                activate(ui, p, e);
            }
        }
        ElementKind::ScrollBar if el.stepped() && !el.disabled => {
            let (cx, cy) = ui.cursor;
            let pane = ui.pane_mut_id(p);
            let (lx, _) = pane.local(cx, cy);
            let rel = lx - pane.elems[e].def.pos.0;
            let off = pane.slider_offset(e);
            let v = pane.elems[e].bar.value;
            let nv = if rel > off { v + 1 } else { v - 1 };
            if pane.set_bar_value(e, nv) {
                bar_changed(ui, p, e);
            }
        }
        _ => {}
    }
}

/// A button's action.
fn activate<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let s = stem(ui, p);
    let n = name(ui, p, e);
    if super::mp::activate(ui, p, &s, &n) || super::st::activate(ui, p, &s, &n) {
        return;
    }
    match (s.as_str(), n.as_str()) {
        ("mainmenu", "mmsingleplayerbutton") => {
            ui.close_id(p);
            ui.open("sp.nui");
        }
        ("mainmenu", "mmmultiplayerbutton") => {
            ui.close_id(p);
            ui.open("mpSelect.nui");
        }
        ("mainmenu", "mmoptionsbutton") => open_options(ui),
        ("mainmenu", "mmcreditsbutton") => open_credits(ui),
        // The reading screen and the vault screen (`natives seq` §6.4; its
        // OK button closes it, VERIFICATION Q75): the game sees the closing.
        ("readtextbox", "readokbutton") => ui.close_id(p),
        ("vaultpane", "vaultokbutton") => ui.close_id(p),
        // `hud` rev 9 §21.3: the city map's close button closes it (its sounds are the button's own).
        (m, MAP_CLOSE_BUTTON) if is_city_map(ui, m) => close_layer_of(ui, m),
        // `hud` rev 8 §21.3: the map button does what key M does (its sounds are the button's own).
        ("statusbarsp" | "statusbarmp" | "statusbarst", MAP_BUTTON) => city_map_request(ui),
        ("mainmenu", "mmquitbutton") => ui.request(Request::Quit),
        ("mpselect", "mpselectmainmenu") => {
            ui.close_id(p);
            open_main_menu(ui);
        }
        ("sp", "spnewbutton") => {
            let autosave = ui.host.save_titles().first().is_some_and(Option::is_some);
            if autosave {
                message_box(
                    ui,
                    MsgFor::NewGame,
                    "UI_WARNING",
                    "UI_SPLOADSAVE_OVERWRITEAUTOSAVE",
                    true,
                    true,
                    None,
                );
            } else {
                ui.close_id(p);
                ui.request(Request::NewGame);
            }
        }
        ("sp", "sploadbutton") => open_load(ui),
        ("sp", "spmainmenubutton") => {
            ui.close_id(p);
            open_main_menu(ui);
        }
        ("escapemenu", b) => {
            ui.close_id(p);
            match b {
                // §2.4 rev 9: the save and load dialogs open at the end of the frame, after its UI update.
                "emsavebutton" => ui.screens.pending_dialog = Some(true),
                "emloadbutton" => ui.screens.pending_dialog = Some(false),
                "emoptionsbutton" => open_options(ui),
                // §10.3 rev 14: Quit is a return to the main menu requested during the frame and carried out after
                // its drawing: this frame is still drawn as a game frame without the escape
                // menu; the main menu opens with the request at the end of the frame.
                "emquitbutton" => ui.request(Request::EndGame),
                _ => {}
            }
        }
        ("options", "opgameplaybutton") => open_page(ui, "optionsGameplay.nui"),
        ("options", "opcontrolsbutton") => open_page(ui, "optionsControls.nui"),
        ("options", "opdisplaybutton") => open_page(ui, "optionsDisplay.nui"),
        ("options", "opsoundbutton") => open_page(ui, "optionsSound.nui"),
        ("options", "opdonebutton") => close_options(ui),
        ("optionsgameplay", "opgpokbutton") => {
            let mut o = ui.host.game_options();
            o.set("NoBlood", is_checked(ui, p, "opgpBloodOn"));
            o.set("ForceSubtitles", is_checked(ui, p, "opgpSubtitling"));
            ui.host.set_game_options(o);
            close_page(ui, "optionsgameplay");
        }
        ("optionsgameplay", "opgpcancelbutton") => close_page(ui, "optionsgameplay"),
        ("optionscontrols", "opconokbutton") => {
            let mut o = ui.host.game_options();
            if ui.pane_ref(p).find(MOVEMENT_BOX).is_some() {
                let on = is_checked(ui, p, MOVEMENT_BOX);
                if on != o.improved_movement.unwrap_or(false) {
                    o.improved_movement = Some(on);
                }
            }
            for (b, k) in CONTROL_BOXES {
                o.set(k, is_checked(ui, p, b));
            }
            ui.host.set_game_options(o);
            close_page(ui, "optionscontrols");
        }
        ("optionscontrols", "opconkeys" | "opconkeysarrow") => open_page(ui, "keyBindings.nui"),
        ("keybindings", "opdaokbutton") => {
            super::keybinds::accept(ui);
            close_page(ui, "keybindings");
        }
        ("keybindings", "opdacancelbutton") => close_page(ui, "keybindings"),
        ("keybindings", b) => super::keybinds::click(ui, p, b),
        ("optionscontrols", "opconcancelbutton") => close_page(ui, "optionscontrols"),
        ("optionsdisplay", "opdisdetailless") | ("optionsdisplayadv", "opdadetailless") => {
            ui.screens.detail = ui.screens.detail.saturating_sub(1);
            show_details(ui);
            reload_adv(ui);
        }
        ("optionsdisplay", "opdisdetailmore") | ("optionsdisplayadv", "opdadetailmore") => {
            ui.screens.detail = (ui.screens.detail + 1).min(CUSTOM);
            show_details(ui);
            reload_adv(ui);
        }
        ("optionsdisplay", "opdisadvancedoptionsbutton") => open_page(ui, "optionsDisplayAdv.nui"),
        ("optionsdisplay", "opdisokbutton") => {
            let (device, mode, detail) = (ui.screens.device, ui.screens.mode, ui.screens.detail);
            let restart = ui.host.apply_display(device, mode, detail) || ui.screens.adv_changed;
            if restart {
                message_box(
                    ui,
                    MsgFor::DisplayRestart,
                    "UI_WARNING",
                    "UI_DETAIL_CUSTOMWARN",
                    true,
                    false,
                    Some((64, 300)),
                );
            } else {
                close_page(ui, "optionsdisplay");
            }
        }
        ("optionsdisplay", "opdiscancelbutton") => display_cancel(ui),
        ("optionsdisplayadv", "opdaquality" | "opdaqualityarrow") => {
            open_page(ui, "imageQuality.nui")
        }
        ("imagequality", "opdaokbutton") => {
            super::quality::accept(ui);
            close_page(ui, "imagequality");
        }
        ("imagequality", "opdacancelbutton") => close_page(ui, "imagequality"),
        ("optionsdisplayadv", "opdaokbutton") => {
            if ui.host.image_quality() != ui.screens.quality_open {
                ui.host.store_image_quality();
            }
            if ui.screens.adv_changed {
                store_adv_controls(ui, p);
            }
            if ui.host.anti_alias() != ui.screens.aa_open {
                ui.host.store_anti_alias();
            }
            if ui.host.dlss_available() && ui.host.dlss() != ui.screens.dlss_open {
                ui.host.store_dlss();
            }
            if ui.host.vsync() != ui.screens.vsync_open {
                ui.host.store_vsync();
            }
            if ui.host.rt_available() && ui.host.ray_tracing() != ui.screens.rt_open {
                ui.host.store_ray_tracing();
            }
            close_page(ui, "optionsdisplayadv");
        }
        ("optionsdisplayadv", "opdacancelbutton") => adv_cancel(ui),
        ("optionssound", "opsoexitbutton") => close_page(ui, "optionssound"),
        ("spsave", "spsavesavebutton") => save_action(ui),
        ("spsave", "spsavecancelbutton") => close_layer_of(ui, "spsave"),
        ("spload", "sploadloadbutton") if super::mp::load_dialog(ui) => {
            super::mp::close_load_dialog(ui, true)
        }
        ("spload", "sploadcancelbutton") if super::mp::load_dialog(ui) => {
            super::mp::close_load_dialog(ui, false)
        }
        ("spload", "sploadloadbutton") => load_action(ui),
        ("spload", "sploadcancelbutton") => close_layer_of(ui, "spload"),
        ("messagebox", "mbokbutton") => msgbox_result(ui, true),
        ("messagebox", "mbcancelbutton") => msgbox_result(ui, false),
        ("inputbox", "ibokbutton") => inputbox_result(ui, true),
        ("inputbox", "ibcancelbutton") => inputbox_result(ui, false),
        ("credits", "closebutton") => close_credits(ui),
        ("characterpane" | "disciplinepane" | "statusbaradv", b)
            if b.starts_with("adv") && ui.find_open("statusbaradv").is_some() =>
        {
            advancement_click(ui, b)
        }
        // The discipline pane's scroll buttons: the party's pane layout (the tabs act on
        // their press, rev 8).
        ("disciplinepane", b) if b.starts_with("disctabscroll") || b.starts_with("discscroll") => {
            ui.host.advancement_click(b);
        }
        _ => {}
    }
}

/// The text colours of the advancement hover texts (`party` §5.6: white when the available experience covers
/// the cost, else red).
const HOVER_WHITE: [u8; 3] = [255, 255, 255];
const HOVER_RED: [u8; 3] = [255, 0, 0];

/// A control of the advancement screen: the party carries it out; after a "+" the
/// hover text shows the new cost; when the screen closed, its panes and an open `descSmall` close in this
/// (the release) frame.
fn advancement_click<H: UiHost>(ui: &mut Ui<H>, element: &str) {
    if ui.host.advancement_click(element) {
        // `party` rev 15 §5.8: the closing OK closes the panes of the screen's own layer; a
        // `descSmall` opened before the screen, in the covered status-bar layer, stays open.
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
        // `menus` rev 21 §2.2: the screen's layer closes with its panes.
        ui.close_empty_layer();
        return;
    }
    advancement_hover(ui, element);
}

/// Shows the hover text of an advancement "+" button in `descSmall`; false when the party gives none.
fn advancement_hover<H: UiHost>(ui: &mut Ui<H>, element: &str) -> bool {
    let Some((lines, red)) = ui.host.advancement_hover(element) else {
        return false;
    };
    if let Some(id) = ui.pane_id("descSmall.nui") {
        let pane = ui.pane_mut_id(id);
        if let Some(e) = pane.find("descText") {
            pane.set_lines(e, &[]);
            for l in &lines {
                pane.add_line(e, l, if red { HOVER_RED } else { HOVER_WHITE });
            }
        }
        fade_in(ui, id);
    }
    true
}

/// The advanced page, when open, reloads its controls for the new detail level.
fn reload_adv<H: UiHost>(ui: &mut Ui<H>) {
    if let Some(id) = ui.find_open("optionsdisplayadv") {
        load_adv_controls(ui, id);
    }
}

fn display_cancel<H: UiHost>(ui: &mut Ui<H>) {
    let g = ui.screens.gamma_open;
    ui.host.set_gamma(g);
    close_page(ui, "optionsdisplay");
}

fn checkbox_changed<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let s = stem(ui, p);
    let n = name(ui, p, e);
    super::mp::checkbox_changed(ui, p, &s, &n);
    super::st::checkbox_changed(ui, p, &s, &n);
    match s.as_str() {
        "optionssound" => {
            if let Some((_, t)) = SPEAKERS.iter().find(|(b, _)| b.eq_ignore_ascii_case(&n)) {
                ui.host.set_speaker_type(*t);
            }
        }
        "optionsdisplayadv" => to_custom(ui),
        // A status-bar pane box toggles its pane as its key does (`STATUS_BAR_BOXES`). While the advancement screen
        // is open, `statusBarADV` (opened after the status bar, `party` §5.1) is the cursor pane over the boxes,
        // so they are not pressed there.
        "statusbarsp" | "statusbarmp" | "statusbarst" => {
            if let Some(b) = STATUS_BAR_BOXES.iter().find(|b| b.element == n) {
                toggle_hud_pane(ui, b.pane);
            }
        }
        _ => {}
    }
}

fn to_custom<H: UiHost>(ui: &mut Ui<H>) {
    ui.screens.detail = CUSTOM;
    ui.screens.adv_changed = true;
    show_details(ui);
}

fn list_selected<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize, line: usize) {
    let s = stem(ui, p);
    let n = name(ui, p, e);
    super::mp::list_selected(ui, p, &s, &n, line);
    super::st::list_selected(ui, p, &s, &n, line);
    match (s.as_str(), n.as_str()) {
        ("optionsdisplay", "opdisdevicelist") => {
            ui.screens.device = line;
            fill_modes(ui, p);
        }
        ("optionsdisplay", "opdisvideomodelist") => ui.screens.mode = Some(line),
        // An answer of a conversation is picked at the press.
        ("conversationpane", "convresponse") => ui.request(Request::PickAnswer(line)),
        ("optionssound", "opso3dproviderlist") if !ui.host.open_provider(line) => {
            let (providers, cur) = ui.host.sound_providers();
            let pane = ui.pane_mut_id(p);
            pane.set_lines(e, &providers);
            pane.select_line(e, cur.filter(|&c| c < providers.len()));
            message_box(
                ui,
                MsgFor::ProviderFailed,
                "UI_GENERAL_ERROR",
                "UI_SOUND_PROVNOTSUPPORTED",
                true,
                false,
                None,
            );
        }
        _ => {}
    }
}

/// A bar's value changed by the mouse.
pub(super) fn bar_changed<H: UiHost>(ui: &mut Ui<H>, p: PaneId, bar: usize) {
    let s = stem(ui, p);
    let n = name(ui, p, bar);
    let v = ui.elem(p, bar).bar.value;
    match (s.as_str(), n.as_str()) {
        ("optionsdisplay", "opdisgammascroll") => {
            let g = (v as f32 / 10.0).clamp(0.5, 2.0);
            ui.host.set_gamma(g);
        }
        ("optionssound", "opsomusicscroll") => ui.host.set_music_volume(v as f32 / 100.0),
        ("optionssound", "opsosoundscroll") => {
            ui.host.set_effects_volume(v as f32 / 100.0);
            ui.sound(UiSound::VolumeTest);
        }
        ("imagequality", _) => super::quality::change(ui, p, &n, v as u32),
        // The engine's anti-aliasing slider takes effect at once (as the gamma does) and is not a detail setting.
        ("optionsdisplayadv", "opdaantialiasscroll") => {
            let step = v.clamp(0, detail::AA_STEPS);
            ui.host.set_anti_alias(step as u32);
        }
        // The engine's DLSS bar: at once, not a detail setting; its steps are its own (two or
        // five, by the output size).
        ("optionsdisplayadv", "opdadlssscroll") => {
            let quanta = ui.elem(p, bar).def.quanta;
            let step = v.clamp(0, quanta.min(detail::DLSS_STEPS));
            if step > 0 && ui.host.image_quality().supersampling > 0 {
                ui.host
                    .set_image_quality(vtm_formats::config::ImageQuality {
                        supersampling: 0,
                        ..ui.host.image_quality()
                    });
            }
            ui.host.set_dlss(step as u32);
        }
        // The engine's vsync bar: at once, not a detail setting; step 1 on, step 0 off.
        ("optionsdisplayadv", "opdavsyncscroll") => {
            let on = v.clamp(0, detail::VSYNC_STEPS) == detail::VSYNC_STEPS;
            if on != ui.host.vsync() {
                ui.host.set_vsync(on);
            }
        }
        // The engine's ray-tracing bar: at once, not a detail setting.
        ("optionsdisplayadv", "opdaraytracescroll") => {
            let step = v.clamp(0, detail::RT_STEPS);
            if ui.host.rt_available() && step as u32 != ui.host.ray_tracing() {
                ui.host.set_ray_tracing(step as u32);
            }
        }
        ("optionsdisplayadv", _) => to_custom(ui),
        _ => {}
    }
}

/// The enter action of an edit field: the console's.
pub(super) fn edit_enter<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let s = stem(ui, p);
    let n = name(ui, p, e);
    if super::mp::edit_enter(ui, p, e, &s, &n) {
        return;
    }
    if s != "console" {
        return;
    }
    // Rev 3: Enter empties the line in every outcome before the command runs; the history keeps the text,
    // so the console always reopens with an empty line.
    let line = std::mem::take(&mut ui.elem_mut(p, e).edit.text);
    let h = &mut ui.screens.console_history;
    h.push(line.clone());
    if h.len() > HISTORY {
        h.remove(0);
    }
    ui.request(Request::ConsoleCommand(line));
    close_console(ui, false);
}

/// A typed character passed to the screen after the field.
pub(super) fn char<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize, c: u32) {
    let s = stem(ui, p);
    if s.starts_with("mp") {
        let n = name(ui, p, e);
        super::mp::char(ui, p, &s, &n);
        return;
    }
    if s != "console" {
        return;
    }
    match c {
        27 | 96 => close_console(ui, true),
        91 | 93 => {
            let history = ui.screens.console_history.clone();
            if !history.is_empty()
                && let Some(l) = ui.host.console_recall(&history, c as u8)
            {
                ui.elem_mut(p, e).edit.text = l;
            }
        }
        9 => {
            let line = ui.elem(p, e).edit.text.clone();
            if !line.is_empty()
                && let Some(mut name) = ui.host.console_complete(&line)
            {
                name.push(b' ');
                ui.elem_mut(p, e).edit.text = name;
            }
        }
        _ => {}
    }
}

// -------------------------------------------------------------------------------------------------------------
// Keys
// -------------------------------------------------------------------------------------------------------------

/// A key press for the cursor pane's key handling.
pub(super) fn key<H: UiHost>(ui: &mut Ui<H>, p: PaneId, k: Key) {
    let s = stem(ui, p);
    if super::mp::key(ui, p, &s, k) {
        return;
    }
    match (s.as_str(), k) {
        ("sp", Key::Escape) => {
            ui.close_id(p);
            open_main_menu(ui);
        }
        ("escapemenu", Key::Escape) => ui.close_id(p),
        ("options", Key::Escape) => close_options(ui),
        ("optionsgameplay" | "optionscontrols" | "optionssound", Key::Escape) => close_page(ui, &s),
        ("imagequality" | "keybindings", Key::Escape) => close_page(ui, &s),
        ("optionsdisplayadv", Key::Escape) => adv_cancel(ui),
        ("optionsdisplay", Key::Escape) => display_cancel(ui),
        ("spsave", Key::Enter) => save_action(ui),
        ("spsave", Key::Escape) => close_layer_of(ui, "spsave"),
        ("spload", Key::Enter) if super::mp::load_dialog(ui) => {
            super::mp::close_load_dialog(ui, true)
        }
        ("spload", Key::Escape) if super::mp::load_dialog(ui) => {
            super::mp::close_load_dialog(ui, false)
        }
        ("spload", Key::Enter) => load_action(ui),
        ("spload", Key::Escape) => close_layer_of(ui, "spload"),
        ("messagebox" | "inputbox", Key::Enter | Key::Escape) => {
            let ok = k == Key::Enter;
            let button = if ok {
                if s == "messagebox" {
                    "mbOkButton"
                } else {
                    "ibOkButton"
                }
            } else if s == "messagebox" {
                "mbCancelButton"
            } else {
                "ibCancelButton"
            };
            let pane = ui.pane_ref(p);
            let shown = pane.find(button).is_some_and(|b| !pane.is_hidden(b));
            if shown {
                if s == "messagebox" {
                    msgbox_result(ui, ok);
                } else {
                    inputbox_result(ui, ok);
                }
            }
        }
        ("credits", _) => close_credits(ui),
        // `hud` rev 9 §21.3: the map key and ESCAPE close the open city map, without a sound of their own.
        (m, k) if (k == Key::Escape || ui.action(k) == Some(Action::Map)) && is_city_map(ui, m) => {
            close_layer_of(ui, m)
        }
        // The reading screen closes by the cancel key too.
        ("readtextbox", Key::Escape) => ui.close_id(p),
        // The main menu and other panes have no key handling; dialog panes swallow the keys.
        _ => {}
    }
}

/// One of the status bar's pane check boxes.
struct StatusBarBox {
    /// The gameplay key that toggles the pane.
    key: Action,
    /// The check box of `statusBarSP.nui` (lower case) that toggles the pane: `items` §11 (inventory),
    /// `party` §6.1 (character), `hud` §15.2 (discipline), `quests chronicle` §1 (quest).
    element: &'static str,
    pane: &'static str,
}

/// The status bar's pane check boxes. Each shows whether its pane is open, whatever opened or closed it (`hud`
/// rev 8 §21.2: keys, a press on the box, scripts, the screens that open panes, the visibility groups, every closing
/// of all panes).
const STATUS_BAR_BOXES: [StatusBarBox; 4] = [
    StatusBarBox {
        key: Action::Inventory,
        element: "sbinventorybutton",
        pane: "inventoryPane.nui",
    },
    StatusBarBox {
        key: Action::Character,
        element: "sbcharacterbutton",
        pane: "characterPane.nui",
    },
    StatusBarBox {
        key: Action::Disciplines,
        element: "sbdisciplinebutton",
        pane: "disciplinePane.nui",
    },
    StatusBarBox {
        key: Action::Quests,
        element: "sbquestbutton",
        pane: "questPane.nui",
    },
];

/// The status bar's map button.
const MAP_BUTTON: &str = "sbmapbutton";

/// The screens during which the four pane boxes and the map button are hidden, the inventory pane's gold button is
/// disabled and only ESCAPE acts among the gameplay keys (`hud` rev 8 §21.4: the trade screen, `items`
/// §10, and the vault screen).
const TRADE_SCREENS: [&str; 2] = ["buysellpane", "vaultpane"];

/// Whether the trade or the vault screen is open.
pub(super) fn trade_screen_open<H: UiHost>(ui: &Ui<H>) -> Option<PaneId> {
    TRADE_SCREENS.iter().find_map(|s| ui.find_open(s))
}

/// Key M and the status bar's map button. With the city map
/// open: nothing. Otherwise the reset set of §10.4.1 closes, then the location's city map opens on a new layer (the
/// game paused, [`Ui::pauses_game`]); a location without a city map (none named, or a layout that does not load)
/// writes `UI_MAP_NOMAPAVAILABLE` to the message log instead.
fn city_map_request<H: UiHost>(ui: &mut Ui<H>) {
    let map = ui.host.city_map();
    if map.as_deref().is_some_and(|m| ui.is_open(m)) {
        return;
    }
    close_reset_set(ui);
    match map.filter(|m| ui.pane_id(m).is_some()) {
        Some(m) => {
            ui.push_layer();
            ui.open(&m);
            if let Some(id) = ui.find_open(&super::pane::stem_of(&m)) {
                map_markers(ui, id);
            }
        }
        None => ui.request(Request::MessageLog("UI_MAP_NOMAPAVAILABLE".into())),
    }
}

/// The open city map's close button and text box.
const MAP_CLOSE_BUTTON: &str = "mapclosebutton";
const MAP_TEXT: &str = "mapLocations";

/// Location flag bit 8: the location has been entered (or the chronicle file gives it); its marker shows on the city
/// map.
const LOCATION_ENTERED: u32 = 0x8;
/// Location flag bit 10 hex: the haven marker images.
const LOCATION_HAVEN: u32 = 0x10;
/// Location flag bit 400000 hex: the abyss marker images.
const LOCATION_ABYSS: u32 = 0x40_0000;

/// The two images of a shown location marker (normal, under the cursor) by the precedence of `hud` rev 10 §21.3:
/// the current location's marker, a haven, an abyss location, any other.
fn marker_images(current: bool, flags: u32) -> (&'static str, &'static str) {
    if current {
        (
            "locationIndicatorURhere.tga",
            "locationIndicatorURhereOver.tga",
        )
    } else if flags & LOCATION_HAVEN != 0 {
        (
            "locationIndicatorHaven.tga",
            "locationIndicatorHavenOver.tga",
        )
    } else if flags & LOCATION_ABYSS != 0 {
        (
            "locationIndicatorAbyss.tga",
            "locationIndicatorAbyssOver.tga",
        )
    } else {
        ("locationIndicator.tga", "locationIndicatorOver.tga")
    }
}

/// The location markers of the city map that just opened: every `imagearray`
/// element of the layout is first hidden; it is shown as a marker when a location of the chronicle whose MAP_MARKER
/// equals the element's name (ASCII case ignored) has flag bit 8, the first such location in location order deciding
/// its two images.
fn map_markers<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    let (locations, current) = ui.host.map_locations();
    let current_marker = current.and_then(|c| locations.get(c)).map(|l| l.0.clone());
    let pane = ui.pane_mut_id(id);
    for el in pane.elems.iter_mut() {
        if el.def.kind != ElementKind::ImageArray {
            continue;
        }
        el.hidden = true;
        el.image = 0;
        el.preload = false;
        let Some((marker, flags)) = locations
            .iter()
            .find(|(m, f)| f & LOCATION_ENTERED != 0 && m.eq_ignore_ascii_case(&el.def.name))
        else {
            continue;
        };
        let here = current_marker
            .as_ref()
            .is_some_and(|c| c.eq_ignore_ascii_case(marker));
        let (normal, over) = marker_images(here, *flags);
        el.def.images[0] = Some(normal.as_bytes().to_vec());
        el.def.images[1] = Some(over.as_bytes().to_vec());
        // V74: both are loaded when the marker is shown, the
        // second before it is first under the cursor (O `c1/c1_haven_newyork` `loaded` t 276).
        el.preload = true;
        el.hidden = false;
    }
}

/// The open city map's text box when the hover element changes: `MapCloseButton` under
/// the cursor writes `UI_MAP_RETURNTOGAME`; a shown location marker under it shows its second image and writes the
/// string-table text of its element name (an unknown key: the name itself); every other marker shows its first image;
/// with nothing under the cursor the text box is cleared. Returns whether the city map is open (it is then the only
/// pane the hint rule serves).
fn map_hint<H: UiHost>(ui: &mut Ui<H>) -> bool {
    let Some(map) = ui.host.city_map() else {
        return false;
    };
    let Some(id) = ui.find_open(&super::pane::stem_of(&map)) else {
        return false;
    };
    let hovered = ui.hover.filter(|&(p, _)| p == id).map(|(_, e)| e);
    let over_close = hovered.is_some_and(|e| name(ui, id, e) == MAP_CLOSE_BUTTON);
    let mut marker = None;
    {
        let pane = ui.pane_mut_id(id);
        for (e, el) in pane.elems.iter_mut().enumerate() {
            if el.def.kind != ElementKind::ImageArray || el.hidden {
                continue;
            }
            let over = hovered == Some(e);
            el.image = usize::from(over);
            if over {
                marker = Some(String::from_utf8_lossy(&el.def.name).into_owned());
            }
        }
    }
    let lines = if over_close {
        vec![ui.host.text("UI_MAP_RETURNTOGAME")]
    } else if let Some(m) = marker {
        vec![ui.host.text(&m)]
    } else {
        Vec::new()
    };
    set_text(ui, id, MAP_TEXT, &lines);
    true
}

/// Whether `stem` is the location's open city map.
fn is_city_map<H: UiHost>(ui: &Ui<H>, stem: &str) -> bool {
    ui.host
        .city_map()
        .is_some_and(|m| super::pane::stem_of(&m) == stem)
}

/// Opens or closes one of the HUD panes of [`STATUS_BAR_BOXES`] (key or status-bar check box; the caller requests
/// the key's sound, the box's press and release sounds are the widget's, `menus` §8.1). Rev 5 §7.2: with the
/// status bar closed (after a conversation) the pane opens together with the status-bar pane (O for Q and I:
/// `m5/ui_specmaint3_probe` t = 126, 146; D for C and D).
fn toggle_hud_pane<H: UiHost>(ui: &mut Ui<H>, file: &str) {
    if ui.is_open(file) {
        ui.close(file);
    } else {
        ui.open(file);
        let bar = ui.status_bar_file();
        if !ui.is_open(bar) {
            ui.open(bar);
        }
    }
    sync_status_bar_boxes(ui);
}

/// The boxes of [`STATUS_BAR_BOXES`] are set from their panes (keys, clicks, scripts, a conversation, the visibility
/// groups of `menus` §2.2; `hud` §21.2); while the trade or vault screen is open the four boxes and the map
/// button are hidden and the inventory pane's gold button is disabled, and shown and enabled again after.
pub(super) fn sync_status_bar_boxes<H: UiHost>(ui: &mut Ui<H>) {
    let trade = trade_screen_open(ui).is_some();
    if let Some(inv) = ui.find_open("inventorypane") {
        let pane = ui.pane_mut_id(inv);
        if let Some(e) = pane.find("invGoldButton") {
            pane.elems[e].disabled = trade;
        }
    }
    // The stem made on the stack and the boxes' states in an array (performance phase 2d: done every frame).
    let Some(bar) = ui.find_open(ui.status_bar_stem()) else {
        return;
    };
    let open: [bool; STATUS_BAR_BOXES.len()] =
        std::array::from_fn(|i| ui.is_open(STATUS_BAR_BOXES[i].pane));
    let pane = ui.pane_mut_id(bar);
    for (b, on) in STATUS_BAR_BOXES.iter().zip(open) {
        if let Some(e) = pane.find(b.element) {
            pane.elems[e].checked = on;
            pane.elems[e].hidden = trade;
        }
    }
    if let Some(e) = pane.find(MAP_BUTTON) {
        pane.elems[e].hidden = trade;
    }
}

/// ESCAPE in play: ends a running conversation, else opens the escape menu.
fn escape_key<H: UiHost>(ui: &mut Ui<H>) {
    ui.sound(UiSound::ButtonDepress);
    if ui.host.conversation_running() {
        ui.request(Request::AbortConversation);
        if ui.host.conversation_abortable() {
            ui.discard_keys = true;
        }
    } else if ui.net_game() {
        super::mp::open_escape_menu(ui);
    } else {
        ui.open("escapeMenu.nui");
    }
}

/// The gameplay keys in a running game.
pub(super) fn gameplay_key<H: UiHost>(ui: &mut Ui<H>, k: Key) {
    // Rev 4 §7.2: while the advancement screen is open, ESCAPE resets the advanced player and leaves the screen open,
    // ENTER acts as its OK button, and no escape menu opens. Neither
    // key requests BUTTONDEPRESS there (O: `m6/party_advance2`, no `ui_buttonpress` start at the ESCAPE of t = 213
    // and t = 294 or the ENTER of t = 232). Rev 5: every other key does nothing there, the gameplay keys included (no
    // pane opens or closes, no sound; O: `m5/ui_specmaint3_probe` t = 50 … 86).
    if ui.find_open("statusbaradv").is_some() {
        let request = match k {
            Key::Escape => Some(Request::AdvancementReset),
            Key::Enter => Some(Request::AdvancementOk),
            _ => None,
        };
        if let Some(r) = request {
            ui.request(r);
        }
        return;
    }
    // `hud` rev 8 §21.4, `menus` rev 13 §7.2: while the trade or vault screen is open ESCAPE closes it and
    // no other gameplay key acts.
    if let Some(screen) = trade_screen_open(ui) {
        if k == Key::Escape {
            ui.close_id(screen);
            sync_status_bar_boxes(ui);
        }
        return;
    }
    if k == Key::Escape {
        escape_key(ui);
        return;
    }
    let Some(a) = ui.action(k) else { return };
    // `storyteller` §14: the storyteller's keys (the switch on the host; the others in storyteller mode).
    if super::st::key(ui, a) {
        return;
    }
    if let Some(k) = super::party_key(a) {
        ui.request(Request::PartyKey(k));
        return;
    }
    if let Some(b) = STATUS_BAR_BOXES.iter().find(|b| b.key == a) {
        ui.sound(UiSound::ButtonDepress);
        toggle_hud_pane(ui, b.pane);
        return;
    }
    match a {
        Action::Regroup if ui.is_open(ui.status_bar_file()) => {
            let shift = ui.run_held;
            ui.request(Request::PartyKey(PartyKey::Regroup { shift }))
        }
        Action::Map => {
            ui.sound(UiSound::ButtonDepress);
            city_map_request(ui);
        }
        // The stop key skips a running conversation; its play-mode meaning is the gameplay spec's.
        Action::Stop if ui.host.conversation_running() => {
            if !ui.host.camera_path_playing() {
                ui.sound(UiSound::ButtonDepress);
            }
            // In the follow camera mode it keeps its play-mode meaning too: a second BUTTONDEPRESS in the same
            // tick.
            if ui.host.camera_follow_mode() {
                ui.sound(UiSound::ButtonDepress);
            }
            ui.request(Request::SkipConversation);
        }
        // The console is always enabled, except
        // in a network game's client (`messages rpg` §10 O `rpg1`: the console did not open on the client in
        // the level).
        Action::Console if !super::mp::net_client(ui) && ui.open("console.nui") => {
            let id = ui.find_open("console").expect("console just opened");
            let pane = ui.pane_mut_id(id);
            if let Some(e) = pane.find("consoleEdit") {
                pane.elems[e].edit.has_enter = true;
                pane.focus = Some(e);
            }
        }
        _ => {}
    }
}

// -------------------------------------------------------------------------------------------------------------
// Per-frame work
// -------------------------------------------------------------------------------------------------------------

/// Timers of the screens: the credit lines and the credits' end by time.
pub(super) fn tick<H: UiHost>(ui: &mut Ui<H>) {
    super::mp::tick(ui);
    super::st::tick(ui);
    let now = ui.real_ms;
    let Some((_, c)) = ui.screens.credits.as_mut() else {
        return;
    };
    if let Some((i, e)) = c.due(now) {
        let (label, text) = c.records[i].clone();
        c.use_record(now);
        if text != messages::SPACER {
            let font = if label.windows(5).any(|w| w == b"TITLE") {
                &b"morpheus20"[..]
            } else {
                &b"morpheus15"[..]
            };
            let width = ui.assets.font(font).map_or(0, |f| f.text_width(&text));
            ui.messages.push(Credits::message(&label, &text, e, width));
        }
    } else if c.finished(now) {
        close_credits(ui);
    }
}

/// The hint rule of §5.1: the hover element changed while there is a cursor pane, in a running game.
pub(super) fn hint<H: UiHost>(ui: &mut Ui<H>) {
    if map_hint(ui) {
        return;
    }
    // `st panes` §5.2: the object pane's list shows the pointed entry's text in the large pane.
    if let Some((p, e)) = ui.hover
        && super::st::is_object_list(ui, p, e)
    {
        super::st::object_list_rollover(ui, p, e);
        return;
    }
    // A journal row of the quest pane shows its quest's description popup.
    if let Some((p, e)) = ui.hover
        && stem(ui, p) == "questpane"
    {
        let el = name(ui, p, e);
        let row = |prefix: &str| {
            el.strip_prefix(prefix)
                .and_then(|n| n.parse::<usize>().ok())
        };
        let target = row("questtext")
            .map(|r| (r, false))
            .or_else(|| row("questicon").map(|r| (r, true)));
        if let Some((r, icon)) = target {
            match ui.host.quest_popup(r, icon) {
                Some((title, body)) => {
                    // `quests chronicle` §3.3: the short text in the small pane, blue when complete and
                    // white otherwise; the long text, white, in the large pane.
                    if descs_can_show(ui) {
                        if let Some(id) = ui.pane_id(ui.desc_large_file()) {
                            super::rollover::write_box(
                                ui.pane_mut_id(id),
                                &[(body, [255, 255, 255])],
                            );
                        }
                        if let Some(id) = ui.pane_id("descSmall.nui") {
                            super::rollover::write_box(ui.pane_mut_id(id), &[title]);
                        }
                    }
                    // `menus` rev 17 §9.1 point 2: every show of both panes opens `descSmall` first, the
                    // quest pane's rows and icons included (O `m5/quest_chronicle` t 397 / 398).
                    if let Some(id) = ui.pane_id("descSmall.nui") {
                        fade_in(ui, id);
                    }
                    if let Some(id) = ui.pane_id(ui.desc_large_file()) {
                        fade_in(ui, id);
                    }
                }
                None => fade_out_descs(ui),
            }
            return;
        }
    }
    // `hud` rev 17 §13.4 point 7: a portrait hotspot's rollover is a show of the small pane alone with the
    // member's two lines; in state shown it only rewrites the text. Never a hide, never the large pane.
    if let Some((p, e)) = ui.hover
        && matches!(stem(ui, p).as_str(), "statusbarsp" | "statusbarmp")
        && let Some(k) = name(ui, p, e)
            .strip_prefix("statushotspot")
            .and_then(|k| k.parse::<usize>().ok())
        && let Some(lines) = ui.host.portrait_rollover(k)
    {
        if descs_can_show(ui)
            && let Some(id) = ui.pane_id("descSmall.nui")
        {
            // §13.4 point 1: a show clears the text boxes.
            if let Some(large) = ui.pane_id(ui.desc_large_file()) {
                super::rollover::write_box(ui.pane_mut_id(large), &[]);
            }
            set_text(ui, id, "descText", &lines);
            fade_in(ui, id);
        }
        return;
    }
    // An advancement "+" button shows its cost.
    if let Some((p, e)) = ui.hover
        && matches!(stem(ui, p).as_str(), "characterpane" | "disciplinepane")
        && ui.find_open("statusbaradv").is_some()
    {
        let el = name(ui, p, e);
        if el.starts_with("adv") && advancement_hover(ui, &el) {
            return;
        }
    }
    // An item under the cursor in the inventory and trade panes shows its rollover.
    if let Some((p, e)) = ui.hover {
        let (s, el) = (stem(ui, p), name(ui, p, e));
        let local = element_local(ui, p, e);
        let line = ui.elem(p, e).text.hover_line;
        // `hud` rev 6 §13.5 "Panes shown": a belt icon of the status bar shows the small pane at once and the
        // large pane by the 1.5 s mode of §13.2; inventory icons, trade lines and the display box show both at once.
        let belt = matches!(s.as_str(), "statusbarsp" | "statusbarmp") && el == "sbquickuse";
        match ui.host.item_rollover(&s, &el, local, line) {
            Some(Some(lines)) if belt => {
                if descs_can_show(ui) {
                    if let Some(id) = ui.pane_id("descSmall.nui") {
                        super::rollover::write_box(
                            ui.pane_mut_id(id),
                            &lines[..lines.len().min(1)],
                        );
                    }
                    if let Some(id) = ui.pane_id(ui.desc_large_file()) {
                        super::rollover::write_box(
                            ui.pane_mut_id(id),
                            lines.get(1..).unwrap_or(&[]),
                        );
                    }
                }
                if let Some(id) = ui.pane_id("descSmall.nui") {
                    fade_in(ui, id);
                }
                let at = ui.real_ms + super::rollover::LARGE_DELAY_MS;
                ui.rollover.delay_large(at);
                return;
            }
            Some(Some(lines)) => {
                show_item_lines(ui, &lines);
                return;
            }
            Some(None) => return,
            None => {}
        }
    }
    if let Some((p, e)) = ui.hover
        && let Some(text) = tab_rollover(ui, p, e)
    {
        if descs_can_show(ui)
            && let Some(id) = ui.pane_id("descSmall.nui")
        {
            if let Some(large) = ui.pane_id(ui.desc_large_file()) {
                super::rollover::write_box(ui.pane_mut_id(large), &[]);
            }
            set_text(ui, id, "descText", &[text]);
            fade_in(ui, id);
        }
        return;
    }
    // Rev 6: a greyed button with a hint does nothing (no show, no hide; the panes
    // keep their lines).
    if let Some((p, e)) = ui.hover {
        let el = ui.elem(p, e);
        if el.kind() == ElementKind::Button && el.disabled && el.def.hint.is_some() {
            return;
        }
    }
    let hint = ui.hover.and_then(|(p, e)| {
        let el = ui.elem(p, e);
        let greyed = el.kind() == ElementKind::Button && el.disabled;
        el.def.hint.clone().filter(|_| !greyed)
    });
    match hint {
        Some(key) => {
            let key = String::from_utf8_lossy(&key).into_owned();
            let t = ui.host.text(&key);
            if descs_can_show(ui)
                && let Some(id) = ui.pane_id("descSmall.nui")
            {
                // §13.4 point 1: a show clears the text boxes (the large pane's lines of an item shown before go;
                // O `shop_ui` `scn_scroll`: the Buy button's hint after a trade-list line, no large-pane lines).
                if let Some(large) = ui.pane_id(ui.desc_large_file()) {
                    super::rollover::write_box(ui.pane_mut_id(large), &[]);
                }
                set_text(ui, id, "descText", &[t]);
                fade_in(ui, id);
            }
        }
        None => fade_out_descs(ui),
    }
}

/// The discipline pane's tab rollover (`party` rev 6 §5.2 "Group name": hovering a tab shows the same text
/// as `discGroupName` in the small description pane). The tabs `discTab<k>` are covered by their icons
/// `discTabIcon<k>`, so the hover element there is the icon; hand-over H5 (batch
/// m9-state34; `hud` §13.4 point 3, O `m6/party_advance2` t 58: the move onto `disctab1` is a hover change in
/// state hidden and the pane opens). `None` when the hover element is not a shown tab or its icon.
fn tab_rollover<H: UiHost>(ui: &Ui<H>, p: PaneId, e: usize) -> Option<Vec<u8>> {
    let pane = ui.pane_ref(p);
    if pane.stem != "disciplinepane" {
        return None;
    }
    let name = &ui.elem(p, e).name;
    let k = name
        .strip_prefix("disctabicon")
        .or_else(|| name.strip_prefix("disctab"))
        .filter(|k| k.parse::<usize>().is_ok())?;
    let tab = pane.find(&format!("disctab{k}"))?;
    if pane.elems[tab].hidden {
        return None;
    }
    let group = pane.find("discgroupname")?;
    Some(
        pane.elems[group]
            .text
            .lines
            .first()
            .map(|l| l.text.clone())
            .unwrap_or_default(),
    )
}

/// The large description pane alone with one line of text, in the pane's
/// normal colour.
pub(super) fn show_large_text<H: UiHost>(ui: &mut Ui<H>, text: &[u8]) {
    let Some(id) = ui.pane_id(ui.desc_large_file()) else {
        return;
    };
    // Only the large pane shows the text: descriptions shown before (a hint in the small pane) are hidden first, so
    // that the show fades the large pane in from the hidden state.
    if !descs_can_show(ui) {
        return;
    }
    if ui.find_open("descsmall").is_some() || !ui.pane_ref(id).open {
        fade_out_descs(ui);
    }
    super::rollover::write_box(ui.pane_mut_id(id), &[(text.to_vec(), [255, 255, 255])]);
    fade_in(ui, id);
}

/// Both description panes with an item's rollover lines (`hud` §13.5 rev 4: line 1 in the small pane's box, the
/// others in the large pane's box, written only when the show applies, §13.4 point 1).
fn show_item_lines<H: UiHost>(ui: &mut Ui<H>, lines: &[super::rollover::Line]) {
    if descs_can_show(ui) {
        if let Some(id) = ui.pane_id("descSmall.nui") {
            super::rollover::write_box(ui.pane_mut_id(id), &lines[..lines.len().min(1)]);
        }
        if let Some(id) = ui.pane_id(ui.desc_large_file()) {
            super::rollover::write_box(ui.pane_mut_id(id), lines.get(1..).unwrap_or(&[]));
        }
    }
    // Opened in the same frame, `descSmall` is opened first.
    if let Some(id) = ui.pane_id("descSmall.nui") {
        fade_in(ui, id);
    }
    if let Some(id) = ui.pane_id(ui.desc_large_file()) {
        fade_in(ui, id);
    }
}

/// The trade list's own rollover: the line under the cursor changed while the list is
/// the hover element; a line with an offer shows the offer's rollover in both panes, any other change (no line under
/// the cursor: the list's empty part, a line's edge rows) hides.
pub(super) fn trade_list_rollover<H: UiHost>(ui: &mut Ui<H>, p: PaneId, e: usize) {
    let (s, el) = (stem(ui, p), name(ui, p, e));
    let local = element_local(ui, p, e);
    let line = ui.elem(p, e).text.hover_line;
    match ui.host.item_rollover(&s, &el, local, line) {
        Some(Some(lines)) => show_item_lines(ui, &lines),
        _ => fade_out_descs(ui),
    }
}

/// The rollover of the hover element run again: as the hint
/// rule of a hover change on the same element.
pub(super) fn rerun_rollover<H: UiHost>(ui: &mut Ui<H>) {
    hint(ui);
}

/// The cursor point relative to an element's top-left corner (virtual screen, y down).
pub(super) fn element_local<H: UiHost>(ui: &Ui<H>, p: PaneId, e: usize) -> (f32, f32) {
    let pane = ui.pane_ref(p);
    let r = pane.elems[e].rect();
    let top_left = (
        (pane.pos.0 + r.x) as f32,
        (479 - pane.pos.1 - r.y - r.h) as f32,
    );
    (ui.cursor.0 - top_left.0, ui.cursor.1 - top_left.1)
}

/// Whether an element is the trade screen's list `bsStoreList`.
pub(super) fn is_trade_list<H: UiHost>(ui: &Ui<H>, p: PaneId, e: usize) -> bool {
    stem(ui, p) == "buysellpane" && name(ui, p, e) == "bsstorelist"
}

/// Whether a show request of the description panes does anything (`hud` §13.4 point 1 rev 4, `menus` §5.1 rev
/// 9): only while the status bar pane is open on the top layer or the advancement screen is open. While a screen
/// layer (the save or load dialog, the options screens) covers the status bar every show is dropped: no text is
/// cleared or written and the shared state does not change.
pub(super) fn descs_can_show<H: UiHost>(ui: &Ui<H>) -> bool {
    let bar_on_top = ui.layers.last().is_some_and(|top| {
        top.iter().any(|&id| {
            ui.panes[id].as_ref().is_some_and(|p| {
                // `st panes` §2: the storyteller's bar shows the descriptions as the other bars do.
                matches!(
                    p.stem.as_str(),
                    "statusbarsp" | "statusbarmp" | super::st::BAR_STEM
                )
            })
        })
    });
    bar_on_top || ui.find_open("statusbaradv").is_some()
}

pub(super) fn fade_in<H: UiHost>(ui: &mut Ui<H>, id: PaneId) {
    // `hud` §13.4 rev 3: a show request of the description panes fades them in only from the hidden state; in the
    // shown state it only lets the caller rewrite the texts. A small pane open on a layer below the top one is first
    // closed with the large one (state hidden).
    let desc = matches!(
        ui.pane_ref(id).stem.as_str(),
        "descsmall" | "desclargesp" | "desclargemp"
    );
    // Rev 4 §13.4 point 1: a show while the status bar lies on a covered layer does nothing at all.
    if desc && !descs_can_show(ui) {
        return;
    }
    if desc && !ui.descs_shown_now {
        if let Some(small) = ui.find_open("descsmall")
            && ui.layers.last().is_some_and(|top| !top.contains(&small))
        {
            for s in ["descsmall", "desclargesp", "desclargemp"] {
                if let Some(x) = ui.find_open(s) {
                    ui.close_id(x);
                }
            }
            ui.descs_shown = false;
        }
        if ui.descs_shown {
            return;
        }
        // `hud` rev 21 §13.2: a show in state hidden (or with a covered small pane) ends a running 1.5 s
        // mode; the caller starts it anew when the show is of the item kind (a belt icon, a world item).
        ui.rollover.cancel_large();
        ui.descs_shown = true;
        ui.descs_shown_now = true;
    }
    if !ui.pane_ref(id).open {
        // `menus` rev 15 §9.1 point 1: a fade-in opens a closed pane at once at opacity 0.
        ui.open_id(id);
        let p = ui.pane_mut_id(id);
        p.opacity = 0.0;
        p.fade = Fade::None;
    }
    ui.request_desc_fade(id, Fade::In);
}

/// Fades both description panes out (a pane already fading out or closed is not affected).
pub(super) fn fade_out_descs<H: UiHost>(ui: &mut Ui<H>) {
    // `hud` §13.4: a hide sets the state hidden. Rev 4 point 1: it starts a fade-out only for a pane open on the
    // top layer or in the on-top group (a running fade-in turns around); a pane on a covered layer keeps its opacity
    // and any fade it had, which stands still until its layer is the top one again.
    ui.descs_shown = false;
    ui.rollover.cancel_large();
    for s in ["descsmall", "desclargesp", "desclargemp"] {
        if let Some(id) = ui.find_open(s) {
            let shown =
                ui.layers.last().is_some_and(|top| top.contains(&id)) || ui.ontop.contains(&id);
            if shown {
                ui.request_desc_fade(id, Fade::Out);
            }
        }
    }
}

impl<H: UiHost> Ui<H> {
    /// Closes the top layer without applying music (used while the main menu replaces everything).
    pub(super) fn pop_layer_silent(&mut self) {
        if let Some(top) = self.layers.pop() {
            for &id in top.iter().rev() {
                self.close_id(id);
            }
        }
    }
}
