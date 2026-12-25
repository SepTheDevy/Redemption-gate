//! Measures texts and puts their letters in a row. Input lengths are units of
//! the windows, places and results are pixels of the screen.
use super::{
    Brush, Letters, Style,
    face::{Face, Step},
    raster::STEPS,
    source::Source,
};
use std::{borrow::Cow, ops::Range, str::Chars};

/// One letter: where it goes on the screen and where it lies in the sheet,
/// both as x, y, width, height in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) struct Quad {
    pub dst: [i32; 4],
    pub src: [u32; 4],
    pub color: u32,
}

/// Which part of the text stands at the given x.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A part of a line that mixes colours, small pictures and keys.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) enum Bit<'t> {
    Text(&'t str, u32),
    /// A picture of this width and height, level with the capitals.
    Picture(u32, f32, f32),
    /// The name of a key on a small plate, in this colour.
    Key(&'t str, u32),
    /// Empty space. A line may break here.
    Gap(f32),
}

/// What such a line is drawn with. Boxes are x, y, width, height in pixels.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) enum Piece {
    Letter(Quad),
    Picture(u32, [f32; 4]),
    /// The plate of a key. Its letters follow.
    Key([f32; 4]),
}

/// Space between a key's name and the edge of its plate: sideways, and above
/// and below the capitals.
const PLATE: (f32, f32) = (4., 3.);
/// Places further out than this are off every screen. Their sums must not
/// leave the range of whole numbers.
const FAR: f32 = 1e7;

/// The pen on its way along a text.
#[derive(Clone, Copy, Default)]
struct Pen {
    natural: f32,
    limit: f32,
    last: Option<char>,
}

impl Pen {
    /// Passes a character. Returns where it starts and which sign it is.
    fn pass(&mut self, (face, source): (&Face, &Source), c: char, table: bool) -> (f32, Step) {
        let mut step = face.step(source, c);
        let mut at = self.natural;
        if table && c.is_ascii_digit() {
            // Digits stand in the middle of equal cells and are not kerned.
            at += (face.digit.natural - step.natural) / 2.;
            (step.natural, step.limit) = (face.digit.natural, face.digit.limit);
            self.last = None;
        } else {
            let kern = self.last.map_or(0., |l| source.kern(l, c) * face.size);
            self.natural += kern;
            at += kern;
            self.last = Some(c);
        }
        self.natural += step.natural;
        self.limit += step.limit;
        (at, step)
    }
    fn width(&self) -> f32 {
        self.natural.min(self.limit)
    }
    /// How much closer the letters move so that the text keeps its limit.
    fn squeeze(&self) -> f32 {
        if self.natural > self.limit && self.natural > 0. {
            self.limit / self.natural
        } else {
            1.
        }
    }
}

/// The letters of one text, from left to right.
pub(in crate::gate) struct Lay<'a, 't> {
    letters: &'a mut Letters,
    brush: Brush,
    color: u32,
    chars: Chars<'t>,
    pen: Pen,
    /// Pixels per unit of the pen.
    scale: f32,
    x: f32,
    y: i32,
}

impl Iterator for Lay<'_, '_> {
    type Item = Quad;
    fn next(&mut self) -> Option<Quad> {
        loop {
            let c = self.chars.next()?;
            let style = self.brush.style;
            let (at, step) = self.pen.pass(self.letters.face(style), c, style.table);
            let Some(sign) = step.sign else {
                continue;
            };
            // Snap to the nearest start inside a pixel that is painted.
            let stride = i32::from(self.brush.stride);
            let per = f32::from(STEPS) / stride as f32;
            let at = (self.x + at * self.scale) * per;
            let at = at.clamp(-FAR, FAR).round() as i32 * stride;
            let steps = i32::from(STEPS);
            let part = at.rem_euclid(steps) as u8;
            if let Some(p) = self.letters.place(&self.brush, sign, part) {
                let [_, _, w, h] = p.src;
                return Some(Quad {
                    dst: [
                        at.div_euclid(steps) + p.left,
                        self.y + p.top,
                        w as i32,
                        h as i32,
                    ],
                    src: p.src,
                    color: self.color,
                });
            }
        }
    }
}

impl Letters {
    fn pen(&self, text: &str, style: Style) -> Pen {
        let mut pen = Pen::default();
        for c in text.chars() {
            pen.pass(self.face(style), c, style.table);
        }
        pen
    }

    /// Length of a text in units of the windows, never more than today.
    pub fn width(&self, text: &str, style: impl Into<Style>) -> f32 {
        let style = style.into();
        self.pen(text, style).width() * style.times()
    }

