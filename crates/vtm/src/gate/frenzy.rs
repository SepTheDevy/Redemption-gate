//! Frenzy and the red fear after Dark Ages: Vampire 20th Anniversary Edition,
//! pp. 45, 112, 334, 340 and 357-359.
//!
//! Hunger, anger and terror are separate urges. Something in a fight wakes one
//! of them, and the test comes at the start of the vampire's next turn. Every
//! success holds the Beast for one turn. Five in all master the urge for the
//! rest of the fight. Without a success the Beast takes the turn, until a later
//! test succeeds or nothing feeds the urge any more.
//!
//! Fire counts only when an enemy turns it on this vampire. Torches, hearths
//! and candles never do, and neither does the Lure of Flames.
use super::*;
use feeding::Source;
use serde::{Deserialize, Serialize};
use ui::world::pace;
use vtm_game::rpg::dark_ages::{Damage, Roll};

/// The successes that master an urge.
const MASTERED: u8 = 5;
/// Mauled. From here on a wound threatens the vampire's existence.
const GRAVE: u8 = 5;
/// The Beast looks at this many foes before it gives a turn away.
const TRIES: usize = 4;
/// Why somebody who has lost control takes no order.
pub(super) const RIDDEN: &str = "The Beast is in control.";
/// The mark of a vampire who still holds it.
pub(super) const STIRS: &str = "The Beast stirs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Urge {
    Hunger,
    Anger,
    Fear,
}
impl Urge {
    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// What wakes the Beast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Spur {
    /// A hungry vampire sees an enemy bleed.
    Sight,
    /// A hungry vampire has drunk and wants more.
    Taste,
    /// A blow that nearly destroys.
    Wound,
    /// An enemy's fire that did no harm.
    Flames,
    /// An enemy's fire that did.
    Burned,
}
impl Spur {
    pub fn urge(self) -> Urge {
        match self {
            Self::Sight | Self::Taste => Urge::Hunger,
            Self::Wound => Urge::Anger,
            Self::Flames | Self::Burned => Urge::Fear,
        }
    }
    /// The lists of pp. 357 and 359.
    fn difficulty(self) -> u8 {
        match self {
            Self::Sight | Self::Wound => 4,
            Self::Taste | Self::Flames => 6,
            Self::Burned => 7,
        }
    }
    fn told(self) -> &'static str {
        match self {
            Self::Sight => "Hungry, with fresh blood in sight.",
            Self::Taste => "Tasted blood and is still hungry.",
            Self::Wound => "Gravely wounded.",
            Self::Flames => "An enemy's fire came close.",
            Self::Burned => "Burned by an enemy's fire.",
        }
    }
}

/// The struggle of one vampire with the Beast. It ends with the fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Beast {
    /// What it strains at and the foe to blame.
    pull: Option<(Spur, Option<usize>)>,
    /// Successes against this urge so far.
    gathered: u8,
    /// The first round in which it has to be held again.
    until: u32,
    /// The round of the last test. No round has two.
    rolled: u32,
    /// The round in which it broke loose. Zero while the vampire has control.
    since: u32,
    /// A botch. No test ends this frenzy.
    stuck: bool,
    /// The round that a point of Willpower holds.
    reined: u32,
    /// The round in which the player gave way to it.
    loose: u32,
    /// The urges mastered in this fight, one bit each.
    calm: u8,
    /// The player has seen it break loose.
    shown: bool,
    /// The turn in which it used its legs.
    strode: Option<(u32, usize)>,
}
impl Beast {
    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// A saved struggle that could have come out of a fight.
    pub fn valid(&self, round: u32, hero: bool, foes: std::ops::Range<usize>) -> bool {
        let past = [self.rolled, self.since, self.reined, self.loose];
        self.empty()
            || hero
                && self.gathered < MASTERED
                && self.calm < 8
                && past.iter().all(|&r| r <= round)
                && self.until <= round + u32::from(MASTERED)
                && self.cause().is_none_or(|i| foes.contains(&i))
                && self.strode.is_none_or(|(r, _)| r <= round)
                && (self.pull.is_some() || self.since == 0 && self.gathered == 0)
                && (self.since > 0 || !self.shown)
    }
    /// The foe that woke it.
    pub fn cause(&self) -> Option<usize> {
        self.pull?.1
    }
    fn urge(&self) -> Option<Urge> {
        Some(self.pull?.0.urge())
    }
    fn rides(&self, round: u32) -> bool {
        self.since > 0 && self.reined != round
    }
    /// The urge is gone. What was mastered stays so.
    fn rest(&self) -> Self {
        Self {
            calm: self.calm,
            rolled: self.rolled,
            ..Default::default()
        }
    }
}

