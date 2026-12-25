//! Routing for the three tactical locations. All geometry reads happen on
//! the game thread before taking the mixer lock.
use super::{EventLog, SoundSystem};
use vtm_audio::cave::Source;

type Pos = [f32; 3];

/// Animation tags bypass the combat cue queue. Apply Silence of Death to
/// those steps too. Leave speech, music and scripted ambience alone.
pub(super) struct Footfalls {
    leader: Pos,
    metre: f32,
    silence: bool,
    members: usize,
}

impl Footfalls {
    pub(super) fn gain(&self, name: &str, by: Option<&str>, at: Pos) -> Option<f32> {
        if !is_step(name) {
            return Some(1.);
        }
        let metres = super::distance(self.leader, at) as f32 / self.metre;
        if self.silence && metres <= 7. {
            return None;
        }
        // Three or four synchronized steps can drown out a cast. Keep
        // the controlled actor distinct, with lighter steps behind them.
        Some(
            if self.members > 1 && by.is_some_and(|s| s.starts_with("player:")) {
                if metres < 0.45 { 0.72 } else { 0.46 }
            } else {
                1.
            },
        )
    }
}
fn is_step(name: &str) -> bool {
    name.contains("_walk_") || name.starts_with("footstep_")
}

#[derive(Clone, Debug)]
pub(super) struct Placement {
    gain: f32,
    range: f32,
    path: Option<(Pos, Pos, f32)>,
}
impl Placement {
    pub(super) fn new(name: &str, by: Option<&str>, loops: u32, range: Option<f32>) -> Self {
        let feeding =
            name.starts_with("bite_") || name.contains("_idle_") || name.contains("_chitter_");
        let actor = by.is_some_and(|s| s.starts_with("scene:"));
        let step = is_step(name);
        let gain = if feeding {
            0.30
        } else if actor && (step || loops == 0) {
            0.38
        } else if actor {
            0.56
        } else if step {
            0.70
        } else if loops == 0 {
            0.66
        } else {
            0.88
        };
        Self {
            gain,
            range: range.filter(|d| *d > 0.).unwrap_or(f32::INFINITY),
            path: None,
        }
    }

    fn listen(
        &mut self,
        ear: Pos,
        at: Pos,
        right: Pos,
        metre: f32,
        visible: &impl Fn(Pos, Pos) -> bool,
    ) -> Source {
        let dist = |a: Pos, b: Pos| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        let delta = dist(ear, at);
        let side = ((at[0] - ear[0]) * right[0]
            + (at[1] - ear[1]) * right[1]
            + (at[2] - ear[2]) * right[2])
            / delta.max(0.01);
        let metres = delta / metre;
        // Sample the centre and two sides of the tunnel. A column masking
        // one ray is a partial obstruction. Never rotate rays with the camera.
        let blocked = if metres < 0.45 || delta >= self.range || metres >= 38. {
            0.
        } else if let Some((a, b, f)) = self.path
            && dist(ear, a) < 0.20 * metre
            && dist(at, b) < 0.20 * metre
        {
            f
        } else {
            let width = 0.27 * metre / delta;
            let side = [(at[1] - ear[1]) * width, (ear[0] - at[0]) * width];
            let f = [-1., 0., 1.]
                .into_iter()
                .filter(|&k| {
                    let shift = |p: Pos| [p[0] + k * side[0], p[1] + k * side[1], p[2]];
                    !visible(shift(ear), shift(at))
                })
                .count() as f32
                / 3.;
            self.path = Some((ear, at, f));
            f
        };
        Source {
            metres,
            side,
            blocked,
            gain: self.gain,
            range: self.range / metre,
        }
    }
}

