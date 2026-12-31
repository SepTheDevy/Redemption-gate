//! Where somebody looks. The clips of the game keep a head straight ahead whatever goes on around it. This turns the
//! neck and the head on top of any clip: towards a person, up at the sky, through a nod or a shake.
//!
//! The clip keeps its own small movements. Only its usual direction is replaced.

use super::pose::{Affine, BonePose, euler};
use vtm_formats::nms::{MotionSet, attach_id};
use vtm_formats::nod::Nod;

/// How far a head turns from the direction of the body, left and right, and up and down, in degrees.
const SIDEWAYS: f32 = 62.0;
const UPWARDS: f32 = 26.0;
/// How far it turns away from what the clip does.
const REACH: f32 = 58.0;
/// The fastest turn, in degrees a second.
const FASTEST: f32 = 230.0;
/// The stiffness of the neck. A turn takes about half a second.
const STIFF: f32 = 7.5;
/// How long the average direction of a clip is measured, in seconds.
const HABIT: f32 = 1.4;

/// Whether a body was built the other way round, with the face over the back of the thing. One in the game was: he
/// sits at his machines with his back to every guest, and only the bones of his face tell so.
pub fn built_backwards(nod: &Nod, set: &MotionSet) -> bool {
    let middle = |name: &[u8]| {
        let bone = u8::try_from(set.attach_bone(attach_id(name)?)).ok()?;
        let mut sum = [0.0f64; 2];
        let mut n = 0.0;
        for v in nod.vertices.iter().filter(|v| v.bone == bone) {
            sum[0] += f64::from(v.position[0]);
            sum[1] += f64::from(v.position[1]);
            n += 1.0;
        }
        (n > 0.0).then(|| sum.map(|s| s / n))
    };
    let (Some(head), Some(jaw)) = (middle(b"Head"), middle(b"Jaw")) else {
        return false;
    };
    let (aside, ahead) = (jaw[0] - head[0], jaw[1] - head[1]);
    ahead < -3.5 && -ahead > 2.0 * aside.abs()
}

/// The bones that turn a head, from the chest up, each with its share of the turn so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Neck {
    chain: Vec<(usize, f64)>,
    head: usize,
    forward: [f64; 3],
    /// See [`built_backwards`].
    behind: bool,
}

impl Neck {
    /// The neck of a model, or `None` when its motions name no head.
    pub fn of(nod: &Nod, set: &MotionSet) -> Option<Neck> {
        let bone = |name: &[u8]| {
            attach_id(name)
                .and_then(|id| usize::try_from(set.attach_bone(id)).ok())
                .filter(|&b| b < nod.bones.len())
        };
        let head = bone(b"Head").or_else(|| bone(b"Helmet"))?;
        let hands: Vec<usize> = [&b"Rfingers"[..], b"Lfingers", b"Weapon"]
            .into_iter()
            .filter_map(bone)
            .collect();
        let above = |b: usize| std::iter::successors(Some(b), |&b| nod.parent_of(b)).take(64);
        let free: Vec<usize> = above(head)
            .take_while(|&b| nod.parent_of(b).is_some())
            .take_while(|&b| !hands.iter().any(|&hand| above(hand).any(|a| a == b)))
            .take(4)
            .collect();
        // Without a neck the chest would take the whole head turn.
        if free.is_empty() {
            return None;
        }
        let chest = free
            .last()
            .and_then(|&b| nod.parent_of(b))
            .filter(|&b| !hands.is_empty() && nod.parent_of(b).is_some());
        let lean = if chest.is_some() { 0.14 } else { 0.0 };
        let mut chain: Vec<(usize, f64)> = chest.map(|b| (b, lean)).into_iter().collect();
        let n = free.len() as f64;
        for (i, &b) in free.iter().rev().enumerate() {
            // The neck brings a little less than half of the turn, the head the rest.
            let part = if free.len() == 1 || b == head {
                1.0
            } else {
                0.45 * (i as f64 + 1.0) / (n - 1.0)
            };
            chain.push((b, lean + (1.0 - lean) * part));
        }
        let behind = built_backwards(nod, set);
        let sign = if behind { -1.0 } else { 1.0 };
        let inverse = Affine::from_mat34(&nod.bones[head].inverse_rest).r;
        let forward = std::array::from_fn(|i| sign * inverse[i][1]);
        Some(Neck {
            chain,
            head,
            forward,
            behind,
        })
    }

