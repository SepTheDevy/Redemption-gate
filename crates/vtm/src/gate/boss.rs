//! Bosses. Each one has a single rule that a player can learn within a fight
//! and then turn against it. The rule is told when the fight opens, stands on
//! the enemy's sheet and is named in the log whenever it bites.
//!
//! An elder does not fall once. While his blood lasts he burns a fixed part of
//! it and stands again without a wound, at most once a round. That takes the
//! rest of the round, but never two rounds running, and the last of them loses
//! no time at all. Blood that is drunk, burnt out of him or spent on powers is
//! gone for that.

use super::*;
use choice::{Act, Why};
use vtm_game::rpg::dark_ages::Damage;

/// A hero this close to a ward steps on it.
const TREAD: f32 = 1.1 * METRE;
const WARD_RADIUS: f32 = 0.55 * METRE;
const GOLD_RADIUS: f32 = 0.91 * METRE;
const MARK_HEIGHT: f32 = 2.;
/// Rounds without a ward before a new one can be drawn, and its price.
const REDRAW: (u32, u8) = (2, 2);
/// Nobody plans a blow against heroes farther away than this.
const SIGHT: f32 = 11. * METRE;

/// What a boss does with the blows that land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Guard {
    None,
    /// So many rings on the ground turn every blow while one of them stands.
    Wards(u8),
    /// Half of every wound from the front is lost.
    Front,
    /// Half of the first wound of a round is lost.
    First,
    /// Half of every wound is lost while the staff is in a free hand.
    Staff,
    /// Only the head counts in full.
    Brow,
    /// One hero a round can do no harm.
    Oath,
}

pub(super) struct Boss {
    pub rule: &'static str,
    guard: Guard,
    omen: Option<Omen>,
    /// Blood an elder burns to rise again, or 0.
    rises: u8,
    /// Falls that cost him something other than blood.
    spare: u8,
    /// Never loses the rest of a round over a fall.
    swift: bool,
    /// Slips out of sight every other round.
    fades: bool,
    /// Turns on whoever hurt it last, too heavy to walk and strike at once.
    hunts: bool,
}

const PLAIN: Boss = Boss {
    rule: "",
    guard: Guard::None,
    omen: None,
    rises: 0,
    spare: 0,
    swift: false,
    fades: false,
    hunts: false,
};
static AHZRA: Boss = Boss {
    rule: "She chants a killing word. Wound her or leave the red circle before the round ends.",
    omen: Some(Omen::Word),
    ..PLAIN
};
static VUKODLAK: Boss = Boss {
    rule: "He calls for your blood to feed his own. Leave the red circle before the round ends.",
    omen: Some(Omen::Call),
    rises: 10,
    swift: true,
    ..PLAIN
};
static ZULO: Boss = Boss {
    rule: "It charges along the red line. Step aside and it crashes.",
    omen: Some(Omen::Charge),
    rises: 12,
    ..PLAIN
};
static VOZHD: Boss = Boss {
    rule: "It goes for whoever hurt it last, and it cannot walk and strike in one turn. Let the last blow of a round come from out of its reach.",
    rises: 8,
    hunts: true,
    ..PLAIN
};
static LUCRETIA: Boss = Boss {
    rule: "Her gaze takes half of every blow from the front. Strike from behind. Her heart is not in her breast, so no stake brings her down.",
    guard: Guard::Front,
    rises: 6,
    ..PLAIN
};
static COBRA: Boss = Boss {
    rule: "It coils before it strikes. Leave the red circle before the round ends.",
    omen: Some(Omen::Coil),
    ..PLAIN
};
static LURKER: Boss = Boss {
    rule: "He strikes, then slips away. Two heroes beside him, a firm hold or a light keep him in sight.",
    rises: 3,
    fades: true,
    ..PLAIN
};
static ETRIUS: Boss = Boss {
    rule: "Wards turn every blow. Step on the bright rings to break them, and keep out of the red circle.",
    guard: Guard::Wards(3),
    omen: Some(Omen::Fire),
    rises: 6,
    ..PLAIN
};
static WARDED: Boss = Boss {
    rule: "Wards turn every blow. Step on the bright rings to break them.",
    guard: Guard::Wards(2),
    rises: 3,
    ..PLAIN
};
static VIRSTANIA: Boss = Boss {
    rule: "Stone guards her front and takes half of every blow. Go for her back.",
    guard: Guard::Front,
    rises: 3,
    ..PLAIN
};
static MERCURIO: Boss = Boss {
    rule: "He reads the first blow of every round and turns half of it. Open with a light one and follow it with the best.",
    guard: Guard::First,
    rises: 6,
    ..PLAIN
};
static ALLATIUS: Boss = Boss {
    rule: "His staff takes half of every blow. Disarm him or hold him fast.",
    guard: Guard::Staff,
    spare: 1,
    ..PLAIN
};
static ORSI: Boss = Boss {
    rule: "He forbids one hero a round to harm him. Send the others.",
    guard: Guard::Oath,
    rises: 4,
    ..PLAIN
};
static MAQQABAH: Boss = Boss {
    rule: "Clay takes half of every blow. Only the word on its brow counts, so strike the head.",
    guard: Guard::Brow,
    spare: 2,
    ..PLAIN
};

/// What a boss announces at the start of a round and does at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Omen {
    Word,
    Call,
    Charge,
    Coil,
    Fire,
    /// A finite ward guardian. The danger is centred on `at` and the
    /// breakable ring that powers it is `to`.
    Sentinel,
}

