//! The row of up to four moves the player puts together, without any drawing.
//! The rules of the old planner decide what fits and what it costs.
use super::super::*;
use crate::gate::{
    Defense, FireMode,
    figures::arms::Beat,
    series::{GUARD_TOO_HARD, Series, Step, TOO_HARD},
    tactics::Plan,
    ui::{carry::Verdict, tip::Cost},
};
use vtm_game::rpg::dark_ages::Attack;

pub const MOST: usize = 4;
pub const FULL: &str = "Remove a step before adding another.";
/// The place in a load that says the step does not come out of the row.
pub const FRESH: u8 = u8::MAX;
const THERE: &str = "It already stands under Custom.";
const RATHER: &str = "Only in a fight. You can keep it.";

#[derive(Default)]
pub struct Row {
    pub steps: Series,
    pub name: String,
    /// The own move that is changed.
    pub edits: Option<Series>,
    /// Its name, if just this row stands under Custom.
    pub stands: Option<String>,
    pub beats: Vec<Beat>,
    /// Whom each step is for.
    pub aims: Vec<String>,
    pub costs: Vec<Cost>,
    pub why: Option<&'static str>,
    pub keep: Option<&'static str>,
}
impl Row {
    pub fn count(&self) -> usize {
        self.steps.count()
    }
    /// Nothing would change by keeping it.
    pub fn kept(&self) -> bool {
        let same = |s: &String| self.name.is_empty() || self.name == *s;
        self.stands.as_ref().is_some_and(same)
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// Everything that is shown of it.
    pub fn look(&mut self, g: &Gate) {
        self.forget_the_gone(g);
        let s = self.steps;
        self.beats = g.drafted_figures(s);
        self.aims = (s.0.iter().flatten().zip(&self.beats))
            .map(|(&step, b)| aim(g, step, b))
            .collect();
        let asked = s.single().unwrap_or(Plan::Series(s));
        self.costs = view::bar::prices(g, crate::gate::bar::Tile::Skill(asked));
        // A hand that still swings does not make a row impossible.
        self.why = if g.phase == crate::gate::Phase::Explore {
            (self.count() > 0).then_some(RATHER)
        } else {
            g.at_rest(|g| g.row_valid(s)).err()
        };
        let own = self.count() > 1 && g.own_moves().contains(&s.template());
        self.stands = own.then(|| g.own_name(s.template()));
        self.keep = match self.kept() {
            true => Some(THERE),
            false => g.keep_reason(s),
        };
    }
    /// A foe that fell or a fight that ended leaves the step without its aim.
    fn forget_the_gone(&mut self, g: &Gate) {
        let there = g.draft_targets();
        for step in self.steps.0.iter_mut().flatten() {
            if let Step::Attack(_, to) = step {
                *to = to.filter(|i| there.contains(i));
            }
        }
    }
}
fn aim(g: &Gate, step: Step, beat: &Beat) -> String {
    match (step, beat.foe) {
        (Step::Guard(_), _) => "The next attack".into(),
        (Step::Attack(..), Some(i)) if i < g.units.len() => g.log_name(i),
        (Step::Attack(..), _) => "No target".into(),
        _ => "At once".into(),
    }
}

/// The steps a move brings into the row.
pub fn steps_of(g: &Gate, plan: Plan) -> Option<Series> {
    let one = |s| Some(Series([Some(s), None, None, None]));
    match plan {
        Plan::Single(k) => {
            let gun = g.campaign.bag.gun().filter(|_| k == Attack::Shot);
            let k = gun.map_or(k, |gun| gun.shot(FireMode::Single));
            // What can never stand beside another move is no part of a row.
            let alone = matches!(k, Attack::Crush | Attack::Bite | Attack::Suppress);
            (!alone).then(|| one(Step::Attack(k, None)))?
        }
        Plan::Guard(d) if d != Defense::None => one(Step::Guard(d)),
        Plan::Reload(_) => one(Step::Reload),
        _ => Gate::as_series(plan).ok(),
    }
}
fn of(steps: impl IntoIterator<Item = Step>) -> Option<Series> {
    let mut all = Series::default();
    for (n, step) in steps.into_iter().enumerate() {
        *all.0.get_mut(n)? = Some(step);
    }
    Some(all)
}
fn list(s: Series) -> Vec<Step> {
    s.0.into_iter().flatten().collect()
}
fn put(row: &[Step], new: &[Step], at: usize) -> Result<Series, &'static str> {
    let (head, tail) = row.split_at(at.min(row.len()));
    let all = head.iter().chain(new).chain(tail).copied();
    let s = of(all).ok_or(FULL)?;
    // A riposte without its guard says so, it does not only look wrong.
    s.structure().map(|_| s)
}
/// The row with more steps in it. Without a place they go to the end, or where
/// the rules want them: getting up comes first, a clinch last.
pub fn joined(row: Series, new: Series, at: Option<usize>) -> Result<Series, &'static str> {
    let (mut old, new) = (list(row), list(new));
    if let Some(at) = at {
        if old.len() + new.len() > MOST && new.len() == 1 && at < old.len() {
            old.remove(at);
        }
        return put(&old, &new, at);
    }
    let last = put(&old, &new, old.len());
    if last.is_ok() || old.is_empty() || old.len() + new.len() > MOST {
        return last;
    }
    let other = [old.len() - 1, 0].into_iter();
    let mut fits = other.filter_map(|at| put(&old, &new, at).ok());
    fits.next().map_or(last, Ok)
}
/// Why the rules refuse a row that is only about to be, where the reason is that
/// it is too hard. It can still be built and kept for an easier foe.
pub fn too_hard(g: &Gate, row: Series) -> Option<&'static str> {
    if g.phase == crate::gate::Phase::Explore || row.count() < 2 {
        return None;
    }
    let why = g.at_rest(|g| g.row_valid(row)).err();
    why.filter(|why| [TOO_HARD, GUARD_TOO_HARD].contains(why))
}
/// A step at another place of the row.
pub fn moved(row: Series, from: usize, to: usize) -> Result<Series, &'static str> {
    let mut all = list(row);
    if from >= all.len() {
        return Ok(row);
    }
    let step = all.remove(from);
    put(&all, &[step], to)
}
/// Without one of its steps. What is left may lack something; the row says it.
pub fn without(row: Series, at: usize) -> Series {
    let mut all = list(row);
    if at < all.len() {
        all.remove(at);
    }
    of(all).unwrap_or_default()
}

