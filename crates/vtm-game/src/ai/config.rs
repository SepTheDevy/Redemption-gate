//! AI configurations: the effective parameters of a `.nai` class as behaviour data (`ai` §2; the file and its value
//! rules are `ai`, parsed by [`vtm_formats::ent::ai::AiClass`]).

use vtm_formats::ent::ai::{AiClass, Param};
use vtm_formats::ent::common::name_text;

use super::consts::Mode;

/// A discipline of the class with its level (file order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassDiscipline {
    /// The name as written in the file.
    pub name: String,
    pub level: i32,
}

/// The parameters of an AI class, rates in ms.
#[derive(Clone, Debug, PartialEq)]
pub struct AiConfig {
    /// The class file name as the template names it (e.g. `guard.nai`).
    pub file: String,
    pub behavior_class: i32,
    pub search_style: i32,
    pub search_dist: f32,
    pub search_rate: i32,
    pub interest_num: i32,
    pub wander_radius: f32,
    pub wakeup_delay: i32,
    pub attack_type: i32,
    pub attack_flags: u32,
    pub attack_rate: i32,
    pub attack_alt: f32,
    pub move_type: i32,
    pub move_flags: u32,
    pub move_dist: f32,
    pub move_rate: i32,
    pub chase_dist: f32,
    pub chase_rate: i32,
    pub mind_flags: u32,
    pub very_low_health: f32,
    pub low_health: f32,
    pub low_blood: f32,
    pub high_damage: f32,
    pub disc_heal_rate: i32,
    pub disc_buff_rate: i32,
    pub disc_damage_rate: i32,
    pub disc_buff_percent: f32,
    pub disc_damage_percent: f32,
    pub disciplines: Vec<ClassDiscipline>,
}

fn int(c: &AiClass, key: &str) -> i32 {
    match c.param(key) {
        Some(Param::Int(v)) => v,
        Some(Param::Hex(v)) => v as i32,
        Some(Param::Real(v)) => v as i32,
        None => 0,
    }
}

fn hex(c: &AiClass, key: &str) -> u32 {
    match c.param(key) {
        Some(Param::Hex(v)) => v,
        Some(Param::Int(v)) => v as u32,
        _ => 0,
    }
}

fn real(c: &AiClass, key: &str) -> f32 {
    match c.param(key) {
        Some(Param::Real(v)) => v,
        Some(Param::Int(v)) => v as f32,
        Some(Param::Hex(v)) => v as f32,
        None => 0.0,
    }
}

impl AiConfig {
    /// The configuration of a parsed class.
    pub fn from_class(file: &str, c: &AiClass) -> AiConfig {
        AiConfig {
            file: file.to_string(),
            behavior_class: int(c, "behaviorClass"),
            search_style: int(c, "searchStyle"),
            search_dist: real(c, "searchDist"),
            search_rate: int(c, "searchRate"),
            interest_num: int(c, "interestNum"),
            wander_radius: real(c, "wanderRadius"),
            wakeup_delay: int(c, "wakeupDelay"),
            attack_type: int(c, "attackType"),
            attack_flags: hex(c, "attackFlags"),
            attack_rate: int(c, "attackRate"),
            attack_alt: real(c, "attackAlt"),
            move_type: int(c, "moveType"),
            move_flags: hex(c, "moveFlags"),
            move_dist: real(c, "moveDist"),
            move_rate: int(c, "moveRate"),
            chase_dist: real(c, "chaseDist"),
            chase_rate: int(c, "chaseRate"),
            mind_flags: hex(c, "mindFlags"),
            very_low_health: real(c, "verylowhealth"),
            low_health: real(c, "lowhealth"),
            low_blood: real(c, "lowblood"),
            high_damage: real(c, "highdamage"),
            disc_heal_rate: int(c, "discHealRate"),
            disc_buff_rate: int(c, "discBuffRate"),
            disc_damage_rate: int(c, "discDamageRate"),
            disc_buff_percent: real(c, "discBuffPercent"),
            disc_damage_percent: real(c, "discDamagePercent"),
            disciplines: c
                .disciplines
                .iter()
                .map(|d| ClassDiscipline {
                    name: name_text(&d.name),
                    level: d.level,
                })
                .collect(),
        }
    }

    /// A configuration with the defaults of every key, for tests.
    pub fn defaults(file: &str) -> AiConfig {
        let c = AiClass::parse(b"", &Default::default());
        AiConfig::from_class(file, &c)
    }

    /// The start mode of a non-player actor: behaviour class 1 pedestrian walker, 3 flyer, 4 idle, any other
    /// value enemy search.
    pub fn start_mode(&self) -> Mode {
        match self.behavior_class {
            1 => Mode::PedWander,
            3 => Mode::PedFly,
            4 => Mode::Idle,
            _ => Mode::EnemySearch,
        }
    }

    /// The start mode of an actor or player: players `AI_MODE_PARTY`.
    pub fn start_mode_for(&self, player: bool) -> Mode {
        if player {
            Mode::Party
        } else {
            self.start_mode()
        }
    }

    /// Guard-style search and reactions (`searchStyle` 1, §4.2, §6).
    pub fn guard_style(&self) -> bool {
        self.search_style == 1
    }

    /// `attackFlags` bit 0x1: runs when it chases.
    pub fn runs_to_chase(&self) -> bool {
        self.attack_flags & 0x1 != 0
    }

    /// The quick slots of the class disciplines for a non-player actor: slots 0..5 in the reverse of the file
    /// order (the last line gets 0); earlier lines get none. Pairs (index into [`AiConfig::disciplines`], slot).
    pub fn quick_slots(&self) -> Vec<(usize, Option<i32>)> {
        let n = self.disciplines.len();
        (0..n)
            .map(|i| {
                let from_end = (n - 1 - i) as i32;
                (i, (from_end <= 5).then_some(from_end))
            })
            .collect()
    }
}
