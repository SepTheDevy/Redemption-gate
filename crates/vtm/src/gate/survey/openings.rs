//! Windows, shop fronts and glowing panels: faces of one material beside each other, taken as one.
use super::plan::{Kind, Piece, along, cross, dot, sub};
use super::rooms::{CELL, Ground};
use super::{METRE, Pos};
use render::{atmosphere::Interior, cast::Walls};
use std::collections::HashSet;

/// Faces of one window are never further apart than its frame is wide.
const FRAME: f32 = 0.5 * METRE;
/// Panes narrower than this are the sides of a box around a window. Tubes of light are that thin.
const SLIM: f32 = 0.25 * METRE;
/// The party looks at an opening from no further away than this.
pub(super) const SIGHT: f32 = 15. * METRE;
/// Height of the eyes over the floor.
const EYES: f32 = 96.;

pub(super) struct Opening {
    pub kind: Kind,
    /// Place in the level's list of materials.
    pub material: usize,
    pub lo: Pos,
    pub hi: Pos,
    /// Middle of its faces.
    pub at: Pos,
    /// Points into the room.
    pub normal: Pos,
    /// Square metres of its faces.
    pub area: f32,
    /// The sun or the moon shines in here.
    pub sky: bool,
}

impl Opening {
    /// Its ends on the plan, left and right as the room sees them.
    pub fn ends(&self) -> [[f32; 2]; 2] {
        let [nx, ny, _] = self.normal;
        let long = nx.hypot(ny).max(1e-3);
        let along = [-ny / long, nx / long];
        let half = self.width() * 0.5;
        [-half, half].map(|d| [self.at[0] + along[0] * d, self.at[1] + along[1] * d])
    }
    pub fn flat(&self) -> bool {
        self.normal[2].abs() > 0.7
    }
    pub fn width(&self) -> f32 {
        let [x, y, _] = sub(self.hi, self.lo);
        if self.flat() {
            return x;
        }
        let [nx, ny, _] = self.normal;
        let long = nx.hypot(ny).max(1e-3);
        // The box of a slanting wall is as long as both of its sides together.
        ((x * ny.abs() + y * nx.abs()) / long).min(x.hypot(y))
    }
    pub fn height(&self) -> f32 {
        let [_, y, z] = sub(self.hi, self.lo);
        if self.flat() { y } else { z }
    }
    /// Whether somebody on the floor the party can reach sees its front.
    pub fn seen(&self, ground: &Ground, reached: &[bool], walls: &Walls) -> bool {
        let front = along(self.at, self.normal, 10.);
        let cell = [0, 1].map(|k| ((self.at[k] - ground.lo[k]) / CELL).floor() as i32);
        let around = || (-(SIGHT / CELL) as i32..=(SIGHT / CELL) as i32).step_by(2);
        around().any(|dy| {
            around().any(|dx| {
                let [x, y] = [cell[0] + dx, cell[1] + dy];
                let mut floors = ground.cell(x, y).iter();
                floors.any(|&(z, face)| {
                    let [x, y] = [x, y].map(|v| (v as f32 + 0.5) * CELL);
                    let eyes = [ground.lo[0] + x, ground.lo[1] + y, z + EYES];
                    let to = sub(eyes, front);
                    reached[face as usize]
                        && dot(to, to) < SIGHT * SIGHT
                        && dot(to, self.normal) > 0.
                        && walls.open(eyes, front)
                })
            })
        })
    }
}

/// Size of a face and its middle.
pub(super) fn size(corners: &[Pos]) -> (f32, Pos) {
    let (mut whole, mut middle) = (0., [0.; 3]);
    for w in corners.windows(2).skip(1) {
        let n = cross(sub(w[0], corners[0]), sub(w[1], corners[0]));
        let area = 0.5 * dot(n, n).sqrt();
        whole += area;
        for (k, m) in middle.iter_mut().enumerate() {
            *m += area * (corners[0][k] + w[0][k] + w[1][k]) / 3.;
        }
    }
    if whole > 0. {
        (whole, middle.map(|m| m / whole))
    } else {
        (0., corners[0])
    }
}

struct Part {
    piece: Piece,
    lo: Pos,
    hi: Pos,
    area: f32,
    middle: Pos,
    sky: bool,
}

