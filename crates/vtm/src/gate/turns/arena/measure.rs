//! What happened in a fight, read from the outside after each step, and what
//! many fights say together.
//!
//! Positions, health, phases and the pending blow come from [`Gate`], so they
//! count even when no decision was written down. How a turn ended, and why,
//! comes from the [`Choice`] rows. What needs rows stays empty without them.
//! It is never zero.
use super::*;
use crate::gate::choice::{Act, Ask, Pick, Why};
use discipline::Gift;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// Raise this when a field changes its meaning. Old and new numbers with
/// different versions must not be compared. In 2 `foolish` counts turns that
/// walked into fire, and `helpless` only enemies held or without any dice.
pub(super) const VERSION: u32 = 2;

pub(super) type Count = BTreeMap<String, u32>;

/// One fight. Two fights are equal when everything but the time they took is.
/// Every `Option` here and in [`Foe`] needs its `deserialize_with`. Without it
/// serde takes a missing field for `None`, and a report that lacks it loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Fight {
    pub encounter: String,
    #[serde(deserialize_with = "read_skill")]
    pub skill: Skill,
    pub seed: u32,
    #[serde(deserialize_with = "read_end")]
    pub end: End,
    /// The round in which it was decided, or given up.
    pub rounds: u32,
    pub steps: u32,
    pub boss: bool,
    /// The party came with bad wounds. Counted apart from all others.
    pub worn: bool,
    pub party: u32,
    /// Whether any decision was written down.
    pub recorded: bool,

    /// Heroes who are out at the end.
    pub down: u32,
    /// Health levels the party lost from any cause, bashing included. A blow
    /// beyond the last level adds nothing. Healing gives none back.
    pub wounds: u32,
    /// Health levels missing at the end, wounds from before the fight included.
    pub wounds_left: u32,
    /// Blood the party used itself, in its own turns and reactions.
    pub blood_spent: u32,
    /// Blood that went at any other moment: theft and bites.
    pub blood_drained: u32,
    pub willpower: u32,
    /// Elixirs, vitae, antidotes, holy water and stakes used up.
    pub items: u32,
    /// Arrows and bullets fired, by what left the packs and magazines.
    pub ammo: u32,

    /// Enemy turns seen from outside. A turn lost in a failed attempt to break
    /// a hold passes unseen and appears only among `rows`.
    pub turns: u32,
    /// Enemy turns written down. A Celerity action has no row of its own.
    pub rows: u32,
    /// How the enemy turns ended, as written down.
    pub ends: Count,
    /// How the enemy turns looked: Attack, Cast, Move or Other.
    pub did: Count,
    /// Why the winner won, for each question.
    pub reasons: Count,
    /// Turns where the rows and the fight disagree. Anything but zero means
    /// that one of the two cannot be trusted.
    pub mismatch: u32,

    /// Turns that ended with nothing to do, or with an advance that moved less
    /// than 0.1 m. Turns lost to fear, orders, suppressive fire or a hidden
    /// target aren't idle. The heroes earned those.
    #[serde(deserialize_with = "Option::deserialize")]
    pub idle: Option<u32>,
    /// The idle turns of enemies that were held or had no die for any plain
    /// attack or defense. Wounds take the dice away. They still count as idle,
    /// since an enemy that stands around looks broken whatever the cause.
    #[serde(deserialize_with = "Option::deserialize")]
    pub helpless: Option<u32>,
    /// Turns begun on the ground, whatever came of them. Most go into getting up.
    pub prone: u32,
    /// Powers that provably could not help. See [`Purpose`].
    pub wasted: u32,
    /// Turns that were idle, wasted a power or walked into fire. Each counts
    /// once, even if it did two of them.
    #[serde(deserialize_with = "Option::deserialize")]
    pub foolish: Option<u32>,
    /// Walking into fire: a turn that brought the enemy at least 1 m closer,
    /// ended without cover or full defense, with neither attack nor power,
    /// before a target whose loaded ranged weapon has it in normal range. A
    /// swordsman may have no covered way. Only the target's weapon counts, so
    /// this is a lower limit.
    pub exposed: u32,

    /// Weapon attacks by enemies. Powers aren't attacks.
    pub attacks: u32,
    /// Attacks that landed, whether or not they wounded.
    pub connected: u32,
    /// Attacks that landed and wounded.
    pub hurt: u32,
    /// Attacks whose result could not be read. Must be zero.
    pub unread: u32,
    /// Inputs of the simulated person that did nothing. Must be zero.
    pub stuck: u32,

    /// Attacks where the enemy could have reached another hero as well. See
    /// [`Watch::choices`].
    pub open: u32,
    /// The open attacks on the hero who got the most of them.
    pub top: u32,
    /// What `top` would be on average if every open attack picked evenly among
    /// the heroes in reach. Few attacks never spread evenly, so compare with
    /// this and not only with one half.
    pub even: f64,
    /// Pairs of open attacks on the same hero. Most fights have only two or
    /// three open attacks. That is too few for `top`, but pairs add up over
    /// many fights.
    pub same: u32,
    /// What `same` would be on average with even picks.
    pub same_even: f64,

    /// Rounds in which a living hero had no turn and did not choose to spend
    /// it on a defense: knocked down, dazed, or held.
    pub lost_turns: u32,
    /// Times the same hero lost the turn in two rounds running.
    pub lost_twice: u32,
    /// Lost turns, and turns begun rooted by a power or in an enemy's grip.
    pub held_turns: u32,
    pub held_twice: u32,

    pub foes: Vec<Foe>,
    /// Heroes the enemies attacked or cast at in the first three rounds.
    pub aims: Count,
    pub think: Clock,
}

/// One enemy in one fight.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Foe {
    pub key: usize,
    pub name: String,
    /// Whom it fights for. Empty if nobody, or in an older report.
    #[serde(default)]
    pub faction: String,
    pub turns: u32,
    /// The first turn in the words of an onlooker: the power, else the attack,
    /// else Advance or Circle, else the stance. Empty if it never had a turn.
    #[serde(deserialize_with = "Option::deserialize")]
    pub opening: Option<String>,
    /// Each power and the own turn in which it was first used. Zero is before
    /// the first turn, as an answer to an attack.
    pub powers: BTreeMap<String, u32>,
    /// Its moves: stances, attacks, defenses, powers and how the turns ended.
    /// Never its name, traits or damage.
    pub moves: Count,
}

/// Microseconds for each step in which an enemy decided. The step holds the
/// decision, the route and the start of the motion, so it takes longer than the
/// thinking. Steps that only walk, swing or fall are left out. So are defenses
/// and plans made in the same step as a choice of the simulated person, whose
/// own thinking would be counted.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Clock(pub Vec<u32>);
impl PartialEq for Clock {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

fn read_skill<'de, D: Deserializer<'de>>(d: D) -> Result<Skill, D::Error> {
    let s = String::deserialize(d)?;
    SKILLS
        .into_iter()
        .find(|k| format!("{k:?}") == s)
        .ok_or_else(|| serde::de::Error::custom("unknown skill"))
}
fn read_end<'de, D: Deserializer<'de>>(d: D) -> Result<End, D::Error> {
    let s = String::deserialize(d)?;
    [End::Won, End::Lost, End::Unfinished]
        .into_iter()
        .find(|k| format!("{k:?}") == s)
        .ok_or_else(|| serde::de::Error::custom("unknown end"))
}

pub(super) const SKILLS: [Skill; 3] = [Skill::New, Skill::Average, Skill::Expert];

impl Fight {
    pub fn new(encounter: &str, skill: Skill, seed: u32, end: End) -> Self {
        Self {
            encounter: encounter.into(),
            skill,
            seed,
            end,
            rounds: 0,
            steps: 0,
            boss: false,
            worn: false,
            party: 0,
            recorded: false,
            down: 0,
            wounds: 0,
            wounds_left: 0,
            blood_spent: 0,
            blood_drained: 0,
            willpower: 0,
            items: 0,
            ammo: 0,
            turns: 0,
            rows: 0,
            ends: Count::new(),
            did: Count::new(),
            reasons: Count::new(),
            mismatch: 0,
            idle: None,
            helpless: None,
            prone: 0,
            wasted: 0,
            foolish: None,
            exposed: 0,
            attacks: 0,
            connected: 0,
            hurt: 0,
            unread: 0,
            stuck: 0,
            open: 0,
            top: 0,
            even: 0.,
            same: 0,
            same_even: 0.,
            lost_turns: 0,
            lost_twice: 0,
            held_turns: 0,
            held_twice: 0,
            foes: Vec::new(),
            aims: Count::new(),
            think: Clock::default(),
        }
    }
}

/// What a power is for, and so when it was surely wasted. A power that failed
/// its roll or was resisted is bad luck, not a waste. Every power is listed, so
/// that the compiler asks about a new one.
enum Purpose {
    /// Wasted on a hero who is already under a spell or protected from them.
    Control,
    /// Wasted on a hero without blood.
    Theft,
    /// Lasts for one blow. Wasted if the turn ends without one.
    Blow,
    /// Helps later blows. Wasted if the enemy lives through its next two turns
    /// and strikes in neither.
    Blows,
    Harm,
    /// Protection, blood and speed. No waste can be proved from outside.
    Other,
}

fn purpose(g: Gift) -> Purpose {
    use Gift::*;
    match g {
        Command | Rigor | Gaze | Awe | Fear | Call | Rage | Wisp => Purpose::Control,
        Theft => Purpose::Theft,
        Maw => Purpose::Blow,
        Read | Bone | Shape => Purpose::Blows,
        Flame => Purpose::Harm,
        Skin | Speed | Might | Endurance | Cold | Shadow => Purpose::Other,
    }
}

/// One enemy turn. Celerity gives the same place in the order another turn, so
/// the actions left tell those apart.
type Id = (u32, usize, Option<u8>);

fn id(g: &Gate) -> Id {
    let late = g.order.get(g.turn).and_then(|&i| {
        let p = &g.units[i].condition.powers;
        p.late.then_some(p.pending)
    });
    (g.round, g.turn, late)
}

struct Turn {
    id: Id,
    who: usize,
    key: usize,
    stance: Intent,
    from: Pos,
    at: Pos,
    /// Ground it could cover, in world units.
    budget: f32,
    /// The rules chose the target: a hold, an ambush or suppressive fire.
    forced: bool,
    helpless: bool,
    prone: bool,
    powers: Vec<Gift>,
    /// Spent the whole turn on a power.
    cast: bool,
    attack: Option<&'static str>,
    naked: bool,
    /// Ended the turn on full defense.
    guarded: bool,
    wasted: bool,
    end: Option<Act>,
}

#[derive(Clone, Copy)]
struct Body {
    wounds: u8,
    /// `None` for a mortal.
    blood: Option<u8>,
    willpower: u8,
    alive: bool,
    acted: bool,
    /// Under a spell or protected from the next one.
    warded: bool,
}

/// What one look remembers for the next one.
struct Scene {
    fights: u32,
    phase: Phase,
    walking: bool,
    blow: Option<(usize, usize, Attack)>,
    heroes: BTreeMap<Person, Body>,
    items: u32,
    ammo: u32,
    /// Powers raised so far and whether one took this round's action, by key.
    raised: BTreeMap<usize, (usize, bool)>,
    /// The history while an enemy's blow is under way, to tell the new lines.
    log: Vec<String>,
}

const SUPPLIES: [Item; 7] = [
    Item::Minor,
    Item::Elixir,
    Item::Major,
    Item::Flask,
    Item::Remedy,
    Item::Holy,
    Item::Stake,
];

impl Scene {
    fn new(g: &Gate) -> Self {
        let bags = || (0..g.team()).map(|i| g.kit_bag(i));
        let heroes = (0..g.team()).map(|i| {
            let u = &g.units[i];
            let vitae = match i {
                HERO => g.campaign.vitae(),
                _ => g.campaign.party.others[i - 1].vitality,
            };
            let body = Body {
                wounds: u.f.wounds,
                blood: vitae.map(|v| v.pool),
                willpower: g.resolve_left(i),
                alive: u.alive(),
                acted: u.acted,
                warded: u.hostile().protection > 0 || u.hostile().spell.is_some(),
            };
            (u.person.unwrap_or_default(), body)
        });
        Self {
            fights: g.campaign.level().fights,
            phase: g.phase,
            walking: g.walk.is_some(),
            blow: g.pending.as_ref().map(|p| (p.who, p.to, p.kind)),
            heroes: heroes.collect(),
            items: bags()
                .flat_map(|b| SUPPLIES.map(|i| u32::from(b.count(i))))
                .sum(),
            ammo: bags()
                .map(|b| {
                    let loose = Item::ALL
                        .iter()
                        .filter(|i| i.rounds() || **i == Item::Arrow);
                    loose.map(|&i| u32::from(b.count(i))).sum::<u32>()
                        + b.magazines
                            .iter()
                            .map(|l| u32::from(l.total()))
                            .sum::<u32>()
                })
                .sum(),
            raised: g.units[g.team()..]
                .iter()
                .map(|u| (u.key, (u.hostile().used.len(), u.hostile().cast)))
                .collect(),
            log: match &g.pending {
                Some(p) if p.who >= g.team() => g.history.clone(),
                _ => Vec::new(),
            },
        }
    }
}

/// Who had a turn in the running round.
#[derive(Default)]
struct Rota {
    round: u32,
    due: BTreeSet<Person>,
    had: BTreeSet<Person>,
    held: BTreeSet<Person>,
}

pub(super) struct Watch {
    f: Fight,
    was: Scene,
    open: Option<Turn>,
    foes: BTreeMap<usize, Foe>,
    /// Keys of enemies with a power that still waits for a blow, and the own
    /// turns it may take.
    waiting: Vec<(usize, u8)>,
    /// Turns that closed without a row.
    silent: u32,
    idle: u32,
    helpless: u32,
    foolish: u32,
    /// The heroes in reach, for every open attack, the target first.
    chances: Vec<Vec<Person>>,
    rota: Rota,
    /// The last round each hero lost, and was held in.
    lost: BTreeMap<Person, u32>,
    held: BTreeMap<Person, u32>,
    over: bool,
    clock: Instant,
}

const TENTH: f32 = 0.1 * METRE;

impl Watch {
    pub fn new(g: &Gate) -> Self {
        let mut f = Fight::new("", Skill::New, 0, End::Unfinished);
        f.party = g.team() as u32;
        let mut w = Self {
            f,
            was: Scene::new(g),
            open: None,
            foes: BTreeMap::new(),
            waiting: Vec::new(),
            silent: 0,
            idle: 0,
            helpless: 0,
            foolish: 0,
            chances: Vec::new(),
            rota: Rota::default(),
            lost: BTreeMap::new(),
            held: BTreeMap::new(),
            over: false,
            clock: Instant::now(),
        };
        w.follow(g);
        w.clock = Instant::now();
        w
    }

