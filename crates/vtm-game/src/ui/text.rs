//! Text boxes, text list boxes and edit fields: lines, rows, vertical layout,
//! scrolling, the hover line and the selection.

use std::ops::Range;
use std::rc::Rc;

use vtm_formats::nfd;

/// Textbox flag: centre rows horizontally.
pub const TB_CENTRE: u32 = 0x1;
/// Textbox flag: fixed, vertically centred block.
pub const TB_FIXED: u32 = 0x2;
/// Textbox flag: word wrap.
pub const TB_WRAP: u32 = 0x4;
/// Textbox flag: newest line at the bottom.
pub const TB_BOTTOM: u32 = 0x8;
/// Textbox flag: the list ignores the cursor.
pub const TB_NO_CURSOR: u32 = 0x10;

/// The default text colour.
pub const DEFAULT_TEXT: [u8; 3] = [240, 240, 240];
/// The default selected-line colour.
pub const DEFAULT_SEL: [u8; 3] = [255, 0, 0];
/// The default hover-line colour.
pub const DEFAULT_CUR: [u8; 3] = [255, 255, 0];
/// The default edit-field limit.
pub const EDIT_LIMIT: usize = 511;

/// A font as the text rules see it: the nominal size is the row height; widths are `nfd` §4.
#[derive(Clone, Default)]
pub struct Metrics {
    pub font: Option<Rc<nfd::Font>>,
}

impl Metrics {
    /// Row height = the font's nominal size (0 without a font).
    pub fn size(&self) -> i32 {
        self.font.as_ref().map_or(0, |f| f.nominal_size)
    }

    pub fn width(&self, text: &[u8]) -> i64 {
        self.font.as_ref().map_or(0, |f| f.text_width(text))
    }
}

/// One line of a text box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: Vec<u8>,
    pub color: [u8; 3],
}

/// A [`Placed`] line whose rows are kept apart ([`TextBox::layout_into`]): `rows` indexes the row list, each row a
/// byte range of the line's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub y: i32,
    pub height: i32,
    pub rows: Range<usize>,
}

/// Where a line stands (box-local, origin bottom left, y up, unscrolled): it occupies `[y, y + height)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub y: i32,
    pub height: i32,
    /// The rows, top row first.
    pub rows: Vec<Vec<u8>>,
}

fn is_white(c: u8) -> bool {
    matches!(c, b' ' | b'\r' | b'\t' | b'\n')
}

/// The rows of one piece (a line split at LF) under word wrap to `width`, appended to `rows` as byte ranges of
/// the line's text, `base` being the piece's start in it (performance phase 2d: the rows are never copied).
fn wrap_piece_into(
    piece: &[u8],
    base: usize,
    width: i64,
    m: &Metrics,
    rows: &mut Vec<Range<usize>>,
) {
    let first = rows.len();
    let mut rest = piece;
    // Where `rest` starts in the line's text.
    let mut at_rest = base;
    loop {
        if rest.is_empty() {
            if rows.len() == first {
                rows.push(at_rest..at_rest);
            }
            return;
        }
        // The first character whose advance makes the row wider than the box.
        let mut cut = None;
        for i in 0..rest.len() {
            if m.width(&rest[..=i]) > width {
                cut = Some(i);
                break;
            }
        }
        let Some(i) = cut else {
            rows.push(at_rest..at_rest + rest.len());
            return;
        };
        // The last word end before it: a non-white character followed by white space; the first character never
        // counts.
        let end = (1..i)
            .rev()
            .find(|&k| !is_white(rest[k]) && is_white(rest[k + 1]));
        let at = match end {
            Some(k) => k + 1,
            // No word end: cut before that character (at least one character per row).
            None => i.max(1),
        };
        rows.push(at_rest..at_rest + at);
        rest = &rest[at..];
        at_rest += at;
        while let Some((&c, r)) = rest.split_first() {
            if is_white(c) {
                rest = r;
                at_rest += 1;
            } else {
                break;
            }
        }
        if rest.is_empty() {
            return;
        }
    }
}

/// The rows of a line's text: pieces at LF, each wrapped with flag `0x4`.
pub fn rows_of(text: &[u8], flags: u32, box_width: i32, m: &Metrics) -> Vec<Vec<u8>> {
    let mut rows = Vec::new();
    row_ranges_into(text, flags, box_width, m, &mut rows);
    rows.into_iter().map(|r| text[r].to_vec()).collect()
}

/// [`rows_of`] as byte ranges of `text`, appended to `rows` (performance phase 2d).
pub fn row_ranges_into(
    text: &[u8],
    flags: u32,
    box_width: i32,
    m: &Metrics,
    rows: &mut Vec<Range<usize>>,
) {
    let mut start = 0;
    for piece in text.split(|&c| c == b'\n') {
        if flags & TB_WRAP != 0 {
            wrap_piece_into(piece, start, i64::from(box_width), m, rows);
        } else {
            rows.push(start..start + piece.len());
        }
        start += piece.len() + 1;
    }
}

