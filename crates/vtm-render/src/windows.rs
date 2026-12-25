//! The windows of a street as the light pass gets them: every pane with the room behind it, and
//! a grid through the level that tells which panes are near a point. How the rooms look is in
//! `windows.wgsl`.
use crate::style::{METRE, Windows};

/// What keeps the glass of a pane together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// Lead that the picture of the wall shows. It is darker than this, as stored.
    Lead(f32),
    /// Pale lines on dark glass. They are brighter than this.
    Pale(f32),
    /// This many panes across and up with bars between them, each half as wide as this in
    /// world units.
    Bars([u8; 2], f32),
    /// Round panes in lead, half as wide as this. A row is this many of them wide and begins
    /// and ends with half a one. Then how many rows there are.
    Rounds([u8; 2], f32),
    /// This many diamonds across and up in lead, half as wide as this.
    Diamonds([u8; 2], f32),
    /// Nothing, for there is no glass in it.
    Open,
}

/// The time and the city the rooms belong to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Age {
    #[default]
    Prague,
    Vienna,
    London,
    NewYork,
}

/// One window with the room behind it, in world units.
#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    /// The picture that shows it.
    pub name: String,
    /// The middle of the glass.
    pub at: [f32; 3],
    /// Along the wall to the right of whoever looks in from the street, of length 1.
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub half: [f32; 2],
    /// Height of its round top.
    pub arch: f32,
    /// The picture is glass all over, so the glass ends where the picture does.
    pub whole: bool,
    pub hold: Hold,
    /// Left and right wall, floor and ceiling of the room from the middle of the glass.
    pub room: [f32; 4],
    pub depth: f32,
    /// Between 0 and 1, from its place alone: everything about a room is the same on every visit.
    pub seed: f32,
    pub lit: bool,
    /// What lights it is a hearth in the old towns and a television in the new ones, no lamp.
    pub hearth: bool,
    /// Somebody stands behind the glass.
    pub figure: bool,
    /// How much of the colour of the picture stays in the glass.
    pub stain: f32,
    /// How high its middle is above the ground before it.
    pub above: f32,
}

impl Pane {
    /// The way it faces.
    pub fn out(&self) -> [f32; 3] {
        let ([a, b, c], [x, y, z]) = (self.right, self.up);
        [b * z - c * y, c * x - a * z, a * y - b * x]
    }

    fn row(&self) -> Row {
        let with = |v: [f32; 3], w| [v[0], v[1], v[2], w];
        let many = |panes: [u8; 2]| panes.map(f32::from);
        let [across, up, bar] = match self.hold {
            Hold::Lead(dark) => [0., 0., dark],
            Hold::Pale(bright) => [0., 1., bright],
            Hold::Bars(panes, half) => [many(panes)[0], many(panes)[1], half],
            Hold::Rounds(panes, half) => [many(panes)[0], -many(panes)[1], half],
            Hold::Diamonds(panes, half) => [-many(panes)[0], many(panes)[1], half],
            Hold::Open => [1., 1., -1.],
        };
        let yes = |b| f32::from(u8::from(b));
        [
            with(self.at, self.seed),
            with(self.right, self.half[0]),
            with(self.up, self.half[1]),
            self.room,
            [across, up, bar, if self.whole { -1. } else { self.arch }],
            [
                yes(self.lit) * (1. + yes(self.hearth)),
                self.stain,
                yes(self.figure),
                self.depth,
            ],
        ]
    }
}

/// All windows of a level.
#[derive(Clone, Debug, Default)]
pub struct Homes {
    pub age: Age,
    pub panes: Vec<Pane>,
}

/// One pane for the shader, see `GlassPane` there.
type Row = [[f32; 4]; 6];
/// `GlassPanes` without its list.
type Head = [[f32; 4]; 3];

/// A cell of the grid is at least this wide.
const CELL: f32 = 1.75 * METRE;
/// Most cells of the grid.
const CELLS: usize = 1 << 17;
/// How far around a pane the grid still knows it.
const NEAR: f32 = 4.;
/// Most panes that one cell lists.
const MOST: usize = 255;

