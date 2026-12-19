//! Modes, stances, the AI master flag bits and the class mind-flag bits (`ai` §3.2, §11.2; `natives codex` §14;
//! `natives actor` §6.2, §8).
//!
//! The mode values are those `AIGetMode` returns. The master flag bits and the mind flag bits are the
//! Codex constants `AIMAIN_FLAG_*` and `AIMIND_FLAG_*` (data): [`MainBits::from_constants`] and
//! [`MindBits::from_constants`] resolve them by name from the class `Codex`.

/// A brain's mode, with the value `AIGetMode` returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Party,
    Pet,
    Enemy,
    EnemySearch,
    Asleep,
    Neutral,
    PedWander,
    PedFly,
    Frenzied,
    Mesmerized,
    Dazed,
    Afraid,
    Possessing,
    Majesty,
    Idle,
    /// The mode without a Codex constant of §4.4.
    Pursuit,
}

impl Mode {
    /// The value `AIGetMode` returns.
    pub fn value(self) -> i32 {
        match self {
            Mode::Party => 1,
            Mode::Pet => 2,
            Mode::Enemy => 3,
            Mode::EnemySearch => 4,
            Mode::Asleep => 5,
            Mode::Neutral => 6,
            Mode::PedWander => 7,
            Mode::PedFly => 8,
            Mode::Frenzied => 9,
            Mode::Mesmerized => 10,
            Mode::Dazed => 11,
            Mode::Afraid => 12,
            Mode::Possessing => 13,
            Mode::Majesty => 14,
            Mode::Idle => 15,
            Mode::Pursuit => 16,
        }
    }

    /// The mode of a value, `None` for a value no mode has.
    pub fn from_value(v: i32) -> Option<Mode> {
        ALL_MODES.iter().copied().find(|m| m.value() == v)
    }

    /// The effect modes in their order of strength: frenzied > mesmerised > dazed > afraid > majesty; `None`
    /// for the other modes.
    pub fn effect_rank(self) -> Option<u8> {
        match self {
            Mode::Frenzied => Some(5),
            Mode::Mesmerized => Some(4),
            Mode::Dazed => Some(3),
            Mode::Afraid => Some(2),
            Mode::Majesty => Some(1),
            _ => None,
        }
    }

    /// The modes in which a controlled or dominated actor still thinks.
    pub fn thinks_when_controlled(self) -> bool {
        matches!(
            self,
            Mode::Frenzied | Mode::Mesmerized | Mode::Dazed | Mode::Afraid
        )
    }
}

/// Every mode, in value order.
pub const ALL_MODES: [Mode; 16] = [
    Mode::Party,
    Mode::Pet,
    Mode::Enemy,
    Mode::EnemySearch,
    Mode::Asleep,
    Mode::Neutral,
    Mode::PedWander,
    Mode::PedFly,
    Mode::Frenzied,
    Mode::Mesmerized,
    Mode::Dazed,
    Mode::Afraid,
    Mode::Possessing,
    Mode::Majesty,
    Mode::Idle,
    Mode::Pursuit,
];

/// A party member's stance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stance {
    Attack,
    #[default]
    Neutral,
    Defend,
}

impl Stance {
    /// The stance of a slot value: 0 attack, 2 defend, anything else neutral.
    pub fn from_value(v: i32) -> Stance {
        match v {
            0 => Stance::Attack,
            2 => Stance::Defend,
            _ => Stance::Neutral,
        }
    }

    /// Follow distance factor f.
    pub fn follow(self) -> f32 {
        match self {
            Stance::Attack => 2.5,
            Stance::Neutral => 1.0,
            Stance::Defend => 0.8,
        }
    }

    /// Leash factor (× the break-off distance 500, §11.4).
    pub fn leash(self) -> f32 {
        match self {
            Stance::Attack => 2.5,
            Stance::Neutral => 1.0,
            Stance::Defend => 0.4,
        }
    }

    /// Factor of the low / very-low health and low blood thresholds.
    pub fn health(self) -> f32 {
        match self {
            Stance::Attack => 1.2,
            Stance::Neutral => 1.0,
            Stance::Defend => 0.75,
        }
    }

    /// Factor of the high damage threshold.
    pub fn high_damage(self) -> f32 {
        match self {
            Stance::Attack => 0.8,
            Stance::Neutral => 1.0,
            Stance::Defend => 1.8,
        }
    }

