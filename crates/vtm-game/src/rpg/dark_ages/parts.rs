//! What a number of the rules is made of. A rule function that adds things up
//! writes every step into a ledger while it computes, so the reasons on screen
//! can never drift from the dice that are rolled. The combat code passes `()`,
//! which writes nothing and costs nothing.
use super::*;

/// One step of a sum, in the order a player adds it up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub name: &'static str,
    pub n: f32,
}

pub trait Ledger {
    const SILENT: bool;
    fn note(&mut self, name: &'static str, n: f32);
}
impl Ledger for () {
    const SILENT: bool = true;
    #[inline(always)]
    fn note(&mut self, _: &'static str, _: f32) {}
}
impl Ledger for Vec<Part> {
    const SILENT: bool = false;
    /// Steps that change nothing are left out.
    fn note(&mut self, name: &'static str, n: f32) {
        if n != 0. {
            self.push(Part { name, n });
        }
    }
}

/// A running sum that writes down each step.
pub struct Tally<'a, L> {
    n: i32,
    book: &'a mut L,
}
impl<'a, L: Ledger> Tally<'a, L> {
    #[inline(always)]
    pub fn new(book: &'a mut L) -> Self {
        Self { n: 0, book }
    }
    #[inline(always)]
    pub fn add(&mut self, name: &'static str, n: impl Into<i32>) -> &mut Self {
        let n = n.into();
        self.n += n;
        self.book.note(name, n as f32);
        self
    }
    #[inline(always)]
    pub fn less(&mut self, name: &'static str, n: impl Into<i32>) -> &mut Self {
        self.add(name, -n.into())
    }
    #[inline(always)]
    pub fn floor(&mut self) -> &mut Self {
        self.add("Never below zero", (-self.n).max(0))
    }
    #[inline(always)]
    pub fn cap(&mut self, name: &'static str, limit: impl Into<i32>) -> &mut Self {
        self.less(name, (self.n - limit.into()).max(0))
    }
    /// The shots of one trigger pull share the dice.
    fn share(&mut self, by: u8) -> &mut Self {
        let by = i32::from(by.max(1));
        self.less("Shared by the shots", self.n - self.n / by)
    }
    #[inline(always)]
    pub fn count(&self) -> i32 {
        self.n
    }
    #[inline(always)]
    pub fn total(&self) -> u8 {
        self.n.clamp(0, 255) as u8
    }
}

/// The number of the rules that a cause changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// Dice more or fewer on an attack.
    More,
    Fewer,
    Difficulty,
    Dexterity,
    Damage,
}

macro_rules! causes {
    ($($name:ident => ($field:ident, $label:literal)),+ $(,)?) => {
        /// Everything in a fight that changes a roll for a while. The list is
        /// in the order in which the reasons are shown. It is never saved.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Cause { $($name),+ }
        impl Cause {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
            pub fn label(self) -> &'static str {
                match self { $(Self::$name => $label),+ }
            }
            pub fn field(self) -> Field {
                match self { $(Self::$name => Field::$field),+ }
            }
        }
    };
}
causes! {
    Aim => (More, "Aim"),
    Flank => (More, "Open side of the target"),
    Opening => (More, "Opening on the target"),
    Reeling => (More, "Target blinded or held"),
    Reckless => (More, "Target blind with rage"),
    Frenzy => (More, "Frenzy"),
    Fury => (More, "Fury over a fallen friend"),
    Inspired => (More, "Blood rage"),
    Precision => (More, "Studied its target"),
    Leading => (More, "Gift: Wayfinder"),
    Reading => (More, "Gift: Tell"),
    Stumble => (Fewer, "Stumbled"),
    Walk => (Fewer, "Walking while wounded"),
    Gloom => (Fewer, "Curse"),
    Fear => (Fewer, "Mind under attack"),
    Shaken => (Fewer, "Shaken"),
    Adrift => (Fewer, "Leaderless or dazzled"),
    Bent => (Fewer, "Warped weapon"),
    Withered => (Fewer, "Withered body"),
    Masked => (Fewer, "Target hard to see"),
    Faded => (Fewer, "Target fading from view"),
    Veiled => (Fewer, "Gift: Blind Spot"),
    Reach => (Fewer, "Spear keeps you away"),
    Unbalanced => (Difficulty, "Off balance"),
    Lights => (Difficulty, "Wandering lights"),
    Jaws => (Difficulty, "Unwieldy jaws"),
    Range => (Difficulty, "Distance"),
    Harried => (Difficulty, "Distracted"),
    Ghosted => (Difficulty, "Hostile power"),
    Limb => (Difficulty, "Injured limb"),
    Warned => (Dexterity, "Warned by a power"),
    Memory => (Dexterity, "Foresaw this attack"),
    Bane => (Damage, "Blessed blade"),
    Bones => (Damage, "Bone spurs"),
    Decay => (Damage, "Decayed weapon"),
}