/// Who struggles, and with what.
impl Gate {
    /// A blood pool below 7 minus Self-Control, p. 334.
    pub(super) fn famished(&self, i: usize) -> bool {
        i < self.team()
            && self
                .vitae_of(i)
                .is_some_and(|v| v.pool < 7u8.saturating_sub(v.control))
    }
    /// The clan with the shortest temper, p. 45.
    fn brujah(&self, i: usize) -> bool {
        matches!(
            self.units[i].person,
            Some(Person::Christof | Person::Wilhem | Person::Pink)
        )
    }
    /// This member of the party has lost control.
    pub(super) fn ridden(&self, i: usize) -> bool {
        i < self.team() && self.units[i].condition.beast.rides(self.round)
    }
    /// The turn belongs to the Beast.
    pub(super) fn beast_rides(&self) -> bool {
        self.phase == Phase::Player
            && self.current() == HERO
            && !self.hero().acted
            && self.ridden(HERO)
    }
    /// The Beast waits until the player has decided about Willpower.
    pub(super) fn beast_asks(&self) -> bool {
        let b = &self.hero().condition.beast;
        self.beast_rides()
            && b.shown
            && b.loose != self.round
            && self.rules.extra.is_none()
            && !self.rules.spent
            && self.campaign.willpower > 0
            && self.ready()
    }
    /// The dice against an urge, the difficulty and where both come from. No
    /// Virtue rolls more dice than Humanity, p. 112, and Self-Control never
    /// more than the blood pool, p. 340.
    pub(super) fn restraint(&self, i: usize, spur: Spur) -> Option<(u8, u8, String)> {
        let v = self.vitae_of(i)?;
        let fear = spur.urge() == Urge::Fear;
        let (name, dots) = if fear {
            ("Courage", v.courage)
        } else {
            ("Self-Control", v.control)
        };
        let (mut dice, mut source) = (dots, format!("{name} {dots}"));
        let limits = [(v.humanity, "Humanity"), (v.pool, "blood pool")];
        for (most, by) in limits.into_iter().take(if fear { 1 } else { 2 }) {
            if most < dice {
                dice = most;
                source += &format!(", {dice} dice by {by}");
            }
        }
        let clan = if !fear && self.brujah(i) { 2 } else { 0 };
        Some((dice, (spur.difficulty() + clan).min(10), source))
    }
    /// The foes it can turn on: the one in its grip, whoever woke it, then the
    /// nearest. Hunger only asks who is close.
    fn beast_foes(&self) -> Vec<usize> {
        let b = &self.hero().condition.beast;
        let held = self.rules.grip.map(|g| g.foe);
        let cause = b.cause().filter(|_| b.urge() != Some(Urge::Hunger));
        let mut foes: Vec<usize> = (self.team()..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.alive() && u.engaged && !u.unseen()
            })
            .collect();
        let rank = |i: usize| (Some(i) != held, Some(i) != cause);
        foes.sort_by(|&a, &b| {
            rank(a)
                .cmp(&rank(b))
                .then(self.range(a).total_cmp(&self.range(b)))
        });
        foes
    }
    fn beast_prey(&self) -> Option<usize> {
        let held = self.rules.grip.map(|g| g.foe);
        self.beast_foes()
            .into_iter()
            .filter(|&i| held.is_none_or(|h| h == i))
            .find(|&i| self.units[i].available_blood() > 0)
    }
}

