//! Bars, tubes, stones, points and rings: everything that shows how much.
use super::{Paint, Rect, blend, faint, hue::*, inner, strong, stud::Stud};
use std::f32::consts::TAU;

/// What a bar is filled with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Pour {
    #[default]
    Health,
    /// The bar of an ally or anybody who is no enemy.
    Friend,
    Blood,
    Will,
    /// Experience, progress of a quest.
    Silver,
}
impl Pour {
    fn stops(self) -> [(f32, u32); 3] {
        match self {
            Self::Health => [(0., 0xffc22a47), (0.6, 0xff7d1229), (1., 0xff5e0d1f)],
            Self::Friend => [(0., 0xff4f9a90), (0.6, 0xff28605a), (1., 0xff1b4440)],
            Self::Blood => [(0., 0xffe0304f), (0.5, 0xff8d1028), (1., 0xff6a0b1f)],
            Self::Will => [(0., 0xffa9c3ea), (0.5, 0xff54719f), (1., 0xff39506f)],
            Self::Silver => [(0., 0xffc9c7d6), (0.6, 0xff7d7b8c), (1., 0xff5f5d6d)],
        }
    }
}

/// A lying bar. All parts count from 0 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Bar<'t> {
    pub part: f32,
    /// So much would be lost, hatched at the end of the filling.
    pub loss: f32,
    /// Where it stood before, for a moment.
    pub was: f32,
    /// So much would be gained, hatched behind the filling.
    pub gain: f32,
    /// Divided into so many equal parts.
    pub steps: u8,
    pub pour: Pour,
    pub text: &'t str,
}

/// How many of a row of points there are.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Points {
    pub have: u8,
    /// Would be added.
    pub more: u8,
    /// Would be spent of those that are there.
    pub spend: u8,
    pub most: u8,
}

impl Paint<'_, '_> {
    pub fn meter(&mut self, r: Rect, bar: &Bar) {
        let one = self.one();
        self.fall(r, &[(0., 0xff0b0a10), (1., 0xff17151d)]);
        let [x, y, w, h] = inner(r, one);
        let part = bar.part.clamp(0., 1.);
        let at = |p: f32| x + w * p.clamp(0., 1.);
        if bar.was > part {
            self.fill([at(part), y, at(bar.was) - at(part), h], 0xfff3d9df);
        }
        self.fall([x, y, at(part) - x, h], &bar.pour.stops());
        self.fill([x, y, at(part) - x, one], 0x50ffffff);
        if bar.gain > 0. {
            let to = at(part + bar.gain);
            self.hatch([at(part), y, to - at(part), h], 0xffb8f0e8, 0xff2c5a55);
        }
        if bar.loss > 0. && part > 0. {
            let from = at(part - bar.loss);
            self.hatch([from, y, at(part) - from, h], 0xffffd0d8, 0xff5e0d1f);
        }
        if part > 0. && part < 1. {
            self.fill([at(part) - one, y, one, h], IVORY);
        }
        for n in 1..bar.steps.min(60) {
            let mark = at(f32::from(n) / f32::from(bar.steps));
            self.fill([mark - one, y, 2. * one, h], 0xff0b0a10);
        }
        self.border(r, RIM);
        if !bar.text.is_empty() && r[3] >= 14. {
            let ink = strong((r[3] * 0.72).clamp(12., 18.), IVORY);
            self.say(
                [r[0] + 6., r[1], r[2] - 12., r[3]],
                bar.text,
                ink.center().dark(),
            );
        }
    }
    /// Slanted stripes: something that would happen, not something that is.
    pub(super) fn hatch(&mut self, r: Rect, a: u32, b: u32) {
        if r[2] <= 0. || r[3] <= 0. {
            return;
        }
        let u = self.c.unit();
        let area = self.c.area(r);
        let [x, y, w, h] = area;
        let step = (6. * u).max(4.);
        let f = self.c.frame();
        f.rect(area, b);
        f.push_clip(area);
        let mut at = x - h - (x % step);
        let mut left = 400;
        while at < x + w && left > 0 {
            f.line([at, y + h + 1.], [at + h, y - 1.], step * 0.36, 1., a);
            at += step;
            left -= 1;
        }
        f.pop_clip();
    }