/// How much of each modifier comes from which cause.
#[derive(Clone, Copy, Debug)]
pub struct Causes([i8; Cause::ALL.len()]);
impl Causes {
    pub const NONE: Self = Self([0; Cause::ALL.len()]);
    fn add(&mut self, c: Cause, n: i8) {
        let slot = &mut self.0[c as usize];
        *slot = slot.saturating_add(n);
    }
    pub fn get(&self, c: Cause) -> i8 {
        self.0[c as usize]
    }
}
impl Default for Causes {
    fn default() -> Self {
        Self::NONE
    }
}

impl Modifiers {
    /// Change a modifier and keep the reason.
    pub fn add(&mut self, c: Cause, n: u8) {
        let slot = match c.field() {
            Field::More => &mut self.attack_bonus,
            Field::Fewer => &mut self.attack_penalty,
            Field::Difficulty => &mut self.difficulty,
            Field::Dexterity | Field::Damage => {
                debug_assert!(false, "this cause changes the fighter");
                return;
            }
        };
        *slot += n;
        self.causes.add(c, n as i8);
    }
    /// Take back what a cause added, up to `n`.
    pub fn undo(&mut self, c: Cause, n: u8) {
        let slot = match c.field() {
            Field::More => &mut self.attack_bonus,
            Field::Fewer => &mut self.attack_penalty,
            Field::Difficulty => &mut self.difficulty,
            Field::Dexterity | Field::Damage => return,
        };
        let n = n.min(*slot);
        *slot -= n;
        self.causes.add(c, -(n as i8));
    }
}
impl Fighter {
    /// A cause that changes Dexterity or weapon damage itself.
    pub fn shift(&mut self, c: Cause, n: i8) {
        let slot = match c.field() {
            Field::Dexterity => &mut self.dex,
            Field::Damage => &mut self.damage,
            _ => {
                debug_assert!(false, "this cause changes a modifier");
                return;
            }
        };
        let old = *slot;
        *slot = old.saturating_add_signed(n);
        let real = (i16::from(*slot) - i16::from(old)) as i8;
        self.mods.causes.add(c, real);
    }
    /// The whole effect on one field, split by its causes. What no cause
    /// explains is shown as well, so the sum is always right.
    #[inline]
    fn tell<L: Ledger>(&self, field: Field, total: i32, sign: i32, t: &mut Tally<L>) {
        if L::SILENT {
            t.n += sign * total;
            return;
        }
        let mut rest = total;
        for &c in Cause::ALL.iter().filter(|c| c.field() == field) {
            let n = i32::from(self.mods.causes.get(c));
            rest -= n;
            t.add(c.label(), sign * n);
        }
        for &(name, n) in self.mods.relic.attack.iter().flatten() {
            let n = match field {
                Field::More => i32::from(n.max(0)),
                Field::Fewer => -i32::from(n.min(0)),
                _ => 0,
            };
            rest -= n;
            t.add(name, sign * n);
        }
        t.add(UNKNOWN, sign * rest);
    }
    fn caused(&self, field: Field) -> i32 {
        Cause::ALL
            .iter()
            .filter(|c| c.field() == field)
            .map(|&c| i32::from(self.mods.causes.get(c)))
            .sum()
    }
    /// Dexterity, with what a power lends to it on a line of its own.
    #[inline]
    fn tell_dexterity<L: Ledger>(&self, t: &mut Tally<L>) {
        if L::SILENT {
            t.n += i32::from(self.dex);
            return;
        }
        let lent = self.caused(Field::Dexterity);
        t.add("Dexterity", i32::from(self.dex) - lent);
        self.tell(Field::Dexterity, lent, 1, t);
    }
    /// The damage rating of the weapon in hand.
    #[inline]
    fn tell_weapon<L: Ledger>(&self, t: &mut Tally<L>) {
        if L::SILENT {
            t.n += i32::from(self.damage);
            return;
        }
        let lent = self.caused(Field::Damage);
        let own = i32::from(self.damage) - lent;
        let strength = i32::from(self.strength).min(own);
        t.add("Strength", strength);
        t.add(WEAPON, own - strength);
        self.tell(Field::Damage, lent, 1, t);
    }
}
/// Rings, relics and clothes that carry a power.
pub const GEAR: &str = "Worn gear";
/// The line for the rating of the weapon. A window may name the weapon here.
pub const WEAPON: &str = "Weapon";
/// Shown when no cause was given. The proof test fails on it.
pub const UNKNOWN: &str = "Other conditions";

