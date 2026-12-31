//! Lip synchronisation of a speaking thing (`lipsync` §3, §4; `conversation` §10.2; `animation` §6.3
//! "Lip synchronisation lag").
//!
//! A [`LipSync`] is started with a voice: the voice's lip track, the play-time origin (the real-time millisecond clock
//! at the start) and the end in game time (the start plus the sound's duration). While it is active, each frame the
//! two rows of the play time give two mouth shapes with weights 1 − φ and φ; the bone of each shape (the motion set's
//! `mouth` line, `nms` §4.5) gets the shape's vector, twice, times its weight, added to the rotation of the current
//! pose ([`mouth_additions`], [`add_to_pose`]).
//!
//! A line whose words or voice are known moves the mouth by a smooth curve instead ([`super::mouth`]). The curve is
//! worked out while the voice starts ([`Coming`]); the original shapes remain for a line without one.

use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use vtm_formats::lipsync::{Blend, Track};
use vtm_formats::nms::MotionSet;

use super::mouth::{Curve, Shape, let_go};
use crate::anim::pose::BonePose;

/// The factor of a shape's vector.
pub const SHAPE_FACTOR: f32 = 2.0;

/// A curve that comes this long after the voice (ms) moves the mouth at once; a later one comes in over the time below.
const ON_TIME_MS: u64 = 40;
const COME_IN_MS: f32 = 90.0;

/// The curve of a line that is worked out beside the game: empty until it is done, `None` when nothing came of it.
pub type Coming = Arc<OnceLock<Option<Curve>>>;

/// What moves a mouth at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Movement {
    /// The original shapes of the lip track.
    Track(Blend),
    /// The curve of the line.
    Mouth(Shape),
}

/// The lip synchronisation of one thing with one voice.
#[derive(Clone, Debug, PartialEq)]
pub struct LipSync {
    /// The voice's lip track; `None` without one or without rows.
    pub track: Option<Rc<Track>>,
    /// The curve that moves the mouth; `None` for the original shapes.
    pub mouth: Option<Coming>,
    /// The real-time clock when the curve was first there.
    came_ms: Option<u64>,
    /// The sound (voice) it follows: it ends when that voice is stopped or released.
    pub sound: u32,
    /// The real-time clock (ms) when the voice started: the play time is measured from it.
    pub start_real_ms: u64,
    /// The game time (ms) at which it ends: the start plus the sound's duration.
    pub end_game_ms: u64,
}

impl LipSync {
    /// Starts with the voice of `sound`, whose duration is `duration_ms`, at the given clocks. `None` for a track
    /// without rows (no lip synchronisation, §1) when no curve is coming either.
    pub fn start(
        track: Option<Rc<Track>>,
        mouth: Option<Coming>,
        sound: u32,
        real_ms: u64,
        game_ms: u64,
        duration_ms: u64,
    ) -> Option<LipSync> {
        let track = track.filter(|t| !t.rows.is_empty());
        if track.is_none() && mouth.is_none() {
            return None;
        }
        Some(LipSync {
            track,
            mouth,
            came_ms: None,
            sound,
            start_real_ms: real_ms,
            end_game_ms: game_ms.saturating_add(duration_ms),
        })
    }

    /// Whether it is still active at game time `game_ms`.
    pub fn active(&self, game_ms: u64) -> bool {
        game_ms < self.end_game_ms
    }

    /// The two shapes and weights at real time `real_ms` (the play time is never below 0).
    pub fn blend(&self, real_ms: u64) -> Option<Blend> {
        self.track
            .as_ref()?
            .blend(real_ms.saturating_sub(self.start_real_ms))
    }

    /// What moves the mouth at real time `real_ms`. It stays shut while its curve is worked out.
    pub fn movement(&mut self, real_ms: u64) -> Option<Movement> {
        let curve = match self.mouth.as_deref().map(OnceLock::get) {
            Some(Some(Some(curve))) => curve,
            Some(None) => return Some(Movement::Mouth(Shape::default())),
            None | Some(Some(None)) => return self.blend(real_ms).map(Movement::Track),
        };
        let came = *self.came_ms.get_or_insert(real_ms);
        let shape = curve.at(real_ms.saturating_sub(self.start_real_ms) as f32 / 1000.0);
        if came.saturating_sub(self.start_real_ms) <= ON_TIME_MS {
            return Some(Movement::Mouth(shape));
        }
        let x = (real_ms.saturating_sub(came) as f32 / COME_IN_MS).min(1.0);
        Some(Movement::Mouth(shape.faded(x * x * (3.0 - 2.0 * x))))
    }

    /// Tells this line from the one before and the one after it.
    pub fn line(&self) -> (u32, u64) {
        (self.sound, self.start_real_ms)
    }
}

/// The mouth a thing showed last. A line that is cut off or replaced lets go of it softly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    line: Option<(u32, u64)>,
    shape: Shape,
    at_ms: u64,
    left: Option<(Shape, u64)>,
}