    /// Length the font itself would give the text, without the limit.
    #[cfg(test)]
    pub(super) fn natural(&self, text: &str, style: Style) -> f32 {
        self.pen(text, style).natural * style.times()
    }

    /// Lays a text on the line `at`, given in pixels of the screen. The line
    /// is moved to the nearest whole pixel.
    pub fn lay<'a, 't>(
        &'a mut self,
        text: &'t str,
        style: impl Into<Style>,
        color: u32,
        at: (f32, f32),
        align: Align,
    ) -> Lay<'a, 't> {
        let style = style.into();
        let pen = self.pen(text, style);
        let scale = style.times() * self.scale;
        let back = match align {
            Align::Left => 0.,
            Align::Center => 0.5,
            Align::Right => 1.,
        };
        Lay {
            brush: self.brush(style),
            color,
            chars: text.chars(),
            pen: Pen::default(),
            scale: scale * pen.squeeze(),
            x: at.0 - pen.width() * scale * back,
            y: at.1.clamp(-FAR, FAR).round() as i32,
            letters: self,
        }
    }

    /// The style in which a text fills `width`, up to `most` times its size.
    pub fn filling(&self, text: &str, style: impl Into<Style>, width: f32, most: f32) -> Style {
        let style = style.into();
        let now = self.width(text, style);
        if now <= 0. {
            return style;
        }
        style.zoom((width / now).min(most))
    }

    /// Breaks a text at spaces so that no line is longer than `width`. A word
    /// longer than that is cut.
    pub fn wrap<'t>(&self, text: &'t str, style: impl Into<Style>, width: f32) -> Vec<&'t str> {
        let style = style.into();
        let width = width / style.times();
        let mut out = vec![];
        for mut rest in text.split('\n') {
            loop {
                let mut pen = Pen::default();
                let mut space = None;
                let mut split = rest.len();
                for (i, c) in rest.char_indices() {
                    if c.is_whitespace() && i > 0 {
                        space = Some(i);
                    }
                    pen.pass(self.face(style), c, style.table);
                    if pen.width() > width && !c.is_whitespace() {
                        split = space.unwrap_or(if i == 0 { c.len_utf8() } else { i });
                        break;
                    }
                }
                out.push(rest[..split].trim_end());
                rest = rest[split..].trim_start();
                if rest.is_empty() {
                    break;
                }
            }
        }
        out
    }

    /// The text itself, or its beginning with dots if it is too long.
    pub fn shorten<'t>(&self, text: &'t str, style: impl Into<Style>, width: f32) -> Cow<'t, str> {
        let style = style.into();
        if self.width(text, style) <= width {
            return text.into();
        }
        let room = self.width("...", style) <= width;
        let dots = if room { "..." } else { "" };
        let (mut pen, mut end) = (Pen::default(), 0);
        for (i, c) in text.char_indices() {
            // The beginning and the dots together: apart, each may be shorter.
            let mut whole = pen;
            for d in dots.chars() {
                whole.pass(self.face(style), d, style.table);
            }
            let fits = whole.width() * style.times() <= width;
            if !fits {
                break;
            }
            if !text[..i].ends_with(char::is_whitespace) {
                end = i;
            }
            pen.pass(self.face(style), c, style.table);
        }
        format!("{}{dots}", &text[..end]).into()
    }

    fn bit(&self, bit: &Bit, style: Style) -> f32 {
        match *bit {
            Bit::Text(t, _) => self.width(t, style),
            Bit::Picture(_, w, _) | Bit::Gap(w) => w,
            Bit::Key(t, _) => {
                let least = self.heights(style).capital + PLATE.1 * 2.;
                (self.width(t, style) + PLATE.0 * 2.).max(least)
            }
        }
    }
    /// Length of a mixed line.
    pub fn width_of(&self, line: &[Bit], style: impl Into<Style>) -> f32 {
        let style = style.into();
        line.iter().map(|b| self.bit(b, style)).sum()
    }

    /// Lays a mixed line and adds what it is made of to `out`.
    pub fn lay_line(
        &mut self,
        line: &[Bit],
        style: impl Into<Style>,
        at: (f32, f32),
        align: Align,
        out: &mut Vec<Piece>,
    ) {
        let style = style.into();
        let s = self.scale;
        let y = at.1.round();
        let mut x = at.0
            - match align {
                Align::Left => 0.,
                Align::Center => self.width_of(line, style) * s / 2.,
                Align::Right => self.width_of(line, style) * s,
            };
        let capital = self.heights(style).capital;
        for bit in line {
            let wide = self.bit(bit, style) * s;
            match *bit {
                Bit::Text(t, color) => {
                    out.extend(
                        self.lay(t, style, color, (x, y), Align::Left)
                            .map(Piece::Letter),
                    );
                }
                Bit::Picture(id, _, h) => {
                    let top = (y - (capital + h) / 2. * s).round();
                    out.push(Piece::Picture(id, [x.round(), top, wide, h * s]));
                }
                Bit::Key(t, color) => {
                    let (top, tall) = (y - (capital + PLATE.1) * s, (capital + PLATE.1 * 2.) * s);
                    out.push(Piece::Key([
                        x.round(),
                        top.round(),
                        wide.round(),
                        tall.round(),
                    ]));
                    let middle = (x + wide / 2., y);
                    out.extend(
                        self.lay(t, style, color, middle, Align::Center)
                            .map(Piece::Letter),
                    );
                }
                Bit::Gap(_) => {}
            }
            x += wide;
        }
    }

    /// Breaks a mixed text into lines at spaces, gaps and line ends.
    pub fn wrap_line<'t>(
        &self,
        text: &[Bit<'t>],
        style: impl Into<Style>,
        width: f32,
    ) -> Vec<Vec<Bit<'t>>> {
        let mut w = Wrap {
            letters: self,
            style: style.into(),
            width,
            text,
            out: vec![],
            line: vec![],
            space: vec![],
            word: vec![],
        };
        for (i, bit) in text.iter().enumerate() {
            let Bit::Text(t, _) = bit else {
                if matches!(bit, Bit::Gap(_)) {
                    w.end_word();
                    w.space.push((i, 0..0));
                } else {
                    w.word.push((i, 0..0));
                }
                continue;
            };
            for (at, c) in t.char_indices() {
                let here = (i, at..at + c.len_utf8());
                if c == '\n' {
                    w.end_word();
                    w.end_line();
                } else if c.is_whitespace() {
                    w.end_word();
                    grow(&mut w.space, here);
                } else {
                    grow(&mut w.word, here);
                }
            }
        }
        w.end_word();
        w.end_line();
        w.out
    }
}

