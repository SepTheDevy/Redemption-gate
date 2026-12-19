//! The item rollover lines: the lines written for an item, weapon or armour
//! under the cursor in the world, for an item icon of the inventory pane or the belt
//! and for the trade screen. Line 1 goes into the small description pane's box, lines 2 … into the
//! large pane's box; every line after the first is white. Rev 6: the **item form** describes an item that exists, the
//! **offer form** an offer of the trade list (its template's values).
//!
//! The builder is pure: the caller gives the item, whether the viewer may use it, the first attack
//! mode of a weapon with its loaded rounds, the effect table and the string table.

use vtm_formats::ent::effects::Effect;

use super::data::{flag, thing_type};
use super::inventory::Item;
use crate::rpg::combat::data::{AttackMode, weapon_flag};

/// One rollover line and its colour.
pub type Line = (Vec<u8>, [u8; 3]);

/// The colour of every line after the first, and of a first line without another colour.
pub const WHITE: [u8; 3] = [255, 255, 255];
/// Line 1 when the viewer cannot use the item.
pub const RED: [u8; 3] = [255, 0, 0];
/// Line 1 of a magic item (`ITEM_FLAG_MAGIC`), rev 4 (rev 3 said gold).
pub const MAGIC: [u8; 3] = [49, 127, 244];

/// Item type 9: ammunition.
const KIND_AMMUNITION: i32 = 9;
/// `effects.ned` effect type 6 (soak), subtypes 0 (bashing) and 1 (lethal): the armour's soak line.
const SOAK_TYPE: u32 = 6;
/// Effect flags of the rollover (`effects.ned` header): 0x2 and 0x20 the value forms, 0x8 "not used in the rollover
/// description".
const EF_DECIMAL: u32 = 0x2;
const EF_PERCENT: u32 = 0x20;
const EF_NOT_SHOWN: u32 = 0x8;

/// The text keys of the damage types 0 … 9.
const DAMAGE_KEYS: [&str; 10] = [
    "RPG_DAMAGE_NORMAL",
    "RPG_DAMAGE_LETHAL",
    "RPG_DAMAGE_AGGRAVATED",
    "RPG_DAMAGE_ELECTRIC",
    "RPG_DAMAGE_FIRE",
    "RPG_DAMAGE_SUN",
    "RPG_DAMAGE_FAITH",
    "RPG_DAMAGE_COLD",
    "RPG_DAMAGE_POISON",
    "RPG_DAMAGE_DISEASE",
];

/// The `%S` keys of the stat restriction kinds 1 … 18 (kinds 25, 26 below).
const STAT_KEYS: [&str; 18] = [
    "RPG_RESTRICT_STRENGTH",
    "RPG_RESTRICT_DEXTERITY",
    "RPG_RESTRICT_STAMINA",
    "RPG_RESTRICT_PERCEPTION",
    "RPG_RESTRICT_INTELLIGENCE",
    "RPG_RESTRICT_WITS",
    "RPG_RESTRICT_BLOOD",
    "RPG_RESTRICT_HUMANITY",
    "RPG_RESTRICT_FRENZY",
    "RPG_RESTRICT_GENERATION",
    "RPG_RESTRICT_FAITH",
    "RPG_RESTRICT_CHARISMA",
    "RPG_RESTRICT_MANIPULATION",
    "RPG_RESTRICT_APPEARANCE",
    "RPG_RESTRICT_FRENZYRATING",
    "RPG_RESTRICT_BLOODRATING",
    "RPG_RESTRICT_BLOODPOOL",
    "RPG_RESTRICT_HEALTH",
];

/// The texts of the kinds 19 … 24 with value 0.
const KIND_KEYS: [&str; 6] = [
    "RPG_RESTRICT_VAMPIRE",
    "RPG_RESTRICT_GHOUL",
    "RPG_RESTRICT_HUMAN",
    "RPG_RESTRICT_NOVAMPIRE",
    "RPG_RESTRICT_NOGHOUL",
    "RPG_RESTRICT_NOHUMAN",
];

/// What the builder reads besides the item.
pub struct Sources<'a> {
    /// The string-table text of a key, `None` when no table defines it.
    pub text: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// An effect of `effects.ned` by name (no case distinction).
    pub effect: &'a dyn Fn(&[u8]) -> Option<Effect>,
}

impl Sources<'_> {
    /// The text of a key; a key no table defines gives the key itself.
    fn key(&self, k: &str) -> Vec<u8> {
        (self.text)(k).unwrap_or_else(|| k.as_bytes().to_vec())
    }

    /// The display name of an effect: the string-table text whose key is the effect's name, folded; the folded
    /// name itself when no table defines the key.
    pub fn effect_name(&self, name: &[u8]) -> Vec<u8> {
        let folded = name.to_ascii_lowercase();
        (self.text)(&String::from_utf8_lossy(&folded)).unwrap_or(folded)
    }
}

