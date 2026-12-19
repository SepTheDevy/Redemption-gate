//! Lip synchronisation of a speaking thing (`lipsync` §3, §4; `conversation` §10.2; `animation` §6.3
//! "Lip synchronisation lag").
//!
//! A [`LipSync`] is started with a voice: the voice's lip track, the play-time origin (the real-time millisecond clock
//! at the start) and the end in game time (the start plus the sound's duration). While it is active, each frame the
//! two rows of the play time give two mouth shapes with weights 1 − φ and φ; the bone of each shape (the motion set's
//! `mouth` line, `nms` §4.5) gets the shape's vector, twice, times its weight, added to the rotation of the current
//! pose ([`mouth_additions`], [`add_to_pose`]).

use std::rc::Rc;

use vtm_formats::lipsync::{Blend, Track};
use vtm_formats::nms::MotionSet;

use crate::anim::pose::BonePose;

/// The factor of a shape's vector.
pub const SHAPE_FACTOR: f32 = 2.0;

/// The lip synchronisation of one thing with one voice.
#[derive(Clone, Debug, PartialEq)]
pub struct LipSync {
    pub track: Rc<Track>,
    /// The sound (voice) it follows: it ends when that voice is stopped or released.
    pub sound: u32,
    /// The real-time clock (ms) when the voice started: the play time is measured from it.
    pub start_real_ms: u64,
    /// The game time (ms) at which it ends: the start plus the sound's duration.
    pub end_game_ms: u64,
}

impl LipSync {
    /// Starts with the voice of `sound`, whose duration is `duration_ms`, at the given clocks. `None` for a track
    /// without rows (no lip synchronisation, §1).
    pub fn start(
        track: Rc<Track>,
        sound: u32,
        real_ms: u64,
        game_ms: u64,
        duration_ms: u64,
    ) -> Option<LipSync> {
        if track.rows.is_empty() {
            return None;
        }
        Some(LipSync {
            track,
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
        self.track.blend(real_ms.saturating_sub(self.start_real_ms))
    }
}

/// The rotations (degrees, `nad` convention) a blend adds to the bones of a motion set's mouth shapes: for
/// each of the two shapes with a non-zero weight w, the shape's bone gets 2 · w · v. A shape the set does not define
/// adds nothing. Both additions are kept when they name the same bone.
pub fn mouth_additions(set: &MotionSet, blend: &Blend) -> Vec<(usize, [f32; 3])> {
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
        out.push((usize::from(m.value), m.vector.map(|c| SHAPE_FACTOR * w * c)));
    }
    out
}

/// Adds the rotations to a pose (bones beyond the pose are left out).
pub fn add_to_pose(pose: &mut [BonePose], adds: &[(usize, [f32; 3])]) {
    for &(bone, r) in adds {
        if let Some(b) = pose.get_mut(bone) {
            for (x, add) in b.rotation.iter_mut().zip(r) {
                *x += add;
            }
        }
    }
}
