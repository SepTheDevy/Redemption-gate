//! One finished picture of the level for the map window.
//!
//! The window of today paints every floor again for every picture of the
//! game, floors that lie over each other several times, and asks the ground
//! texture for each pixel. Here the nearest floor is painted first, a pixel is
//! never painted twice, and the finished sheet stays until the level looks
//! different. The work is cut into short pieces.
use super::super::{canvas::shade, nav::Map};
use super::{
    notes::Seen,
    view::{Flat, Frame},
};

/// The longest side of a sheet. Closer looks enlarge the sheet.
const LARGEST: u32 = 2048;
/// Pixels between two looks at the clock.
const PIECE: usize = 1024;
/// Floors this near to the hero's own height are drawn in the warm colour.
const NEAR: f32 = 150.;
/// Of two floors over each other the nearer one is on top. The hero has to
/// climb this far before that is looked at anew. Colours change at once.
const CLIMB: f32 = 24.;

const FLOOD: u32 = 0xff28_5873;
const LEVEL: u32 = 0xff90_7051;
const OTHER: u32 = 0xff6d_615a;

/// What a sheet depends on.
#[derive(Clone, Copy, Debug)]
struct Look {
    size: [u32; 2],
    seen: usize,
    wet: u64,
    near: u64,
    height: f32,
}
impl Look {
    fn as_good_as(&self, now: &Self) -> bool {
        (self.size, self.seen, self.wet, self.near) == (now.size, now.seen, now.wet, now.near)
            && (self.height - now.height).abs() < CLIMB
    }
}
/// One number for a set of things, to see later that it is another set.
pub(super) fn finger(all: impl Iterator<Item = usize>) -> u64 {
    all.fold(0xcbf2_9ce4_8422_2325, |h, i| {
        (h ^ i as u64).wrapping_mul(0x100_0000_01b3)
    })
}
pub(super) fn near(map: &Map, face: usize, height: f32) -> bool {
    (map.faces[face].centre[2] - height).abs() < NEAR
}
/// The whole level from above, north up. Colours are 0xaarrggbb, and 0 is a
/// place nobody has seen.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Sheet {
    pub size: [u32; 2],
    pub pixels: Vec<u32>,
    look: Look,
}
struct Work {
    sheet: Sheet,
    /// Seen floors, the one nearest to the hero's height first.
    order: Vec<usize>,
    next: usize,
    /// The next row of the floor in work.
    row: Option<i32>,
}
#[derive(Default)]
pub(in crate::gate) struct Picture {
    sheet: Option<Sheet>,
    work: Option<Work>,
    /// Goes up with every finished sheet, so that a copy knows its age.
    version: u32,
}

/// The size of the sheet for a look this close. It grows by doubling, so that
/// turning the wheel does not order a new sheet with every click.
pub(in crate::gate) fn wanted(f: &Frame, scale: f32) -> [u32; 2] {
    let span = [f.hi[0] - f.lo[0], f.hi[1] - f.lo[1]];
    let longest = span[0].max(span[1]);
    let mut grain = f.fit();
    while grain * 1.01 < scale && grain * longest < LARGEST as f32 {
        grain *= 2.;
    }
    grain = grain.min(LARGEST as f32 / longest);
    span.map(|v| ((v * grain).round() as u32).clamp(1, LARGEST))
}

/// The floor of the level, without its heights.
pub(in crate::gate) fn floor(map: &Map) -> (Flat, Flat) {
    ([map.min[0], map.min[1]], [map.max[0], map.max[1]])
}

impl Picture {
    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheet.as_ref()
    }
    pub fn version(&self) -> u32 {
        self.version
    }
    #[cfg(test)]
    pub fn working(&self) -> bool {
        self.work.is_some()
    }
    /// Work on the sheet while `more` says so. True when a new one is ready.
    /// Until then the old one can stay in the window.
    pub fn step(
        &mut self,
        map: &Map,
        seen: Option<&Seen>,
        height: f32,
        size: [u32; 2],
        mut more: impl FnMut() -> bool,
    ) -> bool {
        let look = Look {
            size: size.map(|v| v.clamp(1, LARGEST)),
            seen: seen.map_or(0, Seen::count),
            wet: finger((0..map.faces.len()).filter(|&i| map.flood(i))),
            near: finger((0..map.faces.len()).filter(|&i| near(map, i, height))),
            height,
        };
        // A sheet of another size is of no use. Anything else is finished
        // first, or a walk through new rooms would never show one.
        if self
            .work
            .as_ref()
            .is_some_and(|w| w.sheet.size != look.size)
        {
            self.work = None;
        }
        if self.work.is_none() {
            if self
                .sheet
                .as_ref()
                .is_some_and(|s| s.look.as_good_as(&look))
            {
                return false;
            }
            self.work = Some(Work::new(map, seen, look));
        }
        let done = self.work.as_mut().is_some_and(|w| w.go(map, &mut more));
        if done && let Some(w) = self.work.take() {
            self.sheet = Some(w.sheet);
            self.version = self.version.wrapping_add(1);
        }
        done
    }
}

