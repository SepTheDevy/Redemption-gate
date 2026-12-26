//! What the interface keeps from frame to frame: the list of shapes, the
//! textures, the letters, and every small picture at the size it is shown.
//! It outlives a level, so a door does not cost all of it again.
use super::{
    ahead::{Ahead, Stone},
    chart::Ground,
    letters::Letters,
    memo::Memo,
    ornament::{self, CORNER, Mark},
    picture::{self, Order, Picture},
    room::Room,
    shelf::{Shelves, Spot},
    shots::Shots,
};
use crate::{
    data::{GameData, read_all},
    gate::{Action, bar, portrait::Face},
};
use render::ui2d::{Area, UiFrame, UiTexture, UiTextures};
use std::{collections::HashMap, sync::Arc};
use vtm_formats::{archive::Request, nfd, tga};
use vtm_platform::fs::{CMode, roots::AssetKind};

/// The pictures of the game, read when one is needed for the first time.
#[derive(Clone, Copy)]
pub(crate) struct Files<'a>(pub Option<&'a Arc<GameData>>);

impl Files<'_> {
    /// A picture in its true colours, not in those of a texture of that time.
    pub fn picture(self, name: &str) -> Option<Picture> {
        let data = self.0?;
        let request = Request {
            kind: Some(AssetKind::Materials),
            name: format!("{name}.tga").into_bytes(),
            mode: CMode {
                write: false,
                text: false,
            },
        };
        let mut file = data.res.open(&data.fs, &request)?;
        let (header, rgba) = tga::decode_rgba(&read_all(&mut file.stream))?;
        Some(Picture {
            width: usize::from(header.width),
            height: usize::from(header.height),
            rgba,
        })
    }
}

/// An icon at one size, and its white rim to be tinted.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Stamp {
    pub ink: Spot,
    pub rim: Option<Spot>,
}

/// An icon as it is asked for. Sizes in pixels.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Wanted<'a> {
    pub name: &'a str,
    pub size: (u32, u32),
    /// Width of the rim and the free space for it, 0 for none.
    pub rim: f32,
    /// More than 1 for an icon that lights up.
    pub gain: f32,
}

/// Name, size, rim, gain.
type StampKey = (u16, u32, u32, u16, u16);

/// The sources an icon has: as large as the game has them.
pub(super) struct Source {
    small: Option<Picture>,
    large: Option<Picture>,
}

impl Source {
    pub fn load(files: Files, name: &str) -> Self {
        if let Some(boot) = crate::gate::canvas::boot(name) {
            return Self {
                small: Some(boot),
                large: None,
            };
        }
        let small = files.picture(name);
        if small.is_none() {
            log::warn!("interface picture {name} not found");
        }
        Self {
            large: files.picture(&format!("{name}_L")),
            small,
        }
    }
    /// The smaller one is drawn for small places, so the larger one is only
    /// taken where the smaller one had to grow.
    fn best(&self, (w, h): (u32, u32)) -> Option<&Picture> {
        let small = self.small.as_ref();
        let grows = small.and_then(Picture::visible).is_none_or(|[l, t, r, b]| {
            w as f32 / (r - l) as f32 > 1. && h as f32 / (b - t) as f32 > 1.
        });
        self.large.as_ref().filter(|_| grows).or(small)
    }
}

/// An ornament for a middle that lies on a whole or a half pixel.
#[derive(Clone, Copy)]
pub(in crate::gate) struct Placed {
    pub spot: Spot,
    /// From the whole pixel of the middle to the left and to the top.
    pub back: f32,
}