    /// How much is carried: `now` and `then` are parts of `most`, `limit` is
    /// where it gets too much.
    pub fn weight(&mut self, r: Rect, now: f32, then: Option<f32>, limit: f32) {
        let one = self.one();
        self.fall(r, &[(0., 0xff0b0a10), (1., 0xff17151d)]);
        let [x, y, w, h] = inner(r, one);
        let at = |p: f32| x + w * p.clamp(0., 1.);
        self.hatch([at(limit), y, x + w - at(limit), h], 0xff4a1523, 0xff1c0d14);
        let good = [(0., 0xffc9c7d6), (0.5, 0xff7d7b8c), (1., 0xff5f5d6d)];
        let bad = [(0., 0xffff8993), (0.5, 0xffa5394a), (1., 0xff7f2231)];
        self.fall(
            [x, y, at(now) - x, h],
            if now > limit { &bad } else { &good },
        );
        if let Some(then) = then.filter(|t| (t - now).abs() > 0.001) {
            let (from, to) = (at(now.min(then)), at(now.max(then)));
            let (a, b) = if then > limit {
                (0xffffb0b8, 0xff7f2231)
            } else {
                (0xff9fddd5, 0xff2f5a62)
            };
            self.hatch([from, y, to - from, h], a, b);
        }
        self.border(r, RIM);
        let mark = [at(limit) - 1.5, r[1] - 4., 3., r[3] + 8.];
        self.around(mark, 0., 1., NIGHT);
        self.fill(mark, IVORY);
    }

    /// A standing glass tube, for the blood beside a face.
    pub fn tube(&mut self, r: Rect, part: f32, loss: f32) {
        let u = self.c.unit();
        let [x, y, w, h] = self.c.area(r);
        let round = (w / 2.).min(4. * u);
        let one = self.c.hair();
        let part = part.clamp(0., 1.);
        let night = [0xff0b0a10, 0xff1b1922, 0xff1b1922, 0xff0b0a10];
        self.c
            .frame()
            .rounded_gradient([x, y, w, h], round, night, 0., 0);
        let foot = y + h - one;
        let high = (h - 2. * one) * part;
        if high > 0.5 {
            let f = self.c.frame();
            f.push_rounded_clip([x + one, y + one, w - 2. * one, h - 2. * one], round - one);
            let (left, wide) = (x + one, w - 2. * one);
            let half = wide * 0.45;
            f.gradient(
                [left, foot - high, half, high],
                [0xff7a0d22, 0xffee4462, 0xffee4462, 0xff7a0d22],
            );
            f.gradient(
                [left + half, foot - high, wide - half, high],
                [0xffee4462, 0xff8d1028, 0xff8d1028, 0xffee4462],
            );
            f.rect([left, foot - high, wide, one], 0xffffc3cd);
            f.pop_clip();
        }
        if loss > 0. && part > 0. {
            let lost = (r[3] * loss.min(part)).max(2.);
            let from = r[1] + r[3] * (1. - part);
            self.hatch([r[0] + 1., from, r[2] - 2., lost], 0xffffd0d8, 0xff5e0d1f);
        }
        let f = self.c.frame();
        f.rounded([x, y, w, h], round, 0, one, 0xffb9b7c6);
    }
    /// The veil of lost health over a portrait: red from below, the more the worse.
    pub fn veil(&mut self, r: Rect, health: f32) {
        let lost = 1. - health.clamp(0., 1.);
        if lost <= 0. {
            return;
        }
        let high = r[3] * lost;
        let at = [r[0], r[1] + r[3] - high, r[2], high];
        self.fall(at, &[(0., 0x9eb01e39), (1., 0xc75a081a)]);
        self.fill([at[0], at[1], at[2], 1.], 0xffff9aa8);
    }

