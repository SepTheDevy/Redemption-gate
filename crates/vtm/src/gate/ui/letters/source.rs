//! Where the shapes of a face come from: a font file of this computer, or the
//! letter pictures of the game, traced once and then kept.
use super::{
    rebuild::{self, Grey},
    shape::Outline,
    signs,
    ttf::{self, plain_letter},
};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicUsize, Ordering},
};
use vtm_formats::nfd;

/// A sign of a source. Signs that are drawn here instead of taken from the
/// font carry their character above this bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sign(pub u32);
const DRAWN: u32 = 1 << 24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cell {
    pub sign: Sign,
    /// Way to the next letter, in units of the source.
    pub advance: f32,
}

pub(super) enum Source {
    Installed(Box<ttf::Face>),
    Traced(Arc<Traced>),
}

/// The bytes that stand for a character in the pictures of the game.
pub(super) fn bytes(c: char) -> ([u8; 3], usize) {
    let one = |b: u8| ([b, 0, 0], 1);
    match c {
        '−' | '–' | '—' => one(b'-'),
        '→' => ([b'-', b'>', 0], 2),
        '←' => ([b'<', b'-', 0], 2),
        '…' => (*b"...", 3),
        '’' | '‘' => one(b'\''),
        '“' | '”' | '„' => one(b'"'),
        '•' => one(b'*'),
        '\u{a0}' => one(b' '),
        _ => one(u8::try_from(c)
            .or_else(|_| u8::try_from(plain_letter(c)))
            .unwrap_or(b'?')),
    }
}

impl Source {
    pub fn cell(&self, c: char) -> Cell {
        if signs::drawn(c, self) {
            return Cell {
                sign: Sign(DRAWN | c as u32),
                advance: signs::advance(c, self),
            };
        }
        match self {
            Source::Installed(f) => {
                let plain = || f.glyph(char::from(bytes(c).0[0]));
                let glyph = f.glyph(c).or_else(plain).or_else(|| f.glyph('?'));
                Cell {
                    sign: Sign(glyph.unwrap_or(0).into()),
                    advance: f.advance(glyph.unwrap_or(0)),
                }
            }
            Source::Traced(t) => {
                let code = bytes(c).0[0];
                Cell {
                    sign: Sign(code.into()),
                    advance: t.cells[usize::from(code)].advance,
                }
            }
        }
    }

    /// Whether the font itself holds this character.
    pub fn holds(&self, c: char) -> bool {
        match self {
            Source::Installed(f) => f.glyph(c).is_some(),
            Source::Traced(_) => u8::try_from(c).is_ok(),
        }
    }

    pub fn kern(&self, a: char, b: char) -> f32 {
        match self {
            Source::Installed(f) => f.kern(a, b),
            Source::Traced(_) => 0.,
        }
    }

    pub fn shape(&self, sign: Sign) -> Outline {
        if sign.0 & DRAWN != 0 {
            let c = char::from_u32(sign.0 & !DRAWN).unwrap_or('?');
            return signs::shape(c, self);
        }
        match self {
            Source::Installed(f) => u16::try_from(sign.0)
                .ok()
                .and_then(|g| f.outline(g).ok())
                .unwrap_or_default(),
            Source::Traced(t) => t.shape(sign.0 as u8).clone(),
        }
    }
    pub fn letter(&self, c: char) -> Outline {
        self.shape(self.cell(c).sign)
    }

    /// Lowest point of a letter, below the line if negative.
    pub fn lowest(&self, c: char) -> f32 {
        match self {
            Source::Installed(_) => self.letter(c).bounds().map_or(0., |b| b[1]),
            // The pictures of the game end on whole pixels already.
            Source::Traced(_) => 0.,
        }
    }

    /// Height of a letter above the line.
    pub fn height(&self, c: char) -> f32 {
        match self {
            Source::Installed(_) => self.letter(c).bounds().map_or(0., |b| b[3]),
            Source::Traced(t) => {
                let cell = &t.cells[usize::from(bytes(c).0[0])];
                cell.lift + cell.grey.h as f32
            }
        }
    }
}

#[derive(Default)]
struct Picture {
    grey: Grey,
    left: f32,
    /// Lower edge of the picture above the line.
    lift: f32,
    advance: f32,
}

/// The letters of one bitmap font of the game with their outlines.
pub(super) struct Traced {
    cells: Vec<Picture>,
    shapes: Vec<OnceLock<Outline>>,
    next: AtomicUsize,
}

impl Traced {
    pub fn new(font: &nfd::Font) -> Self {
        Self {
            cells: (0..=255).map(|c| picture(font, c)).collect(),
            shapes: (0..=255).map(|_| OnceLock::new()).collect(),
            next: AtomicUsize::new(0),
        }
    }

    /// Stands in when the game data holds no font at all.
    pub fn empty() -> Self {
        Self {
            cells: (0..=255).map(|_| Picture::default()).collect(),
            shapes: (0..=255).map(|_| OnceLock::new()).collect(),
            next: AtomicUsize::new(0),
        }
    }

    fn shape(&self, code: u8) -> &Outline {
        self.shapes[usize::from(code)].get_or_init(|| {
            let cell = &self.cells[usize::from(code)];
            let mut o = rebuild::trace(&cell.grey, &rebuild::TUNE);
            o.map(|x, y| (x + cell.left, y + cell.lift));
            o
        })
    }

    /// Traces all letters on a few threads of their own. Tracing takes some
    /// milliseconds a letter, too long for the frame that first shows it.
    pub fn hurry(self: &Arc<Self>) {
        let spare = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
        for _ in 0..spare.clamp(1, 4) {
            let all = self.clone();
            let work = move || {
                loop {
                    // Printable codes first, they are the ones in use.
                    let i = all.next.fetch_add(1, Ordering::Relaxed);
                    let Ok(code) = u8::try_from(i) else { return };
                    all.shape(code.wrapping_add(b' '));
                }
            };
            // Without a thread the letters are traced when they are needed.
            let _ = std::thread::Builder::new()
                .name("letters".into())
                .spawn(work);
        }
    }
}

fn picture(font: &nfd::Font, code: u8) -> Picture {
    let g = font.glyph(code);
    let size = |v: i32| usize::try_from(v).unwrap_or(0).min(256);
    let drawn = g.present() && font.draws(code);
    let (w, h) = if drawn {
        (size(g.width), size(g.height))
    } else {
        (0, 0)
    };
    let mut ink = Vec::with_capacity(w * h);
    for y in (0..h).rev() {
        for x in 0..w {
            let v = font.coverage(code, x as i32, y as i32).unwrap_or(0);
            ink.push(f32::from(v) / 255.);
        }
    }
    Picture {
        grey: Grey { w, h, ink },
        left: g.x_offset as f32,
        lift: g.y_offset as f32,
        advance: if g.present() { g.advance as f32 } else { 0. },
    }
}
