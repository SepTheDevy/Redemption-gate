//! What an enemy could do next, and what each choice is worth to it. Worth is
//! a share of its target's health, with side effects priced in the same unit.
//! Enemies read the numbers the game shows the player and nothing else.
use super::*;
use choice::{Ask, Pick, Why};
use odds::{blow, chance};

/// An attack on the table, its worth and the best thing to say for it.
type Rated = (Attack, f32, Why);
/// A hero, the worth of going for them, the reason if they win or lose, and
/// whether this turn is enough to get at them.
pub(super) type Quarry = (usize, f32, Why, Why, bool);
/// Rounds from the end of one hold to the next.
const PAUSE: u32 = 3;

/// Drop the poor options and weigh the rest. `temper` is how close to the
/// best an option has to come.
pub(super) fn weights(worth: &[f32], temper: f32) -> Vec<u32> {
    let best = worth.iter().copied().fold(0., f32::max);
    worth
        .iter()
        .map(|&w| {
            if w > 0. && w >= best * temper {
                ((w / best).powi(2) * 1000.) as u32
            } else {
                0
            }
        })
        .collect()
}

/// The same pick from a number drawn earlier, so a marker and the turn agree.
pub(super) fn by_whim(whim: u16, weights: &[u32]) -> Option<usize> {
    let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
    let mut left = total * u64::from(whim.min(999)) / 1000;
    weights.iter().position(|&w| {
        let here = left < u64::from(w);
        left = left.saturating_sub(w.into());
        here
    })
}

impl Unit {
    /// Beasts are erratic. Elders and trained fighters stay close to the
    /// best move.
    pub(super) fn temper(&self) -> f32 {
        if self.kind == Kind::Ahzra || self.unyielding() {
            0.85
        } else if matches!(self.f.weapon, Weapon::Bite | Weapon::Talons | Weapon::Feral) {
            0.5
        } else {
            0.7
        }
    }
}

impl Gate {
    /// A hero who just lost a turn gets the next one. Nobody is brought down
    /// twice running.
    pub(super) fn reeling(&self, i: usize) -> bool {
        let c = &self.units[i].condition;
        let lost = c.floored.max(c.dazed).max(c.denied);
        c.prone || lost > 0 && lost + 1 >= self.round || i == HERO && self.rules.grip.is_some()
    }

    /// Cover a hero has against this enemy's shots.
    fn hidden(&self, who: usize, to: usize) -> u8 {
        self.lane(who, to).map_or(0, |l| l.foe.min(3))
    }

