//! Everything that is pressed: buttons, tabs, round and square ones, key caps.
use super::super::spot::{Id, Traits};
use super::{
    Edge, Feel, Ink, Paint, Rect, hue::*, inner, plain, sign::Sign, strong, stud::Stud, title,
};

/// How a round mark with a numeral stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::gate) struct Medal<'a> {
    pub on: bool,
    /// There is nothing behind it, or not everything.
    pub dim: bool,
    /// Why it does nothing now.
    pub off: Option<&'a str>,
}

/// The three heights of a button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Size {
    Small,
    #[default]
    Middle,
    Large,
}
impl Size {
    pub fn high(self) -> f32 {
        match self {
            Self::Small => 30.,
            Self::Middle => 36.,
            Self::Large => 44.,
        }
    }
    fn side(self) -> f32 {
        match self {
            Self::Small => 11.,
            Self::Middle => 16.,
            Self::Large => 20.,
        }
    }
    fn ink(self) -> Ink {
        strong(if self == Self::Large { 18. } else { 16. }, SILVER)
    }
}

/// A button with words. `Button::new(id, "Sell").main().key("Space")`.
#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Button<'t> {
    pub id: Id,
    pub text: &'t str,
    pub key: &'t str,
    pub sign: Option<Sign>,
    pub size: Size,
    /// The answer that Enter gives, or the one chosen of several.
    pub on: bool,
    /// Why it is not possible now.
    pub off: Option<&'t str>,
    /// Kept: it runs as soon as it can.
    pub wait: bool,
    /// Opens a list below.
    pub list: bool,
}
impl<'t> Button<'t> {
    pub fn new(id: Id, text: &'t str) -> Self {
        Self {
            id,
            text,
            key: "",
            sign: None,
            size: Size::Middle,
            on: false,
            off: None,
            wait: false,
            list: false,
        }
    }
    pub fn key(self, key: &'t str) -> Self {
        Self { key, ..self }
    }
    pub fn sign(self, sign: Sign) -> Self {
        Self {
            sign: Some(sign),
            ..self
        }
    }
    pub fn size(self, size: Size) -> Self {
        Self { size, ..self }
    }
    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }
    pub fn main(self) -> Self {
        self.on(true)
    }
    pub fn off(self, off: Option<&'t str>) -> Self {
        Self { off, ..self }
    }
    pub fn wait(self, wait: bool) -> Self {
        Self { wait, ..self }
    }
    pub fn list(self) -> Self {
        Self { list: true, ..self }
    }
}

/// One page of a window or a filter with words.
#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Tab<'t> {
    pub id: Id,
    pub text: &'t str,
    pub key: &'t str,
    pub on: bool,
}

const GAP: f32 = 9.;
const SIGN: f32 = 20.;

impl Paint<'_, '_> {
    /// The plate of a key: "I", "Shift K". Returns its width.
    pub fn cap(&mut self, x: f32, middle: f32, key: &str) -> f32 {
        let w = self.cap_wide(key);
        let h = 22.;
        let r = [x, middle - h / 2., w, h];
        let (area, one, u) = (self.c.area(r), self.c.hair(), self.c.unit());
        let round = 3.5 * u;
        let f = self.c.frame();
        f.rounded_gradient(
            area,
            round,
            [0xff34313f, 0xff34313f, 0xff191721, 0xff191721],
            one,
            0xff77758a,
        );
        let foot = [
            area[0] + round,
            area[1] + area[3] - 2. * one,
            area[2] - 2. * round,
            one,
        ];
        f.rect(foot, 0xff77758a);
        self.say(
            [r[0] + 3., r[1], w - 6., h - 1.],
            key,
            strong(14., LABEL).center(),
        );
        w
    }
    pub fn cap_wide(&self, key: &str) -> f32 {
        (self.wide(key, strong(14., LABEL)) + 13.).max(22.).ceil()
    }

