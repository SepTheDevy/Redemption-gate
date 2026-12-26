//! What stands around every page: the pages at the left, the line at the lower
//! edge with the button that puts the page back.
use super::*;
use crate::gate::ui::{
    look::{Button as Knob, Head, Paint, Size, hue::*, plain, sign::Sign, strong, stud::Stud},
    spot::Traits,
};

/// Below this width of the window the pages are signs alone.
const WIDE: f32 = 1000.;
/// From the top of one page to the next.
const STEP: f32 = 48.5;
const SUB: f32 = 31.;
const SIGNS: [Sign; 5] = [Sign::Screen, Sign::Panel, Sign::Keys, Sign::Horn, Sign::Die];

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint) {
    let open = p.ui.windows.drawn().iter().find(|w| w.win == WIN);
    let Some(page) = open.map(|w| w.page.min(4)) else {
        return;
    };
    let head = Head {
        title: "Settings",
        ..Head::default()
    };
    p.window(WIN, &head, |p, [x, y, w, h]| {
        let narrow = w < WIDE;
        let (x0, x1) = (x + if narrow { 91. } else { 259. }, x + w - 3.);
        let bottom = y + h;
        let table = g.find_settings("");
        let query = p.ui.search(WIN).text();
        let keys = (page == CONTROLS).then(|| book::lay(g, p, x1 - x0, &query));
        let side = Side {
            g,
            table: &table,
            page,
            found: page != CONTROLS && !query.is_empty(),
            narrow,
            r: [x, y, w, h],
        };
        side.pages(p, keys.as_ref());
        side.help(p);
        p.fill([x0 - 28., y - 14., 1., bottom - 17. - y], 0xff4f4d5b);
        match keys {
            Some(keys) => book::show(g, p, keys, [x0, y + 2., x1 - x0, bottom - 38. - y]),
            None => {
                let mut top = y + 2.;
                if narrow || side.short() {
                    p.search([x0, top, x1 - x0, 34.], WIN, "Search settings");
                    top += 42.;
                }
                rows::show(g, p, &table, page, [x0, top, x1 - x0, bottom - 36. - top]);
            }
        }
        side.foot(p, &query);
    });
}

struct Side<'t> {
    g: &'t Gate,
    table: &'t [Setting],
    page: u8,
    /// What the search finds comes from every page, so none is marked.
    found: bool,
    narrow: bool,
    /// The inside of the window.
    r: [f32; 4],
}

