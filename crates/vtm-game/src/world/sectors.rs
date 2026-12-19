//! Sectors, their portal links and lights, which sector contains a point, and the portal visibility walk.

use vtm_formats::world::nil::{Level, Light, Plane};

/// At most this many region things are entered into one sector.
pub const MAX_REGIONS_PER_SECTOR: usize = 32;

/// Sector flag: the level light also lights the things in this sector.
pub const SECTOR_FLAG_LEVEL_LIGHT: u32 = 0x10000;

/// A portal link from a sector into a neighbour.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// The target sector.
    pub target: usize,
    /// Index of the counterpart portal in the target's portal list.
    pub counterpart: usize,
    pub corners: [[f32; 3]; 4],
    /// Unit normal, pointing into the owning sector.
    pub normal: [f32; 3],
    /// Scripts can disable portals (M5); none is disabled at load.
    pub enabled: bool,
}

impl Link {
    /// The portal faces a point on the owning sector's side of its plane.
    pub fn faces(&self, p: [f32; 3]) -> bool {
        let c = self.corners[0];
        let d: f32 = (0..3).map(|k| self.normal[k] * (p[k] - c[k])).sum();
        d > 0.0
    }
}

/// One sector of the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Sector {
    pub flags: u32,
    pub hull: Vec<Plane>,
    pub links: Vec<Link>,
    pub lights: Vec<Light>,
    /// Indices (into the world's thing list) of the region things entered into this sector.
    pub regions: Vec<usize>,
    /// Indices of the sector sounds of the level scene and the location scene that list this sector:
    /// (scene slot 0 = level scene / 1 = location scene, sound index).
    pub sector_sounds: Vec<(usize, usize)>,
    /// Indices of the point sounds that list this sector: (scene slot, sound index).
    pub point_sounds: Vec<(usize, usize)>,
}

impl Sector {
    /// A point p is in the sector when n·p − d ≥ 0 for every hull plane.
    pub fn contains(&self, p: [f32; 3]) -> bool {
        self.hull.iter().all(|pl| {
            let s: f32 = (0..3).map(|k| pl.normal[k] * p[k]).sum::<f32>() - pl.d;
            s >= 0.0
        })
    }
}

/// The sectors of a level in file order. A portal whose target or counterpart does not exist refuses the
/// level; the parser has already refused such files, so the links are taken as given here and only
/// valid ones are kept.
pub fn sectors_of(level: &Level) -> Vec<Sector> {
    let n = level.sectors.len();
    level
        .sectors
        .iter()
        .map(|s| Sector {
            flags: s.flags,
            hull: s.hull_planes.clone(),
            links: s
                .portals
                .iter()
                .filter(|p| p.target >= 0 && (p.target as usize) < n && p.counterpart >= 0)
                .map(|p| Link {
                    target: p.target as usize,
                    counterpart: p.counterpart as usize,
                    corners: p.corners,
                    normal: p.normal,
                    enabled: true,
                })
                .collect(),
            lights: s.lights.clone(),
            regions: Vec::new(),
            sector_sounds: Vec::new(),
            point_sounds: Vec::new(),
        })
        .collect()
}

/// The first sector that contains a point: the hint sector first, then the sectors in level order.
pub fn containing_sector(sectors: &[Sector], p: [f32; 3], hint: Option<usize>) -> Option<usize> {
    if let Some(h) = hint
        && sectors.get(h).is_some_and(|s| s.contains(p))
    {
        return Some(h);
    }
    sectors.iter().position(|s| s.contains(p))
}

/// An axis-aligned screen area (pixels; `x0 < x1`, `y0 < y1` for a non-empty area).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl ScreenRect {
    /// The overlap of two areas, `None` when they do not overlap.
    pub fn intersect(&self, o: &ScreenRect) -> Option<ScreenRect> {
        let r = ScreenRect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    }

    /// The union of two areas, as the smallest area that holds both.
    pub fn union(&self, o: &ScreenRect) -> ScreenRect {
        ScreenRect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    fn holds(&self, o: &ScreenRect) -> bool {
        self.x0 <= o.x0 && self.y0 <= o.y0 && self.x1 >= o.x1 && self.y1 >= o.y1
    }
}

/// The portal visibility walk of one frame: starting from the camera's sector with the whole screen, a
/// neighbour becomes visible through an enabled portal that faces the camera and whose projected outline overlaps the
/// area through which the current sector is seen; the overlap becomes the neighbour's area (a sector reached twice
/// takes the union) and the walk goes on from it. `project` gives the screen bounds of a portal's projected outline
/// (`None` when it projects to nothing, e.g. behind the camera); projection is the renderer's.
///
/// Returns the screen area of every visible sector (`None` for sectors not visible).
pub fn visible_sectors(
    sectors: &[Sector],
    camera_sector: usize,
    camera: [f32; 3],
    screen: ScreenRect,
    mut project: impl FnMut(&Link) -> Option<ScreenRect>,
) -> Vec<Option<ScreenRect>> {
    let mut area: Vec<Option<ScreenRect>> = vec![None; sectors.len()];
    if camera_sector >= sectors.len() {
        return area;
    }
    area[camera_sector] = Some(screen);
    let mut work = vec![camera_sector];
    // Each sector is walked again only when its area grew; areas only grow and are bounded by the screen, so the
    // walk ends. The guard keeps a pathological projection from looping.
    let mut budget = sectors.len().saturating_mul(64).max(64);
    while let Some(s) = work.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let Some(seen) = area[s] else { continue };
        for link in &sectors[s].links {
            if !link.enabled || !link.faces(camera) {
                continue;
            }
            let Some(outline) = project(link) else {
                continue;
            };
            let Some(through) = outline.intersect(&seen) else {
                continue;
            };
            let t = link.target;
            let grown = match area[t] {
                None => Some(through),
                Some(old) if !old.holds(&through) => Some(old.union(&through)),
                Some(_) => None,
            };
            if let Some(g) = grown {
                area[t] = Some(g);
                work.push(t);
            }
        }
    }
    area
}
