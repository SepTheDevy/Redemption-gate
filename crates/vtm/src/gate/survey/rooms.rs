//! The walkable floor of a level, sorted into rooms and storeys.
use super::{METRE, Pos};
use crate::gate::nav;
use crate::scene3d::atmosphere::Painted;
use vtm_formats::world::nil::Level;

/// Side of a cell of the floor plan. Half a metre keeps every door open.
pub(super) const CELL: f32 = 0.5 * METRE;
/// Two floors this far apart lie above each other. Steps and ramps do not.
const APART: f32 = 2.4 * METRE;

/// Every walkable height over every cell of a grid.
pub(super) struct Ground {
    pub lo: [f32; 2],
    pub size: [usize; 2],
    /// Heights with their faces of the walk map, the lowest first.
    cells: Vec<Vec<(f32, u32)>>,
}

/// Height of a convex face over a point of the plan.
fn height(corners: &[Pos], [x, y]: [f32; 2]) -> Option<f32> {
    let a = *corners.first()?;
    corners.windows(2).skip(1).find_map(|w| {
        let (b, c) = (w[0], w[1]);
        let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
        let area = bx * cy - by * cx;
        if area.abs() < 1e-3 {
            return None;
        }
        let u = ((x - a[0]) * cy - (y - a[1]) * cx) / area;
        let v = (bx * (y - a[1]) - by * (x - a[0])) / area;
        (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0001)
            .then(|| a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]))
    })
}

impl Ground {
    pub fn new(faces: &[nav::Face]) -> Self {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in faces.iter().flat_map(|f| &f.corners) {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if lo[0] > hi[0] {
            return Self {
                lo: [0.; 2],
                size: [0; 2],
                cells: Vec::new(),
            };
        }
        let size = [0, 1].map(|k| ((hi[k] - lo[k]) / CELL) as usize + 1);
        let mut cells = vec![Vec::new(); size[0] * size[1]];
        for (face, i) in faces.iter().zip(0_u32..) {
            if face.corners.is_empty() {
                continue;
            }
            let range = |k: usize| {
                let at = |v: f32| ((v - lo[k]) / CELL) as usize;
                let low = face.corners.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
                let high = face.corners.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
                at(low)..=at(high).min(size[k] - 1)
            };
            let mut found = false;
            for y in range(1) {
                for x in range(0) {
                    let centre = [x, y].map(|v| (v as f32 + 0.5) * CELL);
                    let centre = [centre[0] + lo[0], centre[1] + lo[1]];
                    if let Some(z) = height(&face.corners, centre) {
                        cells[y * size[0] + x].push((z, i));
                        found = true;
                    }
                }
            }
            // A sliver can lie between all centres.
            if !found {
                let [x, y] = [0, 1].map(|k| ((face.centre[k] - lo[k]) / CELL) as usize);
                cells[y * size[0] + x].push((face.centre[2], i));
            }
        }
        for cell in &mut cells {
            cell.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        Self { lo, size, cells }
    }

    /// The floors in a cell, the lowest first. None outside the plan.
    pub fn cell(&self, x: i32, y: i32) -> &[(f32, u32)] {
        let inside = |v: i32, k: usize| usize::try_from(v).ok().filter(|v| *v < self.size[k]);
        match (inside(x, 0), inside(y, 1)) {
            (Some(x), Some(y)) => &self.cells[y * self.size[0] + x],
            _ => &[],
        }
    }

    /// Every floor of every cell: the middle of the cell with its height, and the face.
    pub fn floors(&self) -> impl Iterator<Item = (Pos, usize)> {
        let wide = self.size[0].max(1);
        self.cells.iter().enumerate().flat_map(move |(i, cell)| {
            let x = self.lo[0] + ((i % wide) as f32 + 0.5) * CELL;
            let y = self.lo[1] + ((i / wide) as f32 + 0.5) * CELL;
            cell.iter().map(move |&(z, f)| ([x, y, z], f as usize))
        })
    }

    /// Height and face of the floor below a point, or of the nearest one within two metres when it hangs over a gap.
    pub fn under(&self, p: Pos) -> Option<(f32, usize)> {
        let [x, y] = [0, 1].map(|k| ((p[k] - self.lo[k]) / CELL).floor() as i32);
        (0_i32..=4).find_map(|ring| {
            let mut best: Option<(f32, usize)> = None;
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    let mut floors = self.cell(x + dx, y + dy).iter().rev();
                    if let Some(&(z, f)) = floors.find(|(z, _)| *z <= p[2] + 20.)
                        && best.is_none_or(|(b, _)| z > b)
                    {
                        best = Some((z, f as usize));
                    }
                }
            }
            best
        })
    }
}

