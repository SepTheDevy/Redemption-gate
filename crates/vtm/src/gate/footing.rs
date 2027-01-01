//! Where an enemy fights from: round a busy hero, behind cover, in a doorway.
//! A place is rated with the same numbers as the attack that follows it.
use super::*;
use choice::{Act, Why};
use scorer::weights;
use std::f32::consts::TAU;

/// Nobody walks closer past another fighter.
pub(super) const BODY: f32 = 45.;
/// Two fighters never share a place.
pub(super) const ROOM: f32 = 51.;
/// How much better another place has to be before anyone walks there.
const GAIN: f32 = 1.1;

/// What stands between an enemy and one hero. Four closes the lane.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Lane {
    pub hero: Person,
    /// In the way of the hero's shots.
    pub own: u8,
    /// In the way of the enemy's shots.
    pub foe: u8,
}

/// A doorway an enemy closes to the heroes.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Post {
    pub gap: nav::Gap,
    /// The way out for the heroes, with nobody of its own side beyond.
    pub exit: bool,
}

/// A place to attack from and the way there. An empty route stays put.
#[derive(Debug)]
struct Spot {
    route: Vec<Pos>,
    length: f32,
    worth: f32,
    side: u8,
    own: u8,
}

impl Unit {
    /// The risen dead walk straight at the living and think no further. So
    /// does a Vozhd.
    pub(super) fn mindless(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Resident(
                Corpse | BoneSword | BoneGreat | BoneBow | BoneWarden | Entombed | Vozhd
            )
        )
    }

    /// Rushes straight at the nearest throat. Hunters, scouts, beasts and
    /// anyone with a head of their own look for a way round.
    fn headlong(&self) -> bool {
        self.mindless()
            || self.kind == Kind::WarGhoul
            || matches!(
                self.role,
                Role::Guard | Role::Sentry | Role::Carrier | Role::Feeder
            )
    }

    /// Bred, sworn or paid to keep a post.
    fn sentinel(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Szlachta
                | Kind::Captain
                | Kind::WarGhoul
                | Kind::Resident(
                    RevenantGuard
                        | TeutonSword
                        | TeutonHammer
                        | TeutonMace
                        | SwordGhoul
                        | GreatGhoul
                        | AxeGhoul
                        | WatchBlade
                        | WatchPole
                        | Warden
                        | LeopoldGuard
                        | GioPipe
                        | GioBat
                        | GioFist
                        | VenPipe
                        | VenBat
                )
        )
    }
}

impl Gate {
    /// What lies between an enemy and a hero, as last counted.
    pub(super) fn lane(&self, who: usize, to: usize) -> Option<Lane> {
        let name = self.units[to].person.unwrap_or_default();
        let lanes = &self.units[who].condition.lanes;
        lanes.iter().find(|l| l.hero == name).copied()
    }

    /// Better ground for the attack already settled, once a turn and before
    /// the first step.
    pub(super) fn take_ground(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        let u = &self.units[who];
        if self.map.faces.is_empty()
            || self.remaining < 0.5 * METRE
            || self.bound(who)
            || u.condition.prone
            || u.mindless()
            || self.stepped(who)
            || self.on_duty(who)
            || self.offense(who, kind, HERO).attack_pool(kind) == 0
        {
            return false;
        }
        if kind.ranged() {
            self.take_vantage(h, who, kind)
        } else {
            !self.units[who].headlong() && self.go_round(h, who, kind)
                || self.run_for_cover(h, who, kind)
        }
    }

    /// Another enemy keeps this hero busy from the front.
    fn occupied(&self, who: usize) -> bool {
        let hero = self.hero();
        let foes = self.units.iter().enumerate().skip(self.team());
        foes.into_iter().any(|(i, x)| {
            i != who
                && x.alive()
                && x.engaged
                && !x.condition.prone
                && distance(x.at, hero.at) <= 2.5 * METRE
                && hero.condition.flank(x.at, hero.at) == 0
        })
    }

