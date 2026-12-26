//! The tooltip: what a thing is, what it does, and how it compares.
use super::super::super::canvas::Scope;
use super::super::{
    spot::{Id, Point, Rect, Spot, Surface, meet},
    tip::{self, Row, Tip, Tone},
    window::Win,
};
use super::{Digits, Ink, Paint, hue::*, lean, plain, sign::Sign, strong, stud::Stud};

const WIDE: f32 = 310.;
/// The worn piece beside it.
const TWIN: f32 = 290.;
const PAD: [f32; 2] = [17., 15.];
const ICON: f32 = 50.;

impl Paint<'_, '_> {
    /// Draws a tooltip beside its spot, with the worn twin next to it. `spot`
    /// is in units, and so are the places it should leave `free`. Returns the
    /// box around both.
    pub fn tip(&mut self, tip: &Tip, spot: Rect, free: &[Rect], by: f32) -> Rect {
        let area = self.c.room();
        let mut size = |tip, wide, worn| self.tip_sheet([0., 0.], wide, tip, [worn, false]);
        let twin = tip.twin.as_deref().map_or(0., |t| size(t, TWIN, true));
        let high = [size(tip, WIDE, false), twin];
        // The longest one still fits on a small screen, in smaller letters.
        let k = (area[1] / high[0].max(high[1])).clamp(0.6, 1.);
        if k < 1. {
            let scope = Scope {
                unit: Some(self.c.unit() * k),
                ..Scope::default()
            };
            let small = |r: Rect| r.map(|v| v / k);
            let free: Vec<_> = free.iter().map(|r| small(*r)).collect();
            let r = self.within(scope, |p| p.tip_placed(tip, high, small(spot), &free, by));
            return r.map(|v| v * k);
        }
        self.tip_placed(tip, high, spot, free, by)
    }
    /// The things of the character window keep their grid free: the tooltip
    /// stands at the right of the window if there is room, and goes without
    /// its twin if there is only room for one. `spot` is in real pixels; what
    /// comes back is the window in units, at the best height.
    pub(super) fn beside_window(
        &mut self,
        tip: &mut Tip,
        spot: Rect,
        free: &[Rect],
    ) -> Option<Rect> {
        let on = Surface::Win(Win::Character);
        let thing =
            |s: &&Spot| s.on == on && s.rect == spot && matches!(s.id, Id::Cell(..) | Id::Worn(..));
        let found = self.ui.spots.iter().any(|s| thing(&s));
        let spot = self.ui.unit.design_rect(spot);
        if !found {
            return None;
        }
        let area = self.c.room();
        let [x, _, w, _] = self.ui.windows.place(Win::Character);
        let left = x + w + tip::GAP;
        if left + WIDE > area[0] {
            return None;
        }
        let both = WIDE + tip::GAP + TWIN;
        tip.twin.take_if(|_| left + both > area[0]);
        let wide = if tip.twin.is_some() { both } else { WIDE };
        let mut high = self.tip_sheet([0., 0.], WIDE, tip, [false, false]);
        if let Some(t) = tip.twin.as_deref() {
            high = high.max(self.tip_sheet([0., 0.], TWIN, t, [true, false]));
        }
        // Level with the thing, else below or above what should stay free, or
        // where it covers the least of it.
        let last = (area[1] - high).max(0.);
        let below = free.iter().map(|f| f[1] + f[3] + tip::GAP);
        let above = free.iter().map(|f| f[1] - tip::GAP - high);
        let covers = |y: f32| {
            let r = [left, y, wide, high];
            let part = free.iter().map(|f| meet(*f, r));
            part.map(|m| m[2].max(0.) * m[3].max(0.)).sum::<f32>()
        };
        let all = [spot[1]].into_iter().chain(below).chain(above);
        let all = all.map(|y| y.clamp(0., last));
        let y = all.min_by(|a, b| covers(*a).total_cmp(&covers(*b)))?;
        Some([x, y, w, spot[3]])
    }
    fn tip_placed(
        &mut self,
        tip: &Tip,
        high: [f32; 2],
        spot: Rect,
        free: &[Rect],
        by: f32,
    ) -> Rect {
        let area = self.c.room();
        let first = [WIDE, high[0]];
        let (at, twin) = match tip.twin.as_deref() {
            Some(t) => {
                let second = [TWIN, high[1]];
                let (a, b) = tip::place_pair(spot, first, second, area, free);
                (a, Some((t, b)))
            }
            None => (tip::place(spot, first, area, free), None),
        };
        self.faded(by, |p| {
            p.tip_sheet(at, WIDE, tip, [false, true]);
            if let Some((t, at)) = twin {
                p.tip_sheet(at, TWIN, t, [true, true]);
            }
        });
        let [x, y] = at;
        let Some((_, [tx, ty])) = twin else {
            return [x, y, first[0], first[1]];
        };
        let (left, up) = (x.min(tx), y.min(ty));
        let right = (x + first[0]).max(tx + TWIN);
        let low = (y + first[1]).max(ty + high[1]);
        [left, up, right - left, low - up]
    }
    /// A tooltip that stays, as the body of its window. Returns its height.
    pub fn tip_body(&mut self, at: [f32; 3], tip: &Tip) -> f32 {
        self.tip_rows(at, tip, [false, true])
    }
    /// Its height; drawn only if asked for.
    fn tip_sheet(&mut self, [x, y]: Point, wide: f32, tip: &Tip, [worn, draw]: [bool; 2]) -> f32 {
        let room = [x + PAD[0], y + PAD[1], wide - 2. * PAD[0]];
        let high = (self.tip_rows(room, tip, [worn, false]) + 2. * PAD[1]).ceil();
        if draw {
            self.sheet([x, y, wide, high]);
            self.tip_rows(room, tip, [worn, true]);
        }
        high
    }
    /// The content of a tooltip; its height is the same whether drawn or not.
    fn tip_rows(&mut self, [x, y, w]: [f32; 3], tip: &Tip, [worn, draw]: [bool; 2]) -> f32 {
        let name = strong(20., tip.tone.color());
        let quiet = strong(15., LABEL);
        let mut at = y;
        let place = match tip.place.as_str() {
            "" if worn => "Equipped",
            place => place,
        };
        if !place.is_empty() {
            if draw {
                let from = if worn { 22. } else { 0. };
                if worn {
                    self.garnet(x + 8., at + 8., 7.);
                }
                self.say([x + from, at - 2., w - from, 20.], place, quiet);
            }
            at += 27.;
        }
        let from = tip.icon.map_or(0., |_| ICON + 12.);
        let room = w - from;
        let title = self.tall(&tip.title, room, name);
        let kind = if tip.kind.is_empty() {
            0.
        } else {
            self.tall(&tip.kind, room, quiet) + 2.
        };
        let words = title + kind;
        let head = if tip.icon.is_some() {
            words.max(ICON)
        } else {
            words
        };
        if draw {
            if let Some(icon) = tip.icon {
                self.c.icon(icon, [x, at, ICON, ICON], 1.);
            }
            let top = at + (head - words) / 2.;
            self.lines([x + from, top, room], &tip.title, 9, name);
            self.lines([x + from, top + title + 2., room], &tip.kind, 9, quiet);
        }
        at += head;
        // Never two lines without words between them.
        let mut lined = false;
        let mut n = 0;
        let keys = |r: &Row| matches!(r, Row::Key(..));
        while let Some(row) = tip.rows.get(n) {
            match row {
                Row::Key(..) => {}
                Row::Big(..) => {
                    let big = |r: &Row| matches!(r, Row::Big(..));
                    let more = tip.rows[n..].iter().take_while(|r| big(r)).count();
                    at += self.bigs([x, at, w], &tip.rows[n..n + more], draw);
                    n += more;
                    lined = true;
                    continue;
                }
                Row::Rule => {
                    let after = |r: &Row| !matches!(r, Row::Key(..) | Row::Rule);
                    if !lined && tip.rows[n..].iter().any(after) {
                        at += 9.;
                        if draw {
                            self.hair_line(x, at, w);
                        }
                        lined = true;
                    }
                }
                _ => {
                    at += self.tip_row([x, at, w], row, draw);
                    lined = false;
                }
            }
            n += 1;
        }
        if !tip.foot.is_empty() || tip.price.is_some() {
            at += self.tip_line([x, at, w], lined, draw);
            if draw {
                self.tip_foot([x, at, w], tip);
            }
            at += 20.;
            lined = false;
        }
        if tip.rows.iter().any(keys) {
            at += self.tip_line([x, at, w], lined, draw) + 2.;
            let (mut left, high) = (x, 24.);
            for row in &tip.rows {
                let Row::Key(key, does) = row else { continue };
                let need = self.cap_wide(key) + 8. + self.wide(does, quiet);
                if left > x && left + need > x + w {
                    (left, at) = (x, at + high + 6.);
                }
                if draw {
                    let end = left + self.cap(left, at + high / 2., key) + 8.;
                    self.say([end, at, x + w - end, high], does, quiet);
                }
                left += need + 16.;
            }
            at += high;
        }
        at - y
    }
    /// The line before the lower edge. Returns the way to what follows.
    fn tip_line(&mut self, [x, y, w]: [f32; 3], lined: bool, draw: bool) -> f32 {
        if lined {
            return 7.;
        }
        if draw {
            self.hair_line(x, y + 9., w);
        }
        16.
    }
    fn tip_foot(&mut self, [x, y, w]: [f32; 3], tip: &Tip) {
        let quiet = strong(15., LABEL);
        let mut right = x + w;
        if let Some(coins) = tip.price {
            let (text, ink) = (Digits::new(coins), strong(17., IVORY));
            let long = self.wide(&text, ink);
            self.say([right - long - 0.5, y, long + 1., 20.], &text, ink);
            let coin = [right - long - 22., y + 2.5, 15., 15.];
            self.c.stud(Stud::Coin, coin);
            right = coin[0] - 12.;
        }
        self.say([x, y, (right - x).max(0.), 20.], &tip.foot, quiet);
    }
    /// The large numbers side by side between two lines.
    fn bigs(&mut self, [x, y, w]: [f32; 3], rows: &[Row], draw: bool) -> f32 {
        const HIGH: f32 = 33.;
        let (big, small) = (strong(28., IVORY), strong(15., LABEL));
        if draw {
            self.hair_line(x, y + 10., w);
        }
        let (mut left, mut at) = (x, y + 17.);
        for row in rows {
            let Row::Big(value, unit, label) = row else {
                continue;
            };
            let words: [(&str, Ink); 4] = [
                (value, big),
                (if unit.is_empty() { "" } else { " " }, small),
                (unit, small),
                (" ", small),
            ];
            let front = words.iter().map(|(s, i)| self.wide(s, *i)).sum::<f32>();
            let need = front + self.wide(label, small);
            if left > x && left + need > x + w {
                (left, at) = (x, at + HIGH);
            }
            if draw {
                let room = [left, at, x + w - left, HIGH];
                let all = [words[0], words[1], words[2], words[3], (label, small)];
                self.mixed(room, &all);
            }
            left += need + 18.;
        }
        at += HIGH + 6.;
        if draw {
            self.hair_line(x, at, w);
        }
        at + 1. - y
    }
    fn part_lines(&mut self, at: [f32; 3], s: &str, ink: Ink, draw: bool) -> f32 {
        if draw {
            self.lines(at, s, 40, ink)
        } else {
            self.tall(s, at[2], ink)
        }
    }
    fn tip_row(&mut self, [x, y, w]: [f32; 3], row: &Row, draw: bool) -> f32 {
        let text = plain(16., SILVER);
        let line = self.lead(text);
        match row {
            // These three are drawn by the whole.
            Row::Big(..) | Row::Rule | Row::Key(..) => 0.,
            Row::Text(s) => 7. + self.part_lines([x, y + 7., w], s, text, draw),
            Row::Compare {
                label,
                now,
                then,
                better,
            } => {
                if draw {
                    let at = [x, y + 4., w, line];
                    self.compare(at, label, now, then, *better);
                }
                line + 4.
            }
            Row::Reason(s) => {
                let ink = strong(16., RED);
                if draw {
                    let side = 17.;
                    self.c.sign(
                        Sign::Lock,
                        [x, y + 8. + (line - side) / 2., side, side],
                        RED,
                    );
                }
                8. + self.part_lines([x + 25., y + 8., w - 25.], s, ink, draw)
            }
            Row::Lore(s) => 10. + self.part_lines([x, y + 10., w], s, lean(16., 0xffb7b4c3), draw),
            Row::Cost(costs) => {
                if draw {
                    self.costs([x, y + 9.], 20., costs, false);
                }
                31.
            }
        }
    }
    /// A name, what it is now and what it would be, with arrow and colour.
    pub fn compare(&mut self, r: Rect, label: &str, now: &str, then: &str, better: Option<bool>) {
        let [x, y, w, h] = r;
        let (tint, sign) = match better {
            Some(true) => (MINT, Sign::Rise),
            Some(false) => (RED, Sign::Fall),
            None => (IVORY, Sign::Right),
        };
        let (old, new) = (plain(16., SILVER), strong(16., tint));
        let mut right = x + w;
        let long = self.wide(then, new).min(w * 0.35);
        self.say([right - long - 0.5, y, long + 1., h], then, new);
        right -= long + 7.;
        if !now.is_empty() && now != then {
            let tint = if better.is_some() { tint } else { 0xff9d9aaa };
            let at = [right - 16., y + (h - 16.) / 2., 16., 16.];
            self.c.sign(sign, at, tint);
            right -= 23.;
            let long = self.wide(now, old).min(w * 0.3);
            self.say([right - long - 0.5, y, long + 1., h], now, old);
            right -= long + 8.;
        }
        self.say([x, y, (right - x).max(0.), h], label, old);
    }
}
/// The tooltip of a block that only has a reason.
pub(in crate::gate) fn reason(why: &str) -> Tip {
    Tip {
        title: "Not possible now".into(),
        tone: Tone::Plain,
        rows: vec![Row::Reason(why.to_owned())],
        ..Tip::default()
    }
}
