//! The discipline and effect tables as the disciplines system reads them: `game.ndg` / `game.ndd`
//! and `effects.ned`.
//!
//! Names are looked up without regard to ASCII case, cut to their first 31 bytes.

use vtm_formats::ent::disciplines::{Disciplines, Groups};
use vtm_formats::ent::effects::Effects;

/// Length to which looked-up names are cut.
pub const NAME_BYTES: usize = 31;

/// `game.ndd` flag bits (the file's header list; `disciplines` §3).
pub mod flag {
    /// TARGET NONE: cast on the caster (`cast(level, caster)`).
    pub const TARGET_NONE: u32 = 0x01;
    /// TARGET AREA: cast at a point (`cast(level, caster, x, y, z)`).
    pub const TARGET_AREA: u32 = 0x02;
    pub const TARGET_INVENTORY: u32 = 0x04;
    pub const TARGET_ENEMY: u32 = 0x08;
    pub const TARGET_FRIENDLY: u32 = 0x10;
    pub const OFFENSIVE: u32 = 0x20;
    pub const TARGET_DEAD: u32 = 0x40;
    /// The fifth target bit of §3.5 rev 5 (no row of the target table names it).
    pub const TARGET_0X80: u32 = 0x80;
    /// The same bit by its name in `hud` §3.4 (TARGET HEAD): the disciplines a right click on a portrait casts.
    pub const TARGET_HEAD: u32 = TARGET_0X80;
    /// The target flags: a discipline with any of them is a **targeted** discipline.
    pub const TARGETED: u32 =
        TARGET_INVENTORY | TARGET_ENEMY | TARGET_FRIENDLY | TARGET_DEAD | TARGET_0X80;
    pub const SHAPE_CHANGE: u32 = 0x8000;
    pub const TERRIFYING: u32 = 0x10000;
    pub const NO_PARTY_NOTIFY: u32 = 0x20000;
}

/// `effects.ned` flag bits (the file's header list).
pub mod effect_flag {
    /// The icon does not blink during the last 5 s.
    pub const NO_BLINK: u32 = 0x1;
    /// Negator: ends weaker effects of the same type and subtype instead of starting.
    pub const NEGATOR: u32 = 0x4;
    /// Ends when its creator dies.
    pub const ENDS_WITH_CREATOR: u32 = 0x10;
}

/// The cast animation of `game.ndd` field `cast`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastAnim {
    General,
    Hands,
    Throw,
    Spit,
    /// No motion: the cast takes effect in the request tick.
    None,
}

impl CastAnim {
    /// The animation of a `cast` value; values above 4 have no motion either.
    pub fn from_u32(v: u32) -> CastAnim {
        match v {
            0 => CastAnim::General,
            1 => CastAnim::Hands,
            2 => CastAnim::Throw,
            3 => CastAnim::Spit,
            _ => CastAnim::None,
        }
    }
}

/// How a discipline is aimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aiming {
    /// No target flag, no 0x02, flag 0x01: a thing named with the request is ignored; `cast(level, caster)`.
    Caster,
    /// Flag 0x02 without a target flag: `cast(level, caster, x, y, z)`, the point of a thing named with the request
    /// being its position.
    Point,
    /// A targeted discipline (a flag of [`flag::TARGETED`]): an accepted target thing is needed;
    /// `cast(level, caster, target)` (flag 0x01 has no effect then).
    Thing,
    /// None of 0x01, 0x02 and the target flags: no target, and no `cast` call at the cast point (no shipped
    /// discipline).
    Nothing,
}

/// One `game.ndd` record.
#[derive(Clone, Debug, PartialEq)]
pub struct DisciplineDef {
    /// Folded name (the key).
    pub name: String,
    /// Folded group name.
    pub group: String,
    /// The Java class (case kept).
    pub script: String,
    /// The casting sound, `None` for `-`.
    pub sound: Option<String>,
    pub flags: u32,
    pub ai_type: u32,
    pub min_dist: f32,
    pub max_dist: f32,
    pub f_data: f32,
    pub cast: u32,
    pub xp_cost: u32,
    /// `c0`..`c4`.
    pub costs: [u32; 5],
    /// `r0`..`r4` in ms.
    pub recast_ms: [u32; 5],
    /// Recorded requirements (stat index, value), in field order.
    pub requirements: Vec<(i32, f32)>,
}

fn level_index(level: i32) -> usize {
    level.clamp(0, 4) as usize
}

impl DisciplineDef {
    pub fn has(&self, f: u32) -> bool {
        self.flags & f != 0
    }

    /// c_L; levels outside 0..4 are taken as the nearest.
    pub fn cost(&self, level: i32) -> u32 {
        self.costs[level_index(level)]
    }

