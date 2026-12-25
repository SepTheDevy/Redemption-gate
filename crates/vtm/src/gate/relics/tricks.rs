//! Toomler's Femur, the Pit fighter's wraps and Giant's Blood.
use super::*;
use push::{Flight, Stop};
use series::{Moment, Series, Step};
use tactics::Plan;

/// How far a Kick with Giant's Blood drives a body, in metres.
const DRIVE: f32 = 3.;

/// The rules of these three.
pub(super) struct Tricks;
impl Part for Tricks {
    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if a.kind == Attack::Kick && g.burdened(a.who, Item::GiantsBlood) {
            d.harmless();
        }
    }
    fn keeps(&self, g: &Gate, hit: &Impact, s: &Strike) -> Option<Item> {
        let landed = hit.kind == Attack::Kick && s.connected && !s.counter;
        (landed && g.relic(HERO, Item::Wraps)).then_some(Item::Wraps)
    }
    fn settled(&self, g: &mut Gate, h: &Handle, b: &Blow) {
        // Foes sweep and kick too.
        if !b.s.connected || b.s.counter || b.who >= g.team() || b.to < g.team() {
            return;
        }
        match b.kind {
            Attack::Sweep if b.fell && g.relic(b.who, Item::Femur) => {
                if g.earn(b.who, Item::Femur, b.to, false) {
                    g.relic_log(b.who, Item::Femur, Some(b.to), FEMUR.result.into());
                }
            }
            Attack::Kick if g.units[b.to].alive() && g.relic(b.who, Item::GiantsBlood) => {
                g.kick_away(h, b.who, b.to);
            }
            _ => {}
        }
    }
    fn words(&self, g: &Gate, p: Plan, to: Option<usize>, out: &mut Vec<String>) {
        match p {
            // The planner asks about a step of its draft in the same way.
            Plan::Single(k) => {
                let draft = g.draft.steps();
                let many = g.panel == Panel::Planner && draft.0[1].is_some();
                let opens = matches!(draft.0[0], Some(Step::Attack(a, _)) if a == k);
                out.extend(g.trick_words(k, to, many, !many || opens));
            }
            Plan::Series(s) => out.extend(g.series_words(s)),
            _ => {}
        }
    }
}

/// Too heavy to be driven back: every boss, and all that is built like a wall.
fn giant(u: &Unit) -> bool {
    use Resident::{Gargoyle, WarBeast};
    u.boss().is_some()
        || matches!(
            u.kind,
            Kind::Captain | Kind::WarGhoul | Kind::Resident(WarBeast | Gargoyle)
        )
}

fn metres(units: f32) -> String {
    format!("{} m", (units / METRE * 10.).round() / 10.)
}

