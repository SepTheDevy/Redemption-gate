//! Pictures of people, drawn by the graphics card at the size they are shown.
//! A sitting is one model in one pose; it is drawn again for another size, so
//! no portrait is ever stretched.
use render::ui2d::{UiTexture, UiTextures};

/// Frames after which a size nobody shows is forgotten.
const IDLE: u64 = 600;
/// So many sizes that no window shows any more are kept until then. Every
/// size costs a picture of every person: while the game window is dragged
/// larger there is a new one in each frame.
const SPARE: usize = 4;
/// Pixels of the picture for one pixel on the screen, in each direction. The
/// edges of the models are smooth this way.
const FINE: f32 = 2.;
const LARGEST: u32 = 2048;
/// For a first picture, before any window has said what it needs.
const FIRST: u32 = 256;

#[derive(Clone, Copy, PartialEq)]
struct Shot<F> {
    face: F,
    side: u32,
    texture: UiTexture,
    /// The sitting it was drawn from.
    sitting: u64,
}

/// `F` names a person, `bool` in the calls says that the whole figure is
/// shown and not only the head: the two are asked for in different sizes.
pub(in crate::gate) struct Shots<F> {
    shots: Vec<Shot<F>>,
    /// Sizes that were asked for, and the frame of the last time.
    sides: Vec<(bool, u32, u64)>,
    frame: u64,
}
impl<F> Default for Shots<F> {
    fn default() -> Self {
        Self {
            shots: vec![],
            sides: vec![],
            frame: 0,
        }
    }
}

/// A picture that has to be drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Order<F> {
    pub face: F,
    pub texture: UiTexture,
}

impl<F: Copy + PartialEq> Shots<F> {
    /// The picture for a box of so many pixels. Until the right size is
    /// there, the nearest one is shown.
    pub fn get(&mut self, face: F, figure: bool, pixels: f32) -> Option<UiTexture> {
        let side = ((pixels * FINE).round() as u32).clamp(8, LARGEST);
        let frame = self.frame;
        match self.sides.iter_mut().find(|s| (s.0, s.1) == (figure, side)) {
            Some(s) => s.2 = frame,
            None => self.sides.push((figure, side, frame)),
        }
        self.shots
            .iter()
            .filter(|s| s.face == face)
            .min_by_key(|s| s.side.abs_diff(side))
            .map(|s| s.texture)
    }

    /// A picture from elsewhere, for tests without a graphics card.
    #[cfg(test)]
    pub fn lend(&mut self, face: F, texture: UiTexture) {
        self.shots.push(Shot {
            face,
            side: FIRST,
            texture,
            sitting: 0,
        });
    }

    /// Once in every frame, before the interface is drawn: which pictures are
    /// missing for the people that sit now. `lost` says that the graphics
    /// card does not have a picture any more.
    pub fn orders(
        &mut self,
        sitters: impl Iterator<Item = (F, bool, u64)> + Clone,
        textures: &mut UiTextures,
        lost: impl Fn(UiTexture) -> bool,
    ) -> Vec<Order<F>> {
        self.frame += 1;
        let frame = self.frame;
        self.sides.retain(|s| frame - s.2 < IDLE);
        // The newest first; those of the last frame are in use.
        self.sides.sort_by_key(|s| std::cmp::Reverse(s.2));
        let used = self.sides.iter().filter(|s| s.2 + 1 >= frame).count();
        self.sides.truncate(used + SPARE);
        let mut free: Vec<(u32, UiTexture)> = vec![];
        let sides = &self.sides;
        self.shots.retain(|s| {
            let kept = sitters.clone().any(|(face, figure, sitting)| {
                (face, sitting) == (s.face, s.sitting)
                    && sides_of(sides, figure).any(|side| side == s.side)
            });
            if !kept {
                free.push((s.side, s.texture));
            }
            kept
        });
        let mut orders: Vec<_> = self
            .shots
            .iter()
            .filter(|s| lost(s.texture))
            .map(|s| Order {
                face: s.face,
                texture: s.texture,
            })
            .collect();
        for (face, figure, sitting) in sitters {
            for side in sides_of(&self.sides, figure) {
                if self.shots.iter().any(|s| (s.face, s.side) == (face, side)) {
                    continue;
                }
                let old = free.iter().position(|f| f.0 == side);
                let texture = match old {
                    Some(i) => Some(free.swap_remove(i).1),
                    None => textures.target(side, side).ok(),
                };
                if let Some(texture) = texture.map(UiTexture::opaque) {
                    self.shots.push(Shot {
                        face,
                        side,
                        texture,
                        sitting,
                    });
                    orders.push(Order { face, texture });
                }
            }
        }
        for (_, texture) in free {
            textures.remove(texture);
        }
        orders
    }
}