    /// Called after every input and every resolved step.
    pub fn look(&mut self, g: &Gate, h: &Handle, choices: Vec<Choice>) {
        let spent = self.clock.elapsed();
        self.f.steps += 1;
        let own = self.was.phase == Phase::Enemy && !self.was.walking;
        let played = matches!(self.was.phase, Phase::Player | Phase::React);
        if !self.over && (own || !played && !choices.is_empty()) {
            let t = u32::try_from(spent.as_micros()).unwrap_or(u32::MAX);
            self.f.think.0.push(t);
        }
        // A victory resets every condition and may start the next fight at
        // once. Only the rows of known enemies still belong to this one.
        self.over |= g.campaign.level().fights != self.was.fights;
        if self.over {
            let known = |c: &Choice| self.foes.contains_key(&c.key);
            self.read(choices.into_iter().filter(known).collect());
        } else {
            self.events(g, h);
            self.read(choices);
            self.follow(g);
            self.was = Scene::new(g);
        }
        self.clock = Instant::now();
    }

    pub fn close(mut self, _g: &Gate, e: &Encounter, skill: Skill, seed: u32, end: End) -> Fight {
        if let Some(t) = self.open.take() {
            self.end_turn(t, true);
        }
        let mut f = self.f;
        f.encounter = e.id.into();
        f.boss = e.boss;
        f.skill = skill;
        f.seed = seed;
        f.end = end;
        let heroes = self.was.heroes.values();
        f.down = heroes.clone().filter(|b| !b.alive).count() as u32;
        f.wounds_left = heroes.map(|b| u32::from(b.wounds)).sum();
        if f.recorded {
            f.mismatch += self.silent;
            f.idle = Some(self.idle);
            f.helpless = Some(self.helpless);
            f.foolish = Some(self.foolish);
        }
        let mut hits = BTreeMap::new();
        for c in &self.chances {
            *hits.entry(c[0]).or_insert(0) += 1;
        }
        f.open = self.chances.len() as u32;
        f.top = hits.into_values().max().unwrap_or(0);
        f.even = even(&self.chances);
        (f.same, f.same_even) = same(&self.chances);
        f.foes = self.foes.into_values().collect();
        f
    }

    fn foe(&mut self, key: usize) -> &mut Foe {
        self.foes.entry(key).or_insert_with(|| Foe {
            key,
            ..Default::default()
        })
    }
    fn note(&mut self, key: usize, kind: &str, what: &str) {
        add(&mut self.foe(key).moves, &format!("{kind}: {what}"));
    }
    fn aim(&mut self, g: &Gate, i: usize) {
        if g.round <= 3 {
            add(&mut self.f.aims, g.units[i].name());
        }
    }

    /// What changed in the step just taken.
    fn events(&mut self, g: &Gate, h: &Handle) {
        let now = Scene::new(g);
        if now.blow.is_none() && self.was.blow.is_some_and(|b| b.0 >= g.team()) {
            self.result(g);
        }
        self.toll(&now);
        if let Some((who, to, kind)) = now.blow.filter(|_| now.blow != self.was.blow) {
            let defense = g.pending.as_ref().map_or(Defense::None, |p| p.defense);
            if who >= g.team() {
                self.attack(g, h, who, to, kind);
                if defense != Defense::None {
                    self.spent(g);
                }
            } else if to >= g.team() {
                self.note(g.units[to].key, "Defense", guard(defense));
            }
        }
        if self.was.phase == Phase::React {
            self.spent(g);
        }
        for i in g.team()..g.units.len() {
            self.powers(g, i);
        }
        if let Some(t) = &mut self.open {
            let u = &g.units[t.who];
            t.at = u.at;
            t.guarded |= u.condition.full_guard.is_some();
            if self.was.walking && !now.walking {
                let hero = g.hero().at;
                t.naked = u.condition.cover == 0
                    && distance(t.from, hero) - distance(t.at, hero) >= METRE
                    && aimed(g, distance(t.at, hero));
            }
        }
    }

    /// The word for a blow is in the lines this step added to the history,
    /// newest first. A burst writes one for each actor it reached. The oldest
    /// belongs to its target. The others show only in the wounds.
    fn result(&mut self, g: &Gate) {
        let word = |l: &String| {
            let (w, rest) = l.split_once("   /   ").unwrap_or((l, ""));
            let landed = [
                "Hit",
                "Staked",
                "Soaked",
                "No damage",
                "No wounds",
                "Grappled",
                "Bite",
            ];
            // A boss ward can turn a counter against the attacker. The
            // original blow missed even though the log names the ward.
            let missed = [
                "Miss", "Botch", "Counter", "Dodged", "Blocked", "Parried", "Turned",
            ];
            landed
                .contains(&w)
                .then(|| (true, w == "Staked" || rest.contains(" suffers ")))
                .or(missed.contains(&w).then_some((false, false)))
        };
        let old = |&n: &usize| self.was.log.starts_with(&g.history[n..]);
        let new = (0..=g.history.len()).find(old).unwrap_or(0);
        match g.history[..new].iter().rev().find_map(word) {
            Some((landed, hurt)) => {
                self.f.connected += u32::from(landed);
                self.f.hurt += u32::from(hurt);
            }
            None => {
                self.f.unread += 1;
                if std::env::var_os("VTM_AI_TRACE").is_some() {
                    println!(
                        "Unread {:?} in {}: {:?}",
                        self.was.blow,
                        g.campaign.title(),
                        &g.history[..new]
                    );
                }
            }
        }
    }

    /// Losses by person. A change of control moves people between the slots.
    fn toll(&mut self, now: &Scene) {
        let less = |a: u8, b: u8| u32::from(a.saturating_sub(b));
        let own = matches!(self.was.phase, Phase::Player | Phase::React);
        for (p, new) in &now.heroes {
            let Some(old) = self.was.heroes.get(p) else {
                continue;
            };
            self.f.wounds += less(new.wounds, old.wounds);
            self.f.willpower += less(old.willpower, new.willpower);
            let blood = old.blood.zip(new.blood).map_or(0, |(a, b)| less(a, b));
            if own {
                self.f.blood_spent += blood;
            } else {
                self.f.blood_drained += blood;
            }
        }
        self.f.items += self.was.items.saturating_sub(now.items);
        self.f.ammo += self.was.ammo.saturating_sub(now.ammo);
    }

    /// The defender gave this round's action for a defense.
    fn spent(&mut self, g: &Gate) {
        let p = g.hero().person.unwrap_or_default();
        if g.hero().acted && self.was.heroes.get(&p).is_some_and(|b| !b.acted) {
            self.rota.had.insert(p);
        }
    }

    fn attack(&mut self, g: &Gate, h: &Handle, who: usize, to: usize, kind: Attack) {
        self.f.attacks += 1;
        self.aim(g, to);
        self.note(g.units[who].key, "Attack", kind.label());
        let Some(t) = self.open.as_mut().filter(|t| t.who == who) else {
            return;
        };
        t.attack = Some(kind.label());
        if !t.forced {
            let near = Self::choices(g, h, t, to, kind);
            if near.len() > 1 {
                self.chances.push(near);
            }
        }
    }

    /// The heroes this enemy could have attacked in the same way this turn, the
    /// real target first. In reach means that the weapon carries from where the
    /// turn began with nothing solid between, or for a blow by hand that the way
    /// there, on the game's own routes, fits into the turn's movement. Hidden and
    /// fallen heroes are out.
    fn choices(g: &Gate, h: &Handle, t: &Turn, to: usize, kind: Attack) -> Vec<Person> {
        let weapon = g.units[t.who].attack_weapon();
        let mut tree = None;
        let mut near = vec![g.units[to].person.unwrap_or_default()];
        for (i, u) in g.units[..g.team()].iter().enumerate() {
            if i == to || !u.alive() || u.thought().shelter() || u.wild().shelter.is_some() {
                continue;
            }
            let carries = kind.range_penalty(weapon, distance(t.from, u.at) / METRE);
            let ok = if kind.ranged() {
                carries.is_some() && g.map.sight(h, t.from, u.at)
            } else {
                carries.is_some() || {
                    let tree = tree.get_or_insert_with(|| g.map.tree(t.from));
                    let route = g.map.route(tree, t.from, u.at);
                    let arm = kind.range(weapon) * METRE - 3.;
                    route.is_some_and(|r| nav::length(t.from, &r) - arm <= t.budget)
                }
            };
            if ok {
                near.push(u.person.unwrap_or_default());
            }
        }
        near
    }

    fn powers(&mut self, g: &Gate, i: usize) {
        let u = &g.units[i];
        let (n, cast) = self.was.raised.get(&u.key).copied().unwrap_or_default();
        let used = &u.hostile().used;
        for &gift in &used[n.min(used.len())..] {
            self.note(u.key, "Power", gift.label());
            let own = self.open.as_ref().is_some_and(|t| t.who == i);
            let foe = self.foe(u.key);
            let turn = foe.turns + u32::from(own);
            foe.powers.entry(gift.label().into()).or_insert(turn);
            let hero = g.hero().person.unwrap_or_default();
            let hero = self.was.heroes.get(&hero).copied();
            let wasted = match purpose(gift) {
                Purpose::Control => hero.is_some_and(|b| b.warded),
                Purpose::Theft => hero.is_some_and(|b| b.blood == Some(0)),
                Purpose::Blows => {
                    self.waiting.push((u.key, 3));
                    false
                }
                _ => false,
            };
            if matches!(
                purpose(gift),
                Purpose::Control | Purpose::Theft | Purpose::Harm
            ) {
                self.aim(g, HERO);
            }
            self.f.wasted += u32::from(wasted);
            if let Some(t) = self.open.as_mut().filter(|t| t.who == i) {
                t.powers.push(gift);
                t.wasted |= wasted;
            }
        }
        if u.hostile().cast
            && !cast
            && let Some(t) = self.open.as_mut().filter(|t| t.who == i)
        {
            t.cast = true;
        }
    }

    fn read(&mut self, choices: Vec<Choice>) {
        for c in choices {
            self.f.recorded = true;
            let Some(first) = c.options.first() else {
                self.f.mismatch += 1;
                continue;
            };
            let why = format!("{:?}: {}", c.ask, first.why.label());
            add(&mut self.f.reasons, &why);
            let (Ask::Turn, Pick::Turn(a)) = (c.ask, first.pick) else {
                continue;
            };
            self.f.rows += 1;
            add(&mut self.f.ends, &format!("{a:?}"));
            match &mut self.open {
                Some(t) if t.key == c.key && t.end.is_none() => t.end = Some(a),
                // Its turn passed within a single step.
                _ => {
                    let idle = u32::from(a == Act::Idle);
                    self.idle += idle;
                    self.foolish += idle;
                    let foe = self.foe(c.key);
                    foe.name = c.name.into();
                    foe.turns += 1;
                    foe.opening.get_or_insert_with(|| format!("{a:?}"));
                    add(&mut foe.moves, &format!("Turn: {a:?}"));
                }
            }
        }
    }

    /// Close and open turns and rounds.
    fn follow(&mut self, g: &Gate) {
        if matches!(g.phase, Phase::Explore | Phase::Defeat) {
            return;
        }
        self.f.rounds = self.f.rounds.max(g.round);
        for u in g.units[g.team()..].iter().filter(|u| u.engaged) {
            let foe = self.foe(u.key);
            foe.name = u.name().into();
            foe.faction = u.faction().map_or("", |f| f.name()).into();
        }
        if self.open.as_ref().is_some_and(|t| t.id != id(g)) {
            let t = self.open.take().unwrap();
            self.end_turn(t, false);
        }
        if g.phase == Phase::Enemy && self.open.is_none() {
            let who = g.current();
            let u = &g.units[who];
            let r = &g.rules;
            let held = r.grip.is_some_and(|g| g.foe == who);
            self.open = Some(Turn {
                id: id(g),
                who,
                key: u.key,
                stance: u.condition.intent,
                from: u.at,
                at: u.at,
                budget: g.remaining,
                forced: held
                    || r.enemy_ambush.is_some_and(|(foe, _)| foe == who)
                    || r.suppression == Some(who),
                helpless: held || !dice(g, who),
                prone: u.condition.prone,
                powers: Vec::new(),
                cast: false,
                attack: None,
                naked: false,
                guarded: false,
                wasted: false,
                end: None,
            });
        }
        self.rounds(g);
    }

