//! The blocks of the action bar: a slot with its power, the divider between
//! the three decks and the tray around the slots.
use super::super::{
    spot::{Id, Traits},
    tip::Cost,
};
use super::{
    Edge, Feel, Paint, Rect, Shine, faint, hue::*, inner, sign::Sign, strong, stud::Stud,
    words::Digits,
};
use std::f32::consts::TAU;

/// What a use costs, as the small mark in the upper left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Dues {
    #[default]
    Free,
    Action,
    Blood,
    Will,
    Move,
    Arrows,
}
impl Dues {
    /// The mark of a list of costs: what is scarcest comes first.
    pub fn of(costs: &[Cost]) -> Self {
        let has = |f: fn(&Cost) -> bool| costs.iter().any(f);
        if has(|c| matches!(c, Cost::Will(_))) {
            Self::Will
        } else if has(|c| matches!(c, Cost::Blood(_))) {
            Self::Blood
        } else if has(|c| matches!(c, Cost::Action(_))) {
            Self::Action
        } else {
            Self::Free
        }
    }
}

/// A move, power or thing on the bar.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Power<'t> {
    pub icon: &'t str,
    /// As printed on the key.
    pub key: &'t str,
    pub count: Option<u16>,
    pub dues: Dues,
    /// Its stronger form.
    pub plus: bool,
    /// Why it cannot be used now.
    pub off: Option<&'t str>,
    /// Being aimed, or running.
    pub on: bool,
    /// Its effect lasts: a ruby line at the foot.
    pub lasts: bool,
    /// The share of the time left while it waits for its moment.
    pub kept: Option<f32>,
    /// Not yet looked at since it was won.
    pub fresh: bool,
    /// The second half of a combined move, as a small picture.
    pub second: &'t str,
    /// Arrows shot at once, shown from two on.
    pub times: u8,
    /// Rounds until it can be used again, and how many it takes in all.
    pub rest: Option<(u8, u8)>,
    pub shine: Shine,
}

