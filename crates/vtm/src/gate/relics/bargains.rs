//! Bargains: gear that gives a lot and takes something for it. A copy found
//! since edition 2 can carry one in place of its written lines, see
//! `Piece::bargain`. What it gives needs the piece at work. What it costs counts
//! for the rest of the fight, also when the piece comes off. Everything belongs
//! to the person, and two copies of one bargain on one person count once.
use super::*;
use crate::gate::inventory::{Bag, Item, Piece, Slot, forge::mix};
use inventory::{District, forge::Quality};
use vitae::Power;
use vtm_game::rpg::dark_ages::{Damage, Relic};

#[cfg(test)]
mod tests;

/// The Moneylender: how often he pays, the blood he wants back for each time,
/// and how much missing blood makes one wound.
const LOANS: u8 = 4;
const DEBT: u8 = 2;
const PER_WOUND: u8 = 2;
/// Both Ends of the Candle: attack dice in the second turn, up or down.
const CANDLE: i8 = 0;
/// The Red Muzzle: how many turns it lasts and its attack dice.
const RAGE: u8 = 2;
const MUZZLE: i8 = 2;
/// Judas Hand: attack dice from behind.
const JUDAS: i8 = 2;
/// Sworn Enemy: attack dice against it and against everybody else.
const SWORN: i8 = 2;
const OTHERS: i8 = -2;

/// The rules of these five.
pub(super) struct Bargains;
impl Part for Bargains {
    fn round(&self, g: &mut Gate) {
        for i in 0..g.team() {
            let round = g.round;
            let m = g.pact_mut(i);
            m.fresh = false;
            if m.left == 0 && m.last > 0 && m.last + 1 == round {
                g.bargain_log(i, Bargain::Muzzle, None, "The rage is over.".into());
            }
            if g.burnt_out(i) {
                g.units[i].acted = true;
                let line = "No turn and no defence in this round.";
                g.bargain_log(i, Bargain::Candle, None, line.into());
            }
        }
    }
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        // A crush never rolls to hit.
        if a.kind == Attack::Crush {
            return;
        }
        let candle = g.pact(a.who).candle;
        if candle > 0 && candle == g.round {
            d.attack(Bargain::Candle.name(), CANDLE);
        }
        if g.numb(a.who) {
            d.attack(Bargain::Muzzle.name(), MUZZLE);
        }
        if a.to < g.team() {
            return;
        }
        if !a.kind.ranged() && g.bargain(a.who, Bargain::Judas) && g.open_side(a.who, a.to) == 2 {
            d.attack(Bargain::Judas.name(), JUDAS);
        }
        if g.bargain_counts(a.who, Bargain::Sworn) {
            // An earlier step of the same plan will have sworn its foe by then.
            let first = a.now.used.first().filter(|&i| i >= g.team());
            match g.sworn(a.who).or(first) {
                Some(foe) if foe != a.to => d.attack(Bargain::Sworn.name(), OTHERS),
                Some(_) if g.bargain(a.who, Bargain::Sworn) => {
                    d.attack(Bargain::Sworn.name(), SWORN)
                }
                _ => {}
            }
        }
    }
    fn settled(&self, g: &mut Gate, _h: &Handle, b: &Blow) {
        if b.kind != Attack::Crush {
            g.swear(b.who, b.to);
        }
    }
    fn turn_over(&self, g: &mut Gate, who: usize, t: Turn) {
        if who >= g.team() {
            return;
        }
        let own =
            matches!(t, Turn::Regular | Turn::Passed) || t == Turn::Extra && g.second_turn(who);
        let round = g.round;
        let m = g.pact_mut(who);
        let fresh = std::mem::take(&mut m.fresh);
        if own && !fresh && m.left > 0 {
            m.left -= 1;
            m.last = round;
        }
    }
    fn over(&self, g: &mut Gate) {
        for i in 0..g.team() {
            g.settle_debt(i);
        }
    }
    fn refuses(&self, g: &Gate, p: Plan, to: Option<usize>) -> Option<&'static str> {
        if let Plan::Single(kind) = p {
            return g.forsworn(kind, to?);
        }
        if p == Plan::Pain {
            return g
                .numb(HERO)
                .then_some("The Red Muzzle: wounds cost no dice now.");
        }
        let guards = guards(p);
        if guards.is_empty() {
            return None;
        }
        let hands = |d: &Defense| matches!(d, Defense::Parry(_) | Defense::Block(_));
        if let Some(why) = g.no_defence(HERO) {
            Some(why)
        } else if g.second_turn(HERO) && !g.more_to_come() {
            Some("Both Ends of the Candle: nobody attacks after this turn.")
        } else if g.bargain_counts(HERO, Bargain::Judas) && guards.iter().any(hands) {
            Some("Judas Hand: you cannot Block or Parry.")
        } else {
            None
        }
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        if let Plan::Single(kind) = p {
            let foe = to.is_none_or(|i| i >= g.team());
            if foe && kind != Attack::Crush && g.round > 0 && g.sworn(HERO).is_none() {
                if g.bargain(HERO, Bargain::Sworn) {
                    let line = "Sworn Enemy: then 2 more dice against it, 2 fewer against others.";
                    out.push(line.into());
                } else if g.bargain_counts(HERO, Bargain::Sworn) {
                    out.push("Sworn Enemy: then 2 fewer dice against others.".into());
                }
            }
        } else if g.may_snap(HERO) && !guards(p).is_empty() && self.refuses(g, p, to).is_none() {
            out.push("The Red Muzzle: your first wound ends this defence.".into());
        }
    }
}