    /// Factor of the buff chance and of the blood reserve 30 / s.
    pub fn buff(self) -> f32 {
        match self {
            Stance::Attack => 1.2,
            Stance::Neutral => 1.0,
            Stance::Defend => 0.7,
        }
    }

    /// Factor of the damage-discipline chance.
    pub fn damage(self) -> f32 {
        match self {
            Stance::Attack => 1.25,
            Stance::Neutral => 1.0,
            Stance::Defend => 0.5,
        }
    }

    /// Looks for enemies itself.
    pub fn searches(self) -> bool {
        self == Stance::Attack
    }

    /// Joins a party alert.
    pub fn joins_alerts(self) -> bool {
        self != Stance::Defend
    }
}

/// The bits of the AI master flag word. `PAUSED` is 1 and the unnamed stop bit 4; the others
/// come from the Codex constants (0 when the class has no such constant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainBits {
    pub paused: u32,
    /// The unnamed bit that also stops all thinking.
    pub stop_all: u32,
    pub stop_peds: u32,
    pub stop_fly_peds: u32,
    pub no_enemy_search: u32,
    pub no_guard_search: u32,
    pub no_party_search: u32,
    pub no_enemy_combat: u32,
    pub no_party_combat: u32,
    pub no_enemy_cast: u32,
    pub no_party_cast: u32,
    /// The group pairs of `ai` §7.2 rev 10 ("AI flags that block casting"): heal, buff, damage, special.
    pub no_enemy_cast_heal: u32,
    pub no_party_cast_heal: u32,
    pub no_enemy_cast_buff: u32,
    pub no_party_cast_buff: u32,
    pub no_enemy_cast_damage: u32,
    pub no_party_cast_damage: u32,
    pub no_enemy_cast_special: u32,
    pub no_party_cast_special: u32,
}

impl Default for MainBits {
    /// Only the two bits the spec gives by value; every named bit 0.
    fn default() -> MainBits {
        MainBits {
            paused: 1,
            stop_all: 4,
            stop_peds: 0,
            stop_fly_peds: 0,
            no_enemy_search: 0,
            no_guard_search: 0,
            no_party_search: 0,
            no_enemy_combat: 0,
            no_party_combat: 0,
            no_enemy_cast: 0,
            no_party_cast: 0,
            no_enemy_cast_heal: 0,
            no_party_cast_heal: 0,
            no_enemy_cast_buff: 0,
            no_party_cast_buff: 0,
            no_enemy_cast_damage: 0,
            no_party_cast_damage: 0,
            no_enemy_cast_special: 0,
            no_party_cast_special: 0,
        }
    }
}

impl MainBits {
    /// Resolves the named bits from `(name, value)` pairs of the class `Codex` (`AIMAIN_FLAG_<NAME>`).
    pub fn from_constants<'a>(consts: impl IntoIterator<Item = (&'a str, i32)>) -> MainBits {
        let mut b = MainBits::default();
        for (name, v) in consts {
            let Some(s) = name.strip_prefix("AIMAIN_FLAG_") else {
                continue;
            };
            let v = v as u32;
            match s {
                "PAUSED" => b.paused = v,
                "STOPPEDS" => b.stop_peds = v,
                "STOPFLYPEDS" => b.stop_fly_peds = v,
                "NOENEMYSEARCH" => b.no_enemy_search = v,
                "NOGUARDSEARCH" => b.no_guard_search = v,
                "NOPARTYSEARCH" => b.no_party_search = v,
                "NOENEMYCOMBAT" => b.no_enemy_combat = v,
                "NOPARTYCOMBAT" => b.no_party_combat = v,
                "NOENEMYCAST" => b.no_enemy_cast = v,
                "NOPARTYCAST" => b.no_party_cast = v,
                "NOENEMYCASTHEAL" => b.no_enemy_cast_heal = v,
                "NOPARTYCASTHEAL" => b.no_party_cast_heal = v,
                "NOENEMYCASTBUFF" => b.no_enemy_cast_buff = v,
                "NOPARTYCASTBUFF" => b.no_party_cast_buff = v,
                "NOENEMYCASTDAMAGE" => b.no_enemy_cast_damage = v,
                "NOPARTYCASTDAMAGE" => b.no_party_cast_damage = v,
                "NOENEMYCASTSPECIAL" => b.no_enemy_cast_special = v,
                "NOPARTYCASTSPECIAL" => b.no_party_cast_special = v,
                _ => {}
            }
        }
        b
    }

    /// The flag word after the game options are applied: each of the four party group bits
    /// set when its option (`CastHealing`, `CastBuff`, `CastDamage`, `CastSpecial`) is off and cleared when it is on;
    /// 0x100 set while `UseQuickDisc` is on and 0x200 while `UseQuickItems` is on, cleared otherwise. Every other bit
    /// is kept.
    pub fn with_options(&self, word: u32, o: &AiOptions) -> u32 {
        let mut w = word;
        let mut put = |bit: u32, on: bool| {
            if on {
                w |= bit;
            } else {
                w &= !bit;
            }
        };
        put(self.no_party_cast_heal, !o.cast_healing);
        put(self.no_party_cast_buff, !o.cast_buff);
        put(self.no_party_cast_damage, !o.cast_damage);
        put(self.no_party_cast_special, !o.cast_special);
        put(QUICK_DISC_BIT, o.use_quick_disc);
        put(QUICK_ITEMS_BIT, o.use_quick_items);
        w
    }
}

