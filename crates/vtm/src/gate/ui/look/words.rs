//! Text in boxes. A size is a size of the design in units; the larger text of
//! the settings is taken where the box has room for it. What does not fit gets
//! smaller letters down to the size of the design and only then three dots,
//! and the whole text for whoever points at it.
use super::super::super::canvas::TITLE;
use super::super::letters::{Align, LEAN, PLAIN, SIZE, STRONG, Style};
use super::{Paint, Rect, faint};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Ink {
    face: usize,
    pub size: f32,
    pub color: u32,
    align: Align,
    dark: bool,
}

/// Labels and sentences.
pub(in crate::gate) fn plain(size: f32, color: u32) -> Ink {
    Ink {
        face: PLAIN,
        size,
        color,
        align: Align::Left,
        dark: false,
    }
}
/// Names, values, buttons.
pub(in crate::gate) fn strong(size: f32, color: u32) -> Ink {
    Ink {
        face: STRONG,
        ..plain(size, color)
    }
}
/// Slanted, for what a thing tells about itself.
pub(in crate::gate) fn lean(size: f32, color: u32) -> Ink {
    Ink {
        face: LEAN,
        ..plain(size, color)
    }
}
/// The old lettering for titles.
pub(in crate::gate) fn title(size: f32, color: u32) -> Ink {
    Ink {
        face: TITLE,
        ..plain(size, color)
    }
}

/// The size of the title letters before zoom.
const TITLE_SIZE: f32 = 20.;
/// Distance of two lines, in sizes of the text.
const LEAD: f32 = 1.32;
/// Text that is not body text grows at most this much with the setting.
const MOST: f32 = 1.25;

impl Ink {
    pub fn center(self) -> Self {
        Self {
            align: Align::Center,
            ..self
        }
    }
    pub fn right(self) -> Self {
        Self {
            align: Align::Right,
            ..self
        }
    }
    /// With a dark edge, for text on pictures and bars.
    pub fn dark(self) -> Self {
        Self { dark: true, ..self }
    }
    pub fn color(self, color: u32) -> Self {
        Self { color, ..self }
    }
    fn style(self, times: f32) -> Style {
        let base = if self.face == TITLE { TITLE_SIZE } else { SIZE };
        Style::from(self.face).zoom(self.size * times / base)
    }
}

impl Paint<'_, '_> {
    /// How much larger than the design text of this kind may be.
    fn wish(&self, ink: Ink) -> f32 {
        if ink.face == TITLE {
            1.
        } else {
            self.c.text_size().clamp(1., MOST)
        }
    }
    /// The width of a line in units, as large as the player wants it.
    pub fn wide(&self, s: &str, ink: Ink) -> f32 {
        self.c.long(ink.style(self.wish(ink)), s)
    }
    /// One line in the middle of a box. Returns where it ends.
    pub fn say(&mut self, [x, y, w, h]: Rect, s: &str, ink: Ink) -> f32 {
        if s.is_empty() || w <= 0. {
            return x;
        }
        let wish = self.wish(ink).min((h / (ink.size * 1.15)).max(1.));
        let mut times = wish;
        let mut long = self.c.long(ink.style(times), s);
        if long > w && times > 1. {
            times = (times * w / long).max(1.);
            long = self.c.long(ink.style(times), s);
        }
        let style = ink.style(times);
        let base = y + h / 2. + self.c.capital(style) / 2.;
        if long <= w + 0.05 {
            return self.line(x, w, base, s, long, ink, style);
        }
        let short = self.c.shortened(s, style, w).into_owned();
        if self.over([x, y, w, h]) {
            self.c.tell([x, y, w, h], s);
        }
        let long = self.c.long(style, &short);
        #[cfg(test)]
        shortens(s);
        self.line(x, w, base, &short, long, ink, style)
    }
    #[allow(clippy::too_many_arguments)]
    fn line(
        &mut self,
        x: f32,
        w: f32,
        base: f32,
        s: &str,
        long: f32,
        ink: Ink,
        style: Style,
    ) -> f32 {
        let from = match ink.align {
            Align::Left => x,
            Align::Center => x + (w - long) / 2.,
            Align::Right => x + w - long,
        };
        #[cfg(test)]
        {
            let high = self.c.capital(style);
            let r = self.c.area([from, base - high, long, high]);
            hear(r, self.spots.limit(), s, ink, self.spots.surface());
        }
        self.print(from, base, s, ink, style);
        from + long
    }
    fn print(&mut self, x: f32, base: f32, s: &str, ink: Ink, style: Style) {
        if ink.dark {
            self.c.outline(x, base, s, faint(0xff000000, 0.85), style);
        }
        self.c.letters(x, base, s, ink.color, style);
    }
    /// Words of different colours behind each other, for "26.4 of 30 kg". They
    /// share the box as one line; what has no room is left out from the end.
    pub fn mixed(&mut self, [x, y, w, h]: Rect, parts: &[(&str, Ink)]) -> f32 {
        let long: f32 = parts.iter().map(|(s, ink)| self.wide(s, *ink)).sum();
        let align = parts.first().map_or(Align::Left, |p| p.1.align);
        let mut at = match align {
            Align::Left => x,
            Align::Center => x + ((w - long) / 2.).max(0.),
            Align::Right => x + (w - long).max(0.),
        };
        for (s, ink) in parts {
            let ink = Ink {
                align: Align::Left,
                ..*ink
            };
            at = self.say([at, y, (x + w - at).max(0.), h], s, ink);
        }
        at
    }
    /// The distance of two lines of a paragraph.
    pub fn lead(&self, ink: Ink) -> f32 {
        (ink.size * self.wish(ink) * LEAD).ceil()
    }
    /// The height of a paragraph of this width.
    pub fn tall(&self, s: &str, w: f32, ink: Ink) -> f32 {
        if s.is_empty() {
            return 0.;
        }
        let lines = self.c.wrapped(s, ink.style(self.wish(ink)), w).len();
        lines as f32 * self.lead(ink)
    }
    /// A paragraph. Returns its height. `most` lines at the longest, the last
    /// one ends with three dots if there is more.
    pub fn lines(&mut self, [x, y, w]: [f32; 3], s: &str, most: usize, ink: Ink) -> f32 {
        if s.is_empty() || most == 0 {
            return 0.;
        }
        let style = ink.style(self.wish(ink));
        let lead = self.lead(ink);
        let rise = self.c.capital(style) / 2.;
        let lines = self.c.wrapped(s, style, w);
        for (n, line) in lines.iter().take(most).enumerate() {
            let base = y + lead * (n as f32 + 0.5) + rise;
            let mut line = std::borrow::Cow::Borrowed(*line);
            if n + 1 == most && lines.len() > most {
                #[cfg(test)]
                shortens(s);
                line = format!("{}…", line.trim_end()).into();
                line = self.c.shortened(&line, style, w).into_owned().into();
            }
            let long = self.c.long(style, &line);
            self.line(x, w, base, &line, long, ink, style);
        }
        lines.len().min(most) as f32 * lead
    }
}

