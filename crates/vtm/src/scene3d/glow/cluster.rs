//! Which glowing faces make up one light. Every face is taken apart into small pieces that know how brightly their
//! bit of the picture shines. The pieces of one material are gathered in the cells of a coarse grid, the cells are
//! cut apart at every gap and wherever a light would become too long, and the place, the size and the direction of a
//! light follow from the moments of its cells.

use std::collections::BTreeMap;
use std::rc::Rc;

use vtm_game::anim::pose::Affine;

use super::super::{dot, len, sub};
use super::{Light, METRE, Panel, PanelKind, Source, brightest};

pub(super) type Point = [f64; 3];

/// The longest edge of a piece and the side of a cell, in game units.
const PIECE: f64 = 16.0;

/// The most pieces along the edge of one face.
const PIECES: f64 = 64.0;

/// A light longer than this is cut into equal parts: six metres.
const LONGEST: f64 = 6.0 * METRE;

/// How far apart two layers of the same picture may lie behind each other and still count as one light.
const DEPTH: f64 = 0.5 * METRE;

/// Up to this distance from the nearest floor a light is as fine as these lengths say. Twice as far away they are
/// twice as long: nobody can tell the windows at the top of a tower apart by the light they give.
const CLOSE: f64 = 12.0 * METRE;

/// Below this share of light that leaves in one common direction a light shines to all sides.
const ONE_WAY: f64 = 0.35;

/// A light has a clear long side if its spread along it is this share above the mean of both directions. That makes it
/// half again as long as it is wide.
const SQUARE: f64 = 0.4;

/// Light too weak to matter: area in square metres times brightness.
const LEAST: f64 = 0.004;

impl PanelKind {
    /// Painted flat on a surface, so that each side of a wall or a corner has lights of its own. The others are
    /// gathered in space: four sides of a tube are one light.
    pub(super) fn flat(self) -> bool {
        use PanelKind::*;
        matches!(
            self,
            Screen | Window | StainedGlass | Lava | Blood | Alchemy | Sigil
        )
    }

    /// Built into a wall with level and upright edges.
    fn upright(self) -> bool {
        use PanelKind::*;
        matches!(self, Screen | Window | StainedGlass)
    }

    /// The widest dark gap inside one light, in game units. The panes of a row of windows count as one.
    fn gap(self) -> f64 {
        match self {
            PanelKind::Window | PanelKind::StainedGlass => 3.0 * METRE,
            _ => 1.2 * METRE,
        }
    }
}

/// One polygon of a level or a model with the picture on it.
pub(super) struct Face<'a> {
    pub points: &'a [Point],
    pub uv: &'a [[f64; 2]],
    pub normal: Point,
    /// How much of the red, green and blue light of its picture the game shows, 0 to 1.
    pub drawn: [f64; 3],
    /// It is seen from behind as well.
    pub open: bool,
    pub sector: usize,
}

/// The box around a piece of floor that people walk on.
pub(super) struct Floor {
    low: Point,
    high: Point,
}

impl Floor {
    pub(super) fn new(corners: impl Iterator<Item = Point>) -> Self {
        let none = Self {
            low: [f64::INFINITY; 3],
            high: [f64::NEG_INFINITY; 3],
        };
        corners.fold(none, |floor, at| Self {
            low: std::array::from_fn(|i| floor.low[i].min(at[i])),
            high: std::array::from_fn(|i| floor.high[i].max(at[i])),
        })
    }

    fn distance(&self, at: Point) -> f64 {
        len(std::array::from_fn(|i| {
            (self.low[i] - at[i]).max(at[i] - self.high[i]).max(0.0)
        }))
    }
}

/// How far a place is from the nearest floor; 0 if there is none.
pub(super) fn nearest(floors: &[Floor], at: Point) -> f64 {
    let all = floors.iter().map(|f| f.distance(at));
    all.min_by(f64::total_cmp).unwrap_or(0.0)
}

