//! Several moves in one turn, put together where they happen: every click on a
//! foe adds a strike, the bar adds a defense or changes the next strike, and
//! one key starts them all. The rules of the planner decide what goes together.
use super::{path::Trail, *};
use crate::gate::figures::hundredths;
use planner::Edit;
use series::{Rolled, Series, Step};

const MOST: usize = 4;

/// One move of the turn with the dice that are left for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub dice: (u8, u8),
    /// Out of 100, for a strike.
    pub hit: Option<u8>,
}
/// The turn as far as it is put together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    pub(in crate::gate) series: Series,
    /// One for every move, as far as they can be done.
    pub links: Vec<Link>,
    /// Why they cannot be done like this.
    pub why: Option<String>,
    /// What they were weighed for.
    of: Option<(Series, Pos)>,
}
impl Chain {
    pub(in crate::gate) fn steps(&self) -> impl Iterator<Item = Step> {
        self.series.0.into_iter().flatten()
    }
    /// The numbers of the strikes that go to this one.
    pub fn numbers(&self, i: usize) -> Vec<u8> {
        let on = |s: Step| matches!(s, Step::Attack(_, Some(t)) if t == i);
        (self.steps().zip(1..))
            .filter(|(s, _)| on(*s))
            .map(|(_, n)| n)
            .collect()
    }
}

/// Where the moves of a turn begin: here, or at the end of the way to the
/// first foe, who is walked up to as for a single strike.
struct Start {
    way: Option<Rc<Trail>>,
    /// The place, and how far the hero has walked to it.
    stand: (Pos, f32),
    /// Why the first blow cannot fall this turn.
    why: Option<String>,
}

/// The refusals of the planner speak of declaring. Here one only clicks.
fn short(why: &str) -> String {
    match why {
        "Move within reach before declaring this attack." => {
            "Too far away. Walk there first.".into()
        }
        "A combined move cannot reach difficulty 10." => {
            "Too hard together with other moves.".into()
        }
        "An action has no dice left. Check wounds and action order." => {
            "No dice left for another move.".into()
        }
        "Stand, draw or reload first." => "That has to be the first move.".into(),
        why => why.into(),
    }
}

impl Gate {
    /// Whether this turn has room for several moves.
    pub(in crate::gate) fn may_chain(&self) -> bool {
        self.new_screen()
            && self.phase == Phase::Player
            && self.action_free()
            && !self.late_action()
    }

    /// A command while the moves are put together. True: it was taken.
    pub(in crate::gate) fn chained(&mut self, h: &Handle, cmd: Action) -> bool {
        let on = self.hud.world.chain.is_some();
        if !self.may_chain() {
            self.hud.world.chain = None;
            return false;
        }
        if cmd == Action::Open(Panel::Planner) {
            self.hud.world.let_go();
            self.armed = None;
            self.note.clear();
            self.panel = Panel::World;
            self.hud.world.chain = (!on).then(Chain::default);
            return true;
        }
        if !on || !matches!(self.panel, Panel::World | Panel::Context(..)) {
            return false;
        }
        let step = match cmd {
            Action::Against(i, k) => Step::Attack(k, Some(i)),
            Action::Defend(d) | Action::Plan(Plan::Guard(d)) => Step::Guard(d),
            Action::Plan(Plan::Rise(_)) => Step::Rise,
            Action::Plan(Plan::Ready(false)) => Step::Draw,
            Action::Plan(Plan::Reload(false)) => Step::Reload,
            Action::Select(k) | Action::Attack(k) | Action::Plan(Plan::Single(k)) => {
                self.armed = (self.armed != Some(k)).then_some(k);
                self.hud.world.power = None;
                self.note.clear();
                return true;
            }
            Action::Compose(Edit::Remove(n)) => {
                self.unlink(n);
                return true;
            }
            Action::Compose(Edit::Reset) => {
                self.disarm();
                return true;
            }
            Action::Compose(Edit::Declare) | Action::QuickAttack => {
                self.do_chain(h);
                return true;
            }
            _ => return false,
        };
        self.panel = Panel::World;
        self.note.clear();
        let longer = self.longer(step);
        match longer.and_then(|s| self.links(h, s).map(|_| s)) {
            Ok(series) => {
                if let Some(c) = &mut self.hud.world.chain {
                    c.series = series;
                }
                self.weigh_chain(h);
            }
            Err(why) => self.note = why,
        }
        true
    }

    /// The moves with one more. What needs both hands free comes first.
    fn longer(&self, step: Step) -> Result<Series, String> {
        let mut s = (self.hud.world.chain.as_ref()).map_or(Series::default(), |c| c.series);
        let n = s.count();
        if n == MOST {
            return Err(format!("{MOST} moves are the most."));
        }
        s.0[n] = Some(step);
        if matches!(step, Step::Rise | Step::Draw | Step::Reload) {
            s.0[..=n].rotate_right(1);
        }
        Ok(s)
    }
    /// Takes one move out. The others close up.
    fn unlink(&mut self, n: usize) -> bool {
        let Some(c) = &mut self.hud.world.chain else {
            return false;
        };
        let there = c.series.0.get(n).is_some_and(|s| s.is_some());
        if there {
            c.series.0[n] = None;
            c.series.0[n..].rotate_left(1);
        }
        self.note.clear();
        there
    }
    /// Esc and the right button take back the last thing that was chosen.
    pub(in crate::gate) fn unchain(&mut self) -> bool {
        let Some(c) = &self.hud.world.chain else {
            return false;
        };
        let n = c.series.count();
        if self.armed.take().is_none() && (n == 0 || !self.unlink(n - 1)) {
            self.hud.world.chain = None;
        }
        true
    }