/// A line as it was written, for the tests: where, in pixels, and of what.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(in crate::gate::ui) struct Said {
    pub on: super::super::spot::Surface,
    pub rect: Rect,
    /// A part of it lies outside of a scroll area or field.
    pub clipped: bool,
    pub shown: String,
    pub whole: String,
    pub color: u32,
    pub dark: bool,
}
#[cfg(test)]
thread_local! {
    static SAID: std::cell::RefCell<Option<Vec<Said>>> = const { std::cell::RefCell::new(None) };
    static CUT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
/// Collects every line that `draw` writes.
#[cfg(test)]
pub(in crate::gate::ui) fn listen(draw: impl FnOnce()) -> Vec<Said> {
    SAID.set(Some(Vec::new()));
    draw();
    SAID.take().unwrap_or_default()
}
/// The next line is a shortened one.
#[cfg(test)]
fn shortens(whole: &str) {
    if SAID.with_borrow(|all| all.is_some()) {
        CUT.set(Some(whole.into()));
    }
}
#[cfg(test)]
fn hear(rect: Rect, limit: Option<Rect>, s: &str, ink: Ink, on: super::super::spot::Surface) {
    let seen = limit.map_or(rect, |l| super::super::spot::meet(rect, l));
    let cut = CUT.take();
    if SAID.with_borrow(|all| all.is_none()) {
        return;
    }
    let whole = cut.unwrap_or_else(|| s.into());
    if seen[2] <= 0. || seen[3] <= 0. {
        return;
    }
    SAID.with_borrow_mut(|all| {
        if let Some(all) = all {
            all.push(Said {
                on,
                rect: seen,
                clipped: seen[2] + 0.5 < rect[2] || seen[3] + 0.5 < rect[3],
                shown: s.into(),
                whole,
                color: ink.color,
                dark: ink.dark,
            });
        }
    });
}

/// A number as text without a place on the heap.
pub(in crate::gate) struct Digits([u8; 10], usize);
impl Digits {
    pub fn new(mut n: u32) -> Self {
        let (mut d, mut i) = ([b'0'; 10], 10);
        loop {
            i -= 1;
            d[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 || i == 0 {
                return Self(d, i);
            }
        }
    }
}
impl std::ops::Deref for Digits {
    type Target = str;
    fn deref(&self) -> &str {
        std::str::from_utf8(&self.0[self.1..]).unwrap_or("")
    }
}
