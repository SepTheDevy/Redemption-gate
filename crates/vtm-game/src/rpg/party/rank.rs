//! Actor types, ranks, rank titles and rank bonuses.

/// The `ACTOR_TYPE_*` value of a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActorType {
    Vampire,
    Ghoul,
    Human,
    Monster,
}

impl ActorType {
    /// The type of an `ACTOR_TYPE_*` value; values outside 0..3 count as monsters (the record keeps 0..3 only).
    pub fn from_value(v: i32) -> ActorType {
        match v {
            0 => ActorType::Vampire,
            1 => ActorType::Ghoul,
            2 => ActorType::Human,
            _ => ActorType::Monster,
        }
    }

    pub fn value(self) -> i32 {
        match self {
            ActorType::Vampire => 0,
            ActorType::Ghoul => 1,
            ActorType::Human => 2,
            ActorType::Monster => 3,
        }
    }

    /// The pool a rank bonus and a cast use: mana for a human, blood for every other type.
    pub fn uses_mana(self) -> bool {
        self == ActorType::Human
    }
}

/// The highest rank.
pub const MAX_RANK: u8 = 4;

/// The total experience from which each rank 0..4 holds, the same for every actor type but the monster.
pub const RANK_FROM: [i32; 5] = [0, 5_000, 10_000, 50_000, 200_000];

/// The thresholds of a type: a monster-type player has a fourth column whose thresholds are all 0.
pub fn thresholds(ty: ActorType) -> [i32; 5] {
    if ty == ActorType::Monster {
        [0; 5]
    } else {
        RANK_FROM
    }
}

/// The rank of a total experience: the highest rank whose threshold is not above it, the total compared with
/// the thresholds as single-precision numbers (rev 5). A monster-type player is always rank 4 (rev 5, D) and so
/// never ranks up.
pub fn rank_of(ty: ActorType, total: i32) -> u8 {
    let t = total as f32;
    thresholds(ty)
        .iter()
        .rposition(|&from| t >= from as f32)
        .unwrap_or(0) as u8
}

/// The string-table key of the rank title of a type and rank; `None` for a rank above 4. A monster's title key
/// is empty (rev 5): its title is the empty text.
pub fn title_key(ty: ActorType, rank: u8) -> Option<&'static str> {
    const VAMPIRE: [&str; 5] = [
        "UI_STATUS_FLEDGELING",
        "UI_STATUS_NEONATE",
        "UI_STATUS_ANCILLAE",
        "UI_STATUS_ELDER",
        "UI_STATUS_METHUSELAH",
    ];
    const GHOUL: [&str; 5] = [
        "UI_STATUS_GHOUL0",
        "UI_STATUS_GHOUL1",
        "UI_STATUS_GHOUL2",
        "UI_STATUS_GHOUL3",
        "UI_STATUS_GHOUL4",
    ];
    const HUMAN: [&str; 5] = [
        "UI_STATUS_HUMAN0",
        "UI_STATUS_HUMAN1",
        "UI_STATUS_HUMAN2",
        "UI_STATUS_HUMAN3",
        "UI_STATUS_HUMAN4",
    ];
    let table = match ty {
        ActorType::Vampire => &VAMPIRE,
        ActorType::Ghoul => &GHOUL,
        ActorType::Human => &HUMAN,
        ActorType::Monster => &[""; 5],
    };
    table.get(usize::from(rank)).copied()
}

/// The bonuses of reaching a rank: added to the blood pool (mana pool for a human) and to the maximum health.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RankBonus {
    pub pool: i32,
    pub health: i32,
}

/// The bonuses of the rank reached (1..4) for a type; `None` for rank 0 or a rank above 4; a monster's are 0 (rev 5;
/// it never ranks up).
pub fn bonus(ty: ActorType, rank: u8) -> Option<RankBonus> {
    const VAMPIRE: [(i32, i32); 4] = [(20, 20), (20, 30), (30, 50), (40, 100)];
    const GHOUL: [(i32, i32); 4] = [(10, 25), (10, 40), (15, 75), (20, 150)];
    const HUMAN: [(i32, i32); 4] = [(20, 20), (40, 40), (60, 60), (80, 80)];
    let table = match ty {
        ActorType::Vampire => &VAMPIRE,
        ActorType::Ghoul => &GHOUL,
        ActorType::Human => &HUMAN,
        ActorType::Monster => &[(0, 0); 4],
    };
    let i = usize::from(rank).checked_sub(1)?;
    table
        .get(i)
        .map(|&(pool, health)| RankBonus { pool, health })
}
