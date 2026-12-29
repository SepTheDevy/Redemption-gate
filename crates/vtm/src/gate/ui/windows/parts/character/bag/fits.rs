//! The list of a worn place: everything that fits there, whoever has it, with
//! the numbers that would change. One click wears it.
use super::*;
use crate::gate::{
    transfer::Choice,
    ui::{
        screen::place::Part,
        scroll::Scroll,
        windows::{kinds, kinds::figure, tone},
    },
};

const WIDE: f32 = 440.;
const ROW: f32 = 64.;
/// More than a scroll place is off by rounding.
const HAIR: f32 = 1.;
const HEAD: f32 = 56.;
const FOOT: f32 = 44.;
/// The part of the screen's edge that stays free.
const EDGE: f32 = 12.;

/// The choices for one place, kept until the bags change.
pub struct Fits {
    pub who: Person,
    slot: Slot,
    turn: u32,
    moment: Moment,
    rows: Vec<Choice>,
    /// How many could be worn now.
    now: usize,
}
impl Fits {
    pub fn renew(old: &mut Option<Self>, g: &Gate, who: Person, slot: Slot) {
        let moment = moment(g);
        let same = (who, slot, g.items.turn, moment);
        let known = |f: &Self| (f.who, f.slot, f.turn, f.moment) == same;
        if old.as_ref().is_some_and(known) {
            return;
        }
        let mut rows = g.wearable(who, slot);
        for c in &mut rows {
            let mut t = Tried {
                now: c.now,
                then: c.then,
            };
            level(g, who, &mut t);
            (c.now, c.then) = (t.now, t.then);
        }
        *old = Some(Self {
            now: rows.iter().filter(|c| c.reason.is_none()).count(),
            rows,
            who,
            slot,
            turn: g.items.turn,
            moment,
        });
    }
    /// The first click wears a thing. Two on what is worn take it off.
    pub fn click(&self, n: usize, times: u8) -> Option<Deed> {
        let c = self.rows.get(n)?;
        match (c.on, times) {
            (true, 2) => Some(Deed::TakeOff(self.who, self.slot)),
            (false, 1) if c.reason.is_none() => {
                Some(Deed::Wear(c.owner, c.cell.pick, self.who, self.slot))
            }
            _ => None,
        }
    }
    pub fn thing(&self, n: usize) -> Option<(Grid, spot::Key)> {
        let c = self.rows.get(n)?;
        Some((grid(c)?, c.cell.key()))
    }
    pub fn numbers(&self, n: usize) -> Option<(inventory::Item, Tried)> {
        let c = self.rows.get(n).filter(|c| !c.on)?;
        let numbers = Tried {
            now: c.now,
            then: c.then,
        };
        Some((c.cell.item, numbers))
    }
    /// The clicks that do something on this line.
    pub fn key(&self, n: usize) -> Option<(&'static str, &'static str)> {
        let c = self.rows.get(n)?;
        match c.on {
            true => Some(("Double-click", "Unequip")),
            false => c.reason.is_none().then_some(("Click", "Equip")),
        }
    }
}
fn grid(c: &Choice) -> Option<Grid> {
    match c.owner {
        Holder::Person(p) if c.cell.worn => Some(Grid::Worn(p)),
        Holder::Person(p) => Some(Grid::Bag(p)),
        Holder::Storage => Some(Grid::Storage),
        _ => None,
    }
}
pub fn title(slot: Slot) -> &'static str {
    match slot {
        Slot::Head => "Helmet",
        Slot::Neck => "Neck",
        Slot::Body => "Armour",
        Slot::Hands => "Gloves",
        Slot::Main => "Weapon",
        Slot::Off => "Second hand",
        Slot::Ranged => "Bow",
        Slot::Ring => "Ring",
        Slot::Feet => "Boots",
    }
}
/// Whose it is, in a few words.
fn place(c: &Choice, who: Person) -> String {
    match c.owner {
        Holder::Person(p) if c.cell.worn => format!("Equipped by {}", p.name()),
        Holder::Person(p) if p == who => "In this bag".into(),
        Holder::Person(p) => format!("{}'s bag", p.name()),
        _ => "Storage".into(),
    }
}

