//! What a group of enemies does together. Once a round it weighs a few plans,
//! gives each job to one enemy and says the order aloud. Whoever has no part
//! in the plan keeps to their own judgment.
use super::*;
use choice::Why;
use footing::Post;
use instinct::Intent;
use odds::blow;
use scorer::weights;

/// A hero this close to a master is a threat.
const THREAT: f32 = 5. * METRE;
/// This far from every friend a hero stands alone.
const ALONE: f32 = 5. * METRE;
/// From a master to whoever steps in front.
const SHIELD: f32 = 1.3 * METRE;
/// How far to each side one body closes the way.
const ARM: f32 = 1.2 * METRE;
/// Nobody tries a hold with a smaller chance than this.
const GRIP: f32 = 0.6;
/// Rounds from one hold to the next.
const PAUSE: u32 = 3;

/// What a group means to do this round.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Scheme {
    #[default]
    Press,
    /// Let them come, and shoot.
    Hold,
    /// Keep the heroes off a master.
    Protect,
    /// Take on a hero who stands apart.
    Isolate,
    /// Fall back once and recover.
    Withdraw,
}

/// One enemy's part in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Job {
    Strike,
    /// Take hold of a hero for the next attacker.
    Pin,
    /// Stand between a hero and the nearest friend.
    Block,
    /// Stand between a master and the nearest hero.
    Shield,
    Wait,
    /// Keep the heroes busy while the others fall back.
    Cover,
    Retreat,
}

/// What one enemy was told this round.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Duty {
    pub round: u32,
    /// The first round of this plan in a row.
    pub since: u32,
    /// The most of them that stood in this fight at once.
    pub strong: u8,
    pub scheme: Scheme,
    pub job: Job,
    /// Given by the plan, not by its own judgment.
    pub planned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<Person>,
    /// The key of the master to shield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ward: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub who: usize,
    pub job: Job,
    pub why: Why,
    pub hero: Option<Person>,
    pub ward: Option<usize>,
    pub post: Option<Post>,
}

impl Part {
    fn new(who: usize, job: Job, why: Why, hero: Option<Person>) -> Self {
        Self {
            who,
            job,
            why,
            hero,
            ward: None,
            post: None,
        }
    }

    /// The same as a stance.
    pub fn options(&self) -> Vec<(Intent, Why)> {
        let press = (Intent::Press, Why::Second);
        match self.job {
            Job::Strike | Job::Pin | Job::Cover => vec![(Intent::Press, self.why)],
            Job::Block | Job::Shield => vec![(Intent::Hold, self.why), press],
            Job::Wait | Job::Retreat => vec![(Intent::Guard, self.why), press],
        }
    }
}

/// The plan for one round.
pub(super) struct Orders {
    scheme: Scheme,
    since: u32,
    strong: u8,
    parts: Vec<Part>,
}

impl Orders {
    pub fn part(&self, who: usize) -> Option<&Part> {
        self.parts.iter().find(|p| p.who == who)
    }

    pub fn attackers(&self) -> usize {
        self.parts
            .iter()
            .filter(|p| matches!(p.job, Job::Strike | Job::Pin | Job::Cover))
            .count()
    }
}

type Idea = (Scheme, f32, Vec<Part>);
/// Enemies in the order of their turns, and the heroes each can get to.
type Near = Vec<(usize, Vec<usize>)>;

impl Unit {
    /// Can give an order the others understand.
    pub(super) fn speaks(&self) -> bool {
        self.has_mind() && self.kind != Kind::Resident(Resident::DarkHunter)
    }

    /// Leads, casts or raises the others, and is worth a guard.
    fn precious(&self) -> bool {
        use Resident::*;
        self.kind == Kind::Captain
            || matches!(
                self.kind,
                Kind::Resident(
                    Apprentice
                        | Magus
                        | Sorcerer
                        | Regent
                        | Cantor
                        | Archivist
                        | Curator
                        | Adept
                        | Virstania
                        | Etrius
                        | Allatius
                        | ModernOrsi
                        | Lucretia
                        | TzimElder
                        | Mercurio
                        | Vaclav
                        | StowawayElder
                )
            )
    }

    pub(super) fn leads(&self) -> bool {
        use Resident::{BlackKnight, RedKnight};
        let commander = matches!(self.kind, Kind::Resident(RedKnight | BlackKnight));
        self.has_mind() && (self.precious() || self.unyielding() || commander)
    }

    /// Goes for whoever is about to fall.
    pub(super) fn cruel(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Resident(DockSabbat | TzimFledgling | TzimNeonate | TzimElder)
        )
    }
}

