//! Each character has a blood pool and generation limit. Only purchases
//! of V20 Celerity actions may exceed that limit. Saves never refresh it.
use super::*;
use prague::Room;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Power {
    Mend,
    Feed,
    Strength,
    Senses,
    Fortitude,
    Hordes,
    Feral,
    Potence,
    Celerity,
    Silence,
    Unseen,
    Soul,
    Art(discipline::Art),
}

/// Whom a power asks for before it works.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Reach {
    /// The one who uses it. It works at once.
    Own,
    /// A willing vessel or a held foe. The rule finds it by itself.
    Person,
    /// A foe, chosen with a click in the world.
    Foe,
    /// Everybody or everything around the user, in metres. Works at once.
    Around(f32),
}

impl Power {
    /// The kind of target, as the rule of each power reads it. No power of
    /// this game is aimed at a friend or at a place on the ground.
    pub(super) fn reach(self) -> Reach {
        use discipline::{AROUND, Art::*};
        match self {
            Self::Art(a) if a.aimed() => Reach::Foe,
            Self::Soul => Reach::Foe,
            Self::Feed => Reach::Person,
            Self::Art(Call | Subsume | Awe | Majesty | Cloak) => Reach::Around(AROUND),
            Self::Art(Seal | Familiar) | Self::Hordes => Reach::Around(6.),
            _ => Reach::Own,
        }
    }
    /// What it takes from the one who uses it.
    pub(super) fn price(self) -> ui::world::aim::Cost {
        let (blood, will, action) = match self {
            Self::Art(a) => (a.cost(), u8::from(a.spends_will()), a.takes_action()),
            p => (u8::from(p.costs_blood()), 0, false),
        };
        ui::world::aim::Cost {
            action,
            blood,
            will,
            ammo: 0,
        }
    }
    pub(super) fn costs_blood(self) -> bool {
        match self {
            Self::Art(a) => a.cost() > 0,
            Self::Mend
            | Self::Strength
            | Self::Potence
            | Self::Celerity
            | Self::Feral
            | Self::Fortitude
            | Self::Hordes => true,
            Self::Senses | Self::Feed | Self::Silence | Self::Unseen | Self::Soul => false,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Art(a) => a.label(),
            Self::Mend => "Blood healing",
            Self::Feed => "Feed",
            Self::Strength => "Blood strength",
            Self::Senses => "Heightened Senses",
            Self::Feral => "Feral Weapons",
            Self::Hordes => "Shambling Hordes",
            Self::Fortitude => "Fortitude",
            Self::Potence => "Potence",
            Self::Celerity => "Celerity",
            Self::Silence => "Silence of Death",
            Self::Unseen => "Unseen Presence",
            Self::Soul => "Read the Soul",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Art(a) => a.icon(),
            Self::Mend => "bloodHealingIcon",
            Self::Feed => "feedingIcon",
            Self::Strength => "bloodStrengthIcon",
            Self::Senses => "heightenedSensesIcon",
            Self::Feral => "ferrelClawsIcon",
            Self::Hordes => "shamblingHordesIcon",
            Self::Fortitude => "fortitudeIcon",
            Self::Potence => "PotenceIcon",
            Self::Celerity => "CelerityIcon",
            Self::Silence => "cloakOfShadowsIcon",
            Self::Unseen => "cloakTheGatheringIcon",
            Self::Soul => "auraPerceptionIcon",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Vitae {
    pub generation: u8,
    pub pool: u8,
    pub spent: u8,
    pub clock: u32,
    pub aggravated: u8,
    pub strength: u8,
    #[serde(default)]
    pub feral: bool,
    #[serde(default)]
    pub senses: bool,
    #[serde(default)]
    pub eyes: bool,
    pub humanity: u8,
    pub conscience: u8,
    pub control: u8,
    pub courage: u8,
    pub potence: u8,
    pub celerity: u8,
    pub presence: u8,
    pub instructed: bool,
    pub accepted: bool,
}

impl Vitae {
    // Redemption, Christof.NPC and OLDT_7_4. Preserve his 30/80 fraction
    // in the DA20 9th generation pool. Virtues are a local allocation of
    // the seven creation points on top of the three free starting dots.
    pub fn christof(oath: bool) -> Self {
        Self {
            generation: 9,
            pool: 5,
            spent: 0,
            clock: 0,
            aggravated: 0,
            strength: 0,
            feral: false,
            senses: false,
            eyes: false,
            humanity: if oath { 7 } else { 5 },
            conscience: 3,
            control: 3,
            courage: 4,
            potence: 1,
            celerity: 1,
            presence: 1,
            instructed: false,
            accepted: false,
        }
    }
    // DA20 pp. 181, 340–341. Return (capacity, spend per turn).
    pub fn limits(self) -> (u8, u8) {
        match self.generation {
            4 => (50, 10),
            5 => (40, 8),
            6 => (30, 6),
            7 => (20, 4),
            8 => (15, 3),
            9 => (14, 2),
            10 => (13, 1),
            11 => (12, 1),
            12 => (11, 1),
            13 => (10, 1),
            _ => (0, 0),
        }
    }
    pub fn valid(self, wounds: u8, bashing: u8) -> bool {
        let (cap, limit) = self.limits();
        cap > 0
            && self.pool <= cap
            && self.spent <= limit
            && self.clock < 3000
            && (self.spent != 0 || self.clock == 0)
            && self.aggravated <= wounds.saturating_sub(bashing)
            && self.humanity <= 10
            && (!self.accepted || self.instructed)
            && [self.conscience, self.control, self.courage]
                .into_iter()
                .all(|n| (1..=5).contains(&n))
            && [self.strength, self.potence, self.celerity, self.presence]
                .into_iter()
                .all(|n| n <= 9)
    }
    pub fn allowance(self) -> u8 {
        self.pool.min(self.limits().1.saturating_sub(self.spent))
    }
    pub fn pay(&mut self, cost: u8) -> bool {
        if cost == 0 || self.allowance() < cost {
            return false;
        }
        self.pool -= cost;
        self.spent += cost;
        true
    }
    pub fn next_turn(&mut self) {
        self.spent = 0;
        self.clock = 0;
    }
    // DA20 pp. 340, 345. One day at a haven. Several wounds can heal
    // during the same sleep, with a single additional point on rising.
    // Charge complete levels only. Never spend the remainder on credit.
    pub fn recovery_cost(levels: u8) -> Option<u8> {
        levels
            .checked_mul(5)?
            .checked_add(1)
            .filter(|_| levels != 0)
    }

    pub fn recover(&mut self, f: &mut Fighter, wp: &mut u8, levels: u8) -> bool {
        let Some(cost) = Self::recovery_cost(levels) else {
            return false;
        };
        if !f.vampire
            || !f.conscious()
            || self.pool < cost
            || f.aggravated > f.wounds.saturating_sub(f.bashing)
            || levels > f.aggravated.div_ceil(f.boxes(1))
        {
            return false;
        }
        let boxes = f.boxes(levels).min(f.aggravated);
        self.pool -= cost;
        self.next_turn();
        self.feral = false;
        self.strength = 0;
        f.wounds -= boxes;
        f.aggravated -= boxes;
        self.aggravated = f.aggravated;
        *wp = (*wp + 1).min(6);
        true
    }

    pub fn elapsed(&mut self, dt: u32) {
        if self.spent == 0 {
            return;
        }
        self.clock = self.clock.saturating_add(dt);
        if self.clock >= 3000 {
            self.next_turn();
        }
    }
    pub fn receive(&mut self, source: &mut u8, requested: u8) -> u8 {
        let gain = requested
            .min(3)
            .min(*source)
            .min(self.limits().0.saturating_sub(self.pool));
        *source -= gain;
        self.pool += gain;
        gain
    }
    pub fn apply(self, f: &mut Fighter) {
        f.vampire = true;
        f.ghoul = false;
        f.aggravated = self.aggravated;
        f.celerity = self.celerity;
        f.potence = self.potence;
        f.strength += self.strength;
        f.damage += self.strength;
        if self.feral && f.weapon == Weapon::Unarmed {
            f.weapon = Weapon::Feral;
            f.damage = f.strength + 1;
        }
    }
}

impl Campaign {
    pub(super) fn vitae(&self) -> Option<Vitae> {
        self.journey.vitae
    }
    pub(super) fn identity(&self) -> &'static str {
        if self.vitae().is_some() {
            if self.party.lead == Person::Samuel {
                "Nosferatu / 10th generation"
            } else if self.party.lead == Person::Lily {
                "Toreador / 9th generation"
            } else if self.party.lead == Person::Pink
                || self.party.lead == Person::Christof && self.journey.story.heart.drained()
            {
                "Brujah / 8th generation"
            } else if self.party.lead == Person::Erik {
                "Gangrel   /   7th generation"
            } else if self.party.lead == Person::Serena {
                "Cappadocian   /   10th generation"
            } else if self.party.lead == Person::Wilhem {
                "Brujah   /   10th generation"
            } else {
                "Brujah   /   9th generation"
            }
        } else {
            "Human crusader"
        }
    }
    /// Clan and generation on lines of their own, for narrow columns.
    pub(super) fn lineage(&self) -> impl Iterator<Item = &'static str> {
        self.identity().split('/').map(str::trim)
    }
    pub(super) fn embrace(&mut self) -> bool {
        if self.vitae().is_some() || !self.journey.watch.locket || self.journey.room != Room::Refuge
        {
            return false;
        }
        let Some(oath) = self.journey.oath else {
            return false;
        };
        self.journey.vitae = Some(Vitae::christof(oath));
        self.infected = false;
        true
    }
}

impl Gate {
    pub(super) fn blood_reason(&self, p: Power) -> Option<&'static str> {
        let Some(v) = self.campaign.vitae() else {
            return Some("Only Cainites can use blood.");
        };
        if !v.instructed {
            return Some("Finish your blood training.");
        }
        if self.cinematic() {
            return Some("Wait for the scene to finish.");
        }
        if self.beast_rides() {
            return Some(frenzy::RIDDEN);
        }
        if !self.ready() || !matches!(self.phase, Phase::Explore | Phase::Player | Phase::React) {
            return Some(match self.phase {
                Phase::Enemy if p == Power::Fortitude => "Use when attacked.",
                Phase::Enemy => "Enemy turn.",
                Phase::Ally => "Ally turn.",
                Phase::Defeat => "Party defeated.",
                _ if self.walk.is_some() => "Finish moving first.",
                _ => "Action in progress.",
            });
        }
        // V20 p.142. A purchased action is physical. A bite may
        // continue a grapple, but it does not open a second chance to cast.
        if self.late_action() && p != Power::Feed {
            return Some("Celerity   /   Physical actions only.");
        }
        if let Some(why) = self.kept_reason().filter(|_| p != Power::Feed) {
            return Some(why);
        }
        if self.hero().hostile().locked()
            && p.costs_blood()
            && !(p == Power::Art(discipline::Art::WolfForm) && self.hero().wild().in_form())
        {
            return Some("Rigor Mortis   /   Use Willpower to break free.");
        }
        if let Power::Art(a) = p {
            return self.art_reason(a, v);
        }
        if matches!(p, Power::Senses | Power::Hordes) {
            return self.mortis_reason(p, v);
        }
        if matches!(p, Power::Silence | Power::Unseen) {
            return self.shadow_reason(p);
        }
        if p == Power::Soul {
            return self.soul_reason();
        }
        if matches!(p, Power::Potence | Power::Celerity) {
            return self.physical_reason(p, v);
        }
        if p == Power::Feed {
            if self.phase == Phase::Player {
                return self.bite_reason();
            }
            if self.phase != Phase::Explore || !self.action_free() {
                return Some("No vessel within reach.");
            }
            if v.pool >= v.limits().0 {
                return Some("Blood pool full.");
            }
            return self
                .nearest_vessel()
                .is_none()
                .then_some("No vessel nearby.");
        }
        if v.pool == 0 {
            return Some("No blood left.");
        }
        if v.allowance() == 0 {
            return Some("Blood limit reached this turn.");
        }
        let f = self.hero().f;
        match p {
            Power::Mend if f.wounds == 0 => Some("No wounds."),
            Power::Mend if f.wounds == f.aggravated => {
                Some("Heal aggravated wounds at the sarcophagus in the haven.")
            }
            Power::Fortitude if f.fortitude == 0 => Some("No Fortitude."),
            Power::Fortitude
                if self.phase != Phase::React
                    || matches!(
                        self.maneuver(),
                        Attack::Jet
                            | Attack::Feed(_)
                            | Attack::Water
                            | Attack::Disarm
                            | Attack::Hold
                            | Attack::Clinch
                    ) =>
            {
                Some("Use against a damaging attack.")
            }
            Power::Fortitude
                if self.rules.fortified || self.hero().condition.powers.fortitude_used =>
            {
                Some("Used this round.")
            }
            Power::Feral if self.campaign.has_dots(training::PROTEAN) < 2 => {
                Some("Requires Feral Weapons.")
            }
            Power::Feral if v.feral => Some("Already active. Sheathe to use claws."),
            Power::Strength if f.strength >= 6 => Some("Strength at scene limit."),
            _ => None,
        }
    }

