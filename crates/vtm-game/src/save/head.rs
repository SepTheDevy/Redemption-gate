//! The head of a world file: the sector records, the
//! place tables, the volumes and the two scene parts, all built from the location's level and scene files and the
//! region things of its world.
//!
//! * Sectors: one record per level sector, in sector order: the flag word (the level sector's flags plus bit 1
//!   when one of its groups has group flag 0x8000, `nil` §6.1, or the word as scripts changed it), the sector id
//!   (location index × 65,536 + sector index), the level sector's plane count and the ids of the region things whose
//!   scene region-sector list names the sector, ascending, at most 32.
//! * Places: the level scene file's entrance places and the location scene file's conversation places, each as
//!   it stands in its file.
//! * Volumes: the level scene file's interest points in file order, the four words group, 0, the reserved real,
//!   0.
//! * Scenes: the level scene part always (when the level has a scene file), the location scene part whenever
//!   the location has a scene file; scene id 0 in both, so the location scene's things refer to it with 0.

use vtm_formats::save::{
    Matrix, Name32, Place, SCENE_LEVEL, SCENE_NONE, SceneRecord, SectorRecord, ThingRecord, Volume,
    thing_type,
};
use vtm_formats::world::{nil, nsd};

/// The scene id written for both scene records and given to the location scene's things as their scene reference.
pub const SCENE_ID: u32 = 0;
/// The sector flag bit scripts see for a sector with a reflective group.
pub const SECTOR_REFLECTIVE: u32 = 0x2;
/// The group flag of a reflective group.
pub const GROUP_REFLECTIVE: u32 = 0x8000;
/// Most region things in a sector's list.
pub const SECTOR_REGIONS_MAX: usize = 32;
/// Thing ids per location in the sector id.
pub const SECTOR_ID_STRIDE: u32 = 65_536;

/// The flag word of a level sector as scripts see it: the file's flags, plus bit 1 when one of the
/// sector's groups has group flag 0x8000.
pub fn level_sector_flags(s: &nil::Sector) -> u32 {
    let reflective = s.groups.iter().any(|g| g.flags & GROUP_REFLECTIVE != 0);
    s.flags | if reflective { SECTOR_REFLECTIVE } else { 0 }
}

/// A scene file of the location as the head needs it: the file name as the location names it and the parsed file.
#[derive(Clone, Copy)]
pub struct SceneFile<'a> {
    pub name: &'a [u8],
    pub scene: &'a nsd::Scene,
}

/// The name a location's level scene file is written with (save §6.5; O: `P1_CNVT.NSD`, `l1_havn.NSD` in the
/// goldens): the level name's stem as given and the extension `NSD`.
pub fn level_scene_name(level: &[u8]) -> Vec<u8> {
    let last = level
        .rsplit(|&b| b == b'/' || b == b'\\')
        .next()
        .unwrap_or(level);
    let stem = match last.iter().rposition(|&b| b == b'.') {
        Some(i) => &last[..i],
        None => last,
    };
    let mut v = stem.to_vec();
    v.extend_from_slice(b".NSD");
    v
}

/// The scene file name without its extension.
fn stem(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b'.') {
        Some(i) => &name[..i],
        None => name,
    }
}

/// A name without its extension (the scene record's music and ambient, save §6.5; `nsd` §8: the game strips
/// the extension).
fn without_extension(name: &[u8]) -> Vec<u8> {
    stem(name).to_vec()
}

/// The scene record of a scene file: its thing count, scene id 0, the file name, the short and long
/// names `<stem>S` / `<stem>L` for the location scene (for the level scene unspecified bytes, written as zeros), and
/// the trailer's settings. Rev 13: the values the scene took from its own file, never the settings in
/// force: after a scene replacement without a location start the new scene file's,
/// although the old scene's fog and far clip stay in force until the next scene begin (audit m8-audit8-2 note 2).
pub fn scene_record(f: SceneFile<'_>, location: bool) -> SceneRecord {
    let t = &f.scene.trailer;
    let named = |suffix: u8| {
        if location {
            let mut v = stem(f.name).to_vec();
            v.push(suffix);
            Name32::new(v)
        } else {
            Name32::default()
        }
    };
    SceneRecord {
        thing_count: f.scene.things.len() as u32,
        word_a: 0,
        scene_id: SCENE_ID,
        file: Name32::new(f.name),
        short_name: named(b'S'),
        long_name: named(b'L'),
        fog_mode: t.fog_mode,
        fog_colour: t.fog_colour,
        fog_near: t.fog_near,
        fog_far: t.fog_far,
        far_clip: t.far_clip,
        word_b: 0,
        room_type: t.room_type,
        sky_model: Name32::new(&t.sky_model),
        sky_animation: Name32::new(&t.sky_anim),
        templates: f.scene.template_files.iter().map(Name32::new).collect(),
        word_c: 0,
        music: Name32::new(without_extension(&t.music)),
        music_volume: t.music_volume,
        ambient: Name32::new(without_extension(&t.ambient)),
        ambient_volume: t.ambient_volume,
    }
}