/// Making the plan.
impl Gate {
    /// The cruel ones hunt whoever is about to fall. On the hardest level
    /// everybody does.
    pub(super) fn cruel(&self, i: usize) -> bool {
        self.units[i].cruel() || self.level().hounds()
    }

    pub(super) fn duty(&self, i: usize) -> Option<Duty> {
        self.units[i]
            .condition
            .duty
            .filter(|d| d.round == self.round)
    }

    pub(super) fn job(&self, i: usize) -> Option<Job> {
        self.duty(i).map(|d| d.job)
    }

    /// Has no time to cast or to look for a better place.
    pub(super) fn on_duty(&self, i: usize) -> bool {
        matches!(
            self.job(i),
            Some(Job::Pin | Job::Block | Job::Shield | Job::Retreat)
        )
    }

    pub(super) fn called(&self, hero: usize) -> Person {
        self.units[hero].person.unwrap_or_default()
    }

    fn heroes(&self) -> Vec<usize> {
        (0..self.team())
            .filter(|&i| {
                let u = &self.units[i];
                u.alive() && u.wild().shelter.is_none() && !u.thought().shelter()
            })
            .collect()
    }

    fn closest(&self, to: Pos, among: impl Iterator<Item = usize>) -> Option<usize> {
        let far = |i: usize| distance(self.units[i].at, to);
        among.min_by(|&a, &b| far(a).total_cmp(&far(b)))
    }

    /// Able to take a job at all.
    fn free(&self, i: usize) -> bool {
        let u = &self.units[i];
        let c = &u.condition;
        u.kind != Kind::Ahzra
            && !u.unseen()
            && !self.bound(i)
            && !c.prone
            && !c.powers.late
            && !u.can_mend()
            && !(u.earth_dice().is_some() && u.blood > 0 && !c.invoked)
            && u.wild().rage == 0
            && u.wild().pacified == 0
            && c.nerve.broke.is_none()
            && !c.nerve.adrift
            && !(self.round == 1 && u.role == Role::Feeder)
            && self
                .offense(i, Attack::Strike, HERO)
                .attack_pool(Attack::Strike)
                > 0
    }

    pub(super) fn make_plan(&mut self, pack: &[usize]) -> Orders {
        let (round, level) = (self.round, self.level());
        let foes = self.units[self.team()..]
            .iter()
            .filter(|u| u.alive() && u.engaged);
        let now = foes.clone().count().min(250) as u8;
        let last: Vec<Duty> = foes
            .filter_map(|u| u.condition.duty)
            .filter(|d| d.round + 1 == round)
            .collect();
        let strong = last.iter().map(|d| d.strong).fold(now, u8::max);
        let since = |s: Scheme| {
            let before = last.iter().find(|d| d.planned && d.scheme == s);
            before.map_or(round, |d| d.since)
        };
        let able: Vec<usize> = pack
            .iter()
            .copied()
            .filter(|&i| self.free(i) && !self.rests(i))
            .collect();
        let mut ideas: Vec<Idea> = vec![(Scheme::Press, 1., Vec::new())];
        if able.len() >= 2 {
            let near = self.arrivals(&able);
            if round - since(Scheme::Hold) < 2 {
                ideas.extend(self.hold_line(&able));
            }
            ideas.extend(self.break_off(&able, strong - now));
            if level.schemes() {
                ideas.extend(self.guard_master(&able));
                ideas.extend(self.cut_off(&able, &near));
                ideas.extend(self.gang_up(&able, &near));
            }
        }
        let banner = self.banner(pack).filter(|_| !self.first_steps());
        let taste = |x: &Idea| {
            let seize = x.0 == Scheme::Press && !x.2.is_empty();
            let own = banner.map_or(1., |f| f.plan(x.0, seize));
            if x.2.iter().any(|p| p.job == Job::Pin) {
                own * level.teamwork()
            } else {
                own
            }
        };
        let worth: Vec<f32> = ideas.iter().map(|x| x.1 * taste(x)).collect();
        let n = if ideas.len() > 1 {
            self.wits
                .pick(&weights(&worth, level.temper(0.7)))
                .unwrap_or(0)
        } else {
            0
        };
        let (scheme, _, parts) = ideas.swap_remove(n);
        Orders {
            scheme,
            since: since(scheme),
            strong,
            parts,
        }
    }

