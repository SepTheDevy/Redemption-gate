//! Text measurement, overflow and scrolling shared by menu and roll cards.
use super::*;
use std::ops::Range;

// Keep the unshortened text attached to its own draw call. Two labels can
// have identical visible prefixes, even in the same row of a panel.
pub(in crate::gate) trait Caption {
    fn shown(&self) -> &str;
    fn original(&self) -> Option<&str> {
        None
    }
}
impl Caption for str {
    fn shown(&self) -> &str {
        self
    }
}
impl Caption for String {
    fn shown(&self) -> &str {
        self
    }
}
impl<T: Caption + ?Sized> Caption for &T {
    fn shown(&self) -> &str {
        (*self).shown()
    }
    fn original(&self) -> Option<&str> {
        (*self).original()
    }
}
pub(in crate::gate) struct Fitted<'a> {
    text: &'a str,
    short: Option<String>,
}
impl std::ops::Deref for Fitted<'_> {
    type Target = str;
    fn deref(&self) -> &str {
        self.shown()
    }
}
impl Caption for Fitted<'_> {
    fn shown(&self) -> &str {
        self.short.as_deref().unwrap_or(self.text)
    }
    fn original(&self) -> Option<&str> {
        self.short.as_ref().map(|_| self.text)
    }
}

pub(in crate::gate) fn wrap_text(
    text: &str,
    width: i32,
    measure: impl Fn(&str) -> i32,
) -> Vec<String> {
    let mut out = vec![];
    for mut rest in text.split('\n') {
        loop {
            let mut last_space = None;
            let mut split = rest.len();
            for (i, ch) in rest.char_indices() {
                if ch.is_whitespace() && i > 0 {
                    last_space = Some(i);
                }
                if measure(&rest[..i + ch.len_utf8()]) > width {
                    split = last_space.unwrap_or(if i == 0 { ch.len_utf8() } else { i });
                    break;
                }
            }
            out.push(rest[..split].trim_end().to_owned());
            if split == rest.len() {
                break;
            }
            rest = rest[split..].trim_start();
            if rest.is_empty() {
                break;
            }
        }
    }
    out
}

#[derive(Default, Debug)]
pub(in crate::gate) struct TipFrame {
    /// In the units of the first windows, for the pointer.
    pub rect: Box2,
    /// The same in the units of the card, see [`Canvas::draw_tip`].
    own: Box2,
    pub dock: Option<Box2>,
    pub offset: usize,
    pub max: usize,
    stride: isize,
}
impl TipFrame {
    pub fn scroll(&mut self, direction: i32) {
        self.offset = self
            .offset
            .saturating_add_signed(-self.stride * direction.signum() as isize)
            .min(self.max);
    }

    /// Show whole rows, including variable-height dice and headings. Clamp
    /// the last page against the end so its last line is always reachable.
    pub fn visible(&mut self, heights: &[i32], space: i32) -> Range<usize> {
        let fit = |used: &mut i32, h: &i32| {
            *used += h;
            (*used <= space).then_some(())
        };
        // Even a small map information panel must not skip rows on a tick.
        let tallest = heights.iter().copied().max().unwrap_or(1);
        self.stride = (space / tallest).clamp(1, 3) as isize;
        let tail = heights.iter().rev().scan(0, fit).count();
        self.max = heights.len().saturating_sub(tail.max(1));
        self.offset = self.offset.min(self.max);
        self.offset..self.offset + heights[self.offset..].iter().scan(0, fit).count()
    }

    pub fn place(
        &mut self,
        c: &Canvas,
        [mut x, mut y, w, h]: Box2,
        pinned: Option<Box2>,
        bottom: i32,
    ) -> Box2 {
        let [_, _, width, height] = c.whole();
        let [old_x, old_y, old_w, old_h] = self.own;
        if old_w > 0 {
            // Moving onto a card can add rows. Expand around the old box so
            // that a stationary cursor cannot drop out of the expanded card.
            x = old_x + (old_w - w) / 2;
            y = old_y + (old_h - h) / 2;
        }
        if let Some([l, t, dw, _]) = c.card(self.dock) {
            x = l + (dw - w) / 2;
            y = t;
        }
        x = x.clamp(8, (width - w - 8).max(8));
        y = y.clamp(8, (height.min(bottom) - h - 8).max(8));
        if let Some([l, t, pw, ph]) = pinned
            && x < l + pw + 8
            && x + w > l
            && y < t + ph
            && y + h > t
            && l + pw + w + 16 <= width
        {
            x = l + pw + 8;
        }
        self.own = [x, y, w, h];
        self.rect = c.absolute(self.own);
        self.own
    }

