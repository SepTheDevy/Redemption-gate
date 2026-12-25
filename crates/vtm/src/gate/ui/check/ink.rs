//! What one frame really shows, letter by letter, and which controls it lays
//! out under which cards. The canvas calls these hooks in the test build only.
//! All places are in the units of the first windows.
use crate::gate::{
    Action,
    canvas::{Box2, Point, inside},
};
use render::ui2d::Corner;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};

/// One text of a frame.
#[derive(Clone, Default)]
pub(in crate::gate) struct Word {
    pub text: String,
    pub color: u32,
    pub font: usize,
    /// Left, top, right and bottom of its inked pixels.
    pub span: [i32; 4],
    pub inked: u32,
    /// Pixels which a later shape, not a card, painted over.
    pub lost: u32,
    /// The colour below the text, when it stands on something solid.
    pub ground: Option<[f32; 3]>,
    /// The closest frame around its first letter.
    frame: Option<Box2>,
}
/// A control, with the number of cards that were painted before it.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Zone {
    pub rect: Box2,
    pub action: Action,
    pub cards: usize,
}
#[derive(Default)]
pub(in crate::gate) struct Ink {
    pub size: (i32, i32),
    /// Which text is seen at each pixel, counted from 1.
    seen: Vec<u16>,
    pen: u16,
    pub words: Vec<Word>,
    /// Pixels of a text which a later one wrote over.
    pub hits: BTreeMap<(u16, u16), u32>,
    frames: Vec<Box2>,
    /// Filled boxes, the last one on top. None is marble.
    floors: Vec<(Box2, Option<u32>)>,
    /// Whole texts next to their shortened form.
    pub short: Vec<(String, String)>,
    pub zones: Vec<Zone>,
    pub cards: Vec<Box2>,
    /// Alike for two frames that look alike.
    pub trace: u64,
}
thread_local! {
    static INK: RefCell<Ink> = RefCell::default();
    static DEAF: Cell<bool> = const { Cell::new(false) };
}
/// Nothing is recorded any more, for tests that measure time and memory.
pub(in crate::gate) fn deaf(on: bool) {
    DEAF.set(on);
}
fn note(f: impl FnOnce(&mut Ink)) {
    if !DEAF.get() {
        INK.with_borrow_mut(f);
    }
}
/// Letters below this many shared pixels only touch.
const TOUCH: u32 = 6;

