//! Gear that makes a blow count for more: Boar signet, Surgeon's grip, Pilgrim's
//! cord, the warhammer, the greatsword, the war scythe, the halberd and the shotguns.
use super::*;
use boss::Toll;
use choice::{Act, Why};
use tactics::Plan;
use vtm_game::rpg::dark_ages::Damage;

#[cfg(test)]
mod tests;

/// How far off a foe has to be when the turn begins, for the Boar signet.
const RUN_UP: f32 = 4.;
/// Less than this is no walk.
const WALK: f32 = 1.;
/// How close to an ally a walk has to end, for the Pilgrim's cord.
const BESIDE: f32 = 1.5;
/// How far a halberd reaches in the hands of a hero.
const POLE: f32 = 3.;
/// Up to here a shotgun drives a foe back, and how far.
const CLOSE: f32 = 3.;
const DRIVEN: f32 = 2.;
/// Distances are walked in small steps.
const SLACK: f32 = 0.01;

/// The rules of these.
pub(super) struct Blows;
impl Part for Blows {
    /// A torn wound stays open until the end of the next round.
    fn round(&self, g: &mut Gate) {
        let round = g.round;
        for u in &mut g.units {
            let m = &mut u.condition.relics.blows;
            m.cut = m.cut.take().filter(|&(n, _)| round <= n + 1);
            m.far.clear();
        }
    }
    fn order(&self, g: &mut Gate) {
        let all = g.order.iter().copied();
        let late: Vec<usize> = all.filter(|&i| g.comes_late(i)).collect();
        for i in late {
            g.go_last(i);
        }
    }
    fn begins(&self, g: &mut Gate, who: usize) {
        if who >= g.team() {
            return;
        }
        let at = g.units[who].at;
        let far = if g.round > 0 && g.relic(who, Item::Boar) {
            (g.team()..g.units.len())
                .filter(|&i| {
                    let u = &g.units[i];
                    u.alive() && distance(at, u.at) >= RUN_UP * METRE
                })
                .collect()
        } else {
            Vec::new()
        };
        g.units[who].condition.relics.blows.far = far;
    }
    fn walked(&self, g: &mut Gate, h: &Handle, who: usize, metres: f32) -> bool {
        if who < g.team() {
            g.free_friends(h, who);
            return false;
        }
        metres >= WALK - SLACK && g.tear(h, who)
    }
    fn settled(&self, g: &mut Gate, h: &Handle, b: &Blow) {
        if b.who >= g.team() {
            return;
        }
        let walked = g.units[b.who].condition.moved > 0.;
        let ran = strikes(b.kind) && walked && g.run_up(b.who, b.to);
        // Only the first blow has the run behind it, whatever becomes of it.
        if strikes(b.kind) {
            g.units[b.who].condition.relics.blows.far.clear();
        }
        if b.to < g.team() || b.s.counter || b.s.lost == 0 {
            return;
        }
        if b.killed {
            g.swing_on(h, b);
            return;
        }
        if !b.stays || !g.units[b.to].alive() {
            return;
        }
        if g.cuts(b.who, b.kind)
            && let Some(p) = g.units[b.who].person
        {
            g.units[b.to].condition.relics.blows.cut = Some((g.round, p));
        }
        let down = b.fell || g.units[b.to].condition.grounded(g.round);
        if !down && g.trips(b.who, b.to, b.kind) {
            g.floor_by(b.who, Item::Scythe, b.to);
        } else if !down && ran {
            g.units[b.who].condition.relics.blows.charged = g.round;
            g.floor_by(b.who, Item::Boar, b.to);
        }
        if g.hammers(b.who, b.to, b.kind) {
            g.slow_down(b.who, b.to);
        }
        if b.away <= CLOSE
            && let Some(gun) = g.blasts(b.who, b.to, b.kind)
        {
            g.drive_back(h, b.who, b.to, gun);
        }
    }
    /// Behind somebody whom a hammer put at the end there is no later place.
    fn refuses(&self, g: &Gate, p: Plan, _to: Option<usize>) -> Option<&'static str> {
        let mut left = g.still_to_come().peekable();
        (p == Plan::Delay && left.peek().is_some() && left.all(|i| g.went_last(i)))
            .then_some("Whoever is still to come acts last this round.")
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        if p == Plan::Delay {
            let late = g.still_to_come().filter(|&i| g.comes_late(i));
            out.extend(late.map(|i| format!("Warhammer: {} still acts after you.", g.log_name(i))));
            return;
        }
        let Plan::Single(k) = p else { return };
        let Some(to) = to.filter(|&i| i >= g.team() && i < g.units.len()) else {
            return;
        };
        let u = &g.units[to];
        // The wounds of somebody who rose in this round close again.
        if !u.alive() || u.risen(g.round) {
            return;
        }
        if g.cuts(HERO, k) {
            out.push("Surgeon's grip: a wound costs it 1 health when it next walks.".into());
        }
        let down = u.condition.grounded(g.round);
        if !down && g.trips(HERO, to, k) {
            out.push("War scythe: a wound also knocks it down.".into());
        } else if !down && g.charges(to, k) {
            out.push(
                if g.planning() {
                    "Boar signet: the first blow also knocks it down if it wounds."
                } else {
                    "Boar signet: a wound also knocks it down."
                }
                .into(),
            );
        }
        if g.hammers(HERO, to, k) && u.condition.dazed <= g.round {
            out.push("Warhammer: a wound makes it act last next round.".into());
        }
        if let Some(next) = g.swing_ahead(to, k) {
            let name = g.log_name(next);
            out.push(format!("Greatsword: spare damage goes on into {name}."));
        }
        if let Some(gun) = g.blasts(HERO, to, k).filter(|_| g.point_blank(to)) {
            out.push(format!("{}: a wound drives it up to 2 m back.", gun.name()));
        }
    }
}

