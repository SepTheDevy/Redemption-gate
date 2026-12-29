//! Each actor owns its own blood purchases. Initiative keeps the original
//! entries, including ambushes, so switching leaders cannot mint a turn.
mod arts;
mod foe;
pub(super) use foe::Gift;
#[cfg(test)]
pub(super) use foe::Spell;
mod sorcery;
mod thought;
mod wild;
use super::{
    vitae::{Power, Vitae},
    *,
};
pub(super) use arts::{Around, Art, Caster};
pub(super) use sorcery::{YARDS, casting_in, will_in};
/// Metres. A touch, and the crowd around a caster.
pub(super) const TOUCH: f32 = 2.;
pub(super) const AROUND: f32 = 10.;

/// Power rolls, previews and their log all select the same worn specialty.
/// Passive powers still use their printed dots. A stone cannot raise a rank.
pub(super) fn focus(f: Fighter, path: usize) -> i8 {
    use vtm_game::rpg::dark_ages::Edge;
    f.mods.kit.value(match path {
        training::BONE => Edge::Bone,
        training::PRESENCE => Edge::Voice,
        training::AUSPEX | training::OBFUSCATE => Edge::Mind,
        training::ANIMALISM => Edge::Beast,
        training::FLAMES | training::RUIN => Edge::Sorcery,
        _ => return 0,
    })
}
pub(super) fn with_focus(base: String, n: i8) -> String {
    if n == 0 {
        base
    } else {
        format!("{base} {n:+} gear")
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Powers {
    // Exploration disguises, once seen through, stay broken. A new
    // casting (Vanish) starts a separate opposed attempt.
    pub pierced: bool,
    pub magic: arts::Magic,
    pub hostile: foe::Hostile,
    pub checks: [u8; 7],
    pub veil: bool,
    pub faded: bool,
    pub vanished_once: bool,
    pub hidden: bool,
    pub scout: u8,
    pub scanned: bool,
    pub read: bool,
    pub opening: u8,
    pub potence: bool,
    pub fortitude_used: bool,
    // V20 p.142. A dot removed from Dexterity buys one late physical
    // action. 'pending' excludes the one the actor is taking now.
    pub speed: u8,
    pub pending: u8,
    pub late: bool,
}
impl Powers {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn valid(&self, f: Fighter, current: bool) -> bool {
        self.hostile.valid()
            && self.magic.valid()
            && self.opening <= 2
            && (!self.scanned || f.vampire)
            && self.scout <= 2
            && self.checks.iter().all(|&rank| rank <= 5)
            && self.speed <= f.celerity
            && self.pending <= self.speed
            && (!self.late || current && self.pending < self.speed)
            && (!self.potence || f.potence > 0)
            && (!self.fortitude_used || f.fortitude > 0)
    }
    pub fn next_round(&mut self) {
        self.hostile.next_round();
        self.magic.next_round();
        self.scanned = false;
        self.potence = false;
        self.fortitude_used = false;
        self.speed = 0;
        self.pending = 0;
        self.late = false;
    }
    pub fn buy_speed(&mut self) {
        self.speed += 1;
        self.pending += 1;
    }
}

impl Gate {
    /// A named power shows the dot it unlocks at. Powers used as
    /// a single scaling pool display the character's current rating.
    pub(super) fn power_dots(&self, p: Power) -> u8 {
        match p {
            Power::Art(a) => self.casting_level(a),
            Power::Potence => self.hero().f.potence,
            Power::Celerity => self.hero().f.celerity,
            Power::Fortitude => self.hero().f.fortitude,
            Power::Senses | Power::Silence => 1,
            Power::Unseen | Power::Soul | Power::Feral => 2,
            Power::Hordes => 3,
            Power::Strength | Power::Feed | Power::Mend => 0,
        }
        .min(5)
    }

    pub(super) fn power_lit(&self, p: Power) -> bool {
        let c = &self.hero().condition.powers;
        match p {
            Power::Art(a) => self.art_lit(a),
            Power::Potence => c.potence,
            Power::Celerity => c.pending > 0 || c.late,
            Power::Fortitude => self.rules.fortified,
            Power::Senses => self.auspex(),
            Power::Unseen => self.in_shadow(),
            Power::Silence => self.silence() && !self.in_shadow(),
            Power::Feral => self.campaign.vitae().is_some_and(|v| v.feral),
            Power::Strength => self.campaign.vitae().is_some_and(|v| v.strength > 0),
            _ => false,
        }
    }

    pub(super) fn late_action(&self) -> bool {
        self.phase == Phase::Player && self.hero().condition.powers.late
    }

    /// Why a power that takes the action of a turn cannot be used now.
    pub(super) fn too_late(&self) -> &'static str {
        match self.phase {
            Phase::Explore => "Only in a fight.",
            _ => "Use before your regular action.",
        }
    }

    pub(super) fn physical_reason(&self, p: Power, v: Vitae) -> Option<&'static str> {
        let hero = self.hero();
        let state = &hero.condition.powers;
        match p {
            Power::Potence if hero.f.potence == 0 => Some("Requires Potence."),
            Power::Potence if state.potence => Some("Already active this round."),
            Power::Potence if self.phase == Phase::Explore => Some(self.too_late()),
            Power::Potence
                if self.phase != Phase::React && (self.phase != Phase::Player || hero.acted) =>
            {
                Some("Use before an attack or defense.")
            }
            Power::Celerity if hero.f.celerity == 0 => Some("Requires Celerity."),
            Power::Celerity if state.speed >= hero.f.celerity => Some("All Celerity dots spent."),
            Power::Celerity
                if self.phase != Phase::Player
                    || !self.action_free()
                    || state.late
                    || self.rules.surprise.is_some() =>
            {
                Some(self.too_late())
            }
            _ if self.lent() => None,
            _ if v.pool == 0 => Some("No blood left."),
            Power::Potence if v.allowance() == 0 => Some("Blood limit reached this turn."),
            _ => None,
        }
    }

    pub(super) fn physical_power(&mut self, p: Power) {
        let lent = self.lent();
        let Some(v) = self.campaign.journey.vitae.as_mut() else {
            return;
        };
        let u = &mut self.units[HERO];
        let state = &mut u.condition.powers;
        let line = match p {
            Power::Celerity if lent || v.pool > 0 => {
                // In V20 this expenditure can exceed the normal blood cap.
                v.pool -= u8::from(!lent);
                state.buy_speed();
                let n = state.pending;
                let dex = u.f.celerity - state.speed;
                format!(
                    "Celerity   /   {n} late {}   /   +{dex} Dex {}",
                    if n == 1 { "action" } else { "actions" },
                    if dex == 1 { "die" } else { "dice" }
                )
            }
            Power::Potence if lent || v.pay(1) => {
                state.potence = true;
                format!(
                    "Potence   /   {} automatic Strength {} this round",
                    u.f.potence,
                    if u.f.potence == 1 {
                        "success"
                    } else {
                        "successes"
                    }
                )
            }
            _ => return,
        };
        self.power_cue(p, None, true);
        // The icon and tooltip already show the purchased bonus.
        self.note.clear();
        let price = if lent {
            self.borrow()
        } else {
            "-1 blood".into()
        };
        self.log(format!("{}   /   {line}   /   {price}", self.hero().name()));
        self.save(false);
    }

    // One pass in initiative order per purchased action, after every
    // ordinary declaration and split. Never append duplicate actor IDs.
    pub(super) fn grant_speed_action(&mut self) -> bool {
        let Some((slot, &who)) = self
            .order
            .iter()
            .enumerate()
            .filter(|&(_, &i)| {
                let u = &self.units[i];
                u.alive()
                    && u.engaged
                    && u.condition.dazed != self.round
                    && u.condition.powers.pending > 0
            })
            .min_by_key(|&(_, &i)| {
                let p = &self.units[i].condition.powers;
                p.speed - p.pending
            })
        else {
            return false;
        };
        self.turn = slot;
        let u = &mut self.units[who];
        u.acted = false;
        u.condition.moved = 0.;
        // Something else comes of this round.
        u.condition.answered = 0;
        let p = &mut u.condition.powers;
        p.pending -= 1;
        p.late = true;
        let n = p.speed - p.pending;
        let total = p.speed;
        self.spell_cue(who, None, spells::Sign::Speed, true, false);
        self.log(format!(
            "{}   /   Celerity   /   Extra action {n} of {total}",
            self.units[who].name()
        ));
        true
    }
}

