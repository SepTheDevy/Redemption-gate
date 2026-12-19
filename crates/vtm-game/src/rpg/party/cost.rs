//! Experience costs on the advancement screen.

/// `ACTOR_STAT_*` numbers the party rules use (Codex constants; `natives actor` §1.5).
pub mod stat {
    pub const STRENGTH: i32 = 0;
    pub const DEXTERITY: i32 = 1;
    pub const STAMINA: i32 = 2;
    pub const PERCEPTION: i32 = 3;
    pub const INTELLIGENCE: i32 = 4;
    pub const WITS: i32 = 5;
    pub const BLOOD: i32 = 6;
    pub const HUMANITY: i32 = 7;
    pub const FRENZY: i32 = 8;
    pub const GENERATION: i32 = 9;
    pub const FAITH: i32 = 10;
    pub const CHARISMA: i32 = 11;
    pub const MANIPULATION: i32 = 12;
    pub const APPEARANCE: i32 = 13;
    pub const BLOODPOOL: i32 = 16;
    pub const MANA: i32 = 17;
    pub const MANAPOOL: i32 = 18;
    /// Number of stats.
    pub const COUNT: usize = 19;
}

/// Clan weakness bit "increased discipline advancement cost".
pub const WEAKNESS_DISC_COST: u32 = 0x2;
/// Clan weakness bit "cannot increase socials".
pub const WEAKNESS_NO_SOCIALS: u32 = 0x4;

/// The factor k(v) of the stat cost.
fn stat_factor(v: f32) -> f32 {
    if v < 50.0 {
        4.0
    } else if v < 60.0 {
        5.0
    } else if v < 70.0 {
        6.0
    } else if v < 80.0 {
        8.0
    } else if v < 90.0 {
        10.0
    } else {
        15.0
    }
}

/// What limits the raising of one stat of one player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatLimit {
    /// The character's maximum of the stat.
    pub maximum: f32,
    /// The clan's per-stat value; −1 = none.
    pub clan_value: f32,
    /// The clan's weakness bits.
    pub weaknesses: u32,
}

impl StatLimit {
    /// No clan, maximum 100.
    pub const DEFAULT: StatLimit = StatLimit {
        maximum: 100.0,
        clan_value: -1.0,
        weaknesses: 0,
    };
}

/// The cost of raising `stat` from base value `v` by one point: ⌊k(v) · v⌋, or `None` when it cannot be raised.
pub fn stat_cost(stat: i32, v: f32, limit: &StatLimit) -> Option<i32> {
    if v >= limit.maximum || v.is_nan() {
        return None;
    }
    if limit.clan_value != -1.0 && v >= limit.clan_value {
        return None;
    }
    if limit.weaknesses & WEAKNESS_NO_SOCIALS != 0 && stat == stat::APPEARANCE {
        return None;
    }
    Some((f64::from(stat_factor(v)) * f64::from(v)).floor() as i32)
}

/// The level factor f(L) for L = −1..3; 1.4 is the IEEE-754 binary32 number nearest to 1.4.
pub fn level_factor(level: i32) -> Option<f64> {
    match level {
        -1 => Some(1.0),
        0 => Some(f64::from(1.4f32)),
        1 => Some(2.0),
        2 => Some(4.0),
        3 => Some(8.0),
        _ => None,
    }
}

/// The multiplier m: 1.25 with the clan weakness bit 0x2; otherwise 1 when the group is one of the clan's three
/// groups, else 1.25 (also without a clan). `clan` gives the weakness bits and whether the group is one of the clan's.
pub fn multiplier(clan: Option<(u32, bool)>) -> f64 {
    match clan {
        Some((weak, _)) if weak & WEAKNESS_DISC_COST != 0 => 1.25,
        Some((_, true)) => 1.0,
        _ => 1.25,
    }
}

/// The cost of raising a discipline from level L by one: ⌊(x · f(L) + g) · m⌋ taken exactly, with g the
/// group cost when the discipline is the first of its group and L = −1. `None` at level 4 (or outside −1..3).
pub fn discipline_cost(
    xpc: u32,
    level: i32,
    group_cost: u32,
    first_in_group: bool,
    m: f64,
) -> Option<i32> {
    let f = level_factor(level)?;
    let g = if first_in_group && level == -1 {
        f64::from(group_cost)
    } else {
        0.0
    };
    // x · f is exact in binary64 (x < 2^29, f has 24 significant bits); + g and · 1.25 stay exact.
    Some(((f64::from(xpc) * f + g) * m).floor() as i32)
}
