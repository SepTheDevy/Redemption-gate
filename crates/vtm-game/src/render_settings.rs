//! Render settings: the four built-in detail levels and
//! the custom level, the model level-of-detail and shadow parameter sets of an index, and how the display page's
//! OK applies a level to the settings in force. Every applied value is in force at once and shows at its next
//! use: the engine reads the settings in force every frame. Vector: `render_presets.tsv`.

use vtm_formats::config::RenderValues;

/// `optionFlags` value 2: 32-bit textures.
pub const OPTION_32BIT: u32 = 2;
/// `optionFlags` value 8: `-novsync`; the port presents without waiting for the vertical
/// blank while it is set.
pub const OPTION_NO_VSYNC: u32 = 8;
/// `detailFlags` value 128: no decals; set exactly when the applied level's `maxDecals` is 0.
pub const DETAIL_NO_DECALS: u32 = 128;

/// §3.2: the model level-of-detail parameter set of index i: (`modelLODScale`, `modelLODMinDist`, `modelLODMin`,
/// `modelLODMax`), each the nearest single-precision value of its decimal.
pub const MODEL_LOD_SETS: [(f32, f32, f32, f32); 10] = [
    (0.04, 100.0, 0.0, 0.5),
    (0.03, 100.0, 0.0, 0.6),
    (0.025, 130.0, 0.0, 0.8),
    (0.02, 150.0, 0.1, 0.9),
    (0.015, 180.0, 0.1, 1.0),
    (0.015, 200.0, 0.2, 1.0),
    (0.01, 200.0, 0.2, 1.0),
    (0.005, 400.0, 0.4, 1.0),
    (0.002, 800.0, 0.6, 1.0),
    (0.001, 1000.0, 1.0, 1.0),
];

/// §3.3: the shadow parameter set of index i: (`shadowMode`, `shadowDetail`, `shadowHeight`, `shadowFullDist`,
/// `shadowMaxDist`).
pub const SHADOW_SETS: [(u32, f32, f32, f32, f32); 10] = [
    (0, 0.0, 2.0, 500.0, 1000.0),
    (1, 0.1, 2.0, 500.0, 1000.0),
    (1, 0.1, 2.0, 1000.0, 2000.0),
    (2, 0.15, 2.0, 1000.0, 2000.0),
    (2, 0.15, 3.0, 1600.0, 3000.0),
    (3, 0.15, 3.0, 1600.0, 3000.0),
    (3, 0.25, 3.0, 1600.0, 3000.0),
    (3, 0.5, 3.0, 2000.0, 4000.0),
    (3, 0.8, 3.0, 2000.0, 4000.0),
    (3, 1.0, 4.0, 3000.0, 6000.0),
];

/// Sets the model LOD index and, for indices 0 … 9, its parameter set (§3.2: index 10 sets only the index; an index
/// above 10 changes nothing).
pub fn set_model_lod_index(v: &mut RenderValues, i: u32) {
    if i > 10 {
        return;
    }
    v.model_lod_index = i;
    if let Some(&(scale, min_dist, min, max)) = MODEL_LOD_SETS.get(i as usize) {
        v.model_lod_scale = scale;
        v.model_lod_min_dist = min_dist;
        v.model_lod_min = min;
        v.model_lod_max = max;
    }
}

/// Sets the shadow detail index and, for indices 0 … 9, its parameter set.
pub fn set_shadow_detail_index(v: &mut RenderValues, i: u32) {
    if i > 10 {
        return;
    }
    v.shadow_detail_index = i;
    if let Some(&(mode, detail, height, full, max)) = SHADOW_SETS.get(i as usize) {
        v.shadow_mode = mode;
        v.shadow_detail = detail;
        v.shadow_height = height;
        v.shadow_full_dist = full;
        v.shadow_max_dist = max;
    }
}

/// The built-in levels' table: (`detailFlags`, `modelLODIndex`, `shadowDetailIndex`, `maxThingShadows`,
/// `maxThingLights`, `maxDecals`, `particleLOD` = `uiHeadLOD`); `optionFlags` 0, mips 256 / 4 / 0, 32-bit off.
const LEVELS: [(u32, u32, u32, u32, u32, u32, f32); 4] = [
    (925, 1, 0, 0, 1, 0, 0.2),
    (528, 3, 2, 1, 2, 250, 0.5),
    (0, 6, 5, 1, 4, 500, 1.0),
    (0, 8, 7, 1, 4, 500, 1.0),
];