    /// `last` means that the fight ended inside this turn.
    fn end_turn(&mut self, t: Turn, last: bool) {
        let way = distance(t.from, t.at);
        let did = if t.attack.is_some() {
            "Attack"
        } else if t.cast {
            "Cast"
        // A runner can be gone before anybody looks at where it got to.
        } else if way > TENTH || t.end == Some(Act::Flee) {
            "Move"
        } else {
            "Other"
        };
        self.f.turns += 1;
        add(&mut self.f.did, did);
        let mut wasted = 0;
        if !last {
            let blow = |g: &&Gift| matches!(purpose(**g), Purpose::Blow);
            if t.attack.is_none() {
                wasted += t.powers.iter().filter(blow).count() as u32;
            }
            for (_, left) in self.waiting.iter_mut().filter(|w| w.0 == t.key) {
                *left -= 1;
                if t.attack.is_none() && *left == 0 {
                    wasted += 1;
                }
            }
            self.waiting
                .retain(|w| w.0 != t.key || t.attack.is_none() && w.1 > 0);
        }
        let exposed = t.naked && !t.guarded && t.attack.is_none() && !t.cast;
        self.f.wasted += wasted;
        self.f.exposed += u32::from(exposed);
        self.f.prone += u32::from(t.prone);
        match t.end {
            // A Celerity action and the turn that bought it share one row.
            None if last || t.id.2.is_some() || t.powers.contains(&Gift::Speed) => (),
            None => self.silent += 1,
            Some(a) => self.f.mismatch += u32::from((a == Act::Attack) != t.attack.is_some()),
        }
        let idle = t.end == Some(Act::Idle)
            || matches!(t.end, Some(Act::Advance | Act::Retreat)) && way < TENTH;
        self.idle += u32::from(idle);
        self.helpless += u32::from(idle && t.helpless);
        self.foolish += u32::from(idle || t.wasted || wasted > 0 || exposed);

        let end = t.end.map_or_else(|| did.into(), |a| format!("{a:?}"));
        self.note(t.key, "Turn", &end);
        self.note(t.key, "Stance", &format!("{:?}", t.stance));
        let foe = self.foe(t.key);
        foe.turns += 1;
        foe.opening.get_or_insert_with(|| {
            if let Some(g) = t.powers.first() {
                g.label().into()
            } else if let Some(a) = t.attack {
                a.into()
            } else if way < 0.5 * METRE {
                format!("{:?}", t.stance)
            } else if t.stance == Intent::Circle {
                "Circle".into()
            } else {
                "Advance".into()
            }
        });
    }

    fn rounds(&mut self, g: &Gate) {
        if g.round != self.rota.round {
            let old = std::mem::take(&mut self.rota);
            self.end_round(g, old);
            self.rota.round = g.round;
            let due = g.order.iter().filter(|&&i| i < g.team());
            self.rota.due = due.filter_map(|&i| g.units[i].person).collect();
        }
        if g.phase == Phase::Player {
            let p = g.hero().person.unwrap_or_default();
            let gripped = g.rules.grip.is_some_and(|x| x.holder >= g.team());
            if self.rota.had.insert(p) && (gripped || g.hero().hostile().bound()) {
                self.rota.held.insert(p);
            }
        }
    }
    /// The round in which the fight ends is never closed, so it can't count
    /// a turn as lost that was still to come.
    fn end_round(&mut self, g: &Gate, r: Rota) {
        for u in g.units[..g.team()].iter().filter(|u| u.alive()) {
            let p = u.person.unwrap_or_default();
            if !r.due.contains(&p) {
                continue;
            }
            let lost = !r.had.contains(&p);
            let again = |m: &mut BTreeMap<Person, u32>| {
                u32::from(m.insert(p, r.round) == Some(r.round - 1))
            };
            if lost {
                self.f.lost_turns += 1;
                self.f.lost_twice += again(&mut self.lost);
            }
            if lost || r.held.contains(&p) {
                self.f.held_turns += 1;
                self.f.held_twice += again(&mut self.held);
            }
        }
    }
}

fn add(m: &mut Count, k: &str) {
    if let Some(n) = m.get_mut(k) {
        *n += 1;
    } else {
        m.insert(k.into(), 1);
    }
}

fn guard(d: Defense) -> &'static str {
    match d {
        Defense::None => "None",
        Defense::Parry(_) => "Parry",
        Defense::Dodge(_) => "Dodge",
        Defense::Block(_) => "Block",
    }
}

/// Whether an enemy has a die for any plain attack or defense. On the ground
/// nobody defends.
fn dice(g: &Gate, who: usize) -> bool {
    use Attack::*;
    let blows = [Strike, Punch, Kick, Bite, Clinch, Tackle, Sweep, Great];
    let shot = g.ammo(who).and_then(|a| a.next(g.round));
    let guards = [Defense::Dodge(0), Defense::Parry(0), Defense::Block(0)];
    let mut attacks = blows.into_iter().chain(shot);
    attacks.any(|k| g.offense(who, k, HERO).attack_pool(k) > 0)
        || !g.units[who].condition.prone
            && guards
                .into_iter()
                .any(|d| g.defending(HERO, who, d).defense_pool(d) > 0)
}

/// Whether the hero in control holds a loaded ranged weapon with normal range
/// to a target this far away.
fn aimed(g: &Gate, d: f32) -> bool {
    let k = g.primary();
    let bag = &g.campaign.bag;
    let ready = match k.fire() {
        Some(shot) => bag.can_fire(shot),
        None => k.bow() && bag.count(Item::Arrow) > 0,
    };
    ready && k.range_penalty(g.hero().attack_weapon(), d / METRE) == Some(0)
}

/// The average share of the busiest hero, in attacks, over a thousand fights in
/// which each attack picks evenly among the heroes in reach. The numbers are
/// always the same and never touch the game's own.
fn even(chances: &[Vec<Person>]) -> f64 {
    const TRIES: u32 = 1000;
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut sum = 0u32;
    for _ in 0..TRIES {
        let mut hits = BTreeMap::new();
        for c in chances {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let p = c[(x >> 32) as usize % c.len()];
            *hits.entry(p).or_insert(0u32) += 1;
        }
        sum += hits.into_values().max().unwrap_or(0);
    }
    f64::from(sum) / f64::from(TRIES)
}

/// Pairs of attacks on the same hero, and how many to expect if each attack
/// picks evenly among the heroes in reach.
fn same(chances: &[Vec<Person>]) -> (u32, f64) {
    let (mut hits, mut even) = (0, 0.);
    for (i, a) in chances.iter().enumerate() {
        for b in &chances[i + 1..] {
            hits += u32::from(a[0] == b[0]);
            let both = a.iter().filter(|p| b.contains(p)).count();
            even += both as f64 / (a.len() * b.len()) as f64;
        }
    }
    // A long fraction can come back from the file with another last digit.
    (hits, (even * 1e6).round() / 1e6)
}

/// Two-sided 95 per cent.
pub(super) const Z: f64 = 1.959_964;

/// Wilson's interval. It stays between 0 and 1 and says something sensible for
/// no hits at all, where the usual one claims certainty.
pub(super) fn wilson(p: f64, n: f64) -> (f64, f64) {
    let zz = Z * Z / n;
    let mid = p + zz / 2.;
    let half = Z * (p * (1. - p) / n + zz / (4. * n)).sqrt();
    (
        ((mid - half) / (1. + zz)).max(0.),
        ((mid + half) / (1. + zz)).min(1.),
    )
}

/// A share with its 95 per cent interval.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Rate {
    pub count: u32,
    pub of: u32,
    pub rate: f64,
    pub low: f64,
    pub high: f64,
    /// Independent observations the interval rests on. Turns of one fight and
    /// pairs that share a fight resemble each other, so it can be far below
    /// `of`.
    pub worth: f64,
}

impl Rate {
    /// Independent observations. `None` without any, never zero.
    pub fn new(count: u32, of: u32) -> Option<Self> {
        Self::worth(count, of, of.into())
    }
    fn worth(count: u32, of: u32, worth: f64) -> Option<Self> {
        if of == 0 {
            return None;
        }
        let rate = f64::from(count) / f64::from(of);
        let (low, high) = wilson(rate, worth.max(1.));
        Some(Self {
            count,
            of,
            rate,
            low,
            high,
            worth,
        })
    }
    /// Fights in groups that may resemble each other, each fight given as count
    /// and number. The spread between the groups decides how much they are worth
    /// together, and few groups are worth less still, by Student's factor.
    pub fn pooled(groups: impl IntoIterator<Item = Vec<(u32, u32)>>) -> Option<Self> {
        let mut fights = 0;
        let mut rows = Vec::new();
        for mut g in groups {
            g.retain(|r| r.1 > 0);
            fights += g.len();
            if !g.is_empty() {
                rows.push(g.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)));
            }
        }
        let count = rows.iter().map(|r| r.0).sum::<u32>();
        let of = rows.iter().map(|r| r.1).sum::<u32>();
        if rows.len() < 2 || of == rows.len() as u32 {
            return Self::worth(count, of, rows.len() as f64);
        }
        let (m, n) = (rows.len() as f64, f64::from(of));
        let rate = f64::from(count) / n;
        let spread: f64 = rows
            .iter()
            .map(|r| (f64::from(r.0) - rate * f64::from(r.1)).powi(2))
            .sum();
        let var = m / (m - 1.) * spread / (n * n);
        let worth = if var > 0. {
            (rate * (1. - rate) / var * (Z / student(rows.len())).powi(2)).min(n)
        } else {
            // No group stands out, so nothing shows how alike the fights of one
            // group are. Take them for copies.
            n * m / fights as f64
        };
        Self::worth(count, of, worth)
    }
}

/// Student's factor for a 95 per cent interval.
fn student(n: usize) -> f64 {
    const SMALL: [f64; 10] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
    ];
    let free = n - 1;
    if free <= SMALL.len() {
        return SMALL[free - 1];
    }
    let v = free as f64;
    Z + (Z.powi(3) + Z) / (4. * v) + (5. * Z.powi(5) + 16. * Z.powi(3) + 3. * Z) / (96. * v * v)
}

/// An average with its 95 per cent interval, which one value alone lacks. If
/// all values are the same the interval is empty. That is no proof: something
/// rare may not have happened yet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Mean {
    pub n: u32,
    pub mean: f64,
    pub median: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
}

impl Mean {
    /// Values in groups that may resemble each other. With one value in each
    /// this is the usual interval.
    pub fn new(mut groups: Vec<Vec<f64>>) -> Option<Self> {
        groups.retain(|g| !g.is_empty());
        let mut v = groups.concat();
        v.sort_by(f64::total_cmp);
        let (m, n) = (groups.len(), v.len());
        if n == 0 {
            return None;
        }
        let mean = v.iter().sum::<f64>() / n as f64;
        let half = (m > 1).then(|| {
            let off = |g: &Vec<f64>| g.iter().map(|x| x - mean).sum::<f64>().powi(2);
            let sq: f64 = groups.iter().map(off).sum();
            student(m) * (sq * m as f64 / (m - 1) as f64).sqrt() / n as f64
        });
        Some(Self {
            n: n as u32,
            mean,
            median: f64::midpoint(v[(n - 1) / 2], v[n / 2]),
            low: half.map(|h| mean - h),
            high: half.map(|h| mean + h),
        })
    }
}

/// Four times in five, a real change of this size shows.
const POWER: f64 = 0.841_621;

/// Fights needed on *each* side to see a rate move by `change`, when the old
/// and new fights have nothing in common. About 1565 at even odds for 5 points.
pub(super) fn needed(rate: f64, change: f64) -> u32 {
    let to = if rate + change <= 1. {
        rate + change
    } else {
        rate - change
    };
    let mid = f64::midpoint(rate, to);
    let a = Z * (2. * mid * (1. - mid)).sqrt();
    let b = POWER * (rate * (1. - rate) + to * (1. - to)).sqrt();
    ((a + b) / change).powi(2).ceil() as u32
}

/// Pairs needed for the same when every new fight is compared with the old one
/// on the same seed. `flips` is the share of pairs with a different winner.
/// Take it from a first small [`super::report::compare`].
pub(super) fn needed_pairs(flips: f64, change: f64) -> u32 {
    let flips = flips.max(change);
    let a = Z * flips.sqrt();
    let b = POWER * (flips - change * change).sqrt();
    ((a + b) / change).powi(2).ceil() as u32
}

/// Everything that is one number for each fight, averaged over fights. `None`
/// leaves the fight out.
type Value = fn(&Fight) -> Option<f64>;
pub(super) const VALUES: &[(&str, Value)] = &[
    ("rounds", |f| {
        (f.end != End::Unfinished).then_some(f.rounds.into())
    }),
    ("wounds", |f| Some(f.wounds.into())),
    ("wounds_left", |f| Some(f.wounds_left.into())),
    ("down", |f| Some(f.down.into())),
    ("blood_spent", |f| Some(f.blood_spent.into())),
    ("blood_drained", |f| Some(f.blood_drained.into())),
    ("willpower", |f| Some(f.willpower.into())),
    ("items", |f| Some(f.items.into())),
    ("ammo", |f| Some(f.ammo.into())),
    ("enemy_turns", |f| Some(f.turns.into())),
    ("hit_share", |f| part(f.connected, f.attacks)),
    ("top_share", |f| {
        (f.open >= FEW).then_some(f64::from(f.top) / f64::from(f.open))
    }),
    ("same_share", |f| part(f.same, pairs(f))),
    ("foolish_share", |f| part(f.foolish?, turns(f))),
    ("exposed_share", |f| part(f.exposed, f.turns)),
];

fn part(n: u32, of: u32) -> Option<f64> {
    (of > 0).then(|| f64::from(n) / f64::from(of))
}

/// All enemy turns, those that passed unseen included.
fn turns(f: &Fight) -> u32 {
    f.foes.iter().map(|x| x.turns).sum()
}

/// Whether the fight took as long as it should: 3 or 4 rounds, against a boss
/// 5 to 7. One without a winner did not.
fn timely(f: &Fight) -> bool {
    let want = if f.boss { 5..=7 } else { 3..=4 };
    f.end != End::Unfinished && want.contains(&f.rounds)
}