fn matrix(rotation: &[f32; 9], position: [f32; 3]) -> Matrix {
    Matrix {
        axes: [
            [rotation[0], rotation[1], rotation[2]],
            [rotation[3], rotation[4], rotation[5]],
            [rotation[6], rotation[7], rotation[8]],
        ],
        pos: position,
    }
}

/// The places of a scene file's table as world-file records.
pub fn places(table: &[nsd::Place]) -> Vec<Place> {
    table
        .iter()
        .map(|p| Place {
            sector: p.sector as i32,
            pose: matrix(&p.rotation, p.position),
            number: p.key as u32,
            word: p.order,
        })
        .collect()
}

/// The interest points of a scene file as world-file volumes: sector, rotation and position,
/// then the record's words at 56, 4, 60, 64 (group, the reserved 0, the reserved real, the reserved 0).
pub fn volumes(points: &[nsd::InterestPoint]) -> Vec<Volume> {
    points
        .iter()
        .map(|p| Volume {
            sector: p.sector as i32,
            pose: matrix(&p.rotation, p.position),
            words: [p.group as u32, 0, p.reserved.to_bits(), 0],
        })
        .collect()
}

/// A region thing of the world as the sector records need it: its thing id, and the region-sector list of its scene
/// record; `None` for a spawned region, which is in no list.
#[derive(Clone, Copy, Debug)]
pub struct RegionThing<'a> {
    pub id: u32,
    pub sectors: Option<&'a [u32]>,
}

/// The sector records of a location. `flags(i)` is the flag word of sector `i` as scripts
/// changed it, `None` when unchanged (the level sector's word, [`level_sector_flags`]).
pub fn sector_records(
    location: u32,
    level: &nil::Level,
    regions: &[RegionThing<'_>],
    flags: &dyn Fn(usize) -> Option<u32>,
) -> Vec<SectorRecord> {
    level
        .sectors
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut ids: Vec<u32> = regions
                .iter()
                .filter(|r| r.sectors.is_some_and(|l| l.contains(&(i as u32))))
                .map(|r| r.id)
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids.truncate(SECTOR_REGIONS_MAX);
            SectorRecord {
                flags: flags(i).unwrap_or_else(|| level_sector_flags(s)),
                index: location
                    .wrapping_mul(SECTOR_ID_STRIDE)
                    .wrapping_add(i as u32),
                second: s.planes.len() as u16,
                regions: ids,
            }
        })
        .collect()
}

/// The head of a world file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub sectors: Vec<SectorRecord>,
    pub entrances: Vec<Place>,
    pub conversation_places: Vec<Place>,
    pub volumes: Vec<Volume>,
    pub level_scene: Option<SceneRecord>,
    pub location_scene: Option<SceneRecord>,
}

/// The head of the world file of location `location`.
pub fn world_head(
    location: u32,
    level: &nil::Level,
    level_scene: Option<SceneFile<'_>>,
    location_scene: Option<SceneFile<'_>>,
    regions: &[RegionThing<'_>],
    flags: &dyn Fn(usize) -> Option<u32>,
) -> Head {
    Head {
        sectors: sector_records(location, level, regions, flags),
        entrances: level_scene.map_or_else(Vec::new, |f| places(&f.scene.entrance_places)),
        conversation_places: location_scene
            .map_or_else(Vec::new, |f| places(&f.scene.conversation_places)),
        volumes: level_scene.map_or_else(Vec::new, |f| volumes(&f.scene.interest_points)),
        level_scene: level_scene.map(|f| scene_record(f, false)),
        location_scene: location_scene.map(|f| scene_record(f, true)),
    }
}

/// The head of a world file of location `location` holding the records `things`, from the
/// location's level and scene files: each region record's sector list is the region-sector list of its scene record
/// (scene reference −2 the level scene, any other value but −1 the location scene, §4.1; a spawned region is in no
/// list). `flags(i)` as in [`sector_records`].
pub fn file_head(
    location: u32,
    level: &nil::Level,
    level_scene: Option<SceneFile<'_>>,
    location_scene: Option<SceneFile<'_>>,
    things: &[ThingRecord],
    flags: &dyn Fn(usize) -> Option<u32>,
) -> Head {
    let scene_of = |scene_ref: i32| match scene_ref {
        SCENE_NONE => None,
        SCENE_LEVEL => level_scene.map(|f| f.scene),
        _ => location_scene.map(|f| f.scene),
    };
    let regions: Vec<RegionThing<'_>> = things
        .iter()
        .filter(|t| t.thing_type == thing_type::REGION)
        .map(|t| RegionThing {
            id: t.id,
            sectors: scene_of(t.scene_ref)
                .and_then(|s| s.things.get(usize::try_from(t.scene_index).ok()?))
                .map(|r| r.region_sectors.as_slice()),
        })
        .collect();
    world_head(
        location,
        level,
        level_scene,
        location_scene,
        &regions,
        flags,
    )
}