/// The two forms of the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// An item that exists (world target, inventory or belt icon, the display box with an inventory item selected).
    Item,
    /// An offer of the trade list (the line under the cursor, the display box with a list line selected).
    Offer,
}

/// The first attack mode of a weapon and its loaded rounds.
pub struct FirstMode<'a> {
    pub mode: &'a AttackMode,
    pub rounds: i32,
    /// The weapon flags the lines read (rev 6): the mode's flags (id 39 with id 238) in the item form, id 238 alone in
    /// the offer form.
    pub flags: u32,
    /// The offer form's ammunition number: the template's magazine size (id 160, 0 when absent).
    pub magazine: i32,
}

impl<'a> FirstMode<'a> {
    /// The item form of a weapon's first mode with its loaded rounds.
    pub fn item(mode: &'a AttackMode, rounds: i32) -> Self {
        FirstMode {
            mode,
            rounds,
            flags: mode.flags,
            magazine: mode.magazine,
        }
    }

    /// The offer form of a template's first mode: the flags of id 238 alone, the magazine size of id 160.
    pub fn offer(w: &'a crate::rpg::combat::data::WeaponData) -> Self {
        FirstMode {
            mode: &w.modes[0],
            rounds: 0,
            flags: w.flags_first_own,
            magazine: w.magazine_given.unwrap_or(0),
        }
    }
}

/// The rollover lines of an item. `can_use`: the viewer may use the item; `weapon`: the
/// first mode of a weapon item.
pub fn lines(
    item: &Item,
    can_use: bool,
    weapon: Option<FirstMode<'_>>,
    src: &Sources<'_>,
    form: Form,
) -> Vec<Line> {
    let t = &item.template;
    let identified = item.flags & flag::IDENTIFIED != 0;
    // Line 1, the name: the identified description when identified and present, else the description.
    let key = if identified && !t.desc_identified.is_empty() {
        &t.desc_identified
    } else {
        &t.desc
    };
    let name = src.key(&String::from_utf8_lossy(key));
    let colour = if !can_use {
        RED
    } else if item.flags & flag::MAGIC != 0 {
        MAGIC
    } else {
        WHITE
    };
    let mut out: Vec<Line> = vec![(name, colour)];
    if !identified {
        out.push((src.key("RPG_NOTIDENTIFIED"), WHITE));
        return out;
    }
    let kind = t.thing_type.unwrap_or(thing_type::ITEM);
    let is_armour = kind == thing_type::ARMOR;
    let soak = |e: &Effect| e.effect_type == SOAK_TYPE && e.subtype <= 1;
    // 1. Kind lines.
    match kind {
        thing_type::WEAPON => {
            if let Some(w) = weapon {
                out.extend(
                    weapon_lines(item, &w, src, form)
                        .into_iter()
                        .map(|l| (l, WHITE)),
                );
            }
        }
        thing_type::ARMOR => {
            out.push((effect_list(item, src, |e| soak(e)), WHITE));
        }
        _ => {
            if item.amount > 0 {
                let label = if item.flags & flag::INSTANTCASH != 0 {
                    "RPG_CASH"
                } else if t.item_type == Some(KIND_AMMUNITION) {
                    "RPG_WPNAMMO"
                } else {
                    "RPG_CHARGES"
                };
                let mut l = src.key(label);
                l.extend_from_slice(format!(" {} ", item.amount).as_bytes());
                out.push((l, WHITE));
            }
        }
    }
    let noidentify = item.flags & flag::NOIDENTIFY != 0;
    // 2. The effects line: the special description and two spaces first.
    let mut fx = Vec::new();
    if !t.desc_special.is_empty() {
        fx.extend(src.key(&String::from_utf8_lossy(&t.desc_special)));
        fx.extend_from_slice(b"  ");
    }
    if noidentify {
        fx.extend_from_slice(b"(null)");
    } else {
        fx.extend(effect_list(item, src, |e| !(is_armour && soak(e))));
    }
    out.push((fx, WHITE));
    // 3. The restrictions line.
    let restrictions = if noidentify {
        b"(null)".to_vec()
    } else {
        let parts: Vec<Vec<u8>> = t
            .restrictions
            .iter()
            .rev()
            .map(|&(k, v)| restriction_text(k, v, src))
            .collect();
        parts.join(&b"  "[..])
    };
    out.push((restrictions, WHITE));
    out
}

