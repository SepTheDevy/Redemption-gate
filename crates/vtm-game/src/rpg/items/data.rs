//! Item data: the item properties a template's collected modifiers give, the
//! item flag bits, the item types and their worn slots, the inventory locations, and the tables the items read.

use vtm_formats::ent::Tables;
use vtm_formats::ent::effects::Effect;
use vtm_formats::ent::treasure::Treasure;
use vtm_script::natives::actor::Magnitude;

use crate::world::modifiers::{Mod, collect_template};

/// The item flag bits (`Codex.ITEM_FLAG_*`, §1).
pub mod flag {
    pub const DESTROYABLE: u32 = 1;
    pub const IDENTIFIED: u32 = 2;
    pub const PRECOMPCOST: u32 = 4;
    pub const UNIQUECOST: u32 = 8;
    pub const NOSELL: u32 = 16;
    pub const NORANDOMMOD: u32 = 32;
    pub const NOIDENTIFY: u32 = 64;
    pub const INSTANTCASH: u32 = 128;
    pub const NOSMALL: u32 = 256;
    pub const NOMEDIUM: u32 = 512;
    pub const NOLARGE: u32 = 1024;
    pub const CARRYSPECIAL: u32 = 2048;
    pub const MAGIC: u32 = 4096;
    pub const CARRYTOMODERNDAY: u32 = 8192;
    pub const CURSED: u32 = 16384;
    pub const TWOHANDED: u32 = 32768;
    pub const DISABLED: u32 = 0x10_0000;
    pub const BEINGWORN: u32 = 0x20_0000;
}

/// The flag bits with their names (without the `ITEM_FLAG_` prefix), in bit order.
pub const FLAG_NAMES: [(u32, &str); 18] = [
    (flag::DESTROYABLE, "DESTROYABLE"),
    (flag::IDENTIFIED, "IDENTIFIED"),
    (flag::PRECOMPCOST, "PRECOMPCOST"),
    (flag::UNIQUECOST, "UNIQUECOST"),
    (flag::NOSELL, "NOSELL"),
    (flag::NORANDOMMOD, "NORANDOMMOD"),
    (flag::NOIDENTIFY, "NOIDENTIFY"),
    (flag::INSTANTCASH, "INSTANTCASH"),
    (flag::NOSMALL, "NOSMALL"),
    (flag::NOMEDIUM, "NOMEDIUM"),
    (flag::NOLARGE, "NOLARGE"),
    (flag::CARRYSPECIAL, "CARRYSPECIAL"),
    (flag::MAGIC, "MAGIC"),
    (flag::CARRYTOMODERNDAY, "CARRYTOMODERNDAY"),
    (flag::CURSED, "CURSED"),
    (flag::TWOHANDED, "TWOHANDED"),
    (flag::DISABLED, "DISABLED"),
    (flag::BEINGWORN, "BEINGWORN"),
];

/// The names of the set flags, in bit order (bits without a Codex name are left out).
pub fn flag_names(flags: u32) -> Vec<&'static str> {
    FLAG_NAMES
        .iter()
        .filter(|(b, _)| flags & b != 0)
        .map(|&(_, n)| n)
        .collect()
}

/// The dump's `iflags`: the `ITEM_FLAG_*` names, sorted.
pub fn dump_flag_names(flags: u32) -> Vec<String> {
    let mut v: Vec<String> = flag_names(flags)
        .into_iter()
        .map(|n| format!("ITEM_FLAG_{n}"))
        .collect();
    v.sort();
    v
}

/// The `Codex.BUYSELL_ITEM_*` sell-flag bits.
pub mod sell {
    pub const MUNDANE: i32 = 1;
    pub const TREASURE: i32 = 2;
    pub const BLOODITEM: i32 = 4;
    pub const POTION: i32 = 8;
    pub const ARMOR: i32 = 16;
    pub const MAGICARMOR: i32 = 32;
    pub const WEAPON: i32 = 64;
    pub const MAGICWEAPON: i32 = 128;
    pub const SCROLLBOOK: i32 = 256;
}

