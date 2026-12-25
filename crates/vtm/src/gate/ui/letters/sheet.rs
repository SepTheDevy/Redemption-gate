//! One picture that holds every letter painted so far, packed in rows. It
//! grows when it needs to and remembers which parts the graphics card has not
//! seen yet.
use super::raster::Stamp;
use std::collections::HashMap;

/// Which letter, for which style, starting where inside its pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub face: u8,
    pub zoom: u16,
    pub sign: u32,
    pub step: u8,
}

/// Where a letter lies in the picture, and the way from the pen to its first
/// pixel, y down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub src: [u32; 4],
    pub left: i32,
    pub top: i32,
}

struct Row {
    y: u32,
    h: u32,
    used: u32,
    /// First and last column that changed since the last upload.
    fresh: Option<(u32, u32)>,
}

/// What the graphics card needs next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) struct Changes {
    /// The picture has a new size: make a new texture, `parts` holds all.
    pub resized: bool,
    /// x, y, width, height.
    pub parts: Vec<[u32; 4]>,
}

pub(in crate::gate) struct Sheet {
    width: u32,
    height: u32,
    most: u32,
    pixels: Vec<u8>,
    rows: Vec<Row>,
    /// None: this letter has no ink.
    places: HashMap<Key, Option<Place>>,
    full: bool,
    resized: bool,
    turn: u32,
}

/// Empty pixels between two letters, so that a scaled window shows no trace
/// of a neighbour.
const GAP: u32 = 1;

