//! The model part of a thing record: kind 2 with the model name for a thing with
//! a named model, kind 1 for a thing whose model is the inline mesh of its scene record, kind 0 for a thing without a
//! model; a named model carries the overlay animation.

use vtm_formats::save::{Model, Name32, SceneModelRef};
use vtm_formats::world::nsd;

use crate::world::Thing;

/// Save rev 11 §4.1 "Scene-file pair": a named model (kind 2) of
/// a thing of a scene file has the pair present, with that file's name, the count of its record's colour values
/// and the file position of the first value, and model flag bit 0x1 exactly when the count
/// is not 0; a thing restored from a world file writes 0 and 0 (bit clear); a thing made during play, or taken out of
/// its scene, has the pair absent; a scene-file model (kind 1) refers to the file position of its record's mesh flag
/// word. The other flag words of the goldens (0x10000, 0x20, 0x4440) are written 0 ("not used
/// on reading", D).
pub const SCENE_MODEL_REFS_FROM_RECORD: bool = true;

/// The model flag word of a named model with baked colour values.
pub const MODEL_FLAGS_COLOURS: u32 = 1;
/// The model flag word of a scene-file model.
pub const MODEL_FLAGS_SCENE: u32 = 0x10_0000;

/// The file position of a scene record's first colour value, 0 without
/// values.
pub fn colour_position(rec: &nsd::Thing) -> u32 {
    if rec.colours.is_empty() {
        0
    } else {
        (rec.offset + rec.len - 4 * rec.colours.len()) as u32
    }
}

/// The model part of thing `t`: kind 2 with the model name for a thing with a named model
/// (with the scene file's level-of-detail pair for a scene thing, Q171), kind 1 for a thing whose model is the inline
/// mesh of its scene record `rec` of scene file `scene_file` (the file name and the record's position, Q171), kind 0
/// for a thing without a model. A named model carries `overlay`, the overlay animation and its flag word.
pub fn model_part(
    t: &Thing,
    rec: Option<&nsd::Thing>,
    scene_file: Option<&[u8]>,
    overlay: Option<(Name32, u32)>,
) -> Model {
    let scene = rec.zip(scene_file).filter(|_| SCENE_MODEL_REFS_FROM_RECORD);
    if let Some(name) = &t.model {
        let restored = t.restored_from_save;
        let lod = scene.map(|(rec, file)| SceneModelRef {
            scene: Name32::new(file),
            lod_count: if restored {
                0
            } else {
                rec.colours.len() as u32
            },
            lod_pos: if restored { 0 } else { colour_position(rec) },
        });
        let coloured = !restored && scene.is_some_and(|(rec, _)| !rec.colours.is_empty());
        return Model::Named {
            flags: if coloured { MODEL_FLAGS_COLOURS } else { 0 },
            lod,
            name: Name32::new(name),
            overlay,
        };
    }
    match (rec, scene_file) {
        (Some(rec), Some(file)) if rec.mesh.is_some() => Model::Scene {
            flags: MODEL_FLAGS_SCENE,
            lod: SceneModelRef {
                scene: Name32::new(file),
                lod_count: 0,
                lod_pos: 0,
            },
            record_pos: if SCENE_MODEL_REFS_FROM_RECORD {
                rec.mesh_offset
            } else {
                rec.offset
            } as u32,
        },
        _ => Model::None,
    }
}