/// The defences in a command.
fn guards(p: Plan) -> Vec<Defense> {
    match p {
        Plan::Guard(d) | Plan::Pair(d, _) => vec![d],
        Plan::Series(s) => {
            let guard = |s: &Step| match s {
                Step::Guard(d) => Some(*d),
                _ => None,
            };
            s.0.iter().flatten().filter_map(guard).collect()
        }
        _ => Vec::new(),
    }
}

/// What a piece asks for what it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Bargain {
    Moneylender,
    Candle,
    Muzzle,
    Judas,
    Sworn,
}
/// Of a thousand rare or better pieces of the right kind, so many carry one.
const SHARE: u64 = 330;

impl Bargain {
    pub(in crate::gate) const ALL: [Self; 5] = [
        Self::Moneylender,
        Self::Candle,
        Self::Muzzle,
        Self::Judas,
        Self::Sworn,
    ];
    pub(in crate::gate) fn name(self) -> &'static str {
        match self {
            Self::Moneylender => "The Moneylender",
            Self::Candle => "Both Ends of the Candle",
            Self::Muzzle => "The Red Muzzle",
            Self::Judas => "Judas Hand",
            Self::Sworn => "Sworn Enemy",
        }
    }
    pub(in crate::gate) fn card(self) -> Card {
        match self {
            Self::Moneylender => Card {
                cue: "Potence or Celerity",
                result: "Costs no blood now. You pay after the fight",
                rule: "Potence and Celerity cost no blood in a fight, up to 4 times, even with no blood \
                    left.",
                price: "When the fight ends you owe 2 blood for each time. For every 2 blood you \
                    lack you take a wound. It never kills you.",
            },
            Self::Candle => Card {
                cue: "Round 1",
                result: "A second turn. None in round 2",
                rule: "In round 1 you act a second time at the end of the round, with full dice.",
                price: "In round 2 you have no turn and cannot defend.",
            },
            Self::Muzzle => Card {
                cue: "Your first wound in a fight",
                result: "2 more attack dice for 2 turns, and no defence",
                rule: "Your first wound in a fight sets you off. For your next 2 turns you roll 2 \
                    more attack dice, and wounds cost you no dice.",
                price: "You cannot defend until those 2 turns are over.",
            },
            Self::Judas => Card {
                cue: "Strike from behind",
                result: "2 more attack dice. No Block or Parry",
                rule: "You roll 2 more dice against a foe you strike from behind.",
                price: "You cannot Block or Parry. You can still Dodge.",
            },
            Self::Sworn => Card {
                cue: "The first foe you attack",
                result: "2 more dice against it, 2 fewer against others",
                rule: "The first foe you attack is sworn. After that attack you roll 2 more dice \
                    against it until it falls, flees or yields. Then the next one you attack is \
                    sworn.",
                price: "While it stands you roll 2 fewer dice against everyone else.",
            },
        }
    }
    /// Takes the forbidden defences from a fighter.
    pub(in crate::gate) fn restrain(self, r: &mut Relic) {
        if self == Self::Judas {
            (r.no_parry, r.no_block) = (true, true);
        }
    }
    /// Where it can be written: on this kind of gear, found in this region.
    fn fits(self, item: Item, region: District) -> bool {
        use District::*;
        let on = |slots: &[Slot]| item.slot().is_some_and(|s| slots.contains(&s));
        match self {
            Self::Moneylender => {
                on(&[Slot::Body, Slot::Neck, Slot::Ring]) && matches!(region, Vienna | London)
            }
            Self::Candle => {
                on(&[Slot::Head, Slot::Body, Slot::Neck]) && matches!(region, London | NewYork)
            }
            Self::Muzzle => on(&[Slot::Head, Slot::Neck]) && matches!(region, Vienna | Castle),
            Self::Judas => {
                on(&[Slot::Hands, Slot::Feet]) && matches!(region, Prague | London | NewYork)
            }
            Self::Sworn => {
                on(&[Slot::Main, Slot::Body, Slot::Neck, Slot::Ring])
                    && matches!(region, Prague | Castle)
            }
        }
    }
}