/// `room` knows the panes that let daylight in. An opening nobody can look out of, sealed behind a wall, is left out.
pub(super) fn find(pieces: &[Piece], room: &Interior, walls: &Walls) -> Vec<Opening> {
    let whole = |p: Pos| p.map(|v| (v * 4.).round() as i32);
    let panes = &room.triangles[..room.aperture_vertices as usize];
    let panes = panes.iter().map(|p| whole(*p)).collect::<HashSet<_>>();
    let mut parts = Vec::new();
    for p in pieces {
        let sky = !panes.is_empty() && p.corners.iter().all(|c| panes.contains(&whole(*c)));
        let opening = matches!(p.kind, Kind::Glass | Kind::Front | Kind::Panel);
        if !opening && !(sky && p.kind == Kind::Void) {
            continue;
        }
        let edge = |pick: fn(f32, f32) -> f32| {
            std::array::from_fn(|k| p.corners.iter().map(|c| c[k]).reduce(pick).unwrap_or(0.))
        };
        let (area, middle) = size(&p.corners);
        parts.push(Part {
            piece: Piece {
                corners: Vec::new(),
                ..*p
            },
            lo: edge(f32::min),
            hi: edge(f32::max),
            area,
            middle,
            sky,
        });
    }
    parts.sort_by(|a, b| {
        (a.piece.material, a.sky)
            .cmp(&(b.piece.material, b.sky))
            .then(a.lo[0].total_cmp(&b.lo[0]))
    });
    let mut group = (0..parts.len()).collect::<Vec<_>>();
    fn first(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (a, b) = (&parts[i], &parts[j]);
            if (a.piece.material, a.sky) != (b.piece.material, b.sky) || b.lo[0] > a.hi[0] + FRAME {
                break;
            }
            let near = (0..3).all(|k| a.lo[k] <= b.hi[k] + FRAME && b.lo[k] <= a.hi[k] + FRAME);
            if near && dot(a.piece.normal, b.piece.normal) > 0.93 {
                let (a, b) = (first(&mut group, i), first(&mut group, j));
                group[a.max(b)] = a.min(b);
            }
        }
    }
    let mut out = Vec::<Opening>::new();
    let mut place = vec![None; parts.len()];
    for (i, part) in parts.iter().enumerate() {
        let g = first(&mut group, i);
        let slot = *place[g].get_or_insert_with(|| {
            out.push(Opening {
                kind: if part.piece.kind == Kind::Void {
                    Kind::Glass
                } else {
                    part.piece.kind
                },
                material: part.piece.material,
                lo: [f32::MAX; 3],
                hi: [f32::MIN; 3],
                at: [0.; 3],
                normal: [0.; 3],
                area: 0.,
                sky: part.sky,
            });
            out.len() - 1
        });
        let o = &mut out[slot];
        for k in 0..3 {
            o.lo[k] = o.lo[k].min(part.lo[k]);
            o.hi[k] = o.hi[k].max(part.hi[k]);
            o.at[k] += part.middle[k] * part.area;
            o.normal[k] += part.piece.normal[k] * part.area;
        }
        o.area += part.area;
    }
    for o in &mut out {
        o.at = o.at.map(|v| v / o.area.max(1e-3));
        let long = dot(o.normal, o.normal).sqrt().max(1e-3);
        o.normal = o.normal.map(|v| v / long);
        o.area /= METRE * METRE;
    }
    // A pane needs some room in front of it.
    out.retain(|o| {
        let slim = o.kind != Kind::Panel && o.width().min(o.height()) < SLIM;
        !slim && o.area > 0.12 && walls.open(along(o.at, o.normal, 2.), along(o.at, o.normal, 24.))
    });
    out.sort_by(|a, b| (b.sky, b.area).partial_cmp(&(a.sky, a.area)).unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::nav;

    fn pane(x: f32, y: f32, material: usize) -> Piece {
        Piece {
            corners: vec![
                [x, y, 50.],
                [x + 55., y, 50.],
                [x + 55., y, 160.],
                [x, y, 160.],
            ],
            normal: [0., -1., 0.],
            material,
            kind: Kind::Glass,
            floor: None,
            thin: false,
        }
    }

    #[test]
    fn panes_of_one_frame_are_one_window() {
        let pieces = [
            pane(0., 300., 1),
            pane(60., 300., 1),
            pane(400., 300., 1),
            pane(60., 300., 2),
        ];
        let room = Interior::default();
        let found = find(&pieces, &room, &Walls::default());
        assert_eq!(found.len(), 3);
        let big = &found[0];
        assert_eq!((big.width(), big.height()), (115., 110.));
        assert!((big.area - 4.).abs() < 0.01 && !big.sky);
        assert_eq!(big.at, [57.5, 300., 105.]);
        let [a, b] = big.ends();
        assert!(
            (a[0] - 0.).abs() < 0.1 && (b[0] - 115.).abs() < 0.1,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn sides_of_a_box_around_a_window_are_left_out() {
        let mut side = pane(0., 300., 1);
        for c in &mut side.corners {
            c[0] *= 0.1;
        }
        let found = |piece| find(&[piece], &Interior::default(), &Walls::default()).len();
        assert_eq!(found(pane(0., 300., 1)), 1);
        assert_eq!(found(Piece { ..side }), 0);
    }

    #[test]
    fn the_party_has_to_see_the_front_of_an_opening() {
        let mut face = nav::Face::default();
        face.corners = vec![
            [0., 0., 0.],
            [550., 0., 0.],
            [550., 250., 0.],
            [0., 250., 0.],
        ];
        face.centre = [275., 125., 0.];
        let ground = Ground::new(&[face]);
        let open = Walls::default();
        let at = |y| find(&[pane(200., y, 1)], &Interior::default(), &Walls::default()).remove(0);
        // Panes turn their front against the second axis.
        assert!(at(300.).seen(&ground, &[true], &open));
        assert!(!at(300.).seen(&ground, &[false], &open));
        assert!(!at(-50.).seen(&ground, &[true], &open));
        assert!(!at(250. + 2. * SIGHT).seen(&ground, &[true], &open));
        let (low, high) = ([-900., 270., -900.], [900., 270., 900.]);
        let corners = [
            low,
            [high[0], 270., low[2]],
            high,
            low,
            high,
            [low[0], 270., high[2]],
        ];
        assert!(!at(300.).seen(&ground, &[true], &Walls::new(&corners)));
    }

    #[test]
    fn panes_the_sun_shines_through_are_marked() {
        let pieces = [pane(0., 300., 1), pane(400., 300., 1)];
        let c = &pieces[1].corners;
        let room = Interior {
            triangles: vec![c[0], c[1], c[2], c[0], c[2], c[3]],
            aperture_vertices: 6,
            ..Interior::default()
        };
        let found = find(&pieces, &room, &Walls::default());
        assert_eq!(
            found.iter().map(|o| (o.at[0], o.sky)).collect::<Vec<_>>(),
            [(427.5, true), (27.5, false)]
        );
    }
}
