//! How large body text can get in windows with fixed places.
//!
//! A player may ask for larger text. The first windows give every line a
//! place of its own, so while they are drawn this notes all lines and boxes.
//! From that follows how far each line can grow until it would touch another
//! one or leave its box. The next frames draw it so.
use super::letters::Align;
use render::ui2d::Area;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

/// A line at its usual size.
#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Line {
    /// Its letters from the top of a capital to a little below the line.
    pub area: Area,
    pub align: Align,
    pub face: usize,
}

struct Slot {
    key: u64,
    line: Line,
    layer: u32,
}

#[derive(Default)]
pub(in crate::gate) struct Room {
    /// The wish of the player, 1 is as usual.
    want: f32,
    slots: Vec<Slot>,
    boxes: Vec<(Area, u32)>,
    /// A window hides what lies below, so its lines only mind each other.
    layer: u32,
    /// The places of the last frame, to work only when they change.
    seen: u64,
    zooms: HashMap<u64, f32>,
    groups: Vec<usize>,
}

/// The steps of the size, so that few letters are cut.
const STEP: f32 = 0.05;
/// Free pixels around a line, as part of its height.
const PAD: f32 = 0.35;

impl Room {
    /// A new frame. What the last one noted is looked through.
    pub fn begin(&mut self, want: f32) {
        if self.want != want {
            self.want = want;
            self.seen = 0;
            self.zooms.clear();
        }
        if self.active() && !self.slots.is_empty() {
            let seen = self.sum();
            if seen != self.seen {
                self.seen = seen;
                self.solve();
            }
        }
        self.slots.clear();
        self.boxes.clear();
        self.layer = 0;
    }
    pub fn active(&self) -> bool {
        self.want > 1.001
    }
    /// A window lies on top of everything so far.
    pub fn cover(&mut self, area: Area) {
        self.layer += 1;
        self.note(area);
    }
    /// A box, a line or a picture that text must not run into or out of.
    pub fn note(&mut self, area: Area) {
        if self.active() && area[2] > 0. && area[3] > 0. {
            self.boxes.push((area, self.layer));
        }
    }
    /// The size for a line, 1 is as usual. Digits may change without a new
    /// size.
    pub fn zoom(&mut self, text: &str, line: Line) -> f32 {
        if !self.active() {
            return 1.;
        }
        let mut hash = DefaultHasher::new();
        for ch in text.chars() {
            if ch.is_ascii_digit() { '0' } else { ch }.hash(&mut hash);
        }
        (line.face, line.align as u8, self.layer).hash(&mut hash);
        let key = hash.finish();
        self.slots.push(Slot {
            key,
            line,
            layer: self.layer,
        });
        self.zooms.get(&key).copied().unwrap_or(1.)
    }
    fn sum(&self) -> u64 {
        let mut hash = DefaultHasher::new();
        let mut area = |a: &Area| a.map(|v| v.round() as i32).hash(&mut hash);
        self.slots.iter().for_each(|s| area(&s.line.area));
        self.boxes.iter().for_each(|b| area(&b.0));
        self.slots.iter().for_each(|s| s.key.hash(&mut hash));
        hash.finish() | 1
    }
    fn solve(&mut self) {
        if self.zooms.len() > 4096 {
            self.zooms.clear();
        }
        let count = self.slots.len();
        let mut limits = vec![self.want; count];
        self.groups.clear();
        self.groups.extend(0..count);
        for (i, a) in self.slots.iter().enumerate() {
            for (area, _) in self.boxes.iter().filter(|b| b.1 == a.layer) {
                limits[i] = beside(&a.line, area, limits[i]);
            }
            for j in i + 1..count {
                let b = &self.slots[j];
                if a.layer != b.layer {
                    continue;
                }
                let both = apart(&a.line, &b.line, limits[i].max(limits[j]));
                limits[i] = limits[i].min(both);
                limits[j] = limits[j].min(both);
                if related(&a.line, &b.line) {
                    let (one, two) = (root(&self.groups, i), root(&self.groups, j));
                    self.groups[two.max(one)] = two.min(one);
                }
            }
        }
        for i in 0..count {
            let top = root(&self.groups, i);
            limits[top] = limits[top].min(limits[i]);
        }
        for slot in &self.slots {
            self.zooms.remove(&slot.key);
        }
        for (i, slot) in self.slots.iter().enumerate() {
            let zoom = limits[root(&self.groups, i)];
            let zoom = 1. + ((zoom - 1.).max(0.) / STEP + 0.01).floor() * STEP;
            let kept = self.zooms.entry(slot.key).or_insert(zoom);
            *kept = kept.min(zoom);
        }
    }
}

fn root(groups: &[usize], mut i: usize) -> usize {
    while groups[i] != i {
        i = groups[i];
    }
    i
}