/// Beside the window if there is room, else over the bag. `side` is the place
/// of the bag in the window.
pub fn show(g: &Gate, p: &mut Paint<'_, '_>, f: &Fits, slot: Slot, side: Rect) {
    let [wide, high] = p.c.room();
    let win = p.ui.windows.place(WIN);
    let any = |on: bool| f.rows.iter().any(|c| c.on == on && c.reason.is_none());
    let keys = [
        ("Click", "Equip", any(false)),
        ("Double-click", "Unequip", any(true)),
    ];
    // Without a click that does something there is no foot either.
    let foot = if keys.iter().any(|k| k.2) { FOOT } else { 0. };
    let full = HEAD + foot + 12. + ROW * f.rows.len().max(1) as f32;
    let start = win[0] + win[2] + 20.;
    let beside = start + WIDE <= wide - EDGE;
    let r = if beside {
        // Below the round map and the goal, where the drawing has it. Four
        // lines have room in any case.
        let left = start.max(wide - EDGE - WIDE - 12.).min(start + 100.);
        let end = win[1] + win[3];
        let least = HEAD + foot + 12. + 4. * ROW;
        let top = (win[1] + win[3] * 0.18).max(taken(g, p, left + WIDE) + 8.);
        let top = top.min(end - least.min(full)).round();
        [left, top, WIDE, lines(full, end - top, foot)]
    } else {
        let w = side[2] + 10.;
        let h = lines(full, (side[3] + 10.).min(high), foot);
        [side[0] - 5., side[1] - 5., w, h]
    };
    if beside {
        p.spots.on(Surface::Screen);
    }
    p.sheet(r);
    p.put(r, GROUND, Traits::NONE);
    head(p, f, slot, [r[0] + 16., r[1] + 6., r[2] - 32., HEAD - 10.]);
    let list = [r[0] + 8., r[1] + HEAD, r[2] - 16., r[3] - HEAD - foot];
    p.rule(r[0] + 14., list[1] - 3., r[2] - 28.);
    if f.rows.is_empty() {
        p.nothing(list, "Nobody has anything that fits here.");
    } else {
        let full = ROW * f.rows.len() as f32;
        let track = Track::List(List::Fits);
        p.ui.scrolls.measure(track, list[3], full);
        let line = |s: &Scroll| (s.to / ROW).round() * ROW;
        p.ui.scrolls.rest(track, p.now, line);
        p.scroll(track, list, full, |p, at, [from, to]| {
            for (n, c) in f.rows.iter().enumerate() {
                let y = at[1] + ROW * n as f32;
                // The list rests on whole pixels, so a hair of the next row
                // may reach into it.
                if y + ROW > from + HAIR && y < to - HAIR {
                    row(g, p, f, n, c, [at[0], y, at[2], ROW]);
                }
            }
        });
    }
    let line = r[1] + r[3] - FOOT + 4.;
    if foot > 0. {
        p.rule(r[0] + 14., line, r[2] - 28.);
    }
    let middle = line + (FOOT - 8.) / 2.;
    let mut x = r[0] + 16.;
    for (key, does, _) in keys.into_iter().filter(|k| k.2) {
        x += p.cap(x, middle, key) + 8.;
        x = p.say([x, middle - 11., 90., 22.], does, plain(16., LABEL)) + 22.;
    }
    if beside {
        p.spots.on(Surface::Win(WIN));
    }
}
/// The height of the sheet: all of it, or as many whole lines as have room.
fn lines(full: f32, room: f32, foot: f32) -> f32 {
    if full <= room {
        return full;
    }
    let bare = HEAD + foot;
    bare + ROW * ((room - bare) / ROW).floor().max(1.)
}
/// The lower edge of the map and the goal, if they reach as far left as this.
fn taken(g: &Gate, p: &Paint<'_, '_>, right: f32) -> f32 {
    let screen = g.arranged(g.layout().pixels);
    let shown = [Part::Map, Part::Goal].into_iter();
    let shown = shown.filter(|part| g.settings.screen.shows(*part));
    let of = |part| p.ui.unit.design_rect(screen.at(part).rect);
    let low = shown.map(of).filter(|r| r[0] < right);
    low.fold(0., |low, r| low.max(r[1] + r[3]))
}
fn head(p: &mut Paint<'_, '_>, f: &Fits, slot: Slot, [x, y, w, h]: Rect) {
    let shut = 30.;
    let end = x + w - shut;
    p.square(
        [end + 4., y + (h - shut) / 2., shut, shut],
        SHUT,
        Sign::Close,
        false,
        None,
    );
    let end_of = p.say([x, y, w - shut - 120., h], title(slot), title_ink());
    let says = match f.now {
        0 => format!("None fits {} now", f.who.name()),
        1 => format!("1 fits {} now", f.who.name()),
        n => format!("{n} fit {} now", f.who.name()),
    };
    let room = end - 10. - end_of - 10.;
    p.say([end_of + 10., y, room, h], &says, plain(16., LABEL).right());
}
fn title_ink() -> crate::gate::ui::look::Ink {
    crate::gate::ui::look::title(28., IVORY)
}

