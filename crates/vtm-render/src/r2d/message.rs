//! Screen messages: image size, strips, content, position and fades.

use vtm_formats::nfd::Font;

use super::image::{CopyMode, UiImage, UiMode, copy_into};
use super::mapping::VIRTUAL_W;
use super::quad::{ImageId, UiQuad, component};
use super::text::{ColourTables, text_width};
use super::textbox::TextBox;

/// Widest strip texture and tallest strip texture.
pub const STRIP_MAX: u32 = 256;
/// Narrowest strip texture.
pub const STRIP_MIN_W: u32 = 2;
/// Lowest strip texture.
pub const STRIP_MIN_H: u32 = 2;

/// The maximum number of lines `m` of the game's own message creators: the version line of the
/// main menu, a location caption and a credit line hold 1, the end-game notices 2. A script's `DisplayFloatText`
/// passes its own `maxLines`.
pub const MAX_LINES_VERSION: i32 = 1;
pub const MAX_LINES_CAPTION: i32 = 1;
pub const MAX_LINES_CREDIT: i32 = 1;
pub const MAX_LINES_ENDGAME: i32 = 2;

/// The image size of a message: height = (m + 1) · size, m the creator's maximum number of lines;
/// width = the text width of the text the message is created with (trailing blanks included), at most 640.
/// The height is 0 or less for m ≤ −1 (such a message draws nothing).
pub fn message_size(font: &Font, text: &[u8], max_lines: i32) -> (i32, i32) {
    let size = font.nominal_size;
    let w = text_width(font, text).min(VIRTUAL_W);
    (w, max_lines.saturating_add(1).saturating_mul(size))
}

/// One strip of a message image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strip {
    /// Offset from the message's left edge.
    pub x: i32,
    pub tex_w: u32,
    pub tex_h: u32,
    /// Width of the strip's quad: min(texture width, remaining width).
    pub quad_w: i32,
}

fn pow2_at_least(v: u32, min: u32, max: u32) -> u32 {
    v.max(min).next_power_of_two().min(max)
}

/// The strips of a `w × h` message: from the left, each texture the smallest power of two at least the remaining
/// width (2 .. 256) by the smallest power of two at least the height (2 .. 256); the next strip starts after the full
/// texture width. A message whose height (or width) is 0 or less has no strips (it draws nothing, §9 "Height 0 or
/// less").
pub fn strips(w: i32, h: i32) -> Vec<Strip> {
    let mut out = Vec::new();
    if w <= 0 || h <= 0 {
        return out;
    }
    let tex_h = pow2_at_least(h as u32, STRIP_MIN_H, STRIP_MAX);
    let mut x = 0;
    while x < w {
        let remaining = (w - x) as u32;
        let tex_w = pow2_at_least(remaining, STRIP_MIN_W, STRIP_MAX);
        out.push(Strip {
            x,
            tex_w,
            tex_h,
            quad_w: (tex_w as i32).min(w - x),
        });
        x += tex_w as i32;
    }
    out
}

/// The message image: transparent, `lines[0]` (the text the message is created with) added as the first
/// line of a bottom-up box of the image size (`maxitems` = m, no wrapping) in the default colour, then any further
/// lines its creator adds to the box afterwards (the hint line of an end-game notice), the line height being the
/// font's size. So a one-row message has its pen at (0, height − size), or at (0, floor(size / 4)) when that is less
/// (m = 0). `None` when the image would be empty (height or width 0 or less): the message draws nothing; the original
/// stops for m ≤ −2, which is implementation-defined.
pub fn message_image(
    font: &Font,
    lines: &[&[u8]],
    size: (i32, i32),
    max_lines: i32,
    mode: UiMode,
    tables: &mut ColourTables,
) -> Option<UiImage> {
    if size.0 <= 0 || size.1 <= 0 {
        return None;
    }
    let mut img = UiImage::new(mode.generated_format(), size.0 as u32, size.1 as u32);
    let mut tb = message_box(font, size, max_lines);
    for line in lines {
        tb.add_line(font, line, None);
    }
    tb.draw(&mut img, font, tables);
    Some(img)
}