/// The option bit that limits a player character's AI to its quick-slot disciplines.
pub const QUICK_DISC_BIT: u32 = 0x100;
/// The option bit that limits a player character's AI to its belt items.
pub const QUICK_ITEMS_BIT: u32 = 0x200;

/// The game options behind the AI flag word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiOptions {
    pub use_quick_disc: bool,
    pub use_quick_items: bool,
    pub cast_healing: bool,
    pub cast_buff: bool,
    pub cast_damage: bool,
    pub cast_special: bool,
}

impl Default for AiOptions {
    fn default() -> AiOptions {
        AiOptions {
            use_quick_disc: false,
            use_quick_items: false,
            cast_healing: true,
            cast_buff: true,
            cast_damage: true,
            cast_special: true,
        }
    }
}

/// The class mind-flag bits (`AIMIND_FLAG_*`, `natives actor` §6.2) and the pedestrian bit 0x1000.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MindBits {
    pub no_mesmerized: u32,
    pub no_afraid: u32,
    pub no_dazed: u32,
    pub no_majesty: u32,
    pub no_possessed: u32,
}

/// Mind flag 0x1000: a pedestrian runs and re-thinks sooner.
pub const MIND_FAST_PED: u32 = 0x1000;

impl Default for MindBits {
    /// No immunity bit known (every bit 0).
    fn default() -> MindBits {
        MindBits {
            no_mesmerized: 0,
            no_afraid: 0,
            no_dazed: 0,
            no_majesty: 0,
            no_possessed: 0,
        }
    }
}

impl MindBits {
    /// Resolves the bits from `(name, value)` pairs of the class `Codex` (`AIMIND_FLAG_<NAME>`).
    pub fn from_constants<'a>(consts: impl IntoIterator<Item = (&'a str, i32)>) -> MindBits {
        let mut b = MindBits::default();
        for (name, v) in consts {
            let Some(s) = name.strip_prefix("AIMIND_FLAG_") else {
                continue;
            };
            let v = v as u32;
            match s {
                "NOMESMERIZED" => b.no_mesmerized = v,
                "NOAFRAID" => b.no_afraid = v,
                "NODAZED" => b.no_dazed = v,
                "NOMAJESTY" => b.no_majesty = v,
                "NOPOSSESSED" => b.no_possessed = v,
                _ => {}
            }
        }
        b
    }

    /// The immunity bit of an effect mode: mesmerised, afraid, dazed, majesty; 0 for the other modes.
    pub fn bit_of(&self, mode: Mode) -> u32 {
        match mode {
            Mode::Mesmerized => self.no_mesmerized,
            Mode::Afraid => self.no_afraid,
            Mode::Dazed => self.no_dazed,
            Mode::Majesty => self.no_majesty,
            _ => 0,
        }
    }
}

/// `TEAM_NONE`.
pub const TEAM_NONE: i32 = 8;
/// `TEAM_PEDESTRIANS`.
pub const TEAM_PEDESTRIANS: i32 = 10;
/// `TEAM_LAWMEN`.
pub const TEAM_LAWMEN: i32 = 11;

