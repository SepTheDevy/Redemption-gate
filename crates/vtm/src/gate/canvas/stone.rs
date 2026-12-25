//! Marble, silver frames and gems, from the pictures of the kit.
use super::*;

/// White at a brightness of 0 to 1.
pub(super) fn grey(level: f32) -> u32 {
    shade(0xffffffff, level.clamp(0., 1.))
}

impl Canvas<'_> {
    /// Stone. It continues over all boxes with the same anchor.
    pub fn marble(&mut self, r: [impl Num; 4]) {
        let area = self.area(r);
        #[cfg(test)]
        ink::stone(self.logical(area));
        let Some(stone) = self.kit.marble(self.unit) else {
            self.kit.frame.rect(area, INK);
            return;
        };
        let origin = self.origin.map(snap);
        self.kit.frame.tile(stone, area, origin, 1., 0xffffffff);
    }

    pub fn panel(&mut self, r: Box2) {
        let [x, y, w, h] = r;
        let area = self.area(r);
        self.kit.room.cover(area);
        self.rect([x - 3, y - 2, w + 6, h + 7], 0x98000000);
        #[cfg(test)]
        ink::card(self.logical(area));
        self.marble(r);
        self.silver_frame(r);
    }

    pub fn silver_frame(&mut self, r: Box2) {
        let [x, y, w, h] = r;
        let [left, top, wide, high] = self.area(r);
        #[cfg(test)]
        ink::frame(self.logical([left, top, wide, high]));
        let one = self.thin(1.);
        let inner = |n: f32| {
            let by = snap(n * self.unit);
            [left + by, top + by, wide - 2. * by, high - 2. * by]
        };
        let (dark, dull) = (inner(1.), inner(3.));
        self.kit.frame.border(dark, one, INK);
        self.kit.frame.border(dull, one, EDGE);
        self.kit.frame.border([left, top, wide, high], one, RIM);
        if let Some(light) = self.kit.mark(Mark::Edge, 1., [false; 2]) {
            let turn = ornament::TURN as f32;
            let [px, py, _, ph] = light.spot.part;
            let (from, long) = (
                turn / w.max(1) as f32,
                turn * (w - 2) as f32 / w.max(1) as f32,
            );
            let bright = [px + from, py, long, ph];
            let dim = [px + from + turn / 2., py, long, ph];
            let span = [left + one, top, wide - 2. * one, one];
            let below = [left + one, top + high - one, wide - 2. * one, one];
            let sheet = light.spot.sheet;
            self.kit.frame.sprite(sheet, bright, span, 0xffffffff);
            self.kit.frame.sprite(sheet, dim, below, grey(0.73));
        }
        for (a, b, dx, dy) in [
            (x, y, 1, 1),
            (x + w - 1, y, -1, 1),
            (x, y + h - 1, 1, -1),
            (x + w - 1, y + h - 1, -1, -1),
        ] {
            self.corner(
                [
                    if dx > 0 { left } else { left + wide },
                    if dy > 0 { top } else { top + high },
                ],
                [dx as f32, dy as f32],
            );
            let place = |u: i32, v: i32| (a + dx * u, b + dy * v);
            self.line(place(7, 3), place(35, 3), RIM);
            self.line(place(3, 7), place(3, 27), RIM);
            let (u, v) = place(6, 6);
            self.gem(u, v, 4);
        }
    }

    /// The three cuts across a corner, turned towards the inside.
    fn corner(&mut self, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) {
        let Some(cut) = self.kit.mark(Mark::Corner, self.unit, [false; 2]) else {
            return;
        };
        let [_, _, w, h] = cut.spot.part;
        let (u, v) = (x + dx * w, y + dy * h);
        let corners = [[x, y], [u, y], [u, v], [x, v]];
        self.kit
            .frame
            .sprite_at(cut.spot.sheet, cut.spot.part, corners, 0xffffffff);
    }

    /// An ornament around the middle of a unit. It is baked for whole and for
    /// half pixels, so it stays crisp and even.
    fn mark(&mut self, mark: Mark, x: f32, y: f32) {
        let middle = self.at(x + 0.5, y + 0.5).map(|v| (v * 2.).round() * 0.5);
        let half = middle.map(|v| v.fract() != 0.);
        let Some(m) = self.kit.mark(mark, self.unit, half) else {
            return;
        };
        let [_, _, w, h] = m.spot.part;
        let to = [middle[0].floor() - m.back, middle[1].floor() - m.back, w, h];
        self.kit.room.note(to);
        self.kit
            .frame
            .sprite(m.spot.sheet, m.spot.part, to, 0xffffffff);
    }
    pub fn gem(&mut self, x: impl Num, y: impl Num, r: i32) {
        self.mark(Mark::Gem(r), x.f(), y.f());
    }
    pub fn bezel(&mut self, x: impl Num, y: impl Num, r: i32, hot: bool) {
        self.mark(Mark::Bezel(r, hot), x.f(), y.f());
    }
    /// The seal of the turn control.
    pub fn medallion(&mut self, x: impl Num, y: impl Num, active: bool, hot: bool) {
        self.mark(Mark::Medal(active, hot), x.f(), y.f());
    }
}