    fn arrivals(&self, able: &[usize]) -> Near {
        let heroes = self.heroes();
        let mut all: Near = able
            .iter()
            .take(8)
            .map(|&i| {
                let u = &self.units[i];
                let far =
                    (u.f.movement() * u.rush() + Attack::Hold.range(u.attack_weapon())) * METRE;
                let mut close: Vec<usize> = heroes
                    .iter()
                    .copied()
                    .filter(|&t| distance(u.at, self.units[t].at) <= far)
                    .collect();
                if !close.is_empty() && !self.map.faces.is_empty() {
                    let tree = self.map.tree(u.at);
                    close.retain(|&t| {
                        let way = self.map.route(&tree, u.at, self.units[t].at);
                        way.is_some_and(|w| nav::length(u.at, &w) <= far)
                    });
                }
                close.retain(|&t| self.bodyguard(i, t).is_none());
                (i, close)
            })
            .collect();
        all.sort_by_key(|x| self.order.iter().position(|&j| j == x.0));
        all
    }

    fn can_pin(&self, i: usize, t: usize) -> bool {
        let u = &self.units[i];
        let last = u.condition.clinched;
        let a = self.offense(i, Attack::Hold, t);
        u.has_mind()
            && u.kind != Kind::Resident(Resident::Cobra)
            && !self.can_shoot(i)
            && u.condition.nerve.mood < nerve::Mood::Shaken
            && (last == 0 || last + PAUSE <= self.round)
            && a.attack_pool(Attack::Hold) > 0
            && blow(a, self.defending(i, t, Defense::None), Attack::Hold, None).hit >= GRIP
    }

    /// One takes hold of a hero and the next one strikes. Beasts both bite.
    fn pair(&self, near: &Near, t: usize) -> Option<Vec<Part>> {
        let hero = Some(self.called(t));
        let near: Vec<usize> = near
            .iter()
            .filter(|x| x.1.contains(&t))
            .map(|x| x.0)
            .collect();
        let hold = near.iter().position(|&i| self.can_pin(i, t));
        if let Some(n) = hold.filter(|&n| n + 1 < near.len()) {
            return Some(vec![
                Part::new(near[n], Job::Pin, Why::Pins, hero),
                Part::new(near[n + 1], Job::Strike, Why::Follows, hero),
            ]);
        }
        let wild = near.len() >= 2 && near.iter().all(|&i| self.units[i].beast());
        wild.then(|| {
            near[..2]
                .iter()
                .map(|&i| Part::new(i, Job::Strike, Why::Planned, hero))
                .collect()
        })
    }