/// A piece of one of the bits: its number, and for a text the bytes.
type Span = (usize, Range<usize>);

fn grow(spans: &mut Vec<Span>, (i, r): Span) {
    match spans.last_mut() {
        Some((j, last)) if *j == i && last.end == r.start && !r.is_empty() => last.end = r.end,
        _ => spans.push((i, r)),
    }
}

struct Wrap<'a, 't> {
    letters: &'a Letters,
    style: Style,
    width: f32,
    text: &'a [Bit<'t>],
    out: Vec<Vec<Bit<'t>>>,
    line: Vec<Span>,
    /// What stands between the line and the next word.
    space: Vec<Span>,
    word: Vec<Span>,
}

impl<'t> Wrap<'_, 't> {
    fn bits(&self, spans: &[Span]) -> Vec<Bit<'t>> {
        let cut = |(i, r): &Span| match &self.text[*i] {
            Bit::Text(t, color) => Bit::Text(&t[r.clone()], *color),
            other => other.clone(),
        };
        spans.iter().map(cut).collect()
    }
    fn fits(&self, spans: &[Span]) -> bool {
        self.letters.width_of(&self.bits(spans), self.style) <= self.width
    }

    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let word = std::mem::take(&mut self.word);
        let space = std::mem::take(&mut self.space);
        let mut joined = self.line.clone();
        for s in space.into_iter().chain(word.iter().cloned()) {
            grow(&mut joined, s);
        }
        if self.fits(&joined) {
            self.line = joined;
            return;
        }
        if !self.line.is_empty() {
            self.end_line();
        }
        if self.fits(&word) {
            self.line = word;
        } else {
            self.cut(word);
        }
    }

    /// A word that is longer than a line fills it letter by letter.
    fn cut(&mut self, word: Vec<Span>) {
        for (i, r) in word {
            let Bit::Text(t, _) = &self.text[i] else {
                self.push((i, r));
                continue;
            };
            for (at, c) in t[r.clone()].char_indices() {
                let at = r.start + at;
                self.push((i, at..at + c.len_utf8()));
            }
        }
    }
    fn push(&mut self, s: Span) {
        let mut longer = self.line.clone();
        grow(&mut longer, s.clone());
        if self.line.is_empty() || self.fits(&longer) {
            self.line = longer;
        } else {
            self.end_line();
            self.line.push(s);
        }
    }

    fn end_line(&mut self) {
        self.space.clear();
        let line = std::mem::take(&mut self.line);
        self.out.push(self.bits(&line));
    }
}