/// Pairs of open attacks.
fn pairs(f: &Fight) -> u32 {
    f.open * f.open.saturating_sub(1) / 2
}

/// Fewer attacks say nothing about whom the enemies go for: one is always
/// entirely on one hero. From four on, a single other target moves the shares by
/// less than a third.
const FEW: u32 = 4;

/// Numbers for one group of fights.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Line {
    /// Empty means all of them.
    pub encounter: Option<String>,
    pub skill: Option<Skill>,
    pub boss: Option<bool>,
    pub fights: u32,
    pub won: u32,
    pub lost: u32,
    pub unfinished: u32,
    /// Won fights among all fights. An unfinished one counts as not won.
    pub wins: Option<Rate>,
    /// Independent fights on each side that show a change of 5 points.
    pub needed: Option<u32>,
    pub means: BTreeMap<&'static str, Mean>,
    /// Fights that took as many rounds as they should.
    pub timely: Option<Rate>,
    /// Foolish turns among all enemy turns.
    pub foolish: Option<Rate>,
    pub idle: Option<u32>,
    pub helpless: Option<u32>,
    pub wasted: u32,
    /// Turns that walked into fire, among the turns seen.
    pub exposed: Option<Rate>,
    /// Turns begun on the ground, among the turns seen.
    pub prone: Option<Rate>,
    pub hits: Option<Rate>,
    pub hurt: Option<Rate>,
    /// Fights with at least four open attacks. The next three rest on them.
    pub busy: u32,
    /// Open attacks on the busiest hero of each fight.
    pub top: Option<Rate>,
    /// The same share if the enemies picked evenly.
    pub even: Option<f64>,
    /// Fights in which one hero took more than half of the open attacks. Of an
    /// odd number one hero always takes the greater half, which is fair.
    pub bullied: Option<Rate>,
    /// Two open attacks of one fight on the same hero, over all such pairs. It
    /// needs no long fights. Compare it with the next one: above it the enemies
    /// gang up, below it they spread out.
    pub same: Option<Rate>,
    /// The same if the enemies picked evenly.
    pub same_even: Option<f64>,
    /// Enemies who never had a turn. Nothing can be said about their moves, so
    /// they are left out of everything that compares moves.
    pub unseen: Option<Rate>,
    /// Fights in which no enemy had a turn. Some may have defended themselves.
    pub quiet: Option<Rate>,
    pub lost_turns: u32,
    pub lost_twice: u32,
    pub held_turns: u32,
    pub held_twice: u32,
    pub differ: Option<Differ>,
    pub ends: Option<Count>,
    pub did: Count,
    /// Turns that made use of the place, by their reason.
    pub ground: Option<Count>,
    /// Parts taken in a plan of the group, by their reason.
    pub plans: Option<Count>,
    /// Nerve lost or found again, by its reason.
    pub nerve: Option<Count>,
    pub think: Option<Think>,
}

/// Milliseconds. See [`Clock`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Think {
    pub turns: u32,
    pub median: f64,
    /// One turn in twenty takes longer.
    pub slow: f64,
    pub worst: f64,
}

impl Think {
    fn new(fights: &[&Fight]) -> Option<Self> {
        let mut t: Vec<u32> = fights.iter().flat_map(|f| &f.think.0).copied().collect();
        t.sort_unstable();
        let at = |q: f64| f64::from(t[((t.len() - 1) as f64 * q).round() as usize]) / 1000.;
        (!t.is_empty()).then(|| Self {
            turns: t.len() as u32,
            median: at(0.5),
            slow: at(0.95),
            worst: at(1.),
        })
    }
}

/// Whether the same group fights differently the second time. Two fights of the
/// same encounter and skill on different seeds are compared in three parts:
///
/// * opening: the first moves of the enemies who had a turn in both fights.
///   Enemies with the same name may swap roles, nobody would notice.
/// * targets: whether the enemies went for somebody else, by attacks and hostile
///   powers in the first three rounds. All or nothing: nobody may be the most
///   wanted hero in both fights. Undefined with one hero.
/// * powers: who used which power. Fights end sooner or later by luck, so each
///   enemy is compared only over as many turns as it had in both. Undefined if
///   nobody used any.
///
/// Each part is a distance from 0, the same, to 1, nothing in common. A third
/// or more counts as different, since a player would hardly see less. The whole
/// is different when the average of its parts reaches a third. Order isn't
/// compared: one swapped pair in a long list would make everything different.
///
/// Today's enemies choose without chance. What this finds now comes from the
/// dice alone and is the floor for later phases.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(super) struct Differ {
    pub pairs: u32,
    pub whole: Rate,
    pub opening: Option<Rate>,
    pub targets: Option<Rate>,
    pub powers: Option<Rate>,
    /// The average distance, which moves before the shares above do.
    pub distance: f64,
}

/// Reasons for a turn that made use of the place.
const GROUND: [Why; 7] = [
    Why::Behind,
    Why::Flank,
    Why::Doorway,
    Why::Exit,
    Why::Vantage,
    Why::Shelter,
    Why::Cover,
];

/// Reasons for a stance that a plan of the group gave.
const PLANS: [Why; 8] = [
    Why::Pins,
    Why::Follows,
    Why::Planned,
    Why::Blocks,
    Why::Shields,
    Why::Line,
    Why::Rearguard,
    Why::FallsBack,
];

/// What became of an enemy's nerve.
const NERVE: [Why; 5] = [
    Why::Runs,
    Why::Yields,
    Why::Wild,
    Why::Rallied,
    Why::Recovers,
];

const THIRD: f64 = 1. / 3. - 1e-9;

/// Opening, targets and powers.
pub(super) fn apart(a: &Fight, b: &Fight) -> [Option<f64>; 3] {
    [openings(a, b), targets(a, b), powers(a, b)]
}

fn openings(a: &Fight, b: &Fight) -> Option<f64> {
    let sort = |f: &Fight| {
        let mut m: BTreeMap<String, Count> = BTreeMap::new();
        for x in &f.foes {
            if let Some(o) = &x.opening {
                add(m.entry(x.name.clone()).or_default(), o);
            }
        }
        m
    };
    let (a, b) = (sort(a), sort(b));
    let (mut same, mut all) = (0, 0);
    for (name, x) in &a {
        let Some(y) = b.get(name) else { continue };
        all += x.values().sum::<u32>().min(y.values().sum());
        same += x
            .iter()
            .map(|(k, n)| y.get(k).map_or(0, |m| *n.min(m)))
            .sum::<u32>();
    }
    part(all - same, all)
}

fn targets(a: &Fight, b: &Fight) -> Option<f64> {
    fn wanted(f: &Fight) -> BTreeSet<&String> {
        let most = f.aims.values().max();
        let rows = f.aims.iter().filter(|x| Some(x.1) == most);
        rows.map(|x| x.0).collect()
    }
    let (x, y) = (wanted(a), wanted(b));
    let known = a.party > 1 && !x.is_empty() && !y.is_empty();
    known.then(|| f64::from(u8::from(x.is_disjoint(&y))))
}

fn powers(a: &Fight, b: &Fight) -> Option<f64> {
    let set = |f: &Fight, other: &Fight| {
        let mut out = BTreeSet::new();
        for x in &f.foes {
            let twin = other.foes.iter().find(|y| y.key == x.key);
            let turns = twin.map_or(0, |y| y.turns.min(x.turns));
            let shared = x.powers.iter().filter(|p| turns > 0 && *p.1 <= turns);
            out.extend(shared.map(|p| (x.name.clone(), p.0.clone())));
        }
        out
    };
    let (a, b) = (set(a, b), set(b, a));
    let all = a.union(&b).count() as u32;
    part(all - a.intersection(&b).count() as u32, all)
}

impl Differ {
    fn new(cells: &[Vec<&Fight>]) -> Option<Self> {
        // Each fight against the next twenty. More pairs of the same fights
        // cost time and add little.
        const NEXT: usize = 20;
        let mut whole = (0, 0);
        let mut parts = [(0, 0); 3];
        let mut sum = 0.;
        // One fight meets many others, so there are no more independent pairs
        // than couples. Skills on the same seeds add none.
        let mut couples: BTreeMap<&str, usize> = BTreeMap::new();
        for cell in cells {
            if let Some(f) = cell.first() {
                let n = couples.entry(&f.encounter).or_default();
                *n = (*n).max(cell.len() / 2);
            }
        }
        let worth: usize = couples.into_values().sum();
        for cell in cells {
            for (i, a) in cell.iter().enumerate() {
                for b in cell[i + 1..].iter().take(NEXT) {
                    let d = apart(a, b);
                    let known: Vec<f64> = d.into_iter().flatten().collect();
                    if known.is_empty() {
                        continue;
                    }
                    let mid = known.iter().sum::<f64>() / known.len() as f64;
                    sum += mid;
                    whole.0 += u32::from(mid >= THIRD);
                    whole.1 += 1;
                    for (p, d) in parts.iter_mut().zip(d) {
                        p.0 += u32::from(d.is_some_and(|d| d >= THIRD));
                        p.1 += u32::from(d.is_some());
                    }
                }
            }
        }
        let rate = |(n, of): (u32, u32)| Rate::worth(n, of, (worth as f64).min(of.into()));
        let [opening, targets, powers] = parts.map(rate);
        Some(Self {
            pairs: whole.1,
            whole: rate(whole)?,
            opening,
            targets,
            powers,
            distance: sum / f64::from(whole.1),
        })
    }
}

/// Whether enemies can be told apart by their moves alone.
///
/// One sample is what all enemies of one name did in one fight: how often they
/// took each stance, attack, defense, power and kind of turn. A naive Bayes
/// classifier learns from four fifths of the seeds and names the enemies of the
/// rest, so no fight is on both sides, and neither are fights that share a seed.
/// Every kind is equally likely to it, however often it was met.
///
/// Fewer than three turns aren't a sample. That covers enemies who died before
/// acting: they are counted as `short`, not guessed. Kinds with samples on fewer
/// than five seeds are listed as `thin` and left out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Kinds {
    pub kinds: u32,
    /// Encounters the answer rests on. The others had too few samples.
    pub rooms: u32,
    pub right: Rate,
    /// The average over the kinds, so that a common one cannot carry the rest.
    pub balanced: f64,
    /// What guessing without looking gets.
    pub chance: f64,
    /// Real kind, wrong guess and how often, the worst first.
    pub confused: Vec<(String, String, u32)>,
    pub thin: Vec<String>,
    pub short: u32,
}

struct Sample {
    /// Fights that began alike have the same number.
    twin: usize,
    room: String,
    seed: u32,
    name: String,
    moves: Count,
}

const TURNS: u32 = 3;
const SEEDS: usize = 5;

fn samples(fights: &[&Fight], label: fn(&Foe) -> &str) -> (Vec<Sample>, u32) {
    let mut short = 0;
    let mut out = Vec::new();
    let mut twins = BTreeMap::new();
    for f in fights {
        let next = twins.len();
        let twin = *twins.entry((&f.encounter, f.seed)).or_insert(next);
        let mut names: BTreeMap<&str, (u32, Count)> = BTreeMap::new();
        for x in f.foes.iter().filter(|x| !label(x).is_empty()) {
            let e = names.entry(label(x)).or_default();
            e.0 += x.turns;
            for (k, n) in &x.moves {
                *e.1.entry(k.clone()).or_default() += n;
            }
        }
        for (name, (turns, moves)) in names {
            if turns < TURNS {
                short += 1;
                continue;
            }
            out.push(Sample {
                twin,
                room: f.encounter.clone(),
                seed: f.seed,
                name: name.into(),
                moves,
            });
        }
    }
    (out, short)
}

