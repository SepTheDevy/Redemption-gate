//! What the hand and the keys mean on each place of the window.
use super::*;
use crate::gate::{keys::Line as KeyLine, ui::settings::Kind as What, ui::tip::Row as TipRow};

/// Every setting of every page, in the order of the table. A control names
/// its setting by its place in this list.
pub(super) fn table(g: &Gate) -> Vec<Setting> {
    g.find_settings("")
}
/// The setting and the choice a control stands for.
fn control(g: &Gate, n: u16) -> Option<(Setting, i32)> {
    let k = usize::from(n.checked_sub(id::CONTROL)?);
    let row = table(g).into_iter().nth(k / 6)?;
    Some((row, (k % 6) as i32))
}
fn row_of(g: &Gate, n: u32) -> Option<Setting> {
    table(g).into_iter().nth(n as usize)
}
fn line_of(g: &Gate, bind: Bind) -> Option<KeyLine> {
    g.keys.book("").into_iter().find(|l| l.bind == bind)
}
/// `base..base + many` as a place in that run.
fn place(n: u16, base: u16, many: usize) -> Option<usize> {
    n.checked_sub(base).map(usize::from).filter(|&k| k < many)
}

pub(super) fn click(g: &Gate, id: Id) -> Option<Deed> {
    match id {
        Id::Button(Button::Other(n)) => button(g, n),
        Id::Row(List::Settings, n) => setting_row(g, n),
        Id::Row(List::Keys, n) => key_row(n),
        _ => None,
    }
}
fn button(g: &Gate, n: u16) -> Option<Deed> {
    let page = g.ui.windows.get(WIN)?.page;
    Some(match n {
        id::HELP => Deed::Help,
        id::RESET => Deed::Reset,
        id::UNDO if page == CONTROLS => Deed::UndoKeys,
        id::UNDO => Deed::Undo,
        id::SWAP => Deed::Settle(Settle::Swap),
        id::TAKE => Deed::Settle(Settle::Take),
        id::STOP => Deed::Cancel,
        id::ACROSS => Deed::Across,
        _ => {
            if let Some(k) = place(n, id::PAGE, LAYOUT.len()) {
                Deed::Page(k as u8)
            } else if let Some(k) = place(n, id::JUMP, 7) {
                Deed::Jump(k as u8)
            } else if let Some(k) = place(n, id::SET, Set::ALL.len()) {
                Deed::Use(Set::ALL[k])
            } else if let Some(k) = place(n, id::GAP, 10) {
                Deed::Gap(g.keys.gaps().get(k)?.bind)
            } else if let Some(k) = place(n, id::RESCUE, 10) {
                Deed::Rescue(g.rescues(LEAST).get(k)?.way)
            } else {
                let (row, value) = control(g, n)?;
                match row.kind {
                    What::Switch => Deed::Step(row.id, 1),
                    What::Choice(_) => Deed::Set(row.id, value),
                    What::Slider { .. } => return None,
                }
            }
        }
    })
}
/// A press on a row: a switch turns, every row takes the cursor.
fn setting_row(g: &Gate, n: u32) -> Option<Deed> {
    if n == CHIP_ROW {
        return None;
    }
    if let Some(n) = n.checked_sub(MARK) {
        return match n {
            CHIP_ROW => Some(Deed::Parts),
            n => Some(Deed::Start(row_of(g, n)?.id)),
        };
    }
    let row = row_of(g, n)?;
    Some(match row.kind {
        What::Switch if why(g, row.id, 1 - row.value).is_none() => Deed::Step(row.id, 1),
        _ => Deed::Cursor(row.id),
    })
}
fn key_row(n: u32) -> Option<Deed> {
    let bind = |b: u32| Bind::ALL.get(b as usize).copied();
    match n {
        0..MARK => Some(Deed::Listen(bind(n / 2)?, (n % 2) as usize)),
        _ => Some(Deed::KeyStart(bind(
            n.checked_sub(MARK).filter(|&b| b < MARK)?,
        )?)),
    }
}

/// The setting of a slider control.
pub(super) fn slider(g: &Gate, id: Id) -> Option<Setting> {
    let Id::Button(Button::Other(n)) = id else {
        return None;
    };
    let (row, _) = control(g, n)?;
    matches!(row.kind, What::Slider { .. }).then_some(row)
}
/// The value of a slider under the pointer.
pub(super) fn slid(g: &Gate, id: Id, x: f32) -> Option<i32> {
    let row = slider(g, id)?;
    let What::Slider {
        least, most, step, ..
    } = row.kind
    else {
        return None;
    };
    let [left, _, wide, high] = g.ui.spot(id)?.rect;
    let knob = high * 0.9;
    let part = ((x - left - knob / 2.) / (wide - knob).max(1.)).clamp(0., 1.);
    let steps = (part * (most - least) as f32 / step as f32).round() as i32;
    Some((least + steps * step).min(most))
}
pub(super) fn grab(g: &Gate, t: &Touch) -> Option<Deed> {
    let row = slider(g, t.id)?;
    Some(Deed::Grab(row.id, slid(g, t.id, g.ui.gesture.at[0])?))
}