    pub(super) fn blood_tip(&self, p: Power) -> Vec<String> {
        let line = match p {
            Power::Art(a) => return self.art_tip(a),
            Power::Feed if self.phase == Phase::Player => {
                let Some(i) = self.prey() else {
                    let c = &self.hero().condition;
                    let tip = if c.bite_foe.is_some() && c.bite > self.round {
                        feeding::NEXT_ROUND
                    } else if self.communes(HERO) || c.bite_foe.is_some() {
                        "Stay within 1 m to feed."
                    } else {
                        "Hold, Clinch or Tackle. Next round, right-click for Feed."
                    };
                    return vec![tip.into()];
                };
                let mut lines = vec!["Drink up to 3 or bite to wound.".into()];
                if !self.bite_won(i) {
                    lines.push("Communion bites without a hold.".into());
                }
                return lines;
            }
            Power::Feed
                if self.campaign.journey.room == Room::Refuge
                    && self.campaign.vitae().is_some_and(|v| !v.accepted) =>
            {
                "Ecaterina offers 1 blood. Accept or walk away."
            }
            Power::Feed if self.campaign.journey.room == Room::Place(15) => {
                "Take up to 2 blood. Spare the passerby."
            }
            Power::Feed if matches!(self.campaign.journey.room, Room::Place(12 | 14 | 24)) => {
                if !self.campaign.journey.story.lesson {
                    "First hear Wilhem on Judith Bridge."
                } else {
                    return vec![
                        "You can feed on each person once.".into(),
                        "Witnesses warn everyone here.".into(),
                        self.overfeeding_risk().into(),
                    ];
                }
            }
            Power::Feed => "Find a vessel or restrain a foe.",
            Power::Mend => "1 blood   /   Heal one bashing or lethal level",
            Power::Feral => "1 blood   /   Claws deal Strength + 1 aggravated",
            Power::Strength => "1 blood   /   +1 Strength this scene",
            Power::Senses if self.auspex() => "On   /   Double sight range   /   Click to end",
            Power::Senses => "Free   /   Double line of sight",
            Power::Fortitude => "1 blood   /   Automatic soak on this hit",
            Power::Soul => "Free   /   Read a foe for +1 or +2 dice on the next attack.",
            Power::Silence => "Free   /   Quiet within 7 m. You remain visible.",
            Power::Unseen => "Free   /   Pass unseen until you attack or interact.",
            Power::Potence => "1 blood   /   Strength rolls this round",
            Power::Celerity => "1 blood   /   One physical action after regular turns",
            Power::Hordes => "1 blood   /   Raise up to 2 bodies within 6 m",
        };
        let mut lines = vec![line.into()];
        self.loan_words(p, &mut lines);
        let u = self.hero();
        if p == Power::Mend && u.f.aggravated > 0 {
            let haven = match self.campaign.journey.room {
                Room::Place(40..=62) => "Church haven",
                Room::Place(75..=92) => "Bridge haven",
                Room::Place(93..) => "Dev Null’s apartment",
                _ => "Brujah haven",
            };
            let levels = u.f.aggravated.div_ceil(u.f.boxes(1));
            lines.push(format!("{levels} aggravated   /   {haven}"));
            lines.push("5 blood per level + 1 to wake".into());
        } else if p == Power::Hordes {
            lines.push("1 action in combat. No blood on failure.".into());
            lines.push(format!("{}   /   Difficulty 8", self.hordes_pool().1));
            let raised = format!(
                "{} / 4 raised here",
                self.servants(self.campaign.party.lead)
            );
            lines.push(match self.keys.details() {
                Some(key) => format!("{raised}   ·   {key} shows targets"),
                None => raised,
            });
        } else if p == Power::Fortitude {
            let n = u.f.fortitude;
            let unit = if n == 1 { "success" } else { "successes" };
            lines.push(format!("{n} {unit}   /   Excludes fire and sun"));
            lines.push("Once per round. Replaces Fortitude dice.".into());
        } else if p == Power::Soul {
            if let Some(k) = self.focus_foe() {
                lines.push(format!(
                    "{}   {:.1} m   /   {} at 8",
                    self.units[k].name(),
                    self.range(k) / METRE,
                    discipline::with_focus(
                        "Perception + Empathy".into(),
                        discipline::focus(self.profile(HERO), training::AUSPEX)
                    )
                ));
            }
        } else if p == Power::Senses {
            let rank = self.campaign.insight(self.campaign.party.lead);
            lines.push(format!(
                "Auspex {rank}   /   Detect Obfuscate up to rank {rank}"
            ));
        } else if p == Power::Celerity {
            let state = &u.condition.powers;
            let dice = u.f.celerity.saturating_sub(state.speed);
            lines.push(format!(
                "{} queued   /   +{dice} Dex {}",
                state.pending,
                if dice == 1 { "die" } else { "dice" }
            ));
            lines.push("Trade 1 bonus die per action. No splits.".into());
        } else if p == Power::Potence {
            let n = u.f.potence;
            lines.push(if n == 1 {
                "Convert 1 bonus die to 1 success.".into()
            } else {
                format!("Convert {n} bonus dice to {n} successes.")
            });
            lines.push("Melee damage and grapples. You can still miss.".into());
        }
        if let Some(reason) = self.blood_reason(p)
            && !(p == Power::Mend && u.f.aggravated > 0 && u.f.wounds == u.f.aggravated)
        {
            lines.push(reason.into());
        }
        lines
    }
    pub(super) fn blood_power(&mut self, h: &Handle, p: Power) {
        if let Some(why) = self.blood_reason(p) {
            self.note = why.into();
            return;
        }
        if matches!(p, Power::Senses | Power::Hordes) {
            self.mortis_power(h, p);
            return;
        }
        if matches!(p, Power::Silence | Power::Unseen) {
            self.shadow_power(p);
            return;
        }
        if let Power::Art(a) = p {
            self.use_art(h, a);
            return;
        }
        if p == Power::Soul {
            self.read_soul(h);
            return;
        }
        if matches!(p, Power::Potence | Power::Celerity) {
            self.physical_power(p);
            return;
        }
        if p == Power::Feed {
            if self.phase == Phase::Player
                && let Some(i) = self.prey().or(self.hero().condition.bite_foe)
            {
                self.panel = Panel::Feeding(feeding::Source::Opponent(i));
                return;
            }
            if let Some(i) = self.nearest_vessel() {
                self.use_site(h, i);
            }
            return;
        }
        let Some(v) = self.campaign.journey.vitae.as_mut() else {
            return;
        };
        if !v.pay(1) {
            return;
        }
        match p {
            Power::Mend => {
                let u = &mut self.units[HERO];
                let n = u.f.boxes(1).min(u.f.wounds - u.f.aggravated);
                u.f.heal(n);
                u.condition.mend(n);
                self.message(format!("Blood healing   /   +{n} health"));
            }
            Power::Fortitude => {
                self.units[HERO].condition.powers.fortitude_used = true;
                self.rules.fortified = true;
                self.message("Fortitude   /   Automatic soak on this attack");
            }
            Power::Feral => {
                v.feral = true;
                self.campaign.bag.sheathed = true;
                self.campaign.bag.ranged = false;
                self.refresh(h);
                self.message("Feral Weapons   /   Claws extended");
            }
            Power::Strength => {
                v.strength += 1;
                self.units[HERO].f.strength += 1;
                self.units[HERO].f.damage += 1;
                self.message("Blood strength   /   +1 Strength this scene");
            }
            Power::Art(_)
            | Power::Soul
            | Power::Silence
            | Power::Unseen
            | Power::Potence
            | Power::Celerity
            | Power::Feed
            | Power::Senses
            | Power::Hordes => {
                unreachable!()
            }
        }
        self.power_cue(p, None, true);
        match p {
            Power::Mend => self.wounds_closed(HERO),
            Power::Feral => self.claws_drawn(h, HERO),
            _ => (),
        }
        self.save(false);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::rpg::dark_ages::{Damage, KNIGHT, strike};

    #[test]
    fn same_sword_before_and_after() {
        let mut man = Fighter {
            armor: 0,
            double_health: true,
            ..KNIGHT
        };
        let mut vampire = man;
        Vitae::christof(true).apply(&mut vampire);
        let hit = |v: &mut Fighter| {
            let mut a = KNIGHT;
            strike(&mut a, v, Defense::None, Attack::Strike, || 8)
        };
        let (a, b) = (hit(&mut man), hit(&mut vampire));
        assert_eq!(a.damage_type, Damage::Lethal);
        assert!(a.connected && b.connected);
        assert_eq!(a.damage.successes, b.damage.successes);
        assert_eq!((a.soak.successes, b.soak.successes), (0, 3));
        assert_eq!(man.wounds, vampire.wounds + 3);
    }

    #[test]
    fn shared_limit_and_finite_vessel() {
        let mut v = Vitae::christof(false);
        assert_eq!(v.limits(), (14, 2));
        assert!(!v.pay(0) && v.pay(1) && v.pay(1) && !v.pay(1));
        assert_eq!((v.pool, v.spent), (3, 2));
        v.elapsed(2999);
        let mut v: Vitae = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(!v.pay(1));
        v.elapsed(1);
        assert!(v.pay(2));
        let mut source = 4;
        assert_eq!(v.receive(&mut source, 9), 3);
        assert_eq!(v.receive(&mut source, 3), 1);
        assert_eq!(v.receive(&mut source, 1), 0);
        let mut source = 10;
        v.pool = 13;
        assert_eq!(v.receive(&mut source, 3), 1);
        assert_eq!(source, 9);
        assert_eq!(v.allowance(), 0);
        assert!(v.valid(0, 0));
        v.spent = 3;
        assert!(!v.valid(0, 0));
        v.next_turn();
        v.pool = 15;
        assert!(!v.valid(0, 0));
    }
    #[test]
    fn haven_pays_for_one_waking_and_only_the_aggravated_levels_chosen() {
        let mut v = Vitae::christof(true);
        let mut f = Fighter {
            wounds: 5,
            bashing: 1,
            ..KNIGHT
        };
        let mut wp = 5;
        v.aggravated = 3;
        assert!(!v.recover(&mut f, &mut wp, 1));
        v.apply(&mut f);
        // Five blood is one short of healing and waking.
        assert!(!v.recover(&mut f, &mut wp, 1));
        v.pool = 11;
        for n in [0, 3, 52, 255] {
            assert!(!v.recover(&mut f, &mut wp, n));
        }
        assert_eq!((v.pool, f.wounds, f.aggravated, wp), (11, 5, 3, 5));
        assert!(v.recover(&mut f, &mut wp, 2));
        assert_eq!(
            (v.pool, f.wounds, f.bashing, v.aggravated, wp),
            (0, 3, 1, 1, 6)
        );
        assert!(v.valid(f.wounds, f.bashing));
        v.pool = 12;
        f.double_health = true;
        assert!(!v.recover(&mut f, &mut wp, 2));
        assert!(v.recover(&mut f, &mut wp, 1));
        assert!(!v.recover(&mut f, &mut wp, 1));
        assert_eq!(
            (v.pool, f.wounds, f.bashing, f.aggravated, wp),
            (6, 2, 1, 0, 6)
        );
        v.aggravated = 3;
        f.aggravated = 3;
        f.wounds = 5;
        v.spent = 1;
        v.strength = 1;
        assert!(v.recover(&mut f, &mut wp, 1));
        assert_eq!(
            (v.pool, v.spent, v.strength, f.wounds, f.aggravated),
            (0, 0, 0, 3, 1)
        );
    }

    #[test]
    fn quick_healing_cannot_clear_fire() {
        let mut v = Vitae::christof(true);
        v.aggravated = 2;
        assert!(!v.valid(4, 3));
        assert!(v.valid(4, 1));
        let mut actor = Fighter {
            wounds: 4,
            bashing: 1,
            ..KNIGHT
        };
        v.apply(&mut actor);
        actor.heal(1);
        assert_eq!(actor.bashing, 0);
        actor.heal(8);
        assert_eq!((actor.wounds, actor.aggravated), (2, 2));
    }
}
