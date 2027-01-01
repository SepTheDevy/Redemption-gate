//! Dark Ages 20th Anniversary pp. 184–185, 202, 322–323, 333, 339–340, 343–352.
//! Combat math is independent of the renderer, character sheets and initiative UI.
//! Where a summary table differs from the text, use the individual maneuver.
mod equipment;
#[cfg(test)]
mod ledger;
mod parts;
#[cfg(test)]
mod sample;
mod technique;
pub use equipment::{Contribution, Edge, Kit};
pub use parts::{
    CEILING, Cause, Causes, FIRE_SOAK, Field, GEAR, Ledger, Part, STANDARD, Tally, UNKNOWN, WEAPON,
};
pub use technique::{Technique, Trade};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    Sword,
    Dagger,
    Spear,
    Halberd,
    Battleaxe,
    Morningstar,
    Hammer,
    Feral,
    Unarmed,
    Bite,
    Talons,
    Staff,
    Scythe,
    Greatsword,
    Longbow,
    Crossbow,
    /// A long bone. As blunt as a staff, but swung with one hand.
    Club,
}
impl Weapon {
    pub fn natural(self) -> bool {
        matches!(
            self,
            Self::Bite | Self::Talons | Self::Feral | Self::Unarmed
        )
    }
}

/// Temporary equipment effects. The caller owns duration and charges.
/// This layer never supplies dice or targets to an otherwise illegal action.
#[derive(Clone, Copy, Debug, Default)]
pub struct Enchantment {
    pub swift: bool,
    pub guard_dice: u8,
    pub brittle: bool,
    pub preserve: bool,
    pub attack: i8,
    pub guard: u8,
    pub damage: u8,
    pub bypass: bool,
    pub dispel: bool,
    pub daybreak: bool,
    pub ignite: bool,
    pub harden: bool,
    pub soften: bool,
    pub halo: bool,
    pub ward: u8,
    pub reprieve: bool,
}

/// What the named relics do to one roll, and what they forbid their wearer.
/// The caller decides when. Every number keeps its source for the breakdown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relic {
    /// Situational attack dice, up or down. `attack_bonus` and
    /// `attack_penalty` already hold them.
    pub attack: [Option<(&'static str, i8)>; 3],
    /// Extra damage dice for this blow.
    pub damage: Option<(&'static str, u8)>,
    /// A kick that only drives its target back, a sweep that only fells it.
    pub harmless: bool,
    /// The blow finds its way past the armour.
    pub bypass: bool,
    /// The place a called shot aims at adds no difficulty.
    pub precise: bool,
    pub no_parry: bool,
    pub no_dodge: bool,
    /// Neither a split plan nor two earlier defenses take dice from a parry.
    pub steady: bool,
    pub no_block: bool,
    pub exposed: bool,
}
impl Relic {
    pub const NONE: Self = Self {
        attack: [None; 3],
        damage: None,
        harmless: false,
        bypass: false,
        precise: false,
        no_parry: false,
        no_dodge: false,
        steady: false,
        no_block: false,
        exposed: false,
    };
}

/// Only store what actually fired, so a tied action still has a precise receipt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnchantedHit {
    pub attack: i8,
    pub guard: u8,
    pub dispelled: bool,
    #[serde(default)]
    pub saved_armor: bool,
    pub daybreak: bool,
    pub bypass: bool,
    pub stopped: u8,
    pub rescued: bool,
}
impl EnchantedHit {
    fn empty(&self) -> bool {
        *self == Self::default()
    }
}
/// Apply only to the current roll. Keep this separate from persistent wounds and gear.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modifiers {
    pub kit: Kit,
    pub charm: Enchantment,
    pub relic: Relic,
    pub firearms: u8,
    /// Base difficulty from the real muzzle distance, before cover and recoil.
    pub ballistic: Option<u8>,
    pub shots: u8,
    /// 0 for a single action. Use 1, 2, ... for a declared series.
    pub step: u8,
    pub difficulty: u8,
    pub attack_bonus: u8,
    pub attack_penalty: u8,
    pub blinded: bool,
    pub immobile: bool,
    pub ignore_pain: bool,
    pub willpower: bool,
    pub dodge_specialty: bool,
    /// Optional chapter rule. Only action rolls can generate bonus dice.
    pub exploding: bool,
    /// Keep a drawn sword's guard even when parrying with the off-hand dagger.
    pub parrying_dagger: bool,
    pub active_celerity: bool,
    pub active_fortitude: bool,
    pub active_potence: bool,
    pub serpent_skin: bool,
    pub shadow_play: bool,
    pub cover: u8,
    pub overburdened: bool,
    pub speed_divisor: u8,
    /// Where the bonus, the penalty and the difficulty come from. Every rule
    /// works without it.
    pub causes: Causes,
}

/// Wound levels are counted up to incapacitation. DA20 pp. 351, 398–399.
/// A rat's printed track is different from the one for incidental human guards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthTrack {
    Standard,
    Extra,
    Rat,
    Wolf,
    Alligator,
    Viper,
    Vozhd,
}
impl HealthTrack {
    pub fn levels(self) -> u8 {
        match self {
            Self::Standard => 7,
            Self::Extra => 3,
            Self::Rat => 4,
            Self::Wolf => 6,
            Self::Alligator => 9,
            Self::Viper => 5,
            Self::Vozhd => 12,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    pub dex: u8,
    pub strength: u8,
    /// DA20 p. 234. Extra dice for Strength rolls, never raw rating or Dexterity.
    pub potence: u8,
    pub stamina: u8,
    pub wits: u8,
    pub celerity: u8,
    pub brawl: u8,
    /// Melee. Natural weapons use Brawl.
    pub skill: u8,
    pub athletics: u8,
    pub archery: u8,
    /// Strength and weapon modifier, before adding Potence.
    pub damage: u8,
    pub weapon: Weapon,
    /// Torso protection. The independent cap covers head and eye only.
    pub armor: u8,
    /// Fitted bone plates cover the torso without the penalty of a worn coat.
    pub bone_plates: bool,
    pub helmet: bool,
    pub shield: bool,
    /// Scenario creature traits only. All worn protection belongs in `armor`.
    pub innate_soak: u8,
    pub fortitude: u8,
    pub vampire: bool,
    pub ghoul: bool,
    pub track: HealthTrack,
    pub double_health: bool,
    pub wounds: u8,
    pub bashing: u8,
    pub aggravated: u8,
    /// Additional opponents a fighter is holding off in close combat.
    pub outnumbered: u8,
    /// Optional campaign tradeoffs on hands, neck and ring. No default effects.
    pub gear: [Option<Trade>; 3],
    pub mods: Modifiers,
}
pub const KNIGHT: Fighter = Fighter {
    dex: 4,
    strength: 3,
    potence: 0,
    stamina: 3,
    wits: 3,
    celerity: 0,
    skill: 3,
    brawl: 2,
    athletics: 3,
    archery: 2,
    damage: 5,
    weapon: Weapon::Sword,
    armor: 2,
    bone_plates: false,
    helmet: false,
    shield: false,
    innate_soak: 0,
    fortitude: 0,
    vampire: false,
    ghoul: false,
    track: HealthTrack::Standard,
    double_health: false,
    wounds: 0,
    bashing: 0,
    aggravated: 0,
    outnumbered: 0,
    gear: [None; 3],
    mods: Modifiers {
        kit: Kit::EMPTY,
        relic: Relic::NONE,
        charm: Enchantment {
            swift: false,
            guard_dice: 0,
            brittle: false,
            preserve: false,
            attack: 0,
            guard: 0,
            damage: 0,
            bypass: false,
            dispel: false,
            daybreak: false,
            ignite: false,
            harden: false,
            soften: false,
            halo: false,
            ward: 0,
            reprieve: false,
        },
        firearms: 0,
        ballistic: None,
        shots: 0,
        step: 0,
        difficulty: 0,
        attack_bonus: 0,
        attack_penalty: 0,
        blinded: false,
        immobile: false,
        ignore_pain: false,
        willpower: false,
        dodge_specialty: true,
        exploding: false,
        parrying_dagger: false,
        active_celerity: false,
        active_fortitude: false,
        active_potence: false,
        serpent_skin: false,
        shadow_play: false,
        cover: 0,
        overburdened: false,
        speed_divisor: 1,
        causes: Causes::NONE,
    },
};
pub const RAT: Fighter = Fighter {
    dex: 3,
    strength: 2,
    stamina: 2,
    wits: 2,
    skill: 3,
    brawl: 3,
    athletics: 2,
    archery: 0,
    damage: 3,
    weapon: Weapon::Bite,
    armor: 0,
    mods: Modifiers {
        dodge_specialty: false,
        ..KNIGHT.mods
    },
    ..KNIGHT
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Damage {
    Bashing,
    #[default]
    Lethal,
    Aggravated,
}
impl Damage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bashing => "bashing",
            Self::Lethal => "lethal",
            Self::Aggravated => "aggravated",
        }
    }
}