    /// r_L in ms.
    pub fn recast(&self, level: i32) -> u32 {
        self.recast_ms[level_index(level)]
    }

    pub fn cast_anim(&self) -> CastAnim {
        CastAnim::from_u32(self.cast)
    }

    /// How the discipline takes its target.
    pub fn aiming(&self) -> Aiming {
        if self.has(flag::TARGETED) {
            Aiming::Thing
        } else if self.has(flag::TARGET_AREA) {
            Aiming::Point
        } else if self.has(flag::TARGET_NONE) {
            Aiming::Caster
        } else {
            Aiming::Nothing
        }
    }
}

/// One `effects.ned` record.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectDef {
    /// The name as written (looked up folded).
    pub name: String,
    /// The effect script class, `None` for `none`.
    pub script: Option<String>,
    pub kind: u32,
    pub subtype: u32,
    pub compose: u32,
    pub flags: u32,
    pub tick_ms: u32,
    /// v1..v6: the values of the start levels 0..5.
    pub values: [f32; 6],
}

impl EffectDef {
    pub fn has(&self, f: u32) -> bool {
        self.flags & f != 0
    }

    /// The magnitude of a start by level: v(L+1), L above 5 used as 5; a level below 0 is
    /// undefined by the spec and gives 0 here (the SHOULD of §6.2).
    pub fn value_at_level(&self, level: i32) -> f32 {
        if level < 0 {
            0.0
        } else {
            self.values[level.min(5) as usize]
        }
    }
}

fn key(name: &str) -> String {
    let b = name.as_bytes();
    let cut = &b[..b.len().min(NAME_BYTES)];
    String::from_utf8_lossy(cut).to_ascii_lowercase()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The effect table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectTable {
    pub defs: Vec<EffectDef>,
}

impl EffectTable {
    pub fn new(defs: Vec<EffectDef>) -> EffectTable {
        EffectTable { defs }
    }

    pub fn from_table(t: &Effects) -> EffectTable {
        EffectTable::new(
            t.effects
                .iter()
                .map(|e| EffectDef {
                    name: text(&e.name),
                    script: e.script.as_deref().map(text),
                    kind: e.effect_type,
                    subtype: e.subtype,
                    compose: e.compose,
                    flags: e.flags,
                    tick_ms: e.tick,
                    values: e.values,
                })
                .collect(),
        )
    }

    /// The index of a name (case-insensitive, first 31 bytes).
    pub fn find(&self, name: &str) -> Option<usize> {
        let k = key(name);
        self.defs.iter().position(|d| key(&d.name) == k)
    }

    pub fn get(&self, i: usize) -> &EffectDef {
        &self.defs[i]
    }
}

/// The discipline table with its groups.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    /// Folded group names in `game.ndg` order.
    pub groups: Vec<String>,
    pub disciplines: Vec<DisciplineDef>,
}

impl Catalogue {
    pub fn new(groups: Vec<String>, disciplines: Vec<DisciplineDef>) -> Catalogue {
        Catalogue {
            groups,
            disciplines,
        }
    }

    pub fn from_tables(groups: &Groups, discs: &Disciplines) -> Catalogue {
        Catalogue::new(
            groups.groups.iter().map(|g| text(&g.name)).collect(),
            discs
                .disciplines
                .iter()
                .map(|d| DisciplineDef {
                    name: text(&d.name),
                    group: text(&d.group).to_ascii_lowercase(),
                    script: text(&d.script),
                    sound: d.sound.as_deref().map(text),
                    flags: d.flags,
                    ai_type: d.ai_type,
                    min_dist: d.min_dist,
                    max_dist: d.max_dist,
                    f_data: d.f_data,
                    cast: d.cast,
                    xp_cost: d.xp_cost,
                    costs: d.blood_cost,
                    recast_ms: d.recast_ms,
                    requirements: d.requirements.iter().map(|r| (r.stat, r.value)).collect(),
                })
                .collect(),
        )
    }

    /// The index of a discipline name (case-insensitive, first 31 bytes).
    pub fn find(&self, name: &str) -> Option<usize> {
        let k = key(name);
        self.disciplines.iter().position(|d| key(&d.name) == k)
    }

    pub fn get(&self, i: usize) -> &DisciplineDef {
        &self.disciplines[i]
    }

    /// The discipline that follows `i` in its group: the next record of the same group in table order.
    pub fn next_in_group(&self, i: usize) -> Option<usize> {
        let g = &self.disciplines[i].group;
        (i + 1..self.disciplines.len()).find(|&j| self.disciplines[j].group == *g)
    }
}