/// Thing types of items (`THING_TYPE_*`).
pub mod thing_type {
    pub const ITEM: i32 = 1;
    pub const WEAPON: i32 = 5;
    pub const ARMOR: i32 = 6;
    pub const CONTAINER: i32 = 8;
}

/// Whether a thing type is an item category (item, weapon, armour, §1).
pub fn is_item_type(t: i32) -> bool {
    matches!(t, thing_type::ITEM | thing_type::WEAPON | thing_type::ARMOR)
}

/// An inventory location, named like the dump's `loc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Loc {
    /// The pack, 10 × 4 cells.
    Pack,
    /// The belt (quick-use row), 5 × 1 cells.
    Belt,
    /// The stash, 10 × 9 cells.
    Vault,
    Head,
    Neck,
    Body,
    RightWeapon,
    LeftWeapon,
    RightArm,
    LeftArm,
    RightHand,
    LeftHand,
}

impl Loc {
    /// The nine worn slots.
    pub const WORN: [Loc; 9] = [
        Loc::Head,
        Loc::Neck,
        Loc::Body,
        Loc::RightWeapon,
        Loc::LeftWeapon,
        Loc::RightArm,
        Loc::LeftArm,
        Loc::RightHand,
        Loc::LeftHand,
    ];

    /// The dump's `loc` name (the `.nui` element, lower case).
    pub fn name(self) -> &'static str {
        match self {
            Loc::Pack => "invinventory",
            Loc::Belt => "sbquickuse",
            Loc::Vault => "vaultgrid",
            Loc::Head => "invhead",
            Loc::Neck => "invneck",
            Loc::Body => "invbody",
            Loc::RightWeapon => "invrightweapon",
            Loc::LeftWeapon => "invleftweapon",
            Loc::RightArm => "invrightarm",
            Loc::LeftArm => "invleftarm",
            Loc::RightHand => "invrighthand",
            Loc::LeftHand => "invlefthand",
        }
    }

    /// A grid location (pack, belt, stash).
    pub fn is_grid(self) -> bool {
        matches!(self, Loc::Pack | Loc::Belt | Loc::Vault)
    }

    /// The grid size in cells (columns, rows).
    pub fn grid_size(self) -> Option<(u8, u8)> {
        match self {
            Loc::Pack => Some((10, 4)),
            Loc::Belt => Some((5, 1)),
            Loc::Vault => Some((10, 9)),
            _ => None,
        }
    }

    /// The worn slot linked to this one (the weapon pair and the arm pair, §3.2).
    pub fn linked(self) -> Option<Loc> {
        match self {
            Loc::RightWeapon => Some(Loc::LeftWeapon),
            Loc::LeftWeapon => Some(Loc::RightWeapon),
            Loc::RightArm => Some(Loc::LeftArm),
            Loc::LeftArm => Some(Loc::RightArm),
            _ => None,
        }
    }
}

/// The worn slots of an item type, in the order the vectors list them.
pub fn worn_slots(item_type: Option<i32>) -> &'static [Loc] {
    match item_type {
        Some(1) => &[Loc::RightWeapon],
        Some(2) => &[Loc::Head],
        Some(3) | Some(10) => &[Loc::LeftWeapon],
        Some(4) => &[Loc::RightHand, Loc::LeftHand],
        Some(5) => &[Loc::Neck],
        Some(6) => &[Loc::RightArm, Loc::LeftArm],
        Some(8) => &[Loc::Body],
        _ => &[],
    }
}

/// The icon size of an icon size class (template id 17, §2): (columns, rows); other values: no size.
pub fn icon_size(class: i32) -> Option<(u8, u8)> {
    match class {
        0 => Some((1, 1)),
        1 => Some((1, 2)),
        2 => Some((1, 3)),
        3 => Some((1, 4)),
        4 => Some((2, 2)),
        5 => Some((2, 3)),
        6 => Some((2, 4)),
        7 => Some((2, 1)),
        _ => None,
    }
}