/// Sets the `y` of every line from its height: flag `0x8` the newest line at the bottom, older lines
/// upwards; otherwise the first line at the top, later lines downwards. `lines` gives each line's `y` and height.
fn place_lines<'a>(
    g: BoxGeom,
    size: i32,
    lines: impl DoubleEndedIterator<Item = (&'a mut i32, i32)>,
) {
    if g.flags & TB_BOTTOM != 0 {
        let q = size / 4;
        let mut y = q;
        // The newest line first, older lines upwards.
        for (py, height) in lines.rev() {
            *py = y;
            y = *py + height + g.spacing;
        }
    } else {
        let mut prev: Option<i32> = None;
        for (py, height) in lines {
            *py = match prev {
                None => g.height - height,
                Some(p) => p - g.spacing - height,
            };
            prev = Some(*py);
        }
    }
}

/// The state of a text box, text list box or edit field.
#[derive(Clone, Debug, Default)]
pub struct TextBox {
    pub lines: Vec<Line>,
    /// Scroll offset S (lines are drawn at Y + S).
    pub scroll: i32,
    pub selected: Option<usize>,
    pub hover_line: Option<usize>,
}

/// The geometry a text box needs from its element.
#[derive(Clone, Copy, Debug)]
pub struct BoxGeom {
    pub width: i32,
    pub height: i32,
    pub flags: u32,
    pub spacing: i32,
    pub max_items: i32,
}

impl TextBox {
    /// The placement of every line.
    pub fn layout(&self, g: BoxGeom, m: &Metrics) -> Vec<Placed> {
        let size = m.size();
        let mut ranges = Vec::new();
        let mut out: Vec<Placed> = self
            .lines
            .iter()
            .map(|l| {
                ranges.clear();
                row_ranges_into(&l.text, g.flags, g.width, m, &mut ranges);
                let rows: Vec<Vec<u8>> =
                    ranges.iter().map(|r| l.text[r.clone()].to_vec()).collect();
                Placed {
                    y: 0,
                    height: rows.len() as i32 * size,
                    rows,
                }
            })
            .collect();
        place_lines(g, size, out.iter_mut().map(|p| (&mut p.y, p.height)));
        out
    }

    /// [`TextBox::layout`] into kept lists (performance phase 2d): one [`Span`] per line in `spans`, its rows as byte
    /// ranges of the line's text in `rows`; both are cleared first.
    pub fn layout_into(
        &self,
        g: BoxGeom,
        m: &Metrics,
        spans: &mut Vec<Span>,
        rows: &mut Vec<Range<usize>>,
    ) {
        spans.clear();
        rows.clear();
        let size = m.size();
        for l in &self.lines {
            let first = rows.len();
            row_ranges_into(&l.text, g.flags, g.width, m, rows);
            spans.push(Span {
                y: 0,
                height: (rows.len() - first) as i32 * size,
                rows: first..rows.len(),
            });
        }
        place_lines(g, size, spans.iter_mut().map(|p| (&mut p.y, p.height)));
    }

    /// The largest scroll offset: max(0, q − Y_newest).
    pub fn max_scroll(&self, g: BoxGeom, m: &Metrics) -> i32 {
        let q = m.size() / 4;
        match self.layout(g, m).last() {
            Some(p) => (q - p.y).max(0),
            None => 0,
        }
    }

    /// Sets the scroll offset, clamped to the scroll range (flag `0x2`: fixed centred offset).
    pub fn set_scroll(&mut self, s: i32, g: BoxGeom, m: &Metrics) {
        if g.flags & TB_FIXED != 0 {
            self.scroll = self.fixed_scroll(g, m);
            return;
        }
        self.scroll = s.clamp(0, self.max_scroll(g, m));
    }

    fn fixed_scroll(&self, g: BoxGeom, m: &Metrics) -> i32 {
        let placed = self.layout(g, m);
        let (Some(first), Some(last)) = (placed.first(), placed.last()) else {
            return 0;
        };
        let f = g.height - (first.y + first.height - last.y);
        -(f / 2)
    }

    /// Adds a line (removing the oldest first at `maxitems`) and scrolls to the newest line.
    pub fn add_line(&mut self, line: Line, g: BoxGeom, m: &Metrics) {
        if g.max_items > 0 && self.lines.len() >= g.max_items as usize {
            self.lines.remove(0);
            self.selected = match self.selected {
                Some(0) | None => None,
                Some(i) => Some(i - 1),
            };
            self.hover_line = None;
        }
        self.lines.push(line);
        let s = self.max_scroll(g, m);
        self.set_scroll(s, g, m);
    }