/// Connected parts of a level without a door or a narrow passage between them.
pub(super) struct Room {
    /// Box around its floor.
    pub lo: Pos,
    pub hi: Pos,
    /// Usual height of the ceiling over the floor. None under the open sky.
    pub ceiling: Option<f32>,
    /// Square metres of floor.
    pub area: f32,
    /// Whether the party can get there.
    pub reached: bool,
    pub middle: Pos,
    /// Light painted on its floor long ago, as a colour on the screen.
    pub painted: [f32; 3],
}

/// Which parts belong together. Every part points to another one until the first of its group.
struct Groups(Vec<usize>);
impl Groups {
    fn first(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.first(a), self.first(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// How far points spread along a direction of the plan.
fn span<'a>(points: impl IntoIterator<Item = &'a Pos>, along: [f32; 2]) -> f32 {
    let (lo, hi) = points
        .into_iter()
        .map(|p| p[0] * along[0] + p[1] * along[1])
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    (hi - lo).max(0.)
}

/// The sectors that belong together, as the first sector of its group for each.
fn joined(level: &Level, area: &[f32]) -> Vec<usize> {
    let count = level.sectors.len();
    let mut groups = Groups((0..count).collect());
    // Width of the passages from one sector to the next ones.
    let mut ways = Vec::new();
    for (a, sector) in level.sectors.iter().enumerate() {
        for portal in &sector.portals {
            let Some(b) = usize::try_from(portal.target).ok().filter(|b| *b < count) else {
                continue;
            };
            let [nx, ny, nz] = portal.normal;
            let whole = |s: usize, along| span(&level.sectors[s].vertices, along);
            if nz.abs() > 0.5 {
                // An opening in a floor. It joins a gallery with its hall, but no stairwell with a cellar.
                let share = |along: [f32; 2]| {
                    span(&portal.corners, along) / whole(a, along).min(whole(b, along)).max(1.)
                };
                if share([1., 0.]) > 0.7 && share([0., 1.]) > 0.7 {
                    groups.join(a, b);
                }
                continue;
            }
            let long = nx.hypot(ny).max(1e-3);
            let along = [-ny / long, nx / long];
            let wide = span(&portal.corners, along);
            let (lo, hi) = portal
                .corners
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                    (lo.min(p[2]), hi.max(p[2]))
                });
            ways.push((a, b, wide));
            let widest = whole(a, along).max(whole(b, along));
            if wide >= 3.6 * METRE && hi - lo >= 1.8 * METRE || wide >= 0.7 * widest {
                groups.join(a, b);
            }
        }
    }
    // A doorway is a sector of its own. It goes to the room it opens to most widely.
    for _ in 0..3 {
        let mut size = vec![0.; count];
        for (s, area) in area.iter().enumerate() {
            size[groups.first(s)] += area;
        }
        let mut widest = vec![None::<(f32, usize)>; count];
        for &(a, b, wide) in &ways {
            let (a, b) = (groups.first(a), groups.first(b));
            for (small, other) in [(a, b), (b, a)] {
                if a != b
                    && size[small] < 4.
                    && size[other] > size[small]
                    && widest[small].is_none_or(|(w, _)| wide > w)
                {
                    widest[small] = Some((wide, other));
                }
            }
        }
        for (small, way) in widest.iter().enumerate() {
            if let Some((_, other)) = way {
                groups.join(small, *other);
            }
        }
    }
    (0..count).map(|s| groups.first(s)).collect()
}

/// Square metres of a face as the plan shows it.
pub(super) fn area(corners: &[Pos]) -> f32 {
    let next = corners.iter().cycle().skip(1);
    let twice = corners
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f32>();
    twice.abs() * 0.5 / (METRE * METRE)
}

