//! Where rain, snow and ash may fall. The walls of a level are asked once, beside the running
//! game, how far down the sky is open at every spot, so that whatever falls ends on a roof or a
//! street and never in a room. They also tell from which edges and ceilings water drips.
use crate::bounce::spread;
use crate::cast::Walls;
use crate::style::{METRE, Sky, Style};

/// Cells along the longer side of a large level, and the smallest side of a cell.
const CELLS: f32 = 512.;
const CELL: f32 = 0.3 * METRE;
/// The height of a cell with nothing in it.
pub const NOTHING: i16 = i16::MIN;

/// Water drips from an edge that stands this far above what lies below it.
const EAVE: f32 = 2.2 * METRE;
/// Steps between the drops that hang from a ceiling, and the heights a room may have.
const APART: f32 = 1.3 * METRE;
const ROOM: [f32; 2] = [1.5 * METRE, 14. * METRE];
/// Height of a ceiling the level leaves out, because the view goes in from above.
const CEILING: f32 = 3.6 * METRE;
/// No place has more dripping spots than this.
pub const DRIPS: usize = 6000;

type Vec3 = [f32; 3];

/// The first surface below the sky at every spot of a level.
#[derive(Clone, Debug, Default)]
pub struct Roofs {
    pub low: [f32; 2],
    /// Side of a cell in world units.
    pub cell: f32,
    pub across: usize,
    /// Row by row, `NOTHING` where no surface lies below the sky.
    pub heights: Vec<i16>,
    /// Whether the place lies outdoors. Under a roof only rain and snow care for it: they come
    /// through its holes.
    pub open: bool,
    /// Where water drips: the spot, the height it falls from and the floor it falls on.
    pub drips: Vec<[f32; 4]>,
}

impl Roofs {
    /// None for a look without any weather.
    pub fn new(style: &Style, walls: &Walls, bounds: [Vec3; 2], open: bool) -> Self {
        let has = |kind| style.weather.iter().any(|w| w.kind == kind);
        if style.weather.is_empty() {
            return Self::default();
        }
        let size = [0, 1].map(|k| (bounds[1][k] - bounds[0][k]).max(1.));
        let cell = (size[0].max(size[1]) / CELLS).max(CELL);
        let [across, down] = size.map(|s| (s / cell).ceil() as usize);
        let low = [bounds[0][0], bounds[0][1]];
        let [bottom, top] = [bounds[0][2] - 8., bounds[1][2] + 8.];
        let mut rows: Vec<_> = (0..down).map(|y| (y, Vec::new())).collect();
        spread(&mut rows, |(y, row)| {
            let y = low[1] + (*y as f32 + 0.5) * cell;
            *row = (0..across)
                .map(|x| {
                    let from = [low[0] + (x as f32 + 0.5) * cell, y, top];
                    walls
                        .hit(from, [0., 0., -1.], top - bottom)
                        .map_or(NOTHING, |hit| (top - hit.distance) as i16)
                })
                .collect();
        });
        let mut roofs = Self {
            low,
            cell,
            across,
            heights: rows.into_iter().flat_map(|(_, row)| row).collect(),
            open,
            drips: Vec::new(),
        };
        if has(Sky::Drops) {
            roofs.drips = ceilings(walls, bounds, open);
        } else if has(Sky::Rain) && open {
            roofs.drips = roofs.eaves();
        }
        thin(&mut roofs.drips);
        roofs
    }

    /// Height of the first surface below the sky.
    pub fn at(&self, [x, y]: [f32; 2]) -> Option<f32> {
        let [x, y] = [(x - self.low[0]) / self.cell, (y - self.low[1]) / self.cell];
        if x < 0. || y < 0. || x as usize >= self.across {
            return None;
        }
        let height = *self.heights.get(y as usize * self.across + x as usize)?;
        (height != NOTHING).then_some(f32::from(height))
    }

    /// Every edge of a roof that rain runs down from, one spot for each metre or so.
    fn eaves(&self) -> Vec<[f32; 4]> {
        let mut all = Vec::new();
        for (i, &floor) in self.heights.iter().enumerate() {
            let (x, y) = (i % self.across, i / self.across);
            let picked = lot([x as i32, y as i32], 0) * METRE < self.cell;
            if floor == NOTHING || !picked {
                continue;
            }
            for [dx, dy] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                else {
                    continue;
                };
                let Some(&edge) = self.heights.get(ny * self.across + nx) else {
                    continue;
                };
                if nx >= self.across || f32::from(edge) - f32::from(floor) < EAVE {
                    continue;
                }
                // Close to the wall, but in front of it.
                let spot = [[x, 0], [y, 1]].map(|[c, k]| {
                    let toward = [dx, dy][k] as f32 * 0.3;
                    self.low[k] + (c as f32 + 0.5 + toward) * self.cell
                });
                all.push([spot[0], spot[1], f32::from(edge) - 2., f32::from(floor)]);
                break;
            }
        }
        all
    }
}