    /// Whether anyone else already stands there.
    pub(super) fn taken(&self, who: usize, at: Pos, room: f32) -> bool {
        let mut others = self.units.iter().enumerate();
        others.any(|(i, x)| i != who && x.alive() && distance(x.at, at) < room)
    }

    /// The plain way to this attack, then the nearest places at the hero's
    /// side and back, both ways round.
    /// With `ranks` only the nearest places beside a brother count.
    fn ways_round(&self, h: &Handle, who: usize, kind: Attack, ranks: bool) -> Vec<Spot> {
        let (from, hero) = (self.units[who].at, self.hero());
        let centre = hero.at;
        let reach = kind.range(self.units[who].attack_weapon()) * METRE;
        let mut plain = Vec::new();
        if !self.can_hit(h, who, HERO, kind) {
            let tree = self.map.tree(from);
            match self.melee_route(h, &tree, from, Some(who), HERO, reach) {
                Some(way) if nav::length(from, &way) <= self.remaining => plain = way,
                _ => return Vec::new(),
            }
        }
        let start = plain.last().copied().unwrap_or(from);
        let walked = nav::length(from, &plain);
        let side = |p: Pos| hero.condition.flank(p, centre);
        let radius = distance(start, centre).clamp(46., (reach - 3.).max(46.));
        let angle = (start[1] - centre[1]).atan2(start[0] - centre[0]);
        let mut ways = vec![Spot {
            route: plain.clone(),
            length: walked,
            worth: 0.,
            side: side(start),
            own: 0,
        }];
        for turn in [1., -1.] {
            let (mut route, mut last) = (plain.clone(), start);
            let (mut length, mut most) = (walked, side(start));
            for n in 1..=12u8 {
                let (s, c) = (angle + turn * f32::from(n) * TAU / 24.).sin_cos();
                let raw = [centre[0] + c * radius, centre[1] + s * radius, centre[2]];
                let p = self.map.locate(raw).1;
                let mid = nav::mix(last, p, 0.5);
                length += distance(last, p);
                if length > self.remaining
                    || distance(p, raw) > 22.
                    || distance(p, centre) > reach - 0.1
                    || distance(self.map.locate(mid).1, mid) > 10.
                    || self.taken(who, p, BODY)
                    || self.map.sealed(last, p)
                    || !self.map.sight(h, last, p)
                    || !self.map.sight(h, p, centre)
                {
                    break;
                }
                route.push(p);
                last = p;
                if ranks && self.beside(who, p) {
                    let (worth, own) = (0., 0);
                    ways.push(Spot {
                        side: side(p),
                        route,
                        length,
                        worth,
                        own,
                    });
                    break;
                }
                if side(p) > most {
                    most = side(p);
                    ways.push(Spot {
                        route: route.clone(),
                        length,
                        worth: 0.,
                        side: most,
                        own: 0,
                    });
                }
            }
        }
        ways
    }

    /// The worth of an attack from another place, after the walk there.
    fn worth_at(&mut self, who: usize, kind: Attack, spot: &Spot, foe: Option<u8>) -> f32 {
        let hero = self.hero().person.unwrap_or_default();
        let u = &mut self.units[who];
        let c = &u.condition;
        let was = (u.at, c.moved, c.lanes.clone(), c.cover);
        u.at = spot.route.last().copied().unwrap_or(u.at);
        u.condition.moved += spot.length;
        if let Some(foe) = foe {
            // Cover also makes the shot out of it harder.
            let own = spot.own;
            u.condition.lanes = vec![Lane { hero, own, foe }];
            u.condition.cover = own;
        }
        let worth = self.worth(who, HERO, kind).0;
        let u = &mut self.units[who];
        let c = &mut u.condition;
        (u.at, c.moved, c.lanes, c.cover) = was;
        if spot.length >= METRE {
            self.less_walk(who, worth)
        } else {
            worth
        }
    }