/// The windows of a level as the graphics card reads them.
pub struct Table {
    head: Head,
    rows: Vec<Row>,
    /// For each cell where its list starts and, in the lowest eight bits, how long it is.
    /// Behind the cells follow the lists with the numbers of the panes.
    pub cells: Vec<u32>,
}

impl Table {
    pub fn new(homes: &Homes, look: Option<Windows>) -> Self {
        let panes = &homes.panes;
        let Some(look) = look.filter(|_| !panes.is_empty()) else {
            return Self {
                head: Head::default(),
                rows: vec![Row::default()],
                cells: vec![0],
            };
        };
        let spans: Vec<_> = panes.iter().map(span).collect();
        let edge = |k: usize, pick: fn(f32, f32) -> f32, side: usize| {
            spans.iter().map(|s| s[side][k]).reduce(pick).unwrap_or(0.)
        };
        let low = [0, 1, 2].map(|k| edge(k, f32::min, 0));
        let high = [0, 1, 2].map(|k| edge(k, f32::max, 1));
        let mut cell = CELL;
        let size = loop {
            let size = [0, 1, 2].map(|k| ((high[k] - low[k]) / cell) as usize + 1);
            if size.iter().product::<usize>() <= CELLS {
                break size;
            }
            cell *= 1.1;
        };
        let mut lists = vec![Vec::new(); size.iter().product()];
        for (number, [a, b]) in (0u32..).zip(&spans) {
            let along = |k: usize| {
                let cell = |at: f32| (((at - low[k]) / cell).max(0.) as usize).min(size[k] - 1);
                cell(a[k])..=cell(b[k])
            };
            for z in along(2) {
                for y in along(1) {
                    for x in along(0) {
                        let list: &mut Vec<u32> = &mut lists[(z * size[1] + y) * size[0] + x];
                        if list.len() < MOST {
                            list.push(number);
                        }
                    }
                }
            }
        }
        let mut cells = vec![0; lists.len()];
        for (cell, list) in lists.iter().enumerate() {
            if !list.is_empty() {
                cells[cell] = (cells.len() as u32) << 8 | list.len() as u32;
                cells.extend(list);
            }
        }
        let [r, g, b] = look.colour.map(|c| c * look.power);
        Self {
            head: [
                [low[0], low[1], low[2], 1. / cell],
                [
                    size[0] as f32,
                    size[1] as f32,
                    size[2] as f32,
                    homes.age as u8 as f32,
                ],
                [r, g, b, 0.],
            ],
            rows: panes.iter().map(Pane::row).collect(),
            cells,
        }
    }

    /// `glass_panes` in the shader.
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = bytemuck::cast_slice(&self.head).to_vec();
        bytes.extend_from_slice(bytemuck::cast_slice(self.rows.as_flattened()));
        bytes
    }
}

