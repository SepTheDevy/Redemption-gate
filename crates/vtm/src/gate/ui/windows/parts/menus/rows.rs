//! The rows of a menu and the one mark on them. The pointer moves the mark when
//! it moves, the keys when they are used, and only the marked row is lit.
use super::*;
use crate::gate::ui::{field::Code, look::hue::*, look::stud::Stud, look::title};

/// The numbers of the rows. The rest of the range is for other places.
pub(super) const FIRST: u16 = 7800;
const MANY: u16 = 20;
/// Height of a row and the step from one to the next.
pub(super) const HIGH: f32 = 62.;

pub(super) struct Row {
    pub label: &'static str,
    pub does: Does,
    /// Why it is not possible now.
    pub off: Option<&'static str>,
}
pub(super) fn row(label: &'static str, does: Does) -> Row {
    Row {
        label,
        does,
        off: None,
    }
}
pub(super) fn id(n: usize) -> Id {
    Id::Button(Button::Other(FIRST + n as u16))
}
pub(super) fn index(id: Id) -> Option<usize> {
    match id {
        Id::Button(Button::Other(n)) if (FIRST..FIRST + MANY).contains(&n) => {
            Some(usize::from(n - FIRST))
        }
        _ => None,
    }
}

/// Which menu the mark stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Which {
    #[default]
    Title,
    Pause,
    End,
}
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mark {
    pub which: Which,
    pub at: usize,
    seen: Option<[f32; 2]>,
}
impl Mark {
    /// Keeps the mark of this menu, or starts on `first` in another one.
    pub fn on(&mut self, which: Which, first: usize) {
        if self.which != which {
            *self = Self {
                which,
                at: first,
                seen: None,
            };
        }
    }
    /// A pointer that moved takes the mark to the row under it. One that only
    /// rests there does not take it from the keys.
    pub fn point(&mut self, at: [f32; 2], boxes: &[Rect]) {
        let moved = self.seen.is_some_and(|old| old != at);
        self.seen = Some(at);
        if moved
            && let Some(n) = boxes.iter().position(|r| {
                at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
            })
        {
            self.at = n;
        }
    }
    /// The keys of a menu. `None` if the key means nothing here, `Some(true)`
    /// if it presses the marked row.
    pub fn key(&mut self, k: Dik, m: Mods, rows: &[Row]) -> Option<bool> {
        if m.ctrl || m.alt || rows.is_empty() {
            return None;
        }
        let n = rows.len();
        let at = self.at.min(n - 1);
        self.at = match Code::of(k)? {
            Code::Up => (at + n - 1) % n,
            Code::Down => (at + 1) % n,
            Code::Tab if m.shift => (at + n - 1) % n,
            Code::Tab => (at + 1) % n,
            Code::Home => 0,
            Code::End => n - 1,
            Code::Enter | Code::Space => return Some(true),
            Code::Char(c) => (1..=n)
                .map(|step| (at + step) % n)
                .find(|&i| rows[i].label.starts_with(c))?,
            _ => return None,
        };
        Some(false)
    }
}

/// Fades a colour out to both sides.
pub(super) fn fading(p: &mut Paint<'_, '_>, r: Rect, mid: u32) {
    let clear = mid & 0x00ff_ffff;
    p.run(r, &[(0., clear), (0.5, mid), (1., clear)]);
}

/// Rows without boxes, one below the other. `keep` is where the mark starts.
pub(super) fn list(
    p: &mut Paint<'_, '_>,
    which: Which,
    rows: &[Row],
    [mid, top]: [f32; 2],
    [wide, step]: [f32; 2],
) {
    let boxes: Vec<Rect> = (0..rows.len())
        .map(|i| [mid - wide / 2., top + i as f32 * step, wide, step])
        .collect();
    let pointer = p.pointer();
    let mark = &mut p.ui.screen.windows.menus.mark;
    mark.on(which, 0);
    mark.point(pointer, &boxes);
    mark.at = mark.at.min(rows.len().saturating_sub(1));
    let at = mark.at;
    for (i, (row, &r)) in rows.iter().zip(&boxes).enumerate() {
        let lit = i == at;
        let feel = p.feel(id(i));
        p.put(r, id(i), Traits::NONE);
        let down = if feel.sunk { p.one() } else { 0. };
        let r = [r[0], r[1] + down, r[2], r[3]];
        let [x, y, w, h] = r;
        if lit {
            // Solid in the middle, fading at both ends.
            let (band, clear) = (0xe086_1c36, 0x0086_1c36);
            p.run(
                [x, y + 1., w, h - 2.],
                &[(0., clear), (0.3, band), (0.7, band), (1., clear)],
            );
            for line in [y, y + h - 1.] {
                fading(p, [x, line, w, 1.], 0xffd8d6e2);
            }
            for side in [-1., 1.] {
                let gem = [
                    mid + side * (wide / 2. - 32.) - 7.,
                    y + h / 2. - 7.,
                    14.,
                    14.,
                ];
                p.c.stud(Stud::Garnet, gem);
            }
        }
        // A line between two rows, none beside the marked one.
        if i + 1 < rows.len() && !lit && i + 1 != at {
            fading(p, [mid - 130., r[1] + h - 0.5, 260., 1.], 0xd08a1f3a);
        }
        let color = match (row.off, lit) {
            (Some(_), _) => OFF,
            (None, true) => 0xfffffcff,
            (None, false) => 0xffdbdae4,
        };
        p.say(r, row.label, title(30., color).center());
    }
}