/// The text box of a message image.
pub fn message_box(font: &Font, size: (i32, i32), max_lines: i32) -> TextBox {
    let mut tb = TextBox::new(size.0, size.1, font.nominal_size, 0);
    tb.max_items = usize::try_from(max_lines).unwrap_or(0);
    tb
}

/// The strip images of a message image (plain copies, §9).
pub fn strip_images(img: &UiImage) -> Vec<(Strip, UiImage)> {
    strips(img.width as i32, img.height as i32)
        .into_iter()
        .map(|s| {
            let mut t = UiImage::new(img.format, s.tex_w, s.tex_h);
            // Same format: a plain copy of the words.
            let _ = copy_into(&mut t, img, -s.x, 0, CopyMode::Replace);
            (s, t)
        })
        .collect()
}

/// The timing of a message, in real-time milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub start_ms: f64,
    pub end_ms: f64,
    pub fade_in_ms: f64,
    pub fade_out_ms: f64,
    /// Vertical speed in layout units per second (y up).
    pub speed: f64,
}

/// A screen message on screen: its strips, position and fade state.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenMessage {
    /// Creation order (messages are drawn newest first).
    pub serial: u64,
    /// Layout position (y up) of the message image's bottom left corner at its start.
    pub pos: (f64, f64),
    pub size: (i32, i32),
    pub timing: Timing,
    /// The strips with the image identifiers their textures are drawn from.
    pub strips: Vec<(Strip, ImageId)>,
    /// The last alpha computed.
    pub alpha: u8,
}

impl ScreenMessage {
    pub fn new(
        serial: u64,
        pos: (f64, f64),
        size: (i32, i32),
        timing: Timing,
        strips: Vec<(Strip, ImageId)>,
    ) -> ScreenMessage {
        ScreenMessage {
            serial,
            pos,
            size,
            timing,
            strips,
            // A message without fade-in starts at 255.
            alpha: 255,
        }
    }

    /// Whether the message has ended at `now_ms` (expired messages are removed before drawing).
    pub fn expired(&self, now_ms: f64) -> bool {
        now_ms >= self.timing.end_ms
    }

    /// Evaluates the alpha once for the frame at `now_ms` and returns it.
    pub fn update_alpha(&mut self, now_ms: f64) -> u8 {
        let t = now_ms - self.timing.start_ms;
        let r = self.timing.end_ms - now_ms;
        if t < self.timing.fade_in_ms {
            self.alpha = component(255.0 * t / self.timing.fade_in_ms);
        } else if r < self.timing.fade_out_ms {
            self.alpha = component(255.0 * r / self.timing.fade_out_ms);
        }
        self.alpha
    }

    /// The layout position at `now_ms`: moved vertically by speed · seconds.
    pub fn position(&self, now_ms: f64) -> (f64, f64) {
        let secs = (now_ms - self.timing.start_ms) / 1000.0;
        (self.pos.0, self.pos.1 + self.timing.speed * secs)
    }

    /// The strip quads at `now_ms` with the current alpha (the shadow pass is added by the draw list, §10.1).
    pub fn quads(&self, now_ms: f64) -> Vec<UiQuad> {
        let mut out = Vec::new();
        self.quads_into(now_ms, &mut out);
        out
    }

    /// [`ScreenMessage::quads`] into a kept list (cleared first; performance phase 2d).
    pub fn quads_into(&self, now_ms: f64, out: &mut Vec<UiQuad>) {
        out.clear();
        let (x, y) = self.position(now_ms);
        out.extend(self.strips.iter().filter_map(|(s, id)| {
            UiQuad::layout(
                *id,
                (x + f64::from(s.x)) as f32,
                y as f32,
                s.quad_w,
                self.size.1,
                (s.tex_w, s.tex_h),
                self.alpha,
            )
        }));
    }
}