impl Piece {
    /// The bargain on this copy. It follows from the mark, like everything else
    /// that is written on gear. A piece with a rule of its own never has one,
    /// nor a cursed one, nor the gear of the story.
    pub(in crate::gate) fn bargain(self) -> Option<Bargain> {
        let plain = !self.item.relic()
            && !self.item.woken()
            && !matches!(self.item, Item::Blessed | Item::Ainkurn | Item::Bracelet);
        let fine = !matches!(self.quality, Quality::Common | Quality::Fine);
        if self.edition < 2 || !plain || !fine || self.curse.is_some() {
            return None;
        }
        let seed = mix(self.mark ^ 0x2b_a26a_1ca5);
        if seed % 1000 >= SHARE {
            return None;
        }
        let fits = |b: &Bargain| b.fits(self.item, self.district);
        let open = Bargain::ALL.into_iter().filter(fits);
        let n = open.clone().count() as u64;
        open.clone().nth((mix(seed ^ 0xde_a1) % n.max(1)) as usize)
    }
}
impl Bag {
    /// The bargains on this body. A blade has to be drawn for its own.
    pub(in crate::gate) fn bargains(&self) -> impl Iterator<Item = Bargain> + '_ {
        let worn = self.pieces.0.iter().filter(|p| p.active(self, false));
        worn.filter_map(|p| p.bargain())
    }
}

/// What these remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// Bargains that were at work at some time in this fight and whose price
    /// has no number of its own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    price: Vec<Bargain>,
    /// How often the Moneylender has paid in this fight.
    #[serde(skip_serializing_if = "none")]
    loans: u8,
    /// The round of the second turn of the candle.
    #[serde(skip_serializing_if = "never")]
    candle: u32,
    /// The round of the first wound under the muzzle, the turns still to come
    /// and the round of the last one that counted.
    #[serde(skip_serializing_if = "never")]
    bitten: u32,
    #[serde(skip_serializing_if = "none")]
    left: u8,
    #[serde(skip_serializing_if = "never")]
    last: u32,
    /// The wound came in the wearer's own turn, which does not count.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    fresh: bool,
    /// The sworn foe, by its key.
    #[serde(skip_serializing_if = "Option::is_none")]
    sworn: Option<usize>,
}
fn none(n: &u8) -> bool {
    *n == 0
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.empty()
            || hero
                && self.candle <= 1
                && [self.candle, self.bitten, self.last]
                    .iter()
                    .all(|&n| n <= round)
                && (self.bitten > 0 || self.left == 0 && self.last == 0 && !self.fresh)
                && (self.last == 0 || self.last >= self.bitten)
                && self.loans <= 10
                && self.left <= 10
                && self
                    .price
                    .iter()
                    .enumerate()
                    .all(|(n, b)| !self.price[..n].contains(b))
    }
}