pub(in crate::gate) fn sheet(w: u32, h: u32) {
    if DEAF.get() {
        return;
    }
    INK.set(Ink {
        size: (w as i32, h as i32),
        seen: vec![0; (w * h) as usize],
        ..Default::default()
    });
}
pub(in crate::gate) fn write(text: &str, color: u32, font: usize) {
    note(|k| {
        k.words.push(Word {
            text: text.into(),
            color,
            font,
            span: [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
            ..Default::default()
        });
        k.pen = k.words.len() as u16;
    });
}
/// The text is complete: find what it stands on and in.
pub(in crate::gate) fn wrote() {
    note(|k| {
        k.pen = 0;
        let Some(span) = k.words.last().filter(|w| w.inked > 0).map(|w| w.span) else {
            return;
        };
        let [l, t, _, b] = span;
        let near = k
            .frames
            .iter()
            .filter(|f| inside(**f, (l + 1, (t + b) / 2)));
        let frame = near.min_by_key(|f| f[2] * f[3]).copied();
        let ground = k.ground(span);
        if let Some(w) = k.words.last_mut() {
            (w.frame, w.ground) = (frame, ground);
        }
    });
}
/// The box of one letter. Its edge is only touched.
pub(in crate::gate) fn letter([x, y, w, h]: [f32; 4]) {
    let from = |v: f32| (v + 0.01).ceil() as i32;
    let to = |v: f32| (v - 0.01).floor() as i32;
    note(|k| {
        for j in from(y)..to(y + h).max(from(y) + 1) {
            for i in from(x)..to(x + w).max(from(x) + 1) {
                k.dot(i, j);
            }
        }
    });
}
/// One filled box.
pub(in crate::gate) fn fill(r: Box2, color: u32) {
    note(|k| {
        k.floors.push((r, Some(color)));
        if color >> 24 >= 200 {
            k.wipe(r, true);
        }
    });
}
pub(in crate::gate) fn stone(r: Box2) {
    note(|k| {
        k.floors.push((r, None));
        k.wipe(r, true);
    });
}
/// The middle of two colours.
pub(in crate::gate) fn between(a: u32, b: u32) -> u32 {
    (a & 0xfefe_fefe) / 2 + (b & 0xfefe_fefe) / 2
}
pub(in crate::gate) fn frame(r: Box2) {
    note(|k| {
        if r[2] > 12 && r[3] > 12 {
            // Half covered, it no longer frames anything.
            k.frames
                .retain(|&f| holds(f, r) || holds(r, f) || apart(f, r));
            k.frames.push(r);
        }
    });
}
/// A window painted over whatever stood there.
pub(in crate::gate) fn card(r: Box2) {
    note(|k| {
        k.frames.retain(|&f| holds(f, r) || apart(f, r));
        k.cards.push(r);
        k.wipe(r, false);
    });
}
pub(in crate::gate) fn zone(rect: Box2, action: Action) {
    note(|k| {
        let cards = k.cards.len();
        k.zones.push(Zone {
            rect,
            action,
            cards,
        });
    });
}
pub(in crate::gate) fn cut(whole: &str, short: &str) {
    note(|k| k.short.push((whole.into(), short.into())));
}
/// Whether the first box holds the second.
pub(in crate::gate) fn holds([x, y, w, h]: Box2, [a, b, c, d]: Box2) -> bool {
    a >= x && b >= y && a + c <= x + w && b + d <= y + h
}
pub(in crate::gate) fn apart([x, y, w, h]: Box2, [a, b, c, d]: Box2) -> bool {
    a >= x + w || x >= a + c || b >= y + h || y >= b + d
}

impl Ink {
    pub fn take() -> Self {
        INK.take()
    }
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        inside([0, 0, self.size.0, self.size.1], (x, y)).then(|| (y * self.size.0 + x) as usize)
    }
    /// The colour that covers the middle of a text from its first quarter to
    /// its last. None over the world and on marble.
    fn ground(&self, [l, t, r, b]: [i32; 4]) -> Option<[f32; 3]> {
        let (w, h) = ((r - l) / 4, (b - t) / 4);
        let core = [l + w, t + h, r - l - 2 * w, b - t - 2 * h];
        let mut now: Option<[f32; 3]> = None;
        for &(_, colour) in self.floors.iter().filter(|f| holds(f.0, core)) {
            let Some(c) = colour else {
                now = None;
                continue;
            };
            let part = [16, 8, 0].map(|bit| (c >> bit & 255) as f32);
            let a = (c >> 24) as f32 / 255.;
            now = if a > 0.98 {
                Some(part)
            } else {
                now.map(|n| [0, 1, 2].map(|k| n[k] + (part[k] - n[k]) * a))
            };
        }
        now
    }
    fn dot(&mut self, x: i32, y: i32) {
        let Some(at) = self.at(x, y) else {
            return;
        };
        let under = self.seen[at];
        let n = usize::from(self.pen) - 1;
        if under != 0 && self.words[usize::from(under) - 1].text != self.words[n].text {
            *self.hits.entry((under, self.pen)).or_default() += 1;
        }
        self.seen[at] = self.pen;
        let word = &mut self.words[n];
        word.inked += 1;
        let s = &mut word.span;
        *s = [s[0].min(x), s[1].min(y), s[2].max(x), s[3].max(y)];
    }
    fn wipe(&mut self, [x, y, w, h]: Box2, count: bool) {
        let (width, height) = self.size;
        let (left, right) = (x.clamp(0, width) as usize, (x + w).clamp(0, width) as usize);
        for j in y.clamp(0, height)..(y + h).clamp(0, height) {
            let row = j as usize * width as usize;
            for under in &mut self.seen[row + left..row + right] {
                if *under != 0 {
                    if count {
                        self.words[usize::from(*under) - 1].lost += 1;
                    }
                    *under = 0;
                }
            }
        }
    }
    /// Texts over other texts, outside their frame, off the screen or half hidden.
    pub fn faults(&self) -> Vec<String> {
        let word = |n: u16| &self.words[usize::from(n) - 1];
        let mut out: Vec<_> = self
            .hits
            .iter()
            .filter(|(_, n)| **n >= TOUCH)
            .map(|((a, b), _)| format!("\"{}\" over \"{}\"", word(*b).text, word(*a).text))
            .collect();
        for w in self.words.iter().filter(|w| w.inked > 0) {
            let [l, t, r, b] = w.span;
            if l <= 0 || t <= 0 || r >= self.size.0 - 1 || b >= self.size.1 - 1 {
                out.push(format!("\"{}\" touches the screen edge", w.text));
            }
            if let Some(f) = w.frame
                && (r >= f[0] + f[2] || b >= f[1] + f[3])
            {
                out.push(format!("\"{}\" leaves its frame", w.text));
            }
            if w.lost >= TOUCH && w.lost < w.inked {
                out.push(format!("\"{}\" is partly painted over", w.text));
            }
        }
        for w in &self.words {
            if w.inked == 0 && !w.text.trim().is_empty() {
                out.push(format!("\"{}\" is off the screen", w.text));
            }
        }
        out
    }
    /// The controls that the frame ended with. Some windows clear those of the
    /// layer below, so the last ones written are matched with the final list.
    pub fn live(&self, regions: &[(Box2, Action)]) -> Vec<Zone> {
        let mut all = self.zones.iter().rev();
        let mut out: Vec<_> = regions
            .iter()
            .rev()
            .map(|&(rect, action)| {
                let cards = all.find(|z| z.rect == rect).map_or(usize::MAX, |z| z.cards);
                Zone {
                    rect,
                    action,
                    cards,
                }
            })
            .collect();
        out.reverse();
        out
    }
    /// A card painted after the control, over its centre.
    pub fn buried(&self, z: &Zone) -> Option<Box2> {
        let at = middle(z.rect);
        let later = self.cards.get(z.cards.min(self.cards.len())..)?;
        later.iter().copied().find(|&c| inside(c, at))
    }
}
pub(in crate::gate) fn middle([x, y, w, h]: Box2) -> Point {
    (x + w / 2, y + h / 2)
}
/// One number for all shapes of a frame.
pub(in crate::gate) fn trace(corners: &[Corner]) -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |v: u32| sum = (sum ^ u64::from(v)).wrapping_mul(0x0100_0000_01b3);
    for c in corners {
        for v in [c.pos[0], c.pos[1], c.uv[0], c.uv[1]] {
            add(v.to_bits());
        }
        add(u32::from_le_bytes(c.colour));
    }
    sum
}
