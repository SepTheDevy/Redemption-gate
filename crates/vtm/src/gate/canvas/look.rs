//! What the blocks of the new screen and windows need: lettering by its size in
//! units, signs, studs and stone.
use super::*;
use crate::gate::ui::look::{sign, sign::Sign, stud::Stud};
use std::borrow::Cow;

impl Canvas<'_> {
    /// The part of the screen a group of calls may use, in pixels.
    pub fn bounds(&self) -> Option<Area> {
        self.bounds
    }
    /// Body text as large as the player wants it, 1 is as usual.
    pub fn text_size(&self) -> f32 {
        self.view.text
    }
    /// Pixels of a thin line.
    pub fn hair(&self) -> f32 {
        self.thin(1.)
    }
    /// Letters without a look at the pointer or at the size of the text.
    pub fn letters(&mut self, x: f32, y: f32, s: &str, c: u32, style: Style) {
        self.write(x, y, s, c, style, Align::Left);
    }
    /// The dark line around letters that stand on a picture or a bar. It is
    /// drawn before them as a whole, so it never crosses the letter before.
    pub fn outline(&mut self, x: f32, y: f32, s: &str, c: u32, style: Style) {
        let Some(sheet) = self.kit.sheet else {
            return;
        };
        let style = self.cut(style);
        let [px, py] = self.at(x, y);
        let one = self.hair();
        let kit = &mut *self.kit;
        for q in kit.letters.lay(s, style, c, (px, py), Align::Left) {
            let (from, to) = (q.src.map(|v| v as f32), q.dst.map(|v| v as f32));
            for [dx, dy] in [[-1., 0.], [1., 0.], [0., -1.], [0., 1.], [1., 1.]] {
                let to = [to[0] + dx * one, to[1] + dy * one, to[2], to[3]];
                kit.frame.sprite(sheet, from, to, q.color);
            }
        }
    }
    /// The height of a capital letter in units.
    pub fn capital(&self, style: Style) -> f32 {
        let letters = &self.kit.letters;
        letters.heights(self.cut(style)).capital * letters.scale() / self.unit
    }
    /// The text, or its beginning with three dots.
    pub fn shortened<'t>(&self, s: &'t str, style: Style, width: f32) -> Cow<'t, str> {
        let letters = &self.kit.letters;
        letters.shorten(s, self.cut(style), width * self.unit / letters.scale())
    }
    /// The lines of a text of this width.
    pub fn wrapped<'t>(&self, s: &'t str, style: Style, width: f32) -> Vec<&'t str> {
        let letters = &self.kit.letters;
        letters.wrap(s, self.cut(style), width * self.unit / letters.scale())
    }
    /// The whole text for whoever points at a shortened one.
    pub fn tell(&mut self, r: [f32; 4], full: &str) {
        let r = [r[0].floor(), r[1].floor(), r[2].ceil(), r[3].ceil()].map(|v| v as i32);
        self.overflow = Some((self.absolute(r), full.to_owned()));
    }

    /// The square of whole pixels around the middle of a box.
    fn square(&self, [x, y, w, h]: [f32; 4]) -> Area {
        let side = (w.min(h) * self.unit).round().clamp(1., 512.);
        let [mx, my] = self.at(x + w / 2., y + h / 2.);
        [snap(mx - side / 2.), snap(my - side / 2.), side, side]
    }
    pub fn sign(&mut self, what: Sign, r: [f32; 4], tint: u32) {
        let to = self.square(r);
        let side = to[2] as u16;
        let key = (what as u16, side);
        let spot = self.kit.small(key, || sign::picture(what, u32::from(side)));
        if let Some(s) = spot {
            self.kit.frame.sprite(s.sheet, s.part, to, tint);
        }
    }
    pub fn stud(&mut self, what: Stud, r: [f32; 4]) {
        let mut to = self.square(r);
        // An odd side has a middle pixel for the points of a diamond.
        if (to[2] as u32).is_multiple_of(2) {
            to = [to[0], to[1], to[2] + 1., to[3] + 1.];
        }
        let side = to[2] as u16;
        let key = (0x8000 | what as u16, side);
        let spot = self.kit.small(key, || what.picture(u32::from(side)));
        if let Some(s) = spot {
            self.kit.frame.sprite(s.sheet, s.part, to, 0xffffffff);
        }
    }
    /// Dark marble that belongs to the box, so that it moves along with it.
    /// Windows with almost the same unit share one stone.
    pub fn stone(&mut self, r: [f32; 4], tint: u32) {
        let area = self.area(r);
        let size = ((self.unit * 4.).round() / 4.).max(0.25);
        #[cfg(test)]
        ink::stone(self.logical(area));
        let Some(stone) = self.kit.marble(size) else {
            self.kit.frame.rect(area, INK);
            return;
        };
        let from = [area[0], area[1]];
        self.kit.frame.tile(stone, area, from, 1., tint);
    }
}