/// What the player reads.
impl Gate {
    /// What has taken hold of whoever acts.
    fn beast_drive(&self) -> &'static str {
        match self.hero().condition.beast.urge() {
            Some(Urge::Hunger) => "Hunger",
            Some(Urge::Fear) => "Terror",
            _ => "Rage",
        }
    }
    pub(super) fn beast_words(&self) -> String {
        format!("{} drives {}", self.beast_drive(), self.hero().name())
    }
    /// The question after the name: what drives this one, what woke it and what
    /// brings control back.
    pub(super) fn beast_head(&self) -> String {
        let b = &self.hero().condition.beast;
        let told = b.pull.map_or("", |(spur, _)| spur.told());
        format!(
            "is driven by {}. {told} {}",
            self.beast_drive().to_lowercase(),
            self.regain(HERO)
        )
    }
    /// The answer that spends nothing.
    pub(super) fn beast_free(&self) -> &'static str {
        match self.hero().condition.beast.urge() {
            Some(Urge::Fear) => "Let it run",
            _ => "Let it rage",
        }
    }
    /// The word for a state like this in the order of the turns and on a badge.
    pub(super) fn beast_title(&self, i: usize) -> &'static str {
        match self.units[i].condition.beast.urge() {
            Some(Urge::Fear) => "Red fear",
            _ => "Frenzy",
        }
    }
    /// How control comes back once it is lost.
    fn regain(&self, i: usize) -> String {
        let b = &self.units[i].condition.beast;
        let test = b.pull.and_then(|(spur, _)| self.beast_test(i, spur));
        match test.filter(|_| !b.stuck) {
            Some(test) => format!("Next turn: {test}. Any success brings control back."),
            None => "A botch. Only an end to its cause brings control back.".into(),
        }
    }
    fn beast_test(&self, i: usize, spur: Spur) -> Option<String> {
        let (dice, difficulty, source) = self.restraint(i, spur)?;
        let name = source.split(' ').next().unwrap_or_default();
        let word = if dice == 1 { "die" } else { "dice" };
        Some(format!("{name}, {dice} {word} at difficulty {difficulty}"))
    }
    /// The blood below which a vampire is hungry, and what that means.
    pub(super) fn hunger_words(&self, i: usize) -> Option<String> {
        let v = self.vitae_of(i).filter(|_| self.famished(i))?;
        Some(format!(
            "Hungry below {} blood. Fresh blood in a fight can wake the Beast.",
            7u8.saturating_sub(v.control)
        ))
    }
    /// What it does if nobody holds it.
    pub(super) fn beast_plan(&self) -> String {
        let b = &self.hero().condition.beast;
        let named = |i: usize| self.units[i].name();
        let foe = self.beast_foes().first().copied();
        match b.urge() {
            Some(Urge::Fear) => match b.cause() {
                Some(i) => format!("Runs from {}.", named(i)),
                None => "Runs from the fire.".into(),
            },
            Some(Urge::Hunger) if self.beast_prey().is_some() => {
                format!("Feeds on {}.", self.beast_prey().map_or("", named))
            }
            _ => foe.map_or("Finds nobody to attack.".into(), |i| {
                format!("Attacks {}.", named(i))
            }),
        }
    }
    /// What a point of Willpower buys here.
    pub(super) fn rein_words(&self) -> &'static str {
        if self.breaks_it() {
            "Ends the frenzy."
        } else {
            "One turn under control."
        }
    }
    pub(super) fn rein_story(&self) -> &'static str {
        if self.breaks_it() {
            "Willpower cannot keep this clan from a frenzy, but one point ends it."
        } else {
            "One point gives this turn back. The Beast stays loose until a test succeeds."
        }
    }
    /// The one line of the old screen.
    pub(super) fn beast_note(&self) -> String {
        if self.campaign.willpower == 0 || self.rules.spent {
            return format!("{}   /   {}", self.beast_words(), self.beast_plan());
        }
        format!(
            "{}   /   {}   Willpower   /   {}   {}",
            self.beast_words(),
            self.keys.hint(Bind::Spend),
            self.keys.hint(Bind::End),
            self.beast_free(),
        )
    }
    /// For the marks beside a portrait: a title, the whole story and for how
    /// many turns it is still held.
    pub(super) fn beast_mark(&self, i: usize) -> Option<(&'static str, String, u8)> {
        if i >= self.team() {
            return None;
        }
        let b = &self.units[i].condition.beast;
        let spur = b.pull?.0;
        let told = spur.told();
        if b.since > 0 {
            let story = format!("{told} The Beast acts. {}", self.regain(i));
            return Some((self.beast_title(i), story, 0));
        }
        let test = self.beast_test(i, spur)?;
        let left = b.until.saturating_sub(self.round + 1);
        let when = match left {
            0 => "Next turn".to_owned(),
            1 => "Held for one more turn, then".to_owned(),
            n => format!("Held for {n} more turns, then"),
        };
        let got = b.gathered;
        Some((
            STIRS,
            format!("{told} {when}: {test}. {got} of {MASTERED} successes."),
            left as u8,
        ))
    }
}