/// What a load let go over the row does. None if it is none of its things.
pub fn landed(
    g: &Gate,
    row: Series,
    load: Load,
    at: Option<usize>,
) -> Option<Result<Series, &'static str>> {
    use crate::gate::bar::Tile;
    let plan = match load {
        Load::Card(plan) => plan,
        Load::Step(FRESH, step) => {
            return Some(joined(row, of([step])?, at));
        }
        Load::Step(from, _) => {
            let last = row.count().saturating_sub(1);
            return Some(moved(row, from.into(), at.map_or(last, |n| n.min(last))));
        }
        Load::Bar(n) => match g.bar_picture().get(usize::from(n)).copied()? {
            Tile::Skill(plan) => plan,
            Tile::Blood(_) => return Some(Err("Powers do not combine.")),
            Tile::Use(_) => return Some(Err("Items do not combine.")),
            Tile::Gap => return None,
        },
        Load::Power(_) => return Some(Err("Powers do not combine.")),
        Load::Items(..) => return Some(Err("Items do not combine.")),
        _ => return None,
    };
    Some(match steps_of(g, plan) {
        Some(new) => joined(row, new, at),
        None => Err("This move stands alone."),
    })
}
/// The same as an answer for the hand.
pub fn verdict(all: Result<Series, &'static str>, at: Option<usize>) -> Verdict {
    match all {
        Ok(s) => {
            let n = at.map_or(s.count(), |n| (n + 1).min(s.count()));
            Verdict::Yes(format!("Step {n}").into())
        }
        Err(why) => Verdict::No(why.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HIT: Step = Step::Attack(Attack::Strike, None);
    const LOW: Step = Step::Attack(Attack::Limb, None);
    const HUG: Step = Step::Attack(Attack::Clinch, None);
    const PARRY: Step = Step::Guard(Defense::Parry(0));
    const BACK: Step = Step::Attack(Attack::Riposte, None);
    fn row(all: &[Step]) -> Series {
        of(all.iter().copied()).unwrap()
    }

    #[test]
    fn a_move_goes_to_the_end_or_where_the_rules_want_it() {
        let add = |old: &[Step], new| joined(row(old), row(&[new]), None);
        assert_eq!(add(&[], HIT), Ok(row(&[HIT])));
        assert_eq!(add(&[HIT, HIT], LOW), Ok(row(&[HIT, HIT, LOW])));
        assert_eq!(
            add(&[HIT, LOW], Step::Rise),
            Ok(row(&[Step::Rise, HIT, LOW]))
        );
        assert_eq!(add(&[HIT, HUG], LOW), Ok(row(&[HIT, LOW, HUG])));
        assert_eq!(add(&[HIT; 4], LOW), Err(FULL));
        assert!(add(&[HIT], BACK).is_err(), "no guard to answer from");
        assert_eq!(add(&[PARRY], BACK), Ok(row(&[PARRY, BACK])));
    }
    #[test]
    fn a_place_can_be_chosen_and_a_full_row_swaps_the_step_there() {
        let at = |old: &[Step], new, n| joined(row(old), row(&[new]), Some(n));
        assert_eq!(at(&[HIT, HIT], LOW, 0), Ok(row(&[LOW, HIT, HIT])));
        assert_eq!(at(&[HIT], LOW, 3), Ok(row(&[HIT, LOW])));
        assert_eq!(at(&[HIT; 4], LOW, 2), Ok(row(&[HIT, HIT, LOW, HIT])));
        assert!(at(&[HIT], Step::Rise, 1).is_err(), "it comes first");
        let two = joined(row(&[HIT; 3]), row(&[PARRY, HIT]), Some(1));
        assert_eq!(two, Err(FULL));
    }
    #[test]
    fn steps_change_places_and_go() {
        let all = row(&[HIT, LOW, PARRY]);
        assert_eq!(moved(all, 0, 2), Ok(row(&[LOW, PARRY, HIT])));
        assert_eq!(moved(all, 2, 0), Ok(row(&[PARRY, HIT, LOW])));
        assert!(moved(row(&[PARRY, BACK]), 1, 0).is_err());
        assert_eq!(without(all, 1), row(&[HIT, PARRY]));
        assert_eq!(without(all, 9), all);
    }
}