impl Gate {
    /// Why this body stays where it is, whoever kicks it.
    fn stays(&self, foe: usize) -> Option<&'static str> {
        if giant(&self.units[foe]) {
            return Some("It does not budge");
        }
        self.gripped(foe).then_some("Nobody budges in a hold")
    }
    /// The Kick has landed. The foe flies, or the log says why it does not.
    fn kick_away(&mut self, h: &Handle, who: usize, to: usize) {
        if let Some(why) = self.stays(to) {
            self.relic_log(who, Item::GiantsBlood, Some(to), why.into());
            return;
        }
        let from = self.units[who].at;
        let Some(way) = self.flight(h, from, None, to, DRIVE) else {
            return;
        };
        self.shove(h, from, to, DRIVE);
        let halts = way.stop.is_some() && self.may_halt(to);
        let mut line = if way.far > 0. {
            format!("Driven {}", self.course(&way))
        } else {
            "No room to fall back".into()
        };
        if way.stop.is_some() && !halts {
            line.push_str(". That costs it no turn.");
        }
        self.relic_log(who, Item::GiantsBlood, Some(to), line);
        let why = match way.stop {
            Some(Stop::Body(i)) => format!("is driven into {}", self.obstacle(i)),
            _ => "is stopped short".into(),
        };
        if halts && self.rob(to, &why) {
            self.units[to].condition.relics.tricks.shoved = self.round;
        }
    }
    /// Stopped short by this Kick, the foe loses its next turn.
    fn may_halt(&self, foe: usize) -> bool {
        self.units[foe].condition.relics.tricks.shoved == 0
            && (self.round == 0 || self.may_rob(foe))
    }
    /// How far a body goes and what is at the end of it, for the forecast and
    /// for the log.
    fn course(&self, way: &Flight) -> String {
        let end = match way.stop {
            None => String::new(),
            Some(Stop::Ground) => " and no further".into(),
            Some(Stop::Body(i)) => format!(" into {}", self.obstacle(i)),
        };
        format!("back {}{end}", metres(way.far))
    }
    /// The party does not know that it stands there.
    fn lurks(&self, i: usize) -> bool {
        self.units[i].unseen() || self.units[i].dormant()
    }
    fn obstacle(&self, i: usize) -> String {
        if self.lurks(i) {
            "something unseen".into()
        } else {
            self.log_name(i)
        }
    }

    /// What these relics add to one attack. `many` is a step of a longer plan,
    /// and `opens` means that it falls at once, from where everybody stands now.
    fn trick_words(&self, k: Attack, to: Option<usize>, many: bool, opens: bool) -> Vec<String> {
        let mut out = Vec::new();
        match k {
            Attack::Sweep if self.relic(HERO, Item::Femur) => out.push(self.sweep_words(to)),
            Attack::Kick => {
                if self.burdened(HERO, Item::GiantsBlood) {
                    out.push(self.drive_words(to, opens));
                }
                if self.relic(HERO, Item::Wraps) {
                    out.push(self.keep_words(many).into());
                }
            }
            _ => {}
        }
        out
    }
    fn series_words(&self, s: Series) -> Vec<String> {
        let many = s.0[1].is_some();
        let steps = s.0.into_iter().enumerate();
        let lines = steps.filter_map(|(i, step)| {
            let step = step?;
            let Step::Attack(k, to) = step else {
                return None;
            };
            let said = self.trick_words(k, to.or(self.plan_target()), many, i == 0);
            (!said.is_empty()).then(|| format!("{}   /   {}", step.label(), said.join(" ")))
        });
        lines.collect()
    }
    fn meant_foe(&self, to: Option<usize>) -> Option<usize> {
        to.filter(|i| (self.team()..self.units.len()).contains(i))
    }
    /// It is the turn of the hero in control.
    fn own_turn(&self) -> bool {
        self.round > 0 && self.phase == Phase::Player && self.current() == HERO
    }
    fn sweep_words(&self, to: Option<usize>) -> String {
        if self.own_turn() && !self.may_earn(HERO) {
            return "No extra strike. You get one extra action a round.".into();
        }
        let foe = self.meant_foe(to);
        if let Some(why) = foe.and_then(|i| self.strike_fails(i)) {
            return format!("No extra strike at this foe. {why}");
        }
        let lies = foe.is_some_and(|i| self.units[i].condition.grounded(self.round));
        format!(
            "If it {}, one extra strike at round's end: 2 dice fewer, difficulty +2.",
            if lies { "stays down" } else { "falls" }
        )
    }
    /// Why the strike that a fall earns could not hit this foe, as things are
    /// now. It falls from where the Sweep has brought the hero.
    fn strike_fails(&self, foe: usize) -> Option<&'static str> {
        let (sweep, strike) = (Attack::Sweep, Attack::Strike);
        let of = |k, step| {
            let now = Moment {
                step,
                ..Default::default()
            };
            let f = self.planned(k, Some(foe), now);
            (f, self.walk_penalty(HERO, k, foe, f))
        };
        let ((first, walked), (mut f, stood)) = (of(sweep, 0), of(strike, 2));
        f.outnumbered = first.outnumbered;
        f.mods.attack_penalty += walked.saturating_sub(stood);
        if f.attack_pool(strike) == 0 {
            Some("It would have no dice.")
        } else if strike.difficulty(f, self.profile(foe)) >= 10 {
            Some("It would reach difficulty 10.")
        } else {
            None
        }
    }
    fn keep_words(&self, many: bool) -> &'static str {
        if many {
            "In a series it does not keep your turn."
        } else if self.round == 0 {
            "A hit keeps your turn, but not in an ambush. Next action: 2 dice fewer, difficulty +2."
        } else if !self.own_turn() {
            "Once a round, a hit keeps your turn. Next action: 2 dice fewer, difficulty +2."
        } else if self.may_keep() {
            "A hit keeps your turn. Next action: 2 dice fewer, difficulty +2."
        } else {
            "This Kick does not keep your turn."
        }
    }
    fn drive_words(&self, to: Option<usize>, opens: bool) -> String {
        if !self.relic(HERO, Item::GiantsBlood) {
            return "The Kick does no damage until this fight ends.".into();
        }
        let Some(i) = self.meant_foe(to) else {
            return format!(
                "Drives the foe back up to {}. No damage.",
                metres(DRIVE * METRE)
            );
        };
        if let Some(why) = self.stays(i) {
            return format!("{why}. No damage.");
        }
        let halts = self.may_halt(i);
        let Some(way) = self.flight_ahead(i).filter(|_| opens) else {
            let end = if halts {
                " If stopped short, it loses its next turn."
            } else {
                ""
            };
            return format!(
                "Drives it back up to {}.{end} No damage.",
                metres(DRIVE * METRE)
            );
        };
        let course = if way.far > 0. {
            format!("Drives it {}.", self.course(way))
        } else {
            "It has no room to fall back.".into()
        };
        let end = match way.stop {
            None => "",
            Some(_) if halts => " It loses its next turn.",
            Some(_) => " That costs it no turn.",
        };
        format!("{course}{end} No damage.")
    }

    /// The way that a Kick would drive this foe, as far as the party can tell.
    fn flight_ahead(&self, foe: usize) -> Option<&Flight> {
        let known = &self.hud.views.flights;
        let now = self.field();
        now.as_ref()?;
        let way = known.of.get(foe)?.as_ref()?;
        let hidden = matches!(way.stop, Some(Stop::Body(i)) if self.lurks(i));
        (known.field == now && !hidden).then_some(way)
    }
    /// Looks once at the way of every foe that the hero in control could kick,
    /// whenever somebody has moved. Only somebody with Giant's Blood needs it.
    pub(in crate::gate) fn scout_flights(&mut self, h: &Handle) {
        let field = self.field();
        if field == self.hud.views.flights.field {
            return;
        }
        let mut of = Vec::new();
        if field.is_some() {
            let tree = self.map.tree(self.hero().at);
            of.extend((0..self.units.len()).map(|i| {
                let u = &self.units[i];
                if i < self.team() || !u.alive() || !u.engaged || self.lurks(i) || giant(u) {
                    return None;
                }
                let from = self.strikes_from(h, &tree, i, Attack::Kick)?;
                self.flight(h, from, Some(HERO), i, DRIVE)
            }));
        }
        self.hud.views.flights = Flights { field, of };
    }
    /// The field as it is now, if a Kick with Giant's Blood may come next. The
    /// blows of a tie take effect together, so nobody can tell yet.
    fn field(&self) -> Option<Field> {
        let near = self.own_turn()
            && self.walk.is_none()
            && self.relic(HERO, Item::GiantsBlood)
            && !self.pending_wounds()
            && !self.next_actor().is_some_and(|n| self.tied(self.turn, n));
        near.then(|| Field {
            wearer: self.hero().person,
            left: self.remaining,
            slow: self.hero().f.mods.speed_divisor,
            free: self.movable(),
            bodies: (0..self.units.len())
                .map(|i| {
                    let u = &self.units[i];
                    let is = [u.alive(), u.engaged, self.lurks(i), self.holds_door(i)];
                    (u.at, is)
                })
                .collect(),
            holds: self.grips().map(|g| (g.foe, g.holder)).collect(),
            doors: self.map.doors.iter().map(|d| d.key).collect(),
        })
    }
}