/// What wakes it and what quiets it.
impl Gate {
    /// Something wakes the Beast in a member of the party. The test comes with
    /// the next turn. Two urges never pull at once: the stronger one wins.
    pub(super) fn stir(&mut self, i: usize, spur: Spur, cause: Option<usize>) {
        if i >= self.team() || self.phase == Phase::Explore {
            return;
        }
        let u = &self.units[i];
        let (b, name) = (u.condition.beast, u.name());
        if !u.alive() || !u.engaged || b.since > 0 || b.calm & spur.urge().bit() != 0 {
            return;
        }
        let Some((_, difficulty, _)) = self.restraint(i, spur) else {
            return;
        };
        let weaker = b.pull.is_some_and(|(old, _)| {
            self.restraint(i, old)
                .is_some_and(|(_, before, _)| difficulty <= before)
        });
        if weaker {
            return;
        }
        let next = &mut self.units[i].condition.beast;
        if b.urge() != Some(spur.urge()) {
            *next = b.rest();
        }
        next.pull = Some((spur, cause));
        use acoustics::Line;
        let (line, told) = match spur {
            Spur::Sight => (
                Line::Hungers,
                format!("Fresh blood. The Beast stirs in {name}."),
            ),
            Spur::Taste => (
                Line::Hungers,
                format!("{name} tastes blood and wants more. The Beast stirs."),
            ),
            Spur::Wound => (Line::Stirs, format!("The wound wakes the Beast in {name}.")),
            Spur::Flames => (
                Line::Stirs,
                format!("Fire comes at {name}. The Beast wants to run."),
            ),
            Spur::Burned => (
                Line::Burns,
                format!("{name} burns. The Beast wants to run."),
            ),
        };
        self.sound.voices.ask(&self.units[i], line);
        self.log(told);
    }
    /// What a blow wakes in whoever suffers or sees it.
    pub(super) fn wake_beasts(
        &mut self,
        h: &Handle,
        (from, to): (usize, usize),
        kind: Attack,
        (harm, lost): (Damage, u8),
    ) {
        let team = self.team();
        if from >= team && to < team {
            if kind == Attack::Jet && self.units[from].breathes_fire() {
                self.threaten(from, to, lost);
            }
            self.shake(from, to, lost);
        } else if from < team
            && to >= team
            && lost > 0
            && harm != Damage::Bashing
            && self.units[to].available_blood() > 0
        {
            for i in 0..team {
                if self.famished(i) && self.map.sight(h, self.units[i].at, self.units[to].at) {
                    self.stir(i, Spur::Sight, Some(to));
                }
            }
        }
    }
    /// An enemy has turned fire on this vampire.
    pub(super) fn threaten(&mut self, from: usize, to: usize, lost: u8) {
        let spur = if lost > 0 { Spur::Burned } else { Spur::Flames };
        self.stir(to, spur, Some(from));
    }
    /// An enemy has wounded this vampire, maybe nearly to destruction.
    pub(super) fn shake(&mut self, from: usize, to: usize, lost: u8) {
        if lost > 0 && self.units[to].f.wound_level() >= GRAVE {
            self.stir(to, Spur::Wound, Some(from));
        }
    }
    /// A drink ends the hunger or feeds it. `starved` is how it was before.
    pub(super) fn slake(&mut self, i: usize, starved: bool, from: usize) {
        if starved && self.famished(i) {
            self.stir(i, Spur::Taste, Some(from));
        }
        self.settle_beast(i);
    }
    /// Takes the urge away when nothing feeds it any more.
    pub(super) fn settle_beast(&mut self, i: usize) {
        let b = self.units[i].condition.beast;
        let over = match b.pull {
            None => return,
            Some((spur, _)) if spur.urge() == Urge::Hunger => !self.famished(i),
            Some((_, cause)) => cause
                .and_then(|c| self.units.get(c))
                .is_none_or(|u| !u.alive() || !u.engaged),
        };
        if over {
            self.units[i].condition.beast = b.rest();
            if b.since > 0 {
                self.calmed(i);
            }
        }
    }
    fn calmed(&mut self, i: usize) {
        self.sound
            .voices
            .ask(&self.units[i], acoustics::Line::Calms);
        self.message(format!("{} regains control.", self.units[i].name()));
    }
}

