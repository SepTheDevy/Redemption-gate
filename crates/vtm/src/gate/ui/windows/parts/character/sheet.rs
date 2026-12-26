//! Attributes, abilities, virtues and where every number comes from, and the
//! experience that raises them.
use super::*;
use crate::gate::{HERO, Phase, prague::Room, ui::windows::parts};
use crate::gate::{figures::growth::StudyPlan, ui::look::stud::Stud};
use book::View;
use std::rc::Rc;

mod book;
mod draw;
mod pips;
mod tips;

pub const READY: bool = true;

/// The numbers of its buttons: a plus of a lesson, then the rest.
const PRICE: u16 = 5200;
const UNDO: u16 = 5300;
const LEARN: u16 = 5301;
const RECOVER: u16 = 5310;
const CONTINUE: u16 = 5320;
/// Changes that the stamp below cannot see show after this many pictures.
const STALE: u8 = 30;

/// What tells that the numbers may have changed.
#[derive(Clone, PartialEq)]
struct Stamp {
    who: Person,
    marks: Vec<usize>,
    phase: Phase,
    turn: (u32, usize, bool),
    hurt: (u8, u8, u8),
    points: (u32, u8, u8),
    carried: (u32, bool),
    coffin: bool,
}

#[derive(Default)]
pub struct State {
    who: Person,
    /// The marked dots of everybody, kept until the window closes.
    plans: Vec<(Person, StudyPlan)>,
    view: Rc<View>,
    stamp: Option<Stamp>,
    age: u8,
    /// Those who have something to learn, and for which points.
    learners: Vec<Person>,
    known: Option<(Vec<Person>, u32, u32, Room)>,
}
impl State {
    /// How many dots are marked for whom the sheet shows.
    #[cfg(test)]
    pub(in crate::gate) fn marked(&self) -> usize {
        self.plan(self.who).slots().len()
    }
    /// Whether this member had something to learn at the last look.
    pub(in crate::gate) fn learns(&self, who: Person) -> bool {
        self.learners.contains(&who)
    }
    fn plan(&self, who: Person) -> StudyPlan {
        self.plans
            .iter()
            .find(|p| p.0 == who)
            .map_or_else(|| StudyPlan::new(who), |p| p.1.clone())
    }
    fn keep(&mut self, who: Person, plan: StudyPlan) {
        self.plans.retain(|p| p.0 != who);
        if !plan.is_empty() {
            self.plans.push((who, plan));
        }
        self.stamp = None;
        self.known = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Marks the next dot of a lesson, or takes the mark back.
    Toggle(u8),
    Undo,
    Clear,
    /// Pays for every marked dot at once.
    Learn,
    /// A day in the sarcophagus for this many levels.
    Recover(u8),
    /// On to the next chapter.
    Chapter,
}
fn deed(d: Deed) -> parts::Deed {
    parts::Deed::Sheet(d)
}

pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    let who = g.ui.screen.windows.sheet.who;
    let mut plan = g.ui.screen.windows.sheet.plan(who);
    let refused = match d {
        Deed::Toggle(slot) => {
            let slot = usize::from(slot);
            if plan.has(slot) {
                plan.drop(slot);
                None
            } else {
                g.plan_dot(&mut plan, slot).err()
            }
        }
        Deed::Undo => {
            plan.undo();
            None
        }
        Deed::Clear => {
            plan.clear();
            None
        }
        Deed::Learn => g.commit_plan(h, &mut plan).err(),
        Deed::Recover(levels) => {
            g.recover_at_haven(h, levels);
            None
        }
        Deed::Chapter => {
            chapter(g);
            None
        }
    };
    if let Some(why) = refused {
        g.note = why.into();
    }
    g.ui.screen.windows.sheet.keep(who, plan);
}

/// The same conditions as the button of the old sheet.
fn chapter(g: &mut Gate) {
    if g.at_coffin() && g.can_study(HERO) && g.campaign.journey.story.ready_to_advance() {
        let now = g.ui.wire.now;
        g.ui.windows.close(Win::Character, now);
        g.advance_story();
    }
}

/// Finds out who can learn something, for the signs on the tab and the faces.
/// Reading the sheets copies them, so only when the points or the party change.
fn learners(g: &Gate, mine: &mut State) {
    let members = g.members();
    // A lesson bought here empties this; the rest changes what is open.
    let c = &g.campaign;
    let known = (members, c.xp(), c.spent_xp(), c.journey.room);
    if mine.known.as_ref() == Some(&known) {
        return;
    }
    mine.learners = known
        .0
        .iter()
        .enumerate()
        .filter(|&(i, _)| g.sheet_of(i).can_afford_lesson())
        .map(|(_, &p)| p)
        .collect();
    mine.known = Some(known);
}

