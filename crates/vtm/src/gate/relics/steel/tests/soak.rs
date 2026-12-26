//! Whole fights with all three. The player does anything the game allows, and
//! after every step what was said is held against what happened.
use super::*;
use resume::tests::holds;
use series::Series;
use std::cell::RefCell;
use vitae::Power;
use vtm_game::rpg::dark_ages::Location;
use wonders::Gift;

/// Dice for what the player does. The fight has its own.
struct Whim(u64);
impl Whim {
    fn below(&mut self, n: usize) -> usize {
        let next = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d);
        self.0 = next.wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % n
    }
    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

/// A blow, and who struck whom. Slots change, names do not.
type Done = (Option<Person>, Option<Person>, Blow);
thread_local! {
    static BLOWS: RefCell<Vec<Done>> = const { RefCell::new(Vec::new()) };
}
/// Heroes strike hard and foes only scratch, so many die and the fight lasts.
fn rough() -> Watch {
    BLOWS.take();
    probe(Script {
        strike: Some(|g, hit, s| {
            let victim = if s.counter { hit.who } else { hit.to };
            if s.connected && victim >= g.team() {
                s.lost += 2;
            } else if hit.who >= g.team() {
                s.lost = s.lost.min(u8::from(g.round.is_multiple_of(3)));
            }
        }),
        settled: Some(|g, _, b| {
            let done = (person(g, b.who), person(g, b.to), b.clone());
            BLOWS.with_borrow_mut(|all| all.push(done));
        }),
        ..Default::default()
    })
}

/// What the forecast of one blow has said.
struct Said {
    me: Option<Person>,
    /// It was about the parry of a blow, not about his own.
    guard: bool,
    /// The next body of the axe. Its name is missing when it is still open.
    body: Option<Option<String>>,
    pulls: bool,
}
/// How often everything has happened, so nothing is tested that never comes up.
#[derive(Debug, Default)]
struct Tally {
    named: u32,
    open: u32,
    first: u32,
    friend: u32,
    foe: u32,
    countered: u32,
    lost: u32,
    stuck: u32,
    pulled: u32,
    late: u32,
    second: u32,
    saved: u32,
    won: u32,
}

struct Soak {
    g: Gate,
    h: Handle,
    watch: Watch,
    whim: Whim,
    /// The wearers of the ring, the axe and the blades.
    ring: Option<Person>,
    axe: Option<Person>,
    blades: Option<Person>,
    /// The fight can be saved, and it is played on from its saves.
    saves: bool,
    reload: bool,
    /// Who used the last place in the line. A foe has no name.
    last: Option<Option<Person>>,
    led: u32,
    threw: u32,
    said: Option<Said>,
    /// The guard of the axe's wearer was called with a word about the axe.
    warned: bool,
    driven: Option<String>,
    story: Vec<String>,
    tally: Tally,
}
impl Soak {
    fn new(seed: u64, reload: bool) -> Self {
        let mut whim = Whim(seed);
        let elder = seed.is_multiple_of(7);
        let mut foes = vec![SWORD, CORPSE, CORPSE, Kind::Resident(Resident::Archivist)];
        if elder {
            foes[1] = Kind::Resident(Resident::Vukodlak);
        }
        foes.truncate(2 + whim.below(3));
        let (mut g, h) = fight(&foes);
        g.rng = seed;
        // Both can buy one more action for the end of a round.
        let c = &mut g.campaign;
        c.journey.vitae.as_mut().unwrap().celerity = 1;
        c.party.others[0].vitality.as_mut().unwrap().celerity = 1;
        let (axe, ring) = (whim.below(2), whim.below(2));
        wear(&mut g, &h, axe, EvilAxe);
        wear(&mut g, &h, 1 - axe, SisterBlades);
        wear(&mut g, &h, ring, LongCount);
        if seed.is_multiple_of(3) {
            // An old technique in the axe gives a second swing as well.
            let bag = g.kit_bag_mut(axe);
            let own = bag.pieces.0.iter().find(|p| p.item == EvilAxe).copied();
            let own = own.unwrap();
            let again = |s: &Item| own.setting(*s).is_some_and(|r| r.gift == Gift::Again);
            let gem = Item::ALL.iter().copied().find(again).unwrap();
            bag.add(gem, 1);
            assert!(bag.socket(own.mark, gem));
            g.refit(&h, axe);
        }
        if seed.is_multiple_of(2) {
            // Far apart, so many blows begin with a walk.
            let mut free: Vec<_> = (0..81).collect();
            for u in &mut g.units {
                let n = free.swap_remove(whim.below(free.len()));
                u.at = [n % 9, n / 9, 4].map(|n| 60. * n as f32 - 240.);
            }
        }
        let who = |i| person(&g, i);
        let (ring, axe, blades) = (who(ring), who(axe), who(1 - axe));
        Self {
            g,
            h,
            watch: rough(),
            whim,
            ring,
            axe,
            blades,
            saves: !elder,
            reload,
            last: None,
            led: 0,
            threw: 0,
            said: None,
            warned: false,
            driven: None,
            story: Vec::new(),
            tally: Tally::default(),
        }
    }
    fn state(&self) -> String {
        let g = &self.g;
        let last: Vec<_> = self.story.iter().rev().take(12).collect();
        format!(
            "round {} turn {} of {:?}, {:?}: {}\n{last:#?}",
            g.round, g.turn, g.order, g.phase, g.note
        )
    }

