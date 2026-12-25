//! Sheets that take small pictures one after the other, in rows of about their
//! height, so that a window full of icons is drawn from one texture.
use render::ui2d::{Area, UiTexture, UiTextures};

const SIDE: (u32, u32) = (2048, 1024);
/// With more sheets than this everything is forgotten and baked again.
const MOST: usize = 6;
/// Empty pixels between two pictures.
const GAP: u32 = 1;

/// Where a picture lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Spot {
    pub sheet: UiTexture,
    pub part: Area,
}

struct Row {
    y: u32,
    h: u32,
    used: u32,
}

struct Page {
    texture: UiTexture,
    rows: Vec<Row>,
}

#[derive(Default)]
pub(super) struct Shelves {
    pages: Vec<Page>,
}

impl Page {
    /// A place in the row that wastes the least, or in a new one.
    fn room(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let row = self
            .rows
            .iter_mut()
            .filter(|r| r.h >= h && r.h <= h + h / 4 + 2 && r.used + w <= SIDE.0)
            .min_by_key(|r| r.h);
        if let Some(r) = row {
            let x = r.used;
            r.used += w + GAP;
            return Some((x, r.y));
        }
        let y = self.rows.last().map_or(0, |r| r.y + r.h + GAP);
        if y + h > SIDE.1 {
            return None;
        }
        self.rows.push(Row {
            y,
            h,
            used: w + GAP,
        });
        Some((0, y))
    }
}

impl Shelves {
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.pages.len()
    }
    /// Puts premultiplied RGBA on a sheet. `None` when it is larger than one.
    pub fn put(
        &mut self,
        textures: &mut UiTextures,
        (w, h): (u32, u32),
        pixels: &[u8],
    ) -> Option<Spot> {
        if w == 0 || h == 0 || w > SIDE.0 || h > SIDE.1 {
            return None;
        }
        let mut found = None;
        for page in &mut self.pages {
            if let Some(at) = page.room(w, h) {
                found = Some((page.texture, at));
                break;
            }
        }
        if found.is_none() {
            let texture = textures.create_empty(SIDE.0, SIDE.1).ok()?;
            let mut page = Page {
                texture,
                rows: vec![],
            };
            found = page.room(w, h).map(|at| (texture, at));
            self.pages.push(page);
        }
        let (sheet, (x, y)) = found?;
        textures.write(sheet, [x, y, w, h], pixels).ok()?;
        Some(Spot {
            sheet,
            part: [x as f32, y as f32, w as f32, h as f32],
        })
    }

    /// So many sheets that it is time to start over before the next frame.
    pub fn full(&self) -> bool {
        self.pages.len() > MOST
    }

    pub fn clear(&mut self, textures: &mut UiTextures) {
        for page in self.pages.drain(..) {
            textures.remove(page.texture);
        }
    }
}

#[test]
fn pictures_never_share_a_pixel_and_large_ones_get_their_own_row() {
    let mut textures = UiTextures::new();
    let mut shelves = Shelves::default();
    let mut seen: Vec<Spot> = vec![];
    for i in 0..400u32 {
        let (w, h) = (20 + i * 37 % 160, 20 + i * 53 % 130);
        let spot = shelves
            .put(&mut textures, (w, h), &vec![255; (w * h * 4) as usize])
            .unwrap();
        let [x, y, w, h] = spot.part;
        assert!(x + w <= SIDE.0 as f32 && y + h <= SIDE.1 as f32);
        for old in seen.iter().filter(|s| s.sheet == spot.sheet) {
            let [a, b, c, d] = old.part;
            assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
        }
        seen.push(spot);
    }
    assert!(!shelves.full() && shelves.pages.len() < 5);
    let huge = (SIDE.0 + 1, 4);
    assert!(shelves.put(&mut textures, huge, &[]).is_none());
    shelves.clear(&mut textures);
    assert!(shelves.pages.is_empty());
}
