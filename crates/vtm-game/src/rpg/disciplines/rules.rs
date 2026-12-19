//! The pure rules of `disciplines`: costs and requirements, the fizzle and resist decisions of the
//! shipped discipline scripts, the target table, the frenzy thresholds and the feeding
//! numbers.
//!
//! The fizzle and resist decisions are made by the shipped Java classes, which the script host runs unchanged; the
//! functions here state the same decisions as the spec does, for the headless replays and the AI's estimates. They
//! take the draws from a [`Draws`] source in the order the scripts take them.

use vtm_formats::ent::clans::PREDEFINED;

/// `ACTOR_STAT_*` indices (the `effects.ned` / `game.ndd` header lists).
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
    pub const FRENZY_RATING: i32 = 14;
    pub const BLOOD_RATING: i32 = 15;
    pub const BLOOD_POOL: i32 = 16;
    pub const MANA: i32 = 17;
    pub const MANA_POOL: i32 = 18;
}

/// `effects.ned` effect types the engine acts on.
pub mod kind {
    pub const BSTI: u32 = 1;
    pub const BSTOT: u32 = 2;
    pub const STAT: u32 = 3;
    pub const BSOI: u32 = 4;
    pub const BSOOT: u32 = 5;
    pub const SOAK: u32 = 6;
    pub const DI: u32 = 7;
    pub const DOT: u32 = 8;
    pub const HI: u32 = 9;
    pub const HOT: u32 = 10;
    pub const MOVESPEED: u32 = 17;
    pub const ATTACKSPEED: u32 = 18;
    pub const MESMERIZED: u32 = 23;
    pub const FRENZY: u32 = 24;
    pub const AFRAID: u32 = 25;
    pub const DAZED: u32 = 26;
    pub const PET: u32 = 27;
    pub const POSSESSING: u32 = 28;
    pub const BLOODCOST: u32 = 31;
    pub const MAJESTY: u32 = 32;
    pub const IMMOBILIZE: u32 = 33;
    pub const FEEDPROT: u32 = 34;

    /// Act once at the start and end at the next update.
    pub fn is_one_shot(k: u32) -> bool {
        matches!(k, BSTI | BSOI | DI | HI)
    }

    /// Act every `tick` ms from the first update after the start.
    pub fn is_over_time(k: u32) -> bool {
        matches!(k, BSTOT | BSOOT | DOT | HOT)
    }

    /// The AI-mode types.
    pub fn is_ai_mode(k: u32) -> bool {
        matches!(k, MESMERIZED | AFRAID | DAZED | PET | POSSESSING | MAJESTY)
    }

    /// The start value s of the combined value: 1 for the factor types.
    pub fn start_value(k: u32) -> f64 {
        if matches!(k, 17 | 18 | 29 | 30 | 31) || (36..=40).contains(&k) {
            1.0
        } else {
            0.0
        }
    }
}

/// System effect names (`effects.ned`; §2.3, §6, §7, §8).
pub mod effect {
    pub const DECREASE_BLOOD: &str = "ef_decreaseblood";
    pub const INCREASE_BLOOD: &str = "ef_increaseblood";
    pub const DECREASE_MANA: &str = "ef_decreasemana";
    pub const INCREASE_FRENZY: &str = "ef_increasefrenzy";
    pub const DECREASE_FRENZY: &str = "ef_decreasefrenzy";
    pub const DECREASE_FRENZY_FAST: &str = "ef_decreasefrenzyfast";
    pub const INCREASE_BLOOD_OT: &str = "ef_increasebloodot";
    pub const INCREASE_MANA_OT: &str = "ef_increasemanaot";
    pub const FRENZY: &str = "ef_frenzy";
    pub const FRZ_STRENGTH: &str = "ef_frz_strength";
    pub const FRZ_DEXTERITY: &str = "ef_frz_dexterity";
    pub const RESTRAIN: &str = "ef_restrain";
}

/// Clan ids of `GetActorClanId`: 1..15 in the order of `clans` §2.
pub fn clan_id(name: &str) -> i32 {
    PREDEFINED
        .iter()
        .position(|c| c.eq_ignore_ascii_case(name))
        .map_or(-1, |i| i as i32 + 1)
}

/// The fizzle threshold p_L: the single-precision value of (5 − L) / 100.
pub fn fizzle_threshold(level: i32) -> f32 {
    (5 - level) as f32 / 100.0
}

/// Whether a fizzle draw U fizzles a cast at level L: U < p_L.
pub fn fizzles(u: f64, level: i32) -> bool {
    u < f64::from(fizzle_threshold(level))
}

/// Whether a recorded requirement holds: v > 0 needs stat ≥ v, v ≤ 0 needs stat ≤ −v.
pub fn requirement_holds(stat_value: f32, v: f32) -> bool {
    if v > 0.0 {
        stat_value >= v
    } else {
        stat_value <= -v
    }
}