/// Gathered light: its amount and its moments, which add up.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Blob {
    /// Area in square game units times brightness, and times brightness squared.
    pub flow: f64,
    pub square: f64,
    /// The same for the three colours, as the picture has them and as the game shows them.
    pub rgb: [f64; 3],
    pub shown: [f64; 3],
    /// The way its faces look, and the part of the light on faces that are open at the back.
    pub facing: Point,
    pub open: f64,
    /// The place, and the products of its coordinates.
    pub first: Point,
    pub second: [Point; 3],
    /// The strongest piece and its sector.
    pub sector: (f64, usize),
}

impl Blob {
    pub(super) fn add(&mut self, o: &Self) {
        self.flow += o.flow;
        self.square += o.square;
        self.open += o.open;
        for i in 0..3 {
            self.rgb[i] += o.rgb[i];
            self.shown[i] += o.shown[i];
            self.facing[i] += o.facing[i];
            self.first[i] += o.first[i];
            for k in 0..3 {
                self.second[i][k] += o.second[i][k];
            }
        }
        if o.sector.0 > self.sector.0 {
            self.sector = o.sector;
        }
    }

    /// Sets the moments of light around `at` that is spread by `own` about its middle.
    pub(super) fn placed(mut self, at: Point, own: [Point; 3]) -> Self {
        self.first = at.map(|c| c * self.flow);
        self.second = std::array::from_fn(|i| {
            std::array::from_fn(|k| self.flow * (at[i] * at[k] + own[i][k]))
        });
        self
    }

    pub(super) fn middle(&self) -> Point {
        self.first.map(|c| c / self.flow)
    }

    /// The same light turned and carried to another place.
    pub(super) fn moved(self, by: &Affine) -> Self {
        let m = self.middle();
        let own: [Point; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|k| self.second[i][k] / self.flow - m[i] * m[k])
        });
        // The spread turns with its rows and its columns.
        let half: [Point; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|k| (0..3).map(|j| by.r[i][j] * own[j][k]).sum())
        });
        let own = std::array::from_fn(|i| std::array::from_fn(|k| dot(half[i], by.r[k])));
        Self {
            facing: by.r.map(|row| dot(row, self.facing)),
            ..self
        }
        .placed(by.apply(m), own)
    }

    /// The colour that the game shows, or that of the picture if only the room lights it, with its brightest channel
    /// at 1.
    pub(super) fn colour(&self) -> [f64; 3] {
        let shines = brightest(self.shown) > 0.0;
        let colour = if shines { self.shown } else { self.rgb };
        let high = brightest(colour).max(f64::MIN_POSITIVE);
        colour.map(|c| c / high)
    }

    /// Area in square metres times brightness.
    pub(super) fn strength(&self) -> f64 {
        self.flow / (METRE * METRE)
    }

    /// The covariance of the light along two directions.
    fn spread(&self, a: Point, b: Point) -> f64 {
        let m = self.middle();
        let mut sum = 0.0;
        for i in 0..3 {
            for k in 0..3 {
                sum += a[i] * b[k] * (self.second[i][k] / self.flow - m[i] * m[k]);
            }
        }
        sum
    }

    /// The light as the renderer wants it; `None` if it is too weak to matter.
    pub(super) fn panel(&self, light: &Light) -> Option<Panel> {
        if self.square <= 0.0 || self.strength() < LEAST {
            return None;
        }
        let facing = len(self.facing);
        let one_way = facing >= ONE_WAY * self.flow;
        let normal = if one_way {
            self.facing.map(|c| c / facing)
        } else {
            self.thinnest()
        };
        let (a, b) = in_plane(normal);
        let (wide, high) = (self.spread(a, a), self.spread(b, b));
        let (mean, apart) = (0.5 * (wide + high), 0.5 * (wide - high));
        let slant = self.spread(a, b);
        // The edges stay level and upright if the slant is small or the light has no clear long side, because then the
        // slant comes from the picture and not from the shape. The windows of a house are upright in any case, also
        // when one light stands for two that lie one above and beside the other.
        let level = slant.abs() < 0.1 * wide.max(high)
            || apart.hypot(slant) < SQUARE * mean
            || light.kind.upright() && normal[2].abs() < 0.7;
        let slant = if level { 0.0 } else { slant };
        let (sin, cos) = (0.5 * slant.atan2(apart)).sin_cos();
        let reach = apart.hypot(slant);
        // Light spread evenly over a length has a third of the squared half length as its variance.
        let half = [mean + reach, mean - reach].map(|v| (3.0 * v.max(0.0)).sqrt());
        Some(Panel {
            centre: self.middle(),
            normal,
            round: !one_way || self.open > 0.5 * self.flow,
            axis: std::array::from_fn(|i| a[i] * cos + b[i] * sin),
            half,
            area: self.flow * self.flow / self.square / (METRE * METRE),
            colour: self.colour().map(|c| c as f32),
            power: (self.square / self.flow) as f32,
            drawn: (brightest(self.shown) / brightest(self.rgb)) as f32,
            reach: 0.0,
            floor: 0.0,
            style: light.style,
            kind: light.kind,
            material: light.material.clone(),
            sector: self.sector.1,
        })
    }

    /// The axis of the world along which the light is thinnest.
    fn thinnest(&self) -> Point {
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        axes.into_iter()
            .min_by(|&a, &b| self.spread(a, a).total_cmp(&self.spread(b, b)))
            .unwrap_or([0.0, 0.0, 1.0])
    }
}