    fn run(mut self) -> Self {
        for _ in 0..4000 {
            if matches!(self.g.phase, Phase::Explore | Phase::Defeat) || self.g.round > 14 {
                self.end();
                return self;
            }
            self.step();
        }
        panic!("this fight never ends, {}", self.state());
    }
    fn step(&mut self) {
        let me = person(&self.g, HERO);
        let due = self.g.rules.extra.filter(|_| self.g.compelled());
        let mine = matches!(self.g.phase, Phase::Player | Phase::React) && self.g.ready();
        if mine {
            self.look();
        }
        match self.g.phase {
            Phase::Player if mine && due.is_none() => self.play(),
            Phase::React if mine => self.answer(),
            _ => self.g.advance(&self.h, 10_000),
        }
        if let Some(a) = due {
            let to = self.g.pending.as_ref().map(|p| p.to);
            assert_eq!(to, Some(a.target), "the swing is due, {}", self.state());
        }
        let mut lines = std::mem::take(&mut self.g.history);
        lines.reverse();
        self.story.extend(lines.iter().cloned());
        let rounds = self.hear(me);
        self.follow(&lines);
        self.count(rounds);
    }
    /// Every decision can be saved, and the save goes on where it stopped.
    fn look(&mut self) {
        let now = self.whim.below(6) == 0;
        if !self.saves {
            return;
        }
        assert!(self.g.can_save_turn(), "{}", self.state());
        let saved = self.g.turn_snapshot().unwrap();
        assert!(holds(&saved), "{}", self.state());
        if now && self.reload {
            reloaded(&mut self.g);
            self.tally.saved += 1;
        }
    }

