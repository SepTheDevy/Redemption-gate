//! When an enemy has had enough. Losses and wounds wear its nerve down, animals
//! shy from a torch, a leader steadies the others once, and whoever breaks
//! runs, yields or goes wild. No dice: the player can see it coming.
use super::*;
use choice::{Act, Ask, Pick, Why};
use instinct::Intent;

/// An animal feels a torch this close.
const FLAME: f32 = 2. * METRE;
/// Nobody catches a runner this far ahead.
const CLEAR: f32 = 9. * METRE;
/// Running for this many turns gets anybody away.
const LEGS: u8 = 2;

/// What an enemy does once its nerve is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Way {
    Run,
    Yield,
    /// Goes wild, once.
    Rage,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub(super) enum Mood {
    #[default]
    Confident,
    Steady,
    /// One attack die fewer, and close to breaking.
    Shaken,
    Broken,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Nerve {
    /// Settled at the start of each round.
    pub mood: Mood,
    /// Blows to its courage it has not got over yet.
    pub shock: u8,
    /// Round of the last one.
    pub last: u32,
    /// Has given up the fight since this round.
    pub broke: Option<(u32, Way)>,
    /// Went wild or was cornered, and never breaks again.
    pub spent: bool,
    /// This leader has steadied the others before.
    pub rallied: bool,
    /// Ran and came back. The next time it stays away.
    pub back: bool,
    /// Turns spent running.
    pub ran: u8,
    /// Left the fight alive.
    pub gone: Option<Way>,
    /// Lost the master whose will it fought on.
    pub adrift: bool,
    /// Rages over a dead kinsman until this round.
    pub fury: u32,
    /// Has seen a vampire use its powers.
    pub awed: bool,
    /// The player was told about this faction's weakness.
    pub told: bool,
}

impl Way {
    pub fn why(self) -> Why {
        match self {
            Self::Run => Why::Runs,
            Self::Yield => Why::Yields,
            Self::Rage => Why::Wild,
        }
    }
}

impl Nerve {
    pub const MOST: u8 = 9;

    pub fn valid(&self, conscious: bool) -> bool {
        self.shock <= Self::MOST && self.ran <= LEGS && (self.gone.is_none() || !conscious)
    }
}

impl Unit {
    /// How much this enemy bears before it breaks, and what it does then. The
    /// mindless dead, war ghouls and those who lead a chapter never break.
    fn mettle(&self) -> Option<(u8, Way)> {
        use Resident::*;
        if self.unyielding() || self.mindless() {
            return None;
        }
        let r = match self.kind {
            Kind::Rat => return Some((2, Way::Run)),
            Kind::Leader => return Some((3, Way::Run)),
            // Revenants are born and bred as servants, but they are people.
            Kind::Szlachta if self.role == Role::Revenant => return Some((3, Way::Yield)),
            Kind::Szlachta => return Some((3, Way::Rage)),
            Kind::Resident(r) => r,
            Kind::Christof | Kind::Captain | Kind::WarGhoul | Kind::Ahzra | Kind::Knight => {
                return None;
            }
        };
        Some(match r {
            Viper => (2, Way::Run),
            Wolf | Spider | SewerSpider | Alligator | Hellhound | Cultist | SerpentBlade
            | SerpentFire | SerpentGun | Grenadier | Harpoon | Cutpurse | WatchBlade
            | WatchPole | WatchBow | Apprentice | Whisper | TzimFledgling => (3, Way::Run),
            Hopper | VileHopper | BroodHopper | VenPistol | VenShot | VenPipe | VenBat | VenSaw
            | VenFire | GioRevolver | GioRifle | GioAuto | GioPipe | GioBat | GioFist | GioSaw
            | GioStake | GioRocket | LeopoldGuard | LeopoldAide | ShockAide | StakeAide
            | StakeHunter | HolyAide | Incinerator | Magus | Sorcerer | Stowaway | SewerGun
            | SewerLauncher | TzimNeonate | Stalker | Ravager | Hewer | Buried => (4, Way::Run),
            TzimElder | Warden => (5, Way::Run),
            DockSabbat => (3, Way::Rage),
            WarBeast | Sculpted => (4, Way::Rage),
            Cantor | Archivist | Curator | Adept | TeutonSword | TeutonHammer | TeutonMace
            | RevenantGuard | SwordGhoul | GreatGhoul | BowGhoul | AxeGhoul => (4, Way::Yield),
            RedKnight | BlackKnight => (5, Way::Yield),
            _ => return None,
        })
    }

    /// With nowhere to run, the living ask for mercy.
    fn pleads(&self) -> bool {
        self.speaks() && !self.f.vampire
    }
}

/// How much an enemy still bears.
impl Gate {
    /// What it bears at the level the player chose, and what it does then.
    fn bears(&self, i: usize) -> Option<(u8, Way)> {
        let (limit, way) = self.units[i].mettle()?;
        Some((self.level().resolve(limit), way))
    }

    /// What this enemy does instead of fighting, once it is free to do it.
    pub(super) fn giving_way(&self, i: usize) -> Option<Way> {
        let c = &self.units[i].condition;
        let (_, way) = c.nerve.broke?;
        (!c.prone && !self.caught(i)).then_some(way)
    }

    /// In a hero's hold. A hold of its own it can drop.
    fn caught(&self, i: usize) -> bool {
        std::iter::once(&self.rules)
            .chain(self.turns.iter().map(|t| &t.rules))
            .filter_map(|r| r.grip)
            .any(|g| g.foe == i && g.holder != i)
    }

    /// Too badly hurt to strike or shoot, and nothing left to mend it with.
    /// Awe or a curse passes again and does not count.
    fn powerless(&self, i: usize) -> bool {
        let u = &self.units[i];
        if u.condition.stumble || u.can_mend() {
            return false;
        }
        let mut own = self.profile(i);
        own.mods.attack_penalty = 0;
        let mut blows = self.shots(i);
        blows.push(Attack::Strike);
        blows
            .into_iter()
            .all(|k| own.attack_pool(k) == 0 && self.offense(i, k, HERO).attack_pool(k) == 0)
    }

    /// Everything that weighs on its nerve right now.
    fn strain(&self, i: usize) -> u8 {
        let u = &self.units[i];
        let left = self.standing().count().min(250) as u8;
        let strong = self
            .standing()
            .filter_map(|n| self.units[n].condition.duty)
            .fold(left, |most, d| most.max(d.strong));
        let lost = strong - left;
        let hurt = match u.f.wound_level() {
            0..=2 => 0,
            3 | 4 => 1,
            _ => 2,
        };
        let torch = |t: usize| {
            let hero = &self.units[t];
            hero.alive() && self.kit_bag(t).lit && distance(hero.at, u.at) <= FLAME
        };
        // A torch in a hand threatens nobody. Only an animal does not know it.
        // The Lure of Flames wounds, and frightens nobody beyond that.
        let flame = u.beast() && (0..self.team()).any(torch);
        u.condition.nerve.shock
            + hurt
            + u8::from(lost > 0 && lost >= left)
            + u8::from(left == 1 && strong >= 3)
            + u8::from(flame)
    }

    fn mood(&self, i: usize) -> Mood {
        let u = &self.units[i];
        let n = u.condition.nerve;
        let Some((limit, _)) = self.bears(i) else {
            return Mood::Confident;
        };
        let strain = self.strain(i);
        if n.broke.is_some() {
            Mood::Broken
        } else if n.spent || u.wild().rage > 0 {
            Mood::Steady
        } else if strain + 1 >= limit {
            Mood::Shaken
        } else if strain > 0 {
            Mood::Steady
        } else {
            Mood::Confident
        }
    }

    /// Everybody on its side sees an enemy die.
    pub(super) fn feel_loss(&mut self, fallen: usize) {
        let dead = &self.units[fallen];
        let blow = 1 + u8::from(dead.leads() || dead.mainstay());
        let round = self.round;
        for i in self.standing().collect::<Vec<_>>() {
            let n = &mut self.units[i].condition.nerve;
            n.shock = (n.shock + blow).min(Nerve::MOST);
            n.last = round;
        }
        self.feel_kin(fallen);
    }

    /// Start of a round: who has had enough, and whether a leader can still
    /// hold them together.
    pub(super) fn test_nerve(&mut self, pack: &[usize]) {
        let foes: Vec<usize> = self.standing().collect();
        let round = self.round;
        for &i in &foes {
            // A quiet round among friends helps.
            let n = &mut self.units[i].condition.nerve;
            if foes.len() > 1 && n.last + 1 < round {
                n.shock = n.shock.saturating_sub(1);
            }
            let n = self.units[i].condition.nerve;
            let calm = |(limit, _)| self.strain(i) < limit && !self.powerless(i);
            if n.broke.is_some() && n.ran == 0 && self.bears(i).is_some_and(calm) {
                self.units[i].condition.nerve.broke = None;
                self.log(format!("{} takes heart again.", self.units[i].name()));
                self.felt(i, Mood::Shaken, Why::Recovers);
            }
        }
        // Nobody runs from a fight they are winning.
        let mut failing: Vec<(usize, Way)> = Vec::new();
        if self.balance() <= 1. {
            failing.extend(foes.iter().filter_map(|&i| {
                let u = &self.units[i];
                let n = u.condition.nerve;
                let (limit, way) = self.bears(i)?;
                if n.broke.is_some() || u.wild().rage > 0 {
                    return None;
                }
                // Nobody goes wild or turns at bay twice. Whoever cannot even
                // strike after that has only its legs left.
                if n.spent {
                    let legs = if way == Way::Rage { Way::Run } else { way };
                    return self.powerless(i).then_some((i, legs));
                }
                let enough = self.strain(i) >= limit || self.powerless(i);
                enough.then_some((i, way))
            }));
        }
        let steady = |&i: &usize| {
            let u = &self.units[i];
            let n = u.condition.nerve;
            u.speaks()
                && u.leads()
                && u.alive()
                && !n.rallied
                && n.broke.is_none()
                && failing.iter().all(|f| f.0 != i)
        };
        if let Some(i) = pack.iter().copied().find(steady)
            && !failing.is_empty()
        {
            self.units[i].condition.nerve.rallied = true;
            for &j in &foes {
                let n = &mut self.units[j].condition.nerve;
                n.shock = n.shock.saturating_sub(1);
            }
            failing.clear();
            self.log(format!("{}: \"Stand your ground!\"", self.units[i].name()));
            self.sound
                .voices
                .ask(&self.units[i], acoustics::Line::Order);
            self.felt(i, Mood::Steady, Why::Rallied);
        }
        for (i, way) in failing {
            self.break_down(i, way);
        }
        for i in foes {
            self.units[i].condition.nerve.mood = self.mood(i);
        }
    }

    fn felt(&mut self, i: usize, mood: Mood, why: Why) {
        self.chose(i, Ask::Nerve, vec![Pick::Mood(mood).why(why)]);
    }

    fn break_down(&mut self, i: usize, way: Way) {
        let name = self.units[i].name();
        let n = &mut self.units[i].condition.nerve;
        let (mood, why, line) = match way {
            Way::Rage => {
                n.spent = true;
                self.units[i].wild_mut().rage = 2;
                let line = format!("{name} goes wild   /   +2 attack dice, no guard");
                (Mood::Steady, Why::Wild, line)
            }
            Way::Yield => {
                n.broke = Some((self.round, way));
                (
                    Mood::Broken,
                    Why::Yields,
                    format!("{name}: \"Enough! I yield!\""),
                )
            }
            Way::Run => {
                n.broke = Some((self.round, way));
                (Mood::Broken, Why::Runs, format!("{name} loses heart."))
            }
        };
        self.log(line);
        self.sound.voices.ask(&self.units[i], acoustics::Line::Pain);
        self.felt(i, mood, why);
    }
}

/// Leaving the fight.
impl Gate {
    /// The turn of an enemy that has given up. False if it fights on.
    pub(super) fn give_way(&mut self, h: &Handle, who: usize) -> bool {
        if self.units[who].condition.nerve.broke.is_some()
            && self.rules.grip.is_some_and(|g| g.holder == who)
        {
            self.rules.grip = None;
            self.log(format!(
                "{} lets go of {}.",
                self.units[who].name(),
                self.hero().name()
            ));
        }
        let Some(way) = self.giving_way(who) else {
            return false;
        };
        if self.units[who].condition.powers.late {
            self.pass_enemy();
            return true;
        }
        let name = self.units[who].name();
        // It runs like a hero does, with its whole action.
        let before = self.remaining;
        if before > 0.5 {
            let u = &self.units[who];
            self.remaining += u.f.movement() * u.rush() * METRE;
        }
        if let Some(route) = self.escape(h, who)
            && self.set_out(h, who, route, Goal::Flee)
        {
            let n = &mut self.units[who].condition.nerve;
            n.ran = (n.ran + 1).min(LEGS);
            self.message(if way == Way::Yield {
                format!("{name} walks away from the fight.")
            } else {
                format!("{name} runs.")
            });
            self.turned(who, Act::Flee, way.why());
            return true;
        }
        // Too hurt to fight on in its corner, it is done as well.
        if way == Way::Yield || self.units[who].pleads() || self.powerless(who) {
            self.turned(who, Act::Flee, Why::Yields);
            self.leave(h, who, Way::Yield);
            return true;
        }
        self.remaining = before;
        let c = &mut self.units[who].condition;
        c.nerve.broke = None;
        c.nerve.spent = true;
        c.nerve.mood = Mood::Steady;
        c.intent = Intent::Press;
        self.log(format!("{name} is cornered and fights on."));
        let options = vec![
            Pick::Stance(Intent::Press).why(Why::Cornered),
            Pick::Stance(Intent::Flee).why(Why::Second),
        ];
        self.chose(who, Ask::Stance, options);
        false
    }

    /// Whom somebody runs from: an enemy from the party, one of the party from
    /// the foe whose fire it dreads.
    fn pursuers(&self, who: usize) -> Vec<Pos> {
        let team = self.team();
        if who >= team {
            let party = self.units[..team].iter().filter(|u| u.alive());
            return party.map(|u| u.at).collect();
        }
        let threat = |i: usize| self.units[i].alive() && self.units[i].engaged;
        let cause = self.units[who].condition.beast.cause();
        match cause.filter(|&i| i < self.units.len() && threat(i)) {
            Some(i) => vec![self.units[i].at],
            None => (team..self.units.len())
                .filter(|&i| threat(i))
                .map(|i| self.units[i].at)
                .collect(),
        }
    }
    /// An enemy outside the fight would notice somebody running past here.
    fn rouses(&self, h: &Handle, at: Pos) -> bool {
        self.units[self.team()..].iter().any(|u| {
            let delta = [at[0] - u.at[0], at[1] - u.at[1]];
            u.alive()
                && !u.engaged
                && !u.kind.neutral()
                && u.detects_at(delta, distance(u.at, at), false, false)
                && self.map.sight(h, at, u.at)
        })
    }
    /// Somebody new would notice on the way, looked at every two metres.
    fn rouses_on(&self, h: &Handle, from: Pos, route: &[Pos]) -> bool {
        let steps = (nav::length(from, route) / (2. * METRE)).ceil().max(1.) as usize;
        (1..=steps).any(|n| self.rouses(h, nav::along(from, route, 2. * METRE * n as f32)))
    }
    /// The best way out within reach: far from whoever is feared and, where
    /// possible, out of their sight. Terror does not make one of the party
    /// forget where the other enemies are: it keeps to ground it knows, then to
    /// any where nobody new takes notice, and only then runs just anywhere.
    pub(super) fn escape(&self, h: &Handle, who: usize) -> Option<Vec<Pos>> {
        if who < self.team() {
            let known = self.floors_seen();
            let wary = self
                .way_out(h, who, true, &|i| known.has(i))
                .or_else(|| self.way_out(h, who, true, &|_| true));
            if wary.is_some() {
                return wary;
            }
        }
        self.way_out(h, who, false, &|_| true)
    }
    fn way_out(
        &self,
        h: &Handle,
        who: usize,
        quiet: bool,
        ground: &dyn Fn(usize) -> bool,
    ) -> Option<Vec<Pos>> {
        let (from, far) = (self.units[who].at, self.remaining);
        if self.map.faces.is_empty() || far <= 0.5 {
            return None;
        }
        let behind = self.pursuers(who);
        let clear = |at: Pos| {
            behind
                .iter()
                .map(|&p| distance(p, at))
                .fold(f32::INFINITY, f32::min)
        };
        let enough = clear(from) + METRE;
        let tree = self.map.tree(from);
        let mut places: Vec<(f32, Pos)> = Vec::new();
        for (i, (f, &cost)) in self.map.faces.iter().zip(&tree.cost).enumerate() {
            if f.detached || f.locked || cost as f32 > 2. * far || !ground(i) {
                continue;
            }
            let corners = f.corners.iter().map(|&c| nav::mix(f.centre, c, 0.8));
            for p in std::iter::once(f.centre).chain(corners) {
                let room = clear(p);
                if room >= enough {
                    places.push((room, p));
                }
            }
        }
        places.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut picks: Vec<Pos> = Vec::new();
        for (_, p) in places {
            if picks.iter().all(|&q| distance(p, q) >= 3. * METRE) && !(quiet && self.rouses(h, p))
            {
                picks.push(p);
                if picks.len() == 8 {
                    break;
                }
            }
        }
        let mut best: Option<(f32, Vec<Pos>)> = None;
        for p in picks {
            let Some(way) = self.map.route(&tree, from, p) else {
                continue;
            };
            let route = nav::part(from, &way, far);
            let Some(&end) = route.last() else {
                continue;
            };
            let room = clear(end);
            if room < enough
                || self.taken(who, end, footing::ROOM)
                || !self.clear_way(who, from, &route)
                || quiet && self.rouses_on(h, from, &route)
            {
                continue;
            }
            let seen = behind.iter().any(|&p| self.map.sight(h, p, end));
            let worth = room + if seen { 0. } else { 6. * METRE };
            if best.as_ref().is_none_or(|b| worth > b.0) {
                best = Some((worth, route));
            }
        }
        best.map(|b| b.1)
    }

    /// The end of a run. Whoever is far enough, or has nobody left who fights
    /// on, is out of it.
    pub(super) fn finish_flight(&mut self, h: &Handle, who: usize) {
        let u = &self.units[who];
        let n = u.condition.nerve;
        let Some((_, way)) = n.broke else {
            return self.pass_enemy();
        };
        let over = self
            .standing()
            .all(|i| self.units[i].condition.nerve.broke.is_some());
        let safe = self.nearest_hero(u.at) >= CLEAR || !self.party_sees(h, u);
        if safe && way == Way::Run && !over && self.turn_back(who) {
            self.pass_enemy();
        } else if way == Way::Yield || over || n.ran >= LEGS || safe {
            self.leave(h, who, way);
        } else {
            self.pass_enemy();
        }
    }

    /// Ruthless enemies only fall back. Out of danger they get their breath
    /// and return, once.
    fn turn_back(&mut self, who: usize) -> bool {
        let n = self.units[who].condition.nerve;
        if n.back || !self.level().returns() {
            return false;
        }
        self.units[who].condition.nerve = Nerve {
            broke: None,
            shock: 0,
            ran: 0,
            back: true,
            ..n
        };
        // Badly hurt, only a vampire with blood to mend comes again.
        let u = &self.units[who];
        let fit = u.f.wound_level() <= 2 || u.can_mend();
        let calm = |(limit, _)| self.strain(who) < limit;
        if !fit || !self.bears(who).is_some_and(calm) {
            self.units[who].condition.nerve = n;
            return false;
        }
        let mood = self.mood(who);
        self.units[who].condition.nerve.mood = mood;
        self.log(format!(
            "{} catches its breath and turns back.",
            self.units[who].name()
        ));
        self.felt(who, mood, Why::Returns);
        true
    }

    /// Out of the fight for good, with everything a victory over it is worth.
    pub(super) fn leave(&mut self, h: &Handle, who: usize, way: Way) {
        let u = &mut self.units[who];
        u.condition.nerve.gone = Some(way);
        // Nobody who left can act, be hit or be counted among the living.
        u.f.bashing = 0;
        u.f.wounds = u.f.health();
        u.f.aggravated = u.f.aggravated.min(u.f.wounds);
        // A blow of the same instant may still have to land. Whoever left has
        // had their turn and gets no other while it does.
        u.acted = true;
        self.phase = Phase::Resolve;
        self.finish(h);
    }
}

#[cfg(test)]
pub(super) mod tests;
