//! Text boxes: lines, rows, layout, scrolling and wrapping.

use std::collections::VecDeque;

use vtm_formats::nfd::Font;

use super::image::UiImage;
use super::text::{ColourTables, DEFAULT_TEXT_COLOUR, TextResult, draw_text, text_width};

/// `textboxflags` value 1: rows centred.
pub const FLAG_CENTRE: u32 = 1;
/// `textboxflags` value 2: the scroll offset centres the block.
pub const FLAG_SCROLL_CENTRE: u32 = 2;
/// `textboxflags` value 4: rows wrapped at the box width.
pub const FLAG_WRAP: u32 = 4;
/// `textboxflags` value 8: top-down layout.
pub const FLAG_TOP_DOWN: u32 = 8;

/// The default text colour of a box with `tbtextcolor=n1,n2,n3`: (r, g, b) = (n3, n2, n1).
pub fn tb_text_colour(n: [u8; 3]) -> [u8; 3] {
    [n[2], n[1], n[0]]
}

/// One line of a text box: its rows and colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub rows: Vec<Vec<u8>>,
    pub colour: [u8; 3],
}

/// A row placed in the box image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedRow {
    pub pen: (i32, i32),
    pub colour: [u8; 3],
    pub text: Vec<u8>,
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\r' | b'\t' | b'\n')
}

/// Wraps one piece of text into rows no wider than `width`. A row starts at a character s and
/// is measured one advance at a time; while it does not overflow, every non-blank character after s that is directly
/// followed by a blank (whether or not that blank fits) becomes its break point. At the first character c that makes
/// it **wider** than `width` (an exact fit is not cut) the row ends with its break point, or else before c (keeping
/// any blanks before c, which count in its width). The next row starts after the row's end with blanks skipped;
/// blanks at the start of the piece are kept. A single character wider than the box (outside the format: the original
/// never finishes) is emitted as its own row and wrapping continues after it.
pub fn wrap(font: &Font, piece: &[u8], width: i32) -> Vec<Vec<u8>> {
    let adv = |c: u8| font.glyph(c).advance;
    let mut rows = Vec::new();
    let mut start = 0;
    while start < piece.len() {
        let mut w = 0;
        let mut cut = None;
        for k in start..piece.len() {
            let a = adv(piece[k]);
            if w + a > width {
                // The row would become wider than the box: cut after the last non-blank character followed by a
                // blank (the overflowing character included), not counting the row's first character; else before
                // the overflowing character (a lone character wider than the box makes its own row).
                let brk = (start + 2..=k)
                    .rev()
                    .find(|&j| !is_blank(piece[j - 1]) && is_blank(piece[j]));
                cut = Some(match brk {
                    Some(j) => j,
                    None if k == start => k + 1,
                    None => k,
                });
                break;
            }
            w += a;
        }
        let Some(end) = cut else {
            rows.push(piece[start..].to_vec());
            break;
        };
        rows.push(piece[start..end].to_vec());
        // Blanks at the start of the next row are skipped.
        start = end;
        while start < piece.len() && is_blank(piece[start]) {
            start += 1;
        }
    }
    rows
}

/// A text box (`textbox`, `textlistbox`, `edit`, the box of a screen message).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBox {
    pub width: i32,
    pub height: i32,
    /// The font's size field (10, 15 or 20): the height of one row.
    pub line_height: i32,
    /// `textboxflags`.
    pub flags: u32,
    /// `itemspacing` (an int).
    pub item_spacing: i32,
    /// `maxitems` (0 = no limit).
    pub max_items: usize,
    /// The colour of lines added without one.
    pub text_colour: [u8; 3],
    pub lines: VecDeque<Line>,
    pub scroll: i32,
}

impl TextBox {
    pub fn new(width: i32, height: i32, line_height: i32, flags: u32) -> TextBox {
        TextBox {
            width,
            height,
            line_height,
            flags,
            item_spacing: 0,
            max_items: 0,
            text_colour: DEFAULT_TEXT_COLOUR,
            lines: VecDeque::new(),
            scroll: 0,
        }
    }

    fn quarter(&self) -> i32 {
        self.line_height.div_euclid(4)
    }