impl Omen {
    fn due(self, round: u32) -> bool {
        let (first, every) = match self {
            Self::Word => (3, 3),
            Self::Fire => (2, 3),
            // Once at the start and once when a ward broken in the
            // opening round could first return. Never stack both.
            Self::Sentinel => return round == 1 || round == 1 + REDRAW.0,
            Self::Charge => (1, 2),
            _ => (2, 2),
        };
        round >= first && (round - first).is_multiple_of(every)
    }

    /// Of the circle, or half the width of the line.
    pub(super) fn radius(self) -> f32 {
        METRE
            * match self {
                Self::Word => 4.,
                Self::Call => 5.,
                Self::Charge => 0.9,
                Self::Coil => 3.5,
                Self::Fire => 3.,
                Self::Sentinel => 3.,
            }
    }

    fn harm(self) -> (u8, Damage) {
        match self {
            Self::Word => (6, Damage::Lethal),
            Self::Call => (0, Damage::Lethal),
            Self::Charge => (8, Damage::Bashing),
            Self::Coil => (6, Damage::Lethal),
            Self::Fire => (3, Damage::Aggravated),
            Self::Sentinel => (4, Damage::Aggravated),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Word => "Killing word",
            Self::Call => "Call of the blood",
            Self::Charge => "Charge",
            Self::Coil => "Sudden strike",
            Self::Fire => "Fire from below",
            Self::Sentinel => "Ward guardian",
        }
    }

    fn told(self) -> &'static str {
        match self {
            Self::Word => "starts a killing word. Wound her or leave the red circle.",
            Self::Call => "calls for blood. Leave the red circle.",
            Self::Charge => "is about to charge. Leave the red line.",
            Self::Coil => "coils to strike. Leave the red circle.",
            Self::Fire => "draws fire up from below. Leave the red circle.",
            Self::Sentinel => {
                "summons a ward guardian. Step on the gold ring or leave the red circle before the caster acts."
            }
        }
    }

    fn sign(self) -> spells::Sign {
        match self {
            Self::Call => spells::Sign::Steal,
            Self::Fire | Self::Sentinel => spells::Sign::Flame,
            Self::Word => spells::Sign::Dread,
            _ => spells::Sign::Might,
        }
    }
}

/// Marked ground, and when it stops being only a mark.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Portent {
    pub omen: Omen,
    round: u32,
    pub at: Pos,
    pub to: Pos,
    /// How hurt the boss was when it started.
    wounds: u8,
}