/// The cost of a cast: c_L × F.
pub fn cast_cost(c: u32, factor: f32) -> f32 {
    c as f32 * factor
}

/// Mind flags of the target's AI class that resist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MindFlag {
    NoMesmerized,
    NoAfraid,
    NoDazed,
    NoMajesty,
    NoPossessed,
}

/// One side of a resist roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Term {
    Stat(i32),
    /// (a + b) / 2.
    Mean(i32, i32),
}

/// The resist rule of a discipline class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResistRule {
    pub class: &'static str,
    pub mind: Option<MindFlag>,
    /// GENERATION(T) ≥ GENERATION(C) must hold for the roll.
    pub generation_test: bool,
    /// The target side x of the roll; `None` for DrawingOutBeast (no roll).
    pub target: Option<Term>,
    /// The caster side stat y.
    pub caster: i32,
    /// Clans (names) for which k = 0.5.
    pub half: &'static [&'static str],
    /// QuellBeast: a target of the caster's team never resists.
    pub own_team_never_resists: bool,
}

const fn rule(
    class: &'static str,
    mind: Option<MindFlag>,
    generation_test: bool,
    target: Option<Term>,
    caster: i32,
    half: &'static [&'static str],
) -> ResistRule {
    ResistRule {
        class,
        mind,
        generation_test,
        target,
        caster,
        half,
        own_team_never_resists: false,
    }
}

const TOR: &[&str] = &["toreador"];
const TREM_MAL: &[&str] = &["tremere", "malkavian"];
const TOR_MAL: &[&str] = &["toreador", "malkavian"];
const MAL: &[&str] = &["malkavian"];

/// The 15 rolling classes of §4.3.
pub const RESIST_RULES: [ResistRule; 15] = {
    use MindFlag::*;
    use Term::*;
    use stat::*;
    [
        rule(
            "DisciplineAwe",
            Some(NoMesmerized),
            false,
            Some(Stat(PERCEPTION)),
            CHARISMA,
            TOR,
        ),
        rule(
            "DisciplineCommand",
            Some(NoPossessed),
            true,
            Some(Stat(WITS)),
            MANIPULATION,
            TREM_MAL,
        ),
        rule(
            "DisciplineMesmerize",
            Some(NoMesmerized),
            true,
            Some(Stat(WITS)),
            MANIPULATION,
            TREM_MAL,
        ),
        rule(
            "DisciplinePossession",
            Some(NoPossessed),
            true,
            Some(Stat(WITS)),
            CHARISMA,
            TREM_MAL,
        ),
        rule(
            "DisciplineTheForgetfulMind",
            Some(NoDazed),
            true,
            Some(Stat(WITS)),
            WITS,
            TREM_MAL,
        ),
        rule(
            "DisciplineDreadGaze",
            Some(NoAfraid),
            false,
            Some(Stat(WITS)),
            CHARISMA,
            TOR_MAL,
        ),
        rule(
            "DisciplineEntrancement",
            Some(NoPossessed),
            false,
            Some(Stat(WITS)),
            APPEARANCE,
            TOR_MAL,
        ),
        rule(
            "DisciplineEyesOfTheSerpent",
            Some(NoMesmerized),
            false,
            Some(Stat(WITS)),
            WITS,
            MAL,
        ),
        rule(
            "DisciplineVoiceOfMadness",
            Some(NoAfraid),
            false,
            Some(Stat(WITS)),
            MANIPULATION,
            MAL,
        ),
        ResistRule {
            own_team_never_resists: true,
            ..rule(
                "DisciplineQuellBeast",
                Some(NoDazed),
                false,
                Some(Stat(WITS)),
                MANIPULATION,
                MAL,
            )
        },
        rule(
            "DisciplineTheHaunting",
            Some(NoAfraid),
            false,
            Some(Mean(PERCEPTION, WITS)),
            MANIPULATION,
            &[],
        ),
        rule(
            "DisciplineAtrophy",
            None,
            false,
            Some(Mean(STAMINA, DEXTERITY)),
            INTELLIGENCE,
            &[],
        ),
        rule(
            "DisciplineTurnToDust",
            None,
            false,
            Some(Mean(STAMINA, WITS)),
            INTELLIGENCE,
            &[],
        ),
        rule(
            "DisciplinePassion",
            None,
            false,
            Some(Stat(HUMANITY)),
            CHARISMA,
            &[],
        ),
        rule("DisciplineDrawingOutBeast", None, false, None, 0, &[]),
    ]
};

/// The resist rule of a class, `None` for a class without a resist test.
pub fn resist_rule(class: &str) -> Option<&'static ResistRule> {
    RESIST_RULES.iter().find(|r| r.class == class)
}

