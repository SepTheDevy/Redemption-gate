//! Rolling one item of a treasure class: the outcome and the exact draws.

use vtm_formats::ent::treasure::Mode;

use super::data::{ItemData, ItemEffect, ItemTemplate, flag};
use super::rng::TreasureRng;

/// A rolled item: its template, amount and the effects the alterations added.
#[derive(Clone, Debug, PartialEq)]
pub struct Rolled {
    pub template: ItemTemplate,
    /// The template's amount, or the last amount drawn by an alteration (draw 3a).
    pub amount: i32,
    /// The effects added by alterations (the template's own effects are not repeated here).
    pub effects: Vec<ItemEffect>,
}

impl Rolled {
    /// An item of a template, without rolling (a direct shop entry, a contents template).
    pub fn plain(template: ItemTemplate) -> Rolled {
        Rolled {
            amount: template.amount,
            template,
            effects: Vec::new(),
        }
    }

    /// The item's effects: the template's built-in ones, then the rolled ones.
    pub fn all_effects(&self) -> Vec<ItemEffect> {
        let mut v = self.template.effects.clone();
        v.extend(self.effects.iter().cloned());
        v
    }
}

/// Alteration flags of a class item's slot: the `CITEM:` flags word read as a sum of
/// the values 1 (level mode), 2 (negate) and 4 (reciprocal); 2 and 4 act only in value mode, negation first; other
/// values have no effect (no shipped class item sets any).
const ALTER_LEVEL: i32 = 1;
const ALTER_NEGATE: i32 = 2;
const ALTER_RECIPROCAL: i32 = 4;
/// `effects.ned` flag "keep float value".
const EFFECT_KEEP_FLOAT: u32 = 0x2;

/// Roll one item of class `class`; `None` when nothing drops. Draws from `rng` exactly as the table of §8.2.
pub fn roll(
    class: i32,
    force: bool,
    rng: &mut TreasureRng,
    data: &(impl ItemData + ?Sized),
) -> Option<Rolled> {
    let treasure = data.treasure();
    let class = treasure.class(class)?;
    // Draw 1: one u per class item tried, in file order.
    let mut chosen = None;
    for item in &class.items {
        let u = rng.uniform();
        let p = if force { 1.0 } else { item.chance / 100.0 };
        if u <= p {
            chosen = Some(item);
            break;
        }
    }
    let item = chosen?;
    let categ = &treasure.categs[item.categ];
    let n = categ.templates.len();
    if n == 0 {
        return None;
    }
    // Draw 2: the template.
    let k = rng.int(0, n as i32 - 1).clamp(0, n as i32 - 1) as usize;
    let template = data.item_template(&categ.templates[k])?;
    if !template.is_item() {
        return None;
    }
    let mut rolled = Rolled::plain(template);
    if rolled.template.flags & flag::NORANDOMMOD != 0 {
        return Some(rolled);
    }
    // Draw 3: per alteration slot.
    for &(alter, aflags) in &item.alters {
        let Some(alter) = alter.map(|a| &treasure.alters[a]) else {
            continue;
        };
        if rolled.template.flags & (flag::DESTROYABLE | flag::INSTANTCASH) != 0 {
            rolled.amount = rng.int(alter.amin, alter.amax);
        }
        let Some(group) = alter.group.map(|g| &treasure.groups[g]) else {
            continue;
        };
        let g = group.effects.len();
        if g == 0 {
            continue;
        }
        let e = rng.int(0, g as i32 - 1).clamp(0, g as i32 - 1) as usize;
        let name = &group.effects[e];
        let has = rolled
            .template
            .effects
            .iter()
            .chain(rolled.effects.iter())
            .any(|x| x.name.eq_ignore_ascii_case(name));
        if has {
            continue;
        }
        let effect = data.effect(name);
        let (level, value) = if aflags & ALTER_LEVEL != 0 {
            let mut level = rng.int(alter.min.trunc() as i32, alter.max.trunc() as i32);
            if !(0..=5).contains(&level) {
                level = 5;
            }
            (level, effect.map_or(0.0, |e| e.values[level as usize]))
        } else {
            let mut v = rng.real(alter.min, alter.max);
            if aflags & ALTER_NEGATE != 0 {
                v = -v;
            }
            if aflags & ALTER_RECIPROCAL != 0 && !(-0.01..=0.01).contains(&v) {
                v = 1.0 / v;
            }
            if effect.is_none_or(|e| e.flags & EFFECT_KEEP_FLOAT == 0) {
                v = v.trunc();
            }
            // Value mode: the effect has no level; it is started, shown and priced by its value.
            (ItemEffect::NO_LEVEL, v)
        };
        let duration_ms = if alter.mode == Mode::Duration {
            rng.int(alter.dmin, alter.dmax)
        } else {
            0
        };
        rolled.effects.push(ItemEffect {
            name: name.clone(),
            level,
            value,
            duration_ms,
        });
    }
    Some(rolled)
}
