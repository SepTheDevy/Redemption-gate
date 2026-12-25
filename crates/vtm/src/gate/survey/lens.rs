//! The camera of play for the choice of the spots: where it stands, what of the level it meets, and where the game
//! cuts a wall away to show the leader.
use super::plan::{Kind, Plan, along, dot, sub};
use super::{Pos, distance};

/// The lens of play stands this far behind the leader and this far above the floor, and looks down at the chest.
const BEHIND: f32 = 259.;
pub(super) const ABOVE: f32 = 446.;
const DOWN: f32 = 57.;
pub(super) const CHEST: f32 = 47.;
/// Half the width and half the height of the picture at a distance of one.
const FRAME: [f32; 2] = [1.0176, 0.636];

pub(super) struct Lens {
    pub eye: Pos,
    ahead: Pos,
    right: Pos,
    up: Pos,
    chest: Pos,
}
impl Lens {
    pub fn over(at: Pos, heading: f32) -> Self {
        let (s, c) = heading.to_radians().sin_cos();
        let (ds, dc) = DOWN.to_radians().sin_cos();
        Self {
            eye: [at[0] + s * BEHIND, at[1] - c * BEHIND, at[2] + ABOVE],
            ahead: [-s * dc, c * dc, -ds],
            right: [c, s, 0.],
            up: [-s * ds, c * ds, dc],
            chest: [at[0], at[1], at[2] + CHEST],
        }
    }
    /// Direction to a point of the picture, whose edges are at one.
    pub fn ray(&self, [x, y]: [f32; 2]) -> Pos {
        let d = along(
            along(self.ahead, self.right, x * FRAME[0]),
            self.up,
            y * FRAME[1],
        );
        let long = dot(d, d).sqrt();
        d.map(|v| v / long)
    }
    /// Where a point stands in the picture.
    pub fn place(&self, p: Pos) -> Option<[f32; 2]> {
        let d = sub(p, self.eye);
        let deep = dot(d, self.ahead);
        (deep > 1.).then(|| {
            [
                dot(d, self.right) / deep / FRAME[0],
                dot(d, self.up) / deep / FRAME[1],
            ]
        })
    }
    /// Points all over the leader from his feet to his head.
    pub fn body(&self) -> [Pos; 12] {
        std::array::from_fn(|i| {
            let up = [12., 35., 60., 85.][i / 3] - CHEST;
            let aside = [-9., 0., 9.][i % 3];
            along(along(self.chest, [0., 0., 1.], up), self.right, aside)
        })
    }
    /// Whether the game cuts a face away at `p` to show the leader behind it. `aperture` in fast.wgsl does the same,
    /// and does it for the level's own faces only.
    fn opened(&self, p: Pos, normal: Pos) -> bool {
        let hole = |focus: Pos, size: f32| {
            let (pos, focus) = (sub(p, self.eye), sub(focus, self.eye));
            let beyond = dot(sub(focus, pos), normal);
            // Only what stands across the line from the lens to him is in the way.
            if dot(pos, normal) * beyond <= 0. {
                return 0.;
            }
            let long = dot(focus, focus).sqrt();
            let at = dot(pos, focus) / (long * long);
            let aside = distance(pos, focus.map(|v| v * at.clamp(0., 1.)));
            let width = size * (0.35 + 0.65 * at).clamp(0.35, 1.);
            let edge = 1. - step(0.845, 0.995, aside / width);
            let above = step(-39., -21., pos[2] - focus[2]);
            let front = 1. - step(-29., -3., (at - 1.) * long);
            edge * front * above * step(0.5, 5.5, beyond.abs())
        };
        let throat = along(self.chest, [0., 0., 1.], 5.);
        hole(self.chest, 218.5).max(hole(throat, 110.)) > 0.5
    }
    /// The first face along a line from the lens, with the way it looks and what it is. Walls seen from behind are not
    /// drawn.
    pub fn meets(&self, plan: &Plan, dir: Pos, far: f32) -> Option<(Pos, Pos, Kind)> {
        let mut gone = 0.;
        for _ in 0..24 {
            let from = along(self.eye, dir, gone);
            let hit = plan.walls.hit(from, dir, far - gone)?;
            gone += hit.distance;
            let at = along(self.eye, dir, gone);
            if hit.front && !self.opened(at, hit.normal) {
                let piece = plan.behind[hit.triangle as usize] as usize;
                return Some((at, hit.normal, plan.pieces[piece].kind));
            }
            gone += 1.;
        }
        None
    }
}

pub(super) fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Whether somebody who stands at `who` hides a point from the eye.
pub(super) fn covers(who: Pos, eye: Pos, point: Pos) -> bool {
    let (d, w) = (sub(point, eye), sub(who, eye));
    let flat = (d[0] * d[0] + d[1] * d[1]).max(1.);
    let near = along(eye, d, ((w[0] * d[0] + w[1] * d[1]) / flat).clamp(0., 1.));
    (near[0] - who[0]).hypot(near[1] - who[1]) < 17. && (0. ..90.).contains(&(near[2] - who[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lens_looks_at_the_chest() {
        for heading in [0., 90., 215.] {
            let at = [100., -40., 12.];
            let lens = Lens::over(at, heading);
            let [x, y] = lens.place(lens.chest).unwrap();
            assert!(x.abs() < 1e-3 && y.abs() < 0.01, "{x} {y}");
            // What is ahead of the leader stands in the upper half of the picture.
            let (s, c) = f32::to_radians(heading).sin_cos();
            let ahead = lens.place(along(at, [-s, c, 0.], 200.)).unwrap();
            assert!(ahead[1] > 0.2 && ahead[0].abs() < 1e-3);
            let right = lens.place(along(at, [c, s, 0.], 200.)).unwrap();
            assert!(right[0] > 0.2);
            let ray = lens.ray(ahead);
            let to = sub(along(at, [-s, c, 0.], 200.), lens.eye);
            assert!((dot(ray, to) / dot(to, to).sqrt() - 1.).abs() < 1e-4);
        }
    }

    #[test]
    fn a_wall_before_the_leader_is_cut_away() {
        let lens = Lens::over([0.; 3], 0.);
        let to_lens = [0., -1., 0.];
        assert!(lens.opened([0., -100., 201.], to_lens));
        assert!(!lens.opened([200., -100., 201.], to_lens));
        // Not the wall he looks at, nor one beside him, nor the floor under him.
        assert!(!lens.opened([0., 60., 60.], to_lens));
        assert!(!lens.opened([-30., -100., 201.], [1., 0., 0.]));
        assert!(!lens.opened([0., 0., 0.], [0., 0., 1.]));
    }

    #[test]
    fn a_man_before_the_leader_hides_him() {
        let lens = Lens::over([0.; 3], 0.);
        let hidden = |who| {
            let body = lens.body();
            body.iter().filter(|p| covers(who, lens.eye, **p)).count()
        };
        assert!(hidden([0., -30., 0.]) > 5);
        assert_eq!(hidden([0., 45., 0.]), 0);
        assert_eq!(hidden([70., -20., 0.]), 0);
        assert_eq!(hidden([0., -200., 0.]), 0);
    }
}