fn words_tip(title: &str, rows: Vec<TipRow>) -> Tip {
    Tip {
        title: title.to_owned(),
        rows,
        ..Tip::default()
    }
}
pub(super) fn tip(g: &Gate, id: Id) -> Option<Tip> {
    let text = |s: &str| TipRow::Text(s.to_owned());
    match id {
        Id::Button(Button::Other(n)) => {
            if let Some(k) = place(n, id::PAGE, LAYOUT.len()) {
                let more = text("Tab goes to the next page.");
                return Some(words_tip(Sheet::ALL[k].name(), vec![more]));
            }
            if let Some(k) = place(n, id::SET, Set::ALL.len()) {
                let set = Set::ALL[k];
                return Some(words_tip(set.label(), vec![text(set.hint())]));
            }
            let (row, value) = control(g, n)?;
            let mut title = row.name;
            let mut rows = vec![];
            if PARTS.contains(&row.id) {
                rows.push(text(match row.value {
                    0 => "Hidden. Click to show it.",
                    _ => "Shown. Click to hide it.",
                }));
            } else if let What::Choice(list) = row.kind {
                let (name, hint) = list.get(value as usize).copied()?;
                title = name;
                rows.push(text(if hint.is_empty() { row.hint } else { hint }));
            } else {
                rows.push(text(row.hint));
            }
            if let Some(why) = why(g, row.id, value) {
                rows.push(TipRow::Reason(why.to_owned()));
            }
            Some(words_tip(title, rows))
        }
        Id::Row(List::Settings, n) => {
            let n = n.checked_sub(MARK)?;
            if n == CHIP_ROW {
                return Some(words_tip("Show every part", vec![]));
            }
            let row = row_of(g, n)?;
            let start = format!("Back to {}", row.kind.text(row.start));
            Some(words_tip(&start, vec![]))
        }
        Id::Row(List::Keys, n) => key_tip(g, n),
        _ => None,
    }
}
fn key_tip(g: &Gate, n: u32) -> Option<Tip> {
    if n >= 2 * MARK {
        return None;
    }
    if let Some(b) = n.checked_sub(MARK) {
        let line = line_of(g, *Bind::ALL.get(b as usize)?)?;
        let keys: Vec<_> = line.start.into_iter().filter(|k| !k.is_empty()).collect();
        let title = match keys.len() {
            0 => "Back to no key".to_owned(),
            _ => format!("Back to {}", keys.join(" and ")),
        };
        return Some(words_tip(&title, vec![]));
    }
    let bind = *Bind::ALL.get(n as usize / 2)?;
    let title = g.keys.description(bind);
    let text = if g.keys.listen == Some((bind, n as usize % 2)) {
        "Press the new key. Backspace clears it, Esc keeps it."
    } else {
        "Click, then press the new key."
    };
    Some(words_tip(&title, vec![TipRow::Text(text.to_owned())]))
}

pub(super) fn menu(g: &Gate, id: Id) -> Option<(String, Vec<Line>)> {
    match id {
        Id::Row(List::Settings, n) if n < CHIP_ROW => {
            let row = row_of(g, n)?;
            let mut back = Line::new("Back to the start value", does(Deed::Start(row.id)));
            if !allowed(g, row.id) {
                back = back.off(TITLE_ONLY);
            } else if !row.changed {
                back = back.off("It is at the start value.");
            }
            Some((row.name.to_owned(), vec![back]))
        }
        Id::Row(List::Keys, n) => {
            let (b, col) = match n {
                0..MARK => (n / 2, n as usize % 2),
                _ => (n.checked_sub(2 * MARK)?, 0),
            };
            let bind = *Bind::ALL.get(b as usize)?;
            let line = line_of(g, bind)?;
            let mut clear = Line::new("Clear this key", does(Deed::Clear(bind, col)));
            if line.keys[col].is_empty() {
                clear = clear.off("There is no key here.");
            }
            let mut back = Line::new("Back to the key of the set", does(Deed::KeyStart(bind)));
            if !line.changed {
                back = back.off("It has the key of the set.");
            }
            let new = Line::new("Press a new key", does(Deed::Listen(bind, col))).main();
            Some((line.name, vec![new, clear, back]))
        }
        _ => None,
    }
}

/// A key while the window is in front. `cursor` is the row it stands on.
pub(super) fn key(g: &Gate, cursor: Option<&str>, k: Dik, m: Mods) -> Option<Deed> {
    let page = g.ui.windows.get(WIN)?.page;
    if m.ctrl && k == Dik::F {
        return Some(Deed::Find);
    }
    if m.ctrl || m.alt {
        return None;
    }
    if k == Dik::TAB {
        let pages = LAYOUT.len() as u8;
        let by = if m.shift { pages - 1 } else { 1 };
        return Some(Deed::Page((page + by) % pages));
    }
    let cursor = cursor.and_then(|c| table(g).into_iter().find(|r| r.id == c));
    let keys = page == CONTROLS;
    let by = if matches!(k, Dik::UP | Dik::LEFT | Dik::PRIOR) {
        -1
    } else {
        1
    };
    Some(match k {
        Dik::UP | Dik::DOWN if keys => Deed::Scroll(by),
        Dik::UP | Dik::DOWN => Deed::Move(by),
        Dik::PRIOR | Dik::NEXT => Deed::Scroll(4 * by),
        Dik::LEFT | Dik::RIGHT => Deed::Step(cursor?.id, by),
        Dik::SPACE => match cursor {
            Some(r) if !matches!(r.kind, What::Slider { .. }) => Deed::Step(r.id, 1),
            _ if page == SOUND => Deed::Step("sound", 1),
            _ => return None,
        },
        Dik::HOME | Dik::END => {
            let row = cursor?;
            let What::Slider { least, most, .. } = row.kind else {
                return None;
            };
            Deed::Set(row.id, if k == Dik::HOME { least } else { most })
        }
        _ => return None,
    })
}