/// A close blow that does damage, with a weapon or with bare hands. Holds and
/// bites are none.
fn strikes(kind: Attack) -> bool {
    use Attack::*;
    !kind.ranged() && !matches!(kind, Clinch | Hold | Crush | Bite | Feed(_) | Disarm)
}
/// Aimed at a place on the body, or at a gap in the armour. Gunshots do not
/// count.
fn called(kind: Attack) -> bool {
    kind.aimed().is_some_and(|(how, zone, gap)| {
        !matches!(how, Delivery::Bullet(_)) && (gap || zone != Location::Body)
    })
}
/// The shotgun that fires this.
fn shotgun(kind: Attack) -> Option<Item> {
    kind.fire()
        .map(|f| f.gun.item())
        .filter(|i| matches!(i, Item::Shotgun | Item::AutoShotgun))
}

/// What these remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// On a hero with the Boar signet: the foes that were far off when his turn
    /// began, those included that had not noticed him yet. His first close blow
    /// empties it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    far: Vec<usize>,
    /// The last round in which the signet brought somebody down.
    #[serde(skip_serializing_if = "never")]
    charged: u32,
    /// The allies whom the cord has freed in this fight.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    freed: Vec<Person>,
    /// On a foe: the round of a wound that tears when it walks, and whose it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<(u32, Person)>,
    /// On a foe: the last round in which a hammer slowed it.
    #[serde(skip_serializing_if = "never")]
    slowed: u32,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        let twice = |(n, p): (usize, &Person)| self.freed[..n].contains(p);
        if hero {
            self.cut.is_none()
                && self.slowed == 0
                && self.charged <= round
                && self.far.is_sorted_by(|a, b| a < b)
                && !self.freed.iter().enumerate().any(twice)
        } else {
            self.far.is_empty()
                && self.freed.is_empty()
                && self.charged == 0
                && self.slowed <= round
                && self
                    .cut
                    .is_none_or(|(n, _)| (1..=round).contains(&n) && round <= n + 1)
        }
    }
    /// A torn wound may have killed it. The mark stays on the body.
    pub(in crate::gate) fn bled(&self) -> bool {
        self.cut.is_some()
    }
    /// He stands again without a wound.
    pub(in crate::gate) fn mend(&mut self) {
        self.cut = None;
    }
}

