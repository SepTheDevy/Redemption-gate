//! The location scene a world file was saved under (`quests chronicle` §5.2; `save` §6.5;
//! `save repair` §5, an engine extension for files the engine wrote before save rev 10).
//!
//! A location restored from its world file is restored under the scene it was saved with; when the chronicle's scene
//! name for the location differs, the scene is then replaced as a scene change of a resident location does.
//! The saved scene is the name of the file's location-scene record. A
//! file with a level-scene record but no location-scene record was saved without a location scene (rev 10: the
//! location-scene part is present exactly when the location has a scene file). A file with neither part was written
//! by the engine before rev 10 and does not name its scene: its location-scene records are taken to be of the
//! chronicle's scene only when each one's template is the template of the scene thing at its index; otherwise they
//! belong to another scene and are dropped, and the chronicle's scene is built fresh (never is a record bound to a
//! thing of another template).

use vtm_formats::save::{SCENE_LEVEL, SCENE_NONE, ThingRecord, WorldFile};
use vtm_formats::world::nsd;

use crate::world::load::stem_of;

/// The scene a world file was saved under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedScene {
    /// The file names it: its location-scene record's file name, or empty when the file has the level
    /// scene part but no location-scene part (the location had no scene file).
    Named(Vec<u8>),
    /// A file without scene parts (written by the engine before save rev 10) whose location-scene records fit the
    /// chronicle's scene: it is taken as saved under that scene.
    Chronicle,
    /// A file without scene parts whose location-scene records do not fit the chronicle's scene: the records belong
    /// to another scene and are dropped; the chronicle's scene is built fresh.
    Foreign,
}

/// Whether two scene file names name the same scene: the file stems, ASCII case-insensitive (a name with or without
/// its `.nsd` extension; `quests chronicle` §5.3 "Same name").
pub fn same_scene(a: &[u8], b: &[u8]) -> bool {
    stem_of(a) == stem_of(b)
}

/// Whether a top-level world record stands for a thing of the location scene (save §4.1: a scene reference other
/// than −1 and −2, with a record index).
pub fn of_location_scene(r: &ThingRecord) -> bool {
    r.scene_ref != SCENE_NONE && r.scene_ref != SCENE_LEVEL && r.scene_index >= 0
}

/// The base templates of a scene's things, in record order.
pub fn scene_templates(scene: &nsd::Scene) -> Vec<Vec<u8>> {
    scene
        .things
        .iter()
        .map(|t| t.base_template().unwrap_or_default().to_vec())
        .collect()
}

/// Whether every location-scene record of `file` has the template of the scene thing at its index (ASCII
/// case-insensitive). `templates`: the scene's base templates in record order ([`scene_templates`]); `None` for a
/// location without a scene, which no location-scene record fits.
pub fn records_fit(file: &WorldFile, templates: Option<&[Vec<u8>]>) -> bool {
    file.things
        .iter()
        .filter(|r| of_location_scene(r))
        .all(|r| {
            templates
                .and_then(|t| t.get(r.scene_index as usize))
                .is_some_and(|t| t.eq_ignore_ascii_case(r.template.text()))
        })
}

/// The scene `file` was saved under (see the module documentation). `chronicle`: the base templates of the
/// chronicle's scene for the location ([`scene_templates`]; `None` without a scene file), read only for a file without
/// scene parts.
pub fn saved_scene(
    file: &WorldFile,
    chronicle: &mut dyn FnMut() -> Option<Vec<Vec<u8>>>,
) -> SavedScene {
    if let Some(s) = &file.location_scene {
        return SavedScene::Named(s.file.text().to_vec());
    }
    if file.level_scene.is_some() {
        return SavedScene::Named(Vec::new());
    }
    if records_fit(file, chronicle().as_deref()) {
        SavedScene::Chronicle
    } else {
        SavedScene::Foreign
    }
}

/// Drops the location-scene records of `file` (top level; [`SavedScene::Foreign`]). Returns how many.
pub fn drop_location_scene_records(file: &mut WorldFile) -> usize {
    let n = file.things.len();
    file.things.retain(|r| !of_location_scene(r));
    n - file.things.len()
}

/// How a location's world is restored: the location scene it is built with (empty: none), the scene it is then
/// changed to, and whether the file's location-scene records were dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestorePlan {
    pub build: Vec<u8>,
    pub replace: Option<Vec<u8>>,
    pub dropped: usize,
}

/// The plan for restoring `file` of a location whose chronicle scene name is `scene` (§5.2 and the engine
/// extension of `save repair` §5); a [`SavedScene::Foreign`] file loses its location-scene records here. The
/// location is built without a location scene and the chronicle's scene is then made fresh by the scene change.
pub fn restore_plan(
    file: &mut WorldFile,
    scene: &[u8],
    chronicle: &mut dyn FnMut() -> Option<Vec<Vec<u8>>>,
) -> RestorePlan {
    let (build, dropped) = match saved_scene(file, chronicle) {
        SavedScene::Named(s) => (s, 0),
        SavedScene::Chronicle => (scene.to_vec(), 0),
        SavedScene::Foreign => (Vec::new(), drop_location_scene_records(file)),
    };
    let replace = (!scene.is_empty() && !same_scene(&build, scene)).then(|| scene.to_vec());
    RestorePlan {
        build,
        replace,
        dropped,
    }
}