/// Where a Kick with Giant's Blood would drive each foe.
#[derive(Default)]
pub(in crate::gate) struct Flights {
    field: Option<Field>,
    of: Vec<Option<Flight>>,
}

/// All that these ways depend on.
#[derive(PartialEq)]
struct Field {
    wearer: Option<Person>,
    left: f32,
    slow: u8,
    free: bool,
    bodies: Vec<(Pos, [bool; 4])>,
    holds: Vec<(usize, usize)>,
    doors: Vec<usize>,
}

pub(super) fn bans(item: Item, b: Ban) -> Option<&'static str> {
    (item == Item::Femur && b == Ban::Parry).then_some("Toomler's Femur cannot parry.")
}

/// What these three remember, see `State`. All numbers are rounds, zero means never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// On a foe: the round in which Giant's Blood stopped it short.
    #[serde(skip_serializing_if = "never")]
    pub shoved: u32,
}
impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.shoved <= round && (!hero || self.shoved == 0)
    }
}

pub(super) const FEMUR: Card = Card {
    cue: "Sweep a foe off its feet",
    result: "One extra strike when the round ends",
    rule: "A foe you Sweep off its feet earns you an extra strike at the end of the round, once \
        a round, at the usual cost of a second action. At difficulty 10 it is lost. Vampires do \
        not halve the blows of this bone.",
    price: "It cannot parry.",
};
pub(super) const WRAPS: Card = Card {
    cue: "Land a Kick",
    result: "Your turn goes on, once a round",
    rule: "A Kick that lands does not use the turn, once a round. Then you can only attack, \
        defend or end the turn. Not in a series or an ambush.",
    price: "The next action costs what a second action costs. 2 dice fewer, difficulty +2.",
};
pub(super) const GIANTS_BLOOD: Card = Card {
    cue: "Land a Kick",
    result: "Drives the foe back 3 m",
    rule: "Your Kick drives the foe back 3 m. Stopped short by a wall, an edge or another body, \
        it loses its next turn, once per foe each fight. Giants do not budge.",
    price: "The Kick does no damage.",
};

#[cfg(test)]
mod tests;