    pub fn scrollbar(&self, c: &mut Canvas, header: i32, footer: i32, count: usize) {
        if self.max == 0 {
            return;
        }
        let [x, y, w, h] = self.own;
        let extent = h - header - footer - 12;
        let thumb = ((count - self.max) as i32 * extent / count as i32).max(12);
        let top = y + header + (extent - thumb) * self.offset as i32 / self.max as i32;
        c.rect([x + w - 11, y + header, 3, extent], EDGE);
        c.rect([x + w - 11, top, 3, thumb], AMBER);
    }
}

impl Canvas<'_> {
    pub fn fit<'a>(&self, s: &'a str, font: impl Into<Style>, w: i32) -> Fitted<'a> {
        let style = font.into();
        let long = self.long(style, s);
        let short = (long - 0.02 > w as f32).then(|| {
            let kit = &*self.kit;
            let room = w as f32 * self.unit / kit.letters.scale();
            kit.letters.shorten(s, self.cut(style), room).into_owned()
        });
        #[cfg(test)]
        if let Some(short) = &short {
            crate::gate::ui::check::ink::cut(s, short);
        }
        Fitted { text: s, short }
    }

    pub fn wrap(&self, text: &str, font: impl Into<Style>, width: i32) -> Vec<String> {
        let letters = &self.kit.letters;
        let room = width as f32 * self.unit / letters.scale();
        letters
            .wrap(text, self.cut(font.into()), room)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// A box of the first windows in the units of now.
    pub fn card(&self, r: Option<Box2>) -> Option<Box2> {
        let by = self.view.scale / self.unit;
        if by == 1. {
            return r;
        }
        r.map(|r| r.map(|v| (v as f32 * by).round() as i32))
    }

    /// Draws a card. It has its own unit: a card has room to grow where a
    /// window of fixed size has none.
    pub fn draw_tip(
        &mut self,
        tip: &Tooltip,
        frame: &mut TipFrame,
        unpin: Option<&str>,
        tray: Option<i32>,
        pinned: Option<Box2>,
    ) {
        let [.., width, height] = self.whole();
        let most = (width as f32 / 640.).min(height as f32 / 400.);
        let most = frame.dock.map_or(most, |r| most.min(r[2] as f32 / 210.));
        let wish = self.view.text * self.view.free / self.view.scale;
        let scope = Scope {
            unit: Some(self.view.scale * wish.min(most).max(1.)),
            ..Scope::default()
        };
        self.flowing = true;
        self.scoped(scope, |c| {
            let tray = c.card(tray.map(|top| [0, top, 0, 0])).map(|r| r[1]);
            let pinned = c.card(pinned);
            c.card_at(tip, frame, unpin, tray, pinned);
        });
        self.flowing = false;
    }
    fn card_at(
        &mut self,
        tip: &Tooltip,
        frame: &mut TipFrame,
        unpin: Option<&str>,
        tray: Option<i32>,
        pinned: Option<Box2>,
    ) {
        let dock = self.card(frame.dock);
        if let Some(peek) = &tip.peek {
            peek.draw(self, frame, unpin, tray, pinned);
            return;
        }
        let [_, _, width, height] = self.whole();
        let icon_pad = if tip.badge.is_some() { 35 } else { 0 };
        let more_pad = tip
            .more
            .as_ref()
            .map_or(0, |key| (self.width(SMALL, key) + 17).max(36));
        let content_width = tip
            .lines
            .iter()
            .map(|s| self.width(BODY, s))
            .max()
            .unwrap_or(0)
            .max(self.width(TITLE, &tip.title) + icon_pad + more_pad)
            .clamp(150, dock.map_or(425.min(width - 52), |r| r[2] - 36));
        let title = self.wrap(&tip.title, TITLE, content_width - icon_pad - more_pad);
        let mut lines = Vec::new();
        // Keep the first heading line visible while scrolling, including
        // when an unusually long title occupies more than a screen.
        for s in title.iter().skip(1) {
            lines.push((s.clone(), tip.accent, TITLE, 23));
        }
        for (i, line) in tip.lines.iter().enumerate() {
            let color = if i == 0 {
                IVORY
            } else if line.starts_with("V20 ") {
                SILVER
            } else {
                DIM
            };
            lines.extend(
                self.wrap(line, BODY, content_width)
                    .into_iter()
                    .map(|s| (s, color, BODY, 19)),
            );
        }
        let [sx, sy, sw, sh] = self.card(Some(tip.source)).unwrap_or_default();
        let footer = if unpin.is_some() { 19 } else { 0 };
        let base = 52 + footer;
        let heights: Vec<_> = lines.iter().map(|row| row.3).collect();
        let above_tray = tray.filter(|&top| sy >= top - 4 && top >= 160);
        let bottom = above_tray.map_or(height, |top| top - 4);
        let max_height = dock.map_or(bottom - 16, |r| r[3]);
        let w = dock.map_or(content_width + 36, |r| r[2]);
        let h = if dock.is_some() {
            max_height
        } else {
            (base + heights.iter().sum::<i32>()).min(max_height)
        };
        let shown = frame.visible(&heights, h - base);
        let x = sx + sw / 2 - w / 2;
        let (x, y) = if unpin.is_some() {
            (92, 147)
        } else if let Some(top) = above_tray {
            (x, top - 12 - h)
        } else if sy > h + 18 {
            (x, sy - h - 10)
        } else if sy + sh + h + 18 < height {
            (x, sy + sh + 10)
        } else if sx > width / 2 {
            (sx - w - 10, sy - h / 2)
        } else {
            (sx + sw + 10, sy - h / 2)
        };
        let [x, y, w, h] = frame.place(self, [x, y, w, h], pinned, bottom);
        self.panel(frame.own);
        self.rect([x + 7, y + 11, 2, h - 22], tip.accent);
        if let Some(icon) = tip.badge {
            self.emblem(icon, [x + 13, y + 7, 33, 33], 1.2, tip.accent);
        }
        if let Some(key) = &tip.more {
            let r = [x + w - more_pad - 8, y + 14, more_pad - 7, 17];
            self.rect(r, INK);
            self.border(r, RIM);
            self.center(r[0] + r[2] / 2, y + 26, key, SILVER, SMALL);
        }
        self.txt(x + 16 + icon_pad, y + 29, &title[0], tip.accent, TITLE);
        let mut top = y + 37;
        for (line, ink, font, row_height) in &lines[shown] {
            self.txt(x + 16, top + row_height - 4, line, *ink, *font);
            top += row_height;
        }
        frame.scrollbar(self, 39, footer, heights.len());
        if let Some(key) = unpin {
            self.txt(x + 16, y + h - 10, &format!("{key}   Unpin"), MINT, SMALL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wraps_at_words_and_preserves_every_character_in_long_tokens() {
        let text = "Christof Initiative 13 = d10 [7] + rating 7 (Dex 4 + Wits 3) - 1 armour\nAéλφββββββββββββ";
        let lines = wrap_text(text, 12, |s| s.chars().count() as i32);
        assert!(lines.iter().all(|l| l.chars().count() <= 12));
        let squeeze = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(squeeze(text), squeeze(&lines.join("")));
        assert!(lines.iter().any(|s| s.contains("armour")));
        assert_eq!(
            wrap_text("aββ", 1, |s| s.chars().count() as i32),
            ["a", "β", "β"]
        );
    }
    #[test]
    fn last_scroll_page_includes_last_row_and_resets_for_short_cards() {
        let mut f = TipFrame::default();
        let heights = [21, 18, 28, 25, 25, 18, 28];
        assert_eq!(f.visible(&heights, 58), 0..2);
        f.scroll(-1);
        assert_eq!(f.visible(&heights, 58), 2..4);
        f.scroll(-1);
        assert_eq!(f.visible(&heights, 58), 4..6);
        f.scroll(-1);
        assert_eq!(f.visible(&heights, 58), 5..7);
        assert_eq!(f.visible(&heights[..1], 58), 0..1);
        assert_eq!(f.max, 0);
    }
}