impl Shown {
    /// The shape of a frame from the running line and its shape; `None` when the mouth belongs to the animation.
    pub fn next(&mut self, now: Option<((u32, u64), Shape)>, real_ms: u64) -> Option<Shape> {
        if real_ms < self.at_ms {
            // Another scene with a new clock.
            *self = Shown::default();
        }
        let line = now.map(|n| n.0);
        if line != self.line {
            self.line = line;
            if self.shape.speaks > 0.0 {
                self.left = Some((self.shape, self.at_ms));
            }
        }
        self.at_ms = real_ms;
        let left = self.left.and_then(|(s, at)| let_go(s, real_ms - at));
        if left.is_none() {
            self.left = None;
        }
        let shape = match (now.map(|n| n.1), left) {
            (Some(a), Some(b)) => Some(a.with(b)),
            (a, b) => a.or(b),
        };
        self.shape = shape.unwrap_or_default();
        shape
    }
}

/// What a mouth adds to one bone of a pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Addition {
    pub bone: usize,
    pub add: BonePose,
    /// The rotation of the widest shape of a curve's motion set; zero for the original shapes, which are only added.
    pub widest: [f32; 3],
    /// How far the words take the jaw over from the animation, see [`Shape::words`].
    pub words: f32,
}

impl Addition {
    /// The rotation to add to a bone that the animation has turned by `clip`.
    ///
    /// Many clips open the mouth themselves. Speech on top would open it too far and never close the lips, so words
    /// take the place of the clip's opening, and a cry opens the mouth no further than the widest shape or the clip.
    /// A clip that turns the jaw the other way keeps that: it closes the mouth of a model whose jaw hangs.
    fn turn(&self, clip: [f32; 3]) -> [f32; 3] {
        let size = self.widest.iter().map(|x| x * x).sum::<f32>().sqrt();
        if size < 1e-3 {
            return self.add.rotation;
        }
        let way = self.widest.map(|x| x / size);
        let opening = |v: [f32; 3]| v.iter().zip(way).map(|(x, w)| x * w).sum::<f32>();
        let clip = opening(clip).max(0.0);
        let taken = clip * self.words;
        let kept = clip - taken;
        let over = (kept + opening(self.add.rotation) - kept.max(size)).max(0.0);
        std::array::from_fn(|c| self.add.rotation[c] - way[c] * (taken + over))
    }
}

/// The rotations (degrees, `nad` convention) a blend adds to the bones of a motion set's mouth shapes: for
/// each of the two shapes with a non-zero weight w, the shape's bone gets 2 · w · v. A shape the set does not define
/// adds nothing. Both additions are kept when they name the same bone.
pub fn mouth_additions(set: &MotionSet, blend: &Blend) -> Vec<Addition> {
    let mut out = Vec::with_capacity(2);
    for (shape, w) in [blend.first, blend.second] {
        if w == 0.0 {
            continue;
        }
        let Some(Some(m)) = set.mouths.get(usize::from(shape)) else {
            continue;
        };
        if m.vector == [0.0; 3] {
            continue;
        }
        out.push(Addition {
            bone: usize::from(m.value),
            add: BonePose {
                rotation: m.vector.map(|c| SHAPE_FACTOR * w * c),
                offset: [0.0; 3],
            },
            ..Addition::default()
        });
    }
    out
}