    fn do_chain(&mut self, h: &Handle) {
        self.weigh_chain(h);
        let Some(c) = &self.hud.world.chain else {
            return;
        };
        let s = c.series;
        if s.count() == 0 {
            self.note = "Click a foe first.".into();
            return;
        }
        if let Some(why) = &c.why {
            self.note = why.clone();
            return;
        }
        self.hud.world.chain = None;
        if let (1, Some(Step::Attack(k, Some(i)))) = (s.count(), s.0[0]) {
            self.strike_at(h, i, k);
            return;
        }
        self.declare(h, s.single().unwrap_or(Plan::Series(s)));
    }

    fn row_start(&mut self, h: &Handle, row: Series) -> Start {
        let mut start = Start {
            way: None,
            stand: (self.hero().at, 0.),
            why: None,
        };
        let Some(Step::Attack(k, Some(to))) = row.0[0] else {
            return start;
        };
        if self.can_hit(h, HERO, to, k) {
            return start;
        }
        if !self.walks_up(k) {
            let why = if k.ranged() {
                "Something stands in the line of the shot."
            } else {
                "Out of reach from here."
            };
            start.why = Some(why.into());
            return start;
        }
        let Some(way) = self.trail(h, self.units[to].at, Goal::Strike(to, k)) else {
            start.why = Some("No way to that foe from here.".into());
            return start;
        };
        if let Some(n) = way.held {
            start.why = Some(self.in_the_way(n));
        } else if self.strikes_there(h, way.stand, to, k) {
            start.stand = (way.stand, way.within * METRE);
            start.way = Some(way);
        } else {
            start.why = Some("Too far to strike this turn.".into());
        }
        start
    }
    /// The dice of all moves from where they begin. `see` gets every one with
    /// the fighter it is rolled for. One strike alone may be a walk that does
    /// not get there, several need their foe.
    fn row_dice(
        &mut self,
        start: &Start,
        row: Series,
        see: &mut dyn FnMut(Rolled),
    ) -> Result<Vec<(u8, u8)>, String> {
        let mut dice = Err(tactics::UNAVAILABLE);
        self.standing_at(start.stand, |g| dice = g.series_steps(row, see));
        let dice = dice.map_err(short)?;
        match &start.why {
            Some(why) if dice.len() > 1 => Err(why.clone()),
            _ => Ok(dice),
        }
    }

    /// Dice and chances of all moves of a turn.
    fn links(&mut self, h: &Handle, s: Series) -> Result<Vec<Link>, String> {
        let start = self.row_start(h, s);
        let mut rolled = Vec::new();
        let dice = self.row_dice(&start, s, &mut |r| rolled.push(r))?;
        let mut links = Vec::with_capacity(dice.len());
        for (dice, r) in dice.into_iter().zip(rolled) {
            let mut hit = None;
            if let Rolled::Attack(f, k, to) = r {
                self.facing_from(start.stand, to, |g| {
                    let blow = g.blow_at(to, k);
                    let (f, v, guard) = g.meeting_as(h, &blow, f);
                    let on = g.terms(h, &blow);
                    hit = Some(hundredths(odds::weigh(f, v, k, guard, on).0.hit));
                });
            }
            links.push(Link { dice, hit });
        }
        Ok(links)
    }
    /// Once for every change: the moves, and where the hero stands.
    pub(in crate::gate) fn weigh_chain(&mut self, h: &Handle) {
        if self.hud.world.chain.is_some() && !self.may_chain() {
            self.hud.world.chain = None;
        }
        let Some(mut c) = self.hud.world.chain.take() else {
            return;
        };
        let of = Some((c.series, self.hero().at));
        if c.of != of && self.ready() {
            c.of = of;
            let links = match c.series.count() {
                0 => Ok(Vec::new()),
                _ => self.links(h, c.series),
            };
            c.why = links.as_ref().err().cloned();
            c.links = links.unwrap_or_default();
        }
        self.hud.world.chain = Some(c);
    }

    /// What one more strike at this foe would be, with the dice it has left.
    pub(super) fn aim_link(&mut self, h: &Handle, mut aim: Aim, i: usize, k: Attack) -> Aim {
        let mut last = None;
        let series = match self.longer(Step::Attack(k, Some(i))) {
            Ok(s) => s,
            Err(why) => return aim.no(why),
        };
        let start = self.row_start(h, series);
        let dice = match self.row_dice(&start, series, &mut |r| last = Some(r)) {
            Ok(dice) => dice,
            Err(why) => return aim.no(why),
        };
        let Some(Rolled::Attack(f, ..)) = last else {
            return aim.no(tactics::UNAVAILABLE);
        };
        let mut reached = true;
        self.facing_from(start.stand, i, |g| {
            g.weigh_as(h, &mut aim, i, k, f);
            reached = g.can_hit(h, HERO, i, k);
        });
        aim.link = dice.last().map(|d| (dice.len() as u8, d.0));
        // Only the way to this foe is drawn under the pointer.
        let first = matches!(series.0[0], Some(Step::Attack(_, Some(t))) if t == i);
        let walked = start.way.is_some();
        aim.walk = start.way.filter(|_| first);
        if let Some(why) = start.why {
            aim.warn.push(why);
        } else if !reached {
            let from = if walked { "there" } else { "here" };
            aim.warn.push(format!("Out of reach from {from}."));
        }
        aim
    }
}