    /// How far each place is to walk from here. Infinite without a way.
    fn walks(&self, from: Pos) -> impl Fn(Pos) -> f32 + '_ {
        let tree = (!self.map.faces.is_empty()).then(|| self.map.tree(from));
        move |to| match &tree {
            Some(tree) => self
                .map
                .route(tree, from, to)
                .map_or(f32::INFINITY, |r| nav::length(from, &r)),
            None => distance(from, to),
        }
    }

    /// The defense to expect from a hero who still has one.
    fn likely_guard(&self, who: usize, to: usize, k: Attack, a: Fighter) -> Option<(u8, u8)> {
        let u = &self.units[to];
        if u.acted
            || u.condition.prone
            || u.condition.dazed == self.round
            || self.rules.enemy_ambush == Some((who, true))
        {
            return None;
        }
        [Defense::Parry(0), Defense::Block(0), Defense::Dodge(0)]
            .into_iter()
            .filter_map(|d| {
                let f = self.defending(who, to, d);
                f.can_defend(d, k, a)
                    .then(|| (f.defense_pool(d), f.defense_difficulty(d, k)))
            })
            .max_by_key(|&(n, d)| u16::from(n) * u16::from(11 - d.clamp(2, 10)))
            .filter(|g| g.0 > 0)
    }

    /// What a blow should cost its target, in shares of the health it has
    /// left, and the best reason for it.
    pub(super) fn worth(&self, who: usize, to: usize, k: Attack) -> (f32, Why) {
        let mut a = self.offense(who, k, to);
        let metres = self.range(who.max(to)) / METRE;
        if k.ranged() && k.fire().is_none() && k.range_penalty(a.weapon, metres).is_none() {
            // Too far for now. It walks into easy range first.
            a.mods.difficulty = a.mods.difficulty.saturating_sub(3);
        }
        let mut v = self.defending(who, to, Defense::None);
        if k.ranged() {
            v.mods.cover = v.mods.cover.max(self.hidden(who, to));
        }
        let open = blow(a, v, k, None);
        let b = match self.likely_guard(who, to, k, a) {
            Some(g) => open.even(blow(a, v, k, Some(g))),
            None => open,
        };
        let left = f32::from(v.health().saturating_sub(v.wounds).max(1));
        let mut worth = b.harm / left + 0.8 * b.kill;
        if !self.reeling(to) {
            worth += 0.4 * b.daze;
        }
        let falls = |i: usize| {
            let f = self.profile(i);
            1. - chance(f.active(f.athletics), 6)
        };
        let tips = |i: usize| {
            let f = self.profile(i);
            (1. - chance(f.active(f.athletics), 7)) * falls(i)
        };
        let c = &self.units[to].condition;
        let wound = b.harm.min(1.);
        let mut why = if b.kill >= 0.3 {
            Why::Finishes
        } else {
            Why::Odds
        };
        match k {
            Attack::Sweep => {
                worth += 0.35 * b.hit * falls(to);
                why = Why::Topples;
            }
            Attack::Tackle => {
                worth += 0.35 * b.hit * (tips(to) - 0.7 * tips(who));
                why = Why::Topples;
            }
            Attack::Clinch => {
                // The victim may well break free before the crush.
                let crush = blow(a, v, Attack::Crush, None).harm / left;
                worth += b.hit * (0.04 + 0.5 * crush);
                why = Why::Grabs;
            }
            // Three wounds through the heart end it.
            Attack::Stake | Attack::StakeBolt => worth += 0.8 * (b.deep - b.kill).max(0.),
            Attack::Grenade => worth *= self.blast(who, to),
            _ => match k.aimed() {
                Some((_, Location::Leg, _)) if c.crippled == 0 => {
                    worth += 0.08 * wound;
                    why = Why::Lames;
                }
                Some((_, Location::Arm, _)) if c.arm == 0 => {
                    worth += 0.1 * wound;
                    why = Why::Weakens;
                }
                Some((_, Location::Head, _))
                    if k.armor_rating(v) < Attack::Strike.armor_rating(v) =>
                {
                    why = Why::Gap;
                }
                _ => {}
            },
        }
        (worth.max(0.), why)
    }

    /// A burst reaches two metres and spares nobody.
    fn blast(&self, who: usize, to: usize) -> f32 {
        let at = self.units[to].at;
        let near = |i: &usize| {
            let u = &self.units[*i];
            *i != to && u.alive() && distance(u.at, at) < 2. * METRE
        };
        let heroes = (0..self.team()).filter(near).count();
        let own = (self.team()..self.units.len())
            .filter(|&i| i == who || self.units[i].engaged)
            .filter(near)
            .count();
        (1. + 0.6 * heroes as f32) * 0.4_f32.powi(own as i32)
    }

    /// The moves this body and weapon know besides its plain attack.
    fn repertoire(&self, i: usize) -> Vec<Attack> {
        use Attack::*;
        let u = &self.units[i];
        let arm = Attack::called(Delivery::Melee, Location::Arm, false);
        let mut list = match u.attack_weapon() {
            Weapon::Bite => vec![Limb],
            Weapon::Talons | Weapon::Feral => vec![Head, Limb, arm],
            Weapon::Unarmed => vec![Head, Kick, Sweep],
            Weapon::Crossbow | Weapon::Longbow => vec![Kick],
            Weapon::Staff | Weapon::Spear => vec![Sweep, Head, Limb],
            Weapon::Sword | Weapon::Dagger => vec![Head, Limb, arm],
            _ => vec![Great, Head, Limb],
        };
        if u.f.strength >= 3 && u.attack_weapon().natural() {
            list.push(Tackle);
        }
        list
    }

    /// The shots a loaded gun or a bow allows: body, head or legs, or a burst.
    pub(super) fn shots(&self, who: usize) -> Vec<Attack> {
        let zones = |v| [Location::Head, Location::Leg].map(|z| Attack::called(v, z, false));
        let u = &self.units[who];
        if let Some(a) = self.ammo(who).filter(|_| !u.condition.disarmed) {
            // An odd round asks for a burst, where the gun has one.
            let (Some(burst), one) = (a.next(1), a.gun.shot(FireMode::Single)) else {
                return Vec::new();
            };
            let mut list = vec![one];
            if let Attack::Called(v, ..) = one {
                list.extend(zones(v));
            }
            if burst != one {
                list.push(burst);
            }
            list.retain(|k| k.legal_fire());
            return list;
        }
        if matches!(self.signature(who), Some((Attack::Shot, Ok(_)))) && !u.f.weapon.natural() {
            return zones(Delivery::Bow).into();
        }
        Vec::new()
    }

    /// Whether it has a shot or a throw for a target this far away.
    pub(super) fn can_shoot(&self, who: usize) -> bool {
        let special = match self.signature(who) {
            Some((k, Ok(_))) => Some(k),
            _ => None,
        };
        let (weapon, metres) = (self.units[who].attack_weapon(), self.range(who) / METRE);
        self.shots(who)
            .into_iter()
            .chain(special)
            .any(|k| k.ranged() && k.range_penalty(weapon, metres).is_some())
    }

    /// Whether the hero in control holds a gun or a bow on this spot. An
    /// enemy sees the weapon and never whether it is loaded.
    pub(super) fn under_aim(&self, at: Pos) -> bool {
        let (k, hero) = (self.primary(), self.hero());
        (k.fire().is_some() || k.bow())
            && k.range_penalty(hero.attack_weapon(), distance(at, hero.at) / METRE) == Some(0)
    }

    /// A grapple, a serpent tongue or wolf claws leave no choice.
    fn attack_is_fixed(&self, who: usize) -> bool {
        let p = self.units[who].hostile();
        self.rules.grip.is_some_and(|g| g.foe == who && g.clinch)
            || p.active(discipline::Gift::Maw)
            || p.raised(discipline::Gift::Shape)
    }

    /// Every attack that can still land this turn, best first.
    fn rate_attacks(&self, h: &Handle, who: usize, walk: bool) -> Vec<Rated> {
        let u = &self.units[who];
        let weapon = u.attack_weapon();
        let last = u
            .condition
            .settled
            .filter(|s| s.0 + 1 == self.round)
            .map(|s| s.1);
        let special = self.signature(who);
        let plain = self.plain_attack(who).0;
        // A shot at the head takes a round of shooting first and some room.
        let steady = last.is_some_and(Attack::ranged)
            && self.units[..self.team()]
                .iter()
                .all(|v| !v.alive() || distance(v.at, u.at) > 3. * METRE);
        let mut kinds = vec![plain];
        kinds.extend(self.repertoire(who));
        if let Some((k, Ok(_))) = special {
            kinds.push(k);
        }
        kinds.extend(self.shots(who));
        let mut seen = Vec::new();
        kinds.retain(|k| {
            let new = !seen.contains(k);
            seen.push(*k);
            new
        });
        // One route answers for every move: how far it still is.
        let far = if walk && self.remaining > 0.5 && !self.stays_put(who) {
            self.walks(u.at)(self.hero().at)
        } else {
            f32::INFINITY
        };
        // From the ground it can only shoot.
        let down = u.condition.prone && !self.bound(who);
        let taste = self.units[who].faction().filter(|_| !self.first_steps());
        let mut rated: Vec<Rated> = kinds
            .into_iter()
            .filter_map(|k| {
                if self.offense(who, k, HERO).attack_pool(k) == 0
                    || down && !k.ranged()
                    || matches!(k, Attack::Tackle | Attack::Sweep | Attack::Clinch)
                        && self.reeling(HERO)
                    || k.ranged() && !steady && matches!(k.aimed(), Some((_, Location::Head, _)))
                    || self.hero().wild().ignores(k, self.profile(who))
                    || !self.can_hit(h, who, HERO, k)
                        && far - k.range(weapon) * METRE > self.remaining
                {
                    return None;
                }
                let (mut worth, mut why) = self.worth(who, HERO, k);
                if k == plain && why == Why::Odds {
                    why = Why::Usual;
                }
                if let Some((s, Ok(reason))) = special
                    && s == k
                {
                    worth = worth * 1.3 + 0.05;
                    why = reason;
                }
                worth *= taste.map_or(1., |f| f.blow(k));
                // An open wound makes a walk dear.
                if self.walk_price(who) > 0. && !self.can_hit(h, who, HERO, k) {
                    worth = self.less_walk(who, worth);
                }
                let head = matches!(k.aimed(), Some((_, Location::Head, _)));
                if last == Some(k) && k != plain && (head || !k.ranged()) {
                    worth *= if k.ranged() { 0.3 } else { 0.6 };
                }
                Some((k, worth, why))
            })
            .collect();
        rated.sort_by(|a, b| b.1.total_cmp(&a.1));
        rated
    }

    /// Pick this turn's attack among those that can land, and put it on
    /// record. Without one the plain attack sets the way.
    pub(super) fn settle_attack(&mut self, h: &Handle, who: usize, walk: bool) {
        self.choices.reasons.clear();
        if self.attack_is_fixed(who) {
            // The pause before the next hold counts from the end of this one.
            if self
                .rules
                .grip
                .is_some_and(|g| g.clinch && g.foe == who && g.holder == who)
            {
                self.units[who].condition.clinched = self.round;
            }
            return;
        }
        if let Some(rows) = self.pins(h, who, walk) {
            let c = &mut self.units[who].condition;
            c.settled = Some((self.round, Attack::Hold));
            c.clinched = self.round;
            self.choices.reasons = choice::options(Pick::Attack, rows);
            return;
        }
        let special = self.signature(who);
        let rated = self.rate_attacks(h, who, walk);
        let worth: Vec<f32> = rated.iter().map(|m| m.1).collect();
        let temper = self.temper(who, 0.);
        let pick = self.wits.pick(&weights(&worth, temper));
        let Some(n) = pick else {
            self.units[who].condition.settled = None;
            return;
        };
        let (kind, _, why) = rated[n];
        self.units[who].condition.settled = Some((self.round, kind));
        if kind == Attack::Clinch {
            self.units[who].condition.clinched = self.round;
        }
        let rest = rated
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != n)
            .map(|(i, m)| (m.0, if i <= 1 { Why::Second } else { Why::Worse }));
        let mut rows: Vec<_> = std::iter::once((kind, why)).chain(rest).collect();
        if let Some((k, Err(why))) = special {
            rows.insert(rows.len().min(3), (k, why));
        }
        self.choices.reasons = choice::options(Pick::Attack, rows);
    }

    /// The attack this foe is rated by before it has a target.
    pub(super) fn likely_attack(&self, n: usize) -> Attack {
        match self.signature(n) {
            Some((Attack::Shot, Ok(_))) => Attack::Shot,
            _ => self
                .shots(n)
                .first()
                .copied()
                .unwrap_or(self.plain_attack(n).0),
        }
    }

    /// Only a witness can react to a spell. A companion who takes over
    /// the lead afterwards does not inherit the attention.
    pub(super) fn notice_caster(&mut self, witnesses: &[usize]) {
        if self.phase == Phase::Explore || self.round == 0 || !self.lavish() {
            return;
        }
        let p = self.called(HERO);
        for &i in witnesses {
            if self.under_pressure(i) && !self.commanded(i) {
                self.units[i].condition.saw_cast = Some((p, self.round));
            }
        }
    }

    /// What it is worth to go for each hero.
    pub(super) fn rate_heroes(&self, n: usize) -> Vec<Quarry> {
        let u = &self.units[n];
        let kind = self.likely_attack(n);
        let reach = kind.range(u.attack_weapon()) * METRE;
        let stride = self.walk_metres(n) * METRE;
        let walk = self.walks(u.at);
        let hunter = matches!(
            u.kind,
            Kind::Resident(
                Resident::StakeAide
                    | Resident::StakeHunter
                    | Resident::Harpoon
                    | Resident::GioStake
            )
        );
        let duty = self.duty(n);
        let hounds = self.level().hounds();
        let watched = u.condition.saw_cast.filter(|&(_, r)| {
            r.saturating_add(1) >= self.round
                && self.under_pressure(n)
                && !duty.is_some_and(|d| d.planned)
        });
        let mut rated: Vec<Quarry> = (0..self.team())
            .filter(|&i| self.units[i].alive())
            .map(|i| {
                let v = &self.units[i];
                let name = v.person.unwrap_or_default();
                let mut guard = self.defending(n, i, Defense::None);
                if kind.ranged() {
                    guard.mods.cover = guard.mods.cover.max(self.hidden(n, i));
                }
                let b = blow(self.offense(n, kind, i), guard, kind, None);
                // Shares of full health, so that nobody hounds the wounded.
                // Ruthless ones count what is left.
                let whole = v.f.health();
                let left = if hounds {
                    whole.saturating_sub(v.f.wounds)
                } else {
                    whole
                };
                let mut worth = 0.25 + b.harm / f32::from(left.max(1));
                let (mut won, mut lost) = (Why::Weakest, Why::Worse);
                if let Some(held) = self.tangled(i, n, kind) {
                    worth = self.stray_worth(n, held, kind);
                    lost = Why::Tangled;
                }
                let near = distance(u.at, v.at);
                let far = walk(v.at);
                // A wall between them is not reach.
                let open = if kind.ranged() {
                    self.lane(n, i).is_none_or(|l| l.foe < 4)
                } else {
                    far <= near + 0.5 * METRE
                };
                if kind.ranged() && !open {
                    worth *= 0.6;
                    lost = Why::NoShot;
                }
                if near <= reach && open {
                    worth *= 1.3;
                    won = Why::InReach;
                } else if far - reach > stride {
                    worth *= if far.is_finite() {
                        0.35 * ((stride + reach) / far).max(0.2)
                    } else {
                        0.02
                    };
                    won = Why::Nearest;
                    lost = Why::Farther;
                }
                if near > reach {
                    worth = self.less_walk(n, worth);
                }
                let on = self.units[self.team()..]
                    .iter()
                    .filter(|x| {
                        x.key != u.key
                            && x.alive()
                            && x.condition.quarry == Some((self.round, name))
                    })
                    .count();
                if on > 0 && hounds {
                    worth *= 1.3;
                    won = Why::Together;
                } else if on > 0 {
                    worth *= if on == 1 { 0.6 } else { 0.35 };
                    lost = Why::Busy;
                }
                if let Some((r, _)) = u
                    .condition
                    .quarry
                    .filter(|&(r, p)| p == name && r + 1 >= self.round)
                {
                    // A boss threatens everybody and hounds nobody.
                    if r < self.round && u.boss().is_some() && !u.trudges() && !hounds {
                        worth *= 0.4;
                        lost = Why::Spared;
                    } else {
                        worth *= 1.25;
                        won = Why::Foe;
                    }
                }
                if u.condition.grudge == Some(name) {
                    worth *= if u.trudges() { 9. } else { 1.3 };
                    won = Why::Grudge;
                }
                if hunter && v.f.vampire {
                    worth *= 1.5;
                    won = Why::Prey;
                }
                if let Some(d) = duty.filter(|d| d.hero == Some(name)) {
                    worth *= if d.planned { 4. } else { 2. };
                    if d.planned {
                        won = Why::Planned;
                    }
                }
                if self.cruel(n) && v.f.wound_level() >= 4 {
                    // Never without the warning of `Gate::hunted`. A target
                    // is only picked for a duty that has none yet, before
                    // anybody moves.
                    let told = duty.filter(|d| d.hero.is_none_or(|p| p == name));
                    match told.map(|d| d.job) {
                        Some(pack::Job::Strike) => {
                            worth *= 1.5;
                            won = Why::Cruel;
                        }
                        Some(pack::Job::Pin | pack::Job::Block) => (),
                        _ => {
                            worth *= 0.05;
                            lost = Why::Merciful;
                        }
                    }
                }
                if self.spared(i) {
                    worth *= 0.02;
                    lost = Why::Merciful;
                }
                if let Some((factor, why)) = self.mark(n, i) {
                    worth *= factor;
                    *if factor > 1. { &mut won } else { &mut lost } = why;
                }
                let sheltered = v.wild().shelter.is_some() || v.thought().shelter();
                if sheltered {
                    worth *= 0.01;
                    lost = Why::Sheltered;
                }
                let comes = !sheltered
                    && if kind.ranged() {
                        open && kind
                            .range_penalty(u.attack_weapon(), near / METRE)
                            .is_some()
                    } else {
                        far - reach <= stride
                    };
                if comes
                    && open
                    && watched.is_some_and(|(p, _)| p == name)
                    && !self.reeling(i)
                    && self.tangled(i, n, kind).is_none()
                {
                    worth *= 1.8;
                    won = Why::Sorcery;
                }
                (i, worth, won, lost, comes)
            })
            .collect();
        self.behind(n, &mut rated);
        self.spread(n, &mut rated);
        self.lure(n, &mut rated);
        rated
    }

    /// Choose whom to go for among several heroes.
    pub(super) fn pick_quarry(&mut self, n: usize) {
        let mut rated = self.rate_heroes(n);
        if rated.is_empty() {
            return;
        }
        self.units[n].condition.open = rated.iter().filter(|x| x.4).count() >= 2;
        let worth: Vec<f32> = rated.iter().map(|x| x.1).collect();
        let temper = self.temper(n, 0.);
        let won = self.wits.pick(&weights(&worth, temper)).unwrap_or(0);
        let best = rated.remove(won);
        rated.sort_by(|a, b| b.1.total_cmp(&a.1));
        let name = |i: usize| self.units[i].person.unwrap_or_default();
        let why = match rated.first() {
            None => Why::Only,
            Some(next) if next.1 > best.1 && best.2 == Why::Weakest => Why::Second,
            _ => best.2,
        };
        let rows: Vec<_> = std::iter::once((name(best.0), why))
            .chain(rated.iter().map(|x| (name(x.0), x.3)))
            .collect();
        self.units[n].condition.quarry = Some((self.round, rows[0].0));
        self.take_control(best.0);
        self.chose(n, Ask::Target, choice::options(Pick::Hero, rows));
        self.stand_in_way(n);
    }

    /// A signature move, and what speaks for it or against it.
    pub(super) fn signature(&self, i: usize) -> Option<(Attack, Result<Why, Why>)> {
        use Attack::*;
        use Resident::*;
        let u = &self.units[i];
        let once = if self.campaign.level().spent.contains(&u.key) {
            Err(Why::Used)
        } else {
            Ok(Why::Unspent)
        };
        let floor = if self.reeling(HERO) {
            Err(Why::Reeling)
        } else {
            Ok(Why::Rhythm)
        };
        // Nobody opens with a hold, and the last one has to be a while ago.
        let last = u.condition.clinched;
        let again = last > 0 && self.round < last.saturating_add(PAUSE);
        let clinch = if self.rules.grip.is_some() {
            Err(Why::Held)
        } else if again || self.round < 2 {
            Err(Why::Unready)
        } else {
            floor
        };
        let special = match u.kind {
            Kind::Resident(StakeAide | StakeHunter) if self.hero().f.vampire => {
                (Stake, Ok(Why::Vampire))
            }
            Kind::Resident(StakeAide | StakeHunter) => (Stake, Err(Why::Mortal)),
            Kind::Resident(HolyAide) => (Vial, once),
            Kind::Resident(Grenadier | SewerLauncher | GioRocket)
                if once.is_ok() && self.range(i) < 2. * METRE =>
            {
                (Grenade, Err(Why::TooClose))
            }
            Kind::Resident(Grenadier | SewerLauncher | GioRocket) => (Grenade, once),
            Kind::Resident(Harpoon | GioStake) => (StakeBolt, once),
            Kind::Resident(Incinerator | SerpentFire | VenFire) => (Jet, once),
            Kind::Resident(Ardan | Magus | Vaclav | Vozhd) => (Clinch, clinch),
            Kind::Resident(Stalker) | Kind::Captain => (Tackle, floor),
            Kind::Resident(BoneBow | WatchBow | BowGhoul) if self.range(i) > 80. => {
                (Shot, Ok(Why::Room))
            }
            Kind::Resident(BoneBow | WatchBow | BowGhoul) => (Shot, Err(Why::TooClose)),
            Kind::Resident(RedKnight | BlackKnight) | Kind::WarGhoul => (Great, Ok(Why::Rhythm)),
            Kind::Resident(Mercurio) => (Sweep, floor),
            Kind::Ahzra if u.condition.bite == self.round => (Bite, Ok(Why::Bites)),
            Kind::Ahzra => (Clinch, clinch),
            _ => return None,
        };
        // Without its weapon a foe keeps the moves that need only a body.
        // The Grenadier throws by hand.
        let hands = match special.0 {
            Stake | StakeBolt | Jet | Shot | Great => false,
            Grenade => u.kind == Kind::Resident(Grenadier),
            _ => true,
        };
        (hands || !u.condition.disarmed).then_some(special)
    }

    /// The attack it falls back on.
    pub(super) fn plain_attack(&self, i: usize) -> (Attack, Why) {
        use Attack::*;
        use Resident::*;
        match self.units[i].kind {
            _ if self.units[i].condition.disarmed => (Punch, Why::Bare),
            Kind::Resident(
                LeopoldAide | LeopoldGuard | Incinerator | SerpentFire | VenFire | VenShot
                | VenPistol | ModernOrsi | Harpoon | Grenadier | SewerLauncher | SewerGun
                | GioStake | GioRocket | GioRifle | GioAuto | GioRevolver | SerpentGun | Cultist
                | HolyAide | BoneBow | WatchBow | BowGhoul,
            ) => (Punch, Why::Bare),
            Kind::Resident(
                Ardan | Apprentice | Magus | Sorcerer | Virstania | Etrius | Regent | Whisper
                | Stalker | Maqqabah,
            ) => (Punch, Why::Usual),
            _ => (Strike, Why::Usual),
        }
    }
}

#[cfg(test)]
mod tests;