    fn play(&mut self) {
        let g = &mut self.g;
        let foes: Vec<usize> = (g.team()..g.units.len())
            .filter(|&i| g.units[i].alive() && g.units[i].engaged)
            .collect();
        let (to, other) = (self.whim.one(&foes), self.whim.one(&foes));
        // A blade to pull out is a reason to go there.
        let stuck = foes.iter().copied().find(|&i| memory(g, i).blade.is_some());
        let to = stuck.filter(|_| self.whim.below(4) > 0).unwrap_or(to);
        g.target = Some(to);
        let blood = g.campaign.journey.vitae.unwrap();
        if self.whim.below(8) == 0 && g.physical_reason(Power::Celerity, blood).is_none() {
            g.physical_power(Power::Celerity);
        }
        let step = |k, i| Some(Step::Attack(k, Some(i)));
        let parry = Defense::Parry(0);
        let guard = Some(Step::Guard(parry));
        let two = |a, b| Plan::Series(Series([a, b, None, None]));
        let head = Attack::Called(Delivery::Throw, Location::Head, false);
        let plans = [
            single(Attack::Strike),
            single(Attack::Strike),
            single(Attack::Strike),
            single(Attack::Kick),
            single(Attack::Sweep),
            single(Attack::Tackle),
            single(Attack::Clinch),
            single(Attack::Crush),
            single(Attack::Head),
            single(Attack::Throw),
            single(Attack::Throw),
            single(Attack::Throw),
            single(head),
            Plan::Delay,
            Plan::Delay,
            Plan::Delay,
            Plan::Guard(parry),
            Plan::Guard(Defense::Dodge(0)),
            Plan::Pair(parry, Attack::Strike),
            two(step(Attack::Throw, to), guard),
            two(guard, step(Attack::Throw, to)),
            two(step(Attack::Throw, to), step(Attack::Strike, other)),
            two(step(Attack::Strike, other), step(Attack::Throw, to)),
            Plan::Feint,
            Plan::Prone,
            Plan::Rise(false),
            Plan::Rise(true),
            Plan::Release,
            Plan::Escape,
        ];
        let choice = (0..8)
            .map(|_| self.whim.one(&plans))
            .find(|&p| self.g.can_plan(p));
        match choice {
            Some(p) if !self.g.hero().acted => {
                self.said = self.forecast(p);
                self.warn(p);
                self.g.declare(&self.h, p);
            }
            _ => {
                self.said = None;
                self.g.relic_pass();
                self.g.end_turn();
            }
        }
    }
    fn answer(&mut self) {
        let d = self.whim.one(&[
            Defense::Parry(0),
            Defense::Parry(0),
            Defense::Dodge(0),
            Defense::Block(0),
            Defense::None,
        ]);
        if self.g.can_guard(d, 0) {
            self.said = self.forecast(Plan::Guard(d));
            self.warn(Plan::Guard(d));
            self.g.defend(&self.h, d);
        } else {
            self.said = None;
            self.g.enemy_swing(&self.h);
        }
    }
    /// A guard stands until his next turn, so its words are kept as long.
    fn warn(&mut self, p: Plan) {
        if person(&self.g, HERO) == self.axe {
            let words = self.g.relic_words(p, self.g.plan_target());
            self.warned = words.iter().any(|l| l.contains("then strikes"));
        }
    }
    /// Nobody knows what the others of a tie do first.
    fn forecast(&self, p: Plan) -> Option<Said> {
        let g = &self.g;
        let now = matches!(p, Plan::Single(_)) || g.phase == Phase::React;
        if !now || !g.rules.effects.is_empty() || g.tied(g.turn, g.turn + 1) {
            return None;
        }
        let words = g.relic_words(p, g.plan_target());
        let body = words.iter().find_map(|l| {
            let name = l.strip_prefix("Kill: then strikes ");
            let open = l.starts_with("First kill: ").then_some(None);
            name.map(|n| Some(n.trim_end_matches('.').to_string()))
                .or(open)
        });
        let pulls = words.iter().any(|l| l.starts_with("Pulls the blade out"));
        if let (Plan::Single(k), Some(to)) = (p, g.plan_target()) {
            // Nothing is said about a blow that rolls no damage at all.
            let f = g.attack_profile(k, to);
            // A hold can give a row of its own.
            let blade = matches!(f.mods.relic.damage, Some(("Blade in the wound", _)));
            let row = blade && k.damage_pool(f, 1) > 0;
            assert_eq!(row, pulls, "{p:?} {words:?} {}", self.state());
        }
        let me = person(g, HERO);
        let guard = matches!(p, Plan::Guard(_));
        Some(Said {
            me,
            guard,
            body,
            pulls,
        })
    }