#[cfg(test)]
mod tests;
mod veil;

type Rank = (&'static str, &'static str, u8, &'static str);
impl Unit {
    pub(super) fn discipline_ranks(&self) -> Vec<Rank> {
        let mut v = vec![];
        for (dots, name, icon, tip) in [
            (
                self.f.potence,
                "Potence",
                Power::Potence.icon(),
                "Extra Strength dice. Blood can turn them into successes.",
            ),
            (
                self.f.celerity,
                "Celerity",
                Power::Celerity.icon(),
                "Extra Dexterity dice. Blood can buy late actions.",
            ),
            (
                self.f.fortitude,
                "Fortitude",
                Power::Fortitude.icon(),
                "Extra soak dice, including aggravated damage.",
            ),
            (
                self.shroud(),
                "Obfuscate",
                Power::Unseen.icon(),
                "Auspex can reveal a hidden attacker.",
            ),
            (
                self.second_sight(),
                "Auspex",
                Power::Senses.icon(),
                "Can pierce Obfuscate of equal or lower rank.",
            ),
        ] {
            if dots > 0 {
                v.push((name, icon, dots, tip));
            }
        }
        self.add_specialties(&mut v);
        if self.earth_dice().is_some() {
            v.push((
                "Elemental Mastery",
                "FortitudeIcon",
                1,
                "Borrow Strength and Stamina from the earth.",
            ));
        }
        v
    }
}