impl SoundSystem {
    pub(crate) fn party_footsteps(
        &mut self,
        leader: Pos,
        metre: f32,
        silence: bool,
        members: usize,
    ) {
        self.party_steps = Some(Footfalls {
            leader,
            metre,
            silence,
            members,
        });
    }
    pub(crate) fn begin_mines(&mut self, events: &mut EventLog, t: u64) {
        self.begin_tactical(events, t, true);
    }
    pub(crate) fn begin_prague(&mut self, events: &mut EventLog, t: u64) {
        self.begin_tactical(events, t, false);
    }
    fn begin_tactical(&mut self, events: &mut EventLog, t: u64, cave: bool) {
        self.cave = cave;
        self.party_steps = None;
        self.stop_scene_loops(events, t);
        for i in 0..self.voices.len() {
            if self.voices[i].as_ref().is_some_and(|v| v.placed.is_some()) {
                self.stop_voice(i, events, t);
            }
        }
        self.following.clear();
        self.fixed_range.clear();
        self.two_d_law.clear();
        self.voice_places.clear();
        if cave {
            self.lock().begin_cave();
        } else {
            self.lock().leave_cave();
        }
        if let Some(out) = self.output.as_mut() {
            out.discard_queued();
        }
    }

    pub(crate) fn place_mines(
        &mut self,
        ear: Pos,
        right: Pos,
        metre: f32,
        visible: impl Fn(Pos, Pos) -> bool,
        trace: bool,
    ) {
        let mut batch = [None; super::VOICES_2D + super::VOICES_3D];
        for (i, v) in self.voices.iter_mut().enumerate() {
            let Some(v) = v else { continue };
            let Some(p) = &mut v.placed else { continue };
            let Some(&at) = self.voice_places.get(&i) else {
                continue;
            };
            let first = trace && p.path.is_none();
            let src = p.listen(ear, at, right, metre, &visible);
            if first {
                println!(
                    "Acoustic {} {:.2} m  side {:+.2}  blocked {:.2}  trim {:.2}  radius {:.1}",
                    v.name, src.metres, src.side, src.blocked, src.gain, src.range
                );
                p.path.get_or_insert((ear, at, src.blocked));
            }
            batch[i] = Some((self.handles[i], src));
        }
        let mut mixer = self.lock();
        for (id, source) in batch.into_iter().flatten() {
            mixer.place_sample(id, source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obfuscate_mutes_steps_inside_the_bubble_only() {
        let mut f = Footfalls {
            leader: [0.; 3],
            metre: 55.,
            silence: true,
            members: 4,
        };
        let ally = Some("player:erik");
        let stone = "stone_walk_01.wav";
        assert_eq!(f.gain(stone, ally, [385., 0., 0.]), None);
        assert_eq!(f.gain("footstep_boot.wav", None, [0.; 3]), None);
        assert_eq!(f.gain("talk.wav", ally, [0.; 3]), Some(1.));
        assert_eq!(f.gain(stone, Some("scene:foe"), [388., 0., 0.]), Some(1.));
        f.silence = false;
        assert!(f.gain(stone, ally, [64., 0., 0.]) < f.gain(stone, ally, [0.; 3]));
        f.members = 1;
        assert_eq!(f.gain(stone, ally, [0.; 3]), Some(1.));
    }
    #[test]
    fn blocks_are_world_relative_and_cached_until_someone_moves() {
        let mut p = Placement::new("bite_small.wav", Some("scene:sim1_5_1#7"), 1, Some(1650.));
        let at = [550., 0., 0.];
        let r = [1., 0., 0.];
        let a = p.listen([0.; 3], at, r, 55., &|_, b| b[1] > 0.);
        assert!((a.blocked - 2. / 3.).abs() < 1e-5);
        assert!(a.gain < 0.4 && a.side > 0.99);
        let b = p.listen([0.; 3], at, [-1., 0., 0.], 55., &|_, _| panic!());
        assert_eq!(b.blocked, a.blocked);
        assert!(b.side < -0.99);
        let c = p.listen([15., 0., 0.], at, r, 55., &|_, _| true);
        assert_eq!(c.blocked, 0.);
        assert!(c.metres < a.metres);
        assert_eq!(c.range, 30.);
    }
}