impl Side<'_> {
    /// How many settings of a page differ from their start values.
    fn changed(&self, page: u8) -> usize {
        if page == CONTROLS {
            return changed_keys(self.g);
        }
        let ids = order(self.g, page, "");
        let holds = |r: &&Setting| ids.contains(&r.id) && changed(self.g, r);
        self.table.iter().filter(holds).count()
    }
    fn help_top(&self) -> f32 {
        self.r[1] + self.r[3] - 87.
    }
    /// Too low for the pages above the help: the help moves to the lower edge.
    fn short(&self) -> bool {
        self.r[3] < 3. + 5. * STEP + 93.
    }
    fn pages(&self, p: &mut Paint, keys: Option<&book::Lay>) {
        let [x, y, _, h] = self.r;
        let step = if self.short() {
            ((h - 37.) / 5.).min(STEP)
        } else {
            STEP
        };
        let tall = step - (STEP - 44.);
        // What stands on a page sits in its middle, however low it is.
        let mid = (tall - 44.) / 2.;
        let wide = if self.narrow { 56. } else { 201. };
        let x = x + 3.;
        // The groups of the keys stand under their page, if there is room.
        let groups =
            keys.filter(|_| !self.narrow && y + 3. + 5. * STEP + 7. * SUB + 8. < self.help_top());
        let mut top = y + 3.;
        for (k, sheet) in Sheet::ALL.into_iter().enumerate() {
            let r = [x, top, wide, tall];
            let on = usize::from(self.page) == k && !self.found;
            let id = Id::Button(Button::Other(id::PAGE + k as u16));
            let traits = if self.narrow {
                Traits::TIP
            } else {
                Traits::NONE
            };
            p.row(r, id, traits, on, None);
            if on {
                let at = [x + wide - 8., top + tall / 2. - 8., 16., 16.];
                p.c.stud(Stud::Garnet, at);
            } else {
                p.border(r, 0x8057546a);
            }
            let tint = if on { IVORY } else { LABEL };
            p.c.sign(SIGNS[k], [x + 14., top + mid + 12., 20., 20.], tint);
            let count = self.changed(k as u8);
            if !self.narrow {
                let name = [x + 45., top, 110., tall];
                p.say(name, sheet.name(), strong(16., IVORY));
                if count > 0 {
                    let mark = [x + 156., top + mid + 15., 14., 14.];
                    p.c.sign(Sign::Undo, mark, tint);
                    let r = [x + 172., top, 26., tall];
                    p.say(r, &count.to_string(), strong(15., tint));
                }
            } else if count > 0 {
                p.c.sign(Sign::Undo, [x + 35., top + 3., 11., 11.], tint);
            }
            top += step;
            if k == usize::from(CONTROLS)
                && let Some(keys) = groups
            {
                top = self.groups(p, keys, top);
            }
        }
    }
    /// The parts of the list of keys with how many commands each has.
    fn groups(&self, p: &mut Paint, keys: &book::Lay, mut top: f32) -> f32 {
        let x = self.r[0] + 3.;
        let current = keys.current(p);
        for (k, (name, count)) in keys.counts.iter().enumerate() {
            let r = [x, top, 201., SUB - 1.];
            let on = k == current;
            let id = Id::Button(Button::Other(id::JUMP + k as u16));
            let feel = p.row(r, id, Traits::NONE, false, None);
            let bar = if on { 0xffd12a49 } else { 0xff4f4d5b };
            p.fill([x + 21., top + 3., 3., SUB - 7.], bar);
            let ink = if on {
                strong(15., IVORY)
            } else {
                plain(15., if feel.hot > 0. { IVORY } else { LABEL })
            };
            p.say([x + 40., top, 128., SUB - 1.], name, ink);
            let r = [x + 170., top, 26., SUB - 1.];
            p.say(r, &count.to_string(), ink.right());
            top += SUB;
        }
        top + 6.
    }
    /// The way to the help, and above it the search.
    fn help(&self, p: &mut Paint) {
        if self.short() {
            return;
        }
        let x = self.r[0] + 3.;
        let top = self.help_top();
        let id = Id::Button(Button::Other(id::HELP));
        let key = self.g.keys.name(Bind::Help);
        if self.narrow {
            p.square([x + 6., top, 44., 44.], id, Sign::Help, false, None);
        } else {
            let knob = Knob::new(id, "Help")
                .sign(Sign::Help)
                .key(&key)
                .size(Size::Large);
            p.button_in([x, top, 201., 44.], knob);
            if self.page != CONTROLS {
                p.search([x, top - 42., 201., 34.], WIN, "Search settings");
            }
        }
    }
    /// The line at the lower edge.
    fn foot(&self, p: &mut Paint, query: &str) {
        let [x, y, w, h] = self.r;
        let bottom = y + h;
        let page = self.page;
        let searching = !query.is_empty();
        p.fill([x - 11., bottom - 31., w + 22., 1.], 0xff4f4d5b);
        let state = &p.ui.screen.windows.settings;
        let count = self.changed(page);
        let sheet = Sheet::ALL[usize::from(page)];
        let undo = self.g.settings_undo().and_then(|u| u.page) == Some(sheet);
        let (text, number, off) = if page == CONTROLS {
            if state.keys_reset {
                ("Undo reset", id::UNDO, None)
            } else {
                let off = (count == 0).then_some("Every key is as in the set.");
                ("Reset this page", id::RESET, off)
            }
        } else if searching {
            let off = Some("Clear the search to reset a page.");
            ("Reset this page", id::RESET, off)
        } else if count == 0 && undo {
            ("Undo reset", id::UNDO, None)
        } else {
            let off = (count == 0).then_some("Everything here is as at the start.");
            ("Reset this page", id::RESET, off)
        };
        let knob = Knob::new(Id::Button(Button::Other(number)), text)
            .off(off)
            .size(Size::Small);
        let mut left = p.button_left_of([x + w - 3., bottom - 23.], knob);
        let mut from = x + 3.;
        if self.short() {
            let id = Id::Button(Button::Other(id::HELP));
            p.square([from, bottom - 22., 28., 28.], id, Sign::Help, false, None);
            from += 38.;
        }
        // What the mark means, where one can be seen.
        let marked = if searching && page != CONTROLS {
            let found = order(self.g, page, query);
            let mut rows = self.table.iter();
            rows.any(|r| found.contains(&r.id) && changed(self.g, r))
        } else {
            count > 0
        };
        if marked {
            let box_ = [from, bottom - 18., 20., 20.];
            p.border(box_, 0xff77758a);
            p.c.sign(Sign::Undo, [from + 3., bottom - 15., 14., 14.], IVORY);
            from += 28.;
            let words = if page == CONTROLS {
                "Changed. Click it for the key of the set."
            } else {
                "Changed. Click it for the start value."
            };
            let room = [from, bottom - 23., left - from - 12., 30.];
            from = p.say(room, words, plain(15., LABEL)) + 16.;
        }
        let saved = "Changes are saved automatically.";
        let ink = strong(15., MINT);
        let long = p.wide(saved, ink);
        left -= 14.;
        if left - long > from {
            p.say([left - long, bottom - 23., long + 1., 30.], saved, ink);
        }
    }
}