    /// The width a button needs for its words.
    pub fn button_wide(&self, b: &Button) -> f32 {
        let mut w = 2. * b.size.side() + self.wide(b.text, b.size.ink());
        for more in [
            b.sign.map(|_| SIGN),
            b.wait.then_some(SIGN),
            b.list.then_some(16.),
            (!b.key.is_empty()).then(|| self.cap_wide(b.key)),
        ]
        .into_iter()
        .flatten()
        {
            w += more + if b.text.is_empty() { 0. } else { GAP };
        }
        w.ceil().max(b.size.high())
    }
    /// A button as wide as its words. Returns the first unit behind it.
    pub fn button(&mut self, [x, y]: [f32; 2], b: Button) -> f32 {
        let w = self.button_wide(&b);
        self.button_in([x, y, w, b.size.high()], b);
        x + w
    }
    /// A button that ends at `x`. Returns where it starts.
    pub fn button_left_of(&mut self, [x, y]: [f32; 2], b: Button) -> f32 {
        let w = self.button_wide(&b);
        self.button_in([x - w, y, w, b.size.high()], b);
        x - w
    }
    /// A button in a given box, its words in the middle.
    pub fn button_in(&mut self, r: Rect, b: Button) -> Feel {
        let feel = self.spot(r, b.id, Traits::TIP, b.off);
        let edge = Edge {
            hot: if b.off.is_some() { 0. } else { feel.hot },
            sunk: feel.sunk,
            on: b.on,
            off: b.off.is_some(),
        };
        let r = self.pressed(r, feel);
        self.slab(r, edge);
        let ink = b.size.ink().color(edge.text());
        let key = if b.key.is_empty() {
            0.
        } else {
            self.cap_wide(b.key) + GAP
        };
        let signs = f32::from(u8::from(b.sign.is_some()) + u8::from(b.wait)) * (SIGN + GAP);
        let list = if b.list { 16. + GAP } else { 0. };
        let room = r[2] - 2. * b.size.side() - key - signs - list;
        let long = self.wide(b.text, ink).min(room.max(0.));
        let all = long + key + signs + list - if b.text.is_empty() { GAP } else { 0. };
        let (mut x, middle) = (r[0] + (r[2] - all) / 2., r[1] + r[3] / 2.);
        for sign in [b.sign, b.wait.then_some(Sign::Clock)]
            .into_iter()
            .flatten()
        {
            let tint = if sign == Sign::Clock && b.wait {
                AMBER
            } else {
                edge.text()
            };
            self.c.sign(sign, [x, middle - SIGN / 2., SIGN, SIGN], tint);
            x += SIGN + GAP;
        }
        if !b.text.is_empty() {
            self.say([x, r[1], long + 1., r[3]], b.text, ink);
            x += long + GAP;
        }
        if b.list {
            self.c
                .sign(Sign::Down, [x, middle - 8., 16., 16.], edge.text());
            x += 16. + GAP;
        }
        if !b.key.is_empty() {
            self.cap(x, middle, b.key);
        }
        feel
    }
    /// A pressed block goes down by one pixel.
    pub(super) fn pressed(&self, r: Rect, feel: Feel) -> Rect {
        let down = if feel.sunk { self.one() } else { 0. };
        [r[0], r[1] + down, r[2], r[3]]
    }

    /// A box with a sign: filters, small tools. The chosen one has a ruby line.
    pub fn square(&mut self, r: Rect, id: Id, sign: Sign, on: bool, off: Option<&str>) -> Feel {
        let feel = self.mark_ground(r, id, on, off);
        let r = self.pressed(r, feel);
        let side = (r[3] * 0.62).min(r[2] * 0.8).round();
        let at = [
            r[0] + (r[2] - side) / 2.,
            r[1] + (r[3] - side) / 2.,
            side,
            side,
        ];
        let tint = Self::tint(feel, on, off.is_some());
        self.c.sign(sign, at, tint);
        feel
    }
    /// The same with a word.
    pub fn choice(&mut self, r: Rect, id: Id, text: &str, on: bool, off: Option<&str>) -> Feel {
        let feel = self.mark_ground(r, id, on, off);
        let r = self.pressed(r, feel);
        let tint = Self::tint(feel, on, off.is_some());
        self.say(
            [r[0] + 4., r[1], r[2] - 8., r[3]],
            text,
            strong(16., tint).center(),
        );
        feel
    }
    fn mark_ground(&mut self, r: Rect, id: Id, on: bool, off: Option<&str>) -> Feel {
        let feel = self.spot(r, id, Traits::TIP, off);
        let r = self.pressed(r, feel);
        self.slab(
            r,
            Edge {
                hot: if off.is_some() { 0. } else { feel.hot },
                sunk: feel.sunk,
                on,
                off: off.is_some(),
            },
        );
        if on {
            let one = self.one();
            self.fill(
                [r[0] + one, r[1] + r[3] - 3. - one, r[2] - 2. * one, 3.],
                0xffd12a49,
            );
        }
        feel
    }
    /// The cross of a window.
    pub(super) fn cross(&mut self, r: Rect, id: Id) {
        let feel = self.spot(r, id, Traits::TIP, None);
        let r = self.pressed(r, feel);
        let edge = Edge {
            hot: feel.hot,
            sunk: feel.sunk,
            ..Edge::default()
        };
        self.slab(r, edge);
        self.border(
            r,
            if feel.hot > 0. {
                edge.line()
            } else {
                0xff77758a
            },
        );
        let side = r[2] * 0.56;
        let at = [
            r[0] + (r[2] - side) / 2.,
            r[1] + (r[3] - side) / 2.,
            side,
            side,
        ];
        self.c.sign(Sign::Close, at, edge.text());
    }