/// The classes without a fizzle draw.
pub fn has_fizzle_draw(class: &str) -> bool {
    !matches!(
        class,
        "DisciplineFeed" | "DisciplineKiss" | "DisciplineNuke"
    )
}

/// A source of script draws (`Math.random()` results), in call order.
pub trait Draws {
    fn next(&mut self) -> f64;
}

/// What the scripts see of the caster and the target for the resist decision.
pub trait ResistView {
    /// Current stat value (`GetActorStat`).
    fn stat(&self, who: Side, s: i32) -> f32;
    /// `GetActorClanId` of the target.
    fn target_clan(&self) -> i32;
    /// Whether the target's AI class has the mind flag.
    fn target_mind(&self, f: MindFlag) -> bool;
    /// Whether the target is a vampire or ghoul (DrawingOutBeast).
    fn target_is_vampire_or_ghoul(&self) -> bool;
    /// Whether the target is of the caster's team (QuellBeast).
    fn same_team(&self) -> bool;
}

/// Caster or target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Caster,
    Target,
}

/// The decision of a discipline script at its cast point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptDecision {
    Fizzled,
    /// Resisted without a roll (mind flag, generation test, DrawingOutBeast).
    ResistedNoRoll,
    /// Resisted by the roll.
    ResistedRoll,
    Succeeded,
}

impl ScriptDecision {
    pub fn resisted(self) -> bool {
        matches!(
            self,
            ScriptDecision::ResistedNoRoll | ScriptDecision::ResistedRoll
        )
    }
}

fn term(v: &dyn ResistView, t: Term) -> f64 {
    match t {
        Term::Stat(s) => f64::from(v.stat(Side::Target, s)),
        Term::Mean(a, b) => {
            (f64::from(v.stat(Side::Target, a)) + f64::from(v.stat(Side::Target, b))) / 2.0
        }
    }
}

/// The resist decision after a passed fizzle test: `None` for a class without a resist test, else whether it
/// was resisted (`true`) and by which path. Takes the two roll draws (U1 first) only when the roll is made.
pub fn resist(class: &str, v: &dyn ResistView, d: &mut dyn Draws) -> Option<ScriptDecision> {
    let r = resist_rule(class)?;
    if r.own_team_never_resists && v.same_team() {
        return Some(ScriptDecision::Succeeded);
    }
    let Some(target) = r.target else {
        // DrawingOutBeast: resisted unless T is a vampire or ghoul.
        return Some(if v.target_is_vampire_or_ghoul() {
            ScriptDecision::Succeeded
        } else {
            ScriptDecision::ResistedNoRoll
        });
    };
    if r.mind.is_some_and(|f| v.target_mind(f)) {
        return Some(ScriptDecision::ResistedNoRoll);
    }
    if r.generation_test
        && v.stat(Side::Target, stat::GENERATION) < v.stat(Side::Caster, stat::GENERATION)
    {
        return Some(ScriptDecision::ResistedNoRoll);
    }
    let clan = v.target_clan();
    let k = if r.half.iter().any(|c| clan_id(c) == clan) {
        0.5
    } else {
        1.0
    };
    let u1 = d.next();
    let u2 = d.next();
    let x = term(v, target) * k;
    let y = f64::from(v.stat(Side::Caster, r.caster));
    Some(if u1 * x < u2 * y {
        ScriptDecision::Succeeded
    } else {
        ScriptDecision::ResistedRoll
    })
}

/// The whole decision of a discipline script at its cast point. A scroll cast (`THING_AF2_SCROLLCAST`)
/// takes no fizzle draw.
pub fn script_decision(
    class: &str,
    level: i32,
    scroll: bool,
    v: &dyn ResistView,
    d: &mut dyn Draws,
) -> ScriptDecision {
    if has_fizzle_draw(class) && !scroll && fizzles(d.next(), level) {
        return ScriptDecision::Fizzled;
    }
    resist(class, v, d).unwrap_or(ScriptDecision::Succeeded)
}

/// The probability that a roll U1·x < U2·y succeeds: y / (2x) for y ≤ x, else 1 − x / (2y).
pub fn roll_probability(x: f64, y: f64) -> f64 {
    if x <= 0.0 {
        return if y > 0.0 { 1.0 } else { 0.0 };
    }
    if y <= x {
        y / (2.0 * x)
    } else {
        1.0 - x / (2.0 * y)
    }
}

/// The target as the rules of §3.5 see it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TargetFacts {
    /// An item, weapon or armour thing.
    pub inventory_thing: bool,
    /// An actor or player.
    pub actor: bool,
    /// `THING_AF_TALKTO` or `THING_AF_PICKUP`.
    pub talk_or_pickup: bool,
    pub dead: bool,
    /// Same side (friend relation, m6-s-ai).
    pub friend: bool,
    /// A player or an actor whose AI has a target.
    pub engaged: bool,
    /// `THING_AF_NEUTRAL`.
    pub neutral: bool,
}