impl Work {
    fn new(map: &Map, seen: Option<&Seen>, look: Look) -> Self {
        let mut order: Vec<_> = (0..map.faces.len())
            .filter(|&i| !map.faces[i].corners.is_empty() && seen.is_some_and(|s| s.has(i)))
            .collect();
        // At the same distance the later floor is on top, as it always was.
        let far = |i: usize| (map.faces[i].centre[2] - look.height).abs() as i32;
        order.sort_by_key(|&i| (far(i), std::cmp::Reverse(i)));
        Self {
            sheet: Sheet {
                size: look.size,
                pixels: vec![0; look.size[0] as usize * look.size[1] as usize],
                look,
            },
            order,
            next: 0,
            row: None,
        }
    }
    /// True when the last floor is painted.
    fn go(&mut self, map: &Map, more: &mut impl FnMut() -> bool) -> bool {
        let mut spent = 0;
        while let Some(&i) = self.order.get(self.next) {
            let brush = Brush::new(map, i, &self.sheet);
            let mut row = self.row.take().unwrap_or(brush.rows[0]);
            while row < brush.rows[1] {
                spent += 8 + brush.paint(map, &mut self.sheet, row);
                row += 1;
                if spent >= PIECE {
                    spent = 0;
                    if !more() {
                        self.row = Some(row);
                        return false;
                    }
                }
            }
            self.next += 1;
            spent += 8;
        }
        true
    }
}