impl Fighter {
    pub fn health(self) -> u8 {
        self.boxes(self.track.levels())
    }
    pub fn boxes(self, levels: u8) -> u8 {
        levels.saturating_mul(1 + u8::from(self.double_health))
    }
    /// Two boxes per named wound level in the optional longer track.
    pub fn wound_level(self) -> u8 {
        self.wounds / self.boxes(1)
    }
    pub fn conscious(self) -> bool {
        self.wounds < self.health() || self.vampire && self.bashing == self.health()
    }
    pub fn penalty(self) -> u8 {
        if self.mods.ignore_pain && self.conscious() {
            return 0;
        }
        let level = self.wound_level().min(self.track.levels()) as usize;
        match self.track {
            HealthTrack::Alligator => [0, 0, 0, 0, 1, 1, 1, 2, 5, 5][level],
            HealthTrack::Viper => [0, 0, 1, 2, 5, 5][level],
            HealthTrack::Wolf => [0, 1, 1, 3, 5, 5, 5][level],
            HealthTrack::Vozhd => [0, 0, 0, 0, 1, 1, 1, 1, 3, 3, 3, 3, 5][level],
            HealthTrack::Extra => [0, 1, 3, 5][level],
            HealthTrack::Rat => [0, 0, 1, 5, 5][level],
            HealthTrack::Standard => [0, 0, 1, 1, 2, 2, 5, 5][level],
        }
    }
    pub fn pool(self) -> u8 {
        self.active(self.skill)
    }
    pub fn active(self, ability: u8) -> u8 {
        self.active_in("", ability, &mut ())
    }
    /// The difficulty of a plain test that starts at `base`.
    pub fn trial(self, base: u8) -> u8 {
        self.trial_in(base, &mut ())
    }
    pub fn pool_for(self, base: u8, dexterity: bool) -> u8 {
        self.pool_for_in(&[("", base)], dexterity, &mut ())
    }
    pub fn armor_penalty(self) -> u8 {
        if self.bone_plates {
            return 0;
        }
        match self.armor {
            0 | 1 => 0,
            2 | 3 => 1,
            4 => 2,
            _ => 3,
        }
    }
    pub fn movement(self) -> f32 {
        self.movement_in(&mut ())
    }
    pub fn initiative(self, die: u8) -> (i16, u8) {
        self.initiative_in(die, &mut ())
    }
    pub fn wound(self) -> &'static str {
        let level = self.wound_level().min(self.track.levels()) as usize;
        match self.track {
            HealthTrack::Extra => return ["Unhurt", "Hurt", "Maimed", "Incapacitated"][level],
            HealthTrack::Alligator => {
                return match level {
                    0..=3 => "Unhurt",
                    4..=6 => "Injured",
                    7 => "Wounded",
                    8 => "Crippled",
                    _ => "Incapacitated",
                };
            }
            HealthTrack::Viper => {
                return [
                    "Unhurt",
                    "Bruised",
                    "Hurt",
                    "Wounded",
                    "Crippled",
                    "Incapacitated",
                ][level];
            }
            HealthTrack::Rat => {
                return ["Unhurt", "Bruised", "Hurt", "Crippled", "Incapacitated"][level];
            }
            HealthTrack::Wolf => {
                return [
                    "Unhurt",
                    "Hurt",
                    "Injured",
                    "Maimed",
                    "Crippled",
                    "Crippled",
                    "Incapacitated",
                ][level];
            }
            HealthTrack::Vozhd => {
                return match level {
                    0..=3 => "Unhurt",
                    4..=7 => "Injured",
                    8..=11 => "Maimed",
                    _ => "Incapacitated",
                };
            }
            HealthTrack::Standard => (),
        }
        if self.vampire && self.bashing == self.health() {
            return "Crippled";
        }
        [
            "Unhurt",
            "Bruised",
            "Hurt",
            "Injured",
            "Wounded",
            "Mauled",
            "Crippled",
            "Incapacitated",
        ][level]
    }
    pub fn can_parry(self) -> bool {
        !self.mods.relic.no_parry && (self.shield || !self.weapon.natural())
    }
    /// Only the parry and its automatic counter use the off-hand weapon.
    pub fn parry_weapon(mut self) -> Self {
        if self.mods.parrying_dagger {
            self.weapon = Weapon::Dagger;
            self.damage = self.strength + 1;
        }
        self
    }
    pub fn can_block(self, damage: Damage) -> bool {
        damage == Damage::Bashing || self.armor > 0 || self.fortitude > 0
    }
    fn can_act(self, kind: Attack) -> bool {
        self.conscious() && !self.mods.immobile && !(self.mods.blinded && kind.ranged())
    }
    /// DA20 p. 234, V20 p. 192. A paid dot replaces a die, never
    /// increases both the number of dice and the number of successes.
    pub fn automatic_strength(self) -> u8 {
        if self.mods.active_potence {
            self.potence
        } else {
            0
        }
    }
    pub fn strength_dice(self) -> u8 {
        self.strength + (self.potence - self.automatic_strength())
    }
    /// What one of several shots gets of the divided pool.
    pub fn shot_share(self, kind: Attack) -> u8 {
        let (_, attribute, _, ability, _) = kind.traits(self);
        (attribute + ability + self.celerity).saturating_add_signed(self.attack_gear(kind))
            / self.mods.shots.max(1)
    }
    pub fn attack_pool(self, kind: Attack) -> u8 {
        self.attack_pool_in(kind, &mut ())
    }
    pub fn defense_pool(self, def: Defense) -> u8 {
        self.defense_pool_in(def, &mut ())
    }
    /// The dice that a steady parry keeps: those of a split plan, and those of
    /// its first two earlier defenses.
    pub fn steadied(self, def: Defense) -> (u8, u8) {
        match def {
            Defense::Parry(n) if self.mods.relic.steady => (self.step_cost(), n.min(2)),
            _ => (0, 0),
        }
    }
    pub fn step_cost(self) -> u8 {
        if self.mods.charm.swift {
            0
        } else {
            self.mods.step
        }
    }
    pub fn difficulty_penalty(self) -> u8 {
        self.difficulty_penalty_in(&mut ())
    }
    pub fn defense_difficulty(self, def: Defense, incoming: Attack) -> u8 {
        self.defense_difficulty_in(def, incoming, &mut ())
    }
    pub fn defense_specialty(self, def: Defense) -> bool {
        self.mods.dodge_specialty && self.dex >= 4 && matches!(def, Defense::Dodge(_))
    }
    /// Check the incoming maneuver as well as the declared response. A guard
    /// may have been declared before the attack or before the armor broke.
    pub fn can_defend(self, def: Defense, incoming: Attack, attacker: Fighter) -> bool {
        if incoming == Attack::Crush
            || self.defense_pool(def) == 0
            || self.mods.step > 0 && self.defense_difficulty(def, incoming) >= 10
        {
            return false;
        }
        match def {
            Defense::None => false,
            Defense::Parry(_) => !incoming.ranged(),
            Defense::Dodge(_) => true,
            Defense::Block(_) => {
                incoming.fire().is_none()
                    && Fighter {
                        armor: incoming.armor_rating(self),
                        ..self
                    }
                    .can_block(incoming.inflicted_damage(attacker, self))
            }
        }
    }
    pub fn soak(self, damage: Damage, pierce: u8, bypass: bool) -> u8 {
        self.soak_in(damage, pierce, bypass, &mut ())
    }
    /// Track least severe wounds last. Overflow displaces bashing before lethal.
    /// Record the resolved damage type. Ordinary attacks already convert
    /// aggravated to lethal for living victims in Attack::inflicted_damage.
    /// A specific bane (e.g. the convent's torch) may override that ruling.
    pub fn injure(&mut self, damage: Damage, levels: u8) {
        for _ in 0..levels {
            if self.wounds < self.health() {
                self.wounds += 1;
                self.bashing += u8::from(damage == Damage::Bashing);
                self.aggravated += u8::from(damage == Damage::Aggravated);
            } else if self.bashing > 0 {
                self.bashing -= 1;
                self.aggravated += u8::from(damage == Damage::Aggravated);
            } else if self.vampire && damage != Damage::Bashing {
                self.aggravated = (self.aggravated + 1).min(self.health());
            }
        }
    }
    pub fn heal(&mut self, amount: u8) {
        self.wounds = self.wounds.saturating_sub(amount).max(self.aggravated);
        self.bashing = self.bashing.saturating_sub(amount);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Delivery {
    Bullet(super::firearms::Fire),
    Melee,
    Bow,
    Throw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Location {
    Body,
    Head,
    Arm,
    Leg,
    Hand,
    Eye,
    Heart,
}
impl Location {
    pub const ALL: [Self; 7] = [
        Self::Body,
        Self::Head,
        Self::Arm,
        Self::Leg,
        Self::Hand,
        Self::Eye,
        Self::Heart,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Body => "Body",
            Self::Head => "Head",
            Self::Arm => "Arm",
            Self::Leg => "Leg",
            Self::Hand => "Hand",
            Self::Eye => "Eye",
            Self::Heart => "Heart",
        }
    }
    /// Target-size modifiers on p. 346. These are additions to the normal roll.
    pub fn difficulty(self) -> u8 {
        match self {
            Self::Body => 0,
            Self::Arm | Self::Leg => 1,
            Self::Head | Self::Hand => 2,
            Self::Eye | Self::Heart => 3,
        }
    }
    pub fn damage_bonus(self) -> u8 {
        self.difficulty().saturating_sub(1)
    }
    pub fn armor_rating(self, victim: Fighter) -> u8 {
        match self {
            Self::Body | Self::Heart | Self::Arm => victim.armor,
            Self::Leg if victim.armor >= 3 => victim.armor,
            Self::Leg | Self::Hand => 0,
            Self::Head | Self::Eye => u8::from(victim.helmet),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Attack {
    Strike,
    Head,
    Great,
    Stake,
    Shot,
    Water,
    Limb,
    Precise,
    Bypass,
    Kick,
    Punch,
    Tackle,
    Sweep,
    Clinch,
    Hold,
    Bite,
    Riposte,
    Impale,
    Throw,
    Suppress,
    Crush,
    Disarm,
    Called(Delivery, Location, bool),
    /// A short, handheld burst of fire. DA20 p.356, torch heat and one exposed limb.
    Jet,
    /// Thrown glass. Water by itself does not confer True Faith.
    Vial,
    // Enemy-only, single-shot launchers from the London cast. A wooden
    // bolt and shrapnel do not use the injury type of a conventional bullet.
    StakeBolt,
    Grenade,
    /// DA20 pp. 341, 346. A bite for blood has an attack roll but no injury.
    /// The caller resolves the Kiss and the vessel's remaining blood.
    Feed(u8),
}
impl Attack {
    pub fn fire(self) -> Option<super::firearms::Fire> {
        if let Self::Called(Delivery::Bullet(s), _, _) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn spray(self) -> bool {
        self.fire().is_some_and(|s| s.mode.spray())
    }
    pub fn strafing(self) -> bool {
        self.fire()
            .is_some_and(|s| s.mode == super::firearms::Mode::Strafe)
    }
    pub fn legal_fire(self) -> bool {
        if let Self::Called(Delivery::Bullet(s), z, b) = self {
            s.permits(z, b)
        } else {
            true
        }
    }
    /// Preserve the names stored in older saves and hotbar presets.
    pub fn called(v: Delivery, zone: Location, bypass: bool) -> Self {
        match (v, zone, bypass) {
            (Delivery::Melee, Location::Body, false) => Self::Strike,
            (Delivery::Bow, Location::Body, false) => Self::Shot,
            (Delivery::Throw, Location::Body, false) => Self::Throw,
            (Delivery::Melee, Location::Head, false) => Self::Head,
            (Delivery::Melee, Location::Leg, false) => Self::Limb,
            (Delivery::Melee, Location::Eye, false) => Self::Precise,
            (Delivery::Melee, Location::Body, true) => Self::Bypass,
            _ => Self::Called(v, zone, bypass),
        }
    }
    pub fn aimed(self) -> Option<(Delivery, Location, bool)> {
        Some(match self {
            Self::Called(v, zone, bypass) => (v, zone, bypass),
            Self::Strike => (Delivery::Melee, Location::Body, false),
            Self::Shot => (Delivery::Bow, Location::Body, false),
            Self::Throw => (Delivery::Throw, Location::Body, false),
            Self::Head => (Delivery::Melee, Location::Head, false),
            Self::Limb => (Delivery::Melee, Location::Leg, false),
            Self::Precise => (Delivery::Melee, Location::Eye, false),
            Self::Bypass => (Delivery::Melee, Location::Body, true),
            _ => return None,
        })
    }
    pub fn bypass(self) -> bool {
        matches!(self.aimed(), Some((_, _, true)))
    }
    pub fn hits_helmet(self) -> bool {
        matches!(self.aimed(), Some((_, Location::Head | Location::Eye, _)))
    }
    /// Physical protection on this zone, before bypass and piercing.
    pub fn armor_rating(self, victim: Fighter) -> u8 {
        self.aimed()
            .map_or(Location::Body, |(_, zone, _)| zone)
            .armor_rating(victim)
    }
    pub fn protected(self, victim: Fighter) -> bool {
        self.armor_rating(victim) > 0
    }
    pub fn legal_roll(self, attacker: Fighter, defender: Fighter) -> bool {
        attacker.can_act(self)
            && !matches!(self, Self::Feed(n) if !attacker.vampire || !(1..=3).contains(&n))
            && (!self.bypass() || self.protected(defender))
            && (attacker.mods.step == 0 || self.allowed_in_series(attacker, defender))
    }
    pub fn uses_strength(self) -> bool {
        matches!(self, Self::Clinch | Self::Hold | Self::Tackle | Self::Crush)
    }
    /// Attribute, ability and maneuver bonus before situational modifiers.
    /// A continuing clinch (Crush) rolls only Strength damage.
    pub fn traits(self, f: Fighter) -> (&'static str, u8, &'static str, u8, u8) {
        if self == Self::Crush {
            return ("Strength", f.strength, "", 0, 0);
        }
        if self.uses_strength() {
            return ("Strength", f.strength, "Brawl", f.brawl, 0);
        }
        if let Some(s) = self.fire() {
            return (
                "Dexterity",
                f.dex,
                "Firearms",
                f.mods.firearms,
                s.mode.accuracy(),
            );
        }
        let (name, ability) = if self.launcher() {
            ("Firearms", f.mods.firearms)
        } else if self.bow() {
            ("Archery", f.archery)
        } else if self.ranged() {
            ("Athletics", f.athletics)
        } else if self.unarmed(f.weapon) {
            ("Brawl", f.brawl)
        } else {
            ("Melee", f.skill)
        };
        (
            "Dexterity",
            f.dex,
            name,
            ability,
            u8::from(matches!(self, Self::Bite | Self::Feed(_)))
                + 2 * u8::from(self == Self::Sweep && f.weapon == Weapon::Staff),
        )
    }
    pub fn launcher(self) -> bool {
        matches!(self, Self::StakeBolt | Self::Grenade)
    }
    pub fn bow(self) -> bool {
        matches!(
            self,
            Self::Shot | Self::Impale | Self::Suppress | Self::Called(Delivery::Bow, _, _)
        )
    }
    pub fn ranged(self) -> bool {
        self.fire().is_some()
            || self.bow()
            || matches!(
                self,
                Self::Jet
                    | Self::StakeBolt
                    | Self::Grenade
                    | Self::Vial
                    | Self::Water
                    | Self::Throw
                    | Self::Called(Delivery::Throw, _, _)
            )
    }
    pub fn unarmed(self, weapon: Weapon) -> bool {
        match self {
            Self::Clinch
            | Self::Hold
            | Self::Tackle
            | Self::Kick
            | Self::Punch
            | Self::Bite
            | Self::Feed(_)
            | Self::Crush => true,
            Self::Sweep => !matches!(weapon, Weapon::Spear | Weapon::Staff),
            Self::Stake | Self::Disarm => false,
            _ => !self.ranged() && weapon.natural(),
        }
    }
    pub fn range(self, weapon: Weapon) -> f32 {
        if let Some(s) = self.fire() {
            return s.gun.profile().range as f32;
        }
        match self {
            _ if self.bow() && weapon == Weapon::Longbow => 120.,
            _ if self.bow() && weapon == Weapon::Crossbow => 90.,
            _ if self.bow() => 60.,
            Self::Jet => 4.,
            Self::Vial => 8.,
            Self::Water => 20.,
            _ if self.ranged() && weapon == Weapon::Spear => 40.,
            _ if self.ranged() => 20.,
            _ if self.unarmed(weapon) => 1.,
            _ => 2.,
        }
    }
    pub fn range_penalty(self, weapon: Weapon, metres: f32) -> Option<u8> {
        if let Some(s) = self.fire() {
            return s.gun.difficulty(metres).map(|d| d.saturating_sub(6));
        }
        let r = self.range(weapon);
        if self.launcher() {
            return (metres <= r * 2.).then_some(if metres > r { 2 } else { 0 });
        }
        if self == Self::Jet && metres > r {
            return None;
        }
        if metres <= r {
            Some(0)
        } else if !self.ranged() || metres > r * 3. {
            None
        } else {
            Some(if metres <= r * 2. { 1 } else { 2 })
        }
    }
    pub fn base_damage(self, f: Fighter) -> u8 {
        self.base_damage_in(f, &mut ())
    }
    /// The basic blow, separate from the blood's effect in the roll breakdown.
    pub fn rated_damage(self, f: Fighter) -> u8 {
        self.rated_damage_in(f, &mut ())
    }
    /// Gear turns this kick or this sweep into a push without a wound.
    pub fn drives(self, f: Fighter) -> bool {
        matches!(self, Self::Kick | Self::Sweep) && f.mods.relic.harmless
    }
    pub fn damage_pool(self, f: Fighter, net: u8) -> u8 {
        self.damage_pool_in(f, net, &mut ())
    }
    /// The fixed rating of bows, firearms, fire and holy water never
    /// inherits Potence. Cap the conversion at the surviving pool.
    pub fn automatic_damage(self, f: Fighter, net: u8) -> u8 {
        f.automatic_strength()
            .min(self.base_damage(f).saturating_sub(self.rated_damage(f)))
            .min(self.damage_pool(f, net))
    }
    pub fn damage_type(self, f: Fighter) -> Damage {
        match self {
            Self::Jet | Self::Bite | Self::Water => Damage::Aggravated,
            Self::Vial => Damage::Bashing,
            Self::Kick | Self::Punch | Self::Tackle | Self::Clinch | Self::Crush | Self::Hold => {
                Damage::Bashing
            }
            Self::Sweep if f.weapon != Weapon::Spear => Damage::Bashing,
            _ if f.weapon == Weapon::Feral
                && !self.ranged()
                && !matches!(self, Self::Stake | Self::Disarm) =>
            {
                Damage::Aggravated
            }
            _ if matches!(f.weapon, Weapon::Staff | Weapon::Hammer | Weapon::Club)
                && !self.ranged() =>
            {
                Damage::Bashing
            }
            // The animal's ordinary bite (p. 399) is not a Cainite's feeding maneuver.
            _ if self.unarmed(f.weapon)
                && (f.weapon == Weapon::Unarmed
                    || f.weapon == Weapon::Bite && f.track == HealthTrack::Rat) =>
            {
                Damage::Bashing
            }
            _ => Damage::Lethal,
        }
    }
    /// Vampires take only half of a bashing wound. Toomler's Femur counts in
    /// full against them. A kick by whoever holds it does not.
    pub fn halved(self, attacker: Fighter, victim: Fighter, damage: Damage) -> bool {
        let bone = attacker.weapon == Weapon::Club && !self.ranged() && !self.unarmed(Weapon::Club);
        victim.vampire && damage == Damage::Bashing && !bone
    }
    pub fn piercing(self, f: Fighter) -> u8 {
        let p = self.base_pierce(f);
        // Sharper steel helps every blow and shot of the weapon in hand.
        // A gap already avoids the armour. A stake, a flask and the devices
        // of the London cast leave the weapon unused.
        if self.unarmed(f.weapon)
            || self.bypass()
            || self.launcher()
            || matches!(self, Self::Stake | Self::Water | Self::Vial | Self::Jet)
        {
            p
        } else {
            p.saturating_add_signed(f.mods.kit.value(Edge::Shear).clamp(-1, 1))
        }
    }
    fn base_pierce(self, f: Fighter) -> u8 {
        if self.fire().is_some() {
            return 0;
        }
        if self.bow() && f.weapon == Weapon::Longbow {
            return 4;
        }
        if self.bow()
            || !self.unarmed(f.weapon)
                && !matches!(self, Self::Water | Self::Stake)
                && (f.weapon == Weapon::Spear || f.weapon == Weapon::Dagger && !self.ranged())
        {
            2
        } else {
            0
        }
    }
    pub fn inflicted_damage(self, attacker: Fighter, victim: Fighter) -> Damage {
        if self.fire().is_some() {
            return if victim.vampire && !self.hits_helmet() {
                Damage::Bashing
            } else {
                Damage::Lethal
            };
        }
        let kind = self.damage_type(attacker);
        let vital_blow = kind == Damage::Bashing
            && matches!(
                self.aimed(),
                Some((
                    Delivery::Melee,
                    Location::Head | Location::Eye | Location::Heart,
                    _
                ))
            );
        if !victim.vampire && (kind == Damage::Aggravated || vital_blow) {
            // P. 345 allows a blunt attack on mortal vitals to cause lethal wounds.
            Damage::Lethal
        } else {
            kind
        }
    }
    /// DA20 p.252. Scales protect against claws but not fire or sunlight.
    pub fn soak_difficulty(self, victim: Fighter) -> u8 {
        if victim.mods.serpent_skin && !matches!(self, Self::Jet | Self::Water) {
            5
        } else {
            6
        }
    }
    pub fn break_threshold(self, attacker: Fighter, victim: Fighter) -> u8 {
        let rating = self.armor_rating(victim);
        if attacker.mods.charm.brittle {
            rating
        } else {
            2 * rating
        }
    }
    pub fn soak_pool(self, attacker: Fighter, victim: Fighter) -> u8 {
        self.soak_as(attacker, victim, self.enchanted_damage(attacker, victim, 0))
    }
    /// Resolve one conversion on each side. Wards see the incoming type after
    /// conversion. Neither the old type nor the pre-defence roll sets the soak.
    pub fn enchanted_damage(self, attacker: Fighter, victim: Fighter, net: u8) -> Damage {
        let a = attacker.mods.charm;
        let v = victim.mods.charm;
        let base = self.inflicted_damage(attacker, victim);
        match self {
            Self::Water | Self::Feed(_) | Self::Hold | Self::Disarm => return base,
            // Fire is no blow that a gift can sharpen or cushion. A halo still
            // answers it, because the wound is aggravated.
            Self::Jet if base == Damage::Aggravated && v.halo => return Damage::Lethal,
            Self::Jet => return base,
            _ => {}
        }
        let incoming = match base {
            Damage::Lethal if a.ignite || (a.daybreak && net >= 3) => Damage::Aggravated,
            Damage::Bashing if a.harden => Damage::Lethal,
            orig => orig,
        };
        match incoming {
            Damage::Aggravated if v.halo => Damage::Lethal,
            Damage::Lethal if v.soften => Damage::Bashing,
            orig => orig,
        }
    }
    pub fn soak_as(self, attacker: Fighter, victim: Fighter, damage: Damage) -> u8 {
        self.soak_as_in(attacker, victim, damage, &mut ())
    }
    /// Chance before an opposed defense, damage and soak. Track signed sums so
    /// that a 1 can cancel a success even if it is the first die rolled.
    pub fn hit_chance(self, attacker: Fighter, defender: Fighter) -> u8 {
        if !self.legal_roll(attacker, defender) {
            return 0;
        }
        if defender.mods.immobile || self == Self::Crush {
            return 100;
        }
        let n = attacker.attack_pool(self) as usize;
        if n == 0 {
            return 0;
        }
        // Ones cancel rolled successes before flat additions. The charm is
        // then applied to that result, exactly as it is in the opposed roll.
        let flat = self.sure_successes_in(attacker, &mut ());
        if flat > 0 {
            return 100;
        }
        let threshold = n + (1 - flat) as usize;
        // With exploding tens the final face of each die is uniform on 1..=9.
        // First count those terminal faces, then add all the preceding tens.
        let exploding = attacker.mods.exploding;
        let faces = if exploding { 9 } else { 10 };
        let one = 1. / f64::from(faces);
        let p = f64::from(faces + 1 - self.difficulty(attacker, defender)) * one;
        let mut counts = vec![0.; n * 2 + 1];
        counts[n] = 1.;
        for turn in 0..n {
            let mut next = vec![0.; n * 2 + 1];
            for i in n - turn..=n + turn {
                next[i - 1] += counts[i] * one;
                next[i] += counts[i] * (1. - one - p);
                next[i + 1] += counts[i] * p;
            }
            counts = next;
        }
        let hit = if exploding {
            // The number of tens before n non-tens is negative binomial.
            // A deficit d from the last failing score needs more than d tens.
            let mut exact = 0.9_f64.powi(n as i32);
            let mut cumulative = 0.;
            let mut miss = 0.;
            for d in 0..threshold {
                cumulative += exact;
                if let Some(count) = counts.get(threshold - 1 - d) {
                    miss += count * cumulative;
                }
                exact *= 0.1 * (n + d) as f64 / (d + 1) as f64;
            }
            1. - miss
        } else {
            counts.iter().skip(threshold).sum()
        };
        (hit * 100.).round() as u8
    }
    /// Maneuver difficulty, guard and cover before the attacker's penalties.
    pub fn difficulty_parts(self, attacker: Fighter, defender: Fighter) -> (u8, u8, u8) {
        self.difficulty_parts_in(attacker, defender, &mut ())
    }
    pub fn difficulty(self, attacker: Fighter, defender: Fighter) -> u8 {
        self.difficulty_in(attacker, defender, &mut ())
    }
    pub fn allowed_in_series(self, attacker: Fighter, defender: Fighter) -> bool {
        attacker.mods.step > 0
            && !matches!(self, Self::Suppress | Self::Bite | Self::Feed(_))
            && (!self.bypass() || self.protected(defender))
            && self.difficulty(attacker, defender) < 10
            && attacker.attack_pool(self) > 0
    }
}

/// Number of prior defenses this round, for the diminishing full-defense pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Defense {
    None,
    Parry(u8),
    Dodge(u8),
    Block(u8),
}
impl Defense {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Parry(n) => Self::Parry(n.saturating_add(1)),
            Self::Dodge(n) => Self::Dodge(n.saturating_add(1)),
            Self::Block(n) => Self::Block(n.saturating_add(1)),
        }
    }
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Roll {
    pub dice: Vec<u8>,
    /// Appended after the original pool. Old saves have no bonus dice.
    #[serde(default)]
    pub extra_dice: u8,
    /// What was actually cancelled. Surplus ones do not touch Willpower.
    #[serde(default)]
    pub cancelled: u8,
    #[serde(default)]
    pub willpower: bool,
    /// Included in successes. Kept apart from rolled dice and specialties.
    #[serde(default)]
    pub potence: u8,
    pub successes: u8,
    pub botch: bool,
}
impl Roll {
    pub fn make(n: u8, difficulty: u8, can_botch: bool, die: &mut impl FnMut() -> u8) -> Self {
        Self::test(n, difficulty, can_botch, false, false, die)
    }
    pub fn test(
        n: u8,
        difficulty: u8,
        can_botch: bool,
        specialty: bool,
        willpower: bool,
        die: &mut impl FnMut() -> u8,
    ) -> Self {
        Self::resolve(n, difficulty, can_botch, specialty, willpower, false, die)
    }
    /// Only action rolls can explode. Damage, soak and other ordinary tests
    /// retain the original one-face-per-die behavior.
    pub fn action(
        n: u8,
        difficulty: u8,
        specialty: bool,
        willpower: bool,
        exploding: bool,
        die: &mut impl FnMut() -> u8,
    ) -> Self {
        Self::resolve(n, difficulty, true, specialty, willpower, exploding, die)
    }
    fn resolve(
        n: u8,
        difficulty: u8,
        can_botch: bool,
        specialty: bool,
        willpower: bool,
        exploding: bool,
        die: &mut impl FnMut() -> u8,
    ) -> Self {
        let mut dice: Vec<_> = (0..n).map(|_| die()).collect();
        let mut extra_dice = 0;
        if exploding {
            // Queue bonus dice in order. Even a test die stuck on ten must
            // terminate. The cap is beyond the point where a hit is certain.
            let mut index = 0;
            while index < dice.len() && extra_dice < n.max(64) {
                if dice[index] == 10 {
                    dice.push(die());
                    extra_dice += 1;
                }
                index += 1;
            }
        }
        let hits = dice.iter().filter(|&&d| d >= difficulty).count();
        let tens = if specialty && !exploding {
            dice.iter().filter(|&&d| d == 10).count()
        } else {
            0
        };
        let ones = dice.iter().filter(|&&d| d == 1).count();
        let successes = (hits + tens).saturating_sub(ones) + usize::from(willpower);
        Self {
            dice,
            extra_dice,
            cancelled: ones.min(hits + tens).min(255) as u8,
            potence: 0,
            willpower,
            successes: u8::try_from(successes).unwrap_or(u8::MAX),
            botch: can_botch && !willpower && hits == 0 && ones > 0,
        }
    }
    pub fn with_potence(mut self, count: u8) -> Self {
        self.potence = count;
        self.successes = self.successes.saturating_add(count);
        self.botch &= count == 0;
        self
    }
    pub fn faces(&self) -> String {
        self.dice
            .iter()
            .map(|&d| if d == 10 { 'X' } else { char::from(b'0' + d) })
            .collect()
    }
}
#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Strike {
    #[serde(default, skip_serializing_if = "EnchantedHit::empty")]
    pub charm: EnchantedHit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defended_by: Option<Defense>,
    pub difficulty: u8,
    pub defense_difficulty: u8,
    pub counter: bool,
    pub broken: bool,
    pub staked: bool,
    pub dazed: bool,
    pub connected: bool,
    pub disarmed: u8,
    pub damage_type: Damage,
    pub attack: Roll,
    pub defense: Roll,
    pub damage: Roll,
    pub soak: Roll,
    #[serde(default)]
    pub automatic_soak: u8,
    pub lost: u8,
}

impl Strike {
    /// Does this blow take down a victim who still stands? Bruises only do so
    /// to a vampire once they spill over a full track.
    pub fn fells(&self, victim: Fighter) -> bool {
        let mut after = victim;
        after.injure(self.damage_type, self.lost);
        victim.conscious() && (self.staked || !after.conscious())
    }
    /// A fatal blow leaves the last health level. A stake misses the heart.
    pub fn reprieve(&mut self, victim: Fighter) {
        let left = victim.health().saturating_sub(victim.wounds);
        self.charm.rescued = true;
        self.staked = false;
        self.lost = left.saturating_sub(1);
        self.dazed &= self.dazes(victim);
    }
    pub fn dazes(&self, victim: Fighter) -> bool {
        self.lost > victim.stamina + 2 * u8::from(victim.vampire)
    }
    /// What the victim holds ready meets the finished wound. The strongest
    /// ward first, then the reprieve from a fatal blow.
    pub fn reduce_harm(&mut self, victim: Fighter, stake: bool) {
        self.charm.stopped = self.lost.min(victim.mods.charm.ward);
        self.lost -= self.charm.stopped;
        self.staked = stake && self.lost >= 3;
        if victim.mods.charm.reprieve && self.fells(victim) {
            self.reprieve(victim);
        }
    }
}

/// Resolve the opposed action once. The caller validates range, equipment, the
/// action declaration, and which targets are vulnerable to the scenario's holy water.
pub fn strike(
    attacker: &mut Fighter,
    defender: &mut Fighter,
    def: Defense,
    kind: Attack,
    die: impl FnMut() -> u8,
) -> Strike {
    strike_share(attacker, defender, def, kind, None, die)
}
/// Strafing rolls once. Each target opposes only its own allocated successes.
/// A blast that has hit catches everybody near it without another roll.
pub fn strike_share(
    attacker: &mut Fighter,
    defender: &mut Fighter,
    def: Defense,
    kind: Attack,
    share: Option<Roll>,
    mut die: impl FnMut() -> u8,
) -> Strike {
    let difficulty = kind.difficulty(*attacker, *defender);
    let automatic = defender.mods.immobile || kind == Attack::Crush;
    let pool = attacker.attack_pool(kind);
    let mut s = Strike {
        difficulty,
        defense_difficulty: defender.defense_difficulty(def, kind),
        ..Default::default()
    };
    // A share comes from a roll that was made before. It needs no dice.
    let share = share.filter(|_| kind.strafing() || kind == Attack::Grenade);
    if !kind.legal_roll(*attacker, *defender) || share.is_none() && !automatic && pool == 0 {
        return s;
    }
    s.attack = if let Some(portion) = share {
        portion
    } else if automatic {
        Roll {
            successes: 1,
            ..Default::default()
        }
    } else {
        Roll::action(
            pool,
            difficulty,
            false,
            attacker.mods.willpower,
            attacker.mods.exploding,
            &mut die,
        )
        .with_potence(if kind.uses_strength() {
            attacker.automatic_strength()
        } else {
            0
        })
    };
    if !s.attack.dice.is_empty() {
        let change = attacker.mods.charm.attack;
        let old = s.attack.successes;
        s.attack.successes = old.saturating_add_signed(change);
        if s.attack.successes != old {
            s.charm.attack = change;
            if change > 0 {
                s.attack.botch = false;
            }
        }
    }
    let guard = defender.can_defend(def, kind, *attacker);
    s.charm.dispelled = guard && attacker.mods.charm.dispel;
    if guard && !s.charm.dispelled {
        s.defended_by = Some(def);
        s.defense = Roll::action(
            defender.defense_pool(def),
            s.defense_difficulty,
            defender.defense_specialty(def),
            defender.mods.willpower,
            defender.mods.exploding,
            &mut die,
        );
    }
    // A free success strengthens a defence. It does not replace one.
    if defender.mods.charm.guard > 0 && !s.defense.dice.is_empty() {
        s.charm.guard = defender.mods.charm.guard;
        s.defense.successes = s.defense.successes.saturating_add(s.charm.guard);
        s.defense.botch = false;
    }
    s.counter = matches!(def, Defense::Parry(_))
        && kind.unarmed(attacker.weapon)
        && s.defense.successes > s.attack.successes;
    let (a, victim, action, net) = if s.counter {
        (
            defender.parry_weapon(),
            attacker,
            Attack::Strike,
            s.defense.successes - s.attack.successes,
        )
    } else {
        (
            *attacker,
            defender,
            kind,
            s.attack.successes.saturating_sub(s.defense.successes),
        )
    };
    if net == 0 {
        return s;
    }
    s.connected = true;
    s.damage_type = action.enchanted_damage(a, *victim, net);
    if matches!(action, Attack::Hold | Attack::Feed(_)) || action.drives(a) {
        return s;
    }
    if action == Attack::Jet {
        s.damage.successes = 1;
        s.soak = Roll::make(victim.fortitude, FIRE_SOAK, false, &mut die);
        s.lost = 1u8.saturating_sub(s.soak.successes);
        s.reduce_harm(*victim, false);
        victim.injure(s.damage_type, s.lost);
        return s;
    }
    s.damage = if victim.mods.immobile {
        Roll {
            successes: action.damage_pool(a, 0),
            ..Default::default()
        }
    } else {
        let guaranteed = action.automatic_damage(a, net);
        Roll::make(action.damage_pool(a, net) - guaranteed, 6, false, &mut die)
            .with_potence(guaranteed)
    };
    if action == Attack::Disarm {
        s.disarmed = s.damage.successes.saturating_sub(victim.strength);
        return s;
    }
    if s.damage.successes > 0 && action != Attack::Water {
        s.charm.daybreak = a.mods.charm.daybreak
            && !a.mods.charm.ignite
            && net >= 3
            && action.inflicted_damage(a, *victim) == Damage::Lethal;
        let dice = action.soak_as(a, *victim, s.damage_type);
        // Armour that the weapon pierces anyway leaves the gift nothing to do.
        let mut plain = a;
        plain.mods.charm.bypass = false;
        s.charm.bypass = action.soak_as(plain, *victim, s.damage_type) > dice;
        s.soak = Roll::make(dice, action.soak_difficulty(*victim), false, &mut die);
    }
    // DA20 p. 221. Only a paid response to a physical attack reaches
    // this path. Fire and sunlight have separate environmental rolls.
    s.automatic_soak = action.sure_soak(*victim);
    s.lost = s
        .damage
        .successes
        .saturating_sub(s.soak.successes)
        .saturating_sub(s.automatic_soak);
    if action.halved(a, *victim, s.damage_type) {
        s.lost /= 2;
    }
    s.reduce_harm(
        *victim,
        matches!(action, Attack::Stake | Attack::Impale | Attack::StakeBolt),
    );
    // P. 345 uses the damage roll before soak and the full worn rating.
    // Piercing and bypass change the soak dice only. Holy water is a bane
    // specific to this scenario and never damages gear.
    let rating = action.armor_rating(*victim);
    let limit = action.break_threshold(a, *victim);
    if action != Attack::Water && rating > 0 && s.damage.successes >= limit {
        if victim.mods.charm.preserve {
            s.charm.saved_armor = true;
        } else {
            if action.hits_helmet() {
                victim.helmet = false;
            } else {
                victim.armor = 0;
            }
            s.broken = true;
        }
    }
    s.dazed = s.dazes(*victim);
    victim.injure(s.damage_type, s.lost);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paid_potence_converts_strength_dice_after_a_hit_without_strengthening_a_bow() {
        let mut a = Fighter {
            potence: 2,
            ..KNIGHT
        };
        let mut v = KNIGHT;
        let normal = a.attack_pool(Attack::Strike);
        let grapple = a.attack_pool(Attack::Hold);
        a.mods.active_potence = true;
        assert_eq!(a.attack_pool(Attack::Strike), normal);
        assert_eq!(a.attack_pool(Attack::Hold) + 2, grapple);
        let miss = strike(&mut a, &mut v, Defense::None, Attack::Strike, || 1);
        assert!(!miss.connected);
        assert_eq!(miss.damage.successes, 0);
        let mut n = 0;
        let hit = strike(&mut a, &mut v, Defense::None, Attack::Strike, || {
            n += 1;
            if n <= normal { 8 } else { 1 }
        });
        assert_eq!(
            (hit.damage.potence, hit.damage.successes, hit.lost),
            (2, 2, 2)
        );
        assert_eq!(hit.damage.dice.len(), usize::from(a.damage + normal));
        let hold = strike(&mut a, &mut v, Defense::None, Attack::Hold, || 1);
        assert_eq!(
            (
                hold.attack.potence,
                hold.attack.successes,
                hold.damage.successes
            ),
            (2, 2, 0)
        );
        assert!(!hold.attack.botch);
        for k in [
            Attack::Shot,
            Attack::Water,
            Attack::StakeBolt,
            Attack::Jet,
            Attack::Grenade,
        ] {
            assert_eq!(k.automatic_damage(a, 3), 0);
        }
        use crate::rpg::firearms::{Fire, Gun, Mode};
        let pistol = Fire {
            gun: Gun::Pistol,
            mode: Mode::Single,
            off: false,
        };
        let shot = Attack::Called(Delivery::Bullet(pistol), Location::Body, false);
        assert_eq!(shot.automatic_damage(a, 4), 0);
        let mut unarmed = RAT;
        let parry = strike(
            &mut unarmed,
            &mut a,
            Defense::Parry(0),
            Attack::Strike,
            || 6,
        );
        assert!(parry.counter);
        assert_eq!(parry.damage.potence, 2);
    }
    #[test]
    fn outnumbered_raises_attack_and_defense_but_does_not_change_damage() {
        let mut knight = Fighter {
            outnumbered: 1,
            ..KNIGHT
        };
        let mut rat = RAT;
        assert_eq!(Attack::Great.difficulty(knight, rat), 8);
        assert!(Attack::Strike.hit_chance(knight, rat) < Attack::Strike.hit_chance(KNIGHT, rat));
        assert_eq!(
            knight.defense_difficulty(Defense::Parry(1), Attack::Strike),
            7
        );
        let s = strike(&mut knight, &mut rat, Defense::None, Attack::Strike, || 6);
        assert_eq!(s.attack.successes, 0);
        knight.outnumbered = 8;
        assert_eq!(Attack::Head.difficulty(knight, rat), 10);
        assert_eq!(
            knight.defense_difficulty(Defense::Dodge(0), Attack::Shot),
            10
        );
    }
    #[test]
    fn chance_counts_ones_and_shots_only_pierce_worn_armour() {
        let mut archer = Fighter {
            dex: 1,
            archery: 1,
            armor: 0,
            ..KNIGHT
        };
        let mut target = Fighter {
            armor: 3,
            innate_soak: 2,
            ..RAT
        };
        assert_eq!(Attack::Shot.hit_chance(archer, target), 65);
        let s = strike(&mut archer, &mut target, Defense::None, Attack::Shot, || 8);
        assert_eq!(s.soak.dice.len(), 3);
    }
    #[test]
    fn cancellation_is_not_a_botch() {
        let mut dice = [1, 6].into_iter();
        let r = Roll::make(2, 6, true, &mut || dice.next().unwrap());
        assert_eq!(r.successes, 0);
        assert!(!r.botch);
        assert!(Roll::make(2, 6, true, &mut || 1).botch);
        assert!(!Roll::make(2, 6, false, &mut || 1).botch);
    }
    #[test]
    fn all_net_successes_add_to_damage() {
        let (mut knight, mut rat) = (KNIGHT, RAT);
        let s = strike(&mut knight, &mut rat, Defense::None, Attack::Strike, || 6);
        assert_eq!(s.damage.dice.len(), 11);
        assert_eq!(rat.wounds, 7);
    }
    #[test]
    fn full_defense_falls_but_cannot_underflow() {
        let (mut knight, mut rat) = (KNIGHT, RAT);
        let s = strike(
            &mut rat,
            &mut knight,
            Defense::Parry(0),
            Attack::Strike,
            || 8,
        );
        assert!(s.damage.dice.is_empty());
        assert_eq!(knight.wounds, 0);
        assert_eq!(knight.defense_pool(Defense::Parry(1)), 5);
        assert_eq!(knight.defense_pool(Defense::Dodge(7)), 0);
    }
    #[test]
    fn only_parry_can_counter_a_bite() {
        for guard in [Defense::Parry(0), Defense::Dodge(0)] {
            let (mut knight, mut rat) = (KNIGHT, RAT);
            let mut dice = [7, 7, 4, 4, 4, 4, 6, 6, 6, 4, 4, 4].into_iter();
            let s = strike(&mut rat, &mut knight, guard, Attack::Strike, || {
                dice.next().unwrap_or(6)
            });
            assert_eq!(s.counter, guard == Defense::Parry(0));
            assert_eq!(
                (knight.wounds, rat.wounds),
                (0, if s.counter { 6 } else { 0 })
            );
        }
    }
    #[test]
    fn ghoul_potence_and_soak_are_independent_of_vampirism_and_gear() {
        let f = Fighter {
            potence: 1,
            ghoul: true,
            ..RAT
        };
        assert_eq!(f.soak(Damage::Lethal, 0, false), f.stamina);
        assert_eq!(f.soak(Damage::Aggravated, 0, false), 0);
        assert_eq!(KNIGHT.soak(Damage::Lethal, 0, true), 0);
        for attack in [Attack::Clinch, Attack::Tackle, Attack::Hold] {
            assert_eq!(f.attack_pool(attack), RAT.attack_pool(attack) + 1);
        }
        for attack in [
            Attack::Strike,
            Attack::Head,
            Attack::Punch,
            Attack::Throw,
            Attack::Kick,
        ] {
            assert_eq!(f.attack_pool(attack), RAT.attack_pool(attack));
            assert_eq!(attack.damage_pool(f, 2), attack.damage_pool(RAT, 2) + 1);
        }
        for attack in [Attack::Shot, Attack::Water, Attack::Hold, Attack::Suppress] {
            assert_eq!(attack.damage_pool(f, 2), attack.damage_pool(RAT, 2));
        }
        assert_eq!(Attack::Crush.damage_pool(f, 0), f.strength_dice());
        let mut v = Fighter { stamina: 0, ..f };
        let mut knight = KNIGHT;
        let s = strike(&mut knight, &mut v, Defense::None, Attack::Punch, || 7);
        assert!(s.lost > 0);
        assert_eq!(s.lost, s.damage.successes);
    }

    #[test]
    fn armor_breaks_after_soaking_and_is_distinct_from_stamina() {
        let mut knight = Fighter {
            wounds: 4,
            ..KNIGHT
        };
        let mut rat = RAT;
        let s = strike(&mut rat, &mut knight, Defense::None, Attack::Strike, || 7);
        assert_eq!(s.soak.successes, 2);
        assert_eq!(s.lost, 7);
        assert!(s.broken);
        assert_eq!(knight.armor, 0);
        let mut vamp = Fighter {
            innate_soak: 3,
            ..RAT
        };
        assert!(!strike(&mut rat, &mut vamp, Defense::None, Attack::Great, || 8).broken);
        assert_eq!(vamp.innate_soak, 3);
    }
    #[test]
    fn wounds_change_turn_order_and_movement() {
        let hurt = Fighter {
            wounds: 3,
            ..KNIGHT
        };
        assert_eq!(hurt.pool(), 5);
        assert_eq!(hurt.movement(), 8.);
        assert!(hurt.initiative(3) > RAT.initiative(3));
        assert!(hurt.initiative(3) < RAT.initiative(4));
        assert_eq!(
            Fighter {
                wounds: 7,
                ..KNIGHT
            }
            .pool(),
            0
        );
    }
    #[test]
    fn called_shots_and_great_blows() {
        for (kind, diff, n) in [
            (Attack::Head, 8, 12),
            (Attack::Great, 7, 13),
            (Attack::Shot, 6, 7),
        ] {
            let (mut knight, mut rat) = (KNIGHT, RAT);
            let s = strike(&mut knight, &mut rat, Defense::None, kind, || 8);
            assert_eq!(s.difficulty, diff);
            assert_eq!(s.damage.dice.len(), n);
        }
    }
    #[test]
    fn vampire_staking_and_warded_water() {
        let mut k = KNIGHT;
        let mut v = Fighter {
            vampire: true,
            armor: 2,
            ..RAT
        };
        let s = strike(&mut k, &mut v, Defense::None, Attack::Stake, || 8);
        assert!(!s.staked);
        let s = strike(&mut k, &mut v, Defense::None, Attack::Water, || 7);
        assert!(s.soak.dice.is_empty());
        assert!(!s.broken);
        assert_eq!(v.aggravated, 7);
        v = Fighter {
            vampire: true,
            ..RAT
        };
        assert!(strike(&mut k, &mut v, Defense::None, Attack::Stake, || 9).staked);
    }

    #[test]
    fn specialty_and_willpower_are_independent() {
        let w = Roll::test(3, 6, true, false, true, &mut || 1);
        assert_eq!(w.successes, 1);
        assert!(!w.botch);
        let mut dice = [1, 10].into_iter();
        assert_eq!(
            Roll::test(2, 6, true, true, false, &mut || dice.next().unwrap()).successes,
            1
        );
        assert!(KNIGHT.defense_specialty(Defense::Dodge(0)));
        assert!(!KNIGHT.defense_specialty(Defense::Parry(0)));
    }
    #[test]
    fn multiple_actions_and_fast_arrows() {
        let mut f = KNIGHT;
        f.mods.step = 1;
        assert_eq!(f.defense_pool(Defense::Dodge(0)), 5);
        assert_eq!(f.defense_difficulty(Defense::Dodge(0), Attack::Shot), 9);
        f.mods.step = 2;
        assert_eq!(f.attack_pool(Attack::Strike), 4);
        assert!(Attack::Riposte.allowed_in_series(f, RAT));
        f.outnumbered = 1;
        assert!(!Attack::Riposte.allowed_in_series(f, RAT));
        assert_eq!(
            RAT.defense_difficulty(Defense::Dodge(0), Attack::Riposte),
            8
        );
        f.mods.step = 3;
        assert!(!Attack::Shot.allowed_in_series(f, RAT));
        assert_eq!(Attack::Shot.range_penalty(f.weapon, 121.), Some(2));
        assert_eq!(Attack::Shot.range_penalty(f.weapon, 181.), None);
    }
    #[test]
    fn paid_fortitude_replaces_the_die_once() {
        let mut a = KNIGHT;
        let mut v = Fighter {
            vampire: true,
            fortitude: 1,
            armor: 0,
            shield: false,
            ..KNIGHT
        };
        let base = Attack::Strike.soak_pool(a, v);
        v.mods.active_fortitude = true;
        assert_eq!(Attack::Strike.soak_pool(a, v) + 1, base);
        let hit = strike(&mut a, &mut v, Defense::None, Attack::Strike, || 8);
        assert_eq!(hit.automatic_soak, 1);
        assert_eq!(hit.soak.dice.len(), usize::from(base - 1));
        assert_eq!(
            hit.lost,
            hit.damage.successes.saturating_sub(hit.soak.successes + 1)
        );
        assert_eq!(Attack::Water.soak_pool(a, v), 0);
    }
    #[test]
    fn defense_and_damage_types() {
        let mut vamp = Fighter {
            vampire: true,
            stamina: 3,
            fortitude: 1,
            armor: 2,
            ..RAT
        };
        assert_eq!(vamp.soak(Damage::Aggravated, 0, false), 3);
        assert_eq!(vamp.soak(Damage::Lethal, 2, false), 4);
        assert_eq!(KNIGHT.soak(Damage::Lethal, 0, false), 2);
        assert_eq!(KNIGHT.soak(Damage::Bashing, 0, false), 5);
        assert!(!RAT.can_block(Damage::Lethal));
        assert!(KNIGHT.can_block(Damage::Lethal));
        let s = strike(
            &mut KNIGHT.clone(),
            &mut vamp,
            Defense::None,
            Attack::Kick,
            || 8,
        );
        assert_eq!(s.lost, (s.damage.successes - 6) / 2);
        assert_eq!(s.lost, vamp.bashing);
        vamp.injure(Damage::Bashing, 7 - vamp.wounds);
        assert!(vamp.conscious());
        vamp.injure(Damage::Bashing, 1);
        assert!(!vamp.conscious());
        vamp.injure(Damage::Aggravated, 1);
        vamp.heal(7);
        assert_eq!((vamp.wounds, vamp.aggravated), (1, 1));
    }
    #[test]
    fn piercing_and_bypass_change_soak_but_not_the_break_threshold() {
        let target = Fighter {
            vampire: true,
            armor: 3,
            ..RAT
        };
        let mut knife = Fighter {
            weapon: Weapon::Dagger,
            damage: 4,
            ..KNIGHT
        };
        for (attack, soak) in [(Attack::Bypass, 2), (Attack::Strike, 3)] {
            for successes in [5, 6] {
                let mut victim = target;
                let mut dice = [
                    9,
                    9,
                    2,
                    2,
                    2,
                    2,
                    6,
                    6,
                    6,
                    6,
                    6,
                    if successes == 6 { 6 } else { 2 },
                ]
                .into_iter();
                let s = strike(&mut knife, &mut victim, Defense::None, attack, || {
                    dice.next().unwrap_or(6)
                });
                assert_eq!(s.damage.successes, successes);
                assert_eq!(s.soak.successes, soak);
                assert_eq!(s.lost, successes - soak);
                assert_eq!(s.broken, successes == 6);
                assert_eq!(victim.armor, if s.broken { 0 } else { 3 });
            }
        }
    }
    #[test]
    fn one_armor_class_penalizes_dexterity_and_initiative_only() {
        for (armor, penalty) in [0, 0, 1, 1, 2, 3].into_iter().enumerate() {
            let f = Fighter {
                armor: armor as u8,
                ..KNIGHT
            };
            assert_eq!(f.initiative(1), (8 - i16::from(penalty), 7));
            assert_eq!(f.attack_pool(Attack::Strike), 7 - penalty);
            assert_eq!(f.defense_pool(Defense::Dodge(0)), 7 - penalty);
            assert_eq!(f.attack_pool(Attack::Clinch), 5);
            assert_eq!(f.soak(Damage::Lethal, 0, false), f.armor);
            assert_eq!(f.soak(Damage::Lethal, 0, true), 0);
            assert_eq!(f.soak(Damage::Bashing, 0, true), f.stamina);
        }
    }
    #[test]
    fn natural_attacks_use_brawl_and_mortal_vitals_are_vulnerable() {
        let beast = Fighter {
            skill: 0,
            brawl: 3,
            ..RAT
        };
        assert_eq!(beast.attack_pool(Attack::Strike), 6);
        assert_eq!(beast.attack_pool(Attack::Bite), 7);
        assert_eq!(Attack::Bite.inflicted_damage(beast, KNIGHT), Damage::Lethal);
        let fists = Fighter {
            weapon: Weapon::Unarmed,
            damage: KNIGHT.strength,
            ..KNIGHT
        };
        let vampire = Fighter {
            vampire: true,
            ..RAT
        };
        for a in [Attack::Head, Attack::Precise] {
            assert_eq!(a.inflicted_damage(fists, RAT), Damage::Lethal);
            assert_eq!(a.inflicted_damage(fists, vampire), Damage::Bashing);
            assert_eq!(a.inflicted_damage(KNIGHT, vampire), Damage::Lethal);
        }
        assert_eq!(
            Attack::Bite.inflicted_damage(beast, vampire),
            Damage::Aggravated
        );
    }
    #[test]
    fn full_defense_rechecks_gear_pool_and_incoming_attack() {
        let mut f = KNIGHT;
        assert!(!f.can_defend(Defense::Parry(0), Attack::Shot, KNIGHT));
        assert!(!f.can_defend(Defense::Parry(6), Attack::Strike, RAT));
        assert!(f.can_defend(Defense::Block(0), Attack::Strike, RAT));
        f.armor = 0;
        assert!(!f.can_defend(Defense::Block(1), Attack::Strike, RAT));
        assert!(f.can_defend(Defense::Block(1), Attack::Punch, RAT));
        f.mods.step = 2;
        assert!(!f.can_defend(Defense::Dodge(0), Attack::Shot, KNIGHT));
        f.mods.step = 0;
        assert!(f.can_defend(Defense::Dodge(0), Attack::Shot, KNIGHT));
    }
    #[test]
    fn offhand_parry_keeps_sword_guard_and_counters_with_dagger() {
        let mut f = KNIGHT;
        f.mods.parrying_dagger = true;
        f.damage += 2; // The blessed sword's bonus belongs to that weapon.
        let mut target = Fighter { armor: 2, ..RAT };
        let s = strike(&mut target, &mut f, Defense::Parry(0), Attack::Strike, || 6);
        assert_eq!((s.difficulty, s.defense_difficulty), (7, 5));
        assert!(s.counter);
        assert_eq!(s.damage.dice.len(), 4 + 6);
        assert!(s.soak.dice.is_empty());
        assert_eq!((f.weapon, f.damage), (Weapon::Sword, 7));
    }
    #[test]
    fn continuing_clinch_has_no_attack_or_defense_roll() {
        let mut f = KNIGHT;
        assert_eq!(f.attack_pool(Attack::Crush), 0);
        assert_eq!(Attack::Crush.hit_chance(f, RAT), 100);
        let s = strike(
            &mut f,
            &mut RAT.clone(),
            Defense::Dodge(0),
            Attack::Crush,
            || 6,
        );
        assert!(s.attack.dice.is_empty() && s.defense.dice.is_empty());
        assert_eq!((s.damage.dice.len(), s.soak.dice.len()), (3, 2));
        assert_eq!(s.lost, 1);
        f.wounds = 7;
        f.mods.willpower = true;
        assert_eq!(Attack::Crush.hit_chance(f, RAT), 0);
        let s = strike(
            &mut f,
            &mut RAT.clone(),
            Defense::None,
            Attack::Crush,
            || panic!(),
        );
        assert!(!s.connected);
    }
    #[test]
    fn wounds_reduce_strength_damage_after_net_hits_but_never_reflexive_soak() {
        let mut hurt = Fighter {
            wounds: 4,
            ..KNIGHT
        };
        let s = strike(
            &mut hurt,
            &mut RAT.clone(),
            Defense::None,
            Attack::Strike,
            || 6,
        );
        assert_eq!((s.attack.successes, s.damage.dice.len()), (4, 7));
        assert_eq!(Attack::Throw.damage_pool(hurt, 1), 3);
        assert_eq!(Attack::Crush.damage_pool(hurt, 1), 1);
        assert_eq!(Attack::Shot.damage_pool(hurt, 1), 3);
        assert_eq!(Attack::Water.damage_pool(hurt, 1), 5);
        assert_eq!(hurt.soak(Damage::Bashing, 0, false), 5);
        hurt.wounds = 6;
        assert_eq!(Attack::Punch.damage_pool(hurt, 1), 0);
        assert_eq!(Attack::Punch.damage_pool(hurt, 3), 1);
        hurt.mods.ignore_pain = true;
        assert_eq!(Attack::Punch.damage_pool(hurt, 3), 6);
    }
    #[test]
    fn celerity_adds_dexterity_dice_and_offsets_only_series_difficulty() {
        let mut f = Fighter {
            celerity: 2,
            ..KNIGHT
        };
        assert_eq!(f.initiative(2), (10, 9));
        assert_eq!(f.movement(), 17.);
        assert_eq!(f.attack_pool(Attack::Clinch), 5);
        assert_eq!(f.attack_pool(Attack::Strike), 8);
        f.mods.step = 2;
        assert_eq!(f.defense_difficulty(Defense::Dodge(0), Attack::Shot), 10);
        f.mods.active_celerity = true;
        assert_eq!(f.defense_difficulty(Defense::Dodge(0), Attack::Shot), 6);
        assert_eq!(f.attack_pool(Attack::Strike), 6);
        f.mods.step = 3;
        assert_eq!(f.difficulty_penalty(), 1);
        assert_eq!(f.attack_pool(Attack::Strike), 5);
    }
    #[test]
    fn immobilized_and_extras() {
        let mut held = Fighter {
            track: HealthTrack::Extra,
            ..RAT
        };
        held.mods.immobile = true;
        let s = strike(
            &mut KNIGHT.clone(),
            &mut held,
            Defense::Dodge(0),
            Attack::Strike,
            || 1,
        );
        assert!(s.attack.dice.is_empty() && s.defense.dice.is_empty() && s.damage.dice.is_empty());
        assert_eq!(s.lost, 5);
        assert!(!held.conscious());
        assert_eq!(held.wounds, 3);
        held.heal(1);
        assert_eq!(held.penalty(), 3);
        held.heal(1);
        assert_eq!(held.penalty(), 1);
    }

    #[test]
    fn called_shots_preserve_delivery_and_apply_each_modifier_once() {
        let archer = Fighter {
            weapon: Weapon::Spear,
            damage: 6,
            ..KNIGHT
        };
        let victim = Fighter {
            armor: 3,
            helmet: true,
            ..RAT
        };
        for (delivery, dice, damage, reach, piercing) in [
            (Delivery::Melee, 6, 6, 2., 2),
            (Delivery::Bow, 5, 2, 60., 2),
            (Delivery::Throw, 6, 5, 40., 2),
        ] {
            for (zone, difficulty, bonus, armor) in [
                (Location::Body, 6, 0, 3),
                (Location::Arm, 7, 0, 3),
                (Location::Leg, 7, 0, 3),
                (Location::Head, 8, 1, 1),
                (Location::Hand, 8, 1, 0),
                (Location::Eye, 9, 2, 1),
                (Location::Heart, 9, 2, 3),
            ] {
                for bypass in [false, true] {
                    let a = Attack::called(delivery, zone, bypass);
                    assert_eq!(a.aimed(), Some((delivery, zone, bypass)));
                    assert_eq!(archer.attack_pool(a), dice);
                    assert_eq!(a.base_damage(archer), damage + bonus);
                    assert_eq!(a.range(archer.weapon), reach);
                    assert_eq!(a.piercing(archer), piercing);
                    assert_eq!(a.armor_rating(victim), armor);
                    assert_eq!(
                        a.soak_pool(archer, victim),
                        if bypass {
                            0
                        } else {
                            armor.saturating_sub(piercing)
                        }
                    );
                    let added = 2 * u8::from(bypass && armor > 0);
                    assert_eq!(a.difficulty(archer, victim), (difficulty + added).min(10));
                    if bypass && armor == 0 {
                        assert_eq!(a.hit_chance(archer, victim), 0);
                    }
                }
            }
        }
        assert_eq!(
            Attack::called(Delivery::Melee, Location::Eye, false),
            Attack::Precise
        );
        assert_eq!(
            Attack::called(Delivery::Melee, Location::Leg, false),
            Attack::Limb
        );
        assert_eq!(
            Attack::called(Delivery::Bow, Location::Body, false),
            Attack::Shot
        );
        let knife = Fighter {
            weapon: Weapon::Dagger,
            damage: 4,
            ..KNIGHT
        };
        let thrown = Attack::called(Delivery::Throw, Location::Heart, false);
        assert_eq!(thrown.piercing(knife), 0);
        assert_eq!(thrown.range(knife.weapon), 20.);
        assert_eq!(thrown.base_damage(knife), 6);
        let s = strike(
            &mut knife.clone(),
            &mut victim.clone(),
            Defense::None,
            thrown,
            || 9,
        );
        assert_eq!((s.attack.dice.len(), s.damage.dice.len()), (6, 12));
        assert!(!s.staked);
    }
    #[test]
    fn uncovered_limbs_and_bypass_do_not_create_extra_soak_or_series_attacks() {
        let mut f = KNIGHT;
        let mut target = Fighter { armor: 2, ..RAT };
        let limb = Attack::called(Delivery::Melee, Location::Leg, false);
        assert!(!limb.protected(target));
        let s = strike(&mut f, &mut target, Defense::None, limb, || 8);
        assert!(s.soak.dice.is_empty() && !s.broken);
        assert_eq!(target.armor, 2);
        let bypass = Attack::called(Delivery::Melee, Location::Arm, true);
        assert_eq!(bypass.difficulty(f, target), 9);
        f.mods.step = 1;
        assert!(!bypass.allowed_in_series(f, target));
        assert_eq!(bypass.hit_chance(f, target), 0);
        assert!(!strike(&mut f, &mut target, Defense::None, bypass, || panic!()).connected);
    }
    #[test]
    fn exploding_actions_chain_cancel_and_replace_specialties() {
        let mut faces = [10, 4, 10, 1].into_iter();
        let roll = Roll::action(2, 6, true, false, true, &mut || faces.next().unwrap());
        assert_eq!(roll.faces(), "X4X1");
        assert_eq!((roll.extra_dice, roll.successes, roll.botch), (2, 1, false));
        let mut faces = [10, 1].into_iter();
        let roll = Roll::action(1, 6, false, false, true, &mut || faces.next().unwrap());
        assert_eq!((roll.successes, roll.botch), (0, false));
        let classic = Roll::action(2, 6, true, false, false, &mut || 10);
        assert_eq!((classic.extra_dice, classic.successes), (0, 4));
        let forced = Roll::action(2, 6, false, true, true, &mut || 1);
        assert_eq!((forced.successes, forced.botch), (1, false));
        let stuck = Roll::action(1, 6, false, false, true, &mut || 10);
        assert_eq!((stuck.extra_dice, stuck.successes), (64, 65));
    }
    #[test]
    fn attack_and_defense_explode_but_damage_and_soak_are_ordinary() {
        let mut a = Fighter {
            dex: 1,
            brawl: 0,
            ..RAT
        };
        let mut d = Fighter {
            dex: 2,
            athletics: 0,
            ..KNIGHT
        };
        a.mods.exploding = true;
        d.mods.exploding = true;
        let mut dice = [10, 10, 7, 10, 2].into_iter();
        let s = strike(&mut a, &mut d, Defense::Dodge(0), Attack::Strike, || {
            dice.next().unwrap_or(10)
        });
        assert_eq!((s.attack.extra_dice, s.defense.extra_dice), (2, 1));
        assert_eq!((s.damage.extra_dice, s.soak.extra_dice), (0, 0));
        assert_eq!((s.damage.successes, s.soak.successes, s.lost), (5, 2, 3));
    }
    #[test]
    fn a_blast_does_not_roll_to_hit_each_bystander() {
        let caught = || {
            Some(Roll {
                successes: 1,
                ..Default::default()
            })
        };
        // It catches them even when no dice would be left for a roll.
        for penalty in [0, 20] {
            let (mut a, mut v) = (KNIGHT, KNIGHT);
            a.mods.attack_penalty = penalty;
            let miss = strike(&mut a, &mut v, Defense::None, Attack::Grenade, || 2);
            assert!(!miss.connected);
            assert_eq!(miss.attack.dice.is_empty(), penalty > 0);
            let s = strike_share(
                &mut a,
                &mut v,
                Defense::None,
                Attack::Grenade,
                caught(),
                || 2,
            );
            assert!(s.attack.dice.is_empty() && s.connected);
            assert_eq!(s.damage.dice.len(), 5);
        }
        // Any other attack still needs its own roll.
        let (mut a, mut v) = (KNIGHT, KNIGHT);
        let s = strike_share(
            &mut a,
            &mut v,
            Defense::None,
            Attack::Strike,
            caught(),
            || 2,
        );
        assert!(!s.attack.dice.is_empty() && !s.connected);
    }
    #[test]
    fn automatic_success_effects_change_the_preview_after_cancellations() {
        let mut f = Fighter {
            dex: 1,
            brawl: 0,
            ..RAT
        };
        f.mods.charm.attack = 1;
        assert_eq!(Attack::Strike.hit_chance(f, RAT), 100);
        f.mods.charm.attack = -1;
        assert_eq!(Attack::Strike.hit_chance(f, RAT), 0);
        f.mods.exploding = true;
        assert_eq!(Attack::Strike.hit_chance(f, RAT), 5);
        f.mods.willpower = true;
        assert_eq!(Attack::Strike.hit_chance(f, RAT), 49);
        f.dex = 2;
        f.mods.willpower = false;
        f.mods.exploding = false;
        assert_eq!(Attack::Strike.hit_chance(f, RAT), 25);
    }
    #[test]
    fn exploding_hit_odds_include_ones_on_bonus_dice() {
        let mut a = Fighter {
            dex: 1,
            brawl: 0,
            ..RAT
        };
        assert_eq!(Attack::Strike.hit_chance(a, RAT), 50);
        a.mods.exploding = true;
        // Of the 50% initial successes, a 10 followed by a 1 loses one point.
        assert_eq!(Attack::Strike.hit_chance(a, RAT), 49);
        a.mods.difficulty = 4;
        assert_eq!(Attack::Strike.hit_chance(a, RAT), 9);
        a.mods.willpower = true;
        assert_eq!(Attack::Strike.hit_chance(a, RAT), 100);
    }
    #[test]
    fn double_health_scales_penalty_steps_and_incapacitation_for_all_tracks() {
        for track in [
            HealthTrack::Standard,
            HealthTrack::Extra,
            HealthTrack::Rat,
            HealthTrack::Wolf,
            HealthTrack::Alligator,
            HealthTrack::Vozhd,
        ] {
            let mut normal = Fighter { track, ..KNIGHT };
            let mut long = Fighter {
                double_health: true,
                ..normal
            };
            assert_eq!(long.health(), 2 * normal.health());
            for _ in 0..normal.health() {
                long.injure(Damage::Lethal, 1);
                assert_eq!(long.penalty(), normal.penalty());
                assert_eq!(long.movement(), normal.movement());
                assert!(long.conscious());
                normal.injure(Damage::Lethal, 1);
                long.injure(Damage::Lethal, 1);
                assert_eq!(long.wound(), normal.wound());
                assert_eq!(long.conscious(), normal.conscious());
            }
            assert!(!long.conscious());
        }
        let mut v = Fighter {
            vampire: true,
            double_health: true,
            ..RAT
        };
        v.injure(Damage::Bashing, 14);
        assert!(v.conscious());
        assert_eq!(v.penalty(), 5);
        v.injure(Damage::Bashing, 1);
        assert!(!v.conscious());
        assert_eq!((v.wounds, v.bashing), (14, 13));
        v.injure(Damage::Aggravated, 1);
        v.heal(14);
        assert_eq!((v.wounds, v.aggravated, v.bashing), (1, 1, 0));
    }

    #[test]
    fn a_reprieve_also_stops_a_flood_of_bashing() {
        let mut a = KNIGHT;
        let mut v = Fighter {
            vampire: true,
            stamina: 0,
            armor: 0,
            wounds: 5,
            bashing: 5,
            ..KNIGHT
        };
        v.mods.charm.reprieve = true;
        let s = strike(&mut a, &mut v, Defense::None, Attack::Punch, || 8);
        assert!(s.connected && s.charm.rescued);
        assert!(v.conscious());
        assert_eq!(v.wounds, v.health() - 1);
    }

    #[test]
    fn a_reprieve_also_stops_a_stake() {
        let mut a = KNIGHT;
        a.armor = 0;
        let mut v = Fighter {
            stamina: 0,
            armor: 0,
            fortitude: 0,
            vampire: true,
            ..KNIGHT
        };
        v.mods.charm.reprieve = true;
        let s = strike(&mut a, &mut v, Defense::None, Attack::StakeBolt, || 9);
        assert!(s.connected);
        // The game fills every remaining box when `staked` is set.
        assert!(s.charm.rescued && !s.staked);
        assert_eq!(v.wounds, v.health() - 1);
    }

    #[test]
    fn a_free_defence_success_needs_defence_dice() {
        let grab = |guard, dispel| {
            let mut a = KNIGHT;
            let mut v = KNIGHT;
            a.mods.charm.dispel = dispel;
            v.mods.charm.guard = 1;
            strike(&mut a, &mut v, guard, Attack::Clinch, || 5)
        };
        // Nobody rolls a success, so the free one decides.
        let parry = grab(Defense::Parry(0), false);
        assert!(parry.counter && parry.connected);
        assert_eq!((parry.charm.guard, parry.defense.successes), (1, 1));
        let cancelled = grab(Defense::Parry(0), true);
        assert!(cancelled.charm.dispelled);
        for s in [cancelled, grab(Defense::None, false)] {
            assert!(!s.counter && !s.connected);
            assert_eq!((s.charm.guard, s.defense.successes), (0, 0));
        }
    }

    #[test]
    fn a_halo_also_answers_a_jet_of_flame() {
        let burn = |mut v: Fighter| {
            let mut a = KNIGHT;
            // Nothing that readies a weapon changes the flames.
            a.mods.charm.ignite = true;
            a.mods.charm.harden = true;
            let s = strike(&mut a, &mut v, Defense::None, Attack::Jet, || 8);
            (s.damage_type, s.lost, v.aggravated, s.soak.dice.len())
        };
        let mut v = Fighter {
            vampire: true,
            ..KNIGHT
        };
        assert_eq!(burn(v), (Damage::Aggravated, 1, 1, 0));
        v.mods.charm.soften = true;
        assert_eq!(burn(v), (Damage::Aggravated, 1, 1, 0));
        v.mods.charm.halo = true;
        assert_eq!(burn(v), (Damage::Lethal, 1, 0, 0));
        // Even a softer flame is soaked by Fortitude alone.
        v.fortitude = 2;
        assert_eq!(burn(v), (Damage::Lethal, 0, 0, 2));
        v.vampire = false;
        v.fortitude = 0;
        assert_eq!(burn(v), (Damage::Lethal, 1, 0, 0));
    }

    #[test]
    fn attack_property_preview_follows_the_pool_and_its_five_round_clock() {
        use Contribution::*;
        use Edge::*;
        let mut f = Fighter {
            weapon: Weapon::Spear,
            ..KNIGHT
        };
        let attack = Attack::Strike;
        f.mods.kit.add(Blade, 2);
        f.mods.kit.add(Opening, 5);
        f.mods.kit.add(Hunter, 5);
        let mut count = 0;
        for beat in 0..5 {
            f.mods.kit.beat = beat;
            let active = f.attack_gear(attack) == 1;
            assert_eq!(
                f.attack_property(attack, Blade, 2),
                Some(if active { Counts } else { OffRound })
            );
            assert_eq!(f.attack_property(attack, Hunter, 5), Some(Condition));
            assert_eq!(f.attack_property(attack, Opening, 5), Some(Condition));
            assert_eq!(f.attack_property(attack, Heavy, 5), None);
            count += u8::from(active);
        }
        assert_eq!(count, 2);
        f.mods.kit.add(Blade, 3);
        f.mods.kit.first = true;
        f.mods.kit.enemy_vampire = true;
        f.mods.kit.add(Blade, -5);
        // The curse costs a die after the cap. It cannot free a place.
        assert_eq!(f.attack_gear(attack), 1);
        assert_eq!(f.attack_property(attack, Opening, 5), Some(Counts));
        assert_eq!(f.attack_property(attack, Hunter, 5), Some(AtLimit));
        f.mods.kit.first = false;
        assert_eq!(f.attack_property(attack, Hunter, 5), Some(Counts));
        assert_eq!(f.attack_property(Attack::Crush, Blade, 2), None);
    }

    #[test]
    fn weapon_piercing_gear_also_covers_great_blows_and_ripostes() {
        let plain = Fighter {
            weapon: Weapon::Spear,
            ..KNIGHT
        };
        let mut a = plain;
        a.mods.kit.add(Edge::Shear, 5);
        for k in [
            Attack::Strike,
            Attack::Throw,
            Attack::Great,
            Attack::Riposte,
            Attack::Sweep,
            Attack::Shot,
            Attack::Impale,
            Attack::Suppress,
        ] {
            assert_eq!((k.piercing(plain), k.piercing(a)), (2, 3), "{k:?}");
            let v = Fighter { armor: 4, ..KNIGHT };
            assert_eq!(k.soak_pool(a, v) + 1, k.soak_pool(plain, v), "{k:?}");
        }
        // The blunt end of a staff gains the same point.
        let staff = Fighter {
            weapon: Weapon::Staff,
            ..a
        };
        assert_eq!(Attack::Sweep.piercing(staff), 1);
    }

    #[test]
    fn weapon_piercing_gear_stays_out_of_blows_that_do_not_use_the_weapon() {
        let mut a = KNIGHT;
        a.mods.kit.add(Edge::Shear, 5);
        let gap = |v| Attack::called(v, Location::Body, true);
        for k in [
            Attack::Stake,
            Attack::Water,
            Attack::Kick,
            Attack::Punch,
            Attack::Tackle,
            Attack::Sweep,
            Attack::Clinch,
            Attack::Crush,
            Attack::Bite,
            Attack::Jet,
            Attack::Vial,
            Attack::Grenade,
            Attack::StakeBolt,
            // These already go around the armour.
            gap(Delivery::Melee),
            gap(Delivery::Bow),
            gap(Delivery::Throw),
        ] {
            assert_eq!(k.piercing(a), k.piercing(KNIGHT), "{k:?}");
        }
        // Claws and fists are not a weapon either.
        for weapon in [Weapon::Feral, Weapon::Unarmed] {
            for k in [Attack::Strike, Attack::Great] {
                assert_eq!(k.piercing(Fighter { weapon, ..a }), 0, "{k:?}");
            }
        }
    }

    #[test]
    fn a_long_bone_is_blunt_and_counts_in_full_against_a_vampire() {
        let bone = Fighter {
            weapon: Weapon::Club,
            damage: KNIGHT.strength + 2,
            ..KNIGHT
        };
        let vampire = Fighter {
            vampire: true,
            armor: 0,
            ..KNIGHT
        };
        assert_eq!(Attack::Strike.damage_type(bone), Damage::Bashing);
        assert_eq!(Attack::Strike.piercing(bone), 0);
        assert!(!Attack::Strike.unarmed(bone.weapon));
        // Six net successes and five dice of damage meet three dice of soak.
        let wound = |weapon, kind| {
            let mut a = Fighter { weapon, ..bone };
            // The victim's soak finds nothing but ones.
            let mut faces = std::iter::repeat_n(9, 18).chain(std::iter::repeat(1));
            strike(&mut a, &mut vampire.clone(), Defense::None, kind, || {
                faces.next().unwrap()
            })
            .lost
        };
        let (whole, half) = (
            wound(Weapon::Club, Attack::Strike),
            wound(Weapon::Staff, Attack::Strike),
        );
        assert!(half > 0 && whole / 2 == half, "{whole} {half}");
        // The foot of whoever holds the bone is still a foot.
        for kind in [Attack::Kick, Attack::Punch, Attack::Sweep] {
            assert!(kind.halved(bone, vampire, Damage::Bashing), "{kind:?}");
        }
        assert!(!Attack::Strike.halved(bone, vampire, Damage::Bashing));
        assert!(!Attack::Strike.halved(bone, KNIGHT, Damage::Bashing));
    }

    #[test]
    fn a_relic_forbids_one_defence_and_leaves_the_others() {
        let mut f = Fighter {
            shield: true,
            ..KNIGHT
        };
        let pools = |f: Fighter| {
            [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)].map(|d| f.defense_pool(d))
        };
        let [parry, dodge, block] = pools(f);
        assert!(parry > 0 && dodge > 0 && block > 0);
        f.mods.relic.no_parry = true;
        assert_eq!(pools(f), [0, dodge, block]);
        assert!(!f.can_parry());
        f.mods.relic.no_dodge = true;
        assert_eq!(pools(f), [0, 0, block]);
        assert!(!f.can_defend(Defense::Dodge(0), Attack::Strike, RAT));
        assert!(f.can_defend(Defense::Block(0), Attack::Strike, RAT));
        f.mods.relic = Relic {
            no_block: true,
            ..Relic::NONE
        };
        assert_eq!(pools(f), [parry, dodge, 0]);
        assert!(!f.can_defend(Defense::Block(0), Attack::Strike, RAT));
    }

    #[test]
    fn a_driving_kick_lands_without_a_wound() {
        let mut a = KNIGHT;
        a.mods.relic.harmless = true;
        assert_eq!(Attack::Kick.damage_pool(a, 5), 0);
        assert_eq!(Attack::Kick.automatic_damage(a, 5), 0);
        assert!(Attack::Punch.damage_pool(a, 1) > 0);
        let kick = |mut a: Fighter| {
            let mut v = RAT;
            strike(&mut a, &mut v, Defense::None, Attack::Kick, || 9)
        };
        let s = kick(a);
        assert!(s.connected && s.lost == 0 && s.damage.dice.is_empty());
        assert!(kick(KNIGHT).lost > 0);
        // A sweep that only fells works the same way. Nothing else does.
        assert_eq!(Attack::Sweep.damage_pool(a, 5), 0);
        assert!(Attack::Sweep.damage_pool(KNIGHT, 0) > 0);
        assert!(!Attack::Tackle.drives(a) && Attack::Tackle.damage_pool(a, 0) > 0);
    }
    #[test]
    fn a_sure_eye_takes_the_place_out_of_a_called_shot_and_nothing_else() {
        use super::super::firearms::{Fire, Gun, Mode};
        let knife = Fighter {
            weapon: Weapon::Dagger,
            ..KNIGHT
        };
        let victim = Fighter {
            armor: 3,
            helmet: true,
            ..RAT
        };
        let mut sure = knife;
        sure.mods.relic.precise = true;
        let gun = |mode| {
            Delivery::Bullet(Fire {
                gun: Gun::Smg,
                mode,
                off: false,
            })
        };
        for delivery in [
            Delivery::Melee,
            Delivery::Bow,
            Delivery::Throw,
            gun(Mode::Single),
            gun(Mode::Burst),
        ] {
            let (body, ..) =
                Attack::called(delivery, Location::Body, false).difficulty_parts(knife, victim);
            for zone in Location::ALL {
                for bypass in [false, true] {
                    let a = Attack::called(delivery, zone, bypass);
                    let gap = 2 * u8::from(bypass && a.protected(victim));
                    let (plain, guard, cover) = a.difficulty_parts(knife, victim);
                    assert_eq!(plain, body + zone.difficulty() + gap, "{a:?}");
                    // The gap in the armour, the recoil, guard and cover stay.
                    assert_eq!(
                        a.difficulty_parts(sure, victim),
                        (body + gap, guard, cover),
                        "{a:?}"
                    );
                    // Ten is the most a roll can ask for, with or without it.
                    let eased = a.difficulty(sure, victim);
                    let saves = zone.difficulty() > 0 && eased < 10;
                    assert_eq!(eased < a.difficulty(knife, victim), saves, "{a:?}");
                    // An eye is worth as much as ever.
                    assert_eq!(a.base_damage(sure), a.base_damage(knife));
                    assert_eq!(sure.attack_pool(a), knife.attack_pool(a));
                    assert!(a.hit_chance(sure, victim) >= a.hit_chance(knife, victim));
                }
            }
        }
        // The roll and the number the player reads are one and the same.
        let eye = Attack::called(Delivery::Melee, Location::Eye, false);
        let mut faces = [6, 6, 6, 6, 6, 6, 1, 1, 1, 1, 1, 1, 1].into_iter().cycle();
        let hit = strike(
            &mut sure.clone(),
            &mut victim.clone(),
            Defense::None,
            eye,
            || faces.next().unwrap(),
        );
        assert_eq!(hit.difficulty, eye.difficulty(sure, victim));
        assert_eq!(hit.difficulty + 3, eye.difficulty(knife, victim));
        // A stake for the heart is a blow of its own.
        for a in [Attack::Stake, Attack::Impale, Attack::Kick, Attack::Hold] {
            assert_eq!(a.difficulty(sure, victim), a.difficulty(knife, victim));
        }
    }
    #[test]
    fn a_relics_damage_dice_come_on_top_of_every_other_source() {
        let mut f = KNIGHT;
        let plain = Attack::Strike.damage_pool(f, 2);
        f.mods.charm.damage = 2;
        f.mods.relic.damage = Some(("Sister blade", 2));
        assert_eq!(Attack::Strike.damage_pool(f, 2), plain + 4);
        // A bite that only drinks and a hold wound nobody.
        assert_eq!(Attack::Hold.damage_pool(f, 2), 0);
    }

    #[test]
    fn the_hold_line_is_named_after_the_move_it_improves() {
        let mut a = KNIGHT;
        let plain = a.attack_pool(Attack::Hold);
        a.mods.kit.add(Edge::Pressure, 5);
        assert_eq!(a.attack_pool(Attack::Hold), plain + 1);
        // Pressing an existing hold is Crush, which rolls no attack dice at all.
        assert_eq!(a.attack_pool(Attack::Crush), 0);
        assert_eq!(Edge::Pressure.label(), "Start a hold");
    }
}
