//! The stored picture of a save, at the size it is shown.
use super::*;
use crate::hd::Png;
use render::ui2d::{UiTexture, UiTextures};
use std::sync::Arc;

/// Pictures that are made in one frame. A list full of them fills in over the
/// next few pictures and no frame has to wait.
const EACH_FRAME: usize = 2;

struct Kept {
    shot: Arc<Png>,
    size: (u32, u32),
    texture: UiTexture,
    used: u64,
}

#[derive(Default)]
pub(in crate::gate) struct Photos {
    kept: Vec<Kept>,
    made: usize,
}

impl Photos {
    /// Forgets what nobody has shown for a while.
    pub fn begin(&mut self, textures: &mut UiTextures, beat: u64) {
        self.made = 0;
        self.kept.retain(|k| {
            let stays = k.used + 120 > beat;
            if !stays {
                textures.remove(k.texture);
            }
            stays
        });
    }
    /// The texture of a picture cut to `size`, or none until its turn comes.
    pub fn of(
        &mut self,
        textures: &mut UiTextures,
        shot: &Arc<Png>,
        size: (u32, u32),
        beat: u64,
    ) -> Option<UiTexture> {
        let known = self
            .kept
            .iter_mut()
            .find(|k| k.size == size && Arc::ptr_eq(&k.shot, shot));
        if let Some(k) = known {
            k.used = beat;
            return Some(k.texture);
        }
        if self.made >= EACH_FRAME {
            return None;
        }
        let (wide, high, pixels) = cut(shot, size)?;
        let texture = textures.create(wide, high, pixels).ok()?.opaque();
        self.made += 1;
        self.kept.push(Kept {
            shot: shot.clone(),
            size,
            texture,
            used: beat,
        });
        Some(texture)
    }
}

/// The middle of the picture in the shape of `size`, made smaller to it. One
/// that is smaller stays as it is and the card draws it larger.
fn cut(shot: &Png, (w, h): (u32, u32)) -> Option<(u32, u32, Vec<u8>)> {
    let (sw, sh) = (shot.width as usize, shot.height as usize);
    let (w, h) = (w as usize, h as usize);
    if sw == 0 || sh == 0 || w == 0 || h == 0 || shot.rgba.len() < sw * sh * 4 {
        return None;
    }
    let (cw, ch) = if sw * h > sh * w {
        ((sh * w / h).max(1), sh)
    } else {
        (sw, (sw * h / w).max(1))
    };
    let (left, top) = ((sw - cw) / 2, (sh - ch) / 2);
    let (w, h) = if w < cw { (w, h.min(ch)) } else { (cw, ch) };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let (from, to) = (
            top + y * ch / h,
            top + ((y + 1) * ch / h).max(y * ch / h + 1),
        );
        for x in 0..w {
            let (l, r) = (
                left + x * cw / w,
                left + ((x + 1) * cw / w).max(x * cw / w + 1),
            );
            let mut sum = [0u32; 3];
            for line in shot.rgba[from * sw * 4..to * sw * 4].chunks_exact(sw * 4) {
                for dot in line[l * 4..r * 4].chunks_exact(4) {
                    for (s, &v) in sum.iter_mut().zip(dot) {
                        *s += u32::from(v);
                    }
                }
            }
            let many = ((to - from) * (r - l)) as u32;
            out.extend(sum.map(|s| ((s + many / 2) / many) as u8));
            out.push(255);
        }
    }
    Some((w as u32, h as u32, out))
}

impl Canvas<'_> {
    /// Draws the stored picture of a save over `r`, cut to its shape. False
    /// while it has to wait for its turn.
    pub fn photo(&mut self, r: [impl Num; 4], shot: &Arc<Png>) -> bool {
        let area = self.area(r);
        let size = (area[2].round() as u32, area[3].round() as u32);
        let kit = &mut *self.kit;
        let beat = kit.beat();
        let Some(texture) = kit.photos.of(&mut kit.textures, shot, size, beat) else {
            return false;
        };
        kit.frame.image(texture, area, 0xffffffff);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves() -> Png {
        // 8 by 2: the left half black, the right half white.
        let dot = |x: usize| if x < 4 { [0, 0, 0, 255] } else { [255; 4] };
        Png {
            width: 8,
            height: 2,
            rgba: (0..16).flat_map(|i| dot(i % 8)).collect(),
        }
    }

    #[test]
    fn a_picture_is_cut_to_the_shape_and_made_smaller() {
        // Square: the middle 2 by 2 of the 8 by 2, one black and one white column.
        let (w, h, p) = cut(&halves(), (2, 2)).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!([p[0], p[4], p[8], p[12]], [0, 255, 0, 255]);
        // Half as large: each dot is the mean of what it covers.
        let (w, h, p) = cut(&halves(), (2, 1)).unwrap();
        assert_eq!((w, h, p[0], p[4]), (2, 1, 0, 255));
        // Larger than what is there stays as it is.
        let (w, h, _) = cut(&halves(), (400, 100)).unwrap();
        assert_eq!((w, h), (8, 2));
        assert!(cut(&halves(), (0, 3)).is_none());
    }

    #[test]
    fn pictures_come_two_a_frame_and_go_when_unseen() {
        let mut textures = UiTextures::new();
        let mut photos = Photos::default();
        let shots: Vec<_> = (0..3).map(|_| Arc::new(halves())).collect();
        photos.begin(&mut textures, 1);
        let made: Vec<_> = shots
            .iter()
            .map(|s| photos.of(&mut textures, s, (2, 2), 1).is_some())
            .collect();
        assert_eq!(made, [true, true, false]);
        photos.begin(&mut textures, 2);
        assert!(photos.of(&mut textures, &shots[2], (2, 2), 2).is_some());
        assert_eq!(photos.kept.len(), 3);
        photos.begin(&mut textures, 200);
        assert!(photos.kept.is_empty());
    }
}