/// The rooms, the largest first and those the party cannot reach last, and the room of every face of the walk map.
pub(super) fn rooms(
    level: &Level,
    walk: &nav::Map,
    reached: &[bool],
    ground: &Ground,
    painted: &Painted,
) -> (Vec<Room>, Vec<Option<usize>>) {
    let mut sector_of = vec![None; walk.faces.len()];
    for (s, sector) in level.sectors.iter().enumerate() {
        for surface in &sector.surfaces {
            if let Some(slot) = usize::try_from(surface.path_node)
                .ok()
                .and_then(|n| sector_of.get_mut(n))
            {
                *slot = Some(s);
            }
        }
    }
    let areas = walk
        .faces
        .iter()
        .map(|f| area(&f.corners))
        .collect::<Vec<_>>();
    let mut floor = vec![0.; level.sectors.len()];
    for (f, s) in sector_of.iter().enumerate() {
        if let Some(s) = s {
            floor[*s] += areas[f];
        }
    }
    let group = joined(level, &floor);
    let group_of = |f: usize| sector_of[f].map(|s| group[s]);

    #[derive(Clone)]
    struct Sum {
        lo: Pos,
        hi: Pos,
        area: f32,
        reached: f32,
        centre: [f32; 2],
        ceilings: Vec<f32>,
        open: usize,
        painted: [f32; 3],
        cells: usize,
    }
    let empty = Sum {
        lo: [f32::MAX; 3],
        hi: [f32::MIN; 3],
        area: 0.,
        reached: 0.,
        centre: [0.; 2],
        ceilings: Vec::new(),
        open: 0,
        painted: [0.; 3],
        cells: 0,
    };
    let mut sums = vec![empty; level.sectors.len()];
    for (f, face) in walk.faces.iter().enumerate() {
        let Some(g) = group_of(f).filter(|_| !face.corners.is_empty()) else {
            continue;
        };
        let sum = &mut sums[g];
        for p in &face.corners {
            for (k, v) in p.iter().enumerate() {
                sum.lo[k] = sum.lo[k].min(*v);
                sum.hi[k] = sum.hi[k].max(*v);
            }
        }
        sum.area += areas[f];
        sum.reached += if reached[f] { areas[f] } else { 0. };
        for k in 0..2 {
            sum.centre[k] += face.centre[k] * areas[f];
        }
    }
    for ([x, y, z], f) in ground.floors() {
        let Some(g) = group_of(f) else { continue };
        let sum = &mut sums[g];
        sum.cells += 1;
        // Every fourth cell tells enough about the ceiling and the light.
        if !sum.cells.is_multiple_of(4) {
            continue;
        }
        match painted.walls.hit([x, y, z + 40.], [0., 0., 1.], 5000.) {
            Some(hit) => sum.ceilings.push(hit.distance + 40.),
            None => sum.open += 1,
        }
        let above = [x, y, z + 20.];
        if let Some(hit) = painted.walls.hit(above, [0., 0., -1.], 60.) {
            let light = painted.light(&hit, [x, y, z + 20. - hit.distance]);
            for (s, c) in sum.painted.iter_mut().zip(light) {
                *s += c;
            }
        }
    }
    let mut order = (0..sums.len())
        .filter(|&g| sums[g].area > 0.5)
        .collect::<Vec<_>>();
    let known = |g: usize| sums[g].reached > 0.3 * sums[g].area;
    order.sort_by(|&a, &b| {
        (known(b), sums[b].area)
            .partial_cmp(&(known(a), sums[a].area))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut place = vec![None; sums.len()];
    for (i, &g) in order.iter().enumerate() {
        place[g] = Some(i);
    }
    let home = (0..walk.faces.len())
        .map(|f| group_of(f).and_then(|g| place[g]))
        .collect::<Vec<_>>();
    // The middle of a room is one of its own cells, also where the room bends around another.
    let mut middle = vec![(f32::MAX, [0.; 3]); order.len()];
    for (p, f) in ground.floors() {
        let Some(i) = home[f] else { continue };
        let sum = &sums[order[i]];
        let away = (0..2)
            .map(|k| (p[k] - sum.centre[k] / sum.area).powi(2))
            .sum::<f32>();
        if away < middle[i].0 {
            middle[i] = (away, p);
        }
    }
    let rooms = order.iter().zip(middle).map(|(&g, (_, middle))| {
        let sum = &mut sums[g].clone();
        sum.ceilings.sort_by(f32::total_cmp);
        let looked = (sum.cells / 4).max(1) as f32;
        Room {
            lo: sum.lo,
            hi: sum.hi,
            ceiling: (sum.open <= sum.ceilings.len())
                .then(|| sum.ceilings.get(sum.ceilings.len() / 2).copied())
                .flatten(),
            area: sum.area,
            reached: known(g),
            middle,
            painted: sum.painted.map(|c| (c / looked).max(0.).sqrt()),
        }
    });
    (rooms.collect(), home)
}

/// Heights that cut a level into storeys, the lowest first. A level gets them when more than a third of its floor
/// lies above or below another one.
pub(super) fn cuts(ground: &Ground, reached: &[bool]) -> Vec<f32> {
    // The distinct floors of every second cell each way.
    let mut columns = Vec::new();
    for y in (0..ground.size[1] as i32).step_by(2) {
        for x in (0..ground.size[0] as i32).step_by(2) {
            let mut floors = Vec::<f32>::new();
            for &(z, f) in ground.cell(x, y) {
                if reached[f as usize] && floors.last().is_none_or(|last| z - last > APART) {
                    floors.push(z);
                }
            }
            if !floors.is_empty() {
                columns.push(floors);
            }
        }
    }
    let mixed = |cuts: &[f32]| {
        let hidden = columns.iter().filter(|floors| {
            floors
                .windows(2)
                .any(|w| !cuts.iter().any(|c| (w[0]..w[1]).contains(c)))
        });
        hidden.count()
    };
    let whole = columns.len();
    let mut cuts = Vec::new();
    if mixed(&cuts) * 3 <= whole {
        return cuts;
    }
    let (lo, hi) = columns
        .iter()
        .flatten()
        .fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(*z), hi.max(*z)));
    while cuts.len() < 4 && mixed(&cuts) * 8 > whole {
        let mut best = None;
        for step in 1..((hi - lo) / 20.) as i32 {
            let cut = lo + step as f32 * 20.;
            let mut tried = cuts.clone();
            tried.push(cut);
            // A cut through a floor tears a room in two, so it had better run between the floors.
            let torn = columns
                .iter()
                .flatten()
                .filter(|z| (**z - cut).abs() < 60.)
                .count();
            let cost = 4 * mixed(&tried) + torn;
            if best.is_none_or(|(c, _)| cost < c) {
                best = Some((cost, cut));
            }
        }
        let Some((_, cut)) = best else { break };
        if cuts.contains(&cut) {
            break;
        }
        cuts.push(cut);
    }
    cuts.sort_by(f32::total_cmp);
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(x: f32, wide: f32, z: f32) -> nav::Face {
        let mut face = nav::Face::default();
        face.corners = vec![
            [x, 0., z],
            [x + wide, 0., z],
            [x + wide, 550., z],
            [x, 550., z],
        ];
        face.centre = [x + wide / 2., 275., z];
        face
    }

    #[test]
    fn a_point_finds_the_floor_below_it() {
        let ground = Ground::new(&[slab(0., 550., 0.), slab(0., 275., 200.)]);
        assert_eq!(ground.under([100., 100., 250.]), Some((200., 1)));
        assert_eq!(ground.under([100., 100., 150.]), Some((0., 0)));
        assert_eq!(ground.under([400., 100., 250.]), Some((0., 0)));
        // Two metres beyond the edge is near enough, ten are not.
        assert_eq!(ground.under([600., 100., 50.]), Some((0., 0)));
        assert_eq!(ground.under([1100., 100., 50.]), None);
        assert_eq!(ground.under([100., 100., -50.]), None);
    }

    #[test]
    fn only_floors_above_each_other_make_storeys() {
        let all = [true; 3];
        let side = Ground::new(&[slab(0., 550., 0.), slab(550., 550., 200.)]);
        assert!(cuts(&side, &all).is_empty());
        let stacked = Ground::new(&[slab(0., 550., 0.), slab(0., 550., 300.)]);
        let cut = cuts(&stacked, &all);
        assert!(cut.len() == 1 && (60. ..240.).contains(&cut[0]), "{cut:?}");
        // A floor nobody can reach does not count.
        assert!(cuts(&stacked, &[true, false]).is_empty());
    }

    #[test]
    fn a_face_knows_its_size() {
        assert!((area(&slab(0., 550., 7.).corners) - 100.).abs() < 0.01);
    }
}