pub(crate) struct Kit {
    pub(in crate::gate) frame: UiFrame,
    pub(in crate::gate) textures: UiTextures,
    pub(in crate::gate) shots: Shots<Face>,
    /// The live figure of this frame, when a window shows one.
    pub(in crate::gate) figure: Option<UiTexture>,
    /// The picture of the large map and its number.
    pub(in crate::gate) mapsheet: Option<(u64, UiTexture)>,
    pub(in crate::gate) letters: Letters,
    /// The texture of the letters.
    pub(in crate::gate) sheet: Option<UiTexture>,
    shelves: Shelves,
    names: HashMap<Box<str>, u16>,
    sources: Vec<Source>,
    ahead: Ahead,
    stamps: HashMap<StampKey, Option<Stamp>>,
    marks: HashMap<(Mark, u32, bool, bool), Option<Placed>>,
    /// Signs and studs by their number and side in pixels.
    smalls: HashMap<(u16, u16), Option<Spot>>,
    /// The stone for each scale, and the frame it was used last. As a rule
    /// three: the view, a window that needs room and is drawn smaller, and
    /// the new windows with a unit of their own.
    marbles: Vec<(u32, UiTexture, u64)>,
    /// Counts the frames.
    beat: u64,
    /// The pictures of the saves.
    pub(in crate::gate) photos: crate::gate::canvas::Photos,
    /// The title picture or the film, what it shows, and the frames since then.
    scene: Option<(u64, UiTexture, u32)>,
    /// The floor of the small and of the large map.
    pub(in crate::gate) grounds: [Ground; 2],
    pub(in crate::gate) memo: Memo,
    /// How large body text can be drawn.
    pub(in crate::gate) room: Room,
    /// Click zones of the frame before last, only for their memory.
    pub(in crate::gate) zones: Vec<(Area, Action)>,
    pub(in crate::gate) cells: Vec<(Area, bar::Cell, &'static str)>,
}

impl Kit {
    pub fn new(font: impl FnMut(&[u8]) -> Option<std::rc::Rc<nfd::Font>>) -> Self {
        let letters = Letters::load(font);
        let mut textures = UiTextures::new();
        let (w, h) = letters.sheet().size();
        Self {
            sheet: textures.create_empty(w, h).ok(),
            frame: UiFrame::default(),
            shots: Shots::default(),
            figure: None,
            mapsheet: None,
            room: Room::default(),
            textures,
            letters,
            shelves: Shelves::default(),
            names: HashMap::new(),
            sources: vec![],
            ahead: Ahead::default(),
            stamps: HashMap::new(),
            marks: HashMap::new(),
            smalls: HashMap::new(),
            marbles: vec![],
            beat: 0,
            photos: Default::default(),
            scene: None,
            grounds: Default::default(),
            memo: Memo::default(),
            zones: vec![],
            cells: vec![],
        }
    }

    /// Starts a frame of `size` pixels. `scale`: pixels for one unit of the
    /// view that is seen most, for which the letters are cut.
    /// `scale`: pixels of a unit the letters are cut for. `text`: the size of
    /// body text, 1 is as usual.
    pub(in crate::gate) fn begin(&mut self, size: (u32, u32), scale: f32, text: f32) {
        self.beat += 1;
        self.photos.begin(&mut self.textures, self.beat);
        self.room.begin(text);
        self.letters.set_scale(scale);
        self.letters.begin();
        if self.shelves.full() {
            self.shelves.clear(&mut self.textures);
            self.stamps.clear();
            self.marks.clear();
            self.smalls.clear();
        }
        if let Some((_, texture, idle)) = &mut self.scene {
            *idle += 1;
            if *idle > 600 {
                self.textures.remove(*texture);
                self.scene = None;
            }
        }
        self.frame.begin(size);
    }

    /// The number of this frame.
    pub(in crate::gate) fn beat(&self) -> u64 {
        self.beat
    }

    /// A picture as large as the screen. `paint` makes it when `key` is new.
    pub(in crate::gate) fn scene(
        &mut self,
        key: u64,
        (w, h): (u32, u32),
        paint: impl FnOnce() -> Option<Vec<u8>>,
    ) -> Option<UiTexture> {
        if let Some((old, texture, idle)) = &mut self.scene
            && *old == key
        {
            *idle = 0;
            return Some(*texture);
        }
        let pixels = paint()?;
        let texture = match self.scene.take() {
            Some((_, old, _)) => self.textures.replace(old, w, h, pixels),
            None => self.textures.create(w, h, pixels),
        };
        let texture = texture.ok()?.opaque();
        self.scene = Some((key, texture, 0));
        Some(texture)
    }