/// The most likely kind for each sample, learned without the samples that share
/// its fifth of the seeds. `None` if its own kind was in no other fifth.
fn guess(samples: &[Sample]) -> Vec<Option<&str>> {
    let seeds: BTreeSet<u32> = samples.iter().map(|s| s.seed).collect();
    let fold: BTreeMap<u32, usize> = seeds.iter().zip(0..).map(|(&s, n)| (s, n % 5)).collect();
    let words: BTreeSet<&String> = samples.iter().flat_map(|s| s.moves.keys()).collect();
    let mut out = vec![None; samples.len()];
    for part in 0..5 {
        let mut known: BTreeMap<&str, (u32, BTreeMap<&str, u32>)> = BTreeMap::new();
        for s in samples.iter().filter(|s| fold[&s.seed] != part) {
            let e = known.entry(&s.name).or_default();
            for (k, n) in &s.moves {
                e.0 += n;
                *e.1.entry(k).or_default() += n;
            }
        }
        for (s, out) in samples.iter().zip(&mut out) {
            if fold[&s.seed] != part || !known.contains_key(s.name.as_str()) {
                continue;
            }
            let score = |(all, seen): &(u32, BTreeMap<&str, u32>)| -> f64 {
                let all = f64::from(*all) + words.len() as f64;
                let odds = |k: &str| f64::from(seen.get(k).copied().unwrap_or(0) + 1) / all;
                let rows = s.moves.iter();
                rows.map(|(k, &n)| f64::from(n) * odds(k).ln()).sum()
            };
            *out = known
                .iter()
                .map(|(name, k)| (*name, score(k)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0);
        }
    }
    out
}

impl Kinds {
    /// `None` when fewer than two kinds have enough fights. Each group is a
    /// contest of its own: the kinds of one encounter, or all of them.
    fn new(groups: &[Vec<&Fight>], label: fn(&Foe) -> &str) -> Option<Self> {
        let mut thin = BTreeSet::new();
        let mut rooms = BTreeSet::new();
        let (mut short, mut all, mut chance) = (0, 0, 0.);
        let mut twins: BTreeMap<(usize, usize), Vec<(u32, u32)>> = BTreeMap::new();
        let mut names: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        let mut wrong: BTreeMap<(String, String), u32> = BTreeMap::new();
        for (g, group) in groups.iter().enumerate() {
            let (mut rows, few) = samples(group, label);
            short += few;
            let mut seeds: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
            for name in group.iter().flat_map(|f| &f.foes).map(label) {
                if !name.is_empty() {
                    seeds.entry(name.into()).or_default();
                }
            }
            for s in &rows {
                seeds.entry(s.name.clone()).or_default().insert(s.seed);
            }
            rows.retain(|s| seeds[&s.name].len() >= SEEDS);
            let (enough, few): (Vec<_>, Vec<_>) =
                seeds.into_iter().partition(|(_, s)| s.len() >= SEEDS);
            thin.extend(few.into_iter().map(|(n, _)| n));
            if enough.len() < 2 {
                continue;
            }
            for (s, guess) in rows.iter().zip(guess(&rows)) {
                let Some(guess) = guess else { continue };
                rooms.insert(s.room.clone());
                let right = guess == s.name;
                let one = u32::from(right);
                twins.entry((g, s.twin)).or_default().push((one, 1));
                let e = names.entry(s.name.clone()).or_default();
                *e = (e.0 + one, e.1 + 1);
                if !right {
                    let pair = (s.name.clone(), guess.to_string());
                    *wrong.entry(pair).or_default() += 1;
                }
                all += 1;
                chance += 1. / enough.len() as f64;
            }
        }
        let mut confused: Vec<_> = wrong.into_iter().map(|((a, b), n)| (a, b, n)).collect();
        confused.sort_by_key(|c| std::cmp::Reverse(c.2));
        let shares = names.values().map(|n| f64::from(n.0) / f64::from(n.1));
        Some(Self {
            right: Rate::pooled(twins.into_values())?,
            balanced: shares.sum::<f64>() / names.len() as f64,
            kinds: names.len() as u32,
            rooms: rooms.len() as u32,
            chance: chance / f64::from(all),
            confused,
            thin: thin.into_iter().collect(),
            short,
        })
    }
}

/// The same fights with a rested and with a worn party.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Worn {
    pub rested: Line,
    pub worn: Line,
    /// Fights that went differently in any way.
    pub changed: u32,
}

/// Each encounter that was fought both ways, then all of them together. Only
/// fights on the same seeds are compared.
fn worn(rested: &[Fight], worn: &[Fight]) -> Vec<Worn> {
    let key = |f: &Fight| (f.encounter.clone(), f.skill, f.seed);
    let rested: BTreeMap<_, _> = rested.iter().map(|f| (key(f), f)).collect();
    let (a, b): (Vec<Fight>, Vec<Fight>) = worn
        .iter()
        .filter_map(|f| Some(((*rested.get(&key(f))?).clone(), f.clone())))
        .unzip();
    let line = |e: Option<&str>| Worn {
        rested: Line::new(e, None, None, &a),
        worn: Line::new(e, None, None, &b),
        changed: a
            .iter()
            .zip(&b)
            .filter(|x| e.is_none_or(|e| e == x.0.encounter))
            .filter(|x| {
                Fight {
                    worn: true,
                    ..x.0.clone()
                } != *x.1
            })
            .count() as u32,
    };
    let each = encounters(&a).into_iter().map(|e| line(Some(e)));
    each.chain((!a.is_empty()).then(|| line(None))).collect()
}

/// What a set of fights says, for each encounter and skill and together. The
/// fights of a worn party count only in `worn`, and in the warnings about fights
/// that went wrong.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Summary {
    pub version: u32,
    /// Slower than the game people play. Don't judge times by it.
    pub debug: bool,
    pub fights: u32,
    /// Read these first. An empty list means nothing suspicious was found.
    pub warnings: Vec<String>,
    pub rows: Vec<Line>,
    /// Each encounter with all skills together.
    pub rooms: Vec<Line>,
    pub skills: Vec<Line>,
    pub normal: Line,
    pub bosses: Line,
    pub all: Line,
    /// Each encounter that was fought both ways, then all of these together.
    pub worn: Vec<Worn>,
    /// Among every kind in the set.
    pub kinds: Option<Kinds>,
    /// Among the kinds that stand in the same fight, which is what a player
    /// has to tell apart.
    pub kinds_here: Option<Kinds>,
    /// How often the moves of a group give away whom it fights for.
    pub factions: Option<Kinds>,
}

/// The encounters in the order they were played.
pub(super) fn encounters(fights: &[Fight]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for f in fights {
        if !out.contains(&f.encounter.as_str()) {
            out.push(&f.encounter);
        }
    }
    out
}

/// Fights that began with the same dice in the same place. Only the player's
/// skill differs, so they aren't independent.
fn twins<'a>(set: &[&'a Fight]) -> Vec<Vec<&'a Fight>> {
    let mut out: BTreeMap<(&str, u32), Vec<&Fight>> = BTreeMap::new();
    for f in set {
        out.entry((&f.encounter, f.seed)).or_default().push(f);
    }
    out.into_values().collect()
}

impl Line {
    fn new(
        encounter: Option<&str>,
        skill: Option<Skill>,
        boss: Option<bool>,
        all: &[Fight],
    ) -> Self {
        let set: Vec<&Fight> = all
            .iter()
            .filter(|f| encounter.is_none_or(|e| e == f.encounter))
            .filter(|f| skill.is_none_or(|s| s == f.skill))
            .filter(|f| boss.is_none_or(|b| b == f.boss))
            .collect();
        let twins = twins(&set);
        let ended = |e: End| set.iter().filter(|f| f.end == e).count() as u32;
        let total = |v: fn(&Fight) -> u32| set.iter().map(|f| v(f)).sum::<u32>();
        let pooled = |v: fn(&Fight) -> (u32, u32)| {
            Rate::pooled(twins.iter().map(|t| t.iter().map(|f| v(f)).collect()))
        };
        let merged = |v: fn(&Fight) -> &Count| {
            let mut out = Count::new();
            for (k, n) in set.iter().flat_map(|f| v(f)) {
                *out.entry(k.clone()).or_default() += n;
            }
            out
        };
        let mean = |&(name, v): &(&'static str, Value)| {
            let group = |t: &Vec<&Fight>| t.iter().filter_map(|f| v(f)).collect();
            let m = Mean::new(twins.iter().map(group).collect())?;
            let low = m.low.map(|l| l.max(0.));
            Some((name, Mean { low, ..m }))
        };
        let known = set.iter().any(|f| f.recorded);
        let said = |ask: &str, reasons: &[Why]| -> Count {
            let all = merged(|f| &f.reasons);
            let of = |w: &Why| {
                let n = all.get(&format!("{ask}: {}", w.label()))?;
                Some((w.label().to_owned(), *n))
            };
            reasons.iter().filter_map(of).collect()
        };
        let busy: Vec<_> = set.iter().filter(|f| f.open >= FEW).collect();
        let mut cells: BTreeMap<(&str, Skill), Vec<&Fight>> = BTreeMap::new();
        for f in &set {
            cells.entry((&f.encounter, f.skill)).or_default().push(f);
        }
        let wins = pooled(|f| (u32::from(f.end == End::Won), 1));
        Self {
            encounter: encounter.map(Into::into),
            skill,
            boss: boss.or(encounter.and(set.first().map(|f| f.boss))),
            fights: set.len() as u32,
            won: ended(End::Won),
            lost: ended(End::Lost),
            unfinished: ended(End::Unfinished),
            wins,
            needed: wins.map(|w| needed(w.rate, 0.05)),
            means: VALUES.iter().filter_map(mean).collect(),
            timely: pooled(|f| (u32::from(timely(f)), 1)),
            foolish: pooled(|f| (f.foolish.unwrap_or(0), f.foolish.map_or(0, |_| turns(f)))),
            idle: known.then(|| total(|f| f.idle.unwrap_or(0))),
            helpless: known.then(|| total(|f| f.helpless.unwrap_or(0))),
            wasted: total(|f| f.wasted),
            exposed: pooled(|f| (f.exposed, f.turns)),
            prone: pooled(|f| (f.prone, f.turns)),
            hits: pooled(|f| (f.connected, f.attacks)),
            hurt: pooled(|f| (f.hurt, f.attacks)),
            busy: busy.len() as u32,
            top: pooled(|f| {
                if f.open < FEW {
                    (0, 0)
                } else {
                    (f.top, f.open)
                }
            }),
            even: (!busy.is_empty()).then(|| {
                let open: u32 = busy.iter().map(|f| f.open).sum();
                busy.iter().map(|f| f.even).sum::<f64>() / f64::from(open)
            }),
            bullied: pooled(|f| {
                if f.open < FEW {
                    (0, 0)
                } else {
                    (u32::from(f.top > f.open.div_ceil(2)), 1)
                }
            }),
            same: pooled(|f| (f.same, pairs(f))),
            same_even: (total(pairs) > 0).then(|| {
                let even: f64 = set.iter().map(|f| f.same_even).sum();
                even / f64::from(total(pairs))
            }),
            unseen: pooled(|f| {
                let idle = f.foes.iter().filter(|x| x.turns == 0);
                (idle.count() as u32, f.foes.len() as u32)
            }),
            quiet: pooled(|f| (u32::from(turns(f) == 0), u32::from(!f.foes.is_empty()))),
            lost_turns: total(|f| f.lost_turns),
            lost_twice: total(|f| f.lost_twice),
            held_turns: total(|f| f.held_turns),
            held_twice: total(|f| f.held_twice),
            differ: Differ::new(&cells.into_values().collect::<Vec<_>>()),
            ends: known.then(|| merged(|f| &f.ends)),
            did: merged(|f| &f.did),
            ground: known.then(|| said("Turn", &GROUND)),
            plans: known.then(|| said("Stance", &PLANS)),
            nerve: known.then(|| said("Nerve", &NERVE)),
            think: Think::new(&set),
        }
    }
}

impl Summary {
    pub fn new(all: &[Fight]) -> Self {
        let (tired, fights): (Vec<Fight>, Vec<Fight>) = all.iter().cloned().partition(|f| f.worn);
        let fights = &fights[..];
        let names = encounters(fights);
        let cells = names
            .iter()
            .flat_map(|&e| SKILLS.map(|s| Line::new(Some(e), Some(s), None, fights)));
        let here: Vec<Vec<&Fight>> = names
            .iter()
            .map(|e| fights.iter().filter(|f| f.encounter == *e).collect())
            .collect();
        let used = |l: &Line| l.fights > 0;
        let mut s = Self {
            version: VERSION,
            debug: cfg!(debug_assertions),
            fights: fights.len() as u32,
            warnings: Vec::new(),
            rows: cells.filter(used).collect(),
            rooms: names
                .iter()
                .map(|&e| Line::new(Some(e), None, None, fights))
                .collect(),
            skills: SKILLS
                .map(|k| Line::new(None, Some(k), None, fights))
                .into_iter()
                .filter(used)
                .collect(),
            normal: Line::new(None, None, Some(false), fights),
            bosses: Line::new(None, None, Some(true), fights),
            all: Line::new(None, None, None, fights),
            worn: worn(fights, &tired),
            kinds: Kinds::new(&[fights.iter().collect()], |x| &x.name),
            kinds_here: Kinds::new(&here, |x| &x.name),
            factions: Kinds::new(&[fights.iter().collect()], |x| &x.faction),
        };
        s.warnings = s.doubts(all);
        s
    }