    /// The way the face points in the space of the model.
    fn ahead(&self, world: &[Affine]) -> [f64; 3] {
        world.get(self.head).map_or([0.0; 3], |w| {
            std::array::from_fn(|i| (0..3).map(|k| w.r[i][k] * self.forward[k]).sum())
        })
    }

    /// The direction of the face as the body sees it: degrees to the left of straight ahead, and up.
    pub fn facing(&self, world: &[Affine]) -> [f32; 2] {
        let [x, y, z] = self.ahead(world);
        direction(if self.behind { [-x, -y, z] } else { [x, y, z] })
    }

    /// The bone rotations that turn the face by `turn`: degrees to the left, up, and tilted to the right shoulder.
    pub fn turned(
        &self,
        nod: &Nod,
        pose: &[BonePose],
        world: &[Affine],
        turn: [f32; 3],
    ) -> Vec<(usize, [f32; 3])> {
        if world.len() < nod.bones.len() || turn.iter().all(|t| t.abs() < 0.01) {
            return Vec::new();
        }
        let yaw = f64::from(direction(self.ahead(world))[0]);
        let mut out = Vec::with_capacity(self.chain.len());
        let mut below: Option<(usize, [[f64; 3]; 3])> = None;
        for &(b, share) in &self.chain {
            if pose.get(b).is_none() {
                return Vec::new();
            }
            let part = turn.map(|t| f64::from(t) * share);
            let q = times(
                &times(&about(2, yaw + part[0]), &about(0, part[1])),
                &times(&about(1, part[2]), &about(2, -yaw)),
            );
            let new = times(&q, &world[b].r);
            let parent = match (nod.parent_of(b), &below) {
                (Some(p), Some((last, r))) if *last == p => *r,
                (Some(p), _) => world[p].r,
                (None, _) => Affine::IDENTITY.r,
            };
            out.push((b, euler(&times(&transposed(&parent), &new))));
            below = Some((b, new));
        }
        out
    }
}

/// Degrees to the left of +y and up of a direction.
pub fn direction(f: [f64; 3]) -> [f32; 2] {
    let flat = f[0].hypot(f[1]);
    if flat < 1e-6 && f[2].abs() < 1e-6 {
        return [0.0; 2];
    }
    let yaw = if flat < 1e-6 {
        0.0
    } else {
        (-f[0]).atan2(f[1])
    };
    [
        yaw.to_degrees() as f32,
        f[2].atan2(flat).to_degrees() as f32,
    ]
}

/// The rotation around one axis of the model.
fn about(axis: usize, degrees: f64) -> [[f64; 3]; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = [[0.0; 3]; 3];
    m[axis][axis] = 1.0;
    m[a][a] = c;
    m[b][b] = c;
    m[a][b] = -s;
    m[b][a] = s;
    m
}

fn times(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn transposed(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| a[j][i]))
}

/// A small movement of the head that says something by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeadMove {
    /// One slow nod with a smaller one after it.
    Nod,
    /// One short dip on a stressed word.
    Beat,
    Shake,
    /// The head leans to one side for a while, as when somebody waits for an answer.
    Tilt,
    /// The head sinks and comes back up.
    Drop,
}

impl HeadMove {
    pub fn seconds(self) -> f32 {
        match self {
            HeadMove::Nod => 1.15,
            HeadMove::Beat => 0.5,
            HeadMove::Shake => 1.5,
            HeadMove::Tilt => 2.4,
            HeadMove::Drop => 2.8,
        }
    }