    /// The first night and the first mine floor, where nobody has learnt to
    /// watch their back yet.
    pub(super) fn first_steps(&self) -> bool {
        use prague::Room::{Mines, Night};
        self.campaign.floor == 1 && matches!(self.campaign.journey.room, Night | Mines)
    }

    /// A knight attacks from a brother's side, not from the flank.
    fn close_ranks(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        let mut ways = self.ways_round(h, who, kind, true).into_iter();
        let from = self.units[who].at;
        let straight = ways.next();
        if straight.is_none_or(|w| self.beside(who, w.route.last().copied().unwrap_or(from))) {
            return false;
        }
        let Some(way) = ways.min_by(|a, b| a.length.total_cmp(&b.length)) else {
            return false;
        };
        if !self.set_out(h, who, way.route, Goal::Spot) {
            return false;
        }
        self.message(format!("{} closes ranks.", self.units[who].name()));
        true
    }

    /// Step round a hero whom somebody else keeps busy.
    fn go_round(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        if self.units[who].faction() == Some(faction::Faction::Teutons) && !self.first_steps() {
            return self.close_ranks(h, who, kind);
        }
        let pressed = self.under_pressure(who);
        if !self.occupied(who) && !self.slips(who) && !pressed {
            return false;
        }
        let mut ways = self.ways_round(h, who, kind, false);
        if self.first_steps() {
            ways.retain(|w| w.side < 2);
        }
        if ways.len() < 2 {
            return false;
        }
        for way in &mut ways {
            way.worth = self.worth_at(who, kind, way, None);
            if pressed {
                let at = way.route.last().copied().unwrap_or(self.units[who].at);
                let flanked = self.units[1..self.team()]
                    .iter()
                    .any(|u| u.alive() && distance(u.at, at) < 2. * METRE);
                if flanked {
                    way.worth *= 0.6;
                }
            }
        }
        let worth: Vec<f32> = ways.iter().map(|w| w.worth).collect();
        let temper = self.temper(who, 0.8);
        let Some(n) = self.wits.pick(&weights(&worth, temper)).filter(|&n| n > 0) else {
            return false;
        };
        let way = ways.swap_remove(n);
        if !self.set_out(h, who, way.route, Goal::Spot) {
            return false;
        }
        let (name, hero) = (self.units[who].name(), self.hero().name());
        self.message(if way.side == 2 {
            format!("{name} goes round behind {hero}.")
        } else {
            format!("{name} comes at {hero} from the side.")
        });
        true
    }

    /// Half a hero's stride at most, so that a blade catches up.
    pub(super) fn stride(&self) -> f32 {
        let chase = (0..self.team())
            .filter(|&i| self.units[i].alive())
            .map(|i| self.walk_metres(i))
            .fold(0., f32::max);
        self.remaining.min(6. * METRE).min(chase * METRE / 2.)
    }

    /// The nearest living hero to a place.
    pub(super) fn nearest_hero(&self, at: Pos) -> f32 {
        self.units[..self.team()]
            .iter()
            .filter(|u| u.alive())
            .map(|u| distance(u.at, at))
            .fold(f32::INFINITY, f32::min)
    }