    fn doubts(&self, fights: &[Fight]) -> Vec<String> {
        let mut out = Vec::new();
        let mut say = |n: usize, what: &str| {
            if n > 0 {
                out.push(format!("{n} {what}"));
            }
        };
        let of = |v: fn(&Fight) -> bool| fights.iter().filter(|f| v(f)).count();
        say(
            usize::from(self.fights == 0),
            "empty set. Nothing was measured.",
        );
        say(
            of(|f| f.end == End::Unfinished),
            "fights unfinished. Counted as not won, left out of the length.",
        );
        say(
            of(|f| !f.recorded),
            "fights without written decisions. Idle turns and endings unknown.",
        );
        say(
            of(|f| f.mismatch > 0),
            "fights where the rows disagree with what was seen.",
        );
        say(
            of(|f| f.unread > 0),
            "fights with attacks whose result could not be read.",
        );
        say(
            of(|f| f.stuck > 0),
            "fights where the simulated person entered something that did nothing.",
        );
        say(
            of(|f| !f.worn && f.party > 1 && f.open < FEW),
            "fights of a party with fewer than 4 attacks that had a choice of hero. Left out of the attacks on one hero, not of the pairs.",
        );
        let seen: BTreeSet<_> = fights
            .iter()
            .map(|f| (&f.encounter, f.worn, f.skill, f.seed))
            .collect();
        say(
            fights.len() - seen.len(),
            "fights repeat an encounter, skill and seed. Intervals are too narrow.",
        );
        let cells = self.rows.iter().chain(&self.skills);
        say(
            cells.filter(|l| l.fights < 20).count(),
            "cells of the first table with fewer than 20 fights.",
        );
        say(
            usize::from(self.kinds.is_none() && self.fights > 0),
            "answer missing: telling enemies apart needs two kinds with 3 turns in a fight on 5 seeds.",
        );
        if let Some(k) = &self.kinds {
            say(
                k.thin.len(),
                "kinds of enemy with 3 turns in a fight on fewer than 5 seeds. Not told apart.",
            );
            say(
                k.short as usize,
                "times a kind had fewer than 3 turns in a fight. Not used to tell it apart.",
            );
            say(
                usize::from(k.right.of < 30) * k.right.of as usize,
                "samples only for telling the kinds apart. Too few to trust.",
            );
        }
        say(
            usize::from(self.debug && self.all.think.is_some()),
            "build with debug checks. Thinking times are above the real ones.",
        );
        out
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::gate::choice::Reason;
    use discipline::Gift;

    static HERE: Encounter = Encounter {
        id: "here",
        chapter: Chapter::Convent,
        title: "A bare floor",
        room: prague::Room::Night,
        floor: 1,
        foes: &[],
        boss: false,
        setup: |_| (),
    };

    fn scene() -> Handle {
        Handle(crate::live::Live::new(Default::default()))
    }

    /// A gate moved by hand and the watch that looks at it. Heroes stand a
    /// metre apart at 0, enemies two metres in front of them.
    struct Play {
        g: Gate,
        h: Handle,
        w: Watch,
    }

    fn play(heroes: usize, foes: usize) -> Play {
        let mut c = Campaign::starting(true, false, Level::Standard);
        c.party.others = party::Partner::cast(false);
        c.party.others.truncate(heroes - 1);
        let mut g = Gate::new(442, c, None);
        g.map = nav::Map::practice_floor();
        for i in 0..heroes + foes {
            let hero = i < heroes;
            let row = if hero { i } else { i - heroes } as f32;
            let (kind, x) = if hero {
                (Kind::Christof, 0.)
            } else {
                (Kind::Szlachta, 2. * METRE)
            };
            let mut u = Unit::new(1 + i as i32, 50 + i, kind, [x, row * METRE, 0.], 0);
            u.engaged = true;
            if hero {
                u.person = Some(match i {
                    HERO => Person::Christof,
                    _ => g.campaign.party.others[i - 1].person,
                });
                u.f = Gate::equipped_fighter(&g.campaign, 0);
            } else {
                u.f = kind.opponent(&g.campaign);
            }
            g.units.push(u);
        }
        g.hud.views.visible = vec![true; heroes + foes];
        g.order = (0..heroes + foes).collect();
        g.target = Some(heroes);
        g.round = 1;
        g.phase = Phase::Player;
        g.remaining = 5. * METRE;
        g.blood_bar();
        let w = Watch::new(&g);
        Play { g, h: scene(), w }
    }

    impl Play {
        fn step(&mut self, change: impl FnOnce(&mut Gate)) {
            self.tell(Vec::new(), change);
        }
        fn tell(&mut self, rows: Vec<Choice>, change: impl FnOnce(&mut Gate)) {
            change(&mut self.g);
            self.w.look(&self.g, &self.h, rows);
        }
        /// The next actor is up. Heroes act from the first slot.
        fn turn(&mut self, round: u32, n: usize) {
            self.step(|g| {
                g.round = round;
                g.turn = n;
                g.phase = if g.order[n] < g.team() {
                    g.take_control(g.order[n]);
                    Phase::Player
                } else {
                    Phase::Enemy
                };
            });
        }
        fn swing(&mut self, defense: Defense) {
            self.step(|g| {
                g.pending = Some(Impact {
                    who: g.current(),
                    to: HERO,
                    kind: Attack::Strike,
                    defense,
                });
                g.phase = Phase::Resolve;
            });
        }
        fn land(&mut self, word: &str) {
            self.step(|g| {
                g.pending = None;
                g.trace(word.into());
            });
        }
        fn pass(&mut self) {
            self.step(|g| g.phase = Phase::Resolve);
        }
        fn end(self, end: End) -> Fight {
            self.w.close(&self.g, &HERE, Skill::New, 7, end)
        }
        fn row(&self, a: Act) -> Vec<Choice> {
            let u = &self.g.units[self.g.current()];
            vec![Choice {
                round: self.g.round,
                key: u.key,
                name: u.name(),
                hero: self.g.hero().person.unwrap(),
                ask: Ask::Turn,
                options: vec![Reason {
                    pick: Pick::Turn(a),
                    // Any reason will do.
                    why: Why::Nearest,
                }],
            }]
        }
    }

    fn line(f: &[Fight]) -> Line {
        Line::new(None, None, None, f)
    }
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 5e-4
    }
    fn count(rows: &[(&str, u32)]) -> Count {
        rows.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn a_fight_without_an_enemy_turn_leaves_shares_undefined() {
        let mut p = play(1, 1);
        p.pass();
        p.step(|g| {
            g.campaign.level_mut().fights += 1;
            g.round = 0;
            g.phase = Phase::Explore;
        });
        let f = p.end(End::Won);
        assert_eq!((f.encounter.as_str(), f.seed, f.steps), ("here", 7, 2));
        assert_eq!((f.turns, f.attacks, f.open, f.rounds), (0, 0, 0, 1));
        assert_eq!((f.idle, f.foolish), (None, None));
        assert_eq!(f.foes.len(), 1);
        assert_eq!(f.foes[0].opening, None);
        let l = line(&[f]);
        assert_eq!((l.unseen.unwrap().rate, l.quiet.unwrap().rate), (1., 1.));
        assert_eq!((l.won, l.wins.unwrap().rate), (1, 1.));
        assert_eq!(
            (l.hits, l.exposed, l.foolish, l.top),
            (None, None, None, None)
        );
        assert!(l.differ.is_none() && l.think.is_none());
    }

    #[test]
    fn a_blow_counts_by_the_word_it_wrote() {
        let mut p = play(1, 1);
        for (round, word) in [
            "Hit   /   Christof suffers 2 lethal",
            "Soaked",
            "Bite   /   Christof suffers 1 aggravated",
            "Grappled",
            "Counter   /   Szlachta suffers 1 lethal",
            "Miss",
            "Dodged",
            "No damage",
            "No wounds",
        ]
        .into_iter()
        .enumerate()
        {
            p.turn(round as u32 + 1, 1);
            p.swing(Defense::None);
            p.land(word);
        }
        // Without a new word the old ones don't count.
        p.turn(10, 1);
        p.swing(Defense::None);
        p.step(|g| g.pending = None);
        let f = p.end(End::Lost);
        assert_eq!((f.attacks, f.connected, f.hurt, f.unread), (10, 6, 2, 1));
        assert_eq!((f.turns, f.did.clone()), (10, count(&[("Attack", 10)])));
        let l = line(&[f]);
        assert_eq!(l.hits.unwrap().rate, 0.6);
    }

    #[test]
    fn a_word_is_new_even_when_the_history_is_full() {
        let mut p = play(1, 1);
        for i in 0..200 {
            p.g.trace(format!("Line {i}"));
        }
        for round in 1..=3 {
            p.turn(round, 1);
            p.swing(Defense::None);
            p.land("Miss");
        }
        let f = p.end(End::Lost);
        assert_eq!((f.attacks, f.connected, f.unread), (3, 0, 0));
    }

    #[test]
    fn losses_stay_with_the_person_when_control_moves() {
        let mut p = play(2, 1);
        p.pass();
        p.step(|g| g.units[HERO].f.wounds = 2);
        p.step(|g| g.take_control(1));
        assert_eq!(p.g.hero().person, Some(Person::Wilhem));
        p.step(|g| g.units[HERO].f.wounds = 1);
        // Christof heals one and is hurt again.
        p.step(|g| g.units[1].f.wounds = 1);
        p.step(|g| g.units[1].f.wounds = 3);
        let pool = |g: &mut Gate, n: u8| {
            let v = g.campaign.journey.vitae.as_mut().unwrap();
            v.pool = n;
        };
        p.step(|g| {
            pool(g, 9);
            g.phase = Phase::Player;
        });
        p.step(|g| pool(g, 7));
        p.step(|g| {
            pool(g, 6);
            g.phase = Phase::Resolve;
        });
        let before = (p.w.f.blood_spent, p.w.f.blood_drained);
        p.step(|g| pool(g, 2));
        p.step(|g| g.take_control(1));
        let after = (p.w.f.blood_spent, p.w.f.blood_drained);
        assert_eq!((after.0 - before.0, after.1 - before.1), (0, 4));
        let f = p.end(End::Lost);
        assert_eq!((f.wounds, f.wounds_left, f.down), (5, 4, 0));
        assert_eq!(f.blood_spent, 3);
    }

    #[test]
    fn supplies_count_for_the_whole_party() {
        let mut p = play(2, 1);
        let had = p.g.campaign.bag.count(Item::Arrow);
        assert!(had > 2 && p.g.campaign.bag.count(Item::Elixir) > 0);
        p.step(|g| {
            assert!(g.campaign.bag.take(Item::Arrow));
            assert!(g.campaign.bag.take(Item::Elixir));
        });
        p.step(|g| g.take_control(1));
        p.step(|g| assert!(g.campaign.bag.take(Item::Flask)));
        // A find takes nothing back.
        p.step(|g| g.campaign.bag.add(Item::Flask, 3));
        let f = p.end(End::Lost);
        assert_eq!((f.items, f.ammo), (2, 1));
    }

    /// Four attacks, three of them on Christof, who starts in the first slot.
    fn four(mut p: Play, only: bool) -> Fight {
        for round in 1..=4 {
            if round == 4 && !only {
                p.step(|g| g.take_control(1));
            }
            let n = p.g.team();
            p.turn(round, n);
            p.swing(Defense::None);
            p.land("Miss");
        }
        p.end(End::Lost)
    }

    /// Otherwise a fight from an earlier report would look changed.
    #[test]
    fn even_picks_read_back_as_written() {
        let three = vec![Person::Christof, Person::Serena, Person::Wilhem];
        for n in 2..60 {
            let (_, even) = same(&vec![three.clone(); n]);
            let text = serde_json::to_string(&even).unwrap();
            assert_eq!(serde_json::from_str::<f64>(&text).unwrap(), even, "{n}");
        }
    }

    #[test]
    fn bullying_needs_another_hero_in_reach() {
        let f = four(play(2, 1), false);
        assert_eq!((f.attacks, f.open, f.top), (4, 4, 3));
        // The fullest of two boxes for four balls: (2*4 + 8*3 + 6*2) / 16.
        assert!((f.even - 2.75).abs() < 0.08, "{}", f.even);
        assert_eq!(f.aims, count(&[("Christof", 3)]));
        // Three of the six pairs, and as many by chance.
        assert_eq!((f.same, f.same_even), (3, 3.));
        let l = line(&[f]);
        assert_eq!((l.top.unwrap().rate, l.bullied.unwrap().count), (0.75, 1));
        assert_eq!((l.same.unwrap().rate, l.same_even), (0.5, Some(0.5)));
        assert_eq!(l.busy, 1);

        let f = four(play(1, 1), true);
        assert_eq!((f.attacks, f.open, f.top, f.even), (4, 0, 0, 0.));
        let l = line(std::slice::from_ref(&f));
        assert_eq!((l.busy, l.top, l.even, l.bullied), (0, None, None, None));
        assert_eq!((l.same, l.same_even), (None, None));
        let warned = |f: Fight| {
            let s = Summary::new(&[f]);
            s.warnings.iter().any(|w| w.contains("choice of hero"))
        };
        assert!(!warned(f.clone()) && warned(Fight { party: 2, ..f }));
    }

    #[test]
    fn pairs_on_one_hero_need_no_long_fight() {
        let [a, b, c] = [Person::Christof, Person::Wilhem, Person::Serena];
        assert_eq!(same(&[vec![a, b]]), (0, 0.));
        // Two of the four combinations meet, then one of the four.
        assert_eq!(same(&[vec![a, b], vec![a, b]]), (1, 0.5));
        assert_eq!(same(&[vec![a, b], vec![c, b]]), (0, 0.25));
        // Two fights of two attacks, and a single attack without a pair.
        let one = |seed, open, same, same_even| Fight {
            open,
            same,
            same_even,
            party: 2,
            ..Fight::new("a", Skill::New, seed, End::Won)
        };
        let l = line(&[one(0, 2, 1, 0.5), one(1, 2, 1, 0.5), one(2, 1, 0, 0.)]);
        let r = l.same.unwrap();
        assert_eq!((r.count, r.of, r.worth), (2, 2, 2.));
        assert_eq!(l.same_even, Some(0.5));
    }

    #[test]
    fn a_hero_out_of_reach_was_no_choice() {
        // 480 units away. The arm takes 107 at most, the legs 275.
        let mut p = play(2, 1);
        p.g.units[1].at = [-280., 280., 0.];
        assert_eq!(four(p, true).open, 0);
        let mut p = play(2, 1);
        p.g.units[1].at = [-280., 280., 0.];
        p.g.remaining = 480.;
        assert_eq!(four(p, true).open, 4);
        // A corpse isn't one either, and neither is anyone while held.
        let mut p = play(2, 1);
        p.g.units[1].f.wounds = 99;
        assert_eq!(four(p, true).open, 0);
        let mut p = play(2, 1);
        p.g.rules.grip = Some(tactics::Grip {
            foe: 2,
            clinch: false,
            holder: HERO,
        });
        assert_eq!(four(p, true).open, 0);
    }

    #[test]
    fn turns_end_as_written_down() {
        let mut p = play(1, 1);
        for (round, act) in [Act::Idle, Act::Advance, Act::Lost, Act::Advance]
            .into_iter()
            .enumerate()
        {
            p.turn(round as u32 + 1, 1);
            let rows = p.row(act);
            p.tell(rows, |g| {
                if round == 3 {
                    g.units[1].at[0] += METRE;
                }
                g.phase = Phase::Resolve;
            });
            // Too hurt for any dice in its second turn.
            p.g.units[1].f.wounds = if round == 0 { 6 } else { 0 };
        }
        p.turn(5, 1);
        p.swing(Defense::None);
        let rows = p.row(Act::Attack);
        p.tell(rows, |g| g.pending = None);
        // This turn never showed: a hold kept the enemy from acting.
        let rows = p.row(Act::Struggle);
        p.tell(rows, |_| ());
        let f = p.end(End::Lost);
        // The advance on the spot is idle too. The lost target is not.
        assert_eq!((f.turns, f.rows, f.mismatch), (5, 6, 0));
        assert_eq!((f.idle, f.foolish), (Some(2), Some(2)));
        assert_eq!(f.helpless, Some(1));
        let ends = [
            ("Advance", 2),
            ("Attack", 1),
            ("Idle", 1),
            ("Lost", 1),
            ("Struggle", 1),
        ];
        assert_eq!(f.ends, count(&ends));
        assert_eq!(f.did, count(&[("Attack", 1), ("Move", 1), ("Other", 3)]));
        assert_eq!(f.reasons, count(&[("Turn: nearest", 6)]));
        assert_eq!(f.foes[0].turns, 6);
        let l = line(&[f]);
        assert!(near(l.foolish.unwrap().rate, 2. / 6.));
    }

    #[test]
    fn rows_that_contradict_the_fight_are_reported() {
        let mut p = play(1, 1);
        p.turn(1, 1);
        let rows = p.row(Act::Attack);
        p.tell(rows, |g| g.phase = Phase::Resolve);
        // And a turn without a row.
        p.turn(2, 1);
        p.pass();
        p.turn(3, 0);
        let f = p.end(End::Lost);
        assert_eq!((f.turns, f.rows, f.mismatch), (2, 1, 2));
        let s = Summary::new(&[f]);
        assert!(s.warnings.iter().any(|w| w.contains("disagree")));
    }

    /// One enemy raises a power in its first turn, then has three more turns.
    /// It attacks in those listed.
    fn waste(power: Gift, blows: &[u32], ready: impl FnOnce(&mut Gate)) -> u32 {
        let mut p = play(1, 1);
        p.step(ready);
        for round in 1..=4 {
            p.turn(round, 1);
            if round == 1 {
                p.step(|g| g.units[1].hostile_mut().used.push(power));
            }
            if blows.contains(&round) {
                p.swing(Defense::None);
                p.land("Miss");
            }
        }
        p.turn(5, 0);
        let f = p.end(End::Lost);
        assert_eq!(f.foes[0].opening.as_deref(), Some(power.label()));
        f.wasted
    }

    #[test]
    fn a_power_is_wasted_only_where_that_is_certain() {
        let same = |_: &mut Gate| ();
        let blood = |pool| {
            move |g: &mut Gate| {
                let v = vitae::Vitae::christof(true);
                g.campaign.journey.vitae = Some(vitae::Vitae { pool, ..v });
            }
        };
        let safe = |g: &mut Gate| g.units[HERO].hostile_mut().protection = 2;
        assert_eq!(waste(Gift::Theft, &[], blood(0)), 1);
        assert_eq!(waste(Gift::Theft, &[], blood(5)), 0);
        assert_eq!(waste(Gift::Rigor, &[], safe), 1);
        assert_eq!(waste(Gift::Rigor, &[], same), 0);
        assert_eq!(waste(Gift::Maw, &[2, 3], same), 1);
        assert_eq!(waste(Gift::Maw, &[1], same), 0);
        assert_eq!(waste(Gift::Bone, &[4], same), 1);
        assert_eq!(waste(Gift::Bone, &[3], same), 0);
        assert_eq!(waste(Gift::Endurance, &[], same), 0);
    }

    #[test]
    fn a_power_nobody_lived_to_use_is_no_waste() {
        let mut p = play(1, 1);
        p.turn(1, 1);
        p.step(|g| g.units[1].hostile_mut().used.push(Gift::Bone));
        p.turn(2, 1);
        p.turn(2, 0);
        assert_eq!(p.end(End::Won).wasted, 0);
    }

    /// The enemy walks from `from` to 4 m before a hero with a bow in hand.
    fn walk(from: f32, bow: bool, cover: u8, strike: bool) -> u32 {
        let mut p = play(1, 1);
        p.g.units[1].at = [from * METRE, 0., 0.];
        p.g.campaign.bag.equip(Item::Bow);
        p.g.campaign.bag.ranged = bow;
        p.turn(1, 1);
        let h = scene();
        p.step(|g| assert!(g.walk_to(&h, 1, [0.; 3], Goal::Enemy(HERO))));
        p.step(|g| {
            g.walk = None;
            g.units[1].at = [4. * METRE, 0., 0.];
            g.units[1].condition.cover = cover;
        });
        if strike {
            p.swing(Defense::None);
            p.land("Miss");
        }
        p.turn(2, 0);
        p.end(End::Lost).exposed
    }

    #[test]
    fn walking_into_fire_needs_a_ready_weapon_and_no_cover() {
        assert_eq!(walk(5.5, true, 0, false), 1);
        assert_eq!(walk(5.5, false, 0, false), 0);
        assert_eq!(walk(5.5, true, 1, false), 0);
        assert_eq!(walk(5.5, true, 0, true), 0);
        // Half a metre is no advance, and walking away is none either.
        assert_eq!(walk(4.5, true, 0, false), 0);
        assert_eq!(walk(2., true, 0, false), 0);
    }

    #[test]
    fn a_foolish_turn_counts_once() {
        let mut p = play(1, 1);
        p.g.units[1].at = [5.5 * METRE, 0., 0.];
        p.g.campaign.bag.equip(Item::Bow);
        p.g.campaign.bag.ranged = true;
        p.turn(1, 1);
        // It readies a blow, never strikes and stops in the open.
        let h = scene();
        p.step(|g| {
            g.units[1].hostile_mut().used.push(Gift::Maw);
            assert!(g.walk_to(&h, 1, [0.; 3], Goal::Enemy(HERO)));
        });
        let rows = p.row(Act::Advance);
        p.tell(rows, |g| {
            g.walk = None;
            g.units[1].at = [4. * METRE, 0., 0.];
        });
        p.turn(2, 1);
        let rows = p.row(Act::Idle);
        p.tell(rows, |g| g.phase = Phase::Resolve);
        p.turn(3, 0);
        let f = p.end(End::Lost);
        assert_eq!((f.turns, f.wasted, f.exposed, f.idle), (2, 1, 1, Some(1)));
        assert_eq!(f.foolish, Some(2));
        assert_eq!(line(&[f]).foolish.unwrap().of, 2);
    }

    #[test]
    fn helpless_is_held_or_without_a_die() {
        let idle = |ready: fn(&mut Gate)| {
            let mut p = play(1, 1);
            p.step(ready);
            p.turn(1, 1);
            let rows = p.row(Act::Idle);
            p.tell(rows, |g| g.phase = Phase::Resolve);
            p.turn(2, 0);
            let f = p.end(End::Lost);
            assert_eq!(f.idle, Some(1));
            (f.helpless.unwrap(), f.prone)
        };
        assert_eq!(idle(|_| ()), (0, 0));
        // It can get up, so lying around is its own fault.
        assert_eq!(idle(|g| g.units[1].condition.prone = true), (0, 1));
        assert_eq!(idle(|g| g.units[1].f.wounds = 6), (1, 0));
        let hold = |g: &mut Gate| {
            g.rules.grip = Some(tactics::Grip {
                foe: 1,
                clinch: false,
                holder: HERO,
            });
        };
        assert_eq!(idle(hold), (1, 0));
    }

    #[test]
    fn a_turn_is_lost_only_without_a_choice() {
        let mut p = play(2, 1);
        // Wilhem is in the order each round. He never acts in 1 and 2, spends
        // round 3 on a defense and loses round 4.
        for round in 1..=4 {
            let slot = |g: &Gate, who| {
                let own = |&n: &usize| g.units[g.order[n]].person == Some(who);
                (0..g.order.len()).find(own).unwrap()
            };
            let n = slot(&p.g, Person::Christof);
            p.turn(round, n);
            p.turn(round, 2);
            if round == 3 {
                p.step(|g| {
                    g.take_control(1);
                    g.phase = Phase::React;
                });
                assert_eq!(p.g.hero().person, Some(Person::Wilhem));
                p.step(|g| {
                    g.units[HERO].acted = true;
                    g.phase = Phase::Resolve;
                });
                p.step(|g| g.units[HERO].acted = false);
            }
        }
        // Round 5 has begun but isn't over.
        p.turn(5, 2);
        let f = p.end(End::Lost);
        assert_eq!((f.lost_turns, f.lost_twice), (3, 1));
        assert_eq!((f.held_turns, f.held_twice), (3, 1));
    }

    #[test]
    fn a_held_hero_has_a_turn_but_not_a_free_one() {
        let mut p = play(1, 1);
        for round in 1..=3 {
            p.step(|g| {
                g.rules.grip = Some(tactics::Grip {
                    foe: 1,
                    clinch: false,
                    holder: 1,
                });
            });
            p.turn(round, 0);
            p.turn(round, 1);
        }
        p.turn(4, 0);
        let f = p.end(End::Lost);
        assert_eq!((f.lost_turns, f.lost_twice), (0, 0));
        // It began free in round 1.
        assert_eq!((f.held_turns, f.held_twice), (2, 1));
    }

    #[test]
    fn celerity_gives_a_turn_of_its_own() {
        let mut p = play(1, 1);
        p.turn(1, 1);
        p.swing(Defense::None);
        p.land("Miss");
        p.step(|g| {
            let powers = &mut g.units[1].condition.powers;
            powers.late = true;
            powers.pending = 0;
            g.phase = Phase::Enemy;
        });
        p.swing(Defense::None);
        p.land("Miss");
        p.step(|g| {
            g.units[1].condition.powers.late = false;
            g.turn = 0;
            g.round = 2;
            g.phase = Phase::Player;
        });
        let f = p.end(End::Lost);
        assert_eq!((f.turns, f.attacks), (2, 2));
        assert_eq!(f.did, count(&[("Attack", 2)]));
    }

    /// The recorder writes one row for a turn and its Celerity action: at once
    /// if the first action was an attack, otherwise after the second.
    #[test]
    fn a_celerity_action_without_a_row_is_no_contradiction() {
        for first in [true, false] {
            let mut p = play(1, 1);
            p.turn(1, 1);
            p.step(|g| g.units[1].hostile_mut().used.push(Gift::Speed));
            if first {
                p.swing(Defense::None);
                let row = p.row(Act::Attack);
                p.tell(row, |g| {
                    g.pending = None;
                    g.trace("Miss".into());
                });
            }
            p.step(|g| {
                g.units[1].condition.powers.late = true;
                g.phase = Phase::Enemy;
            });
            p.swing(Defense::None);
            let row = if first {
                Vec::new()
            } else {
                p.row(Act::Attack)
            };
            p.tell(row, |g| {
                g.pending = None;
                g.trace("Miss".into());
            });
            p.step(|g| g.units[1].condition.powers.late = false);
            p.turn(2, 0);
            let f = p.end(End::Lost);
            assert_eq!((f.turns, f.rows, f.mismatch), (2, 1, 0), "{first}");
        }
    }

    #[test]
    fn a_burst_is_judged_by_the_word_for_its_target() {
        let burst = |words: &[&str]| {
            let mut p = play(2, 1);
            p.turn(1, 2);
            p.swing(Defense::None);
            p.step(|g| {
                g.pending = None;
                for w in words {
                    g.trace((*w).into());
                }
            });
            let f = p.end(End::Lost);
            (f.connected, f.hurt, f.unread)
        };
        let hurt = "Hit   /   Christof suffers 2 lethal";
        assert_eq!(burst(&[hurt, "Miss", "Soaked"]), (1, 1, 0));
        assert_eq!(burst(&["Miss", hurt]), (0, 0, 0));
        assert_eq!(burst(&["Turned"]), (0, 0, 0));
        assert_eq!(burst(&["Soaked", hurt, "Botch"]), (1, 0, 0));
    }

    #[test]
    fn a_blow_by_hand_shows_the_enemy_defense() {
        let mut p = play(1, 1);
        p.step(|g| {
            g.pending = Some(Impact {
                who: HERO,
                to: 1,
                kind: Attack::Strike,
                defense: Defense::Dodge(3),
            });
        });
        p.land("Hit");
        let f = p.end(End::Won);
        assert_eq!((f.attacks, f.connected), (0, 0));
        assert_eq!(f.foes[0].moves, count(&[("Defense: Dodge", 1)]));
    }

    #[test]
    fn a_new_fight_after_the_victory_is_not_counted() {
        let mut p = play(1, 1);
        p.turn(2, 1);
        p.swing(Defense::None);
        p.land("Miss");
        p.step(|g| {
            g.campaign.level_mut().fights += 1;
            g.round = 9;
            g.units[HERO].f.wounds = 5;
        });
        // The first plans of the next group come with it.
        let mut row = p.row(Act::Attack);
        row[0].key = 99;
        p.tell(row, |_| ());
        p.turn(10, 1);
        let f = p.end(End::Won);
        assert_eq!((f.rounds, f.wounds, f.turns, f.steps), (2, 0, 1, 6));
        assert!(f.reasons.is_empty() && !f.recorded);
    }

    #[test]
    fn intervals_match_the_books() {
        let (a, b) = wilson(0.5, 10.);
        assert!(near(a, 0.2366) && near(b, 0.7634), "{a} {b}");
        let (a, b) = wilson(0., 10.);
        assert!(a == 0. && near(b, 0.2775), "{a} {b}");
        assert_eq!(Rate::new(0, 0), None);
        let m = Mean::new([1., 2., 3., 4.].map(|x| vec![x]).to_vec()).unwrap();
        assert_eq!((m.mean, m.median, m.n), (2.5, 2.5, 4));
        // 3.182 * sqrt(5/3 / 4)
        assert!(near(m.high.unwrap() - 2.5, 2.0540));
        assert_eq!(Mean::new(vec![vec![3.]]).unwrap().low, None);
        assert_eq!(Mean::new(Vec::new()), None);
        assert!(near(student(31), 2.0423) && near(student(1001), 1.9623));
        assert_eq!(needed(0.5, 0.05), 1565);
        assert_eq!(
            needed(0.98, 0.05),
            needed(0.93, 0.05).min(needed(0.98, 0.05))
        );
        assert_eq!(needed_pairs(0.2, 0.05), 626);
    }

    #[test]
    fn many_turns_of_few_fights_are_worth_little() {
        // 4 of 6. Both fights are a third off, so the variance is 1/81 and the
        // six are worth 18, or 18 * (1.96 / 12.706)^2 with only two fights.
        let r = Rate::pooled([vec![(1, 2)], vec![(3, 4)]]).unwrap();
        assert_eq!((r.count, r.of), (4, 6));
        assert!(near(r.worth, 0.4283), "{r:?}");
        assert_eq!((r.low, r.high), wilson(4. / 6., 1.));
        // One fight is one observation, however long it was.
        assert_eq!(Rate::pooled([vec![(5, 10)]]).unwrap().worth, 1.);
        // A single value from each is the plain case.
        let plain = [vec![(1, 1)], vec![(0, 1)], vec![(0, 1)]];
        assert_eq!(Rate::pooled(plain), Rate::new(1, 3));
        assert_eq!(Rate::pooled([vec![(0, 0)]]), None);
        // Three skills that won on all four seeds are four wins, not twelve.
        let r = Rate::pooled(vec![vec![(1, 1); 3]; 4]).unwrap();
        assert_eq!((r.count, r.of, r.worth), (12, 12, 4.));
        // Turns of one fight stay turns as long as none stands out.
        let r = Rate::pooled([vec![(0, 20)], vec![(0, 30)]]).unwrap();
        assert_eq!((r.rate, r.worth), (0., 50.));
        // Two values that always agree are worth one.
        let twice = Mean::new(vec![vec![1., 1.], vec![2., 2.], vec![3., 3.]]).unwrap();
        let once = Mean::new(vec![vec![1.], vec![2.], vec![3.]]).unwrap();
        assert!(near(twice.high.unwrap(), once.high.unwrap()));
    }

    #[test]
    fn unfinished_fights_are_never_won() {
        let ends = [End::Won, End::Lost, End::Unfinished, End::Won];
        let set: Vec<Fight> = ends
            .into_iter()
            .zip(1..)
            .map(|(end, n)| Fight {
                rounds: 10 * n,
                ..Fight::new("a", Skill::New, n, end)
            })
            .collect();
        let l = line(&set);
        assert_eq!((l.won, l.lost, l.unfinished, l.fights), (2, 1, 1, 4));
        assert_eq!(l.wins.unwrap().rate, 0.5);
        // The third gave up at round 30.
        let m = l.means["rounds"];
        assert_eq!((m.n, m.median), (3, 20.));
        assert!(Summary::new(&set).warnings[0].starts_with("1 fights unfinished"));
    }

    #[test]
    fn bosses_may_take_longer() {
        let one = |boss, rounds, end| Fight {
            boss,
            rounds,
            ..Fight::new("a", Skill::New, rounds, end)
        };
        let share = |boss, rounds: [u32; 4], end| {
            let set = rounds.map(|n| one(boss, n, end));
            line(&set).timely.unwrap().count
        };
        assert_eq!(share(false, [2, 3, 4, 5], End::Won), 2);
        assert_eq!(share(true, [4, 5, 7, 8], End::Lost), 2);
        assert_eq!(share(false, [1, 2, 3, 4], End::Unfinished), 0);
    }

    #[test]
    fn a_worn_party_stays_out_of_the_totals() {
        let one = |encounter: &str, n, end| Fight {
            recorded: true,
            party: 1,
            rounds: 4,
            ..Fight::new(encounter, Skill::Average, n, end)
        };
        let rested: Vec<Fight> = (0..3).map(|n| one("a", n, End::Won)).collect();
        let worn = |f: &Fight| Fight {
            worn: true,
            ..f.clone()
        };
        let mut all = rested.clone();
        all.extend([
            worn(&rested[0]),
            worn(&one("a", 1, End::Lost)),
            // Never fought with a rested party, so there is nothing to compare.
            worn(&one("b", 0, End::Lost)),
        ]);
        let (s, plain) = (Summary::new(&all), Summary::new(&rested));
        assert_eq!((s.fights, s.all.fights, s.rooms.len()), (3, 3, 1));
        assert_eq!((s.rows.len(), s.skills[0].won), (1, 3));
        assert_eq!(s.warnings, plain.warnings);
        // One cell for the encounter, one for all of them.
        let few = |w: &String| w.starts_with("2 cells of the first table");
        assert!(s.warnings.iter().any(few));
        assert!(plain.worn.is_empty());
        let names = s.worn.iter().map(|w| w.worn.encounter.as_deref());
        assert!(names.eq([Some("a"), None]));
        for w in &s.worn {
            // The third seed has no worn fight. The first went the same way.
            assert_eq!((w.rested.won, w.rested.fights), (2, 2));
            assert_eq!((w.worn.won, w.worn.fights, w.changed), (1, 2, 1));
        }
        assert!(Summary::new(&all[3..]).warnings[0].contains("Nothing was measured"));
        // The warnings watch the worn fights as well.
        all[3].end = End::Unfinished;
        assert!(Summary::new(&all).warnings[0].starts_with("1 fights unfinished"));
    }

    #[test]
    fn nothing_measured_says_so() {
        let s = Summary::new(&[]);
        assert!(s.rows.is_empty() && s.skills.is_empty() && s.kinds.is_none());
        assert!(s.all.wins.is_none() && s.all.even.is_none() && s.all.ends.is_none());
        assert!(s.warnings[0].contains("Nothing was measured"));
    }

    #[test]
    fn fights_are_equal_whatever_time_they_took() {
        let a = Fight::new("a", Skill::New, 0, End::Won);
        let mut b = a.clone();
        b.think.0.push(5000);
        assert_eq!(a, b);
        b.wounds += 1;
        assert_ne!(a, b);
    }

    /// Enemies of one name with an opening each. Those without had no turn.
    fn group(name: &str, openings: &[&str]) -> Vec<Foe> {
        let foe = |(key, o): (usize, &&str)| Foe {
            key,
            name: name.into(),
            turns: if o.is_empty() { 0 } else { 2 },
            opening: (!o.is_empty()).then(|| o.to_string()),
            ..Default::default()
        };
        openings.iter().enumerate().map(foe).collect()
    }

    #[test]
    fn repeats_differ_by_openings_targets_and_powers() {
        let mut a = Fight::new("a", Skill::New, 0, End::Won);
        a.party = 2;
        a.foes = group("Rat", &["Strike", "Advance", "Bite"]);
        a.aims = count(&[("Christof", 3), ("Wilhem", 1)]);
        a.foes[0].powers = count(&[("Theft", 1)]);
        let mut b = a.clone();
        assert_eq!(apart(&a, &b), [Some(0.); 3]);
        // The same moves by other rats, and one that never had a turn.
        b.foes = group("Rat", &["Advance", "Strike", ""]);
        b.aims = count(&[("Christof", 1), ("Wilhem", 3)]);
        b.foes[1].powers = count(&[("Theft", 0), ("Maw", 2)]);
        assert_eq!(apart(&a, &b), [Some(0.), Some(1.), Some(0.5)]);
        // Maw came in a turn that this rat didn't live to have in the other.
        a.foes[1].turns = 1;
        assert_eq!(powers(&a, &b), Some(0.));
        a.foes[1].turns = 2;
        b.foes = group("Rat", &["Strike", "Strike", ""]);
        assert_eq!(openings(&a, &b), Some(0.5));
        assert_eq!(powers(&a, &b), Some(1.));
        b.foes[2].powers = count(&[("Maw", 0)]);
        assert_eq!(powers(&a, &b), Some(1.));
        // One blow each on both of them is no change of mind.
        b.aims = count(&[("Christof", 1), ("Wilhem", 1)]);
        assert_eq!(targets(&a, &b), Some(0.));
        b.aims.clear();
        assert_eq!(targets(&a, &b), None);
        // One hero can't differ from itself, and no powers aren't a likeness.
        b.aims = count(&[("Wilhem", 4)]);
        b.party = 1;
        a.party = 1;
        a.foes = group("Rat", &[""]);
        assert_eq!(apart(&a, &b), [None; 3]);
    }

    #[test]
    fn only_repeats_of_the_same_fight_are_paired() {
        let one = |encounter: &str, seed, opening| Fight {
            foes: group("Rat", &[opening]),
            ..Fight::new(encounter, Skill::New, seed, End::Won)
        };
        let set = [
            one("a", 0, "Strike"),
            one("a", 1, "Strike"),
            one("a", 2, "Bite"),
            one("b", 0, "Bite"),
        ];
        let d = line(&set).differ.unwrap();
        assert_eq!((d.pairs, d.whole.count), (3, 2));
        // Three fights hold one pair without a fight in common.
        assert_eq!(d.whole.worth, 1.);
        assert!(near(d.distance, 2. / 3.));
        assert_eq!((d.targets, d.powers), (None, None));
        assert!(line(&set[2..]).differ.is_none());
    }

    /// One fight for each seed, with one enemy for each name and its moves.
    fn meet(seeds: u32, moves: impl Fn(u32) -> Vec<(&'static str, Count)>) -> Vec<Fight> {
        let one = |seed| Fight {
            foes: moves(seed)
                .into_iter()
                .map(|(name, moves)| Foe {
                    name: name.into(),
                    turns: 4,
                    moves,
                    ..Default::default()
                })
                .collect(),
            ..Fight::new("a", Skill::New, seed, End::Won)
        };
        (0..seeds).map(one).collect()
    }
    fn kinds(set: &[Fight]) -> Option<Kinds> {
        Kinds::new(&[set.iter().collect()], |x| &x.name)
    }

    #[test]
    fn different_habits_tell_enemies_apart() {
        let set = meet(10, |n| {
            vec![
                (
                    "Wolf",
                    count(&[("Attack: Bite", 3 + n % 2), ("Turn: Advance", 1)]),
                ),
                (
                    "Archer",
                    count(&[("Attack: Shot", 3), ("Turn: Advance", n % 2)]),
                ),
            ]
        });
        let k = kinds(&set).unwrap();
        assert_eq!((k.kinds, k.right.count, k.right.of), (2, 20, 20));
        assert_eq!((k.chance, k.balanced), (0.5, 1.));
        assert!(k.confused.is_empty() && k.thin.is_empty() && k.short == 0);
    }

    #[test]
    fn the_answer_names_the_rooms_it_rests_on() {
        let habits = [("Wolf", "Attack: Bite"), ("Archer", "Attack: Shot")];
        let mut set = meet(12, |_| {
            habits.map(|(name, k)| (name, count(&[(k, 4)]))).to_vec()
        });
        for (f, room) in set.iter_mut().zip(["a", "b", "c"].into_iter().cycle()) {
            f.encounter = room.into();
            // Everybody in c dies before the third turn.
            if room == "c" {
                f.foes.iter_mut().for_each(|x| x.turns = 2);
            }
        }
        assert_eq!(kinds(&set).unwrap().rooms, 2);
    }

    #[test]
    fn a_fight_never_teaches_about_itself() {
        // The only clue is a mark that no other seed has. Three skills repeat
        // it. Whoever learns from the same seed would be right every time.
        let mut set = meet(10, |n| {
            ["Wolf", "Archer"]
                .map(|name| (name, count(&[(&format!("Mark: {name} {n}"), 4)])))
                .to_vec()
        });
        let more: Vec<_> = SKILLS[1..]
            .iter()
            .flat_map(|&skill| set.iter().map(move |f| Fight { skill, ..f.clone() }))
            .collect();
        set.extend(more);
        let k = kinds(&set).unwrap();
        assert_eq!((k.right.count, k.right.of), (30, 60));
        assert_eq!(k.confused.iter().map(|c| c.2).sum::<u32>(), 30);
    }

    #[test]
    fn enemies_seen_too_little_are_named_not_guessed() {
        let mut set = meet(10, |n| {
            let mut v = vec![
                ("Wolf", count(&[("Attack: Bite", 4)])),
                ("Archer", count(&[("Attack: Shot", 4)])),
            ];
            if n < 4 {
                v.push(("Ghost", count(&[("Power: Theft", 4)])));
            }
            v
        });
        // Dead before it could act.
        set[9].foes[0].turns = 0;
        set[9].foes[0].moves.clear();
        let k = kinds(&set).unwrap();
        assert_eq!((k.right.count, k.right.of, k.short), (19, 19, 1));
        assert_eq!(k.thin, ["Ghost"]);
        assert!(kinds(&set[..4]).is_none());
        // One that never acts is named as well.
        for f in &mut set {
            f.foes.push(Foe {
                name: "Statue".into(),
                ..Default::default()
            });
        }
        let k = kinds(&set).unwrap();
        assert_eq!((k.right.of, k.short), (19, 11));
        assert_eq!(k.thin, ["Ghost", "Statue"]);
        let s = Summary::new(&set);
        assert!(s.warnings.iter().any(|w| w.contains("2 kinds of enemy")));
        assert!(s.warnings.iter().any(|w| w.contains("Too few to trust")));
    }

    #[test]
    fn skills_on_the_same_seed_are_not_new_evidence() {
        let ends = [End::Won, End::Lost, End::Won, End::Won];
        let one = |k| {
            let rows = ends.into_iter().zip(0..);
            rows.map(move |(end, n)| Fight::new("a", k, n, end))
        };
        let set: Vec<Fight> = SKILLS.into_iter().flat_map(one).collect();
        let l = line(&set);
        let w = l.wins.unwrap();
        assert_eq!((w.count, w.of), (9, 12));
        assert!(w.worth < 4., "{w:?}");
        let new = Line::new(None, Some(Skill::New), None, &set);
        assert_eq!(new.wins.unwrap().worth, 4.);
    }
}
