//! A line to write into and everything that scrolls.
use super::super::{
    field::Entry,
    spot::{self, Id, Track, Traits},
};
use super::{Edge, Feel, Paint, Rect, blend, hue::*, inner, plain, sign::Sign};

/// The room a scroll bar takes at the right side, its gap included.
pub(in crate::gate) const BAR: f32 = 18.;

impl Paint<'_, '_> {
    /// The search field of a window. Its text and focus live in the interface.
    pub fn search(&mut self, r: Rect, win: super::super::window::Win, hint: &str) {
        self.search_in(r, spot::Field::Search(win), hint);
    }
    pub fn search_in(&mut self, r: Rect, field: spot::Field, hint: &str) {
        let entry = self.ui.entry(field).clone();
        let focus = self.ui.focus == Some(field);
        self.field(r, Id::Field(field), &entry, hint, focus, Some(Sign::Search));
    }
    pub fn field(
        &mut self,
        r: Rect,
        id: Id,
        entry: &Entry,
        hint: &str,
        focus: bool,
        sign: Option<Sign>,
    ) -> Feel {
        let feel = self.spot(r, id, Traits::TIP, None);
        let one = self.one();
        self.fill(r, 0xe8060509);
        self.fill([r[0], r[1] + one, r[2], 2.], 0xa0000000);
        let line = blend(0xff77758a, IVORY, feel.hot);
        self.border(r, if focus { IVORY } else { line });
        if focus {
            self.border(inner(r, one), 0xffb01e39);
        }
        let mut at = r[0] + 10.;
        if let Some(sign) = sign {
            let side = (r[3] * 0.52).round();
            let tint = if focus { IVORY } else { 0xffb7b4c3 };
            self.c
                .sign(sign, [at, r[1] + (r[3] - side) / 2., side, side], tint);
            at += side + 8.;
        }
        let room = [at, r[1], r[0] + r[2] - 9. - at, r[3]];
        let text = entry.text();
        if text.is_empty() {
            let ink = plain(16., 0xffb5b2c2);
            // In a narrow field "Search" alone, rather than half a sentence.
            let whole = self.wide(hint, ink) <= room[2];
            let short = hint.split(' ').next().filter(|_| !whole);
            self.say(room, short.unwrap_or(hint), ink);
        }
        if focus || !text.is_empty() {
            self.typed(room, entry, &text, focus);
        }
        feel
    }
    fn typed(&mut self, r: Rect, entry: &Entry, text: &str, focus: bool) {
        let ink = plain(16., IVORY);
        let upto = |p: &Self, n: usize| {
            let end = text.char_indices().nth(n).map_or(text.len(), |c| c.0);
            p.wide(&text[..end], ink)
        };
        let caret = upto(self, entry.caret());
        // The place of the caret stays in sight, in a long text as well.
        let away = (caret + 3. - r[2]).max(0.);
        let (from, to) = entry.chosen();
        let chosen = (from != to && focus).then(|| [upto(self, from), upto(self, to)]);
        let long = self.wide(text, ink);
        let blink = (self.now / 530).is_multiple_of(2);
        self.cut(r, |p| {
            let x = r[0] - away;
            let high = 23_f32.min(r[3] - 6.);
            let y = r[1] + (r[3] - high) / 2.;
            if let Some([a, b]) = chosen {
                p.fill([x + a, y, b - a, high], 0xff782a41);
            }
            p.say([x, r[1], long + 2., r[3]], text, ink);
            if focus && blink {
                p.fill([x + caret, y + 1., 1.5, high - 2.], IVORY);
            }
        });
    }

    /// A part that scrolls: `full` is the height of its content, `draw` gets
    /// the box of the content, already moved, and what is seen of it. What is
    /// far outside need not be drawn. The bar stands at the right side of `r`.
    pub fn scroll<R>(
        &mut self,
        track: Track,
        r: Rect,
        full: f32,
        draw: impl FnOnce(&mut Paint<'_, '_>, Rect, [f32; 2]) -> R,
    ) -> R {
        let at = self.scrolled(track, r[3], full);
        let bar = full > r[3] + 0.5;
        let view = [r[0], r[1], if bar { r[2] - BAR } else { r[2] }, r[3]];
        // The wheel works between the cells as well.
        let ground = Id::Block(self.spots.surface());
        let old = self.spots.enter_wheel(track);
        self.spots.put(r, ground, Traits::NONE);
        // Frames around the cells at the border stay whole.
        let wide = [view[0] - 4., view[1] - 3., view[2] + 8., view[3] + 6.];
        let result = self.cut(wide, |p| {
            let area = [view[0], view[1] - at, view[2], full.max(view[3])];
            draw(p, area, [r[1], r[1] + r[3]])
        });
        if bar {
            self.rail([r[0] + r[2] - 10., r[1], 10., r[3]], track, at);
        }
        self.spots.leave(old);
        result
    }
    /// Tells the length to the interface and asks where the content stands. On
    /// whole pixels, so that nothing trembles while it glides.
    fn scrolled(&mut self, track: Track, view: f32, full: f32) -> f32 {
        self.ui.scrolls.measure(track, view, full);
        let span = self.ui.motion.span(super::super::ease::SCROLL);
        let at = self.ui.scrolls.get(track).at(self.now, span);
        let u = self.c.unit();
        (at * u).round() / u
    }
    fn rail(&mut self, r: Rect, track: Track, at: f32) {
        let (from, long) = self.ui.scrolls.get(track).thumb(r[3], at);
        self.put(r, Id::Rail(track), Traits::SLIDE);
        let middle = r[0] + r[2] / 2.;
        self.fill([middle - 1., r[1], 2., r[3]], 0xff3a3845);
        let thumb = [r[0] + 1., r[1] + from, 8., long];
        let feel = self.feel(Id::Thumb(track));
        self.put(
            [r[0] - 4., thumb[1], r[2] + 4., long],
            Id::Thumb(track),
            Traits::SLIDE,
        );
        let hot = feel.hot.max(if feel.sunk { 1. } else { 0. });
        let (a, b) = (
            blend(0xff77758a, 0xffb7b4c3, hot),
            blend(0xffcfceda, IVORY, hot),
        );
        let (area, u) = (self.c.area(thumb), self.c.unit());
        let round = 4. * u;
        let f = self.c.frame();
        f.rounded(
            [area[0] - 1., area[1] - 1., area[2] + 2., area[3] + 2.],
            round + 1.,
            NIGHT,
            0.,
            0,
        );
        f.rounded_gradient(area, round, [a, b, b, a], 0., 0);
        // Three notches in the middle.
        if long >= 40. {
            for n in -1..=1 {
                let y = thumb[1] + long / 2. + 4. * n as f32;
                self.fill([thumb[0] + 2., y, 4., 1.], 0xff34313f);
            }
        }
    }
    /// The colours of a block, for a caller that draws its own.
    pub fn tint(feel: Feel, on: bool, off: bool) -> u32 {
        Edge {
            hot: if off { 0. } else { feel.hot },
            on,
            off,
            ..Edge::default()
        }
        .text()
    }
}