impl Paint<'_, '_> {
    /// A slot of the bar. Without an icon it is an empty one with its key.
    pub fn slot(&mut self, r: Rect, id: Id, power: &Power) -> Feel {
        let traits = if power.icon.is_empty() {
            Traits::TIP | Traits::TAKES | Traits::MENU
        } else {
            Traits::TIP | Traits::LIFT | Traits::TAKES | Traits::MENU
        };
        // Half of the gap to the next slot belongs to it: no dead strips.
        let feel = self.spot(inner(r, -2.), id, traits, power.off);
        self.power(r, power, feel);
        feel
    }
    /// Only the picture of a slot.
    pub fn power(&mut self, r: Rect, power: &Power, feel: Feel) {
        let r = self.pressed(r, feel);
        let [x, y, w, h] = r;
        let k = (w / 50.).clamp(0.6, 3.);
        let one = self.one();
        let full = !power.icon.is_empty();
        if full && power.on {
            self.fall(r, &[(0., 0xff7a2238), (1., 0xff3a0c1a)]);
        } else if full {
            self.fall(r, &[(0., 0xff24212c), (1., 0xff100e15)]);
        } else {
            self.fall(r, &[(0., 0xd015131b), (1., 0xd00b0a10)]);
        }
        self.border(inner(r, one), 0xff07060b);
        if full {
            let icon = inner(r, 3.5 * k);
            let waits = power.kept.is_some();
            if power.off.is_some() || power.shine == Shine::Taken || waits {
                self.faded(if waits { 0.6 } else { 0.36 }, |p| {
                    p.c.icon(power.icon, icon, 1.)
                });
            } else {
                self.c.icon(power.icon, icon, 1. + 0.2 * feel.hot);
            }
        }
        // What cannot be used steps back as a whole, not only its picture.
        let rim = match (full, power.off) {
            (true, None) => 0xff6f6d7e,
            (true, Some(_)) => 0xff4a4856,
            _ => 0xff3b3945,
        };
        self.border(r, rim);
        if power.shine == Shine::Taken {
            self.dashes(r, RIM);
            return;
        }
        if let Some((left, all)) = power.rest.filter(|r| r.0 > 0) {
            self.resting(r, left, all.max(left), k);
        }
        if full {
            self.dues(power.dues, [x + 2.5 * k, y + 2.5 * k], 12. * k);
            if power.plus {
                let at = [x + w - 17. * k, y, 14. * k, 18. * k];
                self.say(at, "+", strong(17. * k, 0xff9fc6ff).center().dark());
            }
        }
        let foot = [x + 4. * k, y + h - 18. * k, w - 8. * k, 17. * k];
        if !power.second.is_empty() {
            let side = 21. * k;
            let at = [x + w - side - one, y + h - side - one, side, side];
            self.fill(at, 0xd00b0a10);
            self.border(at, 0xff4a4856);
            self.c.icon(power.second, inner(at, 2. * k), 1.);
        } else if power.times > 1 {
            let ink = strong(15. * k, IVORY).dark();
            let digits = Digits::new(power.times.into());
            let long = self.wide("x", ink) + self.wide(&digits, ink);
            let at = [foot[0] + foot[2] - long, foot[1], long + 1., foot[3]];
            let x = self.say(at, "x", ink);
            self.say([x, at[1], at[0] + at[2] - x + 1., at[3]], &digits, ink);
        }
        if let Some(n) = power.count {
            let ink = strong(15. * k, if n == 0 { RED } else { IVORY });
            self.say(foot, &Digits::new(n.into()), ink.right().dark());
        }
        if !power.key.is_empty() {
            let bright = full && power.off.is_none();
            let ink = strong(14. * k, if bright { IVORY } else { 0xff8d8a9a });
            let room = foot[2] * if power.count.is_some() { 0.6 } else { 1. };
            self.say([foot[0], foot[1], room, foot[3]], power.key, ink.dark());
        }
        if power.fresh {
            let side = 10. * k;
            self.c
                .stud(Stud::New, [x + (w - side) / 2., y + 3. * k, side, side]);
        }
        if let Some(left) = power.kept {
            self.ring([x + w / 2., y + h / 2.], 19. * k, 3.5 * k, left, AMBER);
        }
        if power.lasts {
            self.border(r, 0xffd12a49);
            self.fill([x + one, y + h - 3. - one, w - 2. * one, 3.], 0xffd12a49);
        }
        if power.on {
            self.glow(r, 0xffd12a49, 0.8);
            self.around(r, 0., 2., IVORY);
            self.around(r, 2., 1., 0xffd12a49);
            // Small corners point inwards: it is being aimed.
            self.corners(inner(r, 2.), 9. * k, 2., IVORY);
        }
        if feel.hot > 0. && power.off.is_none() {
            self.around(r, 0., 1., faint(IVORY, feel.hot));
            self.border(r, faint(IVORY, feel.hot));
            self.glow(r, IVORY, 0.3 * feel.hot);
        }
        match power.shine {
            Shine::Goal => {
                self.glow(r, MINT, 0.4);
                self.around(r, 0., 1., MINT);
                self.border(r, MINT);
            }
            Shine::Now => {
                self.glow(r, MINT, 0.6);
                self.around(r, 0., 3., MINT);
                self.border(r, MINT);
            }
            _ => {}
        }
        if feel.sunk {
            self.fill(r, 0x40000000);
        }
    }
    /// The dark part turns away while the rounds pass.
    fn resting(&mut self, r: Rect, left: u8, all: u8, k: f32) {
        let area = self.c.area(r);
        let middle = [area[0] + area[2] / 2., area[1] + area[3] / 2.];
        let gone = 1. - f32::from(left) / f32::from(all.max(1));
        let f = self.c.frame();
        f.push_clip(area);
        f.slice(middle, area[2], gone * TAU, TAU, 0xc005040a);
        f.pop_clip();
        let [x, y, w, h] = r;
        let text = Digits::new(left.into());
        self.say(
            [x, y, w, h - 4. * k],
            &text,
            strong(24. * k, IVORY).center().dark(),
        );
    }
    fn dues(&mut self, dues: Dues, [x, y]: [f32; 2], side: f32) {
        match dues {
            Dues::Free => {}
            Dues::Action => self.c.stud(Stud::Action, [x, y, side, side]),
            Dues::Blood => {
                let r = [x - 1.5, y - 1., side + 3., side + 3.];
                self.c.sign(Sign::Blood, r, 0xffd12a49);
                self.c.sign(Sign::BloodRim, r, 0xffffb3c0);
            }
            Dues::Will => self.c.stud(Stud::Will, [x, y - 1., side, side + 3.]),
            Dues::Move | Dues::Arrows => {
                let sign = if dues == Dues::Move {
                    Sign::Run
                } else {
                    Sign::Arrow
                };
                let r = [x - 1., y - 1., side + 2., side + 2.];
                self.c
                    .sign(sign, [r[0] + 1., r[1] + 1., r[2], r[3]], 0xff000000);
                self.c.sign(sign, r, SILVER);
            }
        }
    }
    /// The movable line between two decks. Under the pointer it shows arrows.
    pub fn divider(&mut self, [x, y, w, h]: Rect, id: Id, open: bool) {
        let traits = if open {
            Traits::TIP | Traits::LIFT
        } else {
            Traits::TIP
        };
        self.put([x, y, w, h], id, traits);
        let feel = self.feel(id);
        let middle = x + w / 2.;
        let line = [middle - 1., y, 2., h];
        let c = super::blend(0xffa02a42, 0xffffa6b6, if open { feel.hot } else { 0. });
        self.fall(
            line,
            &[(0., faint(c, 0.)), (0.2, c), (0.8, c), (1., faint(c, 0.))],
        );
        self.c
            .stud(Stud::Garnet, [middle - 6., y + h / 2. - 6., 12., 12.]);
        if open {
            for (sign, dx) in [(Sign::Left, -13.), (Sign::Right, 13.)] {
                let at = [middle + dx - 6., y + h / 2. - 6., 12., 12.];
                self.c.sign(sign, at, super::blend(MINT, IVORY, feel.hot));
            }
        }
    }
    /// The plate below all slots. Unlocked it has a mint frame.
    pub fn tray(&mut self, r: Rect, open: bool) {
        self.panel(r);
        if open {
            self.glow(r, MINT, 0.22);
            self.around(r, 0., 2., MINT);
        }
    }
    /// The faint line between the slots and the lock.
    pub fn seam(&mut self, r: Rect) {
        let c = 0x708e8d9d;
        self.fall(
            r,
            &[(0., faint(c, 0.)), (0.14, c), (0.86, c), (1., faint(c, 0.))],
        );
    }
    /// The small "+" of a slot, a spot of its own: it opens the other forms.
    pub fn forms(&mut self, [x, y, w, _]: Rect, id: Id, off: bool) {
        let k = (w / 50.).clamp(0.6, 3.);
        let down = if off { 15. * k } else { 0. };
        let r = [x + w - 17. * k, y + down, 17. * k, 17. * k];
        let traits = Traits::TIP | Traits::MENU | Traits::OPENS | Traits::LIFT;
        self.put(r, id, traits);
        let hot = self.feel(id).hot;
        if hot > 0. {
            self.fill(r, faint(0xff34507e, hot));
            self.border(r, faint(0xff9fc6ff, hot));
            let ink = strong(17. * k, IVORY).center().dark();
            self.say([r[0], y + down, 14. * k, 18. * k], "+", ink);
        }
    }
    /// A deck goes on past this slot, to its left or right.
    pub fn onward(&mut self, [x, y, w, h]: Rect, right: bool) {
        let (way, edge) = if right { (1., x + w) } else { (-1., x) };
        let middle = y + h / 2.;
        let tip = |c: &Self, by: f32| {
            let from = edge - way * (2. + by);
            [
                c.c.at(from, middle - 6. - 1.5 * by),
                c.c.at(from + way * (7. + 2.5 * by), middle),
                c.c.at(from, middle + 6. + 1.5 * by),
            ]
        };
        for (by, c) in [(1., NIGHT), (0., 0xffff5a6e)] {
            let points = tip(self, by);
            self.c.frame().polygon(&points, c);
        }
    }
    /// The round lock: closed in dark stone, open in mint.
    pub fn bolt(&mut self, [x, y, w, h]: Rect, id: Id, open: bool) -> Feel {
        let feel = self.spot([x, y, w, h], id, Traits::TIP, None);
        let middle = [
            x + w / 2.,
            y + h / 2. + if feel.sunk { self.one() } else { 0. },
        ];
        let (ground, line, sign) = if open {
            ([0xff245651, 0xff0f2524], MINT, Sign::LockOpen)
        } else {
            let edge = Edge {
                hot: feel.hot,
                sunk: feel.sunk,
                ..Edge::default()
            };
            (edge.ground(), edge.text(), Sign::Lock)
        };
        self.disc(middle, w / 2., ground, feel.hot);
        let side = w * 0.54;
        let at = [middle[0] - side / 2., middle[1] - side / 2., side, side];
        self.c.sign(sign, at, line);
        feel
    }
    /// A page of the bar. The open one has a ruby line where it meets the bar.
    pub fn bar_page(&mut self, r: Rect, id: Id, text: &str, on: bool) -> Feel {
        let feel = self.spot(r, id, Traits::TIP, None);
        let r = self.pressed(r, feel);
        let edge = Edge {
            hot: feel.hot,
            sunk: feel.sunk,
            on,
            off: false,
        };
        self.slab(r, edge);
        if on {
            let one = self.one();
            let line = [r[0] + one, r[1] + one, r[2] - 2. * one, 3.];
            self.run(
                line,
                &[(0., 0xff6d1426), (0.5, 0xffd12a49), (1., 0xff6d1426)],
            );
        }
        let ink = strong(16., if on { IVORY } else { edge.text() }).center();
        self.say([r[0] + 4., r[1], r[2] - 8., r[3]], text, ink);
        feel
    }
    /// The room the name of a filter needs with its cross.
    #[cfg(test)]
    pub fn bar_plate_wide(&self, text: &str) -> f32 {
        self.wide(text, strong(15., IVORY)) + 26.
    }
    /// The name of what the bar is filtered by. A click takes it off.
    pub fn bar_plate(&mut self, r: Rect, id: Id, text: &str) -> Feel {
        let feel = self.bar_page(r, id, "", true);
        let [x, y, w, h] = self.pressed(r, feel);
        let close = [x + w - 18., y + (h - 14.) / 2., 14., 14.];
        self.say([x + 6., y, w - 26., h], text, strong(15., IVORY));
        self.c.sign(Sign::Close, close, IVORY);
        feel
    }
    /// What a use costs, as signs with their numbers: "2 actions, 3.5 m".
    /// `short` holds what is missing and is shown in red with a line below.
    pub fn costs(&mut self, [x, y]: [f32; 2], high: f32, costs: &[Cost], short: bool) -> f32 {
        let ink = strong(high * 0.9, if short { RED } else { IVORY });
        let small = strong(high * 0.75, LABEL);
        let from = x;
        let mut x = x;
        let gap = high * 0.22;
        for cost in costs {
            if x > from {
                x += high * 0.6;
            }
            let at = [x, y, high, high];
            match *cost {
                Cost::Action(n) => {
                    for k in 0..n.min(4) {
                        let side = high * 0.86;
                        let step = f32::from(k) * high * 0.8;
                        let r = [x + step, y + (high - side) / 2., side, side];
                        self.c.stud(Stud::Action, r);
                    }
                    x += high * (0.86 + 0.8 * f32::from(n.clamp(1, 4) - 1));
                }
                Cost::Move(m) => {
                    self.c.sign(Sign::Run, at, LABEL);
                    let tenths = (m.max(0.) * 10.).round() as u32;
                    let whole = Digits::new(tenths / 10);
                    x = self.say([x + high + gap, y, 90., high], &whole, ink);
                    if !tenths.is_multiple_of(10) {
                        x = self.say([x, y, 20., high], ".", ink);
                        x = self.say([x, y, 40., high], &Digits::new(tenths % 10), ink);
                    }
                    x = self.say([x + gap, y, 40., high], "m", small);
                }
                Cost::Blood(n) => {
                    self.c.sign(Sign::BloodRim, at, 0xffffb3c0);
                    self.c.sign(Sign::Blood, at, 0xffd12a49);
                    x = self.say([x + high + gap, y, 60., high], &Digits::new(n.into()), ink);
                }
                Cost::Will(n) => {
                    for k in 0..n.min(5) {
                        let step = f32::from(k) * high * 0.72;
                        let r = [x + step, y + high * 0.05, high * 0.6, high * 0.9];
                        self.c.stud(Stud::Will, r);
                    }
                    x += high * (0.6 + 0.72 * f32::from(n.clamp(1, 5) - 1));
                }
                Cost::Arrows(n) => {
                    self.c.sign(Sign::Arrow, at, SILVER);
                    x = self.say([x + high + gap, y, 60., high], &Digits::new(n.into()), ink);
                }
            }
        }
        if short && x > from {
            self.fill([from, y + high + 1., x - from, 1.], RED);
        }
        x
    }
}
