//! The panel of the chosen or pointed foe.
use super::super::super::{Action, Gate, HERO, Phase, dice::attack_name, portrait::Face};
use super::super::{
    gesture::{Kind, Ms, Touch},
    menu::{Does, Line},
    screen::place::Part,
    spot::{Button, Id},
    tip::{Row, Tip, Tone},
    world::{Deed, Target, aim::Sign},
};
use super::bits::{self, Life, Mark, who};
use crate::gate::{METRE, figures::hundredths};

/// States below the bar. The word of the wounds stands before them.
pub const MARKS: usize = 5;
const FIRST: u16 = 3000;
/// The plate itself.
pub const PLATE: Id = Id::Button(Button::Other(FIRST));

/// What the bar of health remembers, to show a fresh wound for a moment.
#[derive(Default)]
pub struct State {
    /// Whose bar was drawn last, the part of its health then, and what it had
    /// before the last wound, since when.
    seen: Option<(usize, f32)>,
    hurt: Option<(f32, Ms)>,
}
impl State {
    /// The part of the bar that was full a moment ago, 0 after that. Called
    /// once for every picture.
    pub fn fresh(&mut self, unit: usize, part: f32, now: Ms) -> f32 {
        match self.seen.replace((unit, part)) {
            Some((who, was)) if who == unit => {
                if part < was - 0.001 {
                    // Several wounds shortly after each other count together.
                    let from = self.hurt.filter(|h| now < h.1 + HURT);
                    self.hurt = Some((from.map_or(was, |h| h.0), now));
                }
            }
            _ => self.hurt = None,
        }
        self.hurt
            .filter(|h| now < h.1 + HURT && h.0 > part)
            .map_or(0., |h| h.0)
    }
}
/// So long a new wound stays light in the bar.
const HURT: Ms = 800;

/// What one attack would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strike {
    pub label: String,
    /// To hit, in percent.
    pub chance: Option<u8>,
    /// Lost health: least, usual, most.
    pub harm: Option<(u8, u8, u8)>,
    /// To kill, in percent.
    pub kill: Option<u8>,
    /// Up to four words for the chance: does it help?
    pub reasons: Vec<(bool, String)>,
    /// Why it cannot be done.
    pub off: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The spot of the whole panel, the same one as the tile.
    pub id: Id,
    pub unit: usize,
    /// With its number, `Guard 2`.
    pub name: String,
    pub face: Face,
    pub friend: bool,
    pub life: Life,
    /// The part of the bar the strike would usually take: from, to.
    pub loss: Option<(f32, f32)>,
    pub marks: Vec<Mark>,
    /// What the foe is about to do.
    pub plan: Option<String>,
    /// `4.2 m`.
    pub far: String,
    pub strike: Option<Strike>,
    /// The panel shows the one under the pointer, not the chosen one.
    pub passing: bool,
    pub tip: Tip,
    pub menu: Vec<Line>,
}
impl View {
    pub fn tip(&self, id: Id) -> Option<&Tip> {
        if id == self.id {
            return Some(&self.tip);
        }
        self.marks.iter().find(|m| m.id == id).map(|m| &m.tip)
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        (id == self.id).then(|| (self.name.clone(), self.menu.clone()))
    }
}

/// Whom the panel shows: the one under the pointer, else the chosen foe.
fn shown(g: &Gate, s: &super::State) -> Option<usize> {
    let ok = |&i: &usize| g.units.get(i).is_some_and(|u| u.alive() && !u.unseen());
    let over = s.hover.filter(|&i| i >= g.team()).filter(ok);
    over.or_else(|| g.marked_foe().filter(ok))
}

/// `None` while nobody is chosen or pointed at.
pub fn view(g: &Gate, s: &super::State) -> Option<View> {
    let i = shown(g, s)?;
    let u = &g.units[i];
    let life = Life::of(u);
    let number = g.same_name(i);
    let name = number.map_or_else(|| u.name().to_owned(), |n| format!("{} {n}", u.name()));
    let friend = i < g.team();
    let strike = aimed(g, i).or_else(|| (!friend).then(|| usual(g, i)).flatten());
    let share = |n: u8| f32::from(n) / f32::from(life.most.max(1));
    let loss = strike
        .as_ref()
        .and_then(|k| k.harm)
        .filter(|h| h.1 > 0)
        .map(|h| (share(life.left.saturating_sub(h.1)), share(life.left)));
    let chosen = g.target == Some(i);
    let far = format!("{:.1} m", g.range(i) / METRE);
    let plan = super::turns::plan(g, i, g.stance(i));
    let mut rows = Vec::new();
    rows.extend(plan.clone().map(Row::Text));
    rows.push(Row::Text(format!("{far} away")));
    if let Some(note) = g.guard_note(HERO, i, g.primary()) {
        rows.push(Row::Text(note.into()));
    }
    rows.push(Row::Key("Click".into(), "Show on screen".into()));
    let spot = |n| Id::Button(Button::Other(FIRST + 1 + n as u16));
    Some(View {
        id: PLATE,
        unit: i,
        face: u.portrait(),
        friend,
        loss,
        marks: Mark::row(g, i, MARKS, spot),
        plan,
        far,
        strike,
        passing: !chosen,
        tip: Tip {
            rows,
            ..who(name.clone(), Tone::Foe, "")
        },
        menu: {
            let mut rows = bits::foe_menu(g, i);
            rows.extend(bits::ground(g, Part::Target));
            rows
        },
        name,
        life,
    })
}

/// The answer for the pointer, where it is about this one, else what a click on
/// the marked one would do.
fn aimed(g: &Gate, i: usize) -> Option<Strike> {
    let world = &g.hud.world;
    let aim = [&world.aim, &world.marked]
        .into_iter()
        .flatten()
        .find(|aim| {
            aim.on == Target::Foe(i) && matches!(aim.deed, Deed::Strike(_) | Deed::Power(_))
        })?;
    let off = aim.reason().map(|why| g.brief(why));
    Some(Strike {
        label: g.deed_name(aim),
        chance: aim.chance.filter(|_| off.is_none()).map(hundredths),
        harm: aim.harm.map(|h| (h.least, h.usual, h.most)),
        kill: aim.kill.map(hundredths),
        reasons: (aim.why.iter())
            .map(|&(sign, word)| (sign == Sign::Plus, word.to_owned()))
            .collect(),
        off,
    })
}

/// Why the attack a plain click makes cannot be done, only in the own turn.
/// Its chance is known to `aimed` alone.
fn usual(g: &Gate, i: usize) -> Option<Strike> {
    // The question above the bar tells of the next move of a combined turn.
    if g.phase != Phase::Player || g.following() {
        return None;
    }
    let k = g.usual_blow(i);
    let label = attack_name(k, g.hero().f.weapon).to_owned();
    let off = g.at_rest(|g| g.strike_reason(k, i));
    let note = g.guard_note(HERO, i, k).filter(|_| off.is_none());
    Some(Strike {
        label,
        off: off.map(|why| g.brief(&why)),
        reasons: note.map(|n| (false, n.to_owned())).into_iter().collect(),
        ..Strike::default()
    })
}

/// What a hand on this part does.
pub fn touch(v: &View, t: &Touch) -> Option<Does> {
    match t.kind {
        Kind::Click(1) if t.id == v.id => Some(Does::Act(Action::Centre(v.unit))),
        _ => None,
    }
}