    /// The ring by its own words: the last one goes first, never twice running.
    fn hear(&mut self, me: Option<Person>) -> bool {
        let mut rounds = false;
        for call in self.watch.calls() {
            let words: Vec<_> = call.split(' ').collect();
            let n: u32 = words.get(1).map_or(0, |n| n.parse().unwrap());
            match words[..] {
                ["turn", _, "Regular"] => {
                    let hero = (n as usize) < self.g.team();
                    assert!(!hero || n == 0);
                    self.last = Some(me.filter(|_| hero));
                }
                ["turn", _, "Late"] => self.tally.late += 1,
                ["round", _] => {
                    rounds = true;
                    let i = slot(&self.g, self.ring);
                    let u = &self.g.units[i];
                    let last = self.last.take() == Some(self.ring);
                    let rests = self.led > 0 && self.led + 1 == n;
                    let went = u.condition.relics.early == n;
                    let due = last && !rests && u.condition.dazed != n;
                    assert_eq!(went, due, "round {n}, last {last}, {}", self.state());
                    if went {
                        self.led = n;
                        self.tally.first += 1;
                        assert!(n < self.g.round || self.g.order[0] == i, "{}", self.state());
                    }
                }
                _ => {}
            }
        }
        rounds
    }
    /// The blows of this step against their forecast.
    fn follow(&mut self, lines: &[String]) {
        let after = |text: &str| {
            let mut found = lines.iter().filter_map(|l| l.split_once(text));
            let one = found.next().map(|(_, name)| name.to_string());
            assert!(found.next().is_none(), "{lines:?}");
            one
        };
        let drove = after("When the round ends it strikes ");
        let pulled = after("Pulls the blade out of ").is_some();
        self.tally.pulled += u32::from(pulled);
        self.tally.second += u32::from(after("Second swing queued").is_some());
        self.tally.stuck += u32::from(after("The blade stays in ").is_some());
        self.tally.lost += u32::from(lines.iter().any(|l| {
            l.contains("The extra strike is lost") || l.contains("The strike finds no way")
        }));
        for (who, whom, b) in BLOWS.take() {
            if b.by == Some(EvilAxe) {
                let name = whom.map_or(b.to, |p| slot(&self.g, Some(p)));
                assert_eq!(self.driven, Some(self.g.log_name(name)), "{}", self.state());
                assert!(who == self.axe && (whom.is_none() || !b.killed));
                self.tally.friend += u32::from(whom.is_some());
                self.tally.foe += u32::from(whom.is_none());
                continue;
            }
            if throws(b.kind) && who.is_some() {
                assert_eq!(who, self.blades);
                assert_ne!(self.threw, self.g.round, "two throws, {}", self.state());
                self.threw = self.g.round;
            }
            if b.s.counter && b.killed && drove.is_some() {
                assert!(self.warned && whom == self.axe, "{}", self.state());
                self.tally.countered += 1;
            }
            let mine = |s: &mut Said| s.me == if s.guard { whom } else { who };
            if let Some(said) = self.said.take_if(mine) {
                match said.body.filter(|_| b.killed) {
                    Some(None) => self.tally.open += 1,
                    Some(name) => {
                        self.tally.named += 1;
                        assert_eq!(drove, name, "{:?}, {}", b.kind, self.state());
                    }
                    None => assert_eq!(drove, None, "{:?}, {}", b.kind, self.state()),
                }
                let rolled = !b.s.damage.dice.is_empty() || b.s.damage.successes > 0;
                let pulls = said.pulls && b.s.connected && !b.s.counter && rolled;
                assert_eq!(pulled, pulls, "{:?}, {}", b.kind, self.state());
            }
        }
        if drove.is_some() {
            assert!(self.driven.is_none(), "twice, {}", self.state());
            self.driven = drove;
        }
    }
    /// The blades are where they belong.
    fn count(&self, rounds: bool) {
        let g = &self.g;
        let bag = g.kit_bag(slot(g, self.blades));
        assert!(bag.worn(SisterBlades) && bag.count(SisterBlades) == 1 && bag.valid());
        assert_eq!(g.campaign.stash[SisterBlades as usize], 0);
        let mut stuck = g.units.iter().map(|u| &u.condition.relics.steel);
        assert!(
            !rounds || stuck.all(|m| m.blade.is_none()),
            "{}",
            self.state()
        );
        let team = g.team();
        assert!(
            g.units[..team]
                .iter()
                .all(|u| u.condition.relics.steel.blade.is_none())
        );
    }
    fn end(&mut self) {
        if self.g.phase == Phase::Explore {
            self.tally.won += 1;
            let mut units = self.g.units.iter();
            assert!(
                units.all(|u| u.condition.relics.empty()),
                "{}",
                self.state()
            );
        }
    }
}

#[test]
fn random_fights_keep_every_word_and_never_get_stuck() {
    let seeds: u64 = std::env::var("SOAK").map_or(100, |n| n.parse().unwrap());
    let mut all = Tally::default();
    for seed in 1..=seeds {
        let [plain, saved] = [false, true].map(|reload| Soak::new(seed, reload).run());
        assert_eq!(plain.story, saved.story, "seed {seed}");
        let t = &saved.tally;
        all.named += t.named;
        all.open += t.open;
        all.first += t.first;
        all.friend += t.friend;
        all.foe += t.foe;
        all.countered += t.countered;
        all.lost += t.lost;
        all.stuck += t.stuck;
        all.pulled += t.pulled;
        all.late += t.late;
        all.second += t.second;
        all.saved += t.saved;
        all.won += t.won;
    }
    println!("{all:?}");
    let each = [
        all.named, all.open, all.first, all.friend, all.foe, all.stuck, all.pulled, all.late,
        all.saved, all.won,
    ];
    assert!(each.iter().all(|&n| n > 0), "{all:?}");
}