/// The glowing faces of a level or a model, gathered by material, side and place.
#[derive(Default)]
pub(super) struct Cells {
    found: BTreeMap<(usize, [i8; 3], [i32; 3]), Blob>,
}

impl Cells {
    /// Adds a face of the material `index`, which gives off light as `source` says.
    pub(super) fn add(&mut self, index: usize, source: &Source, face: &Face) {
        let side = if source.light.kind.flat() {
            face.normal.map(|c| (c * 1.2).round() as i8)
        } else {
            [0; 3]
        };
        for k in 2..face.points.len().min(face.uv.len()) {
            let corners = [face.points[0], face.points[k - 1], face.points[k]];
            let uv = [face.uv[0], face.uv[k - 1], face.uv[k]];
            let (u, v) = (sub(corners[1], corners[0]), sub(corners[2], corners[0]));
            let area = 0.5 * len(cross(u, v));
            if area <= 0.0 || !area.is_finite() {
                continue;
            }
            let edge = len(u).max(len(v)).max(len(sub(v, u)));
            let n = (edge / PIECE).ceil().clamp(1.0, PIECES);
            let (du, dv): ([f64; 2], [f64; 2]) = (
                std::array::from_fn(|i| uv[1][i] - uv[0][i]),
                std::array::from_fn(|i| uv[2][i] - uv[0][i]),
            );
            let span = std::array::from_fn(|i| {
                du[i].abs().max(dv[i].abs()).max((dv[i] - du[i]).abs()) / n
            });
            // All pieces of a triangle are equal, half of them upside down, with the same spread about their middle.
            let middle: Point =
                std::array::from_fn(|i| (corners[0][i] + corners[1][i] + corners[2][i]) / 3.0);
            let own: [Point; 3] = std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    corners
                        .iter()
                        .map(|c| (c[i] - middle[i]) * (c[j] - middle[j]))
                        .sum::<f64>()
                        / (12.0 * n * n)
                })
            });
            let piece = area / (n * n);
            let mut take = |s: f64, t: f64| {
                let light = source.picture.at(
                    std::array::from_fn(|i| uv[0][i] + s * du[i] + t * dv[i]),
                    span,
                );
                if light.flow <= 0.0 {
                    return;
                }
                let flow = piece * f64::from(light.flow);
                let rgb = light.rgb.map(|c| piece * f64::from(c));
                let at: Point = std::array::from_fn(|i| corners[0][i] + s * u[i] + t * v[i]);
                let blob = Blob {
                    flow,
                    square: piece * f64::from(light.square),
                    rgb,
                    shown: std::array::from_fn(|i| rgb[i] * face.drawn[i]),
                    facing: face.normal.map(|c| c * flow),
                    open: if face.open { flow } else { 0.0 },
                    sector: (flow, face.sector),
                    ..Blob::default()
                }
                .placed(at, own);
                let cell = at.map(|c| (c / PIECE).floor() as i32);
                self.found
                    .entry((index, side, cell))
                    .or_default()
                    .add(&blob);
            };
            let n = n as usize;
            for i in 0..n {
                for j in 0..n - i {
                    let (s, t) = (i as f64, j as f64);
                    let step = 1.0 / n as f64;
                    take((s + 1.0 / 3.0) * step, (t + 1.0 / 3.0) * step);
                    if i + j + 1 < n {
                        take((s + 2.0 / 3.0) * step, (t + 2.0 / 3.0) * step);
                    }
                }
            }
        }
    }

    /// The separate lights, each with what its material gives to it. Without `floors` all of them are near.
    pub(super) fn lights(
        self,
        sources: &[Option<Rc<Source>>],
        floors: &[Floor],
    ) -> Vec<(Rc<Light>, Blob)> {
        let mut out = Vec::new();
        let mut rest = self.found.into_iter().peekable();
        while let Some(((index, side, _), first)) = rest.next() {
            let mut cells = vec![first];
            while let Some((_, next)) = rest.next_if(|((i, s, _), _)| (*i, *s) == (index, side)) {
                cells.push(next);
            }
            let Some(source) = sources.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let mut blobs = Vec::new();
            split(cells, source.light.kind, floors, &mut blobs);
            out.extend(blobs.into_iter().map(|b| (Rc::clone(&source.light), b)));
        }
        out
    }
}