    /// A round button in a silver ring, around a point. The hit area is a box.
    #[allow(clippy::too_many_arguments)]
    pub fn round(
        &mut self,
        [x, y]: [f32; 2],
        wide: f32,
        id: Id,
        sign: Sign,
        on: bool,
        off: Option<&str>,
    ) -> Feel {
        let half = wide / 2.;
        let hit = half.max(15.);
        let feel = self.spot([x - hit, y - hit, 2. * hit, 2. * hit], id, Traits::TIP, off);
        let hot = if off.is_some() { 0. } else { feel.hot };
        let y = if feel.sunk { y + self.one() } else { y };
        let edge = Edge {
            hot,
            sunk: feel.sunk,
            on,
            off: off.is_some(),
        };
        self.disc(
            [x, y],
            half,
            edge.ground(),
            hot.max(if on { 0.6 } else { 0. }),
        );
        let side = wide * 0.54;
        self.c.sign(
            sign,
            [x - side / 2., y - side / 2., side, side],
            edge.text(),
        );
        feel
    }
    /// A round button with a numeral. The right button of the mouse opens more.
    pub fn medal(&mut self, [x, y]: [f32; 2], wide: f32, id: Id, word: &str, m: Medal) -> Feel {
        let half = wide / 2.;
        let hit = half.max(15.);
        let area = [x - hit, y - hit, 2. * hit, 2. * hit];
        let feel = self.spot(area, id, Traits::TIP | Traits::MENU, m.off);
        let hot = if m.off.is_some() { 0. } else { feel.hot };
        let y = if feel.sunk { y + self.one() } else { y };
        let edge = Edge {
            hot,
            sunk: feel.sunk,
            on: m.on,
            off: m.off.is_some() && !m.on,
        };
        let light = hot.max(if m.on { 0.6 } else { 0. });
        self.disc([x, y], half, edge.ground(), light);
        if m.on {
            self.garnet(x, y + half - 1., (wide * 0.13).max(4.));
        }
        let tint = match m {
            Medal { on: true, .. } => IVORY,
            Medal { dim: true, .. } => super::blend(0xff77758a, IVORY, hot),
            _ => edge.text(),
        };
        let line = [x - half, y - half, wide, wide];
        self.say(line, word, title(wide * 0.42, tint).center());
        feel
    }
    /// A round ground in a bevelled silver ring with small garnets.
    pub fn disc(&mut self, [x, y]: [f32; 2], half: f32, [a, b]: [u32; 2], hot: f32) {
        let u = self.c.unit();
        let at = self.c.at(x, y);
        let one = self.c.hair();
        let r = half * u;
        let box_of = |r: f32| [at[0] - r, at[1] - r, 2. * r, 2. * r];
        let thick = (2.2 * u).max(1.5);
        let silver = [0xffe9e8f0, 0xffb5b3c2, 0xff5f5d6c, 0xff9e9cac];
        let silver = silver.map(|c| super::blend(c, IVORY, hot * 0.7));
        let f = self.c.frame();
        f.disc(at, r + one, NIGHT);
        f.rounded_gradient(box_of(r), r, silver, 0., 0);
        f.disc(at, r - thick, NIGHT);
        let inside = r - thick - one;
        f.rounded_gradient(box_of(inside), inside, [a, a, b, b], 0., 0);
        if half >= 15. {
            let gem = (half * 0.11).clamp(1.8, 5.);
            let way = half - thick / u / 2.;
            for [dx, dy] in [[0., -way], [0., way], [-way, 0.], [way, 0.]] {
                self.garnet(x + dx, y + dy, gem);
            }
        }
    }