/// Spots below the ceilings of all storeys. The sky is no ceiling.
fn ceilings(walls: &Walls, [low, high]: [Vec3; 2], open: bool) -> Vec<[f32; 4]> {
    let [across, down] = [0, 1].map(|k| ((high[k] - low[k]) / APART).ceil() as i32);
    let mut rows: Vec<_> = (0..down.max(0)).map(|y| (y, Vec::new())).collect();
    spread(&mut rows, |(y, found)| {
        for x in 0..across {
            let cell = [x, *y];
            let spot = [0, 1].map(|k| low[k] + (cell[k] as f32 + lot(cell, k as u32 + 1)) * APART);
            let mut from = high[2] + 8.;
            let mut ceiling = None;
            // No level has more surfaces than this above each other.
            for _ in 0..24 {
                let start = [spot[0], spot[1], from];
                let Some(hit) = walls.hit(start, [0., 0., -1.], from - low[2] + 8.) else {
                    break;
                };
                let z = from - hit.distance;
                if hit.front {
                    let missing = (!open).then_some(z + CEILING);
                    if let Some(top) = ceiling.take().or(missing)
                        && (ROOM[0]..ROOM[1]).contains(&(top - z))
                        && hit.normal[2] > 0.7
                    {
                        found.push([spot[0], spot[1], top - 1., z]);
                    }
                } else {
                    ceiling = Some(z);
                }
                from = z - 1.;
            }
        }
    });
    rows.into_iter().flat_map(|(_, row)| row).collect()
}

/// Leaves out as many as the shader cannot hold, evenly over the whole level.
fn thin(all: &mut Vec<[f32; 4]>) {
    let count = all.len();
    if count > DRIPS {
        *all = (0..DRIPS).map(|i| all[i * count / DRIPS]).collect();
    }
}

/// A number between zero and one that belongs to a cell.
fn lot([x, y]: [i32; 2], turn: u32) -> f32 {
    let mut a = (x as u32).wrapping_mul(73_856_093)
        ^ (y as u32).wrapping_mul(19_349_663)
        ^ turn.wrapping_mul(83_492_791);
    a = (a ^ (a >> 15)).wrapping_mul(0x2c1b_3c6d);
    a = (a ^ (a >> 12)).wrapping_mul(0x297a_2d39);
    ((a ^ (a >> 15)) >> 8) as f32 / 16_777_216.
}

/// What the scene of a frame asks of the weather.
#[derive(Clone, Debug)]
pub struct Moment {
    /// Share of the drops and flakes that fall. A fight needs a clear view.
    pub share: f32,
    /// Nothing falls nearer to the eye than this, so that a face stays free.
    pub clear: f32,
    pub breaths: Vec<Breath>,
}

impl Default for Moment {
    fn default() -> Self {
        Self {
            share: 1.,
            clear: 0.,
            breaths: Vec::new(),
        }
    }
}

/// A mouth in the cold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub at: Vec3,
    /// Direction of the face over the ground, a unit vector.
    pub way: [f32; 2],
    /// Differs between two who stand together, so that they breathe in turn.
    pub turn: f32,
    /// One for a grown person.
    pub size: f32,
    /// Fades in when somebody comes to rest.
    pub share: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Weather;

    fn quad(z: f32, [x0, y0, x1, y1]: [f32; 4], up: bool) -> Vec<Vec3> {
        let mut c = vec![
            [x0, y0, z],
            [x1, y0, z],
            [x1, y1, z],
            [x0, y0, z],
            [x1, y1, z],
            [x0, y1, z],
        ];
        if !up {
            c.reverse();
        }
        c
    }

    fn under(kind: Sky) -> Style {
        Style {
            weather: vec![Weather {
                kind,
                amount: 0.5,
                wind: [0.; 2],
                colour: None,
            }],
            ..Style::default()
        }
    }

    /// A street with a bridge across it.
    fn street(kind: Sky) -> Roofs {
        let mut corners = quad(0., [0., 0., 1000., 1000.], true);
        corners.extend(quad(300., [400., 0., 600., 1000.], true));
        corners.extend(quad(290., [400., 0., 600., 1000.], false));
        let bounds = [[0., 0., -10.], [1000., 1000., 400.]];
        Roofs::new(&under(kind), &Walls::new(&corners), bounds, true)
    }

    #[test]
    fn rain_ends_on_the_bridge_and_not_below_it() {
        let roofs = street(Sky::Rain);
        assert_eq!(roofs.at([100., 500.]), Some(0.));
        assert_eq!(roofs.at([500., 500.]), Some(300.));
        assert_eq!(roofs.at([-5., 500.]), None);
        assert!(!roofs.drips.is_empty());
        for [x, _, from, floor] in &roofs.drips {
            // The map is a little coarser than the edge.
            let away = (400. - x).max(x - 600.);
            assert!((-6. ..12.).contains(&away), "{x}");
            assert!((*from - 298.).abs() < 1. && *floor == 0.);
        }
    }

    #[test]
    fn ceilings_drip_but_the_sky_does_not() {
        let roofs = street(Sky::Drops);
        assert!(!roofs.drips.is_empty());
        for [x, _, from, floor] in &roofs.drips {
            assert!((400. ..=600.).contains(x), "{x}");
            assert!((*from - 289.).abs() < 1. && floor.abs() < 0.1);
        }
    }

    #[test]
    fn a_look_without_weather_asks_nothing() {
        let walls = Walls::new(&quad(0., [0., 0., 10., 10.], true));
        let roofs = Roofs::new(&Style::default(), &walls, [[0.; 3], [10.; 3]], true);
        assert!(roofs.heights.is_empty() && roofs.at([5., 5.]).is_none());
    }

    #[test]
    fn a_crowded_level_keeps_drips_everywhere() {
        let mut all: Vec<_> = (0..3 * DRIPS).map(|i| [i as f32, 0., 1., 0.]).collect();
        thin(&mut all);
        assert_eq!(all.len(), DRIPS);
        assert!(all[DRIPS - 1][0] > 2.9 * DRIPS as f32);
    }
}