/// Cuts cells into separate lights: across every gap that is too wide for one light, and into parts that are not too
/// long.
fn split(mut cells: Vec<Blob>, kind: PanelKind, floors: &[Floor], out: &mut Vec<Blob>) {
    let mut sum = Blob::default();
    for c in &cells {
        sum.add(c);
    }
    let far = (nearest(floors, sum.middle()) / CLOSE).max(1.0);
    let gap = kind.gap();
    let axes = if kind.flat() {
        let l = len(sum.facing).max(f64::MIN_POSITIVE);
        let normal = sum.facing.map(|c| c / l);
        let (a, b) = in_plane(normal);
        [(normal, DEPTH), (a, gap), (b, gap)]
    } else {
        [
            ([1.0, 0.0, 0.0], gap),
            ([0.0, 1.0, 0.0], gap),
            ([0.0, 0.0, 1.0], gap),
        ]
    };
    for (axis, gap) in axes {
        let place = |c: &Blob| dot(c.middle(), axis);
        cells.sort_by(|a, b| place(a).total_cmp(&place(b)));
        let row: Vec<f64> = cells.iter().map(place).collect();
        if let Some(at) = cut(&row, gap * far, LONGEST * far) {
            let rest = cells.split_off(at);
            split(cells, kind, floors, out);
            split(rest, kind, floors, out);
            return;
        }
    }
    out.push(sum);
}

/// Where to cut a sorted row of places in two: at its widest gap if that is wider than `gap`. A row longer than
/// `longest` is cut into equal parts, the middle cut first, and a cut moves to a wide gap nearby.
fn cut(row: &[f64], gap: f64, longest: f64) -> Option<usize> {
    let best = |score: &dyn Fn(f64, f64) -> f64| {
        (1..row.len())
            .min_by(|&i, &k| score(row[k - 1], row[k]).total_cmp(&score(row[i - 1], row[i])))
    };
    let widest = best(&|a, b| b - a)?;
    if row[widest] - row[widest - 1] > gap {
        return Some(widest);
    }
    let (first, last) = (row[0], row[row.len() - 1]);
    let parts = ((last - first) / longest).ceil();
    if parts < 2.0 {
        return None;
    }
    let at = first + (last - first) * (parts / 2.0).floor() / parts;
    best(&|a, b| b - a - (0.5 * (a + b) - at).abs())
}

/// Two directions across `normal`: the first level, the second upright on a wall.
pub(super) fn in_plane(normal: Point) -> (Point, Point) {
    let level = [-normal[1], normal[0], 0.0];
    let l = len(level);
    let a = if l > 0.05 {
        level.map(|c| c / l)
    } else {
        [1.0, 0.0, 0.0]
    };
    let b = cross(normal, a);
    let l = len(b).max(f64::MIN_POSITIVE);
    (a, b.map(|c| c / l))
}

pub(super) fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
