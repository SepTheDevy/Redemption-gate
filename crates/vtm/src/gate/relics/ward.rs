//! The Heart Shield and the Ring of Manipulation.
use super::*;
use crate::gate::inventory::Bag;
use series::Step;
use tactics::Plan;

#[cfg(test)]
mod tests;

/// How near an ally has to stand to be covered.
const SIDE: f32 = 2. * METRE;
/// How far a free Feint carries.
const CALL: f32 = 10. * METRE;
/// What the ring takes from an attack at a foe that was not fooled.
const PRICE: u8 = 2;

/// The rules of these two.
pub(super) struct Ward;
impl Part for Ward {
    fn meets(&self, g: &Gate, foe: usize, to: usize) -> Option<(usize, Item)> {
        Some((g.meets(foe, to, g.maneuver())?, Item::HeartShield))
    }
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        // A squeeze rolls no attack dice.
        if a.kind != Attack::Crush && g.unfooled(a.who, a.to) {
            d.attack("Not fooled", -(PRICE as i8));
        }
    }
    fn settled(&self, g: &mut Gate, _h: &Handle, b: &Blow) {
        // A parry that hits back has stopped the blow as well.
        let stopped = !b.s.connected || b.s.counter;
        if b.meant.is_none() || !stopped || !g.relic(b.to, Item::HeartShield) {
            return;
        }
        let round = g.round;
        let guarded = &mut g.units[b.to].condition.relics.ward.guarded;
        let first = std::mem::replace(guarded, round) != round;
        if first && g.earn(b.to, Item::HeartShield, b.who, false) {
            let line = "One strike when the round ends".into();
            g.relic_log(b.to, Item::HeartShield, Some(b.who), line);
        }
    }
    fn refuses(&self, g: &Gate, p: Plan, to: Option<usize>) -> Option<&'static str> {
        g.unfooled_attacks(p, to)
            .into_iter()
            .any(|(_, k, f)| priced_out(k, f))
            .then_some("No dice left. You have not fooled this foe.")
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        out.extend(match p {
            Plan::Guard(d) if g.can_guard(d, 0) => g.cover_words(),
            Plan::Series(s) if s.full_defense() && g.can_plan(p) => g.cover_words(),
            Plan::Feint if g.can_plan(p) => g.feint_words(to),
            _ => g.price_words(p, to),
        });
    }
}