/// A line at another size. It grows from its place and stays in the middle of
/// its row.
fn grown(line: &Line, zoom: f32) -> Area {
    let [x, y, w, h] = line.area;
    let (wide, high) = (w * zoom, h * zoom);
    let left = match line.align {
        Align::Left => x,
        Align::Center => x + (w - wide) / 2.,
        Align::Right => x + w - wide,
    };
    [left, y + (h - high) / 2., wide, high]
}
fn touch([x, y, w, h]: Area, [l, t, a, b]: Area, pad: f32) -> bool {
    x - pad < l + a && l - pad < x + w && y < t + b && t < y + h
}
/// The largest size up to `most` that passes.
fn largest(most: f32, fits: impl Fn(f32) -> bool) -> f32 {
    let mut zoom = most;
    while zoom > 1. {
        if fits(zoom) {
            return zoom;
        }
        zoom -= STEP;
    }
    1.
}
/// How far a line can grow beside or inside a box.
fn beside(line: &Line, area: &Area, most: f32) -> f32 {
    let big = grown(line, most);
    if most <= 1. || !touch(big, *area, big[3]) {
        return most;
    }
    let [x, y, w, h] = line.area;
    let pad = h * PAD;
    let [l, t, a, b] = *area;
    let inside = x >= l && x + w <= l + a && y >= t && y + h <= t + b;
    if inside {
        // It keeps the distance to the edge that it has now, if that is small.
        let near = pad.min(x - l).min(l + a - x - w);
        return largest(most, |zoom| {
            let [x, y, w, h] = grown(line, zoom);
            x >= l + near && x + w <= l + a - near && y >= t && y + h <= t + b
        });
    }
    if touch(line.area, *area, 0.) {
        return most;
    }
    largest(most, |zoom| !touch(grown(line, zoom), *area, pad))
}
/// How far two lines can grow until they meet.
fn apart(a: &Line, b: &Line, most: f32) -> f32 {
    if most <= 1. || touch(a.area, b.area, 0.) {
        return most;
    }
    let pad = a.area[3].min(b.area[3]) * PAD;
    largest(most, |zoom| !touch(grown(a, zoom), grown(b, zoom), pad))
}
/// Lines of one list or labels of one row look alike.
fn related(a: &Line, b: &Line) -> bool {
    if a.face != b.face || a.align != b.align {
        return false;
    }
    let ([x, y, w, h], [l, t, v, _]) = (a.area, b.area);
    let (from, to) = match a.align {
        Align::Left => (x, l),
        Align::Center => (x + w / 2., l + v / 2.),
        Align::Right => (x + w, l + v),
    };
    let column = (from - to).abs() <= 1.5 && (y - t).abs() <= h * 4.;
    let row = a.align == Align::Center && (y - t).abs() <= 1. && (from - to).abs() <= h * 20.;
    column || row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(area: Area, align: Align) -> Line {
        Line {
            area,
            align,
            face: 4,
        }
    }
    fn sizes(lines: &[(&str, Line)], boxes: &[Area]) -> Vec<f32> {
        let mut room = Room::default();
        let mut sizes = vec![];
        for _ in 0..2 {
            room.begin(1.5);
            boxes.iter().for_each(|b| room.note(*b));
            sizes = lines.iter().map(|(s, l)| room.zoom(s, *l)).collect();
        }
        sizes
    }

    #[test]
    fn text_grows_only_as_far_as_its_box_and_its_neighbours_allow() {
        let free = line([10., 10., 100., 20.], Align::Left);
        assert_eq!(sizes(&[("free", free)], &[]), [1.5]);
        // 130 of 100 wide, less the distance to the edge.
        let got = sizes(&[("boxed", free)], &[[5., 0., 135., 40.]])[0];
        assert!((1.2..=1.3).contains(&got), "{got}");
        // An icon to the right, and one that is below.
        let got = sizes(&[("icon", free)], &[[130., 8., 24., 24.]])[0];
        assert!((1.1..=1.2).contains(&got), "{got}");
        assert_eq!(sizes(&[("below", free)], &[[10., 60., 24., 24.]]), [1.5]);
        // Two lines that come towards each other.
        let other = line([130., 10., 40., 20.], Align::Right);
        let got = sizes(&[("one", free), ("two", other)], &[]);
        for z in &got {
            assert!((1.05..=1.15).contains(z), "{got:?}");
        }
    }
    #[test]
    fn lines_of_a_paragraph_and_buttons_of_a_row_share_one_size() {
        let page = [0., 0., 220., 400.];
        let long = line([10., 10., 180., 14.], Align::Left);
        let short = line([10., 34., 40., 14.], Align::Left);
        let got = sizes(&[("long", long), ("short", short)], &[page]);
        assert_eq!(got[0], got[1]);
        assert!(got[0] < 1.2);
        let keys = [[0., 0., 90., 30.], [100., 0., 60., 30.]];
        let wide = line([10., 8., 70., 14.], Align::Center);
        let slim = line([120., 8., 20., 14.], Align::Center);
        let got = sizes(&[("wide", wide), ("slim", slim)], &keys);
        assert_eq!(got[0], got[1]);
    }
    #[test]
    fn a_window_does_not_mind_what_it_covers_and_digits_may_run() {
        let mut room = Room::default();
        let place = line([10., 10., 100., 20.], Align::Left);
        for n in 0..3 {
            room.begin(1.4);
            room.note([115., 10., 40., 20.]);
            room.cover([0., 0., 600., 400.]);
            let zoom = room.zoom(&format!("{n} of 9"), place);
            assert_eq!(zoom, if n == 0 { 1. } else { 1.4 });
        }
        room.begin(1.);
        assert_eq!(room.zoom("3 of 9", place), 1.);
        assert!(room.slots.is_empty());
    }
}
