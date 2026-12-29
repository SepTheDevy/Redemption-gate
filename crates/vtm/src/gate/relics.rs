//! The eight named relics. Each exists once in a campaign and changes one move.
//! What they all share lives here: the words, the record of a fight, the price
//! and the limits. The rules themselves live in `ward`, `tricks` and `steel`,
//! the ways to find them in `places`.
//!
//! Older gear uses the same hooks: named finds and plain weapons with a habit
//! of their own, see `Item::woken`. Their rules live in `holds`, `answers` and
//! `blows`. They have no card and no price, and nothing forbids them.
//!
//! So do the gems. Enough stones of one colour are a way of fighting, see
//! `styles`.
use super::*;
use serde::{Deserialize, Serialize};

mod answers;
mod bargains;
mod blows;
pub(super) mod heirs;
mod holds;
mod hooks;
mod places;
mod push;
mod steel;
pub(super) mod styles;
#[cfg(test)]
pub(super) mod tests;
mod tricks;
mod turns;
mod ward;

pub(super) use bargains::Bargain;
pub(super) use holds::Tow;
use hooks::Dice;
use hooks::Part;
pub(super) use hooks::{Aimed, Blow, Turn};
pub(super) use places::{labelled, stays};
pub(super) use tricks::Flights;

/// A relic in words. Every window and every tooltip reads the same card.
#[derive(Clone, Copy, Debug)]
pub(super) struct Card {
    /// What wakes it and what it then does, one short line each.
    pub cue: &'static str,
    pub result: &'static str,
    /// The whole rule, and after it what it costs the wearer.
    pub rule: &'static str,
    pub price: &'static str,
}

/// What a relic can take from its wearer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ban {
    Parry,
    Dodge,
    Run,
}

impl Item {
    /// The card of a named relic. Nothing else has one.
    pub(super) fn card(self) -> Option<Card> {
        Some(match self {
            Self::HeartShield => ward::HEART_SHIELD,
            Self::Manipulation => ward::MANIPULATION,
            Self::Femur => tricks::FEMUR,
            Self::Wraps => tricks::WRAPS,
            Self::GiantsBlood => tricks::GIANTS_BLOOD,
            Self::LongCount => steel::LONG_COUNT,
            Self::EvilAxe => steel::EVIL_AXE,
            Self::SisterBlades => steel::SISTER_BLADES,
            _ => {
                return self
                    .story()
                    .map(|s| s.steps[0])
                    .or_else(|| self.late_card());
            }
        })
    }
    fn late_card(self) -> Option<Card> {
        let (cue, result, price) = match self {
            Self::Nail => ("Leg wound", "Pin that foe", ""),
            Self::IvoryBow => ("Held, prone or off balance", "Called shot at most +1", ""),
            Self::ThiefHand => ("Disarm", "Throw their weapon", ""),
            Self::BerserkerHammer => (
                "Great Blow",
                "Wounds add up to 2 dice",
                "No healing in combat.",
            ),
            Self::SixthBullet => ("Last bullet", "Ignore cover, reload on wounding", ""),
            Self::Soles => ("Run to an ally", "Free and move them", ""),
            Self::BloodPearl => ("Drink from a vampire", "Steal its turn", ""),
            Self::Charisma => ("Pass your turn", "Last ally acts again", ""),
            Self::Gauntlets => (
                "Ranged attack",
                "Block with your arms",
                "Weapon attacks lose 2 dice.",
            ),
            _ => return None,
        };
        Some(Card {
            cue,
            result,
            price,
            rule: self.description(true),
        })
    }
    /// A find or a plain weapon with a rule of its own, though it is no relic.
    /// `Gate::relic` answers for it just as for the eight.
    pub(super) fn woken(self) -> bool {
        use Item::*;
        matches!(
            self,
            Gallows | Wrestler | Fang | Warden | Bell | Dagger // holds
                | Wind | Raven | Sentinel | Yew | Spear | Staff // answers
                | Boar | FineCut | Mercy | Hammer | Claymore // blows
                | Scythe | Halberd | Shotgun | AutoShotgun
        )
    }
    /// Why its wearer cannot do this. The text of the refused command.
    pub(super) fn bans(self, b: Ban) -> Option<&'static str> {
        ward::bans(self, b)
            .or_else(|| tricks::bans(self, b))
            .or_else(|| steel::bans(self, b))
    }
    /// The strike it gives falls by itself, on the body it was promised for,
    /// friend or foe.
    pub(super) fn forces(self) -> bool {
        self == Self::EvilAxe
    }
    /// Takes the forbidden defences from a fighter.
    pub(super) fn restrain(self, r: &mut vtm_game::rpg::dark_ages::Relic) {
        r.no_parry |= self.bans(Ban::Parry).is_some();
        r.no_dodge |= self.bans(Ban::Dodge).is_some();
    }
}