/// Adds a mouth to a pose (bones beyond the pose are left out).
pub fn add_to_pose(pose: &mut [BonePose], adds: &[Addition]) {
    for a in adds {
        if let Some(b) = pose.get_mut(a.bone) {
            let turn = a.turn(b.rotation);
            b.rotation = std::array::from_fn(|c| b.rotation[c] + turn[c]);
            b.offset = std::array::from_fn(|c| b.offset[c] + a.add.offset[c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpg::conversation::mouth::{Spoken, additions};
    use vtm_formats::lipsync::Row;
    use vtm_formats::nms::Mouth;

    fn set() -> MotionSet {
        let x = [0.0, -1.5, -4.5, -8.0, -5.5, -3.0, -7.0, 2.0, -4.5];
        MotionSet {
            mouths: x.map(|x| {
                Some(Mouth {
                    value: 1,
                    vector: [x, 0.0, 0.0],
                    vector_stored: true,
                })
            }),
            ..MotionSet::default()
        }
    }

    fn track() -> Rc<Track> {
        Rc::new(Track {
            rows: (0..60)
                .map(|i| Row {
                    frame: i as i64,
                    shape: [0, 3][i % 2],
                    none: false,
                })
                .collect(),
        })
    }

    fn curve() -> Curve {
        Spoken {
            text: b"All of this is yours, my lord.",
            seconds: 2.0,
            ..Spoken::default()
        }
        .curve()
        .unwrap()
    }

    fn shape(m: Option<Movement>) -> Shape {
        match m {
            Some(Movement::Mouth(s)) => s,
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn a_line_without_a_curve_keeps_its_original_shapes() {
        let start = |t, m| LipSync::start(t, m, 5, 1000, 400, 2000);
        assert_eq!(start(None, None), None);
        assert_eq!(start(Some(Rc::default()), None), None);
        let plain = start(Some(track()), None).unwrap();
        let blend = plain.blend(1100).map(Movement::Track);
        assert!(blend.is_some());
        assert_eq!(plain.clone().movement(1100), blend);
        assert!(plain.active(2399) && !plain.active(2400));

        // The same when nothing came of the curve. Until then the mouth waits.
        let coming = Coming::default();
        let mut l = start(Some(track()), Some(Arc::clone(&coming))).unwrap();
        assert_eq!(shape(l.movement(1100)), Shape::default());
        coming.set(None).unwrap();
        assert_eq!(l.movement(1100), blend);
        // Without a track there is nothing left to show.
        let mut l = start(None, Some(coming)).unwrap();
        assert_eq!(l.movement(1100), None);
    }

    #[test]
    fn a_curve_moves_the_mouth_at_once_or_comes_in_softly() {
        let whole = curve();
        let at = |ms: u64| whole.at((ms - 1000) as f32 / 1000.0);
        let coming = Coming::default();
        let mut early = LipSync::start(None, Some(coming.clone()), 5, 1000, 0, 2000).unwrap();
        let mut late = early.clone();
        assert_eq!(shape(late.movement(1016)), Shape::default());
        coming.set(Some(whole.clone())).unwrap();
        assert_eq!(shape(early.movement(1032)), at(1032));
        let mut last = Shape::default();
        for ms in 1300..1500 {
            let s = shape(late.movement(ms));
            assert!((s.open - last.open).abs() < 0.04, "{ms}: {last:?} {s:?}");
            assert_eq!(shape(early.movement(ms)), at(ms));
            last = s;
        }
        assert_eq!(last, at(1499));
        assert!((1300..1500).any(|ms| at(ms).open > 0.3));
    }

    #[test]
    fn a_line_cut_off_lets_go_of_the_mouth() {
        let open = Shape {
            open: 0.8,
            speaks: 1.0,
            words: 1.0,
            ..Shape::default()
        };
        let mut shown = Shown::default();
        assert_eq!(shown.next(None, 990), None);
        assert_eq!(shown.next(Some(((5, 900), open)), 1000), Some(open));
        let mut last = open.open;
        for ms in 1001..1130 {
            let s = shown.next(None, ms).unwrap();
            assert!(s.open <= last && last - s.open < 0.02, "at {ms}");
            last = s.open;
        }
        assert_eq!(shown.next(None, 1200), None);
        assert_eq!(
            shown,
            Shown {
                at_ms: 1200,
                ..Shown::default()
            }
        );

        // The next line starts from the open mouth of the one before.
        shown.next(Some(((5, 1200), open)), 1300);
        let next = shown
            .next(Some(((6, 1301), Shape::default())), 1301)
            .unwrap();
        assert!(next.open > 0.79);
        let next = shown.next(Some(((6, 1301), Shape::default())), 1500);
        assert_eq!(next, Some(Shape::default()));

        // A loaded game has another clock.
        shown.next(Some(((5, 1200), open)), 1600);
        assert_eq!(shown.next(None, 20), None);
    }

    #[test]
    fn words_take_the_jaw_from_the_animation() {
        let set = set();
        let jaw = |clip: f32, s: Shape| {
            let mut pose = [BonePose::default(); 2];
            pose[1].rotation = [clip, 3.0, 0.0];
            let adds = additions(&set, s, |_| None);
            add_to_pose(&mut pose, adds.as_slice());
            assert_eq!(pose[0], BonePose::default());
            assert_eq!(pose[1].rotation[1..], [3.0, 0.0]);
            pose[1].rotation[0]
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");
        let word = |open: f32| Shape {
            open,
            speaks: 1.0,
            words: 1.0,
            ..Shape::default()
        };
        let cry = |open: f32| Shape {
            words: 0.0,
            ..word(open)
        };
        // The lips close although the clip holds the mouth open.
        near(jaw(-15.0, word(0.0)), 0.0);
        near(jaw(-15.0, word(0.5)), -8.0);
        near(jaw(0.0, word(1.0)), -16.0);
        // A jaw that hangs at rest is lifted by its clips, and opens from there.
        near(jaw(12.0, word(0.5)), 4.0);
        // A cry comes on top, up to the widest shape. A clip may open the mouth further.
        near(jaw(-4.0, cry(0.5)), -12.0);
        near(jaw(-12.0, cry(0.5)), -16.0);
        near(jaw(-25.0, cry(0.5)), -25.0);
        // At rest the clip has it.
        near(jaw(-15.0, Shape::default()), -15.0);
        near(jaw(-15.0, word(0.0).faded(0.5)), -7.5);
    }

    #[test]
    fn the_original_shapes_are_added_as_they_are() {
        let blend = Blend {
            first: (3, 0.25),
            second: (7, 0.75),
        };
        let adds = mouth_additions(&set(), &blend);
        let mut pose = [BonePose::default(); 2];
        pose[1].rotation = [-20.0, 1.0, 2.0];
        add_to_pose(&mut pose, &adds);
        assert_eq!(pose[1].rotation, [-20.0 - 4.0 + 3.0, 1.0, 2.0]);
        // Bones beyond the pose are left out.
        add_to_pose(&mut pose[..1], &adds);
        assert_eq!(pose[0], BonePose::default());
    }
}
