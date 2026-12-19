//! The repair of world files the engine wrote before `save` rev 10 (`save repair`, an
//! engine extension, not original behaviour): when a slot is written, every world file of the current save folder
//! that does not meet the head rules of save §7.1 (rules 1 and 2 and the head parts of §6.2–§6.5) gets the head
//! built from its location's level and scene files, its thing records and the other parts kept as they are; a dead
//! actor whose record holds no overlay animation gets the death clip its motion set gives. A file that
//! needs neither is copied byte for byte.
//!
//! [`repair_world`] works on a parsed file with the location's files at hand; [`InstallRepair`] is the
//! [`WorldRepair`] of a slot write: it reads each file's location from the main file's chronicle section and the level,
//! scene, template and motion-set files from the install, and never changes the install's tables.

use vtm_formats::save::{
    ChronicleSection, Model, Name32, SCENE_LEVEL, SCENE_NONE, SceneRecord, ThingRecord, WorldFile,
};
use vtm_formats::world::nsd;

use super::accept::{AF_DEAD, head_rules};
use super::head::{self, Head, SCENE_ID, SECTOR_ID_STRIDE, SceneFile};
use super::model::model_part;
use super::scene::{SavedScene, saved_scene, scene_templates};
use super::write::WorldRepair;
use crate::anim::clip::load_motion_set;
use crate::anim::save::death_action;
use crate::world::load::LocationFiles;
use crate::world::{Install, Key, Origin, Thing};

/// What a repair changed in a world file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repaired {
    /// The head was rebuilt (the file broke a head rule).
    pub head: bool,
    /// Dead actors given their death clip.
    pub corpses: usize,
    /// Dead actors without an overlay animation for which no death clip was found (left as they are).
    pub corpses_left: usize,
}

impl Repaired {
    /// Whether the file changed.
    pub fn changed(&self) -> bool {
        self.head || self.corpses > 0
    }
}

/// The flag word of sector `i` as the file holds it: the word of the file's record for that sector, found under its
/// sector id location × 65,536 + i (`save repair` §2 item 2: "under its sector id", wherever the record stands in
/// the file), `None` without one. A rebuilt head keeps a word a script changed.
pub fn file_sector_flags(file: &WorldFile, location: u32, i: usize) -> Option<u32> {
    let id = location
        .wrapping_mul(SECTOR_ID_STRIDE)
        .wrapping_add(i as u32);
    file.sectors.iter().find(|r| r.index == id).map(|r| r.flags)
}

/// Whether a world file meets every head rule for the head `want` (save §7.1 rules 1 and 2, §6.2–§6.5 byte for
/// byte, both scene ids 0 and every scene reference −2, −1 or 0).
pub fn head_ok(file: &WorldFile, want: &Head) -> bool {
    head_rules(file, want).all()
}

/// A scene record of the file kept with scene id 0, or the built one (`save repair` §2: the file's own record holds
/// the scene's settings as in effect when it was written).
fn scene_part(own: Option<SceneRecord>, built: Option<SceneRecord>) -> Option<SceneRecord> {
    match (own, built) {
        (Some(mut s), Some(_)) => {
            s.scene_id = SCENE_ID;
            Some(s)
        }
        (_, b) => b,
    }
}

/// Every record of `r` and the records nested in it.
fn each_record(r: &mut ThingRecord, f: &mut dyn FnMut(&mut ThingRecord)) {
    f(r);
    if let Some(a) = r.actor_mut() {
        let inv = &mut a.inventory;
        for n in inv.items.iter_mut().chain(
            [&mut inv.held, &mut inv.unarmed, &mut inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref_mut()),
        ) {
            each_record(n, f);
        }
    }
}