/// One built-in effect of a template or an item.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemEffect {
    /// Effect name (`effects.ned`).
    pub name: Vec<u8>,
    /// The level, [`ItemEffect::NO_LEVEL`] for an effect without one (a value-mode rolled effect, or a template
    /// effect whose template gives no level; §8.2 "Level of a value-mode effect").
    pub level: i32,
    pub value: f32,
    /// Duration in ms; 0 = permanent.
    pub duration_ms: i32,
}

impl ItemEffect {
    /// The level of an effect that has none (the save file's level word holds −1, `save` §3.9).
    pub const NO_LEVEL: i32 = -1;

    /// Whether the effect has a level.
    pub fn has_level(&self) -> bool {
        self.level >= 0
    }

    /// How the effect is started on the wearer: by its level when it has one, else by its value (its
    /// strength is that value; its rollover line and worth use the value too).
    pub fn magnitude(&self) -> Magnitude {
        if self.has_level() {
            Magnitude::Level(self.level)
        } else {
            Magnitude::Value(self.value)
        }
    }
}

/// The item properties of a template. Built from its collected modifiers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemTemplate {
    /// The template name, lower case (the dump's `tmpl`).
    pub name: Vec<u8>,
    /// Id 16; `None` without it.
    pub thing_type: Option<i32>,
    /// Id 17 as (columns, rows); `None` for no size.
    pub size: Option<(u8, u8)>,
    /// Id 19.
    pub icon: Vec<u8>,
    /// Id 20.
    pub item_type: Option<i32>,
    /// Id 21.
    pub flags: u32,
    /// Id 22 (default 0).
    pub amount: i32,
    /// Id 24: the ammunition type of an ammunition item (item type 9), matched against a weapon mode's ammunition
    /// type when reloading; `None` without it.
    pub ammo_type: Option<i32>,
    /// Ids 28, 29: discipline and level (0 … 4).
    pub scroll: Option<(Vec<u8>, i32)>,
    /// Id 30.
    pub note: Vec<u8>,
    /// Id 33.
    pub desc_identified: Vec<u8>,
    /// Id 34.
    pub desc_special: Vec<u8>,
    /// Id 82.
    pub desc: Vec<u8>,
    /// Id 90.
    pub value: i32,
    /// Id 120.
    pub sell_flags: i32,
    /// Ids 166 … 205, the slots that name an effect.
    pub effects: Vec<ItemEffect>,
    /// Ids 206 … 225: (kind, value) of the slots with a kind other than 0.
    pub restrictions: Vec<(i32, f32)>,
    /// Id 92 (0 = none).
    pub treasure_class: i32,
    /// Id 115.
    pub contents: Vec<u8>,
    /// Id 116.
    pub health: i32,
    /// Id 117.
    pub destroy: Vec<u8>,
    /// Id 6.
    pub foley: Vec<u8>,
}

fn name_of(mods: &[Mod], id: u32) -> Vec<u8> {
    mods.iter()
        .find(|m| m.id == id)
        .map(|m| m.name().to_vec())
        .unwrap_or_default()
}

fn int_of(mods: &[Mod], id: u32) -> Option<i32> {
    mods.iter().find(|m| m.id == id).map(Mod::int)
}

fn real_of(mods: &[Mod], id: u32) -> Option<f32> {
    mods.iter().find(|m| m.id == id).map(Mod::real)
}