fn never(round: &u32) -> bool {
    *round == 0
}

/// What the relics remember about one fighter until the fight ends. Every
/// number is a round. Zero means never. It belongs to the person: whoever is in
/// control, it stays with the unit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct State {
    /// The last round in which a relic gave this hero an action.
    #[serde(skip_serializing_if = "never")]
    pub earned: u32,
    /// The last round in which an old technique queued a second swing. Only
    /// kept for somebody who carries a relic or fights in a style.
    #[serde(skip_serializing_if = "never")]
    pub swung: u32,
    /// The round of a turn that goes on after its blow. Cleared with the turn.
    #[serde(skip_serializing_if = "never")]
    pub kept: u32,
    /// The last round in which a relic put this hero at the head of the line.
    #[serde(skip_serializing_if = "never")]
    pub early: u32,
    /// The last round in which somebody, hero or foe, was put at its end.
    #[serde(skip_serializing_if = "never")]
    pub late: u32,
    /// Relics that were ready at some time in this fight. Their price stays.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub price: Vec<Item>,
    /// On a foe: the ally for whom its blow was meant before it was met.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passed: Option<Person>,
    #[serde(skip_serializing_if = "ward::Memory::empty")]
    pub ward: ward::Memory,
    #[serde(skip_serializing_if = "tricks::Memory::empty")]
    pub tricks: tricks::Memory,
    #[serde(skip_serializing_if = "steel::Memory::empty")]
    pub steel: steel::Memory,
    #[serde(skip_serializing_if = "holds::Memory::empty")]
    pub holds: holds::Memory,
    #[serde(skip_serializing_if = "answers::Memory::empty")]
    pub answers: answers::Memory,
    #[serde(skip_serializing_if = "blows::Memory::empty")]
    pub blows: blows::Memory,
    #[serde(skip_serializing_if = "bargains::Memory::empty")]
    pub bargains: bargains::Memory,
    #[serde(skip_serializing_if = "styles::Memory::empty")]
    pub styles: styles::Memory,
    #[serde(skip_serializing_if = "heirs::Memory::empty")]
    pub heirs: heirs::Memory,
}

impl State {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save. Nobody remembers a round still to come, a foe holds nothing
    /// that only a hero can have, and between fights there is nothing at all.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let own = [self.earned, self.swung, self.kept, self.early];
        self.empty()
            || round > 0
                && own.iter().all(|&n| n <= round && (hero || n == 0))
                && (self.kept == 0 || self.kept == round && self.earned == round)
                && self.late <= round
                && (hero || self.price.is_empty())
                && self
                    .price
                    .iter()
                    .enumerate()
                    .all(|(n, i)| i.relic() && !self.price[..n].contains(i))
                && (!hero || self.passed.is_none())
                && self.ward.valid(round, hero)
                && self.tricks.valid(round, hero)
                && self.steel.valid(round, hero)
                && self.holds.valid(round, hero)
                && self.answers.valid(round, hero)
                && self.blows.valid(round, hero)
                && self.bargains.valid(round, hero)
                && self.styles.valid(round, hero)
                && self.heirs.valid(round, hero)
    }
}