    fn line_height_of(&self, l: &Line) -> i32 {
        l.rows.len() as i32 * self.line_height
    }

    /// Splits a text into rows: at every line feed, empty pieces dropped; an empty text is one empty row; with
    /// value 4 each piece is wrapped.
    pub fn rows_of(&self, font: &Font, text: &[u8]) -> Vec<Vec<u8>> {
        if text.is_empty() {
            return vec![Vec::new()];
        }
        let wrapping = self.flags & FLAG_WRAP != 0;
        let pieces = text.split(|&byte| byte == b'\n');
        pieces
            .filter(|piece| !piece.is_empty())
            .flat_map(|piece| match wrapping {
                true => wrap(font, piece, self.width),
                false => vec![piece.to_vec()],
            })
            .collect()
    }

    /// Adds a line (oldest first), in `colour` or the box colour; drops the oldest beyond `max_items`; sets the
    /// scroll offset.
    pub fn add_line(&mut self, font: &Font, text: &[u8], colour: Option<[u8; 3]>) {
        let rows = self.rows_of(font, text);
        self.lines.push_back(Line {
            rows,
            colour: colour.unwrap_or(self.text_colour),
        });
        if self.max_items > 0 {
            while self.lines.len() > self.max_items {
                self.lines.pop_front();
            }
        }
        let ys = self.line_ys();
        let (Some(&newest), Some(&oldest)) = (ys.last(), ys.first()) else {
            return;
        };
        self.scroll = if self.flags & FLAG_SCROLL_CENTRE != 0 {
            let oldest_h = self.line_height_of(&self.lines[0]);
            let sum = newest + self.height - oldest - oldest_h;
            // trunc toward zero (Rust integer division).
            -(sum / 2)
        } else if newest < self.quarter() {
            self.quarter() - newest
        } else {
            0
        };
    }

    /// The line y of every line, oldest first, without the scroll offset.
    pub fn line_ys(&self) -> Vec<i32> {
        let n = self.lines.len();
        let mut ys = vec![0; n];
        if self.flags & FLAG_TOP_DOWN != 0 {
            let mut y = self.quarter();
            for i in (0..n).rev() {
                if i + 1 < n {
                    y = y + self.line_height_of(&self.lines[i + 1]) + self.item_spacing;
                }
                ys[i] = y;
            }
        } else {
            let mut y = 0;
            for (i, (line, slot)) in self.lines.iter().zip(ys.iter_mut()).enumerate() {
                let h = self.line_height_of(line);
                y = if i == 0 {
                    self.height - h
                } else {
                    y - self.item_spacing - h
                };
                *slot = y;
            }
        }
        ys
    }

    /// The rows of the visible lines with their pens.
    pub fn placed_rows(&self, font: &Font) -> Vec<PlacedRow> {
        let mut out = Vec::new();
        let top_down = self.flags & FLAG_TOP_DOWN != 0;
        for (line, y) in self.lines.iter().zip(self.line_ys()) {
            let h = self.line_height_of(line);
            let e = y + self.scroll;
            let visible = if top_down {
                e + h < self.height && e + h >= 0
            } else {
                e < self.height && e + h >= 0
            };
            if !visible {
                continue;
            }
            let n = line.rows.len() as i32;
            for (k, row) in line.rows.iter().enumerate() {
                let pen_y = e + (n - 1 - k as i32) * self.line_height;
                let pen_x = if self.flags & FLAG_CENTRE != 0 {
                    // trunc toward zero.
                    (self.width - text_width(font, row)) / 2
                } else {
                    0
                };
                out.push(PlacedRow {
                    pen: (pen_x, pen_y),
                    colour: line.colour,
                    text: row.clone(),
                });
            }
        }
        out
    }

    /// Draws the visible rows into `img` (the box image, already reset by §6 item 5). A box whose size has a width or
    /// height of 0 or less draws nothing.
    pub fn draw(
        &self,
        img: &mut UiImage,
        font: &Font,
        tables: &mut ColourTables,
    ) -> Vec<TextResult> {
        if self.width <= 0 || self.height <= 0 {
            return Vec::new();
        }
        self.placed_rows(font)
            .into_iter()
            .map(|r| draw_text(img, font, &r.text, r.pen, r.colour, tables))
            .collect()
    }
}