impl Gate {
    fn pact(&self, i: usize) -> &Memory {
        &self.units[i].condition.relics.bargains
    }
    fn pact_mut(&mut self, i: usize) -> &mut Memory {
        &mut self.units[i].condition.relics.bargains
    }
    /// This bargain is at work on this hero and gives what it promises.
    pub(in crate::gate) fn bargain(&self, i: usize, b: Bargain) -> bool {
        self.bargains_on(i).any(|x| x == b)
    }
    /// Its price counts for this hero, whether it is still worn or not.
    fn bargain_counts(&self, i: usize, b: Bargain) -> bool {
        self.bargain(i, b) || i < self.team() && self.pact(i).price.contains(&b)
    }
    /// Notes the lasting prices of what is at work on this hero, see `owe`.
    pub(super) fn note_bargains(&mut self, i: usize) {
        for b in [Bargain::Judas, Bargain::Sworn] {
            if self.bargain(i, b) && !self.pact(i).price.contains(&b) {
                self.pact_mut(i).price.push(b);
            }
        }
    }
    /// Takes from a profile the defences a bargain of this fight forbids.
    pub(super) fn unguard(&self, i: usize, r: &mut Relic) {
        if self.no_defence(i).is_some() {
            (r.no_parry, r.no_dodge, r.no_block) = (true, true, true);
        }
        for b in &self.pact(i).price {
            b.restrain(r);
        }
    }
    /// Why this hero has no defence at all now.
    pub(in crate::gate) fn no_defence(&self, i: usize) -> Option<&'static str> {
        if self.round == 0 || i >= self.team() {
            None
        } else if self.burnt_out(i) {
            Some("Both Ends of the Candle: no defence in round 2.")
        } else if !self.raging(i) {
            None
        } else {
            Some(match self.pact(i).left {
                0 => "The Red Muzzle: no defence before the next round.",
                1 => "The Red Muzzle: no defence for 1 turn.",
                _ => "The Red Muzzle: no defence for 2 turns.",
            })
        }
    }
    /// Nothing planned stays planned. True if there was something.
    fn drop_guard(&mut self, i: usize) -> bool {
        let guard = match i {
            HERO => &mut self.guard,
            _ => &mut self.turns[i - 1].guard,
        };
        let planned = std::mem::replace(guard, Defense::None) != Defense::None;
        let rules = self.rules_mut(i);
        rules.guard_step = 0;
        rules.guards.clear();
        planned
    }

    // The Moneylender.
    /// How often he still pays for the hero in control. None without him.
    fn lender(&self) -> Option<u8> {
        (self.round > 0
            && self.campaign.vitae().is_some()
            && self.bargain(HERO, Bargain::Moneylender))
        .then(|| LOANS.saturating_sub(self.pact(HERO).loans))
    }
    /// The next Potence or Celerity costs no blood.
    pub(in crate::gate) fn lent(&self) -> bool {
        self.lender().is_some_and(|n| n > 0)
    }
    /// Notes one use. The answer goes where the log names the price.
    pub(in crate::gate) fn borrow(&mut self) -> String {
        self.pact_mut(HERO).loans += 1;
        format!("The Moneylender pays. {DEBT} blood after the fight")
    }
    /// What the tooltip of Potence and Celerity says about him.
    pub(in crate::gate) fn loan_words(&self, p: Power, lines: &mut Vec<String>) {
        let Some(left) = self
            .lender()
            .filter(|_| matches!(p, Power::Potence | Power::Celerity))
        else {
            return;
        };
        if left > 0 {
            let price = format!("Costs nothing now. {DEBT} blood after the fight");
            let old = std::mem::replace(&mut lines[0], price);
            if let Some((_, rest)) = old.split_once("   /   ") {
                lines.push(rest.into());
            }
        }
        lines.push(format!("The Moneylender   /   {left} of {LOANS} left"));
    }
    /// How often he has paid for this hero in the fight at hand.
    pub(in crate::gate) fn loans(&self, i: usize) -> u8 {
        self.pact(i).loans
    }
    /// The fight is over and he wants his blood back.
    fn settle_debt(&mut self, i: usize) {
        let owed = DEBT * self.pact(i).loans;
        let vitae = match i {
            HERO => self.campaign.journey.vitae.as_mut(),
            _ => self
                .campaign
                .party
                .others
                .get_mut(i - 1)
                .and_then(|p| p.vitality.as_mut()),
        };
        let Some(v) = vitae.filter(|_| owed > 0 && self.units[i].alive()) else {
            return;
        };
        let blood = owed.min(v.pool);
        v.pool -= blood;
        let f = &mut self.units[i].f;
        let levels = f.health().saturating_sub(f.wounds) / f.boxes(1);
        let wounds = ((owed - blood) / PER_WOUND).min(levels.saturating_sub(1));
        f.injure(Damage::Lethal, f.boxes(wounds));
        let hurt = format!("{wounds} {}", if wounds == 1 { "wound" } else { "wounds" });
        let line = match (blood, wounds) {
            (0, 0) => "Nothing left to take after the fight.".into(),
            (_, 0) => format!("Paid after the fight: {blood} blood."),
            (0, _) => format!("Paid after the fight: {hurt}."),
            _ => format!("Paid after the fight: {blood} blood and {hurt}."),
        };
        self.bargain_log(i, Bargain::Moneylender, None, line);
    }

    // Both Ends of the Candle.
    /// The round of the second turn. The one after it has none.
    pub(in crate::gate) fn candle_burns(&self, i: usize) -> bool {
        i < self.team() && self.pact(i).candle > 0 && self.pact(i).candle == self.round
    }
    /// The round after the second turn, without a turn and without a defence.
    pub(in crate::gate) fn burnt_out(&self, i: usize) -> bool {
        i < self.team() && self.pact(i).candle > 0 && self.round == self.pact(i).candle + 1
    }
    /// The turn under way is the second one of this hero.
    pub(in crate::gate) fn second_turn(&self, i: usize) -> bool {
        self.candle_burns(i)
            && self.turn < self.order.len()
            && self.current() == i
            && !self.units[i].condition.powers.late
    }
    /// Somebody has a turn after this one, a foe that joined late.
    fn more_to_come(&self) -> bool {
        self.order
            .iter()
            .skip(self.turn + 1)
            .any(|&i| self.units[i].alive() && !self.units[i].acted)
    }
    /// Everybody has acted in round 1. The first wearer in the line who can do
    /// something with it gets a second turn there, once in a fight.
    pub(in crate::gate) fn light_candle(&mut self) -> bool {
        let team = self.team();
        if self.round != 1
            || (0..team).any(|i| self.pact(i).candle > 0)
            || !self.units[team..].iter().any(|u| u.engaged && u.alive())
        {
            return false;
        }
        let wearers = self
            .order
            .iter()
            .copied()
            .filter(|&i| self.bargain(i, Bargain::Candle))
            .collect::<Vec<_>>();
        let Some(&first) = wearers.first() else {
            return false;
        };
        let ready = |&i: &usize| self.units[i].condition.dazed < self.round && !self.helpless(i);
        let Some(who) = wearers.into_iter().find(ready) else {
            let line = if self.helpless(first) {
                "No second turn while held. Nothing is owed for it."
            } else {
                "No second turn after that blow. Nothing is owed for it."
            };
            self.bargain_log(first, Bargain::Candle, None, line.into());
            return false;
        };
        self.turn = self.order.iter().rposition(|&i| i == who).unwrap_or(0);
        self.drop_guard(who);
        let rules = self.rules_mut(who);
        rules.first = 0;
        rules.shots = 0;
        let round = self.round;
        let u = &mut self.units[who];
        u.acted = false;
        u.condition.moved = 0.;
        self.pact_mut(who).candle = round;
        let line = "A second turn. None in round 2.";
        self.bargain_log(who, Bargain::Candle, None, line.into());
        true
    }

    // The Red Muzzle.
    /// Its turns are not over yet. The last one lasts to the end of its round.
    fn raging(&self, i: usize) -> bool {
        let m = self.pact(i);
        m.left > 0 || m.last > 0 && m.last == self.round
    }
    /// In how many rounds, this one included, the muzzle still takes every
    /// defence. This round counts beside the turns to come once the hero's
    /// turn in it is over, or when the wound came in the middle of it.
    pub(in crate::gate) fn rage_rounds(&self, i: usize) -> u8 {
        if i >= self.team() || !self.raging(i) {
            return 0;
        }
        let m = self.pact(i);
        let over = m.fresh || m.last == self.round || self.units[i].acted;
        m.left + u8::from(over)
    }
    /// Wounds cost this hero no dice.
    pub(in crate::gate) fn numb(&self, i: usize) -> bool {
        i < self.team() && self.raging(i) && self.bargain(i, Bargain::Muzzle)
    }
    /// The next wound of this hero is the first one under the muzzle.
    fn may_snap(&self, i: usize) -> bool {
        self.round > 0
            && i < self.team()
            && self.pact(i).bitten == 0
            && self.bargain(i, Bargain::Muzzle)
    }
    /// This body lost so much health.
    pub(in crate::gate) fn set_off(&mut self, i: usize, lost: u8) {
        if lost == 0 || !self.may_snap(i) {
            return;
        }
        let fresh = self.turn < self.order.len() && self.current() == i;
        let round = self.round;
        let m = self.pact_mut(i);
        (m.bitten, m.left, m.fresh) = (round, RAGE, fresh);
        let mut line =
            format!("The first wound. {MUZZLE} more attack dice and no defence for {RAGE} turns.");
        if self.drop_guard(i) {
            line.push_str(" The planned defence is gone.");
        }
        self.bargain_log(i, Bargain::Muzzle, None, line);
    }

    // Sworn Enemy.
    /// The sworn foe of this hero, as long as it stands and fights.
    pub(in crate::gate) fn sworn(&self, i: usize) -> Option<usize> {
        let key = self.pact(i).sworn?;
        (self.team()..self.units.len()).find(|&n| {
            let u = &self.units[n];
            u.key == key && u.alive() && u.engaged
        })
    }
    /// A hero has attacked somebody.
    fn swear(&mut self, who: usize, to: usize) {
        let foe = to >= self.team()
            && self.round > 0
            && self.units.get(to).is_some_and(|u| u.alive() && u.engaged);
        if who >= self.team()
            || !foe
            || !self.bargain_counts(who, Bargain::Sworn)
            || self.sworn(who).is_some()
        {
            return;
        }
        self.note_bargains(who);
        self.pact_mut(who).sworn = Some(self.units[to].key);
        let less = OTHERS.unsigned_abs();
        let name = self.units[to].name();
        let line = if self.bargain(who, Bargain::Sworn) {
            format!("{name} is sworn. {SWORN} more dice against it, {less} fewer against others.")
        } else {
            format!("{name} is sworn. {less} fewer dice against others.")
        };
        self.bargain_log(who, Bargain::Sworn, Some(to), line);
    }
    /// Its price alone leaves the hero in control without a die for this foe.
    fn forsworn(&self, kind: Attack, to: usize) -> Option<&'static str> {
        if !(self.team()..self.units.len()).contains(&to)
            || kind == Attack::Crush
            || self.sworn(HERO).is_none_or(|foe| foe == to)
        {
            return None;
        }
        let mut f = self.attack_profile(kind, to);
        if f.attack_pool(kind) > 0 {
            return None;
        }
        let less = OTHERS.unsigned_abs();
        f.mods.attack_penalty = f.mods.attack_penalty.saturating_sub(less);
        (f.attack_pool(kind) > 0)
            .then_some("Sworn Enemy: 2 fewer dice leave you none for this foe.")
    }
}