    /// A better place to shoot from within a short walk: an open lane, cover
    /// against the hero's own shots and some room from the blades.
    fn vantage(&mut self, h: &Handle, who: usize, kind: Attack) -> Option<Spot> {
        let (from, to) = (self.units[who].at, self.hero().at);
        let (tall, high) = (self.units[who].kind.height(), self.hero().kind.height());
        let weapon = self.units[who].attack_weapon();
        let shoots = self.primary().fire().is_some() || self.primary().bow();
        let stride = self.stride();
        let tree = self.map.tree(from);
        let stay = Spot {
            route: Vec::new(),
            length: 0.,
            worth: 0.,
            side: 0,
            own: 0,
        };
        let gun = kind.fire().is_some() || kind.launcher();
        let mut spots = vec![(stay, self.obstructions(h, from, tall, to, high))];
        for n in 0..48u8 {
            let (s, c) = (f32::from(n / 3) * TAU / 16.).sin_cos();
            let far = stride * [0.95, 0.65, 0.35][usize::from(n % 3)];
            let raw = [from[0] + c * far, from[1] + s * far, from[2]];
            let p = self.map.locate(raw).1;
            if distance(p, from) < 0.5 * METRE
                || self.taken(who, p, ROOM)
                || kind
                    .range_penalty(weapon, distance(p, to) / METRE)
                    .is_none()
            {
                continue;
            }
            let Some(route) = self.map.route(&tree, from, p) else {
                continue;
            };
            let length = nav::length(from, &route);
            if length > self.remaining
                || length > stride + METRE
                || !self.clear_way(who, from, &route)
            {
                continue;
            }
            let foe = self.obstructions(h, p, tall, to, high);
            if gun && foe >= 4 || !gun && !self.map.sight(h, p, to) {
                continue;
            }
            let spot = Spot {
                route,
                length,
                worth: 0.,
                side: 0,
                own: 0,
            };
            spots.push((spot, foe));
        }
        let ready = self.can_hit(h, who, HERO, kind);
        let pressed = self.under_pressure(who);
        for (n, (spot, foe)) in spots.iter_mut().enumerate() {
            if n == 0 && !ready {
                continue;
            }
            let p = spot.route.last().copied().unwrap_or(from);
            spot.own = self.obstructions(h, to, high, p, tall).min(3);
            let room = match self.nearest_hero(p) / METRE {
                r if pressed && r < 3. => 0.35,
                r if pressed && r < 5. => 0.7,
                r if r < 2. => 0.6,
                r if r < 4. => 0.85,
                _ => 1.,
            };
            let hidden = if shoots || pressed {
                1. + 0.25 * f32::from(spot.own)
            } else {
                1.
            };
            spot.worth = self.worth_at(who, kind, spot, Some((*foe).min(3))) * hidden * room;
        }
        let bar = spots[0].0.worth * GAIN;
        spots.retain(|(s, _)| !s.route.is_empty() && s.worth > bar);
        let worth: Vec<f32> = spots.iter().map(|(s, _)| s.worth).collect();
        let temper = self.temper(who, 0.85);
        let n = self.wits.pick(&weights(&worth, temper))?;
        Some(spots.swap_remove(n).0)
    }

    /// Walk to a better firing place and shoot from there.
    fn take_vantage(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        let Some(spot) = self.vantage(h, who, kind) else {
            return false;
        };
        if !self.set_out(h, who, spot.route, Goal::Spot) {
            return false;
        }
        let name = self.units[who].name();
        self.message(if spot.own >= 2 {
            format!("{name} takes cover to shoot.")
        } else {
            format!("{name} looks for a better shot.")
        });
        true
    }

    /// A gunman who hangs back takes a firing place instead of circling.
    pub(super) fn reposition(&mut self, h: &Handle, who: usize) -> bool {
        if self.map.faces.is_empty() || self.units[who].mindless() || self.stepped(who) {
            return false;
        }
        let Some(&kind) = self.shots(who).first() else {
            return false;
        };
        let Some(spot) = self.vantage(h, who, kind) else {
            return false;
        };
        if !self.set_out(h, who, spot.route, Goal::Circle) {
            return false;
        }
        self.message(format!(
            "{} looks for a better shot.",
            self.units[who].name()
        ));
        self.turned(who, Act::Circle, Why::Vantage);
        true
    }