/// One floor in the pixels of the sheet.
struct Brush {
    face: usize,
    corners: Vec<Flat>,
    /// From this row to before that one.
    rows: [i32; 2],
    color: u32,
    lo: Flat,
    /// Units of the world for one pixel.
    grain: Flat,
}
impl Brush {
    fn new(map: &Map, face: usize, sheet: &Sheet) -> Self {
        let f = &map.faces[face];
        let [w, h] = sheet.size.map(|v| v as f32);
        let grain = [
            (map.max[0] - map.min[0]).max(1.) / w,
            (map.max[1] - map.min[1]).max(1.) / h,
        ];
        let corners: Vec<Flat> = f
            .corners
            .iter()
            .map(|p| {
                [
                    (p[0] - map.min[0]) / grain[0],
                    h - (p[1] - map.min[1]) / grain[1],
                ]
            })
            .collect();
        let top = corners.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let end = corners.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let color = if map.flood(face) {
            FLOOD
        } else if near(map, face, sheet.look.height) {
            LEVEL
        } else {
            let z = (f.centre[2] - map.min[2]) / (map.max[2] - map.min[2]).max(1.);
            shade(OTHER, 0.65 + 0.5 * z)
        };
        Self {
            face,
            corners,
            rows: [
                ((top - 0.5).ceil().max(0.)) as i32,
                ((end - 0.5).ceil().min(h)) as i32,
            ],
            color,
            lo: [map.min[0], map.max[1].max(map.min[1] + 1.)],
            grain,
        }
    }
    /// Every pixel whose middle lies on the floor and that is still free.
    /// Returns how many were looked at.
    fn paint(&self, map: &Map, sheet: &mut Sheet, row: i32) -> usize {
        let y = row as f32 + 0.5;
        let (mut l, mut r) = (f32::MAX, f32::MIN);
        for (k, &[ax, ay]) in self.corners.iter().enumerate() {
            let [bx, by] = self.corners[(k + 1) % self.corners.len()];
            if (ay <= y) != (by <= y) {
                let x = ax + (bx - ax) * (y - ay) / (by - ay);
                l = l.min(x);
                r = r.max(x);
            }
        }
        let width = sheet.size[0] as usize;
        let from = (l - 0.5).ceil().max(0.) as usize;
        let to = ((r - 0.5).ceil().max(0.) as usize).min(width);
        if from >= to {
            return 0;
        }
        let start = row as usize * width;
        let wy = self.lo[1] - y * self.grain[1];
        let free = sheet.pixels[start + from..start + to].iter_mut();
        for (k, p) in free.enumerate().filter(|(_, p)| **p == 0) {
            let wx = self.lo[0] + ((from + k) as f32 + 0.5) * self.grain[0];
            *p = shade(self.color, map.terrain.light(self.face, wx, wy));
        }
        to - from
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn rooms() -> Map {
        let mut map = Map::rooms(
            &[(0., 800., 300.), (900., 1700., 300.), (1800., 2600., 300.)],
            &[(0, 1, 850., 50.), (1, 2, 1750., 50.)],
        );
        (map.min, map.max) = ([0., -300., 0.], [2600., 300., 0.]);
        map
    }
    fn all(map: &Map) -> Seen {
        let mut s = Seen::default();
        (0..map.faces.len()).for_each(|i| {
            s.add(i);
        });
        s
    }
    /// The middle of a pixel in the world.
    fn place(map: &Map, size: [u32; 2], i: usize) -> Flat {
        let (lo, hi) = floor(map);
        let (x, y) = (i as u32 % size[0], i as u32 / size[0]);
        [
            lo[0] + (x as f32 + 0.5) * (hi[0] - lo[0]) / size[0] as f32,
            hi[1] - (y as f32 + 0.5) * (hi[1] - lo[1]) / size[1] as f32,
        ]
    }

    #[test]
    fn story_the_map_picture_holds_only_what_was_seen() {
        let map = rooms();
        let size = [400, 200];
        let mut p = Picture::default();
        assert!(p.step(&map, None, 0., size, || true));
        assert!(p.sheet().unwrap().pixels.iter().all(|&c| c == 0));
        for i in 0..map.faces.len() {
            let mut seen = Seen::default();
            seen.add(i);
            let mut p = Picture::default();
            assert!(p.step(&map, Some(&seen), 0., size, || true));
            let mut painted = 0;
            for (k, _) in p
                .sheet()
                .unwrap()
                .pixels
                .iter()
                .enumerate()
                .filter(|(_, c)| **c != 0)
            {
                let [x, y] = place(&map, size, k);
                assert!(map.faces[i].beside([x, y, 0.]) < 0.01, "floor {i}");
                painted += 1;
            }
            assert!(painted > 0, "floor {i}");
        }
    }
    #[test]
    fn story_the_map_picture_leaves_no_gaps_between_floors() {
        let map = rooms();
        // No middle of a pixel lies on a wall.
        let size = [379, 211];
        let mut p = Picture::default();
        p.step(&map, Some(&all(&map)), 0., size, || true);
        for (k, &c) in p.sheet().unwrap().pixels.iter().enumerate() {
            let [x, y] = place(&map, size, k);
            let on = map
                .faces
                .iter()
                .any(|f| !f.corners.is_empty() && f.beside([x, y, 0.]) == 0.);
            assert_eq!(c != 0, on, "{x} {y}");
        }
    }
    #[test]
    fn story_the_map_picture_is_only_made_anew_when_it_changed() {
        let map = rooms();
        let mut seen = Seen::default();
        seen.add(0);
        let mut p = Picture::default();
        assert!(p.step(&map, Some(&seen), 0., [300, 200], || true));
        for z in [0., 20., -20.] {
            assert!(!p.step(&map, Some(&seen), z, [300, 200], || panic!("no work")));
        }
        assert_eq!(p.version(), 1);
        seen.add(1);
        assert!(p.step(&map, Some(&seen), 0., [300, 200], || true));
        assert!(p.step(&map, Some(&seen), 0., [600, 400], || true));
        assert!(p.step(&map, Some(&seen), 400., [600, 400], || true));
        assert_eq!(p.version(), 4);
    }
    /// A small step can change the colour of a floor, and the water can leave
    /// one floor while it comes to another.
    #[test]
    fn story_the_map_picture_changes_with_the_colours() {
        let mut map = rooms();
        map.faces[2].corners.iter_mut().for_each(|p| p[2] = 160.);
        map.faces[2].centre[2] = 160.;
        map.max[2] = 160.;
        let seen = all(&map);
        let mut p = Picture::default();
        let at = |p: &Picture, x: usize| p.sheet().unwrap().pixels[100 * 260 + x];
        assert!(p.step(&map, Some(&seen), 8., [260, 200], || true));
        assert_eq!([at(&p, 40), at(&p, 220)], [LEVEL, shade(OTHER, 1.15)]);
        assert!(p.step(&map, Some(&seen), 12., [260, 200], || true));
        assert_eq!([at(&p, 40), at(&p, 220)], [LEVEL, LEVEL]);
        map.faces[0].locked = true;
        assert!(p.step(&map, Some(&seen), 12., [260, 200], || true));
        assert_eq!([at(&p, 40), at(&p, 220)], [FLOOD, LEVEL]);
        (map.faces[0].locked, map.faces[2].locked) = (false, true);
        assert!(p.step(&map, Some(&seen), 12., [260, 200], || true));
        assert_eq!([at(&p, 40), at(&p, 220)], [LEVEL, FLOOD]);
    }
    #[test]
    fn story_the_map_picture_grows_in_pieces_and_keeps_the_old_one() {
        let map = rooms();
        let mut seen = Seen::default();
        seen.add(0);
        let mut p = Picture::default();
        p.step(&map, Some(&seen), 0., [800, 400], || true);
        let old = p.sheet().unwrap().pixels.clone();
        let seen = all(&map);
        let mut pieces = 0;
        while !p.step(&map, Some(&seen), 0., [800, 400], || false) {
            pieces += 1;
            assert!(pieces < 10_000 && p.working());
            assert_eq!(p.sheet().unwrap().pixels, old);
        }
        assert!(pieces > 20, "{pieces}");
        let mut whole = Picture::default();
        whole.step(&map, Some(&seen), 0., [800, 400], || true);
        assert_eq!(p.sheet().unwrap().pixels, whole.sheet().unwrap().pixels);
    }
    #[test]
    fn story_a_closer_look_orders_few_sizes() {
        let f = Frame::new([0., 0.], [9000., 4000.], [1100., 700.]);
        let mut sizes = vec![];
        let mut v = f.whole();
        for _ in 0..40 {
            sizes.push(wanted(&f, v.scale));
            v = v.zoom(&f, [500., 300.], 1.);
        }
        sizes.dedup();
        assert!(sizes.len() <= 3, "{sizes:?}");
        assert!(sizes.iter().flatten().all(|&v| v <= LARGEST));
        assert!((1000..=1100).contains(&sizes[0][0]), "{sizes:?}");
    }

    #[test]
    #[ignore = "Read campaign levels in VTM_DATA"]
    fn story_installed_map_pictures_are_quick() {
        use super::super::super::{nav, terrain::Terrain};
        let data = std::env::var_os("VTM_DATA").unwrap();
        let install = vtm_game::world::Install::open(std::path::Path::new(&data)).unwrap();
        let mut install = install;
        // The game stops only between two parts of the work, so the longest
        // part says how far a piece can run over its time. Of three runs the
        // best one counts, because the computer has other work too.
        let mut worst = [(); 2].map(|()| (Duration::ZERO, Duration::ZERO, String::new()));
        let mut way = Duration::ZERO;
        let mut levels = 0;
        for file in install.res.list(&install.fs, b"Levels", b"nil") {
            let name = String::from_utf8_lossy(&file).to_ascii_lowercase();
            let Ok(world) = install.developer_start(&file, None, 0) else {
                continue;
            };
            let mut map = nav::Map::new(&world.level, 1, true);
            if map.faces.is_empty() {
                continue;
            }
            map.terrain = Terrain::from_level(&world.level, &install, &map.faces);
            let seen = all(&map);
            let (lo, hi) = floor(&map);
            let f = Frame::new(lo, hi, [1100., 700.]);
            for (scale, worst) in [f.fit(), f32::MAX].into_iter().zip(&mut worst) {
                let size = wanted(&f, scale);
                let mut parts: Vec<Duration> = vec![];
                for _ in 0..3 {
                    let mut p = Picture::default();
                    for i in 0.. {
                        let t = Instant::now();
                        let done = p.step(&map, Some(&seen), map.min[2], size, || false);
                        let t = t.elapsed();
                        match parts.get_mut(i) {
                            Some(best) => *best = t.min(*best),
                            None => parts.push(t),
                        }
                        if done {
                            break;
                        }
                    }
                }
                worst.1 = worst.1.max(parts.iter().copied().max().unwrap());
                let sum = parts.iter().sum();
                if sum > worst.0 {
                    (worst.0, worst.2) = (sum, format!("{name} {size:?}"));
                }
            }
            let ways = (0..3).map(|_| {
                let t = Instant::now();
                std::hint::black_box(map.tree(map.faces[0].centre));
                t.elapsed()
            });
            way = way.max(ways.min().unwrap());
            levels += 1;
        }
        println!("{levels} levels, whole sheet, longest part: {worst:?}, all ways {way:?}");
        assert!(levels > 50);
    }
}