    /// A hero far from every friend. Two go there and a third keeps help away.
    fn cut_off(&self, able: &[usize], near: &Near) -> Option<Idea> {
        let heroes = self.heroes();
        let at = |i: usize| self.units[i].at;
        let (t, help, apart) = heroes
            .iter()
            .copied()
            .filter(|&t| !self.reeling(t))
            .filter_map(|t| {
                let f = self.closest(at(t), heroes.iter().copied().filter(|&i| i != t))?;
                Some((t, f, distance(at(t), at(f))))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .filter(|x| x.2 >= ALONE)?;
        let mut parts = self.pair(near, t)?;
        let third = able
            .iter()
            .copied()
            .filter(|&i| {
                parts.iter().all(|p| p.who != i) && self.units[i].has_mind() && !self.can_shoot(i)
            })
            .take(3)
            .find_map(|i| Some((i, self.between(i, at(t), at(help), apart / 2.)?)));
        if let Some((i, post)) = third {
            let mut part = Part::new(i, Job::Block, Why::Blocks, Some(self.called(t)));
            part.post = Some(post);
            parts.push(part);
        }
        Some((Scheme::Isolate, 1.2, parts))
    }

    fn gang_up(&mut self, able: &[usize], near: &Near) -> Option<Idea> {
        let led = able.iter().any(|&i| self.units[i].leads());
        if self.first_steps()
            || self.crowd() < 2
            || able.len() < 3 && !led && !able.iter().any(|&i| self.under_pressure(i))
        {
            return None;
        }
        let mut pairs: Vec<Vec<Part>> = self
            .heroes()
            .into_iter()
            .filter(|&t| !self.reeling(t))
            .filter_map(|t| self.pair(near, t))
            .filter(|p| p[0].job == Job::Pin)
            .collect();
        if pairs.is_empty() {
            return None;
        }
        let n = if pairs.len() > 1 {
            self.wits.index(pairs.len())
        } else {
            0
        };
        Some((Scheme::Press, 0.75, pairs.swap_remove(n)))
    }

    /// Guns and bows do the work while the front line lets the heroes come.
    fn hold_line(&self, able: &[usize]) -> Option<Idea> {
        let clear = |i: usize| {
            self.heroes()
                .iter()
                .any(|&t| self.lane(i, t).is_none_or(|l| l.foe < 4))
        };
        let (shots, front): (Vec<usize>, Vec<usize>) =
            able.iter().copied().partition(|&i| self.can_shoot(i));
        let shots: Vec<usize> = shots.into_iter().filter(|&i| clear(i)).collect();
        let front: Vec<usize> = front
            .into_iter()
            .filter(|&i| {
                let u = &self.units[i];
                u.has_mind() && self.nearest_hero(u.at) > self.reach(i) + 0.5 * METRE
            })
            .collect();
        if shots.is_empty() || front.is_empty() {
            return None;
        }
        // An isolated pair cannot afford to spend its first round waiting
        // for a charge that is already inside striking distance.
        if self.round == 1
            && front.len() == 1
            && self.under_pressure(front[0])
            && self.nearest_hero(self.units[front[0]].at)
                <= self.reach(front[0]) + self.walk_metres(front[0]) * METRE
        {
            return None;
        }
        let aimed = front.iter().any(|&i| self.under_aim(self.units[i].at));
        let worth = (1. + 0.3 * shots.len().min(3) as f32) * if aimed { 0.5 } else { 1. };
        let parts = front
            .iter()
            .map(|&i| Part::new(i, Job::Wait, Why::Line, None))
            .chain(
                shots
                    .iter()
                    .take(self.crowd().min(2))
                    .map(|&i| Part::new(i, Job::Strike, Why::Leads, None)),
            )
            .collect();
        Some((Scheme::Hold, worth, parts))
    }

    /// Somebody steps in front of a master who is threatened.
    fn guard_master(&self, able: &[usize]) -> Option<Idea> {
        let at = |i: usize| self.units[i].at;
        let ward = (self.team()..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                let far = if u.f.wound_level() >= 2 {
                    2. * THREAT
                } else {
                    THREAT
                };
                u.alive() && u.engaged && u.precious() && self.nearest_hero(u.at) <= far
            })
            .min_by(|&a, &b| {
                self.nearest_hero(at(a))
                    .total_cmp(&self.nearest_hero(at(b)))
            })?;
        let foe = self.closest(at(ward), self.heroes().into_iter())?;
        let mut guards: Vec<usize> = able
            .iter()
            .copied()
            .filter(|&i| i != ward && !self.can_shoot(i) && !self.units[i].beast())
            .collect();
        guards.sort_by(|&a, &b| distance(at(a), at(ward)).total_cmp(&distance(at(b), at(ward))));
        let (who, post) = guards
            .into_iter()
            .take(3)
            .find_map(|i| Some((i, self.between(i, at(ward), at(foe), SHIELD)?)))?;
        let mut part = Part::new(who, Job::Shield, Why::Shields, None);
        part.ward = Some(self.units[ward].key);
        part.post = Some(post);
        Some((Scheme::Protect, 1.4, vec![part]))
    }

    /// Half of them are down. One covers while the others fall back, once.
    fn break_off(&self, able: &[usize], fallen: u8) -> Option<Idea> {
        let left = self.units[self.team()..]
            .iter()
            .filter(|u| u.alive() && u.engaged);
        let may = |u: &Unit| u.condition.fell_back == 0 && !u.unyielding() && !u.mindless();
        if usize::from(fallen) < left.clone().count()
            || !left.clone().all(may)
            || self.balance() >= 0.6
        {
            return None;
        }
        let health = |i: usize| (self.units[i].f.wound_level(), self.units[i].f.wounds);
        let cover = able.iter().copied().min_by_key(|&i| health(i))?;
        let parts = able
            .iter()
            .map(|&i| {
                if i == cover {
                    Part::new(i, Job::Cover, Why::Rearguard, None)
                } else {
                    Part::new(i, Job::Retreat, Why::FallsBack, None)
                }
            })
            .collect();
        Some((Scheme::Withdraw, 1.2, parts))
    }

    /// How the fight stands for the enemies. Above one they are winning.
    pub(super) fn balance(&self) -> f32 {
        let fights =
            |&i: &usize| self.units[i].alive() && (i < self.team() || self.units[i].engaged);
        let heroes: Vec<usize> = (0..self.team()).filter(fights).collect();
        let foes: Vec<usize> = (self.team()..self.units.len()).filter(fights).collect();
        let side = |own: &[usize], other: &[usize]| {
            let (mut harm, mut left) = (0., 0.);
            for &i in own {
                let u = &self.units[i];
                left += f32::from(u.f.health().saturating_sub(u.f.wounds));
                let Some(to) = self.closest(u.at, other.iter().copied()) else {
                    continue;
                };
                let k = if i == HERO {
                    self.primary()
                } else if i < self.team() {
                    Attack::Strike
                } else {
                    self.shots(i)
                        .first()
                        .copied()
                        .unwrap_or(self.plain_attack(i).0)
                };
                let (a, v) = (self.offense(i, k, to), self.defending(i, to, Defense::None));
                harm += blow(a, v, k, None).harm;
            }
            harm * left
        };
        side(&foes, &heroes) / side(&heroes, &foes).max(0.001)
    }
}

/// Standing in the way.
impl Gate {
    /// A place on the way from one fighter to another where one body stops
    /// whoever takes that way.
    fn between(&self, who: usize, a: Pos, b: Pos, far: f32) -> Option<Post> {
        if self.map.faces.is_empty() {
            return None;
        }
        let tree = self.map.tree(a);
        let way = self.map.route(&tree, a, b)?;
        if nav::length(a, &way) < far + 60. {
            return None;
        }
        let (at, on) = (nav::along(a, &way, far), nav::along(a, &way, far + 20.));
        let (x, y) = (on[0] - at[0], on[1] - at[1]);
        let n = ARM / x.hypot(y).max(0.1);
        let gap = nav::Gap {
            at,
            arm: [-y * n, x * n],
        };
        let u = &self.units[who];
        let own = self.map.tree(u.at);
        let route = self.map.route(&own, u.at, at)?;
        let stride = u.f.movement() * u.rush() * METRE;
        (nav::length(u.at, &route) <= stride
            && !self.taken(who, at, footing::ROOM)
            && self.clear_way(who, u.at, &route))
        .then_some(Post { gap, exit: false })
    }

