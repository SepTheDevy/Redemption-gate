//! The place a thing lies in: bag, body, shop, worn places.
use super::super::{
    spot::{Id, Traits},
    tip::Tone,
};
use super::{
    Feel, Paint, Rect, blend, faint, hue::*, inner, sign::Sign, strong, stud::Stud, words::Digits,
};
use render::ui2d::Dash;

/// A cell of a bag and the distance to the next one.
pub(in crate::gate) const CELL: f32 = 46.;
pub(in crate::gate) const PITCH: f32 = 50.;
/// A cell with its price below.
pub(in crate::gate) const PRICED: [f32; 2] = [46., 65.];
/// A worn place beside the figure.
pub(in crate::gate) const WORN: f32 = 64.;

impl Tone {
    /// The colour of a name of this kind.
    pub(in crate::gate) fn color(self) -> u32 {
        match self {
            Self::Plain => IVORY,
            Self::Common => COMMON,
            Self::Fine => FINE,
            Self::Rare => RARE,
            Self::Epic => EPIC,
            Self::Relic => RELIC,
            Self::Foe => RED,
            Self::Friend => MINT,
        }
    }
    /// The second sign of the quality: so many rivets on the upper edge.
    pub(in crate::gate) fn rivets(self) -> u8 {
        match self {
            Self::Fine => 1,
            Self::Rare => 2,
            Self::Epic => 3,
            Self::Relic => 4,
            _ => 0,
        }
    }
}

/// The remark in the upper right corner of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Note {
    New,
    /// Worn by the person shown.
    Worn,
    Better,
    Worse,
    Lock,
}
/// How a cell stands out during a drag, a search or a filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Shine {
    #[default]
    None,
    /// It may be dropped here.
    Goal,
    /// It would be dropped here now.
    Now,
    /// It is at the pointer, only its place is left.
    Taken,
    /// Does not belong to the search.
    Dim,
}

/// What a cell shows. `Item::new(icon, tone).count(12).star(true)`.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Item<'t> {
    pub icon: &'t str,
    pub tone: Tone,
    /// What belongs into an empty place.
    pub shape: Option<Sign>,
    /// The kind of thing, in the upper left corner.
    pub kind: Option<Sign>,
    /// Shown from two on.
    pub count: u32,
    /// Where more than one comes at a time: `count` says how often.
    pub lot: u16,
    pub note: Option<Note>,
    pub star: bool,
    pub ware: bool,
    pub chosen: bool,
    /// Why it cannot be used now.
    pub off: Option<&'t str>,
    /// Coins, and whether they are there.
    pub price: Option<(u32, bool)>,
    /// None are left. That takes the place of the price.
    pub sold: bool,
    pub shine: Shine,
}
impl<'t> Item<'t> {
    pub fn new(icon: &'t str, tone: Tone) -> Self {
        Self {
            icon,
            tone,
            count: 1,
            ..Self::default()
        }
    }
    /// An empty cell, or the place for one kind of thing.
    pub fn empty(shape: Option<Sign>) -> Self {
        Self {
            shape,
            ..Self::default()
        }
    }
    pub fn kind(self, kind: Sign) -> Self {
        Self {
            kind: Some(kind),
            ..self
        }
    }
    pub fn count(self, count: impl Into<u32>) -> Self {
        Self {
            count: count.into(),
            ..self
        }
    }
    pub fn lot(self, lot: u16) -> Self {
        Self { lot, ..self }
    }
    pub fn note(self, note: Option<Note>) -> Self {
        Self { note, ..self }
    }
    pub fn star(self, star: bool) -> Self {
        Self { star, ..self }
    }
    pub fn ware(self, ware: bool) -> Self {
        Self { ware, ..self }
    }
    pub fn chosen(self, chosen: bool) -> Self {
        Self { chosen, ..self }
    }
    pub fn off(self, off: Option<&'t str>) -> Self {
        Self { off, ..self }
    }
    pub fn price(self, coins: u32, enough: bool) -> Self {
        Self {
            price: Some((coins, enough)),
            ..self
        }
    }
    pub fn sold(self) -> Self {
        Self {
            sold: true,
            count: 0,
            ..self
        }
    }
    pub fn shine(self, shine: Shine) -> Self {
        Self { shine, ..self }
    }
}

/// The line around a thing: the colour of how good it is, but quiet.
fn edge(item: &Item) -> u32 {
    match item.tone.rivets() {
        0 => 0xff6d6a70,
        _ => blend(0xff18161f, item.tone.color(), 0.66),
    }
}

