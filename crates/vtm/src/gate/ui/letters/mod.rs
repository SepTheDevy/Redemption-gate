//! Letters that are sharp at every size. Outlines come from a font on this
//! computer or are traced from the pictures the game ships, and are painted
//! exactly for the pixels of the screen.
//!
//! Lengths of texts are in units of the windows and do not depend on the size
//! of the screen. No text gets longer than it is in the game's own pictures,
//! so whatever fits today still fits.
#[cfg(test)]
mod checks;
mod face;
mod gpos;
#[cfg(test)]
mod hostile;
mod lay;
mod raster;
mod rebuild;
mod shape;
mod sheet;
mod signs;
mod source;
mod system;
#[cfg(test)]
mod testfont;
#[cfg(test)]
mod tests;
mod ttf;

pub(in crate::gate) use lay::Align;
// Lines with keys and pictures between the words are for the windows to come.
#[allow(unused_imports)]
pub(in crate::gate) use lay::{Bit, Piece, Quad};
#[cfg(test)]
use sheet::Changes;
pub(in crate::gate) use sheet::Sheet;

use super::super::canvas::{BODY, CAPS, DISPLAY, SMALL, TITLE};
use face::{Face, Rise};
use sheet::{Key, Place};
use source::{Sign, Source, Traced};
use std::{rc::Rc, sync::Arc};
use vtm_formats::nfd;

/// The picture fonts of the game in the order of the face numbers, with their
/// size in case one is missing.
const TODAY: [(&[u8], f32); 5] = [
    (b"defaultFont10", 10.3),
    (b"defaultFont15", 15.2),
    (b"morpheus20", 20.),
    (b"defaultFont20", 20.3),
    (b"morpheus15", 15.),
];
/// Text of the new windows: plain, strong and slanted. It is as long as its
/// typeface wants, and one unit of its size is one unit of the window.
pub(in crate::gate) const PLAIN: usize = TODAY.len();
pub(in crate::gate) const STRONG: usize = PLAIN + 1;
pub(in crate::gate) const LEAN: usize = PLAIN + 2;
/// The size these three have before they are zoomed.
pub(in crate::gate) const SIZE: f32 = 16.;
/// How far slanted letters lean, for one unit of height.
const SLANT: f32 = 0.2;
/// Zoom is kept in steps this small.
const FINE: f32 = 64.;
/// Letters wider apart than this share one picture for all starts in a pixel.
const HALVES: f32 = 18.;
const WHOLES: f32 = 36.;
/// A nearly full sheet is not emptied again within this many frames.
const REST: u32 = 600;

/// A face at a size. Any of the numbers of the faces turns into one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::gate) struct Style {
    face: u8,
    zoom: u16,
    table: bool,
}

impl From<usize> for Style {
    fn from(face: usize) -> Self {
        Self {
            face: face.min(LEAN) as u8,
            zoom: FINE as u16,
            table: false,
        }
    }
}

impl Style {
    /// Larger or smaller than the face usually is.
    pub fn zoom(self, by: f32) -> Self {
        let zoom = (f32::from(self.zoom) * by).clamp(1., FINE * 16.) as u16;
        // Not a number becomes nothing, and nothing has no lines to break.
        let zoom = zoom.max(1);
        Self { zoom, ..self }
    }
    /// One of the five faces, for a check of the lettering.
    #[cfg(test)]
    pub fn face(self) -> usize {
        self.face.into()
    }
    /// All digits take the same width, for columns of numbers.
    pub fn table(self) -> Self {
        Self {
            table: true,
            ..self
        }
    }
    fn times(self) -> f32 {
        f32::from(self.zoom) / FINE
    }
}

/// Heights of a style in units of the windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Heights {
    pub small: f32,
    pub capital: f32,
}

pub(in crate::gate) struct Letters {
    faces: Vec<Face>,
    sources: Vec<Source>,
    sheet: Sheet,
    /// Frames since the sheet was emptied.
    frames: u32,
    scale: f32,
}

impl Letters {
    /// `font` hands out the picture fonts of the game by name. Headings are
    /// traced in the background from here on.
    pub fn load(mut font: impl FnMut(&[u8]) -> Option<Rc<nfd::Font>>) -> Self {
        let today = TODAY.map(|(name, _)| font(name));
        let all = Self::build(&today, system::body());
        for s in &all.sources {
            if let Source::Traced(t) = s {
                t.hurry();
            }
        }
        all
    }