/// The weapon's lines from its first mode (§13.5 kind lines; rev 6: the blank after "1H" is one space in the item
/// form and nothing in the offer form; "Ammo:␣n" has no trailing space; the offer form reads the flags of id 238 and
/// gives the template's magazine size, never the loaded rounds).
fn weapon_lines(item: &Item, w: &FirstMode<'_>, src: &Sources<'_>, form: Form) -> Vec<Vec<u8>> {
    let m = w.mode;
    let has = |bit: u32| w.flags & bit != 0;
    let mut damage = src.key("RPG_WPNDAMAGE");
    let dtype = DAMAGE_KEYS
        .get(m.damage_type as usize)
        .map(|k| src.key(k))
        .unwrap_or_default();
    damage.extend_from_slice(format!(" {} (", m.damage).as_bytes());
    damage.extend(dtype);
    damage.push(b')');
    // s = ⌊100 / (r × 0.001)⌋ in single precision (r = 0: implementation-defined, 0 here).
    let speed = if m.reload_ms == 0 {
        0
    } else {
        (100.0f32 / (m.reload_ms as f32 * 0.001f32)).floor() as i64
    };
    let mut second = src.key("RPG_WPNACCURACY");
    second.extend_from_slice(format!(" {}  ", m.accuracy.trunc() as i64).as_bytes());
    second.extend(src.key("RPG_WPNSPEED"));
    second.extend_from_slice(format!(" {speed}  ").as_bytes());
    second.extend_from_slice(if item.flags & flag::TWOHANDED != 0 {
        b"2H"
    } else {
        b"1H"
    });
    second.extend_from_slice(b"  ");
    if has(weapon_flag::SILVER) {
        second.extend(src.key("RPG_WPNSILVERED"));
    } else if form == Form::Item {
        second.push(b' ');
    }
    let mut out = vec![damage, second];
    if has(weapon_flag::RANGED) {
        let n = if has(weapon_flag::CONSUMED) {
            item.amount
        } else if form == Form::Offer {
            w.magazine
        } else if m.magazine != 0 {
            w.rounds
        } else {
            0
        };
        let mut ammo = src.key("RPG_WPNAMMO");
        ammo.extend_from_slice(format!(" {n}").as_bytes());
        out.push(ammo);
    }
    out
}

/// The effect texts of the item's effects that `keep` accepts, from the last slot to the first; each followed by two
/// spaces unless it is the item's last effect (the first slot); an effect not in `effects.ned` is skipped without
/// spaces.
fn effect_list(item: &Item, src: &Sources<'_>, keep: impl Fn(&Effect) -> bool) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, e) in item.effects.iter().enumerate().rev() {
        let Some(def) = (src.effect)(&e.name) else {
            continue;
        };
        if !keep(&def) {
            continue;
        }
        out.extend(effect_text(e, &def, src));
        if i != 0 {
            out.extend_from_slice(b"  ");
        }
    }
    out
}

/// An effect text "N␣x".
pub fn effect_text(e: &super::data::ItemEffect, def: &Effect, src: &Sources<'_>) -> Vec<u8> {
    if def.flags & EF_NOT_SHOWN != 0 {
        return Vec::new();
    }
    let q: i64 = if e.duration_ms <= 0 || def.tick == 0 {
        1
    } else {
        i64::from(e.duration_ms) / i64::from(def.tick)
    };
    let b: f32 = if e.has_level() {
        def.value_at_level(e.level as u32)
    } else {
        e.value
    };
    let qb = q as f32 * b;
    let x = if def.flags & EF_DECIMAL != 0 && def.flags & EF_PERCENT != 0 {
        format!("{}%%", (qb * 100.0).trunc() as i64)
    } else if def.flags & EF_DECIMAL != 0 {
        format!("{qb:.2}")
    } else {
        format!("{:+}", qb.trunc() as i64)
    };
    let mut out = src.effect_name(&def.name);
    out.push(b' ');
    out.extend_from_slice(x.as_bytes());
    out
}

/// The text of one restriction.
fn restriction_text(kind: i32, v: f32, src: &Sources<'_>) -> Vec<u8> {
    if kind == 0 {
        return Vec::new();
    }
    if v == 0.0 {
        return match kind {
            19..=24 => src.key(KIND_KEYS[(kind - 19) as usize]),
            _ => Vec::new(),
        };
    }
    let stat = match kind {
        1..=18 => src.key(STAT_KEYS[(kind - 1) as usize]),
        25 => src.key("RPG_RESTRICT_MANA"),
        26 => src.key("RPG_RESTRICT_MANAPOOL"),
        // Other kinds: an implementation-defined %S (empty here).
        _ => Vec::new(),
    };
    let format = src.key(if v > 0.0 {
        "RPG_RESTRICT_MINSTAT"
    } else {
        "RPG_RESTRICT_MAXSTAT"
    });
    let value = format!("{}", v.abs().trunc() as i64).into_bytes();
    substitute(&format, &[(b"%V", &value), (b"%S", &stat)])
}

/// Replaces every `%V` / `%S` of a format text.
fn substitute(format: &[u8], subs: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    'outer: while i < format.len() {
        for (pat, with) in subs {
            if format[i..].starts_with(pat) {
                out.extend_from_slice(with);
                i += pat.len();
                continue 'outer;
            }
        }
        out.push(format[i]);
        i += 1;
    }
    out
}