    /// The pages of a window on their line. Returns where the last one ends.
    pub fn tabs(&mut self, r: Rect, tabs: &[Tab]) -> f32 {
        let [x, y, w, h] = r;
        let foot = y + h;
        self.fill([x, foot - 1., w, 1.], 0xffa9a7b6);
        let ink = strong(16., LABEL);
        let need = |p: &Self, t: &Tab| {
            let key = if t.key.is_empty() {
                0.
            } else {
                p.cap_wide(t.key) + 9.
            };
            p.wide(t.text, ink) + key + 32.
        };
        let all: f32 = tabs.iter().map(|t| need(self, t) + 4.).sum();
        // Too many for the line: the key caps go first, then the words shrink.
        let caps = all <= w;
        let share = ((w - 4. * tabs.len() as f32) / tabs.len().max(1) as f32).max(40.);
        let mut at = x;
        for t in tabs {
            let wide = if caps {
                need(self, t)
            } else {
                (self.wide(t.text, ink) + 32.).min(share)
            }
            .ceil();
            let high = if t.on { 42. } else { 38. };
            let r = [at, foot - high, wide, high];
            let feel = self.spot(r, t.id, Traits::TIP, None);
            self.tab(r, t, feel, caps);
            at += wide + 4.;
        }
        at - 4.
    }
    fn tab(&mut self, [x, y, w, h]: Rect, t: &Tab, feel: Feel, caps: bool) {
        let one = self.one();
        let edge = Edge {
            hot: if t.on { feel.hot * 0.5 } else { feel.hot },
            sunk: feel.sunk,
            on: t.on,
            off: false,
        };
        // The chosen page is one with the line, the others stand on it.
        let r = [x, y, w, if t.on { h } else { h - 1. }];
        self.slab(r, edge);
        let mut ink = strong(
            16.,
            if t.on {
                IVORY
            } else {
                super::blend(LABEL, IVORY, feel.hot)
            },
        );
        if feel.sunk {
            ink = ink.color(IVORY);
        }
        let down = if feel.sunk { one } else { 0. };
        let middle = [x + 16., y + down, w - 32., h - 3.];
        if caps && !t.key.is_empty() {
            let key = self.cap_wide(t.key);
            self.say(
                [middle[0], middle[1], middle[2] - key - 9., middle[3]],
                t.text,
                ink,
            );
            self.cap(x + w - 16. - key, y + (h - 3.) / 2. + down, t.key);
        } else {
            self.say(middle, t.text, ink.center());
        }
        if t.on {
            let line = [x, y + h - 3., w, 3.];
            self.run(
                line,
                &[(0., 0xff6d1426), (0.5, 0xffd12a49), (1., 0xff6d1426)],
            );
            self.c
                .stud(Stud::Garnet, [x + w / 2. - 7., y + h - 8., 14., 14.]);
        }
    }
    /// Small tabs in one row, for the kinds of a list. Returns where they end.
    pub fn small_tabs(&mut self, [x, y]: [f32; 2], tabs: &[Tab]) -> f32 {
        let mut at = x;
        for t in tabs {
            let w = (self.wide(t.text, strong(16., LABEL)) + 24.).ceil();
            let r = [at, y, w, 30.];
            self.choice(r, t.id, t.text, t.on, None);
            at += w + 4.;
        }
        at - 4.
    }

    /// A row of a list that can be pressed. The words are up to the caller.
    pub fn row(&mut self, r: Rect, id: Id, traits: Traits, on: bool, off: Option<&str>) -> Feel {
        let feel = self.spot(r, id, traits, off);
        let hot = if off.is_some() { 0. } else { feel.hot };
        let one = self.one();
        if on || feel.sunk {
            self.run(r, &[(0., 0xff531125), (1., 0xff2a0c18)]);
            self.fill([r[0], r[1], 3., r[3]], 0xffd12a49);
        }
        if hot > 0. {
            let part = |c| super::faint(c, hot);
            self.run(r, &[(0., part(0xff6a243a)), (1., part(0xff3b1422))]);
            self.border(r, part(IVORY));
        } else if on {
            self.border(r, SILVER);
        } else {
            self.fill([r[0], r[1] + r[3] - one, r[2], one], 0x5057546a);
        }
        feel
    }
    /// The heading of a group that folds. Returns the box for more text at its
    /// right side.
    pub fn fold(&mut self, r: Rect, id: Id, text: &str, open: bool) -> Rect {
        let feel = self.spot(r, id, Traits::NONE, None);
        self.run(r, &[(0., 0xff2b2834), (1., 0xff1b1922)]);
        if feel.hot > 0. {
            let part = |c| super::faint(c, feel.hot);
            self.run(r, &[(0., part(0xff6a243a)), (1., part(0xff2c1220))]);
        }
        self.fill([r[0], r[1], 3., r[3]], 0xffb01e39);
        let sign = if open { Sign::Down } else { Sign::Right };
        self.c
            .sign(sign, [r[0] + 10., r[1] + r[3] / 2. - 8., 16., 16.], SILVER);
        let room = inner(r, 0.);
        let end = self.say(
            [r[0] + 34., r[1], room[2] * 0.6 - 34., r[3]],
            text,
            strong(16., IVORY),
        );
        [
            end + 12.,
            r[1],
            (r[0] + r[2] - 10. - end - 12.).max(0.),
            r[3],
        ]
    }
    /// Quiet words that can be pressed, for a link inside a text.
    pub fn link(&mut self, [x, y, w, h]: Rect, id: Id, text: &str) -> f32 {
        let feel = self.feel(id);
        let ink = plain(16., super::blend(SILVER, IVORY, feel.hot));
        let end = self.say([x, y, w, h], text, ink);
        self.put([x, y, end - x, h], id, Traits::TIP);
        self.fill(
            [x, y + h / 2. + 9., end - x, 1.],
            super::blend(RIM, IVORY, feel.hot),
        );
        end
    }
}