impl Portent {
    pub(super) fn covers(&self, p: Pos) -> bool {
        let line = [self.to[0] - self.at[0], self.to[1] - self.at[1]];
        let to = [p[0] - self.at[0], p[1] - self.at[1]];
        let long = line[0] * line[0] + line[1] * line[1];
        let t = if self.omen == Omen::Charge && long > 1. {
            ((to[0] * line[0] + to[1] * line[1]) / long).clamp(0., 1.)
        } else {
            0.
        };
        let off = [to[0] - line[0] * t, to[1] - line[1] * t];
        off[0].hypot(off[1]) <= self.omen.radius() && (p[2] - self.at[2]).abs() < 3. * METRE
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct State {
    /// The rule was told.
    met: bool,
    /// One more than the round in which he last rose again.
    rose: u32,
    /// Falls already paid with something other than blood.
    spent: u8,
    pub portent: Option<Portent>,
    pub wards: Vec<Pos>,
    /// The round in which the last ward broke, or 0.
    bare: u32,
    /// The round whose first blow was turned.
    turned: u32,
    pub barred: Option<Person>,
}

impl State {
    fn charged(&self, ward: Pos) -> bool {
        self.portent
            .is_some_and(|p| p.omen == Omen::Sentinel && p.to == ward)
    }

    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Unit {
    pub(super) fn boss(&self) -> Option<&'static Boss> {
        use Resident as R;
        Some(match self.kind {
            Kind::Ahzra => &AHZRA,
            Kind::Resident(r) => match r {
                R::Vukodlak => &VUKODLAK,
                R::Zulo => &ZULO,
                R::Vozhd => &VOZHD,
                R::Lucretia => &LUCRETIA,
                R::Cobra => &COBRA,
                R::Underprince | R::Vaclav | R::StowawayElder => &LURKER,
                R::Etrius => &ETRIUS,
                R::Regent | R::Ardan => &WARDED,
                R::Virstania => &VIRSTANIA,
                R::Mercurio => &MERCURIO,
                R::Allatius => &ALLATIUS,
                R::ModernOrsi => &ORSI,
                R::Maqqabah => &MAQQABAH,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// An enemy who rises again after a fall.
    pub(super) fn elder(&self) -> bool {
        self.boss().is_some_and(|b| b.rises > 0 || b.spare > 0)
    }

    /// How many falls are left before the one that lasts.
    pub(super) fn lives(&self) -> u8 {
        let spent = self.condition.boss.spent;
        self.boss().map_or(0, |b| match b.rises {
            0 => b.spare.saturating_sub(spent),
            n => self.blood / n,
        })
    }

    pub(super) fn trudges(&self) -> bool {
        self.boss().is_some_and(|b| b.hunts)
    }

    /// He fell and stood up again in this round.
    pub(super) fn up_again(&self, round: u32) -> bool {
        self.condition.boss.rose == round + 1
    }

    /// He stood up in this round already. Until it ends a wound costs him
    /// blood and nothing else.
    pub(super) fn risen(&self, round: u32) -> bool {
        self.up_again(round) && (self.blood > 0 || self.lives() > 0)
    }

    /// The price of rising from such wounds, while he can pay it. Fire, claws
    /// and holy things leave wounds that cost one more each, and so does
    /// whatever a blow deals beyond his last level of health.
    fn lift(&self, f: &Fighter) -> Option<u8> {
        let b = self.boss()?;
        if b.rises == 0 {
            return (self.lives() > 0).then_some(0);
        }
        let price = b.rises.saturating_add(f.aggravated / f.boxes(1).max(1));
        (self.blood >= price).then_some(price)
    }

    /// Whether this wound is the end, and not only a fall.
    pub(super) fn ended_by(&self, kind: Damage, lost: u8, round: u32) -> bool {
        let mut after = self.f;
        after.injure(kind, lost);
        !after.conscious() && !self.risen(round) && self.lift(&after).is_none()
    }

    /// Whether this blow takes down whoever still stands, for good.
    pub(super) fn ended(&self, s: &Strike, round: u32) -> bool {
        s.fells(self.f) && (s.staked || self.ended_by(s.damage_type, s.lost, round))
    }

    pub(super) fn suffer(&mut self, kind: Damage, lost: u8, round: u32) -> Toll {
        if lost == 0 {
            return Toll::None;
        }
        if self.risen(round) {
            let price = (1 + u8::from(kind == Damage::Aggravated)).min(self.blood);
            self.blood -= price;
            return Toll::Spilled(price);
        }
        let mut after = self.f;
        after.injure(kind, lost);
        if after.conscious() || !self.elder() {
            self.f = after;
            return Toll::None;
        }
        let Some(price) = self.lift(&after) else {
            self.f = after;
            return Toll::None;
        };
        (self.f.wounds, self.f.bashing, self.f.aggravated) = (0, 0, 0);
        self.blood -= price;
        let bloodless = self.boss().is_some_and(|b| b.rises == 0);
        // Getting up is the rest of its round. Whatever it still meant to do
        // in it does not come, an announced blow and quick actions included.
        // Whoever fell in the round before is ready for it and fights on, so
        // nobody is kept down for a whole fight.
        let swift = self.boss().is_some_and(|b| b.swift);
        let slow = !swift && self.condition.boss.rose != round;
        self.acted |= slow;
        let c = &mut self.condition;
        if slow {
            c.powers.pending = 0;
            c.boss.portent = None;
        }
        c.boss.spent += u8::from(bloodless);
        c.boss.rose = round + 1;
        (c.dazed, c.crippled, c.arm, c.blinded) = (0, 0, 0, 0);
        // Nothing that put him on the ground is left either.
        (c.prone, c.floored) = (false, 0);
        c.relics.blows.mend();
        Toll::Rose(price, slow)
    }
}

/// What became of a wound that an elder took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toll {
    /// It stays.
    None,
    /// It cost so much blood and closed.
    Spilled(u8),
    /// He fell, burnt so much blood and stands again without a wound. Does it
    /// take him the rest of the round?
    Rose(u8, bool),
}

impl Gate {
    /// The share of a wound that gets past the guard of a boss.
    pub(super) fn past_guard(&self, who: usize, to: usize, kind: Attack) -> f32 {
        let u = &self.units[to];
        let Some(boss) = u.boss() else {
            return 1.;
        };
        let state = &u.condition.boss;
        match boss.guard {
            Guard::Wards(_) if !state.wards.is_empty() => 0.,
            Guard::Front if u.condition.flank(self.units[who].at, u.at) == 0 => 0.5,
            Guard::First if state.turned != self.round => 0.5,
            Guard::Staff if u.attack_weapon() == Weapon::Staff && !self.bound(to) => 0.5,
            Guard::Brow if !kind.hits_helmet() => 0.5,
            Guard::Oath if state.barred.is_some() && state.barred == self.units[who].person => 0.,
            _ => 1.,
        }
    }

    /// Every announced blow that is still to come, with the boss behind it.
    pub(super) fn omens(&self) -> impl Iterator<Item = (usize, &Portent)> {
        self.units.iter().enumerate().filter_map(|(i, u)| {
            let p = u.condition.boss.portent.as_ref()?;
            (u.alive() && u.engaged && p.round == self.round).then_some((i, p))
        })
    }

    /// For the marker over a boss.
    pub(super) fn omen_text(&self, i: usize) -> Option<&'static str> {
        let (_, p) = self.omens().find(|o| o.0 == i)?;
        Some(match p.omen {
            Omen::Word => "A killing word is coming",
            Omen::Call => "Calls for blood",
            Omen::Charge => "About to charge",
            Omen::Coil => "Coils to strike",
            Omen::Fire => "Draws fire from below",
            Omen::Sentinel => "Step on the gold ring or leave the red circle",
        })
    }

    /// Nothing this hero does can wound that boss before something changes.
    #[cfg(test)]
    pub(super) fn shut_out(&self, who: usize, to: usize) -> bool {
        self.past_guard(who, to, Attack::Strike) == 0.
    }

    /// In front of a boss who has to be struck from behind.
    #[cfg(test)]
    pub(super) fn fronted(&self, who: usize, to: usize) -> bool {
        let front = self.units[to]
            .boss()
            .is_some_and(|b| b.guard == Guard::Front);
        front && self.past_guard(who, to, Attack::Strike) < 1.
    }

    /// Why a blow would do less than its dice promise, for the aiming view.
    pub(super) fn guard_note(&self, who: usize, to: usize, kind: Attack) -> Option<&'static str> {
        let u = &self.units[to];
        let boss = u.boss()?;
        // A grip and a lost weapon need no wound.
        if matches!(kind, Attack::Hold | Attack::Disarm) {
            return None;
        }
        let share = self.past_guard(who, to, kind);
        if share == 0. && matches!(kind, Attack::Clinch | Attack::Sweep | Attack::Tackle) {
            return Some("The wound is turned. The rest still works.");
        }
        // Drinking is all or nothing.
        if share < 1. && (share == 0. || !matches!(kind, Attack::Feed(_))) {
            return match boss.guard {
                Guard::Wards(_) => Some("Wards turn it. Break the rings."),
                Guard::Front => Some("Half is lost from the front."),
                Guard::First => Some("First blow of the round. Half is lost."),
                Guard::Staff => Some("The staff stops half of it."),
                Guard::Brow => Some("Clay stops half. Aim for the head."),
                Guard::Oath => Some("May not harm him this round."),
                Guard::None => None,
            };
        }
        let stake = matches!(kind, Attack::Stake | Attack::StakeBolt);
        if stake && victim_moved_heart(u.kind) {
            Some("The heart is elsewhere.")
        } else if u.risen(self.round) {
            Some("Rose this round. A wound costs blood alone.")
        } else if stake && u.lift(&u.f).is_some() {
            Some("Brings an elder down once.")
        } else {
            None
        }
    }

    /// How often a boss still rises, for the sheet and the log.
    pub(super) fn lives_text(u: &Unit) -> Option<String> {
        let b = u.boss()?;
        if !u.elder() {
            return None;
        }
        let what = match b.guard {
            Guard::Brow => ("letter", "letters"),
            Guard::Staff => ("draught of vitae", "draughts of vitae"),
            _ => ("rise", "rises"),
        };
        Some(match (u.lives(), b.rises) {
            (0, _) => "The next fall is the last.".into(),
            (1, 0) => format!("One {} left.", what.0),
            (n, 0) => format!("{n} {} left.", what.1),
            (1, _) => format!("{} blood left, enough to rise once more.", u.blood),
            (n, _) => format!("{} blood left, enough to rise {n} more times.", u.blood),
        })
    }

    /// Says what an elder's blood did about a wound, and shows him rising.
    pub(super) fn tell_toll(&mut self, i: usize, toll: Toll) {
        let u = &self.units[i];
        let (name, left) = (u.name(), u.blood);
        let brow = u.boss().is_some_and(|b| b.guard == Guard::Brow);
        let swift = u.boss().is_some_and(|b| b.swift);
        let rest = Self::lives_text(u).unwrap_or_default();
        match toll {
            Toll::None => return,
            Toll::Spilled(0) => {
                self.log(format!("{name} rose in this round. The wound closes."));
                return;
            }
            Toll::Spilled(n) => {
                self.log(format!(
                    "{name} rose in this round. The wound closes for {n} blood. {left} left."
                ));
                return;
            }
            Toll::Rose(n, slow) => {
                let price = match n {
                    _ if brow => "falls. A letter fades from its brow".into(),
                    0 => "falls and drinks".into(),
                    n => format!("falls and burns {n} blood"),
                };
                let time = if slow {
                    "Standing up without a wound takes the rest of the round."
                } else if swift {
                    "Up at once without a wound."
                } else {
                    "Ready after the last fall, and up at once without a wound."
                };
                self.log(format!("{name} {price}. {time} {rest}"));
            }
        }
        self.spell_cue(i, None, spells::Sign::Vigor, true, true);
    }

    /// The rule of a boss changes a blow that has landed. Returns the word
    /// for the log.
    pub(super) fn guard_blow(&mut self, hit: &Impact, s: &mut Strike) -> Option<&'static str> {
        let (source, victim) = if s.counter {
            (hit.to, hit.who)
        } else {
            (hit.who, hit.to)
        };
        let boss = self.units[victim].boss()?;
        let kind = if s.counter { Attack::Strike } else { hit.kind };
        if !s.connected && !s.staked {
            return None;
        }
        let name = self.units[victim].name();
        let share = self.past_guard(source, victim, kind);
        let round = self.round;
        let hurts = s.lost > 0 || s.staked || matches!(kind, Attack::Feed(_));
        let u = &self.units[victim];
        if u.kind == Kind::Resident(Resident::Virstania)
            && s.lost > 0
            && (u.condition.flank(self.units[source].at, u.at) == 2
                || matches!(kind.aimed(), Some((_, Location::Arm | Location::Hand, _))))
            && self.units[victim].condition.calling.take().is_some()
        {
            self.log("The blow breaks her concentration. Virstania loses the ritual.".into());
        }
        if boss.guard == Guard::First && hurts {
            self.units[victim].condition.boss.turned = round;
        }
        if share == 0. && hurts {
            s.lost = 0;
            s.staked = false;
            s.dazed = false;
            s.broken = false;
            if matches!(kind, Attack::Feed(_)) {
                s.connected = false;
            }
            self.log(match boss.guard {
                Guard::Wards(_) => format!(
                    "A ward turns the blow against {name}. Rings left: {}.",
                    self.units[victim].condition.boss.wards.len()
                ),
                _ => format!(
                    "{} may not harm {name} this round.",
                    self.units[source].name()
                ),
            });
            return Some("Turned");
        }
        if s.staked && (boss.rises > 0 || victim_moved_heart(self.units[victim].kind)) {
            let u = &self.units[victim];
            if victim_moved_heart(u.kind) {
                s.staked = false;
                self.log(format!("The stake finds no heart in {name}."));
            } else if u.risen(round) || u.lift(&u.f).is_some() {
                // It brings him down like any other blow, and he tears it out.
                s.staked = false;
                s.lost = u.f.health();
                s.damage_type = Damage::Lethal;
                self.log(format!("The stake strikes true. {name} tears it out."));
                return None;
            }
        }
        if share < 1. && s.lost > 1 {
            let kept = (f32::from(s.lost) * share).ceil() as u8;
            let stopped = s.lost - kept;
            s.lost = kept;
            self.log(match boss.guard {
                Guard::Front => format!("{name} faces the blow. It loses {stopped} of its wounds."),
                Guard::Staff => format!("The staff of {name} stops {stopped} of the wounds."),
                Guard::First => format!(
                    "{name} reads the first blow of the round. It loses {stopped} of its wounds."
                ),
                _ => format!("The clay of {name} closes over {stopped} of the wounds."),
            });
        }
        None
    }

    /// Called once a round, before anybody knows the order: wards, the ban
    /// and the marked ground for this round.
    pub(super) fn portend(&mut self) {
        for i in self.team()..self.units.len() {
            self.units[i].condition.boss.portent = None;
            let u = &self.units[i];
            let Some(boss) = u.boss() else { continue };
            if !u.engaged || !u.alive() {
                continue;
            }
            let first = !u.condition.boss.met;
            if first {
                let name = u.name();
                let lives = Self::lives_text(u);
                self.units[i].condition.boss.met = true;
                self.log(format!("{name}. {}", boss.rule));
                if let Some(lives) = lives {
                    let time = if boss.swift { " at once" } else { "" };
                    self.log(format!("{name} falls and rises again{time}. {lives}"));
                }
            }
            match boss.guard {
                Guard::Wards(n) => self.draw_wards(i, if first { n } else { 1 }, first),
                Guard::Oath => self.bar(i),
                _ => {}
            }
            let u = &self.units[i];
            let stuck = u.condition.dazed == self.round || u.condition.prone || self.bound(i);
            let guardian = Omen::Sentinel.due(self.round)
                && matches!(u.kind, Kind::Resident(Resident::Regent | Resident::Ardan))
                && u.blood > 1
                && !u.condition.boss.wards.is_empty()
                && self.rules.ambusher().is_none()
                && self.ward_hears_company(i);
            if let Some(omen) = boss.omen.or(guardian.then_some(Omen::Sentinel))
                && omen.due(self.round)
                && !stuck
                && let Some(portent) = self.mark_ground(i, omen)
            {
                // A summoned guardian can fire on its master's turn, but
                // always yield to at least one hero who can disrupt it.
                let last = if omen == Omen::Sentinel {
                    self.units[..self.team()]
                        .iter()
                        .filter(|u| u.alive() && !u.acted)
                        .map(|u| u.score)
                        .max()
                } else {
                    self.order.iter().map(|&n| self.units[n].score).min()
                };
                let u = &mut self.units[i];
                u.condition.boss.portent = Some(portent);
                u.score = if omen == Omen::Sentinel {
                    u.score.min(last.unwrap_or(0) - 1)
                } else {
                    last.unwrap_or(0).min(u.score) - 1
                };
                let line = format!("{} {}", u.name(), omen.told());
                self.log(line);
            }
        }
    }

    fn mark_ground(&self, i: usize, omen: Omen) -> Option<Portent> {
        let u = &self.units[i];
        let (target, near) = (0..self.team())
            .filter(|&k| self.units[k].alive())
            .map(|k| (self.units[k].at, distance(u.at, self.units[k].at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let portent = |at, to| {
            Some(Portent {
                omen,
                round: self.round,
                at,
                to,
                wounds: u.f.wounds,
            })
        };
        match omen {
            Omen::Sentinel => {
                // The ring sustains a guardian at a point the caster can
                // see. The Chantry has desks between the rings and the door.
                let &source = u
                    .condition
                    .boss
                    .wards
                    .iter()
                    .filter(|w| !self.map.shut_between(u.at, **w))
                    .max_by(|a, b| self.nearest_hero(**a).total_cmp(&self.nearest_hero(**b)))?;
                let at = (0..self.team())
                    .filter_map(|j| {
                        let hero = &self.units[j];
                        (hero.alive()
                            && hero.wild().shelter.is_none()
                            && !hero.thought().shelter()
                            && distance(u.at, hero.at) <= SIGHT
                            && (u.at[2] - hero.at[2]).abs() <= 2. * METRE
                            && self.lane(i, j).is_none_or(|l| l.foe < 4)
                            && !self.map.shut_between(u.at, hero.at))
                        .then_some(hero.at)
                    })
                    .max_by_key(|at| {
                        let threatened = self.units[..self.team()]
                            .iter()
                            .filter(|v| v.alive() && distance(v.at, *at) <= omen.radius())
                            .count();
                        (threatened, -(distance(*at, u.at) as i32))
                    })?;
                portent(at, source)
            }
            Omen::Fire if near <= SIGHT => portent(target, target),
            Omen::Charge if near <= SIGHT => {
                // Straight at the nearest hero and a little beyond, as far as
                // the floor goes.
                let tree = self.map.tree(u.at);
                let end = [2.5, 1.5, 0.5, 0.]
                    .into_iter()
                    .map(|more| nav::mix(u.at, target, (near + more * METRE) / near.max(1.)))
                    .find_map(|p| {
                        let p = self.map.locate(p).1;
                        let way = nav::length(u.at, &self.map.route(&tree, u.at, p)?);
                        (way <= 1.1 * distance(u.at, p)).then_some(p)
                    })?;
                portent(u.at, end)
            }
            Omen::Charge | Omen::Fire => None,
            _ if near <= omen.radius() + 3. * METRE => portent(u.at, u.at),
            _ => None,
        }
    }

    /// It has no turn left for what it announced in this round.
    pub(super) fn forfeit(&mut self, who: usize) {
        let round = self.round;
        let portent = &mut self.units[who].condition.boss.portent;
        if let Some(p) = portent.take_if(|p| p.round == round) {
            let name = self.units[who].name();
            self.log(format!("{}. {name} loses it.", p.omen.name()));
        }
    }

    /// The marked ground takes whoever still stands on it. True if that was
    /// the boss's whole turn.
    pub(super) fn boss_turn(&mut self, h: &Handle, who: usize) -> bool {
        let Some(p) = self.units[who].condition.boss.portent.take() else {
            return false;
        };
        if p.round != self.round {
            return false;
        }
        let name = self.units[who].name();
        let held = self.bound(who) || self.units[who].condition.prone;
        if held || p.omen == Omen::Word && self.units[who].f.wounds > p.wounds {
            self.log(format!("{}. {name} loses it.", p.omen.name()));
            return false;
        }
        let sentinel = p.omen == Omen::Sentinel;
        if sentinel {
            let u = &self.units[who];
            if !u.condition.boss.wards.contains(&p.to)
                || u.blood <= 1
                || self.map.shut_between(u.at, p.to)
                || self.map.shut_between(u.at, p.at)
                || self.obstructions(h, u.at, u.kind.height(), p.at, Kind::Christof.height()) == 4
            {
                self.log("The ward guardian falls silent.".into());
                return false;
            }
            self.units[who].blood -= 1;
            self.log(format!("{name} spends 1 blood. The ward guardian fires."));
        }
        let struck = |at| p.covers(at) && (!sentinel || self.map.sight(h, p.at, at));
        let caught = (0..self.team())
            .filter(|&i| self.units[i].alive() && struck(self.units[i].at))
            .collect::<Vec<_>>();
        // Foes that a hero dragged there are in it as well.
        let brought = self.brought(who, struck);
        let nobody = caught.is_empty() && brought.is_empty();
        self.spell_cue(
            who,
            caught.first().or(brought.first()).copied(),
            p.omen.sign(),
            !nobody,
            true,
        );
        let (dice, _) = p.omen.harm();
        let hit = Roll::make(dice, 6, false, &mut || self.die());
        let mut wonders = Vec::new();
        for &i in &caught {
            if p.omen == Omen::Call {
                self.bleed(who, i);
                continue;
            }
            self.overrun(h, (who, i), p.omen, &hit, &mut wonders);
        }
        for &x in &brought {
            if p.omen == Omen::Call {
                self.bleed_foe(who, x);
            } else {
                self.overrun_foe(h, (who, x), (p.omen.name(), p.omen.harm().1), &hit);
            }
        }
        self.fire_wonders(wonders);
        if nobody {
            self.log(format!(
                "{}. Nobody stands on the marked ground.",
                p.omen.name()
            ));
        }
        // The guardian acts from its ring, like a servant. Its master's
        // regular action remains unless the blow must settle a death.
        if sentinel
            && self.units[who].alive()
            && caught
                .iter()
                .chain(&brought)
                .all(|&i| self.units[i].alive())
        {
            return false;
        }
        self.turned(who, Act::Cast, Why::Boss);
        if p.omen == Omen::Charge {
            for &i in &caught {
                if self.units[i].alive() {
                    self.knockdown(i);
                }
            }
            for &x in &brought {
                if self.units[x].alive() {
                    self.topple(x, "is run down");
                }
            }
            if nobody {
                self.units[who].condition.dazed = self.round + 1;
                self.log(format!("{name} crashes and will lose the next turn."));
            }
            self.remaining = self.remaining.max(distance(p.at, p.to) + METRE);
            if self.walk_to(h, who, p.to, Goal::Circle) {
                return true;
            }
        }
        self.pass_enemy();
        self.timer = pace::GREAT_POWER;
        true
    }

    /// One hero on marked ground, with the roll that hits everybody there.
    /// Gifts that wait for harm meet this as they meet a blow or a flame.
    fn overrun(
        &mut self,
        h: &Handle,
        (who, i): (usize, usize),
        omen: Omen,
        hit: &Roll,
        wonders: &mut Vec<wonders::Pulse>,
    ) {
        let (_, sent) = omen.harm();
        // He throws himself at them in two of these. The others reach out.
        let blow = match omen {
            Omen::Charge | Omen::Coil => Attack::Crush,
            _ => Attack::Jet,
        };
        let what = omen.name().to_lowercase();
        let kind = self.soften_harm(i, &what, sent, hit.successes > 0);
        let f = self.units[i].f;
        let soak = Roll::make(f.soak(kind, 0, false), 6, false, &mut || self.die());
        let mut lost = hit.successes.saturating_sub(soak.successes);
        // The undead halve bruises after the soak here as anywhere else.
        if f.vampire && kind == Damage::Bashing {
            lost /= 2;
        }
        let (kind, lost) = self.guard_harm(i, &what, (kind, lost), blow.ranged(), &mut Vec::new());
        if lost > 0 {
            // What answers a wound looks at the health before it.
            let wound = Effect {
                reeled: false,
                follow: false,
                who,
                to: i,
                kind: blow,
                s: Strike {
                    connected: true,
                    damage_type: kind,
                    lost,
                    ..Default::default()
                },
            };
            self.collect_wonders(&wound, wonders);
            self.backlash(who, i);
        }
        let weapon = self.units[who].attack_weapon();
        let u = &mut self.units[i];
        let was = u.alive();
        u.f.injure(kind, lost);
        if was && !u.alive() {
            u.fall = aftermath::end(Attack::Strike, weapon, lost, false);
        }
        if lost > 0 {
            self.lands(who);
            self.pop = Some(Self::wound_cue(
                h,
                &self.units[i],
                PopKind::Wound,
                &mut self.sound.voices,
            ));
        }
        self.refresh(h);
        self.omen_entry(omen.name(), (who, i), kind, (hit, &soak), lost);
        self.set_off(i, lost);
        if matches!(omen, Omen::Fire | Omen::Sentinel) {
            self.threaten(who, i, lost);
        }
        self.shake(who, i, lost);
    }

    /// Up to three points of blood go from a hero to the boss.
    fn bleed(&mut self, who: usize, i: usize) {
        let pool = if i == HERO {
            self.campaign.journey.vitae.as_mut()
        } else {
            self.campaign.party.others[i - 1].vitality.as_mut()
        };
        let taken = pool.map_or(0, |v| {
            let n = v.pool.min(3);
            v.pool -= n;
            n
        });
        let u = &mut self.units[who];
        u.blood = u.blood.saturating_add(taken).min(u.role.reserve());
        self.log(format!(
            "Call of the blood. {} loses {taken} blood to {}.",
            self.units[i].name(),
            self.units[who].name()
        ));
    }

    /// The hero who hurt him last, but never the same one twice in a row and
    /// never the only one standing.
    fn bar(&mut self, i: usize) {
        let up = (0..self.team())
            .filter(|&k| self.units[k].alive())
            .collect::<Vec<_>>();
        let before = self.units[i].condition.boss.barred.take();
        if up.len() < 2 {
            return;
        }
        let grudge = self.units[i].condition.grudge;
        let named = up
            .iter()
            .map(|&k| self.units[k].person)
            .filter(|p| p.is_some() && *p != before)
            .max_by_key(|p| *p == grudge)
            .flatten();
        self.units[i].condition.boss.barred = named;
        if let Some(k) = up.into_iter().find(|&k| self.units[k].person == named) {
            self.log(format!(
                "{} looks {} in the eye. No blow from that hand will harm him this round.",
                self.units[i].name(),
                self.units[k].name()
            ));
        }
    }

    /// Rings around him, apart from each other and from every hero.
    fn draw_wards(&mut self, i: usize, count: u8, first: bool) {
        let u = &self.units[i];
        let state = &u.condition.boss;
        if !state.wards.is_empty() {
            return;
        }
        let again = state.bare > 0
            && self.round >= state.bare + REDRAW.0
            && u.blood > REDRAW.1
            && !self.bound(i)
            && u.condition.dazed != self.round;
        if !first && !again {
            return;
        }
        let tree = self.map.tree(u.at);
        let mut spots = Vec::new();
        for ring in [3.5, 4.5, 2.5] {
            for step in 0..12 {
                let turn = step as f32 * std::f32::consts::TAU / 12.;
                let mut p = u.at;
                p[0] += turn.cos() * ring * METRE;
                p[1] += turn.sin() * ring * METRE;
                let q = self.map.locate(p).1;
                let open = distance(p, q) < 0.8 * METRE
                    && self.nearest_hero(q) > 1.6 * METRE
                    && self
                        .map
                        .route(&tree, u.at, q)
                        .is_some_and(|r| nav::length(u.at, &r) <= 1.4 * ring * METRE);
                if open {
                    spots.push(q);
                }
            }
        }
        let mut wards: Vec<Pos> = Vec::new();
        while wards.len() < usize::from(count) {
            let apart = |p: &Pos| {
                wards
                    .iter()
                    .map(|w| distance(*w, *p))
                    .fold(self.nearest_hero(*p), f32::min)
            };
            let Some(&p) = spots
                .iter()
                .filter(|p| wards.iter().all(|w| distance(*w, **p) > 2.4 * METRE))
                .max_by(|a, b| apart(a).total_cmp(&apart(b)))
            else {
                break;
            };
            wards.push(p);
        }
        if wards.is_empty() {
            return;
        }
        let u = &mut self.units[i];
        if !first {
            u.blood -= REDRAW.1;
        }
        let left = wards.len();
        u.condition.boss.wards = wards;
        let name = u.name();
        self.log(if first {
            format!("{name} stands behind {left} wards. No blow counts until every ring is broken.")
        } else {
            format!("{name} pays blood for a new ward. Step on the ring to break it.")
        });
    }

    /// Whoever walks over a ring breaks it.
    pub(super) fn tread_wards(&mut self) {
        for i in self.team()..self.units.len() {
            if self.units[i].condition.boss.wards.is_empty() {
                continue;
            }
            let heroes = self.units[..self.team()]
                .iter()
                .filter(|u| u.alive())
                .map(|u| u.at)
                .collect::<Vec<_>>();
            let round = self.round;
            let state = &mut self.units[i].condition.boss;
            let before = state.wards.len();
            state
                .wards
                .retain(|w| heroes.iter().all(|at| distance(*w, *at) > TREAD));
            let left = state.wards.len();
            if left == before {
                continue;
            }
            if left == 0 {
                state.bare = round;
            }
            if state
                .portent
                .is_some_and(|p| p.omen == Omen::Sentinel && !state.wards.contains(&p.to))
            {
                state.portent = None;
                self.log("The gold ring breaks. Its guardian cannot fire.".into());
            }
            let name = self.units[i].name();
            self.log(match left {
                0 => format!("The last ward breaks. {name} stands open."),
                1 => "A ward breaks. One ring is left.".into(),
                _ => format!("A ward breaks. {left} rings are left."),
            });
        }
    }

    /// Every other round a lurker gives up his turn and is gone, unless
    /// somebody keeps him in sight.
    pub(super) fn slip_off(&mut self, h: &Handle, who: usize) -> bool {
        let u = &self.units[who];
        if !u.boss().is_some_and(|b| b.fades)
            || !self.round.is_multiple_of(2)
            || u.unseen()
            || u.condition.prone
            || self.bound(who)
        {
            return false;
        }
        let at = u.at;
        let name = u.name();
        let beside = (0..self.team())
            .filter(|&i| self.units[i].alive() && distance(self.units[i].at, at) <= 2.2 * METRE)
            .count();
        if beside >= 2 || self.torchlit(at) {
            self.log(format!("{name} finds no way out of sight."));
            return false;
        }
        self.veil(who);
        self.spell_cue(who, None, spells::Sign::Vanish, true, true);
        self.log(format!("{name} slips out of sight."));
        self.turned(who, Act::Vanish, Why::Boss);
        if let Some(place) = self.circle_point(h, who)
            && self.walk_to(h, who, place, Goal::Circle)
        {
            return true;
        }
        self.pass_enemy();
        true
    }
}

/// The weight of a Vozhd.
impl Gate {
    /// Whether the turn goes into getting to the quarry. The blow has to wait
    /// for the next one.
    pub(super) fn trudge(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        if !self.units[who].trudges() || self.can_hit(h, who, HERO, kind) {
            return false;
        }
        let at = self.units[who].at;
        let tree = self.map.tree(at);
        let Some(route) = self
            .approach(h, &tree, who, Goal::Strike(HERO, kind))
            .or_else(|| self.map.route(&tree, at, self.hero().at))
        else {
            return false;
        };
        if !self.set_out(h, who, route, Goal::Circle) {
            return false;
        }
        let (name, prey) = (self.units[who].name(), self.called(HERO).name());
        self.log(format!(
            "{name} heaves itself toward {prey}. It cannot strike this turn."
        ));
        self.turned(who, Act::Advance, Why::Heavy);
        true
    }
}

/// Fiends of that age carry the heart elsewhere, and Lucretia hid hers.
fn victim_moved_heart(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Resident(Resident::Lucretia | Resident::Cobra | Resident::Vukodlak | Resident::Zulo)
    )
}

impl Gate {
    /// Whether a stake finds the heart of this one where it should be.
    pub(super) fn heart_in_place(&self, i: usize) -> bool {
        !victim_moved_heart(self.units[i].kind)
    }
    fn standing_wards(&self) -> impl Iterator<Item = (Pos, bool)> + '_ {
        self.units
            .iter()
            .skip(self.team())
            .filter(|u| !u.condition.boss.wards.is_empty() && u.engaged && u.alive())
            .flat_map(|u| {
                let state = &u.condition.boss;
                state.wards.iter().map(|&w| (w, state.charged(w)))
            })
    }

    pub(super) fn ward_step(&self, to: Pos, stand: Pos) -> Option<&'static str> {
        let (_, charged) = self.standing_wards().find(|&(w, _)| w == to)?;
        Some(if distance(to, stand) > TREAD {
            "Stops short of the ward"
        } else if charged {
            "Breaks the ward and stops the guardian"
        } else {
            "Breaks the ward"
        })
    }

    /// Pick the visible ring itself, including where a bookcase or an
    /// unwalkable floor face lies under it. The usual walk still checks the
    /// route, movement allowance and anyone holding a passage.
    pub(super) fn ward_at(&self, cursor: (i32, i32)) -> Option<Pos> {
        if self.phase != Phase::Player || self.panel != Panel::World {
            return None;
        }
        for (ward, charged) in self.standing_wards() {
            let z = ward[2] + MARK_HEIGHT;
            let Some(at) = self.hud.views.at_height(cursor, z) else {
                continue;
            };
            let radius = if charged { GOLD_RADIUS } else { WARD_RADIUS };
            if (at[0] - ward[0]).hypot(at[1] - ward[1]) <= radius {
                return Some(ward);
            }
        }
        None
    }

    /// The ground a boss has marked, in red, and wards that still stand.
    pub(super) fn boss_marks(&self, c: &mut canvas::Canvas) {
        if self.panel != Panel::World {
            return;
        }
        let v = &self.hud.views;
        let mut edge = |points: &[Pos], tone: u32| {
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                if let (Some(a), Some(b)) = (v.spot(*a), v.spot(*b)) {
                    c.etched(a, b, tone);
                }
            }
        };
        let ring = |at: Pos, r: f32| {
            (0..40)
                .map(|n| {
                    let turn = n as f32 * std::f32::consts::TAU / 40.;
                    [
                        at[0] + turn.cos() * r,
                        at[1] + turn.sin() * r,
                        at[2] + MARK_HEIGHT,
                    ]
                })
                .collect::<Vec<Pos>>()
        };
        for u in self.units[self.team()..].iter().filter(|u| u.alive()) {
            for &w in &u.condition.boss.wards {
                let charged = u.condition.boss.charged(w);
                let tone = if charged { canvas::AMBER } else { canvas::MINT };
                edge(&ring(w, WARD_RADIUS), tone);
                edge(&ring(w, 0.35 * METRE), tone);
                if charged {
                    edge(&ring(w, GOLD_RADIUS), tone);
                }
            }
            let Some(p) = &u.condition.boss.portent else {
                continue;
            };
            let r = p.omen.radius();
            if p.at == p.to || p.omen != Omen::Charge {
                edge(&ring(p.at, r), canvas::RED);
                edge(&ring(p.at, r - 0.12 * METRE), canvas::RED);
                continue;
            }
            let long = distance(p.at, p.to).max(1.);
            let side = [
                -(p.to[1] - p.at[1]) / long * r,
                (p.to[0] - p.at[0]) / long * r,
            ];
            let corner = |q: Pos, way: f32| [q[0] + side[0] * way, q[1] + side[1] * way, q[2] + 2.];
            edge(
                &[
                    corner(p.at, 1.),
                    corner(p.to, 1.),
                    corner(p.to, -1.),
                    corner(p.at, -1.),
                ],
                canvas::RED,
            );
        }
    }
}

#[cfg(test)]
mod tests;