    /// Removes every line.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.scroll = 0;
        self.selected = None;
        self.hover_line = None;
    }

    /// Whether a placed line is drawn at the current scroll.
    pub fn is_drawn(&self, p: &Placed, g: BoxGeom) -> bool {
        self.is_drawn_at(p.y, p.height, g)
    }

    /// [`TextBox::is_drawn`] of a line placed at `y` with `height` (a [`Span`]).
    pub fn is_drawn_at(&self, y: i32, height: i32, g: BoxGeom) -> bool {
        let y = y + self.scroll;
        if g.flags & TB_BOTTOM != 0 {
            0 <= y + height && y + height < g.height
        } else {
            y < g.height && y + height >= 0
        }
    }

    /// The hover line for the cursor row `r` relative to the box's bottom edge: the first drawn line whose interior
    /// contains it (strict inequalities, §5.5).
    pub fn line_at(&self, r: i32, g: BoxGeom, m: &Metrics) -> Option<usize> {
        self.layout(g, m).iter().position(|p| {
            let y = p.y + self.scroll;
            self.is_drawn(p, g) && y < r && r < y + p.height
        })
    }

    /// A screen selects a line itself: select it and scroll so that it shows.
    pub fn select(&mut self, index: Option<usize>, g: BoxGeom, m: &Metrics) {
        self.selected = index.filter(|&i| i < self.lines.len());
        let Some(i) = self.selected else { return };
        let placed = self.layout(g, m);
        let p = &placed[i];
        let s = if p.y > 0 {
            g.height - p.height - p.y
        } else {
            p.y - p.height
        };
        self.set_scroll(s, g, m);
    }

    /// The bar range and value of a linked scroll bar: (Y_newest − q, 0, −S).
    pub fn bar_link(&self, g: BoxGeom, m: &Metrics) -> (i32, i32, i32) {
        let q = m.size() / 4;
        let min = self.layout(g, m).last().map_or(0, |p| p.y - q);
        (min, 0, -self.scroll)
    }

    /// Whether the box has scrolled-out content: its newest line lies below the bottom edge.
    pub fn has_scrolled_out(&self, g: BoxGeom, m: &Metrics) -> bool {
        self.layout(g, m).last().is_some_and(|p| p.y < 0)
    }
}

/// An edit field.
#[derive(Clone, Debug)]
pub struct Edit {
    pub text: Vec<u8>,
    pub limit: usize,
    /// The enter action the field's screen gave it (the console's).
    pub has_enter: bool,
    /// The field shows `*` for each character (a password field, `menus` §5.7; `mp screens` §6, §8.1).
    pub password: bool,
}

impl Default for Edit {
    fn default() -> Self {
        Edit {
            text: Vec::new(),
            limit: EDIT_LIMIT,
            has_enter: false,
            password: false,
        }
    }
}

/// What a typed character did to a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharEffect {
    /// Appended, removed, pasted or ignored: the field handled it.
    Edited,
    /// Tab: the focus moves.
    Tab,
    /// Enter with an enter action.
    Enter,
}

impl Edit {
    /// Applies a typed character; `clipboard` is the clipboard text for Ctrl+V (22).
    pub fn char(&mut self, c: u32, clipboard: Option<&[u8]>) -> CharEffect {
        match c {
            8 => {
                self.text.pop();
                CharEffect::Edited
            }
            9 => CharEffect::Tab,
            13 => {
                if self.has_enter {
                    CharEffect::Enter
                } else {
                    CharEffect::Edited
                }
            }
            22 => {
                if let Some(clip) = clipboard {
                    let first = clip
                        .split(|&b| b == b'\n' || b == b'\r')
                        .next()
                        .unwrap_or(&[]);
                    for &b in first {
                        if is_printable(u32::from(b)) && self.text.len() < self.limit {
                            self.text.push(b);
                        }
                    }
                }
                CharEffect::Edited
            }
            c if is_printable(c) => {
                if self.text.len() < self.limit
                    && let Ok(b) = u8::try_from(c)
                {
                    self.text.push(b);
                }
                CharEffect::Edited
            }
            _ => CharEffect::Edited,
        }
    }

    /// The text the field shows: its text, or a `*` for each character of a password field.
    pub fn shown(&self) -> std::borrow::Cow<'_, [u8]> {
        if self.password {
            std::borrow::Cow::Owned(vec![b'*'; self.text.len()])
        } else {
            std::borrow::Cow::Borrowed(&self.text)
        }
    }

    /// The x of the field's row (pane-local offset from the field's left edge, §5.7).
    pub fn row_x(&self, field_width: i32, centred: bool, m: &Metrics) -> i64 {
        let w = m.width(&self.shown());
        if centred {
            (i64::from(field_width) - w) / 2
        } else {
            (i64::from(field_width) - w - m.width(b"|")).min(0)
        }
    }

    /// Centre the field row vertically. The descenders extend q = trunc(size / 4) rows below the
    /// baseline. The pen position is y = q + trunc((field height − size) / 2),
    /// truncated toward zero. It depends on neither the text nor the cursor phase, so the blinking `|` never moves
    /// the row. A field lower than the font gives a band that overhangs it (cut by the field's image, `2d` §7.2);
    /// with an odd difference the odd row is at the top in both cases (a free row above a field one row higher than
    /// the font, an overhang of one row more above than below a lower field).
    pub fn row_y(field_height: i32, m: &Metrics) -> i32 {
        let size = m.size();
        size / 4 + (field_height - size) / 2
    }
}

/// A printable character: not a control character.
pub fn is_printable(c: u32) -> bool {
    c >= 32 && c != 127 && c <= 255
}