fn sides_of(sides: &[(bool, u32, u64)], figure: bool) -> impl Iterator<Item = u32> {
    let known = sides.iter().filter(move |s| s.0 == figure).map(|s| s.1);
    let first = !figure && !sides.iter().any(|s| !s.0);
    known.chain(first.then_some(FIRST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_drawn_once_for_each_size_and_again_for_a_new_sitting() {
        let mut textures = UiTextures::new();
        let mut shots = Shots::default();
        let ok = |_| false;
        let one = [('a', false, 1u64)];
        // Before a window asks there is a first picture, so nobody is missing.
        let first = shots.orders(one.into_iter(), &mut textures, ok);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].texture.size(), (FIRST, FIRST));
        assert!(shots.get('a', false, 100.).is_some());
        assert!(shots.get('b', false, 100.).is_none());
        // Then in the size of the box, twice as fine.
        let next = shots.orders(one.into_iter(), &mut textures, ok);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].texture.size(), (200, 200));
        assert_eq!(shots.get('a', false, 100.), Some(next[0].texture));
        assert!(shots.orders(one.into_iter(), &mut textures, ok).is_empty());
        // Another sitting uses the same texture.
        let changed = shots.orders([('a', false, 2)].into_iter(), &mut textures, ok);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].texture, next[0].texture);
        // A picture the card has lost is drawn again.
        let again = shots.orders([('a', false, 2)].into_iter(), &mut textures, |_| true);
        assert_eq!(again, changed);
    }

    #[test]
    fn sizes_that_nobody_shows_are_given_back() {
        let mut textures = UiTextures::new();
        let mut shots = Shots::default();
        let one = [('a', false, 1u64), ('f', true, 2)];
        shots.get('a', false, 50.);
        shots.get('f', true, 80.);
        assert_eq!(
            shots
                .orders(one.into_iter(), &mut textures, |_| false)
                .len(),
            2
        );
        for _ in 0..IDLE {
            shots.get('a', false, 50.);
            shots.orders(one.into_iter(), &mut textures, |_| false);
        }
        assert_eq!(shots.shots.len(), 1);
        assert_eq!(shots.shots[0].side, 100);
    }

    #[test]
    fn a_dragged_game_window_does_not_keep_a_picture_for_every_size() {
        let mut textures = UiTextures::new();
        let mut shots = Shots::default();
        let party = [('a', false, 1u64), ('b', false, 2), ('c', false, 3)];
        for i in 0..200 {
            shots.get('a', false, 100. + i as f32);
            shots.orders(party.into_iter(), &mut textures, |_| false);
            assert!(shots.shots.len() <= party.len() * (1 + SPARE));
        }
        // The size that is shown now is there for everybody.
        let now = shots.shots.iter().filter(|s| s.side == 598).count();
        assert_eq!(now, party.len());
        // Two windows in turn find their pictures again.
        for i in 0..20 {
            let side = [40., 60.][i % 2];
            shots.get('a', false, side);
            let made = shots.orders(party.into_iter(), &mut textures, |_| false);
            assert!(i < 2 || made.is_empty(), "{i}");
        }
    }
}