impl Sheet {
    pub(super) fn new(width: u32, height: u32, most: u32) -> Self {
        Self {
            width,
            height,
            most: most.max(height),
            pixels: vec![0; (width * height * 4) as usize],
            rows: vec![],
            places: HashMap::new(),
            full: false,
            resized: true,
            turn: 0,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    /// White, multiplied with its alpha, four bytes per pixel, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub(super) fn used(&self) -> u32 {
        self.rows.last().map_or(0, |r| r.y + r.h)
    }
    /// Counts how often the picture was emptied. Kept rectangles are void
    /// once this number changes.
    pub fn turn(&self) -> u32 {
        self.turn
    }
    /// Letters did not fit any more. Empty the picture before the next frame.
    pub fn full(&self) -> bool {
        self.full
    }

    /// Three quarters are in use.
    pub(super) fn nearly_full(&self) -> bool {
        self.used() > self.most / 4 * 3
    }

    pub(super) fn find(&self, key: &Key) -> Option<Option<Place>> {
        self.places.get(key).copied()
    }

    /// The parts to send to the graphics card since the last call.
    pub fn take_changes(&mut self) -> Changes {
        let resized = std::mem::take(&mut self.resized);
        let mut parts = vec![];
        for r in &mut self.rows {
            let fresh = r.fresh.take();
            let part = if resized { Some((0, r.used)) } else { fresh };
            if let Some((from, to)) = part.filter(|(a, b)| b > a) {
                parts.push([from, r.y, to - from, r.h]);
            }
        }
        Changes { resized, parts }
    }

    /// One part cut out of the picture, its rows without a space between them.
    pub fn cut(&self, [x, y, w, h]: [u32; 4]) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let at = ((row * self.width + x) * 4) as usize;
            out.extend_from_slice(&self.pixels[at..at + (w * 4) as usize]);
        }
        out
    }

    pub(super) fn empty(&mut self) {
        self.pixels.fill(0);
        self.rows.clear();
        self.places.clear();
        self.full = false;
        self.turn = self.turn.wrapping_add(1);
    }

    /// Adds a letter. None if it has no ink or if there is no room left.
    pub(super) fn add(&mut self, key: Key, stamp: Option<Stamp>) -> Option<Place> {
        let Some(s) = stamp else {
            self.places.insert(key, None);
            return None;
        };
        let (w, h) = (s.w as u32, s.h as u32);
        let Some((x, y)) = self.room(w + GAP, h + GAP) else {
            self.full = true;
            return None;
        };
        for (row, line) in s.alpha.chunks_exact(w as usize).enumerate() {
            let at = (((y + row as u32) * self.width + x) * 4) as usize;
            let out = &mut self.pixels[at..at + line.len() * 4];
            for (p, a) in out.chunks_exact_mut(4).zip(line) {
                p.fill(*a);
            }
        }
        let place = Place {
            src: [x, y, w, h],
            left: s.left,
            top: s.top,
        };
        self.places.insert(key, Some(place));
        Some(place)
    }

    fn room(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w > self.width {
            return None;
        }
        let width = self.width;
        let fits = |r: &Row| r.h >= h && r.used + w <= width;
        let near = |r: &Row| r.h <= h + h / 4 + 2;
        let mut best = (0..self.rows.len())
            .filter(|i| fits(&self.rows[*i]) && near(&self.rows[*i]))
            .min_by_key(|i| self.rows[*i].h);
        if best.is_none() {
            // Rounded up, so that letters of nearly the same height share rows.
            let y = self.rows.last().map_or(0, |r| r.y + r.h);
            if self.reach(y + h.next_multiple_of(4)) {
                self.rows.push(Row {
                    y,
                    h: h.next_multiple_of(4),
                    used: 0,
                    fresh: None,
                });
                best = Some(self.rows.len() - 1);
            } else {
                best = (0..self.rows.len()).find(|i| fits(&self.rows[*i]));
            }
        }
        let r = &mut self.rows[best?];
        let x = r.used;
        r.used += w;
        let from = r.fresh.map_or(x, |f| f.0);
        r.fresh = Some((from, r.used));
        Some((x, r.y))
    }

    /// Doubles the height until `bottom` is inside.
    fn reach(&mut self, bottom: u32) -> bool {
        let mut height = self.height;
        while height < bottom {
            height *= 2;
        }
        if height > self.most {
            return false;
        }
        if height != self.height {
            self.height = height;
            self.pixels.resize((self.width * height * 4) as usize, 0);
            self.resized = true;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(sign: u32) -> Key {
        Key {
            face: 0,
            zoom: 64,
            sign,
            step: 0,
        }
    }
    fn block(w: i32, h: i32, ink: u8) -> Option<Stamp> {
        Some(Stamp {
            left: 1,
            top: -h,
            w,
            h,
            alpha: vec![ink; (w * h) as usize],
        })
    }

    #[test]
    fn letters_never_touch_and_are_premultiplied_white() {
        let mut s = Sheet::new(64, 16, 256);
        let places: Vec<_> = (0..40)
            .map(|i| {
                s.add(
                    key(i),
                    block(5 + (i as i32 * 7) % 9, 4 + (i as i32 * 5) % 11, 200),
                )
                .expect("there is room")
            })
            .collect();
        for (i, a) in places.iter().enumerate() {
            assert_eq!(s.cut(a.src), vec![200; (a.src[2] * a.src[3] * 4) as usize]);
            for b in &places[..i] {
                let [ax, ay, aw, ah] = a.src;
                let [bx, by, bw, bh] = b.src;
                let apart = ax > bx + bw || bx > ax + aw || ay > by + bh || by > ay + ah;
                assert!(
                    apart
                        || ay + ah + GAP <= by
                        || by + bh + GAP <= ay
                        || ax + aw + GAP <= bx
                        || bx + bw + GAP <= ax,
                    "{a:?} {b:?}"
                );
            }
        }
        assert!(s.size().1 > 16, "it grew");
        assert_eq!(s.find(&key(3)), Some(Some(places[3])));
        assert_eq!(s.find(&key(99)), None);
    }

    #[test]
    fn only_changed_parts_are_reported() {
        let mut s = Sheet::new(64, 32, 64);
        s.add(key(0), block(6, 7, 255));
        let first = s.take_changes();
        assert!(first.resized, "a new picture needs a texture");
        assert_eq!(first.parts, [[0, 0, 7, 8]]);
        assert_eq!(s.take_changes(), Changes::default());
        s.add(key(1), block(6, 7, 255));
        s.add(key(2), None);
        let next = s.take_changes();
        assert!(!next.resized);
        assert_eq!(next.parts, [[7, 0, 7, 8]], "only the new letter");
        s.add(key(3), block(6, 30, 255));
        let grown = s.take_changes();
        assert!(grown.resized);
        assert_eq!(grown.parts, [[0, 0, 14, 8], [0, 8, 7, 32]], "all of it");
    }

    #[test]
    fn a_full_sheet_says_so_and_can_be_emptied() {
        let mut s = Sheet::new(16, 16, 16);
        assert!(s.add(key(0), block(14, 14, 255)).is_some());
        assert!(!s.full());
        assert!(s.add(key(1), block(14, 14, 255)).is_none());
        assert!(
            s.add(key(2), block(200, 3, 255)).is_none(),
            "wider than all"
        );
        assert!(s.full());
        let turn = s.turn();
        s.empty();
        assert!(!s.full() && s.turn() != turn);
        assert_eq!(s.find(&key(0)), None);
        assert!(s.pixels().iter().all(|p| *p == 0));
        assert!(s.add(key(1), block(14, 14, 255)).is_some());
    }
}