    /// The finished frame for the graphics card, with the new letters in
    /// their texture.
    pub(crate) fn hand_over(&mut self) -> (&UiFrame, &UiTextures) {
        let changes = self.letters.sheet_mut().take_changes();
        let sheet = self.letters.sheet();
        if let Some(texture) = self.sheet {
            let sent = if changes.resized {
                let (w, h) = sheet.size();
                let pixels = sheet.pixels().to_vec();
                self.textures
                    .replace(texture, w, h, pixels)
                    .map(|t| self.sheet = Some(t))
            } else {
                changes
                    .parts
                    .iter()
                    .try_for_each(|&p| self.textures.write(texture, p, &sheet.cut(p)))
            };
            if let Err(e) = sent {
                log::warn!("letters of the interface: {e}");
            }
        }
        (&self.frame, &self.textures)
    }

    fn source(&mut self, files: Files, name: &str) -> u16 {
        if let Some(&n) = self.names.get(name) {
            return n;
        }
        self.keep(name, Source::load(files, name))
    }
    fn keep(&mut self, name: &str, source: Source) -> u16 {
        let n = self.sources.len() as u16;
        self.sources.push(source);
        self.names.insert(name.into(), n);
        n
    }

    /// An icon at its size. The first time costs a fraction of a millisecond.
    pub(in crate::gate) fn stamp(&mut self, files: Files, want: Wanted) -> Option<Stamp> {
        let n = self.source(files, want.name);
        let (w, h) = want.size;
        let quarters = |v: f32| (v * 16.).round() as u16;
        let key = (n, w, h, quarters(want.rim), quarters(want.gain));
        if let Some(&known) = self.stamps.get(&key) {
            return known;
        }
        let made = self.bake(n, want);
        self.stamps.insert(key, made);
        made
    }

    fn bake(&mut self, n: u16, want: Wanted) -> Option<Stamp> {
        let source = self.sources.get(usize::from(n))?.best(want.size)?;
        let baked = picture::bake(
            source,
            Order {
                size: want.size,
                margin: want.rim,
                gain: want.gain,
            },
        )?;
        let rim = (want.rim > 0.).then(|| picture::outline(&baked, want.rim));
        let mut put = |pixels: &[u8]| self.shelves.put(&mut self.textures, baked.size, pixels);
        Some(Stamp {
            ink: put(&baked.ink)?,
            rim: rim.and_then(|r| put(&r)),
        })
    }

    /// The icons that were read or asked for so far.
    #[cfg(test)]
    pub(in crate::gate) fn known(&self) -> impl Iterator<Item = &str> {
        self.names.keys().map(|n| &**n)
    }

    /// So many sheets of small pictures there are.
    #[cfg(test)]
    pub(in crate::gate) fn sheets(&self) -> usize {
        self.shelves.count()
    }

    /// Takes over what was made ahead since the last frame: the icons any
    /// window may show, and the marble for a scale. A picture that is needed
    /// earlier is still made at once, so nothing is ever missing.
    pub(in crate::gate) fn prepare(&mut self, files: Files, scale: f32) {
        while let Some((name, source)) = self.ahead.icon(files) {
            if !self.names.contains_key(name) {
                self.keep(name, source);
            }
        }
        let bits = scale.to_bits();
        if !self.marbles.iter().any(|m| m.0 == bits)
            && let Some(stone) = self.ahead.stone(scale)
        {
            self.lay(bits, stone);
        }
    }