/// The turn of a vampire who struggles.
impl Gate {
    /// The test of whoever has the turn. Once in a round is enough, also for
    /// those whose blood gives them more than one turn.
    pub(super) fn hold_beast(&mut self) {
        self.settle_beast(HERO);
        let round = self.round;
        let b = self.hero().condition.beast;
        let Some((spur, _)) = b.pull else {
            return;
        };
        if b.stuck || b.rolled == round || round < b.until {
            return;
        }
        let Some((dice, difficulty, source)) = self.restraint(HERO, spur) else {
            return;
        };
        let roll = Roll::action(
            dice,
            difficulty,
            false,
            false,
            self.campaign.exploding,
            &mut || self.die(),
        );
        let won = roll.successes;
        let total = b.gathered.saturating_add(won);
        let mut next = Beast { rolled: round, ..b };
        let effect = if won == 0 {
            next.since = if b.since > 0 { b.since } else { round };
            next.stuck = roll.botch;
            next.shown &= b.since > 0;
            if roll.botch {
                "Botch. The Beast takes control and keeps it.".into()
            } else {
                "The Beast takes control.".to_owned()
            }
        } else if total >= MASTERED {
            next = next.rest();
            next.calm |= spur.urge().bit();
            "The Beast is mastered for this fight.".into()
        } else {
            next.gathered = total;
            next.until = round + u32::from(won);
            next.since = 0;
            next.shown = false;
            let turns = if won == 1 { "turn" } else { "turns" };
            format!("Holds the Beast for {won} {turns}. {total} of {MASTERED} successes.")
        };
        self.units[HERO].condition.beast = next;
        let name = source.split(' ').next().unwrap_or_default().to_owned();
        self.trace(format!(
            "{name}   {dice}d vs {difficulty}   {:?}   /   {effect}",
            roll.dice
        ));
        self.record_test(HERO, &name, &roll, difficulty, source, &effect);
        if next.since > 0 {
            self.forget_plans();
        } else if b.since > 0 {
            self.calmed(HERO);
        }
    }
    /// Nothing that was prepared outlives the loss of control.
    fn forget_plans(&mut self) {
        self.guard = Defense::None;
        self.rules.guards.clear();
        self.rules.guard_step = 0;
        self.rules.first = 0;
        self.rules.opening = None;
        self.aim = None;
        self.armed = None;
        self.sprint = false;
        self.hud.world.power = None;
        self.queue = Default::default();
        self.panel = Panel::World;
    }
    /// A script for pictures cannot wait for bad luck.
    pub(super) fn unleash(&mut self, spur: Spur) {
        self.units[HERO].condition.beast = Beast {
            pull: Some((spur, self.beast_foes().first().copied())),
            rolled: self.round,
            since: self.round,
            ..Default::default()
        };
        self.forget_plans();
    }
    /// The Beast breaks loose where everybody can see it.
    fn show_beast(&mut self, h: &Handle) {
        let u = &mut self.units[HERO];
        u.condition.beast.shown = true;
        let id = u.id;
        self.sound
            .voices
            .ask(&self.units[HERO], acoustics::Line::Rages);
        self.redden();
        let ms = turns::play_cue(h, id, "frenzy").unwrap_or(0);
        self.timer = ms.clamp(*pace::FRENZY.start(), *pace::FRENZY.end());
        self.message(format!("{}.", self.beast_words()));
        self.note = self.beast_note();
    }
    /// One beat of a turn that belongs to the Beast.
    pub(super) fn beast_acts(&mut self, h: &Handle) {
        if !self.hero().condition.beast.shown {
            self.show_beast(h);
            return;
        }
        if self.beast_asks() {
            return;
        }
        // Remembered first: the end of a turn gives the place to somebody else.
        let now = Some((self.round, self.turn));
        let b = &mut self.units[HERO].condition.beast;
        let fresh = b.strode != now;
        b.strode = now;
        let urge = b.urge();
        if let Some(a) = self.rules.extra {
            self.target = Some(a.target);
            self.attack(h, a.attack);
        } else if self.hero().condition.prone {
            self.units[HERO].condition.prone = false;
            self.log(format!("{} gets up.", self.hero().name()));
        } else {
            let went = match urge {
                Some(Urge::Fear) => self.beast_flees(h, fresh),
                Some(Urge::Hunger) => self.beast_feeds(h, fresh),
                _ => false,
            };
            // Whoever is cornered by the fire does not walk back into it.
            let went = went || self.beast_strikes(h, fresh && urge != Some(Urge::Fear));
            if !went && fresh {
                let name = self.hero().name();
                self.log(match urge {
                    Some(Urge::Fear) => format!("{name} finds no way out."),
                    _ => format!("{name} finds nobody within reach."),
                });
            }
        }
        if self.phase == Phase::Player && self.walk.is_none() && self.pending.is_none() {
            self.end_turn();
        }
    }
    /// Tries these blows on one foe. True when one is on its way.
    fn tear_at(&mut self, h: &Handle, to: usize, kinds: &[Attack], walks: bool) -> bool {
        kinds.iter().any(|&kind| {
            if !self.possible(kind, to) || !walks && !self.can_hit(h, HERO, to, kind) {
                return false;
            }
            self.target = Some(to);
            self.attack(h, kind);
            self.walk.is_some() || self.pending.is_some()
        })
    }
    /// It uses what is in the hand. Ammunition is a matter of the mind.
    fn beast_strikes(&mut self, h: &Handle, walks: bool) -> bool {
        const LOOSE: [Attack; 3] = [Attack::Strike, Attack::Punch, Attack::Kick];
        const LOCKED: [Attack; 2] = [Attack::Crush, Attack::Bite];
        let kinds: &[Attack] = if self.rules.grip.is_some_and(|g| g.clinch) {
            &LOCKED
        } else {
            &LOOSE
        };
        let foes = self.beast_foes();
        foes.into_iter()
            .take(TRIES)
            .any(|to| self.tear_at(h, to, kinds, walks))
    }
    fn beast_feeds(&mut self, h: &Handle, walks: bool) -> bool {
        let Some(to) = self.beast_prey() else {
            return false;
        };
        let n = self.drink_limit(Source::Opponent(to));
        n > 0 && self.tear_at(h, to, &[Attack::Feed(n)], false)
            || self.tear_at(h, to, &[Attack::Clinch], walks)
    }
    fn beast_flees(&mut self, h: &Handle, walks: bool) -> bool {
        if let Some(g) = self.rules.grip {
            if g.clinch || g.holder != HERO {
                return self.tear_at(h, g.foe, &[Attack::Crush, Attack::Strike], false);
            }
            self.rules.grip = None;
            self.units[HERO].condition.bite_foe = None;
        }
        if !walks || !self.movable() {
            return false;
        }
        // It runs like anybody does, with the whole action.
        let before = self.remaining;
        let u = &self.units[HERO];
        self.remaining += u.f.movement() * u.rush() * METRE;
        if let Some(route) = self.escape(h, HERO)
            && self.set_out(h, HERO, route, Goal::Flee)
        {
            self.message(format!("{} runs from the fire.", self.hero().name()));
            return true;
        }
        self.remaining = before;
        false
    }
}

