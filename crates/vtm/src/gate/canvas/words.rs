//! Lettering. The letters are cut for the pixels of the screen; places and
//! lengths stay in units.
use super::*;

impl Canvas<'_> {
    /// A face at the size it has in the current unit.
    pub(super) fn cut(&self, style: Style) -> Style {
        let by = self.unit / self.kit.letters.scale();
        if (by - 1.).abs() < 0.004 {
            style
        } else {
            style.zoom(by)
        }
    }
    /// The length of a text in units.
    pub fn long(&self, font: impl Into<Style>, s: &str) -> f32 {
        let style = self.cut(font.into());
        let letters = &self.kit.letters;
        letters.width(s, style) * letters.scale() / self.unit
    }
    pub fn width(&self, font: impl Into<Style>, s: &str) -> i32 {
        // What is a hair longer than a unit does not need the next one.
        (self.long(font, s) - 0.02).ceil() as i32
    }
    /// Draws at a place in units without looking at the pointer.
    pub(super) fn write(&mut self, x: f32, y: f32, s: &str, c: u32, style: Style, align: Align) {
        if s.is_empty() || c >> 24 == 0 {
            return;
        }
        let Some(sheet) = self.kit.sheet else {
            return;
        };
        let style = self.cut(style);
        let [px, py] = self.at(x, y);
        #[cfg(test)]
        let home = self.view.scale;
        #[cfg(test)]
        ink::write(s, c, style.face());
        let kit = &mut *self.kit;
        for q in kit.letters.lay(s, style, c, (px, py), align) {
            #[cfg(test)]
            ink::letter(q.dst.map(|v| v as f32 / home));
            kit.frame.sprite(
                sheet,
                q.src.map(|v| v as f32),
                q.dst.map(|v| v as f32),
                q.color,
            );
        }
        #[cfg(test)]
        ink::wrote();
    }
    pub fn txt(
        &mut self,
        x: impl Num,
        y: impl Num,
        s: &(impl Caption + ?Sized),
        c: u32,
        font: impl Into<Style>,
    ) {
        self.aligned(x.f(), y.f(), s, c, font.into(), Align::Left);
    }
    fn aligned(
        &mut self,
        x: f32,
        y: f32,
        s: &(impl Caption + ?Sized),
        c: u32,
        style: Style,
        align: Align,
    ) {
        if let Some(full) = s.original() {
            let long = self.long(style, s.shown());
            let left = match align {
                Align::Left => x,
                Align::Center => x - long / 2.,
                Align::Right => x - long,
            };
            let r = [left - 3., y - 16., long + 6., 21.];
            if self.hot(r) {
                let r = r.map(|v| v as i32);
                self.overflow = Some((self.absolute(r), full.to_owned()));
            }
        }
        self.put(x, y, s.shown(), c, style, align);
    }
    /// Body text is drawn as large as the player asks and as its place allows.
    fn put(&mut self, x: f32, y: f32, s: &str, c: u32, style: Style, align: Align) {
        let face = [SMALL, BODY].into_iter().find(|&f| Style::from(f) == style);
        let Some(face) = face.filter(|_| self.kit.room.active() && !self.flowing) else {
            self.write(x, y, s, c, style, align);
            return;
        };
        let long = self.long(style, s);
        let (up, high) = if face == SMALL { (8., 10.) } else { (10., 13.) };
        let left = match align {
            Align::Left => x,
            Align::Center => x - long / 2.,
            Align::Right => x - long,
        };
        let [px, py] = self.at(left, y - up);
        let area = [px, py, long * self.unit, high * self.unit];
        let zoom = self.kit.room.zoom(s, Line { area, align, face });
        let lower = (zoom - 1.) * (up - high / 2.);
        self.write(x, y + lower, s, c, style.zoom(zoom), align);
    }
    /// Larger chapter lettering, as large as the width allows.
    pub fn heading(&mut self, x: i32, baseline: i32, name: &str, max_width: i32, color: u32) {
        let long = self.width(TITLE, name) + 6;
        let width = max_width.clamp(1, long * 3);
        let zoom = width as f32 / long as f32;
        let from = (x - width / 2) as f32 + 2. * zoom;
        let style = Style::from(TITLE).zoom(zoom);
        self.write(from, baseline as f32, name, color, style, Align::Left);
    }
    pub fn center(
        &mut self,
        x: impl Num,
        y: impl Num,
        s: &(impl Caption + ?Sized),
        c: u32,
        font: impl Into<Style>,
    ) {
        self.aligned(x.f(), y.f(), s, c, font.into(), Align::Center);
    }
    pub fn right(
        &mut self,
        x: impl Num,
        y: impl Num,
        s: &(impl Caption + ?Sized),
        c: u32,
        font: impl Into<Style>,
    ) {
        self.aligned(x.f(), y.f(), s, c, font.into(), Align::Right);
    }
    pub fn button(&mut self, r: Box2, label: &(impl Caption + ?Sized), a: Action, selected: bool) {
        let [x, y, w, h] = r;
        let hot = self.zone(r, a);
        let color = if hot {
            0xff662236
        } else if selected {
            0xff531125
        } else {
            0xff201e28
        };
        self.slope(r, shade(color, 1.25), shade(color, 0.67));
        self.border(
            r,
            if hot {
                IVORY
            } else if selected {
                SILVER
            } else {
                EDGE
            },
        );
        self.rect(
            [x + 2, y + 1, w - 4, 1],
            if hot || selected {
                0xff9d5368
            } else {
                0xff393644
            },
        );
        if selected && w >= 78 {
            self.rect([x + 2, y + h - 3, w - 4, 2], RUBY);
        }
        let label = self.fit(
            label.original().unwrap_or_else(|| label.shown()),
            BODY,
            w - 8,
        );
        if hot && let Some(full) = label.original() {
            self.overflow = Some((self.absolute(r), full.to_string()));
        }
        self.center(
            x + w / 2,
            y + h / 2 + 5,
            &label,
            if selected || hot { IVORY } else { SILVER },
            BODY,
        );
    }
}