/// A detail level: its values and its stored 32-bit choice.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub values: RenderValues,
    pub stored_32bit: bool,
}

impl Level {
    /// The custom level read from `[renderCustom]`.
    pub fn custom(values: RenderValues) -> Level {
        let stored_32bit = values.option_flags & OPTION_32BIT != 0;
        Level {
            values,
            stored_32bit,
        }
    }
}

/// The built-in level 0 … 3 (Very low, Low, Normal, High) with every setting, its two parameter sets included;
/// `None` for another number.
pub fn builtin_level(level: u32) -> Option<Level> {
    let &(flags, model, shadow, shadows, lights, decals, lod) = LEVELS.get(level as usize)?;
    let mut v = RenderValues {
        option_flags: 0,
        detail_flags: flags,
        max_mip_size: 256,
        max_mips: 4,
        skip_mips: 0,
        max_thing_shadows: shadows,
        max_thing_lights: lights,
        max_decals: decals,
        particle_lod: lod,
        ui_head_lod: lod,
        ..RenderValues::default()
    };
    set_model_lod_index(&mut v, model);
    set_shadow_detail_index(&mut v, shadow);
    Some(Level {
        values: v,
        stored_32bit: false,
    })
}

/// The settings in force after a level was applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub values: RenderValues,
    /// The stored 32-bit choice in force: what `config` §3 writes as `optionFlags` value 2.
    pub stored_32bit: bool,
    /// Rule 2 found the level's 32-bit option different from the texture depth in force.
    pub depth_differed: bool,
}

/// Applies `level` to the settings in force `in_force`, with the
/// texture depth in force `depth_32bit` (the run keeps it, rule 2). The level itself may change (rule 2: its own value
/// 2 turned to the depth in force, its stored choice to its former value, for the rest of the run).
pub fn apply_level(in_force: &RenderValues, depth_32bit: bool, level: &mut Level) -> Applied {
    // Rule 2: the texture depth in force is kept for the run.
    let level_32 = level.values.option_flags & OPTION_32BIT != 0;
    let depth_differed = level_32 != depth_32bit;
    if depth_differed {
        level.values.option_flags ^= OPTION_32BIT;
        level.stored_32bit = level_32;
    }
    let l = &level.values;
    let mut v = l.clone();
    // Rule 1: the two words replace the words in force whole; then value 128 follows `maxDecals`.
    if l.max_decals == 0 {
        v.detail_flags |= DETAIL_NO_DECALS;
    } else {
        v.detail_flags &= !DETAIL_NO_DECALS;
    }
    // Rule 3.
    v.model_lod_min = l.model_lod_min.max(0.0).min(in_force.model_lod_max);
    v.model_lod_max = l.model_lod_max.max(v.model_lod_min).min(1.0);
    v.model_lod_scale = l.model_lod_scale.max(0.0);
    v.model_lod_min_dist = l.model_lod_min_dist.max(0.0);
    // Rule 4.
    v.max_mip_size = l.max_mip_size.max(32);
    v.max_mips = l.max_mips.min(8);
    v.skip_mips = l.skip_mips.min(3);
    // Rule 5.
    if l.max_thing_lights > 8 {
        v.max_thing_lights = in_force.max_thing_lights;
    }
    v.particle_lod = l.particle_lod.max(0.0);
    v.ui_head_lod = l.ui_head_lod.max(0.0);
    Applied {
        values: v,
        stored_32bit: level.stored_32bit,
        depth_differed,
    }
}

/// Whether the OK asks for the restart: another device, a texture depth difference of
/// rule 2, or `maxMipSize`, `maxMips` or the stored 32-bit choice different from their values when the page was
/// opened (`skipMips` is not compared).
pub fn restart_needed(
    device_changed: bool,
    applied: &Applied,
    opened: &RenderValues,
    opened_stored_32bit: bool,
) -> bool {
    device_changed
        || applied.depth_differed
        || applied.values.max_mip_size != opened.max_mip_size
        || applied.values.max_mips != opened.max_mips
        || applied.stored_32bit != opened_stored_32bit
}