impl Gate {
    /// Who takes a blow this foe aims at `to`: the nearest ally beside him in
    /// full defence with the Heart Shield. The turn, the forecast and every
    /// window ask here. It rolls nothing.
    pub(in crate::gate) fn meets(&self, foe: usize, to: usize, kind: Attack) -> Option<usize> {
        // One shield never passes a blow on to another, and a foe in a hold
        // strikes whoever holds it.
        if kind.ranged() || self.stands_guard(to) || self.bound(foe) {
            return None;
        }
        (0..self.team())
            .filter(|&i| {
                self.stands_guard(i) && self.apart(i, to) <= SIDE && self.can_meet(i, foe, kind)
            })
            .min_by(|&a, &b| self.apart(a, to).total_cmp(&self.apart(b, to)))
    }
    fn apart(&self, a: usize, b: usize) -> f32 {
        distance(self.units[a].at, self.units[b].at)
    }
    fn guard_of(&self, i: usize) -> Defense {
        match i {
            HERO => self.guard,
            _ => self.turns[i - 1].guard,
        }
    }
    /// This hero stands in full defence with the Heart Shield, ready to step in.
    fn stands_guard(&self, i: usize) -> bool {
        self.round > 0
            && self.relic(i, Item::HeartShield)
            && self.guard_of(i) != Defense::None
            && self.rules_of(i).guard_step == 0
            && !self.units[i].condition.prone
            && self.for_himself(i).is_none()
    }
    /// Why this hero covers nobody but himself, however he defends.
    fn for_himself(&self, i: usize) -> Option<&'static str> {
        let (u, now) = (&self.units[i], self.round);
        let dazed = u.condition.dazed;
        if self.rules_of(i).grip.is_some() {
            Some("With a foe in your hold you guard only yourself.")
        } else if dazed == now || dazed > now && !self.keeps_next(i) {
            // The same as the badge says. A fall that costs the next turn counts.
            Some("Dazed, you guard only yourself.")
        } else if u.thought().shelter() {
            Some("Hidden, you guard only yourself.")
        } else {
            None
        }
    }
    /// Some foe may still strike an ally in this round. The one whose blow is
    /// being answered needs another action for that.
    fn blows_left(&self) -> bool {
        let answered = (self.phase == Phase::React).then(|| self.current());
        (self.team()..self.units.len()).any(|i| {
            let u = &self.units[i];
            let next = !u.acted && Some(i) != answered;
            u.alive()
                && u.engaged
                && u.condition.dazed != self.round
                && !self.bound(i)
                && (next || u.condition.powers.pending > 0)
        })
    }
    /// This blow reaches the wearer, and his guard still has dice against it.
    fn can_meet(&self, i: usize, foe: usize, kind: Attack) -> bool {
        let guard = self.guard_of(i);
        let mut f = self.profile(i);
        f.mods.ignore_pain = self.rules_of(i).pain;
        let f = self.defense_at(foe, i, guard, f, series::Moment::default());
        kind.range_penalty(self.units[foe].attack_weapon(), self.apart(foe, i) / METRE)
            .is_some()
            && f.can_defend(guard, kind, self.profile(foe))
    }
    /// What a full defence of the hero in control does for the others.
    fn cover_words(&self) -> Option<String> {
        if !self.relic(HERO, Item::HeartShield) {
            return None;
        }
        if self.goes_on() {
            return Some("As a second action it guards only you.".into());
        }
        if let Some(why) = self.for_himself(HERO) {
            return Some(why.into());
        }
        let near = (1..self.team())
            .filter(|&i| {
                self.units[i].alive() && !self.stands_guard(i) && self.apart(HERO, i) <= SIDE
            })
            .map(|i| self.units[i].name())
            .collect::<Vec<_>>();
        if near.is_empty() {
            return Some("No ally within 2 m to guard.".into());
        }
        if !self.blows_left() {
            return Some("No blow is left to meet in this round.".into());
        }
        let mut line = format!("Close blows at {} meet this guard.", together(&near));
        if self.hero().condition.relics.ward.guarded != self.round && self.may_earn(HERO) {
            line += " Stop one and you strike a foe in reach when the round ends, as a second \
                action. At difficulty 10 it is lost.";
        }
        let bosses = self.omens().map(|(i, _)| self.units[i].name());
        let bosses = bosses.collect::<Vec<_>>();
        if !bosses.is_empty() {
            line += &format!(" What {} announced gets past it.", together(&bosses));
        }
        Some(line)
    }

    /// The price of the ring: this hero has not fooled that foe in this round.
    fn unfooled(&self, who: usize, to: usize) -> bool {
        to >= self.team()
            && self.burdened(who, Item::Manipulation)
            && self
                .units
                .get(to)
                .is_some_and(|u| self.round == 0 || u.condition.relics.ward.fooled != self.round)
    }
    /// The same price in a fighter that only shows its numbers, for a preview
    /// of this bag. `u` is the wearer, if that person is on the map.
    pub(in crate::gate) fn unfooled_profile(u: Option<&Unit>, b: &Bag, mut f: Fighter) -> Fighter {
        let beast = u.is_some_and(|u| u.wild().wolf || u.wild().shelter.is_some());
        let owed = u.is_some_and(|u| u.condition.relics.price.contains(&Item::Manipulation));
        if owed || !beast && b.worn(Item::Manipulation) {
            f.mods.attack_penalty += PRICE;
        }
        f
    }
    /// The attacks of a command for which the hero in control pays, with their
    /// dice. A squeeze rolls none.
    fn unfooled_attacks(&self, p: Plan, to: Option<usize>) -> Vec<(usize, Attack, Fighter)> {
        let pays =
            |k, to: Option<usize>| to.filter(|&to| k != Attack::Crush && self.unfooled(HERO, to));
        match p {
            Plan::Single(k) => {
                Vec::from_iter(pays(k, to).map(|to| (to, k, self.attack_profile(k, to))))
            }
            Plan::Series(s) => {
                let steps = s.0.into_iter().enumerate();
                let attacks = steps.filter_map(|(i, step)| {
                    let Some(Step::Attack(k, chosen)) = step else {
                        return None;
                    };
                    let to = pays(k, chosen.or(to).or(self.plan_target()))?;
                    Some((to, k, self.planned(k, Some(to), self.moment(s, i))))
                });
                attacks.collect()
            }
            _ => Vec::new(),
        }
    }
    fn price_words(&self, p: Plan, to: Option<usize>) -> Option<String> {
        let (p, mut line) = match p {
            Plan::Single(_) => (p, format!("Not fooled this round, {PRICE} dice fewer.")),
            // A planned round can have attacks at several foes.
            _ => (
                Plan::Series(self.checked_series(p).ok()?.0),
                format!("{PRICE} dice fewer against a foe not fooled this round."),
            ),
        };
        let paid = self.unfooled_attacks(p, to);
        if paid.is_empty() {
            return None;
        }
        let here = |to| paid.iter().any(|a| a.0 == to) && self.free_feint(to);
        if self.plan_target().is_some_and(here) && self.can_plan(Plan::Feint) {
            line += " A Diversion is free.";
        }
        Some(line)
    }
    /// A Feint of the hero in control at this foe does not use his turn. The
    /// command and all its texts ask here.
    pub(in crate::gate) fn free_feint(&self, to: usize) -> bool {
        self.round > 0
            && (self.team()..self.units.len()).contains(&to)
            && self.relic(HERO, Item::Manipulation)
            && self.hero().condition.relics.ward.feint != self.round
            && self.range(to) <= CALL
    }
    fn feint_words(&self, to: Option<usize>) -> Option<String> {
        let to = to.filter(|&to| to >= self.team())?;
        if !self.relic(HERO, Item::Manipulation) {
            return None;
        }
        let line = if self.free_feint(to) {
            "Your turn goes on. Once a round with the Ring of Manipulation."
        } else if self.hero().condition.relics.ward.feint == self.round {
            "The free one of this round is used. This one ends your turn."
        } else {
            "Free only within 10 m. From here it ends your turn."
        };
        Some(line.into())
    }
    /// The Feint of the hero in control has been rolled. The ring notes whom he
    /// fooled and that the free one is used.
    pub(in crate::gate) fn feinted(&mut self, to: usize, free: bool, fooled: bool) {
        let round = self.round;
        if fooled && to >= self.team() && self.burdened(HERO, Item::Manipulation) {
            self.units[to].condition.relics.ward.fooled = round;
        }
        if !free {
            return;
        }
        self.units[HERO].condition.relics.ward.feint = round;
        let name = self.units[to].name();
        let (line, note) = if fooled {
            ("It takes hold at once. The turn goes on", "is distracted")
        } else {
            ("The turn goes on", "sees through it")
        };
        self.relic_log(HERO, Item::Manipulation, Some(to), line.into());
        self.note = format!("{name} {note}. Your turn goes on.");
    }
}