/// What the player can do about it.
impl Gate {
    /// A Brujah cannot spend Willpower to hold a frenzy back, but a point ends
    /// one that has begun, p. 45. Terror is not anger.
    fn breaks_it(&self) -> bool {
        self.brujah(HERO) && self.hero().condition.beast.urge() != Some(Urge::Fear)
    }
    /// A point of Willpower against the Beast, p. 358.
    pub(super) fn rein(&mut self) {
        let ends = self.breaks_it();
        self.campaign.willpower -= 1;
        self.rules.spent = true;
        let b = self.hero().condition.beast;
        let name = self.hero().name();
        if ends {
            let mut next = b.rest();
            next.calm |= b.urge().map_or(0, Urge::bit);
            self.units[HERO].condition.beast = next;
            self.log(format!("{name} spends Willpower and ends the frenzy."));
            self.calmed(HERO);
        } else {
            self.units[HERO].condition.beast.reined = self.round;
            self.message(format!(
                "{name} spends Willpower. The Beast is held for one turn."
            ));
        }
    }
    pub(super) fn let_it_rage(&mut self) {
        self.units[HERO].condition.beast.loose = self.round;
        self.note = format!("{}.", self.beast_words());
        self.timer = pace::THINK;
    }
}

impl Unit {
    /// Its jet is fire. Others of the same kind throw frost or lightning.
    pub(super) fn breathes_fire(&self) -> bool {
        matches!(
            self.kind,
            Kind::Resident(Resident::Incinerator | Resident::SerpentFire | Resident::VenFire)
        )
    }
}

#[cfg(test)]
impl Gate {
    /// An automatic player who never holds the Beast back. True while the turn
    /// belongs to it.
    pub(super) fn give_in(&mut self, h: &Handle) -> bool {
        let rides = self.beast_rides();
        if self.beast_asks() {
            self.act(h, Action::End);
        } else if rides {
            self.advance(h, 10_000);
        }
        rides
    }
}

#[cfg(test)]
pub(super) mod tests;