    /// An ornament at `scale`. `half`: the middle lies on a half pixel.
    pub(in crate::gate) fn mark(
        &mut self,
        mark: Mark,
        scale: f32,
        half: [bool; 2],
    ) -> Option<Placed> {
        let key = (mark, scale.to_bits(), half[0], half[1]);
        if let Some(&known) = self.marks.get(&key) {
            return known;
        }
        let (size, middle, back) = match mark {
            Mark::Corner => {
                let side = (CORNER * scale).ceil() as u32 + 1;
                ((side, side), [0.; 2], 0.)
            }
            Mark::Edge => ((ornament::TURN * 3 / 2, 1), [0.; 2], 0.),
            _ => {
                let back = (mark.reach() * scale).ceil() + 1.;
                let side = 2 * back as u32 + 1;
                let middle = half.map(|h| back + if h { 0.5 } else { 0. });
                ((side, side), middle, back)
            }
        };
        let pixels = mark.bake(size, middle, scale);
        let spot = self.shelves.put(&mut self.textures, size, &pixels);
        let placed = spot.map(|spot| Placed { spot, back });
        self.marks.insert(key, placed);
        placed
    }

    /// A small square picture. `paint` makes it the first time.
    pub(in crate::gate) fn small(
        &mut self,
        key: (u16, u16),
        paint: impl FnOnce() -> Vec<u8>,
    ) -> Option<Spot> {
        if let Some(&known) = self.smalls.get(&key) {
            return known;
        }
        let side = u32::from(key.1);
        let made = self.shelves.put(&mut self.textures, (side, side), &paint());
        self.smalls.insert(key, made);
        made
    }

    /// The marble for a scale. Its pixels are those of the screen.
    pub(in crate::gate) fn marble(&mut self, scale: f32) -> Option<UiTexture> {
        let (bits, beat) = (scale.to_bits(), self.beat);
        if let Some(known) = self.marbles.iter_mut().find(|m| m.0 == bits) {
            known.2 = beat;
            return Some(known.1);
        }
        self.lay(bits, ornament::marble(scale, 16))
    }
    fn lay(&mut self, bits: u32, ((w, h), pixels): Stone) -> Option<UiTexture> {
        let beat = self.beat;
        let texture = self.textures.create(w, h, pixels).ok()?.opaque();
        // What this frame or the one before shows stays: the list of this
        // frame may already name it, and it would be made anew at once.
        while self.marbles.len() >= 3 {
            let idle = (0..self.marbles.len()).min_by_key(|&i| self.marbles[i].2);
            let Some(i) = idle.filter(|&i| self.marbles[i].2 + 1 < beat) else {
                break;
            };
            self.textures.remove(self.marbles.remove(i).1);
        }
        self.marbles.push((bits, texture, beat));
        Some(texture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stone_that_was_made_ahead_is_laid_without_painting_it_again() {
        let mut kit = Kit::new(|_| None);
        let start = std::time::Instant::now();
        while kit.marbles.is_empty() && start.elapsed().as_secs() < 20 {
            kit.begin((640, 360), 0.5, 1.);
            kit.prepare(Files(None), 0.5);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ahead = kit.marbles[0].1;
        assert_eq!(kit.marble(0.5), Some(ahead));
        kit.prepare(Files(None), 0.5);
        assert_eq!(kit.marbles.len(), 1);
    }

    #[test]
    fn stone_in_use_stays_and_only_forgotten_sizes_are_given_back() {
        let mut kit = Kit::new(|_| None);
        let mut frame = |scales: &[f32]| {
            kit.begin((64, 64), 1., 1.);
            let stones: Vec<_> = scales.iter().map(|&s| kit.marble(s).unwrap()).collect();
            // Everything the frame has named is still there at its end.
            let dot = [0, 0, 1, 1];
            for &stone in &stones {
                kit.textures.write(stone, dot, &[9; 4]).unwrap();
            }
            (stones, kit.marbles.len())
        };
        // Four units in one picture: a window beside the bar, both scaled.
        let four = [0.25, 0.3, 0.35, 0.4];
        let first = frame(&four);
        assert_eq!(frame(&four), first);
        assert_eq!(frame(&[0.4, 0.25, 0.3, 0.35]).1, 4);
        // Another size every frame, as when the window is dragged.
        for i in 0..20 {
            let (_, kept) = frame(&[0.5 + i as f32 / 64.]);
            assert!(kept <= if i == 0 { 5 } else { 3 }, "{kept}");
        }
    }
}