    /// Under a gun or a bow and too far away to strike: the next cover on the
    /// way there.
    fn run_for_cover(&mut self, h: &Handle, who: usize, kind: Attack) -> bool {
        let (from, to) = (self.units[who].at, self.hero().at);
        if !self.under_aim(from) {
            return false;
        }
        let (tall, high) = (self.units[who].kind.height(), self.hero().kind.height());
        let reach = kind.range(self.units[who].attack_weapon()) * METRE;
        let tree = self.map.tree(from);
        let Some(way) = self.map.route(&tree, from, to) else {
            return false;
        };
        if nav::length(from, &way) - reach <= self.remaining {
            return false;
        }
        for n in 0..30u8 {
            let far = self.remaining * (0.95 - 0.05 * f32::from(n / 3));
            let (p, q) = (
                nav::along(from, &way, far),
                nav::along(from, &way, far - 20.),
            );
            let (x, y) = (p[0] - q[0], p[1] - q[1]);
            let off = [0., 55., -55.][usize::from(n % 3)] / x.hypot(y).max(0.1);
            let p = self.map.locate([p[0] - y * off, p[1] + x * off, p[2]]).1;
            if distance(p, to) + METRE > distance(from, to)
                || self.taken(who, p, ROOM)
                || self.obstructions(h, to, high, p, tall) < 2
            {
                continue;
            }
            let Some(route) = self.map.route(&tree, from, p) else {
                continue;
            };
            if nav::length(from, &route) <= self.remaining
                && self.clear_way(who, from, &route)
                && self.set_out(h, who, route, Goal::Cover)
            {
                self.message(format!("{} runs for cover.", self.units[who].name()));
                return true;
            }
        }
        false
    }