/// Gives a world file the head `want`: the sector records (each keeping the file's flag word
/// for its sector when it has one), the place tables and volumes as built, the scene parts present as the location's
/// files require (a record the file already holds is kept, with scene id 0), and every scene reference other than −1
/// and −2 set to 0, the location scene's id.
pub fn apply_head(file: &mut WorldFile, want: Head) {
    file.sectors = want.sectors;
    file.entrances = want.entrances;
    file.conversation_places = want.conversation_places;
    file.volumes = want.volumes;
    file.level_scene = scene_part(file.level_scene.take(), want.level_scene);
    file.location_scene = scene_part(file.location_scene.take(), want.location_scene);
    for t in &mut file.things {
        each_record(t, &mut |r| {
            if r.scene_ref != SCENE_NONE && r.scene_ref != SCENE_LEVEL {
                r.scene_ref = SCENE_ID as i32;
            }
        });
    }
}

/// Whether a record is a dead actor without an overlay animation.
pub fn dead_without_clip(r: &ThingRecord) -> bool {
    let dead = r.actor().is_some_and(|a| a.flags & AF_DEAD != 0);
    let overlay = matches!(
        &r.model,
        Model::Named {
            overlay: Some(_),
            ..
        }
    );
    dead && !overlay
}

/// The model part of a dead actor's record with the overlay `overlay`: a named model keeps its
/// fields and takes the overlay; any other model part becomes the part a save writes for the thing `t` (kind 2 with
/// its model name, save §4.1).
pub fn with_overlay(
    model: &Model,
    t: Option<&Thing>,
    rec: Option<&nsd::Thing>,
    scene_file: Option<&[u8]>,
    overlay: (Name32, u32),
) -> Option<Model> {
    match model {
        Model::Named {
            flags, lod, name, ..
        } => Some(Model::Named {
            flags: *flags,
            lod: lod.clone(),
            name: *name,
            overlay: Some(overlay),
        }),
        _ => {
            let m = model_part(t?, rec, scene_file, Some(overlay));
            matches!(m, Model::Named { .. }).then_some(m)
        }
    }
}

/// Repairs a parsed world file of location `location`: the head `want` when the file breaks a
/// head rule, and the model part of every dead actor (top-level record) without an overlay animation for which
/// `corpse` gives one. Returns what changed.
pub fn repair_world(
    file: &mut WorldFile,
    want: Head,
    corpse: &mut dyn FnMut(&ThingRecord) -> Option<Model>,
) -> Repaired {
    let mut out = Repaired::default();
    if !head_ok(file, &want) {
        apply_head(file, want);
        out.head = true;
    }
    for r in &mut file.things {
        if !dead_without_clip(r) {
            continue;
        }
        match corpse(r) {
            Some(m) => {
                r.model = m;
                out.corpses += 1;
            }
            None => out.corpses_left += 1,
        }
    }
    out
}

/// One repaired file of a slot write, for the log and the tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepairLog {
    pub location: u32,
    pub repaired: Repaired,
}

/// The repair of a slot write from the install: the location of world file `i` is the chronicle
/// section's location `i` (level, and the location scene the file was saved under, `save repair` §5: the one its
/// own scene record names, else the section's when its records fit that scene).
pub struct InstallRepair<'a> {
    pub install: &'a Install,
    pub chronicle: &'a ChronicleSection,
    /// The files repaired so far.
    pub log: Vec<RepairLog>,
    /// The locations whose files were copied as they are because their location-scene records are not of the
    /// section's scene.
    pub foreign: Vec<u32>,
}

