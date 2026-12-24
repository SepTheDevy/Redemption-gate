//! The key bindings page, a child of the Controls page: one group of actions at a time, two inputs for each. A click on
//! an input waits for the new one. The page edits a draft that OK applies.

use vtm_formats::config::bindings::{self, Action, Bindings, Group, SLOTS};
use vtm_formats::nui;
use vtm_platform::cp1252;
use vtm_platform::input::dik::Dik;
use vtm_platform::input::{MouseButton, Trigger};

use super::host::UiHost;
use super::quality::{add_page_button, clear_panel, element, hit_area, keep_added, label};
use super::screens::{set_hidden, set_text};
use super::{Key, PaneId, Ui};

/// The rows of a page: the size of the largest group.
const ROWS: usize = 11;

const HINT: &str = "Click a key to change it. OK saves your changes.";
const LISTENING: [u8; 3] = [255, 207, 97];

#[derive(Default)]
pub(super) struct Draft {
    bindings: Bindings,
    /// Index into [`Group::ALL`].
    page: usize,
    /// The action and slot that wait for an input.
    listening: Option<(Action, usize)>,
}

impl Draft {
    pub(super) fn listening(&self) -> bool {
        self.listening.is_some()
    }
}

/// The button on the Controls page. `adv` is the advanced display page.
pub(super) fn add_button(layout: &mut nui::Layout, adv: &nui::Layout) {
    add_page_button(
        layout,
        adv,
        "opconOKButton",
        ["opconkeys", "opconkeysarrow", "opconkeystitle"],
    );
}

pub(super) fn label_button<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    set_text(ui, p, "opconkeystitle", &[b"Key bindings".to_vec()]);
}

fn cell(row: usize, slot: usize) -> String {
    format!("key{row}slot{slot}")
}

/// The page, made from the advanced display page as the image quality page is.
pub(super) fn layout(mut l: nui::Layout) -> Option<nui::Layout> {
    let t = element(&l, "opdaDetailString")?;
    let button = element(&l, "opdaOKButton")?;
    let original = l.elements.len();
    clear_panel(&mut l);
    // The shipped title is painted into its frame: blank it and write this page's.
    l.engine_patches.push(nui::BackgroundPatch {
        src: (72, 370, 250, 16),
        dst: (196, 452),
        key: None,
    });
    l.elements.push(label(&t, "pagetitle", 196, 450, 250));
    for (name, x) in [("keysless", 52), ("keysmore", 468)] {
        l.elements
            .push(hit_area(&button, name, (x, 398), (120, 24)));
        l.elements
            .push(label(&t, &format!("{name}title"), x, 400, 120));
    }
    l.elements.push(label(&t, "title", 172, 400, 296));
    l.elements.push(label(&t, "hint", 48, 85, 544));
    l.elements
        .push(hit_area(&button, "keysreset", (442, 23), (145, 30)));
    l.elements.push(label(&t, "resettitle", 442, 26, 145));
    for row in 0..ROWS {
        let y = 370 - row as i32 * 25;
        l.elements
            .push(label(&t, &format!("key{row}name"), 52, y, 250));
        for slot in 0..SLOTS {
            let (x, name) = (308 + slot as i32 * 142, cell(row, slot));
            l.elements.push(hit_area(&button, &name, (x, y), (138, 22)));
            l.elements
                .push(label(&t, &format!("{name}value"), x, y, 138));
        }
    }
    keep_added(&mut l, original);
    Some(l)
}

pub(super) fn load<H: UiHost>(ui: &mut Ui<H>, p: PaneId) {
    ui.screens.keys = Draft {
        bindings: ui.host.game_options().bindings,
        ..Draft::default()
    };
    for (name, text) in [
        ("pagetitle", "Key bindings"),
        ("keyslesstitle", "Previous"),
        ("keysmoretitle", "Next"),
        ("resettitle", "Restore defaults"),
    ] {
        set_text(ui, p, name, &[text.into()]);
    }
    refresh(ui, p, HINT);
}

