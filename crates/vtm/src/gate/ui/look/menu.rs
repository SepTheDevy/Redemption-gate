//! The menu at the pointer and its submenu.
use super::super::{
    menu::{HEAD, Line, Menu, PAD},
    spot::Rect,
};
use super::{Paint, blend, hue::*, plain, sign::Sign, strong};

/// The column of the signs and faces.
const SIDE: f32 = 24.;
const LEFT: f32 = 8.;
const RIGHT: f32 = 11.;
const LEAST: f32 = 200.;
const MOST: f32 = 720.;

fn signed(rows: &[Line]) -> bool {
    let any = |l: &Line| l.icon.is_some() || l.sign.is_some() || l.who.is_some() || l.strong;
    rows.iter().any(any)
}

impl Paint<'_, '_> {
    /// Draws the open menu and registers its rows. It measures its words, so
    /// that the box fits them.
    pub(super) fn menu(&mut self) {
        let Some(mut menu) = self.ui.menu.take() else {
            return;
        };
        let head = if menu.title.is_empty() {
            0.
        } else {
            let icons = menu.icons.len().min(3) as f32 * 15.;
            let icons = if icons > 0. { icons + 22. } else { 0. };
            let note = self.wide(&menu.note, strong(15., LABEL));
            icons + self.wide(&menu.title, strong(17., IVORY)) + note + 60.
        };
        menu.wide[0] = self.menu_wide(&menu.rows, head);
        let subs = menu.rows.iter().filter(|r| !r.sub.is_empty());
        menu.wide[1] = subs.map(|r| self.menu_wide(&r.sub, 0.)).fold(0., f32::max);
        let area = self.c.room();
        let main = menu.frame(area);
        self.menu_sheet(&menu, 0, main, area);
        if let Some(sub) = menu.sub_frame(area) {
            self.menu_sheet(&menu, 1, sub, area);
        }
        menu.spots(area, self.spots);
        self.ui.menu = Some(menu);
    }
    fn menu_wide(&self, rows: &[Line], head: f32) -> f32 {
        let column = if signed(rows) { SIDE + 9. } else { 6. };
        let one = |l: &Line| {
            let mut w = LEFT + column + RIGHT + self.wide(&l.text, strong(16., IVORY));
            if let Some(why) = &l.off {
                w += 26. + self.wide(why, plain(15., LABEL));
            } else if !l.note.is_empty() {
                w += 26. + self.wide(&l.note, strong(15., LABEL));
            }
            if !l.key.is_empty() {
                w += 22. + self.cap_wide(&l.key);
            }
            w + if l.sub.is_empty() { 0. } else { 24. }
        };
        let most = rows.iter().map(one).fold(head, f32::max);
        (most + 2. * PAD).clamp(LEAST, MOST).ceil()
    }
    fn menu_sheet(&mut self, menu: &Menu, depth: u8, r: Rect, area: [f32; 2]) {
        self.sheet(r);
        if depth == 0 && !menu.title.is_empty() {
            self.menu_head(menu, r);
        }
        let hot = match (depth, menu.sub) {
            (0, _) => menu.hot,
            (_, sub) => sub.flatten(),
        };
        let lines = menu.lines(depth);
        let column = if signed(lines) { SIDE + 9. } else { 6. };
        for (n, line) in (0u8..).zip(lines) {
            let Some(row) = menu.row(depth, n, area) else {
                continue;
            };
            if line.gap {
                self.rule(row[0] + 6., row[1] - 5., row[2] - 12.);
            }
            self.menu_row(row, line, column, hot == Some(n));
        }
    }
    fn menu_head(&mut self, menu: &Menu, r: Rect) {
        let [x, y, w, _] = r;
        let row = HEAD - 4.;
        let mut from = x + PAD + 14.;
        for icon in menu.icons.iter().take(3) {
            self.c
                .icon(icon, [from, y + 6. + (row - 30.) / 2., 30., 30.], 1.);
            from += 15.;
        }
        if !menu.icons.is_empty() {
            from += 26.;
        }
        let quiet = strong(15., LABEL);
        let mut right = x + w - PAD - RIGHT;
        if !menu.note.is_empty() {
            let long = self.wide(&menu.note, quiet);
            self.say(
                [right - long - 0.5, y + 5., long + 1., row],
                &menu.note,
                quiet,
            );
            right -= long + 16.;
        }
        let ink = strong(17., IVORY);
        self.say(
            [from, y + 5., (right - from).max(0.), row],
            &menu.title,
            ink,
        );
        self.rule(x + PAD + 4., y + HEAD + 2., w - 2. * PAD - 8.);
    }
    fn menu_row(&mut self, r: Rect, line: &Line, column: f32, hot: bool) {
        let off = line.off.is_some();
        let [x, y, w, h] = r;
        if hot {
            let (a, b) = if off {
                (0xff2b2834, 0xff1b1922)
            } else {
                (0xff782a41, 0xff47162a)
            };
            self.run(r, &[(0., a), (1., b)]);
            self.border(r, if off { RIM } else { IVORY });
        }
        let ink = match (off, hot || line.strong) {
            (true, _) => OFF,
            (_, true) => IVORY,
            _ => SILVER,
        };
        let at = [x + LEFT, y + (h - SIDE) / 2., SIDE, SIDE];
        let sign = [at[0] + 2., at[1] + 2., 20., 20.];
        if let Some(who) = line.who {
            let px = self.c.area(at).map(|v| v.round() as i32);
            if !self.c.bust(who, px, off) {
                self.c.sign(Sign::Person, sign, 0xff77758a);
            }
            self.border(at, if hot { IVORY } else { RIM });
        } else if let Some(icon) = line.icon {
            let r = super::inner(at, -2.);
            self.faded(if off { 0.45 } else { 1. }, |p| p.c.icon(icon, r, 1.));
        } else if let Some(what) = line.sign {
            let tint = match (off, hot) {
                (true, _) => 0xff77758a,
                (_, true) => IVORY,
                _ => LABEL,
            };
            self.c.sign(what, sign, tint);
        } else if line.strong {
            // What a double-click does has a garnet in front.
            self.garnet(x + LEFT + SIDE / 2., y + h / 2., 5.);
        }
        let mut right = x + w - RIGHT;
        if !line.sub.is_empty() {
            let c = blend(LABEL, IVORY, if hot { 1. } else { 0. });
            let at = [right - 14., y + (h - 16.) / 2., 16., 16.];
            self.c.sign(Sign::Right, at, c);
            right -= 24.;
        }
        if !line.key.is_empty() {
            let long = self.cap_wide(&line.key);
            self.cap(right - long, y + h / 2., &line.key);
            right -= long + 12.;
        }
        let from = x + LEFT + column;
        let style = if line.strong {
            strong(16., ink)
        } else {
            plain(16., ink)
        };
        let end = self.say([from, y, right - from, h], &line.text, style);
        let (words, ink) = match &line.off {
            Some(why) => (why, plain(15., 0xffb9b6c6)),
            None => (&line.note, strong(15., if hot { IVORY } else { LABEL })),
        };
        let room = right - end - 14.;
        if !words.is_empty() && room > 30. {
            self.say([end + 14., y, room, h], words, ink.right());
        }
    }
}