/// Nothing but the price of the ring takes the last dice of this attack.
fn priced_out(kind: Attack, mut f: Fighter) -> bool {
    let none = f.attack_pool(kind) == 0;
    f.mods.attack_penalty = f.mods.attack_penalty.saturating_sub(PRICE);
    none && f.attack_pool(kind) > 0
}

/// "Wilhem", "Wilhem and Serena", "Wilhem, Serena and Erik".
fn together(names: &[&str]) -> String {
    match names {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

pub(super) const HEART_SHIELD: Card = Card {
    cue: "Full defence beside an ally",
    result: "Blows at the ally meet you. Stop one and strike back",
    rule: "In full defence, a close blow aimed at an ally within 2 m meets your guard instead, if \
        it can reach you. The first one your guard stops each round earns you a strike at a foe \
        in reach when the round ends, at the usual cost of a second action.",
    price: "No Dodge or Run with it.",
};
pub(super) const MANIPULATION: Card = Card {
    cue: "Feint within 10 m",
    result: "Free once a round, and it takes hold at once",
    rule: "Once a round, a Diversion at a foe within 10 m is a free Feint. It does not use your \
        turn. If you fool the foe, it takes hold at once.",
    price: "2 dice fewer against any foe you have not fooled this round.",
};

pub(super) fn bans(item: Item, b: Ban) -> Option<&'static str> {
    match (item, b) {
        (Item::HeartShield, Ban::Dodge) => Some("The Heart Shield cannot dodge."),
        (Item::HeartShield, Ban::Run) => Some("The Heart Shield is too heavy to run with."),
        _ => None,
    }
}

/// What these two remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// On a hero: the last round in which the shield stopped a blow meant for an ally.
    #[serde(skip_serializing_if = "never")]
    pub guarded: u32,
    /// On a hero: the last free Feint.
    #[serde(skip_serializing_if = "never")]
    pub feint: u32,
    /// On a foe: the last round in which the wearer of the ring fooled it.
    #[serde(skip_serializing_if = "never")]
    pub fooled: u32,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let (own, foe) = ([self.guarded, self.feint], [self.fooled]);
        let past = |all: &[u32]| all.iter().all(|&n| n <= round);
        let none = |all: &[u32]| all.iter().all(|&n| n == 0);
        past(&own) && past(&foe) && none(if hero { &foe } else { &own })
    }
}
