//! The stats a character file gives a player.
//!
//! A player built from a template with a character file gets its stats in two steps. While the file is read, each
//! stat line sets the stat's minimum, maximum and **base** value, while the current values are still `npc` §2's
//! defaults (a line's minimum above the current value raises it, a maximum below lowers it); so the base `blood` and
//! `mana` are limited by the current pools, still 100, not by the pools the file gives. After the file every current
//! value is recomputed from its base value and the effects (none yet). A stat the file does not list keeps the
//! template's base value. The standing effects then act at their
//! first update.

use super::cost::stat;

/// `bloodrating` (Codex stat number).
const BLOODRATING: i32 = 15;

/// One stat line of a character file: the stat (Codex number), minimum, maximum and value as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatLine {
    pub stat: i32,
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

/// The stats of a player after its character file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileStats {
    pub base: [f32; stat::COUNT],
    pub current: [f32; stat::COUNT],
    pub min: [f32; stat::COUNT],
    pub max: [f32; stat::COUNT],
}

/// The current value of a stat while the file is read.
pub fn npc_default(s: i32) -> f32 {
    match s {
        stat::GENERATION => 13.0,
        BLOODRATING => 1.0,
        stat::BLOODPOOL | stat::BLOOD | stat::MANAPOOL | stat::MANA => 100.0,
        _ => 20.0,
    }
}

/// The maximum of a stat before its line: 1000 for the pools, else 100.
pub fn npc_default_max(s: i32) -> f32 {
    if s == stat::BLOODPOOL || s == stat::MANAPOOL {
        1000.0
    } else {
        100.0
    }
}

/// The stats a character file's lines (in file order) give a player whose template sets `template_base`.
pub fn file_stats(template_base: [f32; stat::COUNT], lines: &[StatLine]) -> FileStats {
    let mut cur: [f32; stat::COUNT] = std::array::from_fn(|s| npc_default(s as i32));
    let mut min = [0.0f32; stat::COUNT];
    let mut max: [f32; stat::COUNT] = std::array::from_fn(|s| npc_default_max(s as i32));
    let mut base = template_base;
    for l in lines {
        let Ok(s) = usize::try_from(l.stat) else {
            continue;
        };
        if s >= stat::COUNT {
            continue;
        }
        min[s] = l.min;
        if cur[s] < l.min {
            cur[s] = l.min;
        }
        max[s] = l.max;
        if cur[s] > l.max {
            cur[s] = l.max;
        }
        let mut v = l.value.max(l.min).min(l.max);
        if l.stat == stat::BLOOD {
            v = v.min(cur[stat::BLOODPOOL as usize]);
        }
        if l.stat == stat::MANA {
            v = v.min(cur[stat::MANAPOOL as usize]);
        }
        base[s] = v;
    }
    // After the file: current = base (no effect yet), blood and mana within the current pools.
    let mut current = base;
    current[stat::BLOOD as usize] =
        current[stat::BLOOD as usize].min(current[stat::BLOODPOOL as usize]);
    current[stat::MANA as usize] =
        current[stat::MANA as usize].min(current[stat::MANAPOOL as usize]);
    FileStats {
        base,
        current,
        min,
        max,
    }
}