impl ItemTemplate {
    /// The item properties of collected modifiers.
    pub fn from_mods(name: &[u8], mods: &[Mod]) -> ItemTemplate {
        let effects = (0..10)
            .filter_map(|k| {
                let base = 166 + 4 * k;
                let name = name_of(mods, base);
                (!name.is_empty()).then(|| ItemEffect {
                    name,
                    // No level id: the effect has no level and is started by its value (0 without one).
                    level: int_of(mods, base + 1).unwrap_or(ItemEffect::NO_LEVEL),
                    value: real_of(mods, base + 2).unwrap_or(0.0),
                    duration_ms: int_of(mods, base + 3).unwrap_or(0),
                })
            })
            .collect();
        let restrictions = (0..10)
            .filter_map(|k| {
                let base = 206 + 2 * k;
                let kind = int_of(mods, base).unwrap_or(0);
                (kind != 0).then(|| (kind, real_of(mods, base + 1).unwrap_or(0.0)))
            })
            .collect();
        let scroll = {
            let d = name_of(mods, 28);
            (!d.is_empty()).then(|| (d, int_of(mods, 29).unwrap_or(0).clamp(0, 4)))
        };
        ItemTemplate {
            name: name.to_ascii_lowercase(),
            thing_type: int_of(mods, 16),
            size: int_of(mods, 17).and_then(icon_size),
            icon: name_of(mods, 19),
            item_type: int_of(mods, 20),
            flags: int_of(mods, 21).unwrap_or(0) as u32,
            amount: int_of(mods, 22).unwrap_or(0),
            ammo_type: int_of(mods, 24),
            scroll,
            note: name_of(mods, 30),
            desc_identified: name_of(mods, 33),
            desc_special: name_of(mods, 34),
            desc: name_of(mods, 82),
            value: int_of(mods, 90).unwrap_or(0),
            sell_flags: int_of(mods, 120).unwrap_or(0),
            effects,
            restrictions,
            treasure_class: int_of(mods, 92).unwrap_or(0),
            contents: name_of(mods, 115),
            health: int_of(mods, 116).unwrap_or(0),
            destroy: name_of(mods, 117),
            foley: name_of(mods, 6),
        }
    }

    /// Whether the thing type is item, weapon or armour.
    pub fn is_item(&self) -> bool {
        self.thing_type.is_some_and(is_item_type)
    }

    /// The worn slots of the item type.
    pub fn worn_slots(&self) -> &'static [Loc] {
        worn_slots(self.item_type)
    }

    /// The icon size, 1 × 1 for an item without one (it still takes a cell).
    pub fn cells(&self) -> (u8, u8) {
        self.size.unwrap_or((1, 1))
    }

    /// The shown name key of a shop line: the identified description when the template has one, else the
    /// description.
    pub fn shown_key(&self) -> &[u8] {
        if self.desc_identified.is_empty() {
            &self.desc
        } else {
            &self.desc_identified
        }
    }
}

/// The tables the items read: templates, treasure tables, effects.
pub trait ItemData {
    /// The item properties of the template of that name (ASCII case ignored); `None` when it does not exist.
    fn item_template(&self, name: &[u8]) -> Option<ItemTemplate>;
    /// The treasure tables (`game.ntt`).
    fn treasure(&self) -> &Treasure;
    /// An effect of `effects.ned` (ASCII case ignored).
    fn effect(&self, name: &[u8]) -> Option<&Effect>;
}

impl ItemData for Tables {
    fn item_template(&self, name: &[u8]) -> Option<ItemTemplate> {
        let mods = collect_template(name, &self.templates).ok()?;
        Some(ItemTemplate::from_mods(name, &mods))
    }

    fn treasure(&self) -> &Treasure {
        &self.treasure
    }

    fn effect(&self, name: &[u8]) -> Option<&Effect> {
        self.effects.get(name)
    }
}

impl<T: ItemData + ?Sized> ItemData for std::rc::Rc<T> {
    fn item_template(&self, name: &[u8]) -> Option<ItemTemplate> {
        (**self).item_template(name)
    }
    fn treasure(&self) -> &Treasure {
        (**self).treasure()
    }
    fn effect(&self, name: &[u8]) -> Option<&Effect> {
        (**self).effect(name)
    }
}