impl Paint<'_, '_> {
    /// A cell with its spot: tooltip, menu, drag and drop included.
    pub fn cell(&mut self, r: Rect, id: Id, item: &Item) -> Feel {
        let traits = if item.icon.is_empty() {
            Traits::TIP | Traits::TAKES
        } else {
            Traits::TIP | Traits::LIFT | Traits::TAKES | Traits::MENU
        };
        let feel = self.spot(r, id, traits, item.off);
        self.thing(r, item, feel);
        feel
    }
    /// Only the picture of a cell.
    pub fn thing(&mut self, r: Rect, item: &Item, feel: Feel) {
        let (r, strip) = match item.price {
            Some(p) if r[3] > r[2] => ([r[0], r[1], r[2], r[2]], Some((p, r[3] - r[2]))),
            _ => (r, None),
        };
        // Marks grow with the place, but slower than it.
        let k = (r[2] / CELL).clamp(0.7, 4.).sqrt();
        let one = self.one();
        let full = [r[0], r[1], r[2], r[3] + strip.map_or(0., |s| s.1)];
        if r[2] > CELL + 8. {
            self.around(full, 0., 1., NIGHT);
            self.around(full, 1., 1., RIM);
            self.around(full, 2., 1., NIGHT);
        }
        if item.icon.is_empty() {
            self.vacant(r, item);
        } else {
            self.filled(r, item, k);
        }
        if let Some((price, high)) = strip {
            let foot = [r[0], r[1] + r[3] - one, r[2], high + one];
            self.price(foot, price, item.sold);
            // One line around the thing and its price.
            if !item.icon.is_empty() {
                self.border(full, edge(item));
            }
        }
        if item.shine == Shine::Taken {
            return;
        }
        if item.chosen {
            // Two bright lines with a dark one between them.
            self.around(full, 0., 1., IVORY);
            self.border(full, NIGHT);
            self.around(full, -3., 2., IVORY);
            let side = (17. * k).round();
            let plate = [r[0] + r[2] - side - 1., r[1] + 1., side, side];
            self.fill(plate, IVORY);
            self.c.sign(Sign::Check, plate, 0xff571526);
        }
        if feel.hot > 0. && item.off.is_none() {
            self.glow(full, IVORY, 0.25 * feel.hot);
            self.around(full, 0., 2., faint(IVORY, feel.hot));
            self.border(full, faint(IVORY, feel.hot));
        }
        match item.shine {
            Shine::Goal => {
                self.glow(full, MINT, 0.4);
                self.around(full, 0., 1., MINT);
                self.border(full, MINT);
            }
            Shine::Now => {
                self.glow(full, MINT, 0.6);
                self.around(full, 0., 3., MINT);
                self.border(full, MINT);
            }
            _ => {}
        }
        if feel.sunk {
            self.fill(r, 0x40000000);
        }
    }
    fn vacant(&mut self, r: Rect, item: &Item) {
        self.fall(r, &[(0., 0xff15131b), (1., 0xff0b0a10)]);
        self.border(r, 0xff3b3945);
        self.border(inner(r, self.one()), 0xff07060b);
        if let Some(shape) = item.shape {
            let side = r[2] * 0.52;
            let at = [
                r[0] + (r[2] - side) / 2.,
                r[1] + (r[3] - side) / 2.,
                side,
                side,
            ];
            self.c.sign(shape, at, 0xff77758a);
        }
    }
    fn filled(&mut self, r: Rect, item: &Item, k: f32) {
        let one = self.one();
        let color = item.tone.color();
        let rivets = item.tone.rivets();
        let line = edge(item);
        let [x, y, w, h] = r;
        if item.shine == Shine::Taken {
            self.fill(r, 0xff0c0b11);
            self.dashes(r, RIM);
        } else if item.chosen {
            self.fall(r, &[(0., 0xff7a2238), (1., 0xff3a0c1a)]);
        } else if rivets > 0 {
            let heart = blend(0xff100e16, color, 0.25);
            self.hollow(r, heart, 0xff0c0b11);
            self.border(r, line);
        } else {
            self.fall(r, &[(0., 0xff1b1922), (1., 0xff0d0c12)]);
            self.border(r, line);
        }
        let weak = item.off.is_some() || matches!(item.shine, Shine::Dim | Shine::Taken);
        let icon = inner(r, (w * 0.09).max(2.));
        if weak {
            let by = if item.shine == Shine::Taken {
                0.3
            } else {
                0.38
            };
            self.faded(by, |p| p.c.icon(item.icon, icon, 1.));
        } else {
            self.c.icon(item.icon, icon, 1.);
        }
        if item.shine == Shine::Taken {
            return;
        }
        if rivets > 0 && !item.chosen {
            let (side, step) = (6. * k, 8. * k);
            let from = x + w / 2. - step * f32::from(rivets - 1) / 2.;
            for n in 0..rivets {
                let (mx, my) = (from + step * f32::from(n), y + one / 2.);
                let at = [mx - side / 2., my - side / 2., side, side];
                let (area, thin) = (self.c.area(at), self.c.hair());
                self.c.frame().diamond(area, color, thin, NIGHT);
            }
        }
        if let Some(kind) = item.kind {
            let side = 15. * k;
            let at = [x + 2.5, y + 2.5, side, side];
            self.c
                .sign(kind, [at[0] + one, at[1] + one, side, side], 0xd0000000);
            self.c.sign(kind, at, 0xffd2d0dc);
        }
        let mut foot = y + h - 2.;
        for (on, sign, tint) in [
            (item.star, Sign::Star, AMBER),
            (item.ware, Sign::Coin, 0xffe2c07a),
        ] {
            if on {
                let side = 16. * k;
                let at = [x + 2., foot - side, side, side];
                self.c
                    .sign(sign, [at[0] + one, at[1] + one, side, side], 0xd0000000);
                self.c.sign(sign, at, tint);
                foot -= side + 1.;
            }
        }
        if !item.chosen {
            self.remark(r, item, k);
        }
        let lots = item.lot > 1 && item.count > 0;
        if item.count > 1 || lots {
            let high = 18. * k;
            let at = [x + 2., y + h - high - 1., w - 5., high];
            let ink = |size: f32| strong(size * k, IVORY).right().dark();
            if lots {
                // "12×22" is written smaller before anything of it is cut.
                let text = format!("{}×{}", item.count, item.lot);
                let fits = at[2] / self.wide(&text, ink(15.)) * 0.98;
                self.say(at, &text, ink(15. * fits.min(1.)));
            } else {
                self.say(at, &Digits::new(item.count), ink(15.));
            }
        }
    }
    fn remark(&mut self, [x, y, w, _]: Rect, item: &Item, k: f32) {
        let note = if item.off.is_some() {
            Some(Note::Lock)
        } else {
            item.note
        };
        let Some(note) = note else { return };
        let place = |side: f32| [x + w - side - 3., y + 3., side, side];
        match note {
            Note::New => self.c.stud(Stud::New, place(10. * k)),
            Note::Worn => {
                let r = place(14. * k);
                self.garnet(r[0] + r[2] / 2., r[1] + r[3] / 2., r[2] / 2.);
            }
            Note::Better | Note::Worse | Note::Lock => {
                let (sign, tint) = match note {
                    Note::Better => (Sign::Rise, MINT),
                    Note::Worse => (Sign::Fall, RED),
                    _ => (Sign::Lock, RED),
                };
                let r = place(15. * k);
                let one = self.one();
                self.c
                    .sign(sign, [r[0] + one, r[1] + one, r[2], r[3]], 0xd0000000);
                self.c.sign(sign, r, tint);
            }
        }
    }
    fn price(&mut self, r: Rect, (coins, enough): (u32, bool), sold: bool) {
        let one = self.one();
        self.fill(r, 0xf0050408);
        self.fill([r[0], r[1], r[2], one], 0xff34323e);
        self.border(r, 0xff3b3945);
        // Where nothing is left or nothing is paid stands no price too dear.
        let word = match coins {
            _ if sold => "Sold",
            0 if !enough => "-",
            _ => "",
        };
        if !word.is_empty() {
            self.say(r, word, strong(15., LABEL).center());
            return;
        }
        let ink = strong(15., if enough { IVORY } else { RED });
        let text = Digits::new(coins);
        let long = self.wide(&text, ink).min(r[2] - 6.);
        let at = r[0] + (r[2] - long) / 2.;
        let end = self.say([at, r[1], long + 0.5, r[3]], &text, ink);
        if !enough {
            // Too dear is also struck through.
            self.fill([at - 1., r[1] + r[3] / 2., end - at + 2., one], RED);
        }
    }
    /// A ground that is lighter in the middle.
    fn hollow(&mut self, r: Rect, heart: u32, rim: u32) {
        let [x, y, w, h] = self.c.area(r);
        let (mx, my) = ((x + w * 0.5).round(), (y + h * 0.42).round());
        let (right, foot) = (x + w - mx, y + h - my);
        let f = self.c.frame();
        f.gradient([x, y, mx - x, my - y], [rim, rim, heart, rim]);
        f.gradient([mx, y, right, my - y], [rim, rim, rim, heart]);
        f.gradient([mx, my, right, foot], [heart, rim, rim, rim]);
        f.gradient([x, my, mx - x, foot], [rim, heart, rim, rim]);
    }
    /// A broken line inside a box, for places that wait for something.
    pub fn dashes(&mut self, r: Rect, c: u32) {
        let (area, one, u) = (self.c.area(r), self.c.hair(), self.c.unit());
        let [x, y, w, h] = area;
        let h2 = one / 2.;
        let (l, t, e, b) = (x + h2, y + h2, x + w - h2, y + h - h2);
        let dash = Dash {
            on: 5. * u,
            off: 4. * u,
            shift: 0.,
        };
        let points = [[l, t], [e, t], [e, b], [l, b], [l, t]];
        self.c.frame().path(&points, one, c, Some(dash));
    }
}
