//! Which file of the original game stands for what, how loud, and how much
//! silence at its start is passed over. Every volume was found by measuring:
//! all touches lie at about the same loudness, clearly below blows and voices.
use super::Sound;
use crate::gate::{Item, inventory::Slot};

/// How a sound is played: the file, its volume of 127, and the silence before
/// its first tone in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    pub file: &'static str,
    pub loud: u8,
    pub skip: u16,
}
const fn play(file: &'static str, loud: u8, skip: u16) -> Play {
    Play { file, loud, skip }
}

/// What a thing is made of, to the ear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Blade,
    Wood,
    Leather,
    Cloth,
    Armor,
    Shield,
    Ring,
    Bottle,
    Paper,
    Coin,
    Bow,
    Arrows,
    Gun,
}
impl Stuff {
    pub const ALL: [Self; 13] = [
        Self::Blade,
        Self::Wood,
        Self::Leather,
        Self::Cloth,
        Self::Armor,
        Self::Shield,
        Self::Ring,
        Self::Bottle,
        Self::Paper,
        Self::Coin,
        Self::Bow,
        Self::Arrows,
        Self::Gun,
    ];
    pub fn of(i: Item) -> Self {
        let Some(slot) = i.slot() else {
            return match i {
                Item::Stake | Item::Torch => Self::Wood,
                Item::Arrow => Self::Arrows,
                Item::Minor
                | Item::Elixir
                | Item::Major
                | Item::Holy
                | Item::Remedy
                | Item::Flask => Self::Bottle,
                i if i.is_scroll() => Self::Paper,
                i if i.is_stone() => Self::Ring,
                // Silver, gold and rounds.
                _ => Self::Coin,
            };
        };
        match slot {
            Slot::Main if i == Item::Staff => Self::Wood,
            Slot::Main => Self::Blade,
            Slot::Off => Self::Shield,
            Slot::Ranged if i == Item::Bow => Self::Bow,
            Slot::Ranged => Self::Gun,
            Slot::Neck | Slot::Ring => Self::Ring,
            Slot::Head => Self::Armor,
            Slot::Hands if i == Item::Bracelet => Self::Ring,
            Slot::Feet if i == Item::Sabatons => Self::Armor,
            Slot::Hands | Slot::Feet => Self::Leather,
            Slot::Body => match i {
                Item::Cloth | Item::Quilted | Item::Pilgrim | Item::Acolyte => Self::Cloth,
                i if i.weight() >= 54 => Self::Armor,
                _ => Self::Leather,
            },
        }
    }
    fn pick(self) -> Play {
        match self {
            Self::Blade => play("metalWeapon_pickup_02", 10, 0),
            Self::Wood => play("stake_pickup_03", 27, 0),
            Self::Leather => play("leather_pickup_01", 32, 0),
            Self::Cloth => play("clothing_pickup", 25, 114),
            Self::Armor | Self::Shield => play("armor_pickup", 19, 20),
            Self::Ring => play("ring_pickup", 16, 29),
            Self::Bottle => play("bottle_pickup", 27, 0),
            Self::Paper => play("book_pickup", 27, 48),
            Self::Coin => play("coin_pickup", 27, 0),
            Self::Bow => play("bow_pickup", 19, 0),
            Self::Arrows => play("quiver_pickup", 14, 0),
            Self::Gun => play("gun_outOf_holster", 32, 102),
        }
    }
    fn put(self) -> Play {
        match self {
            Self::Blade => play("metal_weapon_drop_01", 15, 0),
            Self::Wood => play("stake_drop", 16, 0),
            Self::Leather | Self::Cloth => play("clothing_drop", 27, 20),
            Self::Armor | Self::Shield => play("armor_drop", 15, 0),
            Self::Ring => play("ring_drop", 30, 0),
            Self::Bottle => play("bottle_drop_02", 30, 0),
            Self::Paper => play("book_drop", 27, 0),
            Self::Coin => play("coin_handful_drop", 13, 0),
            Self::Bow => play("bow_drop", 34, 19),
            Self::Arrows => play("quiver_drop", 23, 0),
            Self::Gun => play("gun_into_holster", 29, 121),
        }
    }
    fn wear(self) -> Play {
        match self {
            Self::Blade => play("sword_sheath_02", 13, 33),
            Self::Leather => play("leather_wear_01", 37, 0),
            Self::Cloth => play("clothing_wear_02", 29, 0),
            Self::Armor => play("armor_wear", 10, 0),
            Self::Shield => play("shield_wear", 13, 0),
            Self::Ring => play("ring_wear", 26, 0),
            other => other.put(),
        }
    }
    fn off(self) -> Play {
        match self {
            Self::Blade => play("sword_unsheath_01", 10, 79),
            Self::Leather => play("leather_remove_01", 24, 0),
            Self::Cloth => play("clothing_remove_02", 20, 28),
            Self::Armor => play("armor_remove", 10, 0),
            Self::Shield => play("shield_remove", 21, 17),
            Self::Ring => play("ring_remove", 21, 0),
            other => other.pick(),
        }
    }
}

impl Sound {
    pub fn play(self) -> Play {
        match self {
            Self::Press => play("ui_buttonpress", 19, 0),
            Self::Release => play("ui_buttonrelease", 37, 0),
            Self::Hover => play("ui_rollover", 21, 0),
            Self::Row => play("ui_listselect", 69, 0),
            Self::Shut => play("ui_buttonrelease", 19, 0),
            Self::Hero => play("ui_changecharacter", 25, 0),
            Self::InHand => play("ui_selectdisc", 17, 0),
            Self::No => play("ui_negative", 35, 0),
            Self::Broke => play("ui_cantbuy", 29, 0),
            Self::Locked => play("locked_small", 25, 0),
            Self::Bolt => play("buttonSwitch_small_01", 33, 0),
            Self::EndTurn => play("buttonSwitch_medium_02", 38, 0),
            Self::YourTurn => play("ui_chime", 9, 0),
            Self::Level => play("ui_buttonpress", 19, 0),
            Self::Bag => play("leather_pickup_02", 31, 0),
            Self::Book => play("book_pickup", 24, 48),
            Self::Scroll => play("scroll_use", 53, 106),
            Self::Coins => play("coin_pickup", 24, 0),
            Self::Chest => play("woodenChest_open", 25, 18),
            Self::Many => play("generic_pickup_bag", 41, 16),
            Self::Trade => play("ui_dapurchase", 13, 0),
            Self::Rank => play("ui_newrank", 30, 24),
            Self::Learned => play("ui_newdiscipline", 19, 0),
            Self::Drink => play("potion_drink", 39, 25),
            Self::Pick(s) => s.pick(),
            Self::Put(s) => s.put(),
            Self::Wear(s) => s.wear(),
            Self::Off(s) => s.off(),
        }
    }
    /// Everything that can be heard.
    pub fn all() -> impl Iterator<Item = Self> {
        let things = |f: fn(Stuff) -> Self| Stuff::ALL.into_iter().map(f);
        (Self::PLAIN.into_iter())
            .chain(things(Self::Pick))
            .chain(things(Self::Put))
            .chain(things(Self::Wear))
            .chain(things(Self::Off))
    }
}
