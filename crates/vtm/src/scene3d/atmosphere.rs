//! Environment presets are keyed by level, not by a quest or active combat.
//! Unknown maps use the same path, with a fallback based on their sky and lights.
mod bounce;
mod crowd;
mod districts;
mod fixtures;
mod gather;
mod looks;
pub(crate) mod magic;
mod painted;
pub(super) mod probe;
mod weather;
mod windows;
use super::glow::Shining;
pub(crate) use bounce::throw_light;
pub(crate) use gather::{Label, UNSEEN, dress, glows, labels};
pub(crate) use looks::origin;
pub(crate) use painted::Painted;
use serde::{Deserialize, Serialize};
use vtm_game::world::World;
pub(crate) use weather::{Body, Senses, folk};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Place {
    #[default]
    Convent,
    Night,
    OldTown,
    EastGate,
    Smithy,
    Inn,
    University,
    Thomas,
    Bridge,
    Lane,
    Shop,
    Hill,
    Chamber,
    Cloister,
    Catacombs,
    Sanctum,
    Upper,
    Deep,
    Crypt,
    District(&'static districts::District),
    Outdoors,
    Moonlit,
    Interior,
}

impl Place {
    pub(crate) fn named_level(level: &str) -> Option<Self> {
        use Place::*;
        if let Some(d) = districts::PLACES.iter().find(|d| d.map == level) {
            return Some(District(d));
        }
        Some(match level {
            "p1_anzk" => Chamber,
            "p1_mon1" => Cloister,
            "p1_mon2" => Catacombs,
            "p1_mon3" => Sanctum,
            "p1_ctdy" => Convent,
            "p1_cnvt" => Night,
            "p1_otdy" => OldTown,
            "p1_egat" => EastGate,
            "p1_smyd" => Smithy,
            "p1_in4d" => Inn,
            "p1_univ" => University,
            "p1_sthm" => Thomas,
            "p1_judbd" => Bridge,
            "p1_goldd" => Lane,
            "p1_unord" => Shop,
            "p1_hilld" => Hill,
            "p1_sim1" => Upper,
            "p1_sim2" => Deep,
            "p1_sim3" => Crypt,
            _ => return None,
        })
    }
    pub(crate) fn at(w: &World) -> Self {
        use Place::*;
        let level = w.level_stem.rsplit(['/', '\\']).next().unwrap_or_default();
        Self::named_level(level).unwrap_or_else(|| {
            let l = &w.level;
            let sky = String::from_utf8_lossy(&w.settings.sky_model).to_ascii_lowercase();
            if !l
                .sectors
                .iter()
                .flat_map(|s| &s.groups)
                .any(|g| g.flags & 0x200 != 0)
            {
                Interior
            } else if sky.contains("day") {
                // A small opening in a dark room can see a daylight sky.
                Outdoors
            } else if sky.contains("night")
                || l.ambient_floor[2] > l.ambient_floor[0] * 1.12
                || (l.ambient_floor[0] < 18000.
                    && (!l.has_level_light || l.ambient_floor[0] < 1000.))
                || level.ends_with('n')
            {
                Moonlit
            } else {
                Outdoors
            }
        })
    }
    pub(crate) fn by_name(name: &str) -> Option<Self> {
        if let Some(p) = [
            Self::Chamber,
            Self::Cloister,
            Self::Catacombs,
            Self::Sanctum,
        ]
        .into_iter()
        .find(|p| p.name() == name)
        {
            return Some(p);
        }
        districts::PLACES
            .iter()
            .find(|d| d.name == name)
            .map(Self::District)
    }

    fn architecture(self) -> Self {
        match self {
            Self::District(d) => d.architecture().unwrap_or(self),
            _ => self,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        use Place::*;
        match self {
            District(d) => d.name,
            Convent => "Convent",
            Night => "Convent at night",
            OldTown => "Old Town",
            EastGate => "East Gate",
            Smithy => "Smithy",
            Inn => "Four Stags Inn",
            University => "University",
            Thomas => "St. Thomas",
            Bridge => "Judith Bridge",
            Lane => "Golden Lane",
            Shop => "Unorna's shop",
            Hill => "Petrin Hill",
            Chamber => "Anezka’s room",
            Cloister => "Monastery I",
            Catacombs => "Monastery II",
            Sanctum => "Monastery III",
            Upper => "Silver Mines I",
            Deep => "Silver Mines II",
            Crypt => "Silver Mines III",
            Outdoors => "Daylight",
            Moonlit => "Moonlight",
            Interior => "Interior",
        }
    }
    pub(crate) fn night(self) -> bool {
        use Place::*;
        // Entering Stephansdom plays Sunrise. The sky outside the tower
        // is the daytime Vienna model, even with its shutters closed.
        if matches!(self,District(d) if matches!(d.map,"v1_ste1"|"v1_ste2"|"v1_ste3")) {
            return false;
        }
        matches!(
            self,
            Night
                | District(_)
                | Shop
                | Chamber
                | Cloister
                | Catacombs
                | Sanctum
                | Upper
                | Deep
                | Crypt
                | University
                | Moonlit
                | Interior
        )
    }
    pub(crate) fn outdoor(self) -> bool {
        use Place::*;
        matches!(
            self,
            OldTown | EastGate | Bridge | Lane | Hill | Outdoors | Moonlit
        ) || matches!(self, District(d) if d.outdoor())
    }
    /// The places the party has to fight its way through. The tactical view keeps its cover there, foes or none,
    /// and reaches no farther than the party's own sight.
    pub(crate) fn dungeon(self) -> bool {
        use Place::*;
        matches!(self, Cloister | Catacombs | Sanctum | Upper | Deep | Crypt)
            || matches!(self, District(d) if d.dungeon())
    }
    /// Streets, bridges and hills. A hall with a hole in its roof is lit from the sky but is no such place.
    pub(crate) fn open_air(self) -> bool {
        use Place::*;
        matches!(
            self,
            OldTown | EastGate | Bridge | Lane | Hill | Outdoors | Moonlit
        ) || matches!(self, District(d) if d.street())
    }
    pub(crate) fn cave(self) -> bool {
        matches!(
            self,
            Self::Upper
                | Self::Deep
                | Self::Crypt
                | Self::Cloister
                | Self::Catacombs
                | Self::Sanctum
        ) || matches!(self, Self::District(d) if d.below())
    }
    pub(crate) fn damp(self) -> bool {
        matches!(self, Self::District(d) if d.wet > 0)
    }
    pub(crate) fn prague_day(self) -> bool {
        use Place::*;
        matches!(self, OldTown | EastGate | Bridge | Lane | Hill)
    }
    pub(crate) fn enclosed(self) -> bool {
        self.cave() || self.source() == Source::Enclosed
    }
    pub(crate) fn convent(self) -> bool {
        matches!(self, Self::Night | Self::Convent)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Look {
    pub enabled: bool,
    pub dust: bool,
    pub bearing: i32,
    pub elevation: i32,
    pub power: i32,
    pub warmth: i32,
    pub soft: i32,
    pub fog: i32,
    pub beams: i32,
    pub floor: i32,
    pub flames: i32,
    pub exposure: i32,
    pub cloud_cover: i32,
    pub wetness: i32,
    pub quality: usize,
}
impl Default for Look {
    fn default() -> Self {
        Self::natural(false)
    }
}
impl Look {
    pub fn natural(night: bool) -> Self {
        Self {
            enabled: true,
            dust: true,
            bearing: if night { -22 } else { 6 },
            elevation: if night { 39 } else { 27 },
            power: if night { 99 } else { 148 },
            warmth: if night { 6 } else { 89 },
            soft: if night { 26 } else { 19 },
            fog: if night { 78 } else { 54 },
            beams: if night { 166 } else { 152 },
            floor: if night { 90 } else { 44 },
            flames: if night { 130 } else { 84 },
            exposure: 100,
            cloud_cover: 57,
            wetness: 61,
            quality: 1,
        }
    }
}

impl Look {
    /// How far flames, sun or moon and exposure stand from what the place came with, one for
    /// no change.
    fn turned(&self, place: Place) -> [f32; 3] {
        let plain = Self::for_place(place);
        [
            (self.flames, plain.flames),
            (self.power, plain.power),
            (self.exposure, plain.exposure),
        ]
        .map(|(now, came)| now as f32 / (came as f32).max(1.))
    }
    /// The same for fog, light in the air and mist on the floor.
    fn air_turned(&self, place: Place) -> [f32; 3] {
        let plain = Self::for_place(place);
        [
            (self.fog, plain.fog),
            (self.beams, plain.beams),
            (self.floor, plain.floor),
        ]
        .map(|(now, came)| now as f32 / (came as f32).max(1.))
    }
    pub(crate) fn for_place(place: Place) -> Self {
        use Place::*;
        // Direction and elevation are in degrees. In sealed rooms those two
        // controls instead vary the lamp throw and the height of the low mist.
        // [bearing, elevation, power, warmth, softness, fog, shafts, low mist, fire, exposure]
        let [
            bearing,
            elevation,
            power,
            warmth,
            soft,
            fog,
            beams,
            floor,
            flames,
            exposure,
        ] = match place {
            Convent | Night => return Self::natural(place.night()),
            District(d) => d.controls,
            Outdoors => [30, 50, 112, 68, 31, 45, 103, 44, 90, 103],
            OldTown => [17, 40, 141, 80, 48, 57, 118, 63, 117, 109],
            EastGate => [17, 40, 126, 77, 41, 81, 127, 82, 126, 108],
            Bridge => [17, 40, 116, 72, 42, 61, 93, 79, 109, 105],
            Lane => [17, 40, 140, 81, 45, 59, 117, 76, 115, 111],
            Hill => [17, 40, 129, 74, 46, 67, 117, 81, 110, 108],
            Moonlit => [-24, 45, 78, 13, 36, 66, 104, 102, 125, 106],
            Smithy => [-17, 74, 173, 21, 22, 67, 158, 44, 131, 107],
            Inn => [-16, 29, 158, 81, 27, 68, 148, 51, 125, 110],
            Thomas => [12, 42, 148, 23, 24, 71, 154, 52, 126, 111],
            Shop => [-18, 54, 105, 12, 27, 59, 126, 90, 119, 108],
            University => [5, 36, 109, 54, 30, 75, 142, 54, 127, 107],
            Chamber => [5, 29, 111, 13, 28, 55, 157, 44, 115, 109],
            Cloister => [12, 29, 116, 48, 29, 55, 120, 88, 111, 108],
            Catacombs => [7, 33, 109, 20, 28, 62, 107, 99, 113, 107],
            Sanctum => [-7, 39, 120, 18, 24, 71, 122, 105, 117, 108],
            Upper => [5, 32, 119, 38, 25, 62, 94, 142, 113, 109],
            Deep => [11, 36, 124, 26, 29, 73, 100, 134, 115, 113],
            Crypt => [16, 32, 127, 22, 27, 74, 101, 138, 119, 111],
            Interior => [0, 30, 110, 50, 25, 62, 109, 60, 107, 105],
        };
        Self {
            enabled: true,
            dust: true,
            bearing,
            elevation,
            power,
            warmth,
            soft,
            fog,
            beams,
            floor,
            flames,
            exposure,
            cloud_cover: 57,
            wetness: match place {
                District(d) => d.wet,
                _ => 61,
            },
            quality: 1,
        }
    }
}

use super::SceneFrame;
use render::{
    atmosphere::{Cone, Frame, Interior, Lamp, Palette, Plume, STREET, Source, TERRAIN},
    world3d::census::Class,
};
use std::sync::Arc;
type Point = [f32; 3];

const GOLD: Point = [1., 0.46, 0.135];
const AMBER: Point = [1., 0.30, 0.061];
const VERDIGRIS: Point = [0.06, 0.98, 0.52];

impl Place {
    fn source(self) -> Source {
        use Place::*;
        match self {
            District(d) => d.source(),
            Inn => Source::West,
            Smithy | Upper => Source::Roof,
            Convent | Night | Shop | Thomas | Chamber => Source::Window,
            _ if self.outdoor() => Source::Sun,
            _ => Source::Enclosed,
        }
    }

    fn palette(self, ground: f32) -> Palette {
        use Place::*;
        let (base, haze, density, scatter, floor) = match self {
            District(d) => return d.palette(ground),
            Convent => return Palette::default(),
            Night => {
                return Palette {
                    base: [0.75, 0.81, 0.99],
                    haze: [0.032, 0.062, 0.133],
                    ..Palette::default()
                };
            }
            OldTown | Outdoors => ([0.52, 0.62, 0.82], [0.215, 0.27, 0.375], 0.00024, 1.58, 0.),
            EastGate => ([0.61, 0.69, 0.87], [0.195, 0.23, 0.30], 0.00028, 1.75, 0.),
            Bridge => ([0.54, 0.63, 0.78], [0.18, 0.285, 0.43], 0.00025, 1.54, -94.),
            Lane => ([0.56, 0.63, 0.83], [0.205, 0.245, 0.331], 0.00029, 1.67, 0.),
            Hill => ([0.58, 0.67, 0.87], [0.22, 0.29, 0.34], 0.00027, 1.62, -200.),
            Moonlit => (
                [0.76, 0.84, 0.99],
                [0.052, 0.092, 0.163],
                0.00024,
                1.85,
                ground,
            ),
            Smithy => ([0.82, 0.76, 0.78], [0.095, 0.074, 0.077], 0.00032, 3.7, 0.),
            Inn => ([0.85, 0.77, 0.72], [0.13, 0.109, 0.091], 0.00029, 3.5, 0.),
            Thomas => ([0.70, 0.74, 0.89], [0.067, 0.083, 0.154], 0.00025, 4.0, 0.),
            Shop => (
                [0.73, 0.65, 0.92],
                [0.038, 0.059, 0.095],
                0.00038,
                3.15,
                24.,
            ),
            University => ([0.71, 0.72, 0.82], [0.078, 0.068, 0.062], 0.00029, 2.4, 96.),
            Chamber => ([0.84, 0.82, 0.89], [0.064, 0.043, 0.039], 0.00024, 1.9, 8.),
            Cloister => (
                [0.83, 0.84, 0.98],
                [0.063, 0.054, 0.066],
                0.00022,
                2.4,
                ground,
            ),
            Catacombs => (
                [0.72, 0.81, 0.94],
                [0.021, 0.047, 0.061],
                0.00027,
                2.2,
                ground,
            ),
            Sanctum => (
                [0.77, 0.72, 0.87],
                [0.044, 0.031, 0.066],
                0.00030,
                2.6,
                ground,
            ),
            Upper => (
                [0.79, 0.84, 0.97],
                [0.026, 0.046, 0.071],
                0.00026,
                2.80,
                ground,
            ),
            Deep => (
                [0.73, 0.82, 0.99],
                [0.019, 0.038, 0.067],
                0.00024,
                2.2,
                ground,
            ),
            Crypt => (
                [0.76, 0.74, 0.94],
                [0.033, 0.027, 0.068],
                0.00026,
                2.4,
                ground,
            ),
            Interior => (
                [0.89, 0.88, 0.95],
                [0.067, 0.079, 0.119],
                0.00023,
                2.4,
                ground,
            ),
        };
        Palette {
            base,
            haze,
            density,
            scatter,
            floor,
            stained_glass: self == Thomas,
            classic: false,
            underground: self.cave(),
        }
    }
    fn glass(self, mat: &str, flags: u32) -> bool {
        use Place::*;
        match self.architecture() {
            Convent | Night => matches!(mat, "win_lrg_day_p" | "win_lrg_nightinside_p"),
            Inn => {
                mat == "win_lrg_nightinside_p"
                    || (mat == "win_lrg_day_p" && flags & 0x0200_0000 != 0)
            }
            Shop => mat == "win_sml_p" && flags == 0,
            Thomas => mat == "ststained_glass2_p",
            Smithy | Upper | Chamber => flags & 0x200 != 0,
            _ => false,
        }
    }
}

// Use an actual floor under each volume sample, including sloping mine passages.
// Sorting the four distinct heights means a roof can cross above a lower tunnel.
fn record(cell: &mut [i16; 4], z: f32) {
    let h = z.round().clamp(-32767., 32767.) as i16;
    if cell.iter().any(|a| *a != i16::MIN && a.abs_diff(h) < 12) {
        return;
    }
    if h > cell[3] {
        cell[3] = h;
        cell.sort_unstable_by(|a, b| b.cmp(a));
    }
}
fn ground(grid: &mut [[i16; 4]], bounds: [Point; 2], face: [Point; 3]) {
    raster(bounds, face, TERRAIN, |i, z| record(&mut grid[i], z));
}

// Keep classifications tied to the level's actual faces. The painted dirt
// and the cobbles meet on mixed tiles, which have a separate shader mask.
// The same classifications apply to both the stock and the HD texture set.
fn surface(mat: &str) -> i16 {
    if matches!(mat, "floor4_1_p" | "floor4_dirt_p") {
        1
    } else if mat.starts_with("floor4_")
        || mat.starts_with("floor1_")
        || mat.starts_with("floor7_")
        || mat.starts_with("grass1_") && mat != "grass1_1_p"
    {
        2
    } else if mat.starts_with("floor")
        || mat.starts_with("jbfloor")
        || mat.starts_with("smfloor")
        || mat == "concret1_p"
    {
        3
    } else if mat == "grass1_1_p" {
        4
    } else if mat.starts_with("leaves") {
        5
    } else {
        0
    }
}

// Damp rooms can be stacked. Keep three exposed mineral floors and a
// separate water level per column. Props, skin and timber never contribute.
pub(crate) fn water_material(name: &str) -> bool {
    matches!(
        name,
        "judithwater"
            | "judithwaternight"
            | "mineswater"
            | "londonwater"
            | "sewerwater"
            | "josefwater"
            | "factorywater"
            | "opaquewater"
            | "fleshgreenwater"
            | "fleshredwater"
            | "water1"
    )
}

fn hard_floor(mat: &str) -> bool {
    ![
        "wood", "plank", "rug", "carpet", "grass", "leaves", "snow", "trim", "grate", "cloth",
    ]
    .iter()
    .any(|key| mat.contains(key))
        && [
            "floor", "stone", "tile", "concret", "sidewalk", "pave", "road", "brick", "cobble",
            "steel", "marble", "slab", "rock", "mud", "sewer", "ground", "swwall", "asphalt",
        ]
        .iter()
        .any(|key| mat.contains(key))
}

fn damp_surface(cells: &mut [[i16; 4]], bounds: [Point; 2], face: [Point; 3]) {
    raster(bounds, face, STREET, |i, z| {
        let z = z.round().clamp(-32767., 32767.) as i16;
        let floors = &mut cells[i][..3];
        if z > floors[2]
            && !floors
                .iter()
                .any(|&old| old != i16::MIN && old.abs_diff(z) < 6)
        {
            floors[2] = z;
            floors.sort_unstable_by(|a, b| b.cmp(a));
        }
    });
}

fn street(map: &mut [[i16; 4]], bounds: [Point; 2], face: [Point; 3], kind: i16, water: bool) {
    raster(bounds, face, STREET, |i, z| {
        let z = z.round().clamp(-32767., 32767.) as i16;
        let cell = &mut map[i];
        if water {
            cell[3] = cell[3].max(z);
        } else {
            cell[2] = cell[2].max(z);
            if kind > 0 && z > cell[0] {
                cell[0] = z;
                cell[1] = kind;
            }
        }
    });
}

fn raster(bounds: [Point; 2], face: [Point; 3], width: usize, mut write: impl FnMut(usize, f32)) {
    let [lo, hi] = bounds;
    let [a, b, c] = face.map(|v| {
        [
            (v[0] - lo[0]) / (hi[0] - lo[0]) * width as f32 - 0.5,
            (v[1] - lo[1]) / (hi[1] - lo[1]) * width as f32 - 0.5,
            v[2],
        ]
    });
    let range = |k: usize| {
        let start = a[k].min(b[k]).min(c[k]).floor() as usize;
        let end = a[k].max(b[k]).max(c[k]).ceil() as usize;
        start..=end.min(width - 1)
    };
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if area.abs() < 0.00001 {
        return;
    }
    for y in range(1) {
        for x in range(0) {
            let dx = x as f32 - a[0];
            let dy = y as f32 - a[1];
            let u = (dx * (c[1] - a[1]) - dy * (c[0] - a[0])) / area;
            let v = (dy * (b[0] - a[0]) - dx * (b[1] - a[1])) / area;
            if u >= -0.002 && v >= -0.002 && u + v <= 1.002 {
                write(y * width + x, a[2] + (b[2] - a[2]) * u + (c[2] - a[2]) * v);
            }
        }
    }
}

fn glass_bounds(panes: &[Point], source: Source) -> Vec<[f32; 4]> {
    let mut list = Vec::<[f32; 4]>::new();
    for tri in panes.chunks_exact(3) {
        let mut r = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for &p in tri {
            let [x, _, z] = source.from_wall(p);
            r = [r[0].min(x), r[1].min(z), r[2].max(x), r[3].max(z)];
        }
        let mut i = 0;
        while i < list.len() {
            let b = list[i];
            if b[2] + 14. >= r[0] && b[3] + 14. >= r[1] && b[0] - 14. <= r[2] && b[1] - 14. <= r[3]
            {
                r = [
                    r[0].min(b[0]),
                    r[1].min(b[1]),
                    r[2].max(b[2]),
                    r[3].max(b[3]),
                ];
                list.swap_remove(i);
                i = 0;
            } else {
                i += 1;
            }
        }
        list.push(r);
    }
    list.into_iter()
        .map(|[l, b, r, t]| [(l + r) * 0.5, (t + b) * 0.5, (r - l) * 0.5, (t - b) * 0.5])
        .collect()
}

// The night mesh splits each window around the lead and crossbars.
// Group close glazing for diffuse skylight. Direct light still tests the
// individual triangles in the shadow map.
pub(crate) fn window_bounds(panes: &[[f32; 3]]) -> Vec<[f32; 4]> {
    let mut points = panes.to_vec();
    points.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
    let mut windows: Vec<[f32; 4]> = Vec::new();
    for [x, _, z] in points {
        if let Some(b) = windows.last_mut()
            && x - b[2] < 96.
        {
            b[1] = b[1].min(z);
            b[2] = x;
            b[3] = b[3].max(z);
        } else {
            windows.push([x, z, x, z]);
        }
    }
    for b in &mut windows {
        let [l, t, r, d] = *b;
        *b = [0.5 * (l + r), 0.5 * (t + d), 0.5 * (r - l), 0.5 * (d - t)];
    }
    windows
}

fn distance2(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}
fn fixtures(w: &World, place: Place, room: &mut Interior) {
    let map = w.level_stem.rsplit(['/', '\\']).next().unwrap_or_default();
    let arch = place.architecture();
    fixtures::special(w, map, room);
    let lamps = &mut room.lamps;
    if place.convent() {
        // Retain the original day and night grades and wick clustering.
        for t in &w.things {
            let strength = match t.tmpl.as_str() {
                "candleflame" => 0.85,
                "flamemedium" | "flamelarge" => 1.35,
                _ => continue,
            };
            let [x, y, z] = t.position;
            if z < 0. {
                continue;
            }
            if let Some(l) = lamps
                .iter_mut()
                .find(|p| (x - p.at[0]).hypot(y - p.at[1]) < 68.)
            {
                l.power = (l.power + strength * 0.42).min(2.35);
                for (p, q) in l.at.iter_mut().zip([x, y, z]) {
                    *p += 0.36 * (q - *p)
                }
            } else {
                lamps.push(Lamp {
                    cone: None,
                    wick: true,
                    enclosed: false,
                    at: t.position,
                    power: strength,
                    radius: 141.42,
                    colour: [1., 0.39, 0.11],
                });
            }
        }
        return;
    }
    let lights = w
        .level
        .sectors
        .iter()
        .flat_map(|s| &s.lights)
        .filter(|l| l.range >= 112. && l.range < 3000.)
        .collect::<Vec<_>>();
    let district = matches!(arch, Place::District(_));
    if district {
        for t in &w.things {
            if matches!(t.tmpl.as_str(), "steam" | "activesteam") {
                room.plumes.push((Plume::Steam, t.position));
            }
            let Some(mut lamp) = fixtures::bulb(map, &t.tmpl, t.position) else {
                continue;
            };
            // Prefer a nearby, unblocked point from the level author. Do
            // not snap a ceiling light up into its own housing.
            if let Some(l) = lights
                .iter()
                .filter(|l| l.direction == [0.; 3] && l.position[2] <= lamp.at[2] + 28.)
                .min_by(|a, b| {
                    distance2(a.position, lamp.at).total_cmp(&distance2(b.position, lamp.at))
                })
                && distance2(l.position, lamp.at) < 70. * 70.
            {
                lamp.at = l.position;
            }
            if !lamps
                .iter()
                .any(|other| distance2(other.at, lamp.at) < 63. * 63.)
            {
                lamps.push(lamp);
            }
        }
    }
    for thing in &w.things {
        let mut at = thing.position;
        let (radius, power, colour, height) = match thing.tmpl.as_str() {
            "flamemedium" if arch == Place::Smithy => (480., 2.05, [1., 0.239, 0.043], 34.),
            "flamemedium" if arch == Place::Inn => (326., 1.60, AMBER, 34.),
            "greenflame" => (238., 1.14, VERDIGRIS, 22.),
            "blueflame" => (246., 1.15, [0.109, 0.66, 1.], 15.),
            "purpleflame" => (279., 1.21, [0.49, 0.141, 1.], 25.),
            "candleflame" if place == Place::Chamber => (505., 1.62, GOLD, 9.),
            "candleflame" => (173., 0.93, GOLD, 9.),
            "oillamp" => (208., 0.95, GOLD, 18.),
            "flamemedium" => (302., 1.31, AMBER, 42.),
            "flamelarge" => (384., 1.54, AMBER, 69.),
            "bonfire" => (498., 1.67, AMBER, 68.),
            "lantern1_off" | "lantern3_off" | "lanterngoldenlane_off"
                if place.prague_day() && place != Place::Bridge =>
            {
                (234., 0.79, [1., 0.337, 0.067], 1.)
            }
            "lantern1" | "lantern2" | "lantern3" | "lantern" => (332., 1.08, [1., 0.54, 0.215], 6.),
            "torch_skull1" | "torch_hand1" | "torch1" | "torch2" => (228., 0.74, GOLD, 34.),
            _ => continue,
        };
        at[2] += height;
        // A wall sconce's pivot is often inside the masonry. Use the authored
        // point just in front of it so the fixture won't shadow itself.
        if (thing.tmpl.starts_with("lantern") || thing.tmpl.starts_with("flame"))
            && !thing.tmpl.ends_with("_off")
            && let Some(l) = lights
                .iter()
                .min_by(|a, b| distance2(a.position, at).total_cmp(&distance2(b.position, at)))
            && distance2(l.position, at) < 76. * 76.
        {
            at = l.position;
        }
        let [x, y, z] = thing.position;
        match thing.tmpl.as_str() {
            "flamemedium" if arch == Place::Smithy => {
                // Two pivots sit in the same coal bed, 62 units under the lip.
                if let Some((_, v)) = room
                    .plumes
                    .iter_mut()
                    .find(|(kind, _)| *kind == Plume::Hearth)
                {
                    *v = [(v[0] + x) * 0.5, (v[1] + y) * 0.5, (v[2] + z + 62.) * 0.5];
                } else {
                    room.plumes.push((Plume::Hearth, [x, y, z + 62.]));
                }
                at[0] -= 60.;
                at[2] += 65.;
            }
            "bonfire" => room.plumes.push((Plume::Campfire, [x, y, z + 19.])),
            "greenflame" => room.plumes.push((Plume::Brazier, [x, y, z + 14.])),
            _ => {}
        }
        let mut lamp = Lamp {
            cone: None,
            wick: !thing.tmpl.starts_with("lantern") || thing.tmpl.ends_with("_off"),
            enclosed: thing.tmpl.starts_with("lantern") && thing.tmpl.ends_with("_off"),
            at,
            radius,
            colour,
            power,
        };
        if let Some(other) = lamps
            .iter_mut()
            .find(|v| v.colour == colour && distance2(v.at, at) < 52. * 52.)
        {
            lamp.power =
                (lamp.power.max(other.power) + 0.26 * lamp.power.min(other.power)).min(2.9);
            lamp.at = std::array::from_fn(|i| (at[i] + other.at[i]) * 0.5);
            lamp.radius = lamp.radius.max(other.radius);
            *other = lamp;
        } else {
            lamps.push(lamp);
        }
    }

    // The thin hot billet and candle pools light the tools and the subjects at
    // the work surfaces. Their shadows come from the same world geometry.
    match arch {
        // Warm reflected light from the dais in front of the count.
        _ if map == "v1_orsi" => lamps.push(Lamp {
            cone: None,
            wick: false,
            enclosed: false,
            at: [-1728., 733., 359.],
            radius: 382.,
            power: 1.75,
            colour: [1., 0.62, 0.35],
        }),
        Place::Smithy => lamps.push(Lamp {
            cone: None,
            wick: false,
            enclosed: false,
            at: [-214., -143., 85.],
            radius: 151.,
            power: 1.24,
            colour: [1., 0.35, 0.07],
        }),
        Place::Shop => lamps.push(Lamp {
            cone: None,
            wick: false,
            enclosed: false,
            at: [3., -83., 127.],
            radius: 207.,
            power: 1.14,
            colour: [0.98, 0.46, 0.20],
        }),
        _ => {}
    }
    // Areas without explicit flame templates still have material lights
    // in the level. Deduplicate their copies in neighbouring sectors.
    if place.cave()
        || matches!(
            arch,
            Place::District(_) | Place::Interior | Place::Moonlit | Place::Outdoors
        )
    {
        for l in &lights {
            let at = l.position;
            let peak = l.colour.iter().copied().fold(0., f32::max);
            if peak < 36.
                || l.intensity < 125.
                || l.range > 1100.
                || l.direction != [0.; 3]
                || lamps.iter().any(|a| distance2(at, a.at) < 132. * 132.)
            {
                continue;
            }
            if place.cave() && !district && l.colour[0] <= l.colour[2] * 1.12 {
                continue;
            }
            // The high service lamps have an authored point 42 units below
            // the cage, but their old radius ends just above the walkway.
            // Extend only those lit points, not every prop called "caged".
            let service = map.starts_with("n1_sew")
                && w.things
                    .iter()
                    .any(|t| t.tmpl == "lightcaged" && distance2(t.position, at) < 76. * 76.);
            let (radius, power, colour) = if service {
                let (reach, energy, tint) = match map {
                    "n1_sew2" => (1.72, 1.39, [0.65, 0.90, 0.80]),
                    "n1_sew3" => (1.91, 1.78, [0.63, 0.83, 1.00]),
                    "n1_sew4" => (1.67, 1.17, [0.89, 0.84, 0.56]),
                    _ => (1.72, 1.53, [0.98, 0.86, 0.45]),
                };
                (l.range.clamp(315., 470.) * reach, energy, tint)
            } else {
                let colour = l.colour.map(|v| (v / peak).clamp(0., 1.).powf(1.75));
                let power = (l.intensity / 480.).clamp(0.26, 0.77);
                if district {
                    (l.range.clamp(213., 524.) * 1.12, power * 1.13, colour)
                } else {
                    (l.range.clamp(194., 440.), power, colour)
                }
            };
            lamps.push(Lamp {
                cone: None,
                wick: false,
                enclosed: false,
                at,
                colour,
                radius,
                power,
            });
        }
    }
    // A type 1 spot contains two *cosines*. Point emitters and the global
    // directional sun also carry a direction field in some levels. Give
    // visible bulbs precedence and collapse duplicate sector references.
    if district || place == Place::Chamber {
        for l in lights {
            if l.light_type != 1
                || l.range > 1280.
                || l.intensity < 110.
                || !l.direction.iter().all(|v| v.is_finite())
            {
                continue;
            }
            let at = l.position;
            let peak = l.colour.iter().copied().fold(0., f32::max);
            let len = l.direction.iter().map(|x| x * x).sum::<f32>().sqrt();
            if peak < 36.
                || len < 0.5
                || !l.inner_cos.is_finite()
                || !l.outer_cos.is_finite()
                || lamps.iter().any(|a| distance2(at, a.at) < 82. * 82.)
            {
                continue;
            }
            let outer = l.outer_cos.clamp(-1., 0.985);
            let cone = Cone {
                direction: l.direction.map(|c| c / len),
                outer_cos: outer,
                inner_cos: l.inner_cos.clamp(outer + 0.012, 1.),
                spill: 0.035,
                gain: 1.47,
            };
            lamps.push(Lamp {
                cone: Some(cone),
                at,
                radius: (l.range * 1.33).clamp(210., 925.),
                colour: l.colour.map(|v| (v / peak).clamp(0., 1.).powf(1.58)),
                power: (l.intensity / 410.).clamp(0.39, 1.15),
                wick: false,
                enclosed: false,
            });
        }
    }
    fixtures::finish(w, map, room);
}

/// The room the lighting works with, and the light painted on its walls.
/// `shining` is everything in the level that gives off light and `paint` the mean colour of its materials.
/// Both may be left empty where only the walls count.
pub(crate) fn geometry(
    w: &World,
    place: Place,
    shining: &[Shining],
    paint: &[Option<Point>],
) -> (Arc<Interior>, Painted) {
    let l = &w.level;
    let [a, b, c, x, y, z] = l
        .vertex_bbox()
        .unwrap_or([-512., -512., -96., 512., 512., 512.]);
    let bounds = if place.convent() {
        [[-307., -553., -10.], [1180., 305., 480.]]
    } else {
        [[a - 8., b - 8., c - 8.], [x + 8., y + 8., z + 8.]]
    };
    let snow = matches!(place, Place::District(d) if d.snow())
        || place == Place::Moonlit
            && w.level_stem
                .rsplit(['/', '\\'])
                .next()
                .is_some_and(|s| s.starts_with("v1_"));
    let stem = w.level_stem.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut room = Interior {
        style: looks::find(stem),
        snow,
        bounds,
        source: place.source(),
        palette: place.palette(c),
        fill: match place {
            Place::District(d) => d.fill(),
            Place::Chamber => 0.045,
            _ => 0.,
        },
        damp: place.damp(),
        streets: if place.damp() || snow {
            vec![[i16::MIN; 4]; STREET * STREET]
        } else if place.prague_day() {
            vec![[i16::MIN, 0, i16::MIN, i16::MIN]; STREET * STREET]
        } else {
            Vec::new()
        },
        plane: [0., 0., 0., (y - b + 16.).max(1.)],
        extent: [1., 1.],
        terrain: if place.cave()
            || place.outdoor()
            || matches!(place, Place::Interior | Place::District(_))
        {
            vec![[i16::MIN; 4]; TERRAIN * TERRAIN]
        } else {
            Vec::new()
        },
        ..Interior::default()
    };
    let mut panes = vec![];
    let mut solid = vec![];
    let materials = l
        .materials
        .iter()
        .map(|m| {
            let text = String::from_utf8_lossy(m);
            text.rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase()
        })
        .collect::<Vec<_>>();
    for s in &l.sectors {
        let mut first = 0;
        let groups = s
            .groups
            .iter()
            .flat_map(|g| std::iter::repeat_n(g, g.surface_count as usize));
        for (face, g) in s.surfaces.iter().zip(groups) {
            let end = first + face.vertex_count as usize;
            let vs = &s.surface_vertices[first..end];
            first = end;
            let Some(mat) = materials.get(g.material as usize) else {
                continue;
            };
            let point = |i: usize| s.vertices[vs[i].vertex as usize];
            let water = water_material(mat);
            let slope = s.planes[face.plane as usize].normal[2];
            if (room.damp && water && slope.abs() > 0.99)
                || (place.prague_day() && mat == "judithwater")
            {
                for k in 2..vs.len() {
                    street(
                        &mut room.streets,
                        bounds,
                        [point(0), point(k - 1), point(k)],
                        0,
                        true,
                    );
                }
            }
            if vs.len() < 3
                || water
                || matches!(mat.as_str(), "lightvolume" | "cobwebs" | "hangingmoss")
            {
                continue;
            }
            if place.convent() && point(0)[2] < -50. {
                continue;
            }
            let glass = place.glass(mat, g.flags);
            if glass {
                // Anezka's north opening is the only upright sky portal.
                if place == Place::Chamber
                    && !(0..vs.len()).all(|i| (point(i)[1] - 800.).abs() < 0.1)
                {
                    continue;
                }
                if place.convent() && !(0..vs.len()).all(|i| (point(i)[1] - 304.).abs() < 0.1) {
                    continue;
                }
                if room.source == Source::Roof
                    && (s.planes[face.plane as usize].normal[2] > -0.98 || point(0)[2] < z - 96.)
                {
                    continue;
                }
            } else if g.flags & (0x200 | 0x0800_0000) != 0 {
                continue;
            }
            let floor = !room.terrain.is_empty() && slope > 0.54;
            let damp = floor
                && if snow {
                    mat.starts_with("snow")
                        || mat.starts_with("erfloor")
                        || mat.starts_with("floor0") && mat.ends_with("_v")
                } else {
                    room.damp && hard_floor(mat)
                };
            let kind = if floor && place.prague_day() {
                match (place, surface(mat)) {
                    // The lane over the market square is worn by carts.
                    (Place::OldTown, 1) => 6,
                    (_, kind) => kind,
                }
            } else {
                0
            };
            for k in 2..vs.len() {
                let tri = [point(0), point(k - 1), point(k)];
                if glass {
                    panes.extend(tri)
                } else {
                    solid.extend(tri);
                    if floor {
                        ground(&mut room.terrain, bounds, tri);
                    }
                    if damp {
                        damp_surface(&mut room.streets, bounds, tri);
                    } else if place.prague_day() && slope > 0.01 {
                        street(&mut room.streets, bounds, tri, kind, false);
                    }
                }
            }
        }
    }
    if room.damp {
        let mut areas = std::collections::BTreeMap::new();
        for cell in &room.streets {
            if cell[3] != i16::MIN {
                *areas.entry(cell[3]).or_insert(0_u32) += 1;
            }
        }
        let mut levels: Vec<_> = areas.into_iter().collect();
        levels.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
        room.water = levels.into_iter().map(|(z, _)| z).take(8).collect();
    }
    if place.convent() {
        room.plane = [304., -24., 288., 960.];
        room.extent = [1024., 160.];
        room.windows = window_bounds(&panes);
    } else if !panes.is_empty() {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for &v in &panes {
            let p = room.source.from_wall(v);
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let depth = match room.source {
            Source::West => x - a,
            Source::Roof => z - c,
            _ => y - b,
        };
        room.plane = [min[1], min[0] - 4., max[2] + 4., depth + 24.];
        room.extent = [max[0] - min[0] + 8., max[2] - min[2] + 8.];
        if room.source != Source::Roof {
            room.windows = glass_bounds(&panes, room.source);
        }
    } else if room.source != Source::Sun {
        room.source = Source::Enclosed;
    }
    room.aperture_vertices = panes.len() as u32;
    panes.extend(solid);
    room.triangles = panes;
    fixtures(w, place, &mut room);
    if place == Place::OldTown {
        // Centres of the brick chimney caps above the market and the
        // houses flanking the clock tower. No local fire light or sparks.
        for p in [
            [2072., 1181., 664.],
            [2240., 871., 664.],
            [887., 1896., 328.],
            [2064., 2203., 392.],
        ] {
            room.plumes.push((Plume::Chimney, p));
        }
    }
    let painted = Painted::new(w);
    room.homes = windows::homes(w, &room, &painted.walls);
    room.lights = gather::lights(w, &room, shining, &painted, paint);
    log::debug!(
        "Atmosphere {place:?} {:?} has {} triangles, {} panes, {} lights",
        room.source,
        room.triangles.len() / 3,
        room.aperture_vertices / 3,
        room.lamps.len()
    );
    (Arc::new(room), painted)
}

/// Collect the deformed polygons of the current frame. The level mesh is
/// reused across frames, while moving actors and props cast current poses.
pub(crate) fn apply(
    frame: &mut SceneFrame,
    room: &Arc<Interior>,
    place: Place,
    settings: Look,
    held: Option<Lamp>,
    occlusion: f32,
) {
    if !frame.world || !settings.enabled {
        return;
    }
    let mut actors = Vec::new();
    let mut figures: Vec<(usize, std::ops::Range<usize>, f32)> = Vec::new();
    let contacts = room.style.dressed() && occlusion > 0.;
    let cast =
        room.has_sun() || !room.lamps.is_empty() || !room.lights.is_empty() || held.is_some();
    if cast || contacts {
        for group in &frame.draws {
            let Some(thing) = group.thing else { continue };
            if group.class != Class::Model || (!cast && !group.look.figure) {
                continue;
            }
            let start = actors.len();
            for face in frame.arena.polygons(group.polygons) {
                for i in 2..face.len() {
                    actors.extend([0, i - 1, i].map(|j| face[j].pos.map(|a| a as f32)));
                }
            }
            // A figure can have separate draw groups for its clothes and head.
            if contacts && group.look.figure && start < actors.len() {
                if let Some((id, range, _)) = figures.last_mut()
                    && *id == thing
                    && range.end == start
                {
                    range.end = actors.len();
                } else {
                    figures.push((thing, start..actors.len(), group.look.pass_alpha()));
                }
            }
        }
    }
    let contacts = figures
        .into_iter()
        .filter_map(|(_, range, opacity)| {
            render::movers::Footprint::from_pose(&actors[range], opacity)
        })
        .collect();
    frame.atmosphere = Some(Frame {
        room: room.clone(),
        actors,
        contacts,
        moving_flame: held,
        sight: frame.sight.actor,
        horizon: frame.horizon,
        calm: frame.calm,
        carried: [None; 4],
        event_light: None,
        moving: Vec::new(),
        veils: Vec::new(),
        night: place.night(),
        dust: settings.dust,
        time: (frame.real_ms as f32) * 0.001,
        bearing: settings.bearing as f32,
        elevation: settings.elevation as f32,
        intensity: settings.power as f32 * 0.01,
        warmth: settings.warmth as f32 * 0.01,
        softness: settings.soft as f32 * 0.1,
        density: settings.fog as f32 * 0.01,
        shafts: settings.beams as f32 * 0.01,
        low_mist: settings.floor as f32 * 0.01,
        fire: settings.flames as f32 * 0.01,
        exposure: settings.exposure as f32 * 0.01,
        turned: settings.turned(place),
        air_turned: settings.air_turned(place),
        cloud_cover: settings.cloud_cover as f32 * 0.01,
        wetness: settings.wetness as f32 * 0.01,
        occlusion,
        quality: settings.quality,
        finish: Default::default(),
        weather: Default::default(),
        focus: frame.focus,
    });
}

/// Interactive play outside the tactical campaign uses the same scene builder.
pub(crate) struct Environment {
    pub place: Place,
    pub room: Arc<Interior>,
    pub level: String,
    pub scene: Option<String>,
}
impl Environment {
    /// `shining` has everything in the level that gives off light and `paint` the mean colour of its materials.
    pub fn from_world(w: &World, shining: &[Shining], paint: &[Option<Point>]) -> Self {
        let place = Place::at(w);
        let (room, painted) = geometry(w, place, shining, paint);
        throw_light(&room, painted, paint, place);
        Self {
            place,
            room,
            level: w.level_stem.clone(),
            scene: w.scene_stem.clone(),
        }
    }
    pub fn draw(&self, frame: &mut SceneFrame) {
        let look = Look::for_place(self.place);
        apply(frame, &self.room, self.place, look, None, 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::world::Install;

    #[test]
    fn height_grid_keeps_separate_passages_and_interpolates_slopes() {
        let bounds = [[0.; 3], [TERRAIN as f32, TERRAIN as f32, 500.]];
        let mut grid = vec![[i16::MIN; 4]; TERRAIN * TERRAIN];
        for z in [410., -180., 28., 26., 180.] {
            ground(
                &mut grid,
                bounds,
                [[0., 0., z], [100., 0., z + 100.], [0., 100., z]],
            );
        }
        let sample = grid[10 * TERRAIN + 15];
        assert_eq!(sample, [426, 196, 44, -165]);
        assert_eq!(grid[110 * TERRAIN + 15], [i16::MIN; 4]);
        // A degenerate face cannot change a floor height.
        ground(&mut grid, bounds, [[15., 10., 0.]; 3]);
        assert_eq!(grid[10 * TERRAIN + 15], sample);
    }

    #[test]
    fn distinct_locations_keep_their_own_controls() {
        let mut maps = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        for d in districts::PLACES {
            assert!(maps.insert(d.map), "Duplicate level {}", d.map);
            assert!(keys.insert(d.name), "Shared F7 key {}", d.name);
            let p = Place::District(d);
            assert_eq!(Place::by_name(d.name), Some(p));
            let look = Look::for_place(p);
            assert!((0..=100).contains(&look.wetness));
            assert_eq!(p.outdoor(), p.source() == Source::Sun);
            assert!(!d.snow() || p.outdoor());
        }
        assert_eq!(maps.len(), 93);
    }

    #[test]
    fn sliders_turn_the_air_up_and_down_from_what_a_place_has() {
        for d in districts::PLACES {
            let p = Place::District(d);
            let mut look = Look::for_place(p);
            assert_eq!(look.air_turned(p), [1.; 3], "{}", d.name);
            look.fog *= 2;
            look.beams = 0;
            look.floor *= 3;
            assert_eq!(look.air_turned(p), [2., 0., 3.], "{}", d.name);
        }
    }

    #[test]
    fn only_powered_service_lights_emit_and_do_not_flicker() {
        for base in [
            "lightcaged",
            "lighthallide",
            "lightfloodlight",
            "lightfluorescent",
        ] {
            assert!(fixtures::bulb("n1_sew1", base, [0.; 3]).is_none());
            let lit = fixtures::bulb("n1_sew1", &format!("{base}_lit"), [0.; 3]).unwrap();
            assert!(!lit.wick && lit.at[2] < 0.);
        }
        let tube = fixtures::bulb("n1_sew1", "lightfluorescent_lit", [0.; 3]).unwrap();
        assert!(tube.colour[1] > tube.colour[0]);
    }

    #[test]
    #[ignore = "Load every installed map in VTM_DATA"]
    fn installed_levels() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let files = install.res.list(&install.fs, b"Levels", b"nil");
        let scenes = install.res.list(&install.fs, b"Scenes", b"nsd");
        assert!(!files.is_empty());
        let mut campaign = std::collections::BTreeSet::new();
        let mut failed = Vec::new();
        for level in &files {
            let name = String::from_utf8_lossy(level).to_ascii_lowercase();
            let stem = name
                .trim_end_matches(".nil")
                .split_once('_')
                .map_or("", |(_, s)| s);
            let scene = scenes
                .iter()
                .filter(|n| n.starts_with(format!("{stem}_").as_bytes()))
                .min();
            let w = match install.developer_start(level, scene.map(Vec::as_slice), 0) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("Failed {name} {e:?}");
                    failed.push(name);
                    continue;
                }
            };
            let p = Place::at(&w);
            let (r, _) = geometry(&w, p, &[], &[]);
            assert_eq!(r.source, p.source(), "Missing opening on {name}");
            assert!(r.triangles.len().is_multiple_of(3));
            assert!(r.triangles.len() >= r.aperture_vertices as usize);
            assert!(r.terrain.is_empty() || r.terrain.len() == TERRAIN * TERRAIN);
            if !matches!(p, Place::Outdoors | Place::Moonlit | Place::Interior) {
                assert!(!r.lamps.is_empty(), "Missing fixtures on {name}");
            }
            if let Some(kind) = match p {
                Place::Smithy => Some(Plume::Hearth),
                Place::Shop => Some(Plume::Brazier),
                Place::EastGate => Some(Plume::Campfire),
                _ => None,
            } {
                assert!(
                    r.plumes.iter().any(|(k, _)| *k == kind),
                    "{name} lacks {kind:?}"
                );
            }
            println!(
                "Map {name} {} {:?} panes {} fixtures {} terrain {} triangles {} sky {} floor {:?} sun {} scene {:?}",
                p.name(),
                r.source,
                r.aperture_vertices / 3,
                r.lamps.len(),
                r.terrain.iter().filter(|v| v[0] != i16::MIN).count(),
                r.triangles.len() / 3,
                w.level
                    .sectors
                    .iter()
                    .flat_map(|s| &s.groups)
                    .filter(|g| g.flags & 0x200 != 0)
                    .count(),
                w.level.ambient_floor,
                w.level.has_level_light,
                w.scene_stem
            );
            assert!(r.bounds.iter().flatten().all(|v| v.is_finite()));
            assert!(
                r.lamps
                    .iter()
                    .all(|l| l.power > 0. && l.radius > 0. && l.at.iter().all(|v| v.is_finite()))
            );
            assert!(r.triangles.iter().flatten().all(|v| v.is_finite()));
            if !matches!(p, Place::Outdoors | Place::Moonlit | Place::Interior) {
                assert!(campaign.insert(p.name()), "Shared settings for {name}");
            }
            for light in &r.lamps {
                if let Some(cone) = light.cone {
                    assert!(cone.inner_cos > cone.outer_cos && cone.inner_cos <= 1.);
                    let len = cone.direction.iter().map(|x| x * x).sum::<f32>();
                    assert!((len - 1.).abs() < 0.001);
                    assert!(!light.wick);
                }
            }
            if matches!(name.as_str(), "v1_ste3.nil" | "n1_devn.nil") {
                assert!(r.lamps.iter().any(|l| l.cone.is_some()));
            }
            if r.damp {
                assert!(
                    r.streets
                        .iter()
                        .any(|cell| cell.iter().any(|&v| v != i16::MIN)),
                    "No wet surface on {name}"
                );
            }
            if r.snow {
                assert!(
                    r.streets.iter().any(|cell| cell[0] != i16::MIN),
                    "No snow surface on {name}"
                );
            }
            if p == Place::Chamber {
                assert_eq!(r.source, Source::Window);
                assert_eq!(r.plane[0], 800.);
                assert!(!r.windows.is_empty());
            }
            if name.starts_with("n1_sew") {
                assert!(p.enclosed() && !r.has_sun());
                assert!(r.damp && !r.water.is_empty());
                assert!(r.streets.iter().any(|cell| cell[3] != i16::MIN));
                if name == "n1_sew3.nil" {
                    assert!(r.water.len() > 4);
                }
                assert!(
                    r.lamps
                        .iter()
                        .any(|l| !l.wick && l.colour[1] > l.colour[0] * 1.3)
                );
                let vents = w.things.iter().filter(|t| t.tmpl == "steam").count();
                assert_eq!(
                    vents,
                    r.plumes.iter().filter(|(k, _)| *k == Plume::Steam).count()
                );
            }
        }
        println!(
            "Inspected {} installed levels with {} campaign profiles",
            files.len(),
            campaign.len()
        );
        assert_eq!(campaign.len(), 112);
        assert!(failed.is_empty(), "{failed:?}");
    }
}