    /// The same place again when its turn comes, wherever everyone went.
    fn stand_between(&self, who: usize, d: &Duty) -> Option<Post> {
        let living = || (0..self.team()).filter(|&i| self.units[i].alive());
        if d.job == Job::Shield {
            let ward = (self.team()..self.units.len())
                .find(|&i| Some(self.units[i].key) == d.ward && self.units[i].alive())?;
            let at = self.units[ward].at;
            let foe = self.closest(at, living())?;
            return self.between(who, at, self.units[foe].at, SHIELD);
        }
        let t = living().find(|&i| Some(self.called(i)) == d.hero)?;
        let at = self.units[t].at;
        let help = self.closest(at, living().filter(|&i| i != t))?;
        let to = self.units[help].at;
        self.between(who, at, to, distance(at, to) / 2.)
    }

    pub(super) fn hero_near(&self, h: &Handle, who: usize) -> bool {
        self.can_hit(h, who, HERO, self.plain_attack(who).0)
    }

    /// Walk to the post and stay there. Whoever comes within reach is
    /// attacked, so the answer is whether the turn is over.
    pub(super) fn keep_post(&mut self, h: &Handle, who: usize) -> bool {
        let Some(d) = self
            .duty(who)
            .filter(|d| matches!(d.job, Job::Shield | Job::Block))
        else {
            self.hold_door(h, who);
            return true;
        };
        let post = self.stand_between(who, &d);
        self.units[who].condition.post = post;
        if let Some(p) = post
            && !self.in_place(who)
            && self.walk_to(h, who, p.gap.at, Goal::Hold)
        {
            let name = self.units[who].name();
            let ward = self
                .units
                .iter()
                .find(|u| Some(u.key) == d.ward)
                .map(|u| u.name());
            self.message(match (ward, d.hero) {
                (Some(ward), _) => format!("{name} steps in front of {ward}."),
                (_, Some(hero)) => format!("{name} cuts {} off.", hero.name()),
                _ => format!("{name} steps in the way."),
            });
            return true;
        }
        if self.hero_near(h, who) {
            return false;
        }
        if self.in_place(who) {
            self.finish_hold(h);
        } else {
            self.units[who].condition.post = None;
            self.take_guard(h, Why::Passed);
        }
        true
    }

    pub(super) fn retreat(&mut self, h: &Handle, who: usize) {
        if !self.units[who].hostile().paid {
            self.spend_blood(who);
        }
        if !self.fall_back(h, who, Why::FallsBack) {
            self.take_guard(h, Why::FallsBack);
        }
    }

    pub(super) fn in_the_way(&self, i: usize) -> String {
        let how = if self.on_duty(i) {
            "stands in the way"
        } else {
            "holds the doorway"
        };
        format!("{} {how}.", self.units[i].name())
    }

