//! Values shared by the combat rules: damage types, hit kinds, actor kinds, the random draw scale,
//! effect types and names, and the foley events combat plays.

use vtm_formats::ent::foley::{Event, event_of};

/// The scale K of a draw: 1/32767 rounded to the nearest single, exactly 32769 / 2^30.
pub const DRAW_SCALE: f32 = 32769.0 / 1_073_741_824.0;

/// One draw: the generator value r (0 … 32767) scaled by [`DRAW_SCALE`]. The product is exact (it needs 30
/// bits), so u stays below 1 for r = 32767 and lies in [0, 1).
pub fn unit(r: u32) -> f64 {
    f64::from(r) * f64::from(DRAW_SCALE)
}

/// A `DAMAGE_TYPE_*` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageType {
    Normal = 0,
    Lethal = 1,
    Aggravated = 2,
    Electric = 3,
    Fire = 4,
    Sun = 5,
    Faith = 6,
    Cold = 7,
    Poison = 8,
    Disease = 9,
}

impl DamageType {
    pub const ALL: [DamageType; 10] = [
        DamageType::Normal,
        DamageType::Lethal,
        DamageType::Aggravated,
        DamageType::Electric,
        DamageType::Fire,
        DamageType::Sun,
        DamageType::Faith,
        DamageType::Cold,
        DamageType::Poison,
        DamageType::Disease,
    ];

    /// The type of a `DAMAGE_TYPE_*` value 0..9.
    pub fn from_i32(v: i32) -> Option<DamageType> {
        usize::try_from(v)
            .ok()
            .and_then(|i| Self::ALL.get(i))
            .copied()
    }

    pub fn index(self) -> i32 {
        self as i32
    }

    /// Normal, lethal or aggravated: the physical types (`THING_AF_INVULTOPHYSICAL`, blood spurt).
    pub fn is_physical(self) -> bool {
        matches!(
            self,
            DamageType::Normal | DamageType::Lethal | DamageType::Aggravated
        )
    }
}

/// How a damage reached the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    /// A weapon strike.
    Melee,
    /// A projectile hit.
    Projectile,
    /// An explosion's area damage.
    Area,
    /// Damage over time of an effect.
    Effect,
    /// `DamageActor`, the console.
    Direct,
}

impl HitKind {
    /// The damage source byte of a network game's messages: 0 direct, 1 melee, 2
    /// projectile, 3 area, 4 effect.
    pub fn net_source(self) -> u8 {
        match self {
            HitKind::Direct => 0,
            HitKind::Melee => 1,
            HitKind::Projectile => 2,
            HitKind::Area => 3,
            HitKind::Effect => 4,
        }
    }

    /// The kind of a source byte (any other value: direct).
    pub fn from_net_source(b: u8) -> HitKind {
        match b {
            1 => HitKind::Melee,
            2 => HitKind::Projectile,
            3 => HitKind::Area,
            4 => HitKind::Effect,
            _ => HitKind::Direct,
        }
    }
}

/// `ACTOR_TYPE_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorKind {
    Vampire,
    Ghoul,
    Human,
    Monster,
}

impl ActorKind {
    /// The kind of an `ACTOR_TYPE_*` value; any other value counts as a monster's rules (neither vampire, ghoul nor
    /// human).
    pub fn from_i32(v: i32) -> ActorKind {
        match v {
            0 => ActorKind::Vampire,
            1 => ActorKind::Ghoul,
            2 => ActorKind::Human,
            _ => ActorKind::Monster,
        }
    }

    /// Vampires and ghouls have frenzy.
    pub fn has_frenzy(self) -> bool {
        matches!(self, ActorKind::Vampire | ActorKind::Ghoul)
    }
}

/// The effect types combat reads (`effects.ned` header list; `disciplines` §5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectType {
    /// E11 offense bonus.
    Offense = 11,
    /// E12 defense bonus.
    Defense = 12,
    /// E13 damage bonus.
    Damage = 13,
    /// E14 soak bonus.
    Soak = 14,
    /// E15 potence.
    Potence = 15,
    /// E16 fortitude.
    Fortitude = 16,
    /// E17 movement speed factor (1 without such effects).
    MoveSpeed = 17,
    /// E18 attack speed factor (1 without such effects).
    AttackSpeed = 18,
    /// E19 hide level.
    Hide = 19,
    /// E20 sense level.
    Sense = 20,
    /// E21 stake protection.
    StakeProtection = 21,
}

/// The actor stats combat reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Strength = 0,
    Dexterity = 1,
    Stamina = 2,
    Wits = 5,
    Blood = 6,
    Frenzy = 8,
    FrenzyRating = 14,
}

/// Effect names combat starts or ends.
pub mod effect {
    pub const DMG_DEXTERITY: &str = "ef_dmg_dexterity";
    pub const DMG_STRENGTH: &str = "ef_dmg_strength";
    pub const DMG_MOVESPEED: &str = "ef_dmg_movespeed";
    pub const INCREASE_FRENZY: &str = "ef_increasefrenzy";
    pub const STAKED: &str = "ef_staked";
    pub const RESTRAIN: &str = "ef_restrain";
    pub const BEHEADED: &str = "ef_beheaded";
    /// The three wound effects, in the order they end and start.
    pub const WOUNDS: [&str; 3] = [DMG_DEXTERITY, DMG_STRENGTH, DMG_MOVESPEED];
}

/// The foley event of an event word. Panics on a word that is not an actor event of the list: only
/// called with the fixed words of this module.
pub fn event(word: &str) -> Event {
    event_of(word.as_bytes()).unwrap_or_else(|| panic!("foley event word {word}"))
}

/// An event `offset` places after `base` in the game's actor order (`foley` §4: 151 places; unused places are
/// events no shipped set has). `None` past the end.
pub fn event_after(base: &str, offset: i32) -> Option<Event> {
    Event::from_index(i64::from(event(base).index()) + i64::from(offset))
}

/// `hit<material>`: event `hitflesh` + material. Material 7 is `hitkevlar` (rev 5, `foley` §4).
pub fn hit_event(material: i32) -> Option<Event> {
    event_after("hitflesh", material)
}

/// `walk_<material>` of a surface: `walk_carpet` + material.
pub fn walk_event(material: i32) -> Option<Event> {
    event_after("walk_carpet", material)
}

/// `damage_<type>`: `damage` + type; normal plays `damage`. The places of lethal and aggravated are unused
/// event places, so no shipped set has them.
pub fn damage_event(t: DamageType) -> Option<Event> {
    event_after("damage", t.index())
}

/// `vox_damage_<type>`: `vox_damage` + type.
pub fn vox_damage_event(t: DamageType) -> Option<Event> {
    event_after("vox_damage", t.index())
}

/// `death_<type>`: `death` + type.
pub fn death_event(t: DamageType) -> Option<Event> {
    event_after("death", t.index())
}

/// `vox_death_<type>`: `vox_death` + type.
pub fn vox_death_event(t: DamageType) -> Option<Event> {
    event_after("vox_death", t.index())
}