    /// Left, up and tilt in degrees `t` seconds after the start.
    fn at(self, t: f32) -> [f32; 3] {
        let whole = self.seconds();
        if !(0.0..whole).contains(&t) {
            return [0.0; 3];
        }
        let p = t / whole;
        // Rises, stays and falls again without a corner.
        let held = |rise: f32, fall: f32| smooth(p / rise) * smooth((1.0 - p) / fall);
        let wave = |turns: f32| (p * turns * std::f32::consts::TAU).sin();
        match self {
            HeadMove::Nod => {
                let dip = 0.5 - 0.5 * (p * 2.0 * std::f32::consts::TAU).cos();
                [0.0, -10.0 * dip * if p < 0.5 { 1.0 } else { 0.5 }, 0.0]
            }
            HeadMove::Beat => [0.0, -5.0 * (p * std::f32::consts::PI).sin().powi(2), 0.0],
            HeadMove::Shake => [11.0 * wave(2.5) * (1.0 - p) * smooth(p / 0.12), 0.0, 0.0],
            HeadMove::Tilt => [0.0, 0.0, 8.0 * held(0.25, 0.3)],
            HeadMove::Drop => [0.0, -13.0 * held(0.25, 0.35), 0.0],
        }
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The neck of one person at work.
#[derive(Clone, Debug, PartialEq)]
pub struct Gaze {
    /// Where the face shall point as the body sees it: degrees to the left of straight ahead, and up.
    pub goal: [f32; 2],
    /// How much of that the head does, 0–1. At 0 it follows the clip alone.
    pub weight: f32,
    /// The speed of the turn, 1 for an ordinary look.
    pub pace: f32,
    habit: Option<[f32; 2]>,
    now: [f32; 2],
    speed: [f32; 2],
    moves: Vec<(HeadMove, f32, f32)>,
}

impl Default for Gaze {
    fn default() -> Gaze {
        Gaze {
            goal: [0.0; 2],
            weight: 0.0,
            pace: 1.0,
            habit: None,
            now: [0.0; 2],
            speed: [0.0; 2],
            moves: Vec::new(),
        }
    }
}

impl Gaze {
    /// Starts a small head movement. A running one of the same kind is not started twice.
    pub fn start(&mut self, step: HeadMove, strength: f32) {
        if !self.moves.iter().any(|m| m.0 == step) {
            self.moves.push((step, strength, 0.0));
        }
    }

    /// Whether the head is back with its clip.
    pub fn at_rest(&self) -> bool {
        self.weight == 0.0
            && self.moves.is_empty()
            && self.now.iter().chain(&self.speed).all(|v| v.abs() < 0.05)
    }

    /// Moves on by `dt` seconds. `clip` is the direction the clip gives the face. Returns the turn to add to it.
    pub fn step(&mut self, clip: [f32; 2], dt: f32) -> [f32; 3] {
        let dt = dt.clamp(0.0, 0.25);
        let slow = 1.0 - (-dt / HABIT).exp();
        let habit = self.habit.get_or_insert(clip);
        for (h, c) in habit.iter_mut().zip(clip) {
            *h += (c - *h) * slow;
        }
        let habit = *habit;
        let goal = [
            self.goal[0].clamp(-SIDEWAYS, SIDEWAYS),
            self.goal[1].clamp(-UPWARDS, UPWARDS),
        ];
        let want: [f32; 2] = std::array::from_fn(|i| {
            let reach = if i == 0 { REACH } else { UPWARDS };
            (self.weight * (goal[i] - habit[i])).clamp(-reach, reach)
        });
        let steps = (dt / 0.01).ceil().max(1.0);
        let h = dt / steps;
        let stiff = STIFF * self.pace;
        for _ in 0..steps as u32 {
            for ((now, speed), want) in self.now.iter_mut().zip(&mut self.speed).zip(want) {
                let pull = stiff * stiff * (want - *now) - 2.0 * stiff * *speed;
                *speed = (*speed + pull * h).clamp(-FASTEST, FASTEST);
                *now += *speed * h;
            }
        }
        for m in &mut self.moves {
            m.2 += dt;
        }
        self.moves.retain(|m| m.2 < m.0.seconds());
        let mut out = [self.now[0], self.now[1], 0.0];
        for &(step, strength, t) in &self.moves {
            for (o, v) in out.iter_mut().zip(step.at(t)) {
                *o += v * strength;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::pose::{blend_soft, bone_world};
    use super::*;
    use vtm_formats::nms::Attach;
    use vtm_formats::nod::Bone;

    /// Hips, chest, neck, head and one arm on the chest.
    fn person() -> (Nod, MotionSet) {
        let at = [
            [0.0, 0.0, 100.0],
            [0.0, 0.0, 40.0],
            [0.0, 0.0, 15.0],
            [0.0, 0.0, 10.0],
            [20.0, 0.0, 0.0],
        ];
        let parent = [-1i16, 0, 1, 2, 1];
        let mut height = [0.0f32; 5];
        let bones = (0..5)
            .map(|i| {
                height[i] = at[i][2] + usize::try_from(parent[i]).map_or(0.0, |p| height[p]);
                let mut inverse = Affine::IDENTITY;
                inverse.t[2] = -f64::from(height[i]);
                Bone {
                    rest_translation: at[i],
                    inverse_rest: inverse.to_mat34(),
                    next_sibling: -1,
                    first_child: -1,
                    parent: parent[i],
                }
            })
            .collect();
        let nod = Nod {
            version: 7,
            materials: Vec::new(),
            flags: 0,
            bounds: [0.0; 6],
            bones,
            mesh_names: Vec::new(),
            vertices: Vec::new(),
            lod: None,
            faces: Vec::new(),
            groups: Vec::new(),
        };
        let tag = |name: &[u8], bone| Attach {
            id: attach_id(name).unwrap(),
            name: name.to_vec(),
            bone,
            offset: [0.0; 3],
        };
        let set = MotionSet {
            attach: vec![tag(b"Head", 3), tag(b"Rfingers", 4)],
            ..MotionSet::default()
        };
        (nod, set)
    }

    #[test]
    fn the_face_ends_up_where_it_was_told_and_the_arm_hardly_moves() {
        let (nod, set) = person();
        let neck = Neck::of(&nod, &set).unwrap();
        assert_eq!(
            neck.chain.iter().map(|c| c.0).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        let mut pose = vec![BonePose::default(); 5];
        pose[0].rotation = [3.0, -4.0, 25.0];
        pose[2].rotation = [-8.0, 5.0, 10.0];
        let world = bone_world(&nod, &pose);
        let from = neck.facing(&world);
        for turn in [[40.0, 10.0, 0.0], [-50.0, -15.0, 0.0], [12.0, 0.0, 8.0]] {
            let hand = world[4].t;
            let mut bent = pose.clone();
            for (b, r) in neck.turned(&nod, &pose, &world, turn) {
                bent[b].rotation = r;
            }
            let after = bone_world(&nod, &bent);
            let to = neck.facing(&after);
            assert!(
                (to[0] - from[0] - turn[0]).abs() < 1.0,
                "{turn:?} {from:?} {to:?}"
            );
            assert!(
                (to[1] - from[1] - turn[1]).abs() < 0.7,
                "{turn:?} {from:?} {to:?}"
            );
            let far = (0..3)
                .map(|i| (after[4].t[i] - hand[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            assert!(far < 4.0, "{far}");
        }
    }

    /// The same person with a face, built the other way round or not.
    fn faced(behind: bool) -> (Nod, MotionSet) {
        let (mut nod, mut set) = person();
        let ahead = if behind { -8.0 } else { 8.0 };
        for (bone, y) in [(3, 0.0), (3, 2.0), (3, -2.0), (4, ahead), (4, ahead + 1.0)] {
            nod.vertices.push(vtm_formats::nod::Vertex {
                position: [0.0, y, 160.0],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                weight: 1.0,
                bone,
            });
        }
        set.attach[1] = Attach {
            id: attach_id(b"Jaw").unwrap(),
            name: b"Jaw".to_vec(),
            bone: 4,
            offset: [0.0; 3],
        };
        (nod, set)
    }

    #[test]
    fn who_was_built_backwards_still_looks_to_the_own_left_and_up() {
        assert!(!built_backwards(&person().0, &person().1));
        let mut ways = vec![];
        for behind in [false, true] {
            let (nod, set) = faced(behind);
            assert_eq!(built_backwards(&nod, &set), behind);
            let neck = Neck::of(&nod, &set).unwrap();
            let pose = vec![BonePose::default(); 5];
            let world = bone_world(&nod, &pose);
            assert!(neck.facing(&world).iter().all(|a| a.abs() < 0.01));
            let mut bent = pose.clone();
            for (b, r) in neck.turned(&nod, &pose, &world, [40.0, 12.0, 0.0]) {
                bent[b].rotation = r;
            }
            let after = bone_world(&nod, &bent);
            let to = neck.facing(&after);
            assert!((to[0] - 40.0).abs() < 1.0 && (to[1] - 12.0).abs() < 1.0);
            ways.push(neck.ahead(&after));
        }
        // Seen from outside the two look opposite ways, and both of them up.
        let [a, b] = [ways[0], ways[1]];
        assert!((a[0] + b[0]).abs() < 0.02 && (a[1] + b[1]).abs() < 0.02);
        assert!((a[2] - b[2]).abs() < 0.02 && a[2] > 0.1);
    }

    #[test]
    fn a_turn_starts_gently_and_never_runs_past_its_goal() {
        let mut g = Gaze {
            goal: [45.0, 0.0],
            weight: 1.0,
            ..Gaze::default()
        };
        let mut last = 0.0;
        let mut fastest = 0.0f32;
        for i in 0..90 {
            let now = g.step([0.0; 2], 1.0 / 30.0)[0];
            if i == 0 {
                assert!(now < 3.0, "{now}");
            }
            assert!(now >= last - 0.01 && now < 45.5, "{now}");
            fastest = fastest.max((now - last) * 30.0);
            last = now;
        }
        assert!((last - 45.0).abs() < 0.3, "{last}");
        assert!((60.0..=FASTEST).contains(&fastest), "{fastest}");
        g.weight = 0.0;
        for _ in 0..120 {
            g.step([0.0; 2], 1.0 / 30.0);
        }
        assert!(g.at_rest());
    }

    #[test]
    fn a_nod_goes_down_a_shake_goes_both_ways_and_both_end() {
        for step in [
            HeadMove::Nod,
            HeadMove::Beat,
            HeadMove::Shake,
            HeadMove::Tilt,
            HeadMove::Drop,
        ] {
            let mut g = Gaze::default();
            g.start(step, 1.0);
            g.start(step, 1.0);
            assert_eq!(g.moves.len(), 1);
            let mut low = [0.0f32; 3];
            let mut high = [0.0f32; 3];
            let mut last = [0.0f32; 3];
            for _ in 0..100 {
                let now = g.step([0.0; 2], 1.0 / 30.0);
                for i in 0..3 {
                    low[i] = low[i].min(now[i]);
                    high[i] = high[i].max(now[i]);
                    assert!((now[i] - last[i]).abs() < 7.0, "{step:?} jumps");
                }
                last = now;
            }
            assert!(g.at_rest(), "{step:?}");
            match step {
                HeadMove::Shake => assert!(low[0] < -3.0 && high[0] > 5.0, "{low:?} {high:?}"),
                HeadMove::Tilt => assert!(high[2] > 6.0),
                _ => assert!(low[1] < -4.0 && high[1] < 0.1, "{step:?} {low:?}"),
            }
        }
    }

    #[test]
    fn a_soft_fade_takes_the_short_way() {
        // The same arm written with two sets of angles, 180 degrees apart in every number.
        let mut pose = [BonePose::default(); 2];
        pose[1].rotation = [170.0, 10.0, 175.0];
        let mut from = [BonePose::default(); 2];
        from[1].rotation = [-10.0, 170.0, -5.0];
        let whole = |r: [f32; 3]| Affine::from_euler(r, [0.0; 3]).r;
        let target = whole(pose[1].rotation);
        for w in [0.25f32, 0.5, 0.75] {
            let mut p = pose;
            blend_soft(&mut p, &from, w, false);
            let now = whole(p[1].rotation);
            for i in 0..3 {
                for j in 0..3 {
                    assert!((now[i][j] - target[i][j]).abs() < 0.02, "{w} {i} {j}");
                }
            }
        }
        let mut p = pose;
        blend_soft(&mut p, &from, 0.0, false);
        let now = whole(p[1].rotation);
        assert!((now[0][0] - target[0][0]).abs() < 1e-3);
    }
}