    /// Whether this enemy takes hold of its target now, for somebody who
    /// strikes later in the round.
    pub(super) fn pins(&self, h: &Handle, who: usize, walk: bool) -> Option<Vec<(Attack, Why)>> {
        let d = self.duty(who).filter(|d| d.job == Job::Pin)?;
        let hero = Some(self.called(HERO));
        let next = self.order.iter().skip(self.turn + 1).any(|&i| {
            i != who
                && i >= self.team()
                && self.units[i].alive()
                && !self.units[i].acted
                && self
                    .duty(i)
                    .is_some_and(|p| p.job == Job::Strike && p.hero == hero)
        });
        (next
            && d.hero == hero
            && !self.reeling(HERO)
            && self
                .offense(who, Attack::Hold, HERO)
                .attack_pool(Attack::Hold)
                > 0
            && (walk || self.can_hit(h, who, HERO, Attack::Hold)))
        .then(|| {
            vec![
                (Attack::Hold, Why::Pins),
                (self.plain_attack(who).0, Why::Second),
            ]
        })
    }
}

/// Handing out the jobs and saying so.
impl Gate {
    pub(super) fn give_duty(&mut self, i: usize, orders: &Orders) {
        let part = orders.part(i);
        let round = self.round;
        let c = &mut self.units[i].condition;
        let job = match part {
            Some(p) => p.job,
            None if c.intent == Intent::Press => Job::Strike,
            None => Job::Wait,
        };
        c.open = false;
        if job == Job::Retreat {
            c.fell_back = round;
        }
        c.duty = Some(Duty {
            round,
            since: orders.since,
            strong: orders.strong,
            scheme: orders.scheme,
            job,
            planned: part.is_some(),
            hero: part.and_then(|p| p.hero),
            ward: part.and_then(|p| p.ward),
        });
    }

    /// Every attacker names its target before anyone moves.
    pub(super) fn reserve(&mut self, pack: &[usize]) {
        for n in self.order.clone() {
            if !pack.contains(&n) || self.units[n].condition.intent != Intent::Press {
                continue;
            }
            let Some(mut duty) = self.duty(n) else {
                continue;
            };
            if duty.hero.is_none() && self.team() == 1 {
                duty.hero = Some(self.called(HERO));
            }
            if duty.hero.is_none() {
                let rated = self.rate_heroes(n);
                let worth: Vec<f32> = rated.iter().map(|x| x.1).collect();
                let k = if rated.len() > 1 {
                    let temper = self.temper(n, 0.);
                    self.wits.pick(&weights(&worth, temper)).unwrap_or(0)
                } else {
                    0
                };
                duty.hero = rated.get(k).map(|x| self.called(x.0));
            }
            let c = &mut self.units[n].condition;
            c.duty = Some(duty);
            if let Some(hero) = duty.hero {
                c.quarry = Some((self.round, hero));
            }
        }
    }

    pub(super) fn standing(&self) -> impl Iterator<Item = usize> + '_ {
        (self.team()..self.units.len()).filter(|&i| self.units[i].alive() && self.units[i].engaged)
    }

    /// The order of this round and who gives it.
    pub(super) fn order_given(&self) -> Option<(usize, String)> {
        let d = self.standing().filter_map(|i| self.duty(i)).find(|d| {
            d.planned
                && (d.job == Job::Pin
                    || d.scheme != Scheme::Press && d.since == self.round && d.job != Job::Cover)
        })?;
        let minds: Vec<usize> = self
            .standing()
            .filter(|&i| self.units[i].speaks() && self.giving_way(i).is_none())
            .collect();
        let speaker = *minds
            .iter()
            .find(|&&i| self.units[i].leads())
            .or(minds.first())?;
        let hero = d.hero.map_or("them", |p| p.name());
        // A hero already cut off is there for the taking.
        let scheme = match d.scheme {
            Scheme::Isolate if d.since != self.round => Scheme::Press,
            s => s,
        };
        let line = match scheme {
            Scheme::Hold => "Hold the line! Let them come to us!".to_owned(),
            Scheme::Protect => {
                let ward = self
                    .standing()
                    .find(|&i| Some(self.units[i].key) == d.ward)?;
                if ward != speaker {
                    let line = format!("Get in front of {}!", self.units[ward].name());
                    return Some((speaker, line));
                }
                "To me! Keep them off me!".to_owned()
            }
            Scheme::Isolate => format!("Cut {hero} off from the others!"),
            Scheme::Withdraw => "Back! Fall back!".to_owned(),
            Scheme::Press => format!("Grab {hero}! Don't let go!"),
        };
        let own = self.units[speaker].faction();
        let own = own.and_then(|f| f.order(scheme, hero));
        Some((speaker, own.unwrap_or(line)))
    }