    /// Stones of willpower: those there are set, the spent ones empty mounts.
    pub fn stones(&mut self, [x, y]: [f32; 2], high: f32, p: Points) -> f32 {
        let (wide, step) = (high * 0.72, high * 0.86);
        for n in 0..p.most.min(20) {
            let r = [x + step * f32::from(n), y, wide, high];
            if n >= p.have {
                self.c.stud(Stud::WillGone, r);
            } else if n >= p.have.saturating_sub(p.spend) {
                self.c.stud(Stud::WillGone, r);
                let small = inner(r, high * 0.2);
                self.c.stud(Stud::Will, small);
            } else {
                self.c.stud(Stud::Will, r);
            }
        }
        x + step * f32::from(p.most.min(20)) - (step - wide)
    }
    /// Actions of a round.
    pub fn actions(&mut self, [x, y]: [f32; 2], side: f32, p: Points) -> f32 {
        let step = side * 1.16;
        for n in 0..p.most.min(12) {
            let r = [x + step * f32::from(n), y, side, side];
            if n >= p.have {
                self.c.stud(Stud::Hollow, r);
            } else if n >= p.have.saturating_sub(p.spend) {
                self.c.stud(Stud::Hollow, r);
                self.c.stud(Stud::Action, inner(r, side * 0.24));
            } else {
                self.c.stud(Stud::Action, r);
            }
        }
        x + step * f32::from(p.most.min(12)) - (step - side)
    }
    /// The dots of a value from the rules, like on a sheet of paper.
    pub fn dots(&mut self, [x, y]: [f32; 2], side: f32, p: Points) -> f32 {
        let step = side * 1.32;
        for n in 0..p.most.min(20) {
            let r = [x + step * f32::from(n), y, side, side];
            let what = if n < p.have {
                Stud::Dot
            } else if n < p.have.saturating_add(p.more) {
                Stud::DotMore
            } else {
                Stud::DotGone
            };
            self.c.stud(what, r);
        }
        x + step * f32::from(p.most.min(20)) - (step - side)
    }
    /// A ring that is filled clockwise from the top.
    pub fn ring(&mut self, [x, y]: [f32; 2], radius: f32, thick: f32, part: f32, c: u32) {
        let u = self.c.unit();
        let at = self.c.at(x, y);
        let (r, t, one) = (radius * u, thick * u, self.c.hair());
        let f = self.c.frame();
        f.ring(at, r + one, t + 2. * one, NIGHT);
        f.ring(at, r, t, 0xff2b2834);
        let part = part.clamp(0., 1.);
        if part > 0. {
            f.arc(at, r, t, 0., part * TAU, c);
            f.arc(at, r, one, 0., part * TAU, blend(c, 0xffffffff, 0.5));
        }
    }
    /// Four corners around a box.
    pub(super) fn corners(&mut self, [x, y, w, h]: Rect, long: f32, thick: f32, c: u32) {
        let long = long.min(w / 2.).min(h / 2.);
        for (cx, dx) in [(x, 1.), (x + w, -1.)] {
            for (cy, dy) in [(y, 1.), (y + h, -1.)] {
                let left = |a: f32, d: f32| if d > 0. { a } else { a - long };
                let thin = |a: f32, d: f32| if d > 0. { a } else { a - thick };
                self.fill([left(cx, dx), thin(cy, dy), long, thick], c);
                self.fill([thin(cx, dx), left(cy, dy), thick, long], c);
            }
        }
    }
    /// A soft light behind something important.
    pub fn halo(&mut self, [x, y]: [f32; 2], radius: f32, c: u32, by: f32) {
        let u = self.c.unit();
        let at = self.c.at(x, y);
        let r = radius * u;
        let area = [at[0] - r * 0.4, at[1] - r * 0.4, 0.8 * r, 0.8 * r];
        self.c.frame().glow(area, r * 0.4, r * 0.6, faint(c, by));
    }
}
