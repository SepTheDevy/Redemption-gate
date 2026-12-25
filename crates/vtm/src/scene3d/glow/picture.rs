//! How much light a picture gives off, where on it, and in which colour.

use super::table::Part;

/// The side of the finest grid a picture is measured on: enough to keep the tubes of a sign and the panes of a window
/// apart.
const GRID: usize = 64;

/// How strongly coloured a texel must be to count as a lit pane: the share its weakest channel falls short by.
const PANE_COLOUR: f32 = 0.75;

/// The light of a stretch of the picture, averaged over it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Cell {
    /// Brightness of the strongest channel, linear.
    pub flow: f32,
    /// The same squared. Together they tell a small bright spot from a wide dim one.
    pub square: f32,
    /// The colour weighted by brightness.
    pub rgb: [f32; 3],
}

/// The mean colour of a picture as linear light. Every seventh texel tells enough, in every column of the picture.
/// `cut_out` leaves clear texels out.
pub(super) fn mean(rgba: &[u8], cut_out: bool) -> Option<[f32; 3]> {
    let (mut sum, mut weight) = ([0.; 3], 0.);
    for texel in rgba.chunks_exact(4).step_by(7) {
        let share = if cut_out { f32::from(texel[3]) } else { 255. };
        for (s, c) in sum.iter_mut().zip(texel) {
            *s += share * (f32::from(*c) / 255.).powi(2);
        }
        weight += share;
    }
    (weight > 0.).then(|| sum.map(|s| s / weight))
}

struct Level {
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

/// A measured picture: grids of cells, each half as fine as the one before, down to a single cell.
pub(super) struct Picture {
    levels: Vec<Level>,
}

impl Picture {
    /// Measures a picture given as red, green, blue and alpha with the top row first. `cut_out` says that the game
    /// draws it with its alpha, so that clear texels give no light.
    pub(super) fn new(
        width: usize,
        height: usize,
        rgba: &[u8],
        part: Part,
        cut_out: bool,
    ) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return None;
        }
        let side = |n: usize| 1 << n.min(GRID).ilog2();
        let (w, h) = (side(width), side(height));
        let mut sums = vec![(Cell::default(), 0u32); w * h];
        for (i, texel) in rgba.chunks_exact(4).take(width * height).enumerate() {
            let (x, y) = (i % width, i / width);
            let (sum, count) = &mut sums[y * h / height * w + x * w / width];
            *count += 1;
            let place = [
                (x as f32 + 0.5) / width as f32,
                (y as f32 + 0.5) / height as f32,
            ];
            let light = shine([texel[0], texel[1], texel[2]], place, part);
            let alpha = if cut_out {
                f32::from(texel[3]) / 255.0
            } else {
                1.0
            };
            let colour = light.map(|c| c * alpha);
            let bright = brightest(colour);
            sum.flow += bright;
            sum.square += bright * bright;
            for (s, c) in sum.rgb.iter_mut().zip(colour) {
                *s += bright * c;
            }
        }
        let cells = sums
            .into_iter()
            .map(|(sum, count)| sum.scaled(1.0 / count.max(1) as f32))
            .collect();
        let mut levels = vec![Level {
            width: w,
            height: h,
            cells,
        }];
        while let Some(next) = levels.last().and_then(Level::halved) {
            levels.push(next);
        }
        let all = levels[levels.len() - 1].cells[0];
        (all.flow > 0.0).then_some(Self { levels })
    }

    /// The light around the texture coordinate `uv`, averaged over a stretch of `span` in both directions.
    pub(super) fn at(&self, uv: [f64; 2], span: [f64; 2]) -> Cell {
        let fine = &self.levels[0];
        let across = (span[0] * fine.width as f64).max(span[1] * fine.height as f64);
        let step = across.max(1.0).log2().round() as usize;
        let l = &self.levels[step.min(self.levels.len() - 1)];
        // The game loads the lowest row first, so the second coordinate runs from the bottom of the picture up.
        let [right, up] = uv.map(|c| c - c.floor());
        let x = (right * l.width as f64) as usize;
        let y = ((1.0 - up) * l.height as f64) as usize;
        l.cells[y.min(l.height - 1) * l.width + x.min(l.width - 1)]
    }

    /// The light of the whole picture.
    pub(super) fn all(&self) -> Cell {
        self.levels[self.levels.len() - 1].cells[0]
    }

    /// How bright its shining part is, linear.
    pub(super) fn power(&self) -> f32 {
        let all = self.all();
        all.square / all.flow
    }

    /// Whether an unlisted picture looks like a light: bright somewhere, and there either much brighter than the rest
    /// of it or strongly coloured. An evenly bright wall is neither.
    pub(super) fn looks_lit(&self) -> bool {
        let mut flow: Vec<f32> = self.levels[0].cells.iter().map(|c| c.flow).collect();
        flow.sort_by(f32::total_cmp);
        let middle = flow[flow.len() / 2];
        let peak = flow[(flow.len() * 95 / 100).min(flow.len() - 1)];
        let rgb = self.all().rgb;
        let weakest = rgb.iter().copied().fold(f32::MAX, f32::min);
        let coloured = weakest <= 0.5 * brightest(rgb);
        peak >= 0.5 && (coloured || peak >= 2.0 * middle)
    }
}

impl Cell {
    fn scaled(self, by: f32) -> Self {
        Self {
            flow: self.flow * by,
            square: self.square * by,
            rgb: self.rgb.map(|c| c * by),
        }
    }
}

impl Level {
    /// The same light on half the cells in each direction; `None` for a single cell.
    fn halved(&self) -> Option<Self> {
        if self.cells.len() < 2 {
            return None;
        }
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let (across, down) = (self.width / width, self.height / height);
        let mut cells = vec![Cell::default(); width * height];
        for (i, c) in self.cells.iter().enumerate() {
            let (x, y) = (i % self.width, i / self.width);
            let to = &mut cells[y / down * width + x / across];
            to.flow += c.flow;
            to.square += c.square;
            for (a, b) in to.rgb.iter_mut().zip(c.rgb) {
                *a += b;
            }
        }
        let share = 1.0 / (across * down) as f32;
        Some(Self {
            width,
            height,
            cells: cells.into_iter().map(|c| c.scaled(share)).collect(),
        })
    }
}

fn brightest(colour: [f32; 3]) -> f32 {
    colour.into_iter().fold(0.0, f32::max)
}

/// The light of one texel: its linear colour if it belongs to the shining part. The game blends stored colours, which
/// behave like the square root of light.
fn shine(texel: [u8; 3], place: [f32; 2], part: Part) -> [f32; 3] {
    let colour = texel.map(|c| (f32::from(c) / 255.0).powi(2));
    let lit = match part {
        Part::Whole => true,
        Part::Panes(least) => {
            let high = brightest(colour);
            let low = colour.into_iter().fold(high, f32::min);
            high > least && high - low > PANE_COLOUR * high
        }
        Part::Area([left, top, right, bottom]) => {
            (left..=right).contains(&place[0]) && (top..=bottom).contains(&place[1])
        }
    };
    if lit { colour } else { [0.0; 3] }
}