    pub(super) fn announce(&mut self) {
        let order = self.order_given();
        if let Some((i, line)) = &order {
            self.log(format!("{}: \"{line}\"", self.units[*i].name()));
            self.sound
                .voices
                .ask(&self.units[*i], acoustics::Line::Order);
        }
        let closing = self
            .standing()
            .filter_map(|i| self.duty(i))
            .find(|d| d.planned && d.scheme == Scheme::Isolate && d.since == self.round)
            .and_then(|d| d.hero);
        if let (None, Some(p)) = (order, closing) {
            self.log(format!("The pack closes around {}.", p.name()));
        }
        if let Some((i, t)) = self.hunter() {
            self.log(format!(
                "{} turns on the wounded {}.",
                self.units[i].name(),
                self.units[t].name()
            ));
        }
    }

    /// A cruel enemy after a hero who is close to falling.
    fn hunter(&self) -> Option<(usize, usize)> {
        self.standing().filter(|&i| self.cruel(i)).find_map(|i| {
            let hero = self.duty(i).filter(|d| d.job == Job::Strike)?.hero;
            let t = (0..self.team()).find(|&t| Some(self.called(t)) == hero)?;
            let v = &self.units[t];
            (v.alive() && v.f.wound_level() >= 4).then_some((i, t))
        })
    }

    pub(super) fn hunted(&self, t: usize) -> bool {
        self.hunter().is_some_and(|x| x.1 == t)
    }

    /// One enemy's plan in plain words, for its marker.
    pub(super) fn plan_text(&self, i: usize) -> Option<String> {
        self.plan_told(i).map(|p| p.0)
    }
    /// The plan and the reason for it.
    pub(super) fn plan_told(&self, i: usize) -> Option<(String, &'static str)> {
        let u = &self.units[i];
        if i < self.team() || u.acted || !u.engaged || !u.alive() {
            return None;
        }
        let tell = |plan: &str, why| Some((plan.to_owned(), why));
        if let Some(line) = self.omen_text(i) {
            return tell(line, "Something terrible follows. Get out of its way.");
        }
        if let Some(way) = self.giving_way(i) {
            return if way == nerve::Way::Yield {
                tell("Gives up the fight", "It sees no way to win.")
            } else {
                tell("Runs for its life", "Its nerve has broken.")
            };
        }
        if u.wild().rage > 0 {
            return tell("Has gone wild", "A power has taken its reason.");
        }
        if u.condition.nerve.adrift {
            return tell("Strikes at the nearest", "Its master is gone.");
        }
        if self.furious(i) {
            return tell("Wants revenge", "One of its own has fallen.");
        }
        let d = self.duty(i)?;
        let ward = self
            .units
            .iter()
            .find(|x| Some(x.key) == d.ward)
            .map(|x| x.name());
        let line = match (d.job, d.hero, ward) {
            (Job::Pin, Some(p), _) => format!("Means to hold {}", self.heads_for(i, p).name()),
            (Job::Strike | Job::Cover, Some(p), _) if self.team() > 1 => {
                format!("Goes for {}", self.heads_for(i, p).name())
            }
            (Job::Block, Some(p), _) => format!("Keeps help from {}", p.name()),
            (Job::Shield, _, Some(w)) => format!("Shields {w}"),
            (Job::Retreat, ..) => "Falls back".into(),
            (Job::Wait, ..) if d.planned => "Keeps the line".into(),
            _ => return None,
        };
        Some((line, d.reason()))
    }
}

impl Duty {
    /// Why it was told to do this, for a player who looks closely.
    fn reason(&self) -> &'static str {
        match self.job {
            Job::Pin => "A held victim is an easy target for the others.",
            Job::Cover => "It keeps you busy while the others fall back.",
            Job::Block => "Whoever stands alone falls sooner.",
            Job::Shield => "Its master must not be reached.",
            Job::Retreat => "They want to gather their strength.",
            Job::Wait => "They let you come to them.",
            Job::Strike if !self.planned => "It chose this target itself.",
            Job::Strike if self.scheme == Scheme::Isolate => "This one stands apart.",
            Job::Strike => "They strike the same target together.",
        }
    }
}