    /// A doorway this enemy can reach and close: one that keeps the heroes
    /// from its own side, or else their way out. It keeps the one it has.
    pub(super) fn doorway(&self, who: usize) -> Option<Post> {
        let u = &self.units[who];
        if self.map.faces.is_empty()
            || !u.has_mind()
            || u.beast()
            || u.kind == Kind::Resident(Resident::Cobra)
            || u.condition.crippled > 0
        {
            return None;
        }
        let (from, stride) = (u.at, self.walk_metres(who) * METRE);
        let near = |g: &nav::Gap| self.nearest_hero(g.at) <= 14. * METRE;
        let mut gaps = self.map.openings(from, stride).filter(near).peekable();
        gaps.peek()?;
        let tree = self.map.tree(from);
        // The way from here to everyone else, once for all doorways.
        let ways: Vec<Option<Vec<Pos>>> = (0..self.units.len())
            .map(|i| {
                let x = &self.units[i];
                let counts = i != who && x.alive() && (i < self.team() || x.engaged);
                counts.then(|| self.map.route(&tree, from, x.at)).flatten()
            })
            .collect();
        let held = u.condition.post;
        gaps.filter_map(|gap| {
            let exit = self.shuts(from, &gap, &ways)?;
            let room = self.nearest_hero(gap.at);
            let free = (1.2 * METRE).max(gap.half() + 22.);
            let way = self.map.route(&tree, from, gap.at)?;
            (room >= free
                && (room <= 8. * METRE || !exit)
                && nav::length(from, &way) <= stride
                && !self.taken(who, gap.at, ROOM)
                && !self.under_aim(gap.at)
                && self.clear_way(who, from, &way))
            .then_some((held.is_some_and(|p| p.gap == gap), !exit, room, gap))
        })
        .max_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(b.2.total_cmp(&a.2)))
        .map(|(_, inner, _, gap)| Post { gap, exit: !inner })
    }

    /// Whether every hero is on one side of an opening, and then whether
    /// nobody else of the enemy's is on the other. The ways start at `from`.
    fn shuts(&self, from: Pos, gap: &nav::Gap, ways: &[Option<Vec<Pos>>]) -> Option<bool> {
        let inside = distance(from, gap.at) < gap.half() && gap.side(from).abs() < 25.;
        let beyond = |way: &Vec<Pos>| {
            if inside {
                return gap.side(nav::along(from, way, 60.)) > 0.;
            }
            let mut last = from;
            let crossings = way.iter().filter(|&&p| {
                let through = gap.crossed(last, p).is_some();
                last = p;
                through
            });
            crossings.count() % 2 == 1
        };
        let mut side = None;
        for i in (0..self.team()).filter(|&i| self.units[i].alive()) {
            let there = beyond(ways[i].as_ref()?);
            if *side.get_or_insert(there) != there {
                return None;
            }
        }
        let side = side?;
        let friend = |way: &Vec<Pos>| beyond(way) != side;
        Some(!ways[self.team()..].iter().flatten().any(friend))
    }

    /// Whether an enemy who would only wait takes a doorway instead. Closing
    /// the way out is for those who keep posts, and now and then for others.
    pub(super) fn takes_post(&mut self, who: usize) -> Option<Post> {
        let post = self.doorway(who)?;
        let u = &self.units[who];
        let keen = !post.exit || u.sentinel() || u.condition.post.is_some();
        (keen || self.wits.index(4) == 0).then_some(post)
    }

    /// Walk into the doorway, or stay in it.
    pub(super) fn hold_door(&mut self, h: &Handle, who: usize) {
        let post = self.doorway(who);
        self.units[who].condition.post = post;
        let Some(post) = post else {
            self.take_guard(h, Why::Passed);
            return;
        };
        if self.in_place(who) {
            self.finish_hold(h);
        } else if self.walk_to(h, who, post.gap.at, Goal::Hold) {
            let name = self.units[who].name();
            self.message(if post.exit {
                format!("{name} moves to block the way out.")
            } else {
                format!("{name} moves to hold the doorway.")
            });
        } else {
            self.units[who].condition.post = None;
            self.take_guard(h, Why::Passed);
        }
    }

    pub(super) fn finish_hold(&mut self, h: &Handle) {
        let who = self.current();
        let job = self.job(who).filter(|_| self.on_duty(who));
        if job.is_some() && self.hero_near(h, who) {
            self.settle_attack(h, who, false);
            self.enemy_attack(h);
            return;
        }
        let why = match self.units[who].condition.post {
            Some(_) if job == Some(pack::Job::Block) && self.in_place(who) => Why::Blocks,
            Some(_) if job.is_some() && self.in_place(who) => Why::Shields,
            Some(p) if self.in_place(who) => {
                if p.exit {
                    Why::Exit
                } else {
                    Why::Doorway
                }
            }
            _ => {
                self.units[who].condition.post = None;
                Why::Passed
            }
        };
        self.take_guard(h, why);
    }

    /// Whether this enemy stands in the doorway it chose.
    pub(super) fn in_place(&self, i: usize) -> bool {
        let u = &self.units[i];
        let post = u.condition.post;
        post.is_some_and(|p| distance(p.gap.at, u.at) < 0.4 * METRE)
    }

    /// Whether this enemy closes its doorway right now.
    pub(super) fn holds_door(&self, i: usize) -> bool {
        let u = &self.units[i];
        i >= self.team()
            && self.in_place(i)
            && u.alive()
            && u.engaged
            && !u.condition.prone
            && !self.bound(i)
            && u.wild().rage == 0
            && u.wild().pacified == 0
    }

    /// Where a hero's way ends in front of a held doorway. The guard itself
    /// can always be reached.
    pub(super) fn barred(&self, from: Pos, way: &[Pos], goal: Goal) -> Option<(usize, Vec<Pos>)> {
        let aim = match goal {
            Goal::Enemy(i) | Goal::Strike(i, _) => Some(i),
            _ => None,
        };
        let posts: Vec<(usize, nav::Gap)> = (self.team()..self.units.len())
            .filter(|&i| Some(i) != aim && self.holds_door(i))
            .filter_map(|i| Some((i, self.units[i].condition.post?.gap)))
            .collect();
        let (mut last, mut gone) = (from, 0.);
        for &end in way {
            let shut = posts
                .iter()
                .filter_map(|(i, gap)| Some((gap.crossed(last, end)?, *i)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((t, i)) = shut {
                let (at, mut far) = (self.units[i].at, gone + distance(last, end) * t);
                while far > 0. && distance(nav::along(from, way, far), at) < BODY + 7. {
                    far -= 8.;
                }
                return Some((i, nav::part(from, way, far.max(0.))));
            }
            gone += distance(last, end);
            last = end;
        }
        None
    }
}

#[cfg(test)]
mod tests;