impl Fighter {
    /// Wounds, earlier actions and armour take their dice.
    #[inline]
    fn settle<L: Ledger>(&self, t: &mut Tally<L>, dexterity: bool) {
        if !self.conscious() {
            let n = t.n;
            t.less("Unconscious", n);
            return;
        }
        if dexterity {
            t.add("Celerity", self.celerity);
            t.less("Armour weight", self.armor_penalty());
        }
        t.less("Wounds", self.penalty());
        t.less("Several actions this turn", self.step_cost());
        t.floor();
    }
    pub fn pool_for_in(
        self,
        base: &[(&'static str, u8)],
        dexterity: bool,
        l: &mut impl Ledger,
    ) -> u8 {
        let mut t = Tally::new(l);
        for &(name, n) in base {
            t.add(name, n);
        }
        self.settle(&mut t, dexterity);
        t.total()
    }
    /// The same for a power. Worn gear can help or hinder it.
    pub fn geared_in(self, base: &[(&'static str, u8)], gear: i8, l: &mut impl Ledger) -> u8 {
        let mut t = Tally::new(l);
        for &(name, n) in base {
            t.add(name, n);
        }
        t.add(GEAR, gear).floor();
        self.settle(&mut t, false);
        t.total()
    }
    /// A plain test of Dexterity and one ability.
    pub fn active_in(self, name: &'static str, ability: u8, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        self.tell_dexterity(t);
        t.add(name, ability);
        self.settle(t, true);
        t.total()
    }
    pub fn attack_pool_in(self, kind: Attack, l: &mut impl Ledger) -> u8 {
        if !self.can_act(kind) || kind == Attack::Crush || !kind.legal_fire() {
            return 0;
        }
        let (name, attribute, skill, ability, bonus) = kind.traits(self);
        let t = &mut Tally::new(l);
        if kind.fire().is_some() && self.mods.shots > 1 {
            // A V20 multiple-shot maneuver divides its base pool. The chronicle's
            // normal cost for the action still applies once to each declared step.
            self.tell_dexterity(t);
            t.add(skill, ability).add("Celerity", self.celerity);
            self.tell_attack_gear(kind, t);
            t.floor().share(self.mods.shots).add(kind.edge(), bonus);
            self.tell(Field::More, self.mods.attack_bonus.into(), 1, t);
            t.less("Armour weight", self.armor_penalty())
                .less("Wounds", self.penalty())
                .less("Several actions this turn", self.step_cost());
            self.tell(Field::Fewer, self.mods.attack_penalty.into(), -1, t);
            return t.floor().total();
        }
        if kind.uses_strength() {
            t.add(name, attribute);
            t.add("Potence", self.strength_dice() - self.strength);
        } else {
            self.tell_dexterity(t);
        }
        t.add(skill, ability).add(kind.edge(), bonus);
        self.tell(Field::More, self.mods.attack_bonus.into(), 1, t);
        self.tell_attack_gear(kind, t);
        t.floor();
        // Ghouls & Revenants p.180. Cap even a Strength-based clinch before
        // wound and multiple-action penalties. Damage and opposed escapes are separate.
        if self.track == HealthTrack::Vozhd {
            t.cap("Too bulky for more", self.dex + self.brawl);
        }
        self.settle(t, !kind.uses_strength());
        self.tell(Field::Fewer, self.mods.attack_penalty.into(), -1, t);
        t.floor().total()
    }
    pub fn defense_pool_in(self, def: Defense, l: &mut impl Ledger) -> u8 {
        if self.mods.immobile {
            return 0;
        }
        let (name, ability, prior) = match def {
            Defense::Parry(n) if self.can_parry() => ("Melee", self.skill, n),
            Defense::Dodge(n) if !self.mods.relic.no_dodge => ("Athletics", self.athletics, n),
            Defense::Block(n) if !self.mods.relic.no_block => ("Brawl", self.brawl, n),
            _ => return 0,
        };
        let (step, earlier) = self.steadied(def);
        let mut own = self;
        own.mods.step -= step;
        let t = &mut Tally::new(l);
        own.tell_dexterity(t);
        t.add(name, ability);
        own.tell_defense_gear(def, t);
        t.floor();
        own.settle(t, true);
        t.add("Gift: readied guard", self.mods.charm.guard_dice);
        t.less("Pink's Jacket", u8::from(self.mods.relic.exposed));
        t.less("Defenses already made", prior - earlier)
            .floor()
            .total()
    }
    /// The difficulty of a plain test that starts at `base`.
    pub fn trial_in(self, base: u8, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        t.add(STANDARD, base);
        self.tell_penalty(t);
        t.cap(CEILING, 10).total()
    }
    pub fn difficulty_penalty_in(self, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        self.tell_penalty(t);
        t.total()
    }
    #[inline]
    fn tell_penalty<L: Ledger>(self, t: &mut Tally<L>) {
        // Active Celerity offsets only the difficulty increase, never the lost dice.
        let offset = if self.mods.active_celerity {
            self.celerity
        } else {
            0
        };
        t.add("Outnumbered", self.outnumbered.min(4));
        t.add(
            "Several actions this turn",
            self.step_cost().saturating_sub(offset),
        );
        self.tell(Field::Difficulty, self.mods.difficulty.into(), 1, t);
        t.add("Blinded", 2 * u8::from(self.mods.blinded));
        t.add("Carrying too much", u8::from(self.mods.overburdened));
    }
    pub fn defense_difficulty_in(self, def: Defense, incoming: Attack, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        t.add(STANDARD, 6);
        match def {
            Defense::Parry(_) if self.parry_weapon().weapon == Weapon::Dagger => {
                t.less("Quick dagger", 1);
            }
            Defense::Dodge(_)
                if incoming.bow() && !(self.mods.active_celerity && self.celerity > 0) =>
            {
                t.add("Arrows are fast", 2);
            }
            _ => (),
        }
        self.tell_penalty(t);
        let hail = matches!(def, Defense::Dodge(_)) && incoming.strafing();
        t.add("Hail of bullets", u8::from(hail));
        t.add("Sudden riposte", 2 * u8::from(incoming == Attack::Riposte));
        t.add(
            "Pinned by arrows",
            2 * u8::from(incoming == Attack::Suppress),
        );
        t.cap(CEILING, 10).total()
    }
    pub fn soak_in(self, damage: Damage, pierce: u8, bypass: bool, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        let stamina = match damage {
            Damage::Bashing => true,
            Damage::Aggravated => self.mods.serpent_skin,
            Damage::Lethal => self.vampire || self.ghoul,
        };
        if stamina {
            t.add("Stamina", self.stamina);
        }
        if !self.mods.active_fortitude {
            t.add("Fortitude", self.fortitude);
        }
        t.add("Thick hide", self.innate_soak);
        if !bypass {
            t.add("Armour", self.armor);
            t.less("Armour pierced", pierce.min(self.armor));
            if self.armor > pierce {
                let before = t.n;
                self.mods.kit.tell_protection(damage, t);
                // Gear never takes more than the armour itself gives.
                let least = before - i32::from(self.armor - pierce);
                t.add("Never below zero", (least - t.n).max(0));
            }
        }
        t.total()
    }
    pub fn initiative_in(self, die: u8, l: &mut impl Ledger) -> (i16, u8) {
        let rating = self.dex + self.wits + self.celerity;
        let t = &mut Tally::new(l);
        self.tell_dexterity(t);
        t.add("Wits", self.wits)
            .add("Celerity", self.celerity)
            .add("Die", die)
            .less("Wounds", self.penalty())
            .less("Armour weight", self.armor_penalty());
        self.mods.kit.tell_value(Edge::Quick, t);
        (t.n as i16, rating)
    }
    pub fn movement_in(self, l: &mut impl Ledger) -> f32 {
        if !self.conscious() || self.mods.immobile || self.mods.speed_divisor == 0 {
            return 0.;
        }
        l.note("Normal stride", 10.);
        l.note("Dexterity", 1.5 * f32::from(self.dex));
        l.note("Celerity", 0.5 * f32::from(self.celerity));
        let half_run = (20. + 3. * self.dex as f32 + self.celerity as f32) * 0.5;
        let level = self.wound_level();
        let movement = match level {
            _ if self.track == HealthTrack::Vozhd => match level {
                0..=3 => half_run,
                4..=7 => half_run * 0.5,
                _ => 3.,
            },
            _ if self.track == HealthTrack::Wolf && level >= 4 => 1.,
            3 if self.track == HealthTrack::Rat => 1.,
            _ if self.track == HealthTrack::Viper && level >= 4 => 1.,
            0..=2 => half_run,
            3 => half_run * 0.5,
            4 => 7.,
            5 => 3.,
            _ => 1.,
        };
        l.note("Wounds", movement - half_run);
        // Gear cannot restore movement to a pinned or incapacitated fighter.
        let stride = movement + f32::from(self.mods.kit.value(Edge::Stride));
        l.note(Edge::Stride.gear(), stride - movement);
        l.note("At least one metre", stride.max(1.) - stride);
        let walk = stride.max(1.) / self.mods.speed_divisor as f32;
        l.note("Carrying too much", walk - stride.max(1.));
        walk
    }
}
pub const STANDARD: &str = "Standard difficulty";
pub const CEILING: &str = "Never above 10";

impl Location {
    fn aim(self) -> &'static str {
        match self {
            Self::Body => "Aimed at the body",
            Self::Hand => "Aimed at a hand",
            Self::Head => "Aimed at the head",
            Self::Eye => "Aimed at an eye",
            Self::Heart => "Aimed at the heart",
            Self::Arm => "Aimed at an arm",
            Self::Leg => "Aimed at a leg",
        }
    }
}

impl Attack {
    /// The dice a manoeuvre itself adds.
    fn edge(self) -> &'static str {
        match self {
            Self::Bite | Self::Feed(_) => "Bite",
            Self::Sweep => "Staff sweep",
            _ => "Rate of fire",
        }
    }
    /// The damage before Potence, extra successes and wounds.
    fn tell_rated<L: Ledger>(self, f: Fighter, t: &mut Tally<L>) {
        if let Some((delivery, zone, _)) = self.aimed() {
            match delivery {
                Delivery::Bullet(s) => {
                    t.add(WEAPON, s.gun.profile().damage);
                }
                Delivery::Melee => f.tell_weapon(t),
                Delivery::Bow if f.weapon == Weapon::Longbow => {
                    t.add(WEAPON, 4);
                }
                Delivery::Bow if f.weapon == Weapon::Crossbow => {
                    t.add(WEAPON, 3);
                }
                Delivery::Bow => {
                    t.add(WEAPON, 2);
                }
                Delivery::Throw => {
                    t.add("Strength", f.strength)
                        .add(WEAPON, if f.weapon == Weapon::Spear { 2 } else { 1 });
                }
            }
            t.add(zone.aim(), zone.damage_bonus());
        } else {
            match self {
                Self::Great => {
                    f.tell_weapon(t);
                    t.add("Great Blow", 2);
                }
                Self::Riposte => {
                    f.tell_weapon(t);
                    t.add("Riposte", 1);
                }
                Self::Impale | Self::Suppress if f.weapon == Weapon::Longbow => {
                    t.add(WEAPON, 4);
                }
                Self::Impale | Self::Suppress if f.weapon == Weapon::Crossbow => {
                    t.add(WEAPON, 3);
                }
                Self::Impale | Self::Suppress => {
                    t.add(WEAPON, 2);
                }
                Self::Jet => {
                    t.add("Flames", 1);
                }
                Self::StakeBolt => {
                    t.add(WEAPON, 3);
                }
                Self::Grenade => {
                    t.add("Explosion", 5);
                }
                Self::Vial => {
                    t.add("Strength", f.strength);
                }
                Self::Water => {
                    t.add("Holy water", 4);
                }
                Self::Stake => {
                    t.add("Strength", f.strength).add("Stake", 1);
                }
                Self::Kick | Self::Tackle | Self::Bite => {
                    let name = match self {
                        Self::Kick => "Kick",
                        Self::Tackle => "Tackle",
                        _ => "Bite",
                    };
                    t.add("Strength", f.strength).add(name, 1);
                }
                Self::Clinch | Self::Crush | Self::Punch => {
                    t.add("Strength", f.strength);
                }
                Self::Sweep if !matches!(f.weapon, Weapon::Spear | Weapon::Staff) => {
                    t.add("Strength", f.strength);
                }
                Self::Hold | Self::Feed(_) => (),
                _ => f.tell_weapon(t),
            }
        }
        f.mods.kit.tell_damage(self, t);
        t.floor();
    }
    fn fixed_damage(self) -> bool {
        self.fire().is_some()
            || self.bow()
            || matches!(
                self,
                Self::Jet
                    | Self::Water
                    | Self::Hold
                    | Self::Feed(_)
                    | Self::Grenade
                    | Self::StakeBolt
            )
    }
    fn tell_base<L: Ledger>(self, f: Fighter, t: &mut Tally<L>) {
        self.tell_rated(f, t);
        if !self.fixed_damage() {
            t.add("Potence", f.potence);
        }
    }
    pub fn rated_damage_in(self, f: Fighter, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        self.tell_rated(f, t);
        t.total()
    }
    pub fn base_damage_in(self, f: Fighter, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        self.tell_base(f, t);
        t.total()
    }
    /// Wounds take dice from blows that live on Strength (p. 185), including
    /// thrown weapons and counters. The shortbow and water have fixed ratings.
    pub fn damage_penalty(self, f: Fighter) -> u8 {
        if self.fixed_damage() { 0 } else { f.penalty() }
    }
    pub fn damage_pool_in(self, f: Fighter, net: u8, l: &mut impl Ledger) -> u8 {
        if matches!(self, Self::Hold | Self::Feed(_)) || self.drives(f) {
            return 0;
        }
        let t = &mut Tally::new(l);
        self.tell_base(f, t);
        t.add("Extra successes", self.carried(net));
        t.less("Wounds", self.damage_penalty(f)).floor();
        t.add("Gift: Whetstone", f.mods.charm.damage);
        if let Some((name, n)) = f.mods.relic.damage {
            t.add(name, n);
        }
        t.total()
    }
    /// Successes over the defense that become damage dice.
    pub fn carried(self, net: u8) -> u8 {
        if matches!(self, Self::Jet | Self::Crush | Self::Grenade) {
            0
        } else if (self.fire().is_some() || self.launcher()) && !self.strafing() {
            net.saturating_sub(1)
        } else {
            net
        }
    }
    pub fn soak_as_in(
        self,
        attacker: Fighter,
        victim: Fighter,
        damage: Damage,
        l: &mut impl Ledger,
    ) -> u8 {
        if self == Self::Jet {
            return Tally::new(l).add("Fortitude", victim.fortitude).total();
        }
        if matches!(
            self,
            Self::Water | Self::Hold | Self::Feed(_) | Self::Disarm
        ) {
            return 0;
        }
        Fighter {
            armor: self.armor_rating(victim),
            ..victim
        }
        .soak_in(
            damage,
            self.piercing(attacker),
            self.bypass() || attacker.mods.charm.bypass || attacker.mods.relic.bypass,
            l,
        )
    }
    /// Fortitude that is awake stops wounds without a die. A burst of fire is
    /// always soaked with dice.
    pub fn sure_soak(self, victim: Fighter) -> u8 {
        if victim.mods.active_fortitude && self != Self::Jet {
            victim.fortitude
        } else {
            0
        }
    }
    /// The move itself, the target's guard and its cover.
    pub fn difficulty_parts_in(
        self,
        attacker: Fighter,
        defender: Fighter,
        l: &mut impl Ledger,
    ) -> (u8, u8, u8) {
        let t = &mut Tally::new(l);
        self.tell_difficulty(attacker, defender, t)
    }
    fn tell_difficulty<L: Ledger>(
        self,
        attacker: Fighter,
        defender: Fighter,
        t: &mut Tally<L>,
    ) -> (u8, u8, u8) {
        t.add(STANDARD, 6);
        let mut guard = 0;
        if let Some(shot) = self.fire()
            && let Some((_, zone, bypass)) = self.aimed()
        {
            t.add(
                "Distance",
                i32::from(attacker.mods.ballistic.unwrap_or(6)) - 6,
            );
            t.add("Recoil", shot.mode.recoil());
            if !attacker.mods.relic.precise {
                t.add(zone.aim(), zone.difficulty());
            }
            t.add(GAP, 2 * u8::from(bypass && self.protected(defender)));
            t.add("Off hand", u8::from(shot.off));
            t.add(
                "No Firearms training",
                u8::from(attacker.mods.firearms == 0),
            );
        } else if self.launcher() {
            t.add("Aimed at the heart", 3 * u8::from(self == Self::StakeBolt));
        } else {
            match self {
                Self::Great
                | Self::Kick
                | Self::Tackle
                | Self::Sweep
                | Self::Hold
                | Self::Disarm
                | Self::Riposte => {
                    t.add("Demanding move", 1);
                }
                Self::Stake | Self::Impale => {
                    t.add("Aimed at the heart", 3);
                }
                Self::Suppress => {
                    t.less("Quick arrows", 2);
                }
                _ => {
                    if let Some((_, zone, bypass)) = self.aimed() {
                        if !attacker.mods.relic.precise {
                            t.add(zone.aim(), zone.difficulty());
                        }
                        t.add(GAP, 2 * u8::from(bypass && self.protected(defender)));
                    }
                }
            }
            let polearm = attacker.weapon == Weapon::Halberd
                && !self.ranged()
                && !self.unarmed(attacker.weapon);
            t.add("Heavy halberd", u8::from(polearm));
            guard = u8::from(defender.shield || !self.ranged() && defender.weapon == Weapon::Sword);
        }
        let base = t.total();
        t.add(
            if defender.shield {
                "Target’s shield"
            } else {
                "Target’s sword guard"
            },
            guard,
        );
        let mut cover = 0;
        if self.ranged() {
            let own = attacker.mods.cover.saturating_sub(1);
            let shadow = u8::from(defender.mods.shadow_play);
            t.add("Target in cover", defender.mods.cover)
                .add("Shooting from cover", own)
                .add("Target in moving shadows", shadow);
            cover = defender.mods.cover + own + shadow;
        }
        (base, guard, cover)
    }
    pub fn difficulty_in(self, attacker: Fighter, defender: Fighter, l: &mut impl Ledger) -> u8 {
        let t = &mut Tally::new(l);
        self.tell_difficulty(attacker, defender, t);
        attacker.tell_penalty(t);
        t.cap(CEILING, 10).total()
    }
    /// Successes that need no die, once at least one die is rolled.
    pub fn sure_successes_in(self, f: Fighter, l: &mut impl Ledger) -> i16 {
        let t = &mut Tally::new(l);
        t.add("Willpower", u8::from(f.mods.willpower));
        t.add("Gifts", f.mods.charm.attack);
        if self.uses_strength() {
            t.add("Potence awake", f.automatic_strength());
        }
        t.n as i16
    }
}
const GAP: &str = "Gap in the armour";
/// The difficulty to soak a burst of fire.
pub const FIRE_SOAK: u8 = 5;