/// What a key or button is called on the page: the letters and signs as the player's keyboard prints them.
fn trigger_label(host: &impl UiHost, t: Trigger) -> String {
    let k = match t {
        Trigger::Mouse(MouseButton::Left) => return "Left button".into(),
        Trigger::Mouse(MouseButton::Right) => return "Right button".into(),
        Trigger::Mouse(MouseButton::Middle) => return "Middle button".into(),
        Trigger::Mouse(MouseButton::X1) => return "Mouse 4".into(),
        Trigger::Mouse(MouseButton::X2) => return "Mouse 5".into(),
        Trigger::Key(k) => k,
    };
    let fixed = match k {
        Dik::LSHIFT => "Left Shift",
        Dik::RSHIFT => "Right Shift",
        Dik::LCONTROL => "Left Ctrl",
        Dik::RCONTROL => "Right Ctrl",
        Dik::LMENU => "Left Alt",
        Dik::RMENU => "Right Alt",
        Dik::ADD => "Numpad +",
        Dik::SUBTRACT => "Numpad -",
        Dik::MULTIPLY => "Numpad *",
        Dik::DIVIDE => "Numpad /",
        Dik::DECIMAL => "Numpad .",
        Dik::PRIOR => "Page Up",
        Dik::NEXT => "Page Down",
        Dik::BACK => "Backspace",
        Dik::CAPITAL => "Caps Lock",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    let name = k.name().unwrap_or("?");
    if let Some(n) = name.strip_prefix("NUMPAD") {
        return format!("Numpad {n}");
    }
    let printed = host
        .key_label(k)
        .filter(|l| l.chars().all(|c| cp1252::encode_char(c).is_some()));
    match printed.as_deref() {
        // Signs too small to read in the page's font.
        Some("`") => "Backquote".into(),
        Some("'") => "Apostrophe".into(),
        Some(".") => "Period".into(),
        Some(",") => "Comma".into(),
        Some("-") => "Minus".into(),
        Some(l) => l.into(),
        None => name.strip_prefix("KEY").unwrap_or(name).into(),
    }
}

fn refresh<H: UiHost>(ui: &mut Ui<H>, p: PaneId, hint: &str) {
    let group = Group::ALL[ui.screens.keys.page];
    let title = format!(
        "{} ({}/{})",
        group.title(),
        ui.screens.keys.page + 1,
        Group::ALL.len()
    );
    set_text(ui, p, "title", &[title.into_bytes()]);
    set_text(ui, p, "hint", &[cp1252::encode(hint)]);
    let mut actions = group.actions();
    for row in 0..ROWS {
        let action = actions.next();
        let name = action.map_or("", Action::label);
        set_text(ui, p, &format!("key{row}name"), &[name.as_bytes().to_vec()]);
        for slot in 0..SLOTS {
            let cell = cell(row, slot);
            set_hidden(ui, p, &cell, action.is_none());
            let value = format!("{cell}value");
            if action.is_some() && ui.screens.keys.listening == action.map(|a| (a, slot)) {
                set_text(ui, p, &value, &[]);
                let pane = ui.pane_mut_id(p);
                if let Some(e) = pane.find(&value) {
                    pane.add_line(e, b"Press a key...", LISTENING);
                }
                continue;
            }
            let text = action.map_or(String::new(), |a| {
                ui.screens.keys.bindings.slots(a)[slot]
                    .map_or("- - -".into(), |t| trigger_label(&ui.host, t))
            });
            set_text(ui, p, &value, &[cp1252::encode(&text)]);
        }
    }
}

/// A click on one of the page's own elements.
pub(super) fn click<H: UiHost>(ui: &mut Ui<H>, p: PaneId, name: &str) {
    let pages = Group::ALL.len();
    let d = &mut ui.screens.keys;
    match name {
        "keysless" => d.page = (d.page + pages - 1) % pages,
        "keysmore" => d.page = (d.page + 1) % pages,
        "keysreset" => {
            d.bindings = Bindings::default();
            refresh(ui, p, "All keys are back to their defaults. OK saves them.");
            return;
        }
        _ => {
            let hit = Group::ALL[d.page]
                .actions()
                .enumerate()
                .flat_map(|(row, a)| (0..SLOTS).map(move |slot| (row, a, slot)))
                .find(|&(row, _, slot)| cell(row, slot) == name);
            let Some((_, a, slot)) = hit else { return };
            d.listening = Some((a, slot));
            refresh(
                ui,
                p,
                "Press a key or an extra mouse button. Delete clears it, Escape cancels.",
            );
            return;
        }
    }
    refresh(ui, p, HINT);
}

/// Stops waiting for an input: any click does.
pub(super) fn stop<H: UiHost>(ui: &mut Ui<H>) {
    if ui.screens.keys.listening.take().is_some()
        && let Some(p) = ui.find_open("keybindings")
    {
        refresh(ui, p, HINT);
    }
}

/// Takes a press for the waiting slot. False when none waits.
pub(super) fn capture<H: UiHost>(ui: &mut Ui<H>, k: Key) -> bool {
    let Some((a, slot)) = ui.screens.keys.listening else {
        return false;
    };
    let Some(p) = ui.find_open("keybindings") else {
        ui.screens.keys.listening = None;
        return false;
    };
    let hint = match k {
        Key::Escape => HINT.to_owned(),
        Key::Other(Trigger::Key(Dik::DELETE)) => {
            ui.screens.keys.bindings.clear(a, slot);
            HINT.to_owned()
        }
        Key::Other(t) if bindings::bindable(t) => {
            if let Err(user) = ui.screens.keys.bindings.bind(a, slot, t) {
                let used = format!(
                    "{} is used by \"{}\" ({}). Clear it there first.",
                    trigger_label(&ui.host, t),
                    user.label(),
                    user.group().title()
                );
                refresh(ui, p, &used);
                return true;
            }
            HINT.to_owned()
        }
        _ => {
            refresh(ui, p, "The menus need this key. Press another one.");
            return true;
        }
    };
    ui.screens.keys.listening = None;
    refresh(ui, p, &hint);
    true
}

pub(super) fn accept<H: UiHost>(ui: &mut Ui<H>) {
    let mut o = ui.host.game_options();
    o.bindings = ui.screens.keys.bindings;
    ui.host.set_game_options(o);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_fits_the_page() {
        assert!(Group::ALL.iter().all(|g| g.actions().count() <= ROWS));
        let listed: usize = Group::ALL.iter().map(|g| g.actions().count()).sum();
        assert_eq!(listed, Action::ALL.len());
    }
}