impl Gate {
    /// This hero can use what gear with a rule does. A beast has no use for any,
    /// and neither has somebody who is mist or lies in the earth.
    fn able(&self, i: usize) -> bool {
        i < self.team()
            && self
                .units
                .get(i)
                .is_some_and(|u| u.alive() && !u.wild().wolf && u.wild().shelter.is_none())
    }
    /// The relics and the woken gear at work on this hero.
    fn relics_on(&self, i: usize) -> impl Iterator<Item = Item> + '_ {
        self.able(i)
            .then(|| self.kit_bag(i).ruled())
            .into_iter()
            .flatten()
            .filter(move |&item| self.campaign.may_use(self.units[i].person, item))
    }
    /// The bargains at work on this hero, see `relics_on`.
    fn bargains_on(&self, i: usize) -> impl Iterator<Item = Bargain> + '_ {
        let ready = i < self.team()
            && self
                .units
                .get(i)
                .is_some_and(|u| u.alive() && !u.wild().wolf && u.wild().shelter.is_none());
        ready
            .then(|| self.kit_bag(i).bargains())
            .into_iter()
            .flatten()
    }
    /// This relic works for this hero right now: worn, drawn where it is a
    /// weapon or a shield, and the wearer is no beast.
    pub(super) fn relic(&self, i: usize, item: Item) -> bool {
        self.relics_on(i).any(|r| r == item)
    }
    /// Its price counts for this hero. Taking it off changes nothing before
    /// the fight ends.
    pub(super) fn burdened(&self, i: usize, item: Item) -> bool {
        self.relic(i, item)
            || i < self.team()
                && self.units.get(i).is_some_and(|u| {
                    self.campaign.may_use(u.person, item)
                        && u.condition.relics.price.contains(&item)
                })
    }
    /// Notes the price of every relic at work on this hero in a fight.
    pub(super) fn owe(&mut self, i: usize) {
        if self.round == 0 || i >= self.team() || i >= self.units.len() {
            return;
        }
        let now = self.relics_on(i).filter(|r| r.relic()).collect::<Vec<_>>();
        let price = &mut self.units[i].condition.relics.price;
        for r in now {
            if !price.contains(&r) {
                price.push(r);
            }
        }
        self.note_bargains(i);
    }
    /// Takes from a profile what the relics of this fight forbid. The bans of
    /// what is worn are in the fighter already, except for a beast.
    pub(super) fn restrain(&self, i: usize, f: &mut Fighter) {
        let u = &self.units[i];
        if i >= self.team() {
            return;
        }
        if u.wild().in_form() {
            f.mods.relic = Default::default();
        }
        for r in &u.condition.relics.price {
            r.restrain(&mut f.mods.relic);
        }
        self.unguard(i, &mut f.mods.relic);
    }

    /// A foe with a name or a scene of its own. This is the only list. A relic
    /// takes its action once in a fight at most.
    pub(super) fn named(&self, i: usize) -> bool {
        self.units.get(i).is_some_and(|u| match u.kind {
            Kind::Captain | Kind::Resident(Resident::RedKnight | Resident::BlackKnight) => true,
            // One waits alone at the end of the mines. Later they come in packs.
            Kind::WarGhoul => !self.campaign.city(),
            _ => u.boss().is_some(),
        })
    }

    /// Its turn of this round is over or under way. The next one is a round off.
    fn has_begun(&self, foe: usize) -> bool {
        self.units[foe].acted || self.current() == foe
    }
    /// A relic may take this foe's next turn. An ordinary foe never loses two
    /// running, a named one only one in a fight.
    pub(super) fn may_rob(&self, foe: usize) -> bool {
        let Some(u) = self
            .units
            .get(foe)
            .filter(|u| foe >= self.team() && u.alive() && u.engaged)
        else {
            return false;
        };
        // The game's own daze has taken the next one already.
        let left = !self.has_begun(foe) || u.condition.dazed <= self.round;
        self.round > 0
            && left
            && if self.named(foe) {
                u.condition.denied == 0
            } else {
                !self.just_denied(foe)
            }
    }
    /// The only way a relic takes a foe's action. False means it keeps it.
    /// `why` goes on after the name: "is driven into the wall".
    pub(super) fn rob(&mut self, foe: usize, why: &str) -> bool {
        if !self.may_rob(foe) {
            return false;
        }
        let later = self.has_begun(foe);
        self.log(format!(
            "{} {why} and loses its next turn.",
            self.units[foe].name()
        ));
        let round = self.round + u32::from(later);
        let u = &mut self.units[foe];
        u.condition.denied = round;
        if later {
            u.condition.dazed = round;
        } else {
            u.acted = true;
            self.forfeit(foe);
        }
        true
    }

    /// Nothing gave this hero an action in this round yet, neither a relic nor
    /// an old technique, and there is still somebody to fight.
    pub(super) fn may_earn(&self, i: usize) -> bool {
        self.round > 0
            && i < self.team()
            && self.units.get(i).is_some_and(|u| {
                let r = &u.condition.relics;
                u.alive() && r.earned != self.round && r.swung != self.round
            })
            && self.units[self.team()..]
                .iter()
                .any(|u| u.engaged && u.alive())
    }
    /// The only way a relic promises a strike for the end of the round. It
    /// costs what a second action costs. `fixed` means this body or nobody. Only
    /// a relic that `forces` may name a companion.
    pub(super) fn earn(&mut self, i: usize, by: Item, target: usize, fixed: bool) -> bool {
        let friend = target < self.team();
        if !self.may_earn(i) || friend && !(fixed && by.forces() && target != i) {
            return false;
        }
        self.units[i].condition.relics.earned = self.round;
        self.rules_mut(i).queue.push_back(tactics::Follow {
            attack: Attack::Strike,
            step: 2,
            target,
            fixed,
            forecast: None,
            relic: Some(by),
        });
        true
    }
    /// An old technique queued a second swing. A relic adds none in this round,
    /// and neither does a style.
    pub(super) fn note_swing(&mut self, i: usize) {
        let bag = self.kit_bag(i);
        if Item::RELICS.iter().any(|&r| bag.count(r) > 0)
            || bag.count(Item::Bracelet) > 0
            || bag.colours().any()
        {
            self.units[i].condition.relics.swung = self.round;
        }
    }
}