/// The part of the level a pane takes up.
fn span(pane: &Pane) -> [[f32; 3]; 2] {
    let reach = [0, 1, 2]
        .map(|k| (pane.right[k] * pane.half[0]).abs() + (pane.up[k] * pane.half[1]).abs() + NEAR);
    [
        [0, 1, 2].map(|k| pane.at[k] - reach[k]),
        [0, 1, 2].map(|k| pane.at[k] + reach[k]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(x: f32, y: f32, z: f32) -> Pane {
        Pane {
            name: "window".into(),
            at: [x, y, z],
            right: [1., 0., 0.],
            up: [0., 0., 1.],
            half: [40., 60.],
            arch: 0.,
            whole: false,
            hold: Hold::Bars([3, 4], 2.),
            room: [-60., 60., -110., 80.],
            depth: 150.,
            seed: 0.25,
            lit: true,
            hearth: false,
            figure: false,
            stain: 0.,
            above: 200.,
        }
    }
    const LOOK: Windows = Windows {
        share: 0.3,
        colour: [1., 0.5, 0.25],
        power: 2.,
    };

    /// The same steps as `glass_at` in the shader.
    fn listed(table: &Table, at: [f32; 3]) -> &[u32] {
        let [corner @ .., per_unit] = table.head[0];
        let [size @ .., _] = table.head[1];
        let cell = [0, 1, 2].map(|k| ((at[k] - corner[k]) * per_unit).floor());
        if (0..3).any(|k| cell[k] < 0. || cell[k] >= size[k]) {
            return &[];
        }
        let entry = table.cells[((cell[2] * size[1] + cell[1]) * size[0] + cell[0]) as usize];
        let first = (entry >> 8) as usize;
        &table.cells[first..first + (entry & 255) as usize]
    }

    #[test]
    fn a_pane_faces_whoever_looks_in() {
        // Who looks north into a house has east to his right, and the window faces south.
        assert_eq!(pane(0., 0., 0.).out(), [0., -1., 0.]);
    }

    #[test]
    fn every_point_of_a_pane_finds_it() {
        let mut homes = Homes::default();
        for k in 0..2000 {
            let k = k as f32;
            let at = pane(k * 97. % 15000., k * 211. % 17000., k * 53. % 9000.);
            homes.panes.push(at);
        }
        let table = Table::new(&homes, Some(LOOK));
        for (number, p) in (0u32..).zip(&homes.panes) {
            for step in -4..=4 {
                let step = step as f32 / 4.;
                let at = [
                    p.at[0] + step * p.half[0],
                    p.at[1],
                    p.at[2] - step * p.half[1],
                ];
                assert!(listed(&table, at).contains(&number));
            }
        }
        for outside in [[-500., 0., 0.], [0., 19000., 0.], [0., 0., 9500.]] {
            assert!(listed(&table, outside).is_empty());
        }
        // A tower full of windows must not make the search longer.
        let longest = table.cells[..table.head[1][..3].iter().product::<f32>() as usize]
            .iter()
            .map(|c| c & 255);
        assert!(longest.max() < Some(12));
    }

    #[test]
    fn a_street_without_windows_or_look_has_none() {
        let mut homes = Homes::default();
        for (homes, look) in [(homes.clone(), Some(LOOK)), {
            homes.panes.push(pane(0., 0., 0.));
            (homes, None)
        }] {
            let table = Table::new(&homes, look);
            assert_eq!(table.head[1], [0.; 4]);
            // The buffers are never empty.
            assert_eq!(table.bytes().len(), 9 * 16);
            assert_eq!(table.cells, [0]);
        }
    }

    #[test]
    fn the_signs_tell_what_holds_the_glass() {
        let held = |hold| {
            let [across, up, bar, _] = Pane {
                hold,
                ..pane(0., 0., 0.)
            }
            .row()[4];
            [across, up, bar]
        };
        assert_eq!(held(Hold::Bars([3, 4], 2.)), [3., 4., 2.]);
        assert_eq!(held(Hold::Rounds([5, 8], 1.)), [5., -8., 1.]);
        assert_eq!(held(Hold::Diamonds([4, 2], 1.)), [-4., 2., 1.]);
        assert_eq!(held(Hold::Lead(0.1)), [0., 0., 0.1]);
        assert_eq!(held(Hold::Pale(0.2)), [0., 1., 0.2]);
        assert!(held(Hold::Open)[2] < 0.);
        let life = |lit, hearth| {
            Pane {
                lit,
                hearth,
                ..pane(0., 0., 0.)
            }
            .row()[5][0]
        };
        assert_eq!(
            [life(false, true), life(true, false), life(true, true)],
            [0., 1., 2.]
        );
    }

    #[test]
    fn the_shader_gets_what_it_expects() {
        let homes = Homes {
            age: Age::London,
            panes: vec![pane(0., 0., 0.)],
        };
        let table = Table::new(&homes, Some(LOOK));
        assert_eq!(table.head[1][3], 2.);
        assert_eq!(table.head[2], [2., 1., 0.5, 0.]);
        assert_eq!(table.rows[0][4], [3., 4., 2., 0.]);
        assert_eq!(table.rows[0][5], [1., 0., 0., 150.]);
        let wgsl = include_str!("shaders/windows.wgsl");
        let rows = wgsl.split("@group").next().unwrap();
        assert_eq!(rows.matches(":vec4f,").count(), 9);
    }
}