fn row(g: &Gate, p: &mut Paint<'_, '_>, f: &Fits, n: usize, c: &Choice, r: Rect) {
    let [x, y, w, h] = r;
    let id = Id::Row(List::Fits, n as u32);
    let off = c.reason.as_deref().filter(|_| !c.on);
    p.row([x, y, w, h - 1.], id, Traits::TIP, false, off);
    if n + 1 < f.rows.len() {
        p.hair_line(x + 6., y + h - 1., w - 12.);
    }
    let side = 46.;
    let cell = [x + 8., y + (h - side) / 2., side, side];
    let look =
        crate::gate::ui::look::Item::new(c.cell.item.icon(), tone(&c.cell)).star(c.cell.favourite);
    let look = match kinds::sign(c.cell.item) {
        Some(s) => look.kind(s),
        None => look,
    };
    let look = if off.is_some() {
        look.shine(crate::gate::ui::look::Shine::Dim)
    } else {
        look
    };
    let feel = p.feel(id);
    p.thing(cell, &look, feel);
    if c.cell.worn {
        p.garnet(cell[0] + side - 8., cell[1] + 8., 4.);
    }
    let left = x + 8. + side + 12.;
    // The changes need less than half; the name gets the rest.
    let right = match c.on {
        true => p.wide("Equipped", strong(16., IVORY)) + 2.,
        false if w < 400. => 126.,
        false => 146.,
    };
    let room = x + w - 10. - right - 10. - left;
    let tint = if off.is_some() {
        OFF
    } else {
        tone(&c.cell).color()
    };
    p.say(
        [left, y + 8., room, 22.],
        c.cell.item.name(),
        strong(16., tint),
    );
    let small = [left, y + 32., 22., 22.];
    match c.owner {
        Holder::Person(o) => g.small_face(p, small, o),
        _ => p.c.sign(Sign::Chest, small, LABEL),
    };
    p.say(
        [left + 29., y + 32., room - 29., 22.],
        &place(c, f.who),
        plain(15., LABEL),
    );
    let side = [x + w - 10. - right, y + 5., right, h - 10.];
    if c.on {
        p.say(side, "Equipped", strong(16., IVORY).right());
    } else if let Some(why) = off {
        let ink = plain(15., RED).right();
        let high = p.tall(why, right, ink).min(side[3]);
        let top = side[1] + (side[3] - high) / 2.;
        p.lines([side[0], top, right], why, 3, ink);
    } else {
        changes(p, c, side);
    }
}
/// Up to three numbers, old and new. More are counted.
fn changes(p: &mut Paint<'_, '_>, c: &Choice, [x, y, w, h]: Rect) {
    let all: Vec<(&str, f32, f32)> = c
        .change()
        .filter(|(name, _)| *name != "Weight")
        .filter_map(|(name, _)| {
            let k = crate::gate::transfer::FIGURES
                .iter()
                .position(|f| *f == name)?;
            Some((short_name(name), c.now[k], c.then[k]))
        })
        .collect();
    if all.is_empty() {
        p.say([x, y, w, h], "No change", plain(15., SILVER).right());
        return;
    }
    let shown = if all.len() > 3 { 2 } else { all.len() };
    let lines = shown + usize::from(all.len() > shown);
    let step = 18.;
    let mut at = y + (h - step * lines as f32) / 2.;
    for &(name, now, then) in &all[..shown] {
        p.compare(
            [x, at, w, step],
            name,
            &figure(now),
            &figure(then),
            crate::gate::figures::equipment::improves(name, now, then),
        );
        at += step;
    }
    if all.len() > shown {
        let more = format!("and {} more", all.len() - shown);
        p.say([x, at, w, step], &more, plain(15., SILVER).right());
    }
}
fn short_name(name: &str) -> &str {
    match name {
        "Attack dice" => "Attack",
        "Movement" => "Move",
        "Soak, bashing" => "Bashing",
        "Soak, aggravated" => "Claws",
        n => n,
    }
}