/// Effect types the AI reads or changes.
pub mod effect {
    /// Healing item effects.
    pub const HEAL_A: i32 = 9;
    pub const HEAL_B: i32 = 10;
    /// Hiding level.
    pub const HIDE: i32 = 19;
    /// Detection level.
    pub const DETECT: i32 = 20;
    /// `ef_wanted`.
    pub const WANTED: i32 = 22;
    pub const MESMERIZED: i32 = 23;
    pub const AFRAID: i32 = 25;
    pub const DAZED: i32 = 26;
    pub const PET: i32 = 27;
    pub const POSSESSION: i32 = 28;
    /// Discipline cost factor.
    pub const COST: i32 = 31;
    pub const MAJESTY: i32 = 32;
    /// Team override.
    pub const TEAM: i32 = 35;
}

/// Fixed values of the rules.
pub mod fixed {
    /// Break-off (leash) distance.
    pub const BREAK_OFF: f32 = 500.0;
    /// Feeding discipline interval and chance.
    pub const FEED_RATE_MS: u64 = 12_000;
    pub const FEED_CHANCE: f64 = 0.5;
    /// Healing and blood item intervals.
    pub const ITEM_RATE_MS: u64 = 2_000;
    /// Hide and summon and sense intervals after a cast.
    pub const HIDE_RATE_MS: u64 = 20_000;
    pub const SUMMON_RATE_MS: u64 = 45_000;
    pub const SENSE_RATE_MS: u64 = 45_000;
    /// The search step and its wait with the switch-off bit.
    pub const SEARCH_MS: u64 = 500;
    pub const SEARCH_OFF_MS: u64 = 1_000;
    /// The threat radius of the fight decisions.
    pub const THREAT_RADIUS: f32 = 512.0;
    /// Event radii.
    pub const R_ATTACKED: f32 = 2_000.0;
    pub const R_AGGRESSION: f32 = 2_000.0;
    pub const R_CAST_AGGRESSION: f32 = 1_000.0;
    pub const R_FEAR: f32 = 1_500.0;
    pub const R_FEED_ALARM: f32 = 2_000.0;
    pub const R_FRENZY: f32 = 1_000.0;
    pub const R_ATTACK: f32 = 500.0;
    pub const R_CAST: f32 = 500.0;
    pub const R_STEP_ASIDE: f32 = 120.0;
    /// `ef_wanted` given by a guard.
    pub const WANTED_MS: u32 = 120_000;
    /// The give-up time of a fight and the pursuit limit.
    pub const GIVE_UP_MS: u64 = 6_000;
    pub const PURSUIT_MS: u64 = 10_000;
    /// Home rules.
    pub const HOME_FLOOR_DEPTH: f32 = 20.0;
    pub const HOME_NEAR: f32 = 40.0;
    /// Party rules.
    pub const PARTY_STEP_MS: u64 = 800;
    pub const OWN_SEARCH_MS: u64 = 300;
    pub const OWN_SEARCH_RADIUS: f32 = 2_500.0;
    pub const FOLLOW_GAP: f32 = 180.0;
    pub const ALERT_RANGE: f32 = 1_250.0;
    pub const ALERT_PICK_RANGE: f32 = 750.0;
    pub const ALERT_CHANCE: f64 = 0.66;
    /// Pets.
    pub const MAX_PETS: usize = 4;
    pub const PET_STEP_MS: u64 = 1_000;
    /// Idle fidget.
    pub const FIDGET_CHECK_MS: u64 = 4_000;
    pub const FIDGET_PAUSE_MS: u64 = 30_000;
    pub const FIDGET_CHANCE: f64 = 0.2;
    /// §8.4 rev 12: the first bark check of an afraid actor comes more than this after the entry.
    pub const FEAR_FIRST_CHECK_MS: u64 = 1_000;
}

/// The `public static final int` constants of the class `Codex` (`Codex.nob`, read as data) as `(name, value)` pairs,
/// for [`MainBits::from_constants`] and [`MindBits::from_constants`]; `None` when the class is not found.
pub fn codex_constants(res: &vtm_formats::archive::Resources) -> Option<Vec<(String, i32)>> {
    use vtm_script::host::classfile::{self, ConstValue};
    for (_, m) in res.all_archives() {
        if !m.file_name.eq_ignore_ascii_case(b"Codex.nob") {
            continue;
        }
        let entries = m.archive.entries();
        let i = entries
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(b"Codex.class"))?;
        let bytes = m.archive.member_bytes(i).ok()?;
        let info = classfile::parse(&bytes).ok()?;
        return Some(
            info.fields
                .into_iter()
                .filter_map(|f| match f.constant {
                    Some(ConstValue::Int(v)) => Some((f.name, v)),
                    _ => None,
                })
                .collect(),
        );
    }
    None
}