    fn build(today: &[Option<Rc<nfd::Font>>; 5], body: Option<system::Found>) -> Self {
        let traced = |order: &[usize]| {
            let font = order.iter().find_map(|i| today[*i].as_deref());
            font.map(|f| Source::Traced(Arc::new(Traced::new(f))))
        };
        let same = body.as_ref().is_none_or(|b| b.same);
        let (body, plain) = body.map_or((None, None), |b| (Some(b.face), b.plain));
        let installed = |f| Source::Installed(Box::new(f));
        let body = body.map(installed);
        let body = body.or_else(|| traced(&[DISPLAY, BODY, SMALL, TITLE, CAPS]));
        let mut sources = vec![body.unwrap_or_else(|| Source::Traced(Arc::new(Traced::empty())))];
        sources.extend(traced(&[TITLE, CAPS]));
        let faces = TODAY.iter().enumerate().map(|(i, (_, size))| {
            let heading = i == TITLE || i == CAPS;
            let from = if heading { sources.len() - 1 } else { 0 };
            let source = (from, &sources[from]);
            Face::new(source, today[i].as_deref(), *size, heading || same)
        });
        let mut faces: Vec<_> = faces.collect();
        let strong = Face::new((0, &sources[0]), None, SIZE, same);
        // A computer without the plain weight shows everything strong.
        let light = plain.map_or(0, |p| {
            sources.push(installed(p));
            sources.len() - 1
        });
        let light = || Face::new((light, &sources[light]), None, SIZE, same);
        faces.extend([light(), strong, light()]);
        Self {
            faces,
            sheet: Sheet::new(2048, 256, 4096),
            frames: 0,
            scale: 1.,
            sources,
        }
    }

    /// Pixels per unit of the windows. A new size empties the sheet.
    pub fn set_scale(&mut self, scale: f32) {
        let scale = scale.clamp(0.25, 16.);
        if scale.is_finite() && scale != self.scale {
            self.scale = scale;
            self.sheet.empty();
        }
    }
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Call before the first letter of a frame. Rectangles from earlier frames
    /// are void when this returns true: the sheet was full and starts again.
    /// In a full sheet letters are missing already, so it starts again before,
    /// but not all the time if a single frame needs that much.
    pub fn begin(&mut self) -> bool {
        self.frames = self.frames.saturating_add(1);
        let again = self.sheet.full() || (self.sheet.nearly_full() && self.frames > REST);
        if again {
            self.sheet.empty();
            self.frames = 0;
        }
        again
    }
    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }
    pub fn sheet_mut(&mut self) -> &mut Sheet {
        &mut self.sheet
    }

    pub fn heights(&self, style: impl Into<Style>) -> Heights {
        let style = style.into();
        let face = &self.faces[usize::from(style.face)];
        let size = face.size * style.times();
        Heights {
            small: face.small * size,
            capital: face.capital * size,
        }
    }

    /// Paints everything these texts need, so that no frame has to.
    pub fn prepare<'t>(&mut self, texts: impl IntoIterator<Item = (&'t str, Style)>) {
        for (text, style) in texts {
            let brush = self.brush(style);
            for c in text.chars() {
                let (face, source) = self.face(style);
                let Some(sign) = face.step(source, c).sign else {
                    continue;
                };
                for step in (0..raster::STEPS).step_by(usize::from(brush.stride)) {
                    self.place(&brush, sign, step);
                }
            }
        }
    }

    fn face(&self, style: Style) -> (&Face, &Source) {
        let face = &self.faces[usize::from(style.face)];
        (face, &self.sources[face.source])
    }

    fn brush(&self, style: Style) -> Brush {
        let (face, source) = self.face(style);
        let rise = Rise::new(face, face.size * style.times() * self.scale);
        let small = face.small * rise.scale;
        Brush {
            style,
            rise,
            stride: match small {
                s if s <= HALVES => 1,
                s if s <= WHOLES => 2,
                _ => 4,
            },
            // Traced letters are as strong as their pictures already.
            bold: match source {
                Source::Installed(_) => bold(small / self.scale, self.scale),
                Source::Traced(_) => 0.,
            },
        }
    }

    fn place(&mut self, brush: &Brush, sign: Sign, step: u8) -> Option<Place> {
        let key = Key {
            face: brush.style.face,
            zoom: brush.style.zoom,
            sign: sign.0,
            step,
        };
        if let Some(found) = self.sheet.find(&key) {
            return found;
        }
        if self.sheet.full() {
            return None;
        }
        let (_, source) = self.face(brush.style);
        let mut shape = source.shape(sign);
        let lean = if usize::from(brush.style.face) == LEAN {
            SLANT
        } else {
            0.
        };
        shape.map(|x, y| ((x + y * lean) * brush.rise.scale, brush.rise.y(y)));
        let paint = raster::Paint {
            width: 1.,
            height: 1.,
            step,
            bold: brush.bold,
        };
        self.sheet.add(key, raster::paint(&shape, paint))
    }
}

/// Extra width of upright strokes in pixels. Light letters on dark stone look
/// thinner than they are, and the smaller the more. With this the text has as
/// much ink as in the game's own pictures, whose strokes were filled up to
/// whole pixels. `small` is the height of small letters in the windows.
fn bold(small: f32, scale: f32) -> f32 {
    if small <= 0. {
        return 0.;
    }
    (12. / (small * small)).min(0.42) * scale.max(0.25).powf(0.7)
}

/// How the letters of one style are painted at the size of the screen.
#[derive(Clone, Copy)]
struct Brush {
    style: Style,
    rise: Rise,
    /// Every how many quarters of a pixel a letter may start.
    stride: u8,
    bold: f32,
}