/// Fair play.
impl Gate {
    /// No hero takes more than half of the attacks while others can be
    /// reached, counting those already announced. The last field of a row
    /// says who can.
    pub(super) fn spread(&self, n: usize, rated: &mut [scorer::Quarry]) {
        // Whoever is spared anyway is nobody to go for instead.
        let open = |x: &&scorer::Quarry| x.4 && !self.spared(x.0);
        if self.cruel(n) || rated.iter().filter(open).count() < 2 {
            return;
        }
        let load = |t: usize| {
            let name = self.called(t);
            let due = self.units[self.team()..]
                .iter()
                .filter(|x| {
                    x.key != self.units[n].key
                        && x.alive()
                        && !x.acted
                        && x.condition.quarry == Some((self.round, name))
                })
                .count();
            usize::from(self.units[t].condition.pressed) + due
        };
        let all: usize = (0..self.team()).map(load).sum();
        let spare = usize::from(self.duty(n).is_some_and(|d| d.planned));
        // Somebody is always fair game: whoever was attacked least.
        let least = rated.iter().filter(open).map(|x| load(x.0)).min();
        let most = all.div_ceil(2).max(least.unwrap_or(0) + 1) + spare;
        for x in rated.iter_mut() {
            if load(x.0) + 1 > most {
                x.1 *= 0.02;
                x.3 = Why::Busy;
            }
        }
    }

    pub(super) fn count_press(&mut self, who: usize) {
        if std::mem::take(&mut self.units[who].condition.open) {
            let c = &mut self.units[HERO].condition;
            c.pressed = c.pressed.saturating_add(1);
        }
    }

    /// Lost the turn of the round before, began it held, or spent it on the
    /// answer to a blow.
    pub(super) fn denied_last(&self, i: usize) -> bool {
        let c = &self.units[i].condition;
        let last = c.denied.max(c.answered);
        last > 0 && last + 1 == self.round
    }

    /// A blow in this round cannot cost the next turn. `shake_off` sees to it.
    /// A strike that is still to come of an answer is a turn after all.
    pub(super) fn keeps_next(&self, i: usize) -> bool {
        let c = &self.units[i].condition;
        i < self.team()
            && (c.denied == self.round
                || c.answered == self.round && self.rules_of(i).queue.is_empty())
    }

    /// Nobody of the team goes two rounds without a turn. After a lost one the
    /// answer to a blow is free, and it holds until the own turn begins.
    pub(super) fn guards_free(&self) -> bool {
        self.phase == Phase::React
            && !self.hero().acted
            && self.rules.guard_step == 0
            && self.rules.queue.is_empty()
            && self.denied_last(HERO)
    }

    pub(super) fn just_denied(&self, i: usize) -> bool {
        let last = self.units[i].condition.denied;
        last > 0 && last + 1 >= self.round
    }

    /// At the start of a round. A blow never costs a hero two turns running.
    pub(super) fn shake_off(&mut self, i: usize) {
        if i >= self.team() || self.units[i].condition.dazed != self.round {
            return;
        }
        if self.denied_last(i) {
            self.units[i].condition.dazed = 0;
            self.log(format!(
                "{} shakes off the blow and keeps the turn.",
                self.units[i].name()
            ));
        } else {
            self.units[i].condition.denied = self.round;
        }
    }

    /// At the start of a turn. An enemy that only held a hero for the others
    /// lets go, and nobody is held for two of their own turns.
    pub(super) fn ease_hold(&mut self, i: usize) {
        let grip = self.rules.grip;
        if i >= self.team() {
            if grip.is_some_and(|g| !g.clinch && g.holder == i) {
                self.rules.grip = None;
                self.log(format!(
                    "{} lets go of {}.",
                    self.units[i].name(),
                    self.hero().name()
                ));
            }
            return;
        }
        let held = grip.is_some_and(|g| g.holder >= self.team());
        let bound = self.units[i].hostile().bound();
        let name = self.units[i].name();
        // The leap out of a shot ends on the ground. Getting up costs no
        // second turn.
        if self.units[i].condition.prone && self.denied_last(i) {
            self.units[i].condition.prone = false;
            self.log(format!("{name} is back up at once."));
        }
        if !held && !bound {
            return;
        }
        if !self.denied_last(i) {
            self.units[i].condition.denied = self.round;
            return;
        }
        if held {
            self.rules.grip = None;
            self.units[i].condition.bite_foe = None;
            self.log(format!("{name} breaks loose."));
        }
        if bound {
            self.units[i].hostile_mut().spell = None;
            self.log(format!("{name} shakes off the spell."));
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