/// Whether the discipline's flags accept the target.
pub fn target_accepted(flags: u32, t: &TargetFacts) -> bool {
    use super::data::flag::*;
    let has = |f: u32| flags & f != 0;
    if t.inventory_thing {
        return has(TARGET_INVENTORY);
    }
    if !t.actor || t.talk_or_pickup {
        return false;
    }
    if t.dead {
        return match (t.engaged, t.friend) {
            (true, true) => has(TARGET_DEAD) && has(TARGET_FRIENDLY),
            (true, false) => has(TARGET_DEAD),
            (false, _) => false,
        };
    }
    if t.friend {
        return has(TARGET_FRIENDLY);
    }
    if t.neutral {
        return has(TARGET_ENEMY) && !has(OFFENSIVE);
    }
    has(TARGET_ENEMY)
}

/// Frenzy thresholds.
pub const FRENZY_ENTER: f32 = 100.0;
pub const FRENZY_LEAVE: f32 = 25.0;
pub const FRENZY_NEAR: f32 = 80.0;
/// The appearance loss chance on entering frenzy.
pub const FRENZY_APPEARANCE_CHANCE: f64 = 0.1;
/// The bit "decrement social on frenzy" of a clan's `weakns` field (`clans` §2, field 7; §7.2 rev 5: shipped only
/// by `gangrel`; neither the `flags` nor the `advant` field counts).
pub const WEAKNESS_SOCIAL_ON_FRENZY: u32 = 0x1;

/// Whether a clan with this `weakns` word loses appearance on entering frenzy; the world's
/// [`super::world::DisciplineWorld::loses_social_on_frenzy`] answers it for the actor's clan.
pub fn loses_social_on_frenzy(weaknesses: u32) -> bool {
    weaknesses & WEAKNESS_SOCIAL_ON_FRENZY != 0
}

/// Feeding numbers.
pub mod feeding {
    /// The feeding reach ρ of the `combat` §3.2 reach test: distance minus both collision radii.
    pub const REACH: f32 = 60.0;
    /// The reach is tested in the request and then every this many ms of the approach.
    pub const REACH_CHECK_MS: u64 = 250;
    /// A normal feed places the victim this far in front of the feeder.
    pub const NORMAL_DISTANCE: f32 = 60.0;
    /// A gentle feed places it this far.
    pub const GENTLE_DISTANCE: f32 = 75.0;
    /// Drain interval, and with `THING_AF_FASTDRINKER`.
    pub const DRAIN_MS: u64 = 1000;
    pub const FAST_DRAIN_MS: u64 = 500;
    /// Blood a victim loses per drain; the feeder gains this × `bloodrating`.
    pub const DRAIN: f32 = 3.0;
    /// A gentle feed stops before the victim's blood would reach this or less; a victim at it or below refuses.
    pub const GENTLE_FLOOR: f32 = 10.0;
    /// The chance of each feeding bark per drain (U_e < 0.1).
    pub const BARK_CHANCE: f64 = 0.1;
    /// §8.1: an approach of more than this many units runs.
    pub const RUN_DISTANCE: f32 = 300.0;
    /// §8.1: the chance of the feeder's `vox_feedchase` bark at the start of a running approach.
    pub const CHASE_BARK_CHANCE: f64 = 0.2;
    /// The AI feeder's stop time base, and a party member's.
    pub const AI_STOP_MS: f64 = 4000.0;
    pub const PARTY_STOP_MS: f64 = 9000.0;

    /// The resist chance of §8.2: 20·L + WITS(feeder) − WITS(victim) − V_feedprot, within [5, 95].
    pub fn chance(level: i32, wits_feeder: f32, wits_victim: f32, feedprot: f32) -> f32 {
        (20.0 * level as f32 + wits_feeder - wits_victim - feedprot).clamp(5.0, 95.0)
    }

    /// The feed goes ahead when 100·U_e ≤ chance (one engine draw).
    pub fn goes_ahead(u: f64, chance: f32) -> bool {
        100.0 * u <= f64::from(chance)
    }

    /// The kill threshold T of a stop: 25 / L for L > 0, else 25.
    pub fn kill_threshold(level: i32) -> f32 {
        if level > 0 { 25.0 / level as f32 } else { 25.0 }
    }

    /// Whether a victim with blood b is killed at a stop: never when b ≥ T; else killed when b < U_e·T.
    pub fn killed_at_stop(b: f32, u: f64, t: f32) -> bool {
        b < t && f64::from(b) < u * f64::from(t)
    }

    /// The kill probability 1 − b / T for b < T, else 0.
    pub fn kill_chance(b: f32, t: f32) -> f32 {
        if b < t { 1.0 - b / t } else { 0.0 }
    }
}