impl<'a> InstallRepair<'a> {
    pub fn new(install: &'a Install, chronicle: &'a ChronicleSection) -> InstallRepair<'a> {
        InstallRepair {
            install,
            chronicle,
            log: Vec::new(),
            foreign: Vec::new(),
        }
    }

    /// The thing a dead actor's record stands for: its scene record's thing (scene reference −2 the level scene, any
    /// other value but −1 the location scene), else a thing of its template.
    fn thing_of(&self, files: &LocationFiles, r: &ThingRecord) -> Option<Thing> {
        let sectors = files.level.sectors.len();
        let scene = scene_record(files, r);
        scene
            .and_then(|rec| {
                let origin = if r.scene_ref == SCENE_LEVEL {
                    Origin::LevelScene
                } else {
                    Origin::LocationScene
                };
                let key = Key::Scene {
                    stem: String::new(),
                    index: r.scene_index.max(0) as u32,
                    instance: 1,
                };
                self.install.scene_thing(rec, key, origin, sectors)
            })
            .or_else(|| {
                let tmpl = r.template.text().to_ascii_lowercase();
                self.install
                    .template_thing(
                        &tmpl,
                        Key::Spawn {
                            template: String::from_utf8_lossy(&tmpl).into_owned(),
                            ordinal: 0,
                        },
                        Origin::Spawned,
                        &[],
                    )
                    .map(|(t, _)| t)
            })
    }

    /// The model part of a dead actor's record with the death clip of its motion set.
    fn corpse_model(
        &self,
        files: &LocationFiles,
        names: (&[u8], Option<&[u8]>),
        r: &ThingRecord,
    ) -> Option<Model> {
        let t = self.thing_of(files, r)?;
        let set = load_motion_set(&self.install.fs, &self.install.res, t.motion_set.as_ref()?)?;
        let action = death_action(&set)?;
        let rec = scene_record(files, r);
        let file = match r.scene_ref {
            SCENE_NONE => None,
            SCENE_LEVEL => Some(names.0),
            _ => names.1,
        };
        with_overlay(
            &r.model,
            Some(&t),
            rec,
            file,
            (Name32::new(&action.clip), action.word()),
        )
    }
}

/// The scene record of a world record.
fn scene_record<'f>(files: &'f LocationFiles, r: &ThingRecord) -> Option<&'f nsd::Thing> {
    let scene = match r.scene_ref {
        SCENE_NONE => return None,
        SCENE_LEVEL => files.scenes[0].as_ref(),
        _ => files.scenes[1].as_ref(),
    }?;
    scene.things.get(usize::try_from(r.scene_index).ok()?)
}

impl WorldRepair for InstallRepair<'_> {
    fn repair(&mut self, location: u32, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut file = WorldFile::parse(bytes).ok()?;
        // Only a file this reader gives back byte for byte is changed (its records are kept as they stand).
        if file.to_bytes() != bytes {
            return None;
        }
        let rec = self.chronicle.locations.get(location as usize)?;
        // `save repair` §5: the scene the file was saved under; a file without scene parts whose location-scene
        // records are not of the section's scene is copied as it is (no scene name is stamped on records of another
        // scene; VERIFICATION Q211).
        let section = rec.scene.text();
        let scene = match saved_scene(&file, &mut || {
            self.install
                .scene_file(section)
                .map(|s| scene_templates(&s))
        }) {
            SavedScene::Named(s) => s,
            SavedScene::Chronicle => section.to_vec(),
            SavedScene::Foreign => {
                self.foreign.push(location);
                return None;
            }
        };
        let files = self
            .install
            .location_files(rec.level.text(), (!scene.is_empty()).then_some(&scene[..]))
            .ok()?;
        let level_name = head::level_scene_name(rec.level.text());
        let scene_name = files.scene_name.clone();
        let flags: Vec<Option<u32>> = (0..files.level.sectors.len())
            .map(|i| file_sector_flags(&file, location, i))
            .collect();
        let want = head::file_head(
            location,
            &files.level,
            files.scenes[0].as_ref().map(|scene| SceneFile {
                name: &level_name,
                scene,
            }),
            files.scenes[1]
                .as_ref()
                .zip(scene_name.as_deref())
                .map(|(scene, name)| SceneFile { name, scene }),
            &file.things,
            &|i| flags.get(i).copied().flatten(),
        );
        let repaired = repair_world(&mut file, want, &mut |r| {
            self.corpse_model(&files, (&level_name, scene_name.as_deref()), r)
        });
        if !repaired.changed() {
            return None;
        }
        self.log.push(RepairLog { location, repaired });
        Some(file.to_bytes())
    }
}