impl Gate {
    /// How far this attack goes in these hands, in metres. Everything that has
    /// to do with the reach of somebody asks here or in `range_cost`.
    pub(in crate::gate) fn attack_range(&self, who: usize, kind: Attack, weapon: Weapon) -> f32 {
        if self.by_pole(who, kind, weapon) {
            POLE
        } else {
            kind.range(weapon)
        }
    }
    /// What this distance adds to the difficulty. `None` is out of reach.
    pub(in crate::gate) fn range_cost(
        &self,
        who: usize,
        kind: Attack,
        weapon: Weapon,
        metres: f32,
    ) -> Option<u8> {
        if self.by_pole(who, kind, weapon) {
            (metres <= POLE).then_some(0)
        } else {
            kind.range_penalty(weapon, metres)
        }
    }
    /// A hero makes use of the whole length of a halberd, a sweep included. A
    /// foe does not, and nobody holds or kicks with it.
    fn by_pole(&self, who: usize, kind: Attack, weapon: Weapon) -> bool {
        who < self.team()
            && weapon == Weapon::Halberd
            && !kind.ranged()
            && (kind == Attack::Sweep || kind != Attack::Stake && !kind.unarmed(weapon))
    }

    /// Whoever has yet to act in this round, in their order.
    fn still_to_come(&self) -> impl Iterator<Item = usize> + '_ {
        let left = self.order.iter().skip(self.turn + 1).copied();
        left.filter(|&i| self.units[i].alive() && !self.units[i].acted)
    }
    /// A hammer struck this one in the last round.
    fn comes_late(&self, i: usize) -> bool {
        let slowed = self.units[i].condition.relics.blows.slowed;
        slowed > 0 && slowed + 1 == self.round
    }
    /// How long a hammer makes this one act last.
    pub(in crate::gate) fn slowed(&self, i: usize) -> Option<Lasts> {
        let struck = self.units[i].condition.relics.blows.slowed;
        Lasts::span(self.comes_late(i), struck > 0 && struck == self.round)
    }
    /// The weapon with this rule is the one he strikes with. It is not torn from
    /// his hand or grown over.
    pub(super) fn wields(&self, who: usize, item: Item, weapon: Weapon) -> bool {
        self.relic(who, item) && self.units[who].attack_weapon() == weapon
    }
    /// Boar signet: this foe was far off when the turn began, and nothing was
    /// struck since.
    fn run_up(&self, who: usize, to: usize) -> bool {
        let m = &self.units[who].condition.relics.blows;
        self.round > 0
            && m.charged != self.round
            && m.far.contains(&to)
            && self.relic(who, Item::Boar)
    }
    /// The same for a blow that the hero in control has yet to strike. A blow
    /// of his that waits for the end of a tie was the first.
    fn charges(&self, to: usize, k: Attack) -> bool {
        let reach = self.attack_range(HERO, k, self.hero().attack_weapon()) * METRE;
        self.phase == Phase::Player
            && strikes(k)
            && self.run_up(HERO, to)
            && (self.hero().condition.moved > 0. || self.walk_ahead(to, reach) > 0.)
            && !self
                .rules
                .effects
                .iter()
                .any(|e| e.who == HERO && strikes(e.kind))
    }
    /// He puts several blows together, and only one of them is the first.
    fn planning(&self) -> bool {
        matches!(
            self.panel,
            Panel::Planner | Panel::Targeting(_, _, targeting::Origin::Planner)
        )
    }
    /// Surgeon's grip: a wound of this blow stays open.
    fn cuts(&self, who: usize, kind: Attack) -> bool {
        called(kind) && self.relic(who, Item::FineCut)
    }
    /// War scythe: a wound of this blow takes the foe off its feet. One with a
    /// name falls only as long as it can lose a turn. What will be then nobody
    /// knows before the fight.
    fn trips(&self, who: usize, to: usize, kind: Attack) -> bool {
        matches!(kind.aimed(), Some((Delivery::Melee, Location::Leg, _)))
            && self.wields(who, Item::Scythe, Weapon::Scythe)
            && (!self.named(to) || self.round == 0 || self.may_rob(to))
    }
    /// Warhammer: a wound of this blow sends the foe to the end of the line.
    /// One with a name goes there once in a fight.
    fn hammers(&self, who: usize, to: usize, kind: Attack) -> bool {
        kind == Attack::Great
            && self.wields(who, Item::Hammer, Weapon::Hammer)
            && (!self.named(to) || self.units[to].condition.relics.blows.slowed == 0)
    }
    /// Greatsword: this blow goes on when it kills.
    fn cleaves(&self, who: usize, kind: Attack) -> bool {
        kind == Attack::Great && self.wields(who, Item::Claymore, Weapon::Greatsword)
    }
    /// Shotguns: a wound of this shot drives the foe back from close up.
    fn blasts(&self, who: usize, to: usize, kind: Attack) -> Option<Item> {
        shotgun(kind).filter(|&gun| self.relic(who, gun) && !self.named(to))
    }
    /// The foe is close enough for that and nobody holds on to it.
    fn point_blank(&self, to: usize) -> bool {
        self.round > 0
            && self.range(to) <= CLOSE * METRE
            && !self.grips().any(|g| g.foe == to && g.holder != to)
    }

    /// The levels of a blow beyond what it takes to kill.
    pub(in crate::gate) fn left_over(&self, i: usize, s: &Strike) -> u8 {
        let u = &self.units[i];
        if !u.alive() || !u.ended(s, self.round) {
            return 0;
        }
        let fatal = |&n: &u8| {
            let mut f = u.f;
            f.injure(s.damage_type, n);
            !f.conscious()
        };
        (1..=s.lost).find(fatal).map_or(0, |n| s.lost - n)
    }
    /// The other foes a great blow from this place can still reach, the nearest
    /// first.
    fn in_swing(&self, who: usize, first: usize, at: Pos) -> Vec<usize> {
        let weapon = self.units[who].attack_weapon();
        let reach = self.attack_range(who, Attack::Great, weapon) * METRE;
        let away = |i: usize| distance(at, self.units[i].at);
        let mut near: Vec<usize> = self
            .standing()
            .filter(|&i| i != first && !self.units[i].unseen() && away(i) <= reach)
            .collect();
        near.sort_by(|&a, &b| away(a).total_cmp(&away(b)));
        near
    }
    /// Whom the spare damage of this blow would strike, for the forecast.
    fn swing_ahead(&self, to: usize, k: Attack) -> Option<usize> {
        if self.round == 0 || !self.cleaves(HERO, k) {
            return None;
        }
        let reach = self.attack_range(HERO, k, self.hero().attack_weapon()) * METRE;
        self.in_swing(HERO, to, self.arrival(to, reach))
            .into_iter()
            .find(|&i| !self.oath_blocks(i))
    }
    /// The blow has killed with damage to spare. The rest goes on into the next
    /// foe as a plain wound that wakes no gift, and there it ends.
    fn swing_on(&mut self, h: &Handle, b: &Blow) {
        if b.spare == 0 || !self.cleaves(b.who, b.kind) {
            return;
        }
        let near = self.in_swing(b.who, b.to, self.units[b.who].at);
        let Some(next) = near
            .into_iter()
            .find(|&i| self.can_hit(h, b.who, i, b.kind))
        else {
            return;
        };
        let name = self.log_name(next);
        let line = format!("the swing goes on into {name}.");
        self.relic_log(b.who, Item::Claymore, Some(next), line);
        let v = self.profile(next);
        let hard = b.kind.soak_difficulty(v);
        let dice = v.soak(Damage::Lethal, 0, false);
        let soak = Roll::make(dice, hard, false, &mut || self.die());
        let stopped = soak.successes + dice::sure_soak(b.kind, v);
        let mut s = Strike {
            connected: true,
            damage_type: Damage::Lethal,
            lost: b.spare.saturating_sub(stopped),
            ..Default::default()
        };
        // Nothing in the weapon goes past the armour this time.
        let plain = Fighter {
            weapon: Weapon::Unarmed,
            mods: Default::default(),
            ..self.units[b.who].f
        };
        self.record_test(
            next,
            "Soak",
            &soak,
            hard,
            dice::soak_breakdown(b.kind, plain, v, Damage::Lethal),
            &format!("{} spare damage, {} lethal.", b.spare, s.lost),
        );
        self.trace(format!(
            "{name} soaks   {}   /   {} of {} lethal",
            dice::action(&soak, hard),
            s.lost,
            b.spare
        ));
        let hit = Impact {
            who: b.who,
            to: next,
            kind: b.kind,
            defense: Defense::None,
        };
        self.guard_blow(&hit, &mut s);
        let end = aftermath::end(b.kind, Weapon::Greatsword, s.lost, false);
        self.bleed_out(h, next, s.lost, self.units[b.who].person, end);
    }
    /// A plain lethal wound outside of any attack. It says what became of it.
    fn bleed_out(
        &mut self,
        h: &Handle,
        i: usize,
        lost: u8,
        by: Option<Person>,
        end: aftermath::End,
    ) -> Toll {
        if lost == 0 {
            return Toll::None;
        }
        let u = &mut self.units[i];
        let toll = u.suffer(Damage::Lethal, lost, self.round);
        u.condition.grudge = by;
        if !u.alive() {
            u.fall = end;
        }
        self.pop = Some(Self::wound_cue(
            h,
            u,
            PopKind::Wound,
            &mut self.sound.voices,
        ));
        self.tell_toll(i, toll);
        toll
    }

    /// Takes a foe off its feet. It loses its turn if that is still to come and
    /// a relic may take it.
    fn floor_by(&mut self, who: usize, item: Item, foe: usize) {
        let due = !self.has_begun(foe);
        let name = self.log_name(foe);
        let robbed = due && self.may_rob(foe);
        let line = if due && !robbed {
            format!("{name} falls, but keeps its turn.")
        } else {
            format!("{name} falls.")
        };
        self.relic_log(who, item, Some(foe), line);
        if robbed {
            self.rob(foe, "is on the ground");
        }
        let round = self.round;
        let c = &mut self.units[foe].condition;
        c.floored = c.floored.max(round);
        c.prone = false;
    }
    /// The foe comes last in the next round, unless it loses that turn anyway.
    fn slow_down(&mut self, who: usize, foe: usize) {
        let round = self.round;
        let c = &mut self.units[foe].condition;
        if c.dazed > round || c.relics.blows.slowed == round {
            return;
        }
        c.relics.blows.slowed = round;
        let line = format!("{} acts last in the next round.", self.log_name(foe));
        self.relic_log(who, Item::Hammer, Some(foe), line);
    }
    /// A shot from close up. The foe lets go of whomever it holds and is driven
    /// away from the shooter.
    fn drive_back(&mut self, h: &Handle, who: usize, foe: usize, gun: Item) {
        let name = self.log_name(foe);
        for i in 0..self.team() {
            if self.rules_of(i).grip.is_some_and(|g| g.holder == foe) {
                self.let_go(i);
                let line = format!("{name} lets go of {}.", self.units[i].name());
                self.relic_log(who, gun, Some(foe), line);
            }
        }
        let far = self.shove(h, self.units[who].at, foe, DRIVEN);
        if far > 0. {
            let line = format!("{name} is driven back {far:.1} m.");
            self.relic_log(who, gun, Some(foe), line);
        }
    }
    /// The hold on this hero ends.
    fn let_go(&mut self, i: usize) {
        self.rules_mut(i).grip = None;
        self.units[i].condition.bite_foe = None;
    }

    /// Whose wound will tear when this foe walks. It closes as soon as he takes
    /// the gloves off.
    pub(in crate::gate) fn open_wound(&self, foe: usize) -> Option<usize> {
        let (_, by) = self.units[foe].condition.relics.blows.cut?;
        (0..self.team())
            .find(|&i| self.units[i].person == Some(by) && self.kit_bag(i).worn(Item::FineCut))
    }
    /// What walking costs this foe, as a share of the health it has left.
    pub(in crate::gate) fn walk_price(&self, foe: usize) -> f32 {
        if self.open_wound(foe).is_none() {
            return 0.;
        }
        let f = &self.units[foe].f;
        1. / f32::from(f.health().saturating_sub(f.wounds).max(1))
    }
    /// What an option is worth to this foe when it has to walk for it.
    pub(in crate::gate) fn less_walk(&self, foe: usize, worth: f32) -> f32 {
        let price = self.walk_price(foe);
        if price > 0. {
            (worth - price).max(worth * 0.1)
        } else {
            worth
        }
    }
    /// The next walk would take the last of its health. Only a foe that flees
    /// walks then.
    pub(in crate::gate) fn stays_put(&self, foe: usize) -> bool {
        let mut f = self.units[foe].f;
        f.injure(Damage::Lethal, 1);
        !f.conscious() && self.walk_price(foe) > 0.
    }
    /// This foe has walked, and a wound of Surgeon's grip opens. True if that
    /// ends its turn.
    fn tear(&mut self, h: &Handle, foe: usize) -> bool {
        let Some(by) = self.open_wound(foe) else {
            return false;
        };
        let line = format!("{} tears the wound open.", self.log_name(foe));
        self.relic_log(by, Item::FineCut, Some(foe), line);
        let end = aftermath::end(Attack::Strike, Weapon::Unarmed, 1, false);
        let toll = self.bleed_out(h, foe, 1, self.units[by].person, end);
        let dead = !self.units[foe].alive();
        // On a dead body the mark says what it died of, see `Memory::bled`.
        if !dead {
            self.units[foe].condition.relics.blows.cut = None;
        }
        self.refresh(h);
        if !dead && !matches!(toll, Toll::Rose(_, true)) {
            return false;
        }
        self.turned(foe, Act::Pinned, Why::Torn);
        self.pass_enemy();
        self.timer = 890;
        true
    }

    /// Pilgrim's cord: whoever stands beside the wearer at the end of his walk
    /// is free and on his feet.
    fn free_friends(&mut self, h: &Handle, who: usize) {
        let walked = self.units[who].condition.moved - self.rules.start.moved;
        if self.round == 0 || walked < (WALK - SLACK) * METRE || !self.relic(who, Item::Mercy) {
            return;
        }
        let at = self.units[who].at;
        for i in (0..self.team()).filter(|&i| i != who) {
            let u = &self.units[i];
            let Some(p) = u.person else { continue };
            let near = distance(at, u.at) <= BESIDE * METRE && self.map.sight(h, at, u.at);
            let done = self.units[who].condition.relics.blows.freed.contains(&p);
            if u.alive() && near && !done && self.needs_hand(i) {
                self.help_up(who, i);
                self.units[who].condition.relics.blows.freed.push(p);
            }
        }
    }
    /// Held by a foe, on the ground or off balance.
    fn needs_hand(&self, i: usize) -> bool {
        let c = &self.units[i].condition;
        self.rules_of(i).grip.is_some_and(|g| g.holder != HERO)
            || c.grounded(self.round)
            || c.stumble
            || c.still_unbalanced(self.round)
    }
    fn help_up(&mut self, who: usize, i: usize) {
        if self.rules_of(i).grip.is_some_and(|g| g.holder != HERO) {
            self.let_go(i);
        }
        let round = self.round;
        let c = &mut self.units[i].condition;
        // A fall after his turn costs the next one. There is none any more.
        if c.floored > round && c.dazed == c.floored {
            c.dazed = 0;
        }
        (c.prone, c.floored) = (false, 0);
        (c.stumble, c.unbalanced, c.unbalanced_now) = (false, 0, 0);
        let line = format!("{} is free.", self.units[i].name());
        self.relic_log(who, Item::Mercy, Some(i), line);
    }
}