/// A small arrow in the corner of a tab or face of somebody who can learn.
pub(super) fn sign(p: &mut Paint<'_, '_>, [x, y, w, _]: Rect) {
    p.c.stud(Stud::New, [x + w - 9., y - 3., 12., 12.]);
}

/// Whether this member, or anybody at all, can learn something.
pub(super) fn can_learn(s: &State, who: Option<Person>) -> bool {
    who.map_or(!s.learners.is_empty(), |w| s.learners.contains(&w))
}

fn stamp(g: &Gate, i: usize, who: Person, plan: &StudyPlan) -> Stamp {
    let f = g.units[i].f;
    let vitae = g.campaign.vitae();
    let bag = g.kit_bag(i);
    Stamp {
        who,
        marks: plan.slots().to_vec(),
        phase: g.phase,
        turn: (g.round, g.turn, g.units[i].acted),
        hurt: (f.wounds, f.bashing, f.aggravated),
        points: (
            g.campaign.xp(),
            g.resolve_left(i),
            vitae.map_or(0, |v| v.pool),
        ),
        carried: (bag.weight_tenths(), bag.ranged),
        coffin: g.campaign.journey.story.coffin,
    }
}

pub struct Own;
impl Page for Own {
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let mut mine = std::mem::take(&mut g.ui.screen.windows.sheet);
        learners(g, &mut mine);
        // Marks nobody sees any more would only surprise later. Nothing is paid.
        if !mine.plans.is_empty() && !g.ui.windows.open(Win::Character) {
            mine.plans.clear();
            mine.stamp = None;
        }
        g.ui.screen.windows.sheet = mine;
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let who = s.windows.frame.who;
        let Some(i) = g.campaign.party.index(who) else {
            return;
        };
        let mine = &mut s.windows.sheet;
        mine.who = who;
        let mut plan = mine.plan(who);
        let now = stamp(g, i, who, &plan);
        mine.age = mine.age.saturating_add(1);
        if mine.stamp.as_ref() == Some(&now) && mine.age < STALE {
            return;
        }
        // A lesson learnt somewhere else can make a mark impossible.
        if !g.trim_plan(&mut plan) {
            mine.keep(who, plan.clone());
        }
        mine.view = Rc::new(g.sheet_view(i, &plan));
        mine.stamp = Some(now);
        mine.age = 0;
    }
    fn touch(&self, _: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let Kind::Click(1) = t.kind else {
            return vec![];
        };
        let v = &s.windows.sheet.view;
        let d = match t.id {
            Id::Row(List::Traits, key) => v.lesson(key).map(|l| Deed::Toggle(l.slot as u8)),
            Id::Button(Button::Other(n)) => match n {
                UNDO => Some(Deed::Undo),
                LEARN => Some(Deed::Learn),
                CONTINUE => Some(Deed::Chapter),
                _ if (RECOVER + 1..RECOVER + 10).contains(&n) => {
                    Some(Deed::Recover((n - RECOVER) as u8))
                }
                PRICE..UNDO => Some(Deed::Toggle((n - PRICE) as u8)),
                _ => None,
            },
            _ => None,
        };
        d.map(|d| Does::Order(Order::Deed(deed(d))))
            .into_iter()
            .collect()
    }
    fn tip(&self, _: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        tips::of(&s.windows.sheet.view, id)
    }
    fn menu(&self, _: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        tips::menu(&s.windows.sheet.view, id)
    }
    /// Esc takes the marks back before it closes anything.
    fn press(&self, _: &Gate, s: &mut view::State, k: Dik, _: Mods) -> Option<Vec<Does>> {
        let mine = &s.windows.sheet;
        (k == Dik::ESCAPE && !mine.plan(mine.who).is_empty())
            .then(|| vec![Does::Order(Order::Deed(deed(Deed::Clear)))])
    }
    /// After a rest the game asks for this page: it shows the leader.
    fn called(&self, g: &mut Gate, old: Panel) {
        if old == Panel::Training {
            g.ui.windows.show_person(Win::Character, None);
        }
        g.ui.screen.windows.sheet.stamp = None;
    }
}

/// The keys that work here and one remark, for the lower edge.
pub(in crate::gate) fn foot(_: &Gate, ui: &Ui) -> Low {
    let s = &ui.screen.windows.sheet;
    let marked = !s.plan(s.who).is_empty();
    let mut low = Low {
        right: if marked {
            "Nothing is paid before Learn".into()
        } else {
            "Round: own. Diamond: blood or gear".into()
        },
        ..Low::default()
    };
    if marked {
        low.keys.push(("Esc".into(), "Take back"));
    }
    low
}
pub(in crate::gate) fn show(_: &Gate, p: &mut Paint<'_, '_>, body: Rect, _: Person) {
    let v = p.ui.screen.windows.sheet.view.clone();
    draw::page(p, &v, body);
}
