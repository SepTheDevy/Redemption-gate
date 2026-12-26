//! The medallion that ends the turn and the small round button beside it.
use super::{super::*, State, cost, line::lines, line::plain};
use crate::gate::{Action, Bind, Gate, Phase, interface::Adjust};
use gesture::{Kind, Touch};
use menu::Does;
use spot::{Button, Id};
use tip::{Row, Tip};
use world::pace;

pub const ID: Id = Id::Button(Button::EndTurn);
pub const SIDE: Id = Id::Button(Button::Other(1400));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CloseView {
    pub word: &'static str,
    /// Whose turn it is while others act, otherwise empty.
    pub who: &'static str,
    /// What is left of the movement, 0 to 1. Full while nobody counts it.
    pub ring: f32,
    /// An action is left: the small diamond on top.
    pub gem: bool,
    /// Nothing is left to do but to end the turn.
    pub calls: bool,
    /// The turn is the player's.
    pub lit: bool,
    pub key: String,
    pub act: Option<Action>,
    pub off: Option<String>,
    pub side: Side,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub word: &'static str,
    /// How fast the others play their turns, not the switch of the turns.
    pub fight: bool,
    /// Turns are on, or the others play faster than usual.
    pub on: bool,
    pub act: Option<Action>,
    pub off: Option<String>,
}

pub(in crate::gate) fn view(g: &Gate, _: &State) -> CloseView {
    if g.units.is_empty() {
        return CloseView::default();
    }
    let free = g.phase == Phase::Explore;
    let steps = free && g.rules.stepping;
    // The own blow is still the own turn: a click now ends it afterwards.
    let own = g.phase == Phase::Player || g.phase == Phase::Resolve && !g.others_act();
    let (now, most) = cost::metres(g);
    let share = if most > 0. { now / most } else { 0. };
    let act = if free && !steps {
        Action::Guide
    } else {
        Action::End
    };
    let word = match g.phase {
        Phase::Explore if steps => "End turn",
        Phase::Explore if g.walk.is_some() => "Stop",
        Phase::Explore if g.campaign.city() => "Route",
        Phase::Explore => "Scout",
        _ if own => "End turn",
        _ => "Wait",
    };
    let others = g.others_act();
    // A walk or a blow in progress only delays the click, it does not forbid it.
    // While others act it lets them hurry.
    let refused = if g.phase == Phase::Player || free {
        g.ready() && !g.usable(act)
    } else {
        !own && !others
    };
    let turns = Action::ToggleTurns;
    CloseView {
        word,
        who: g
            .units
            .get(g.current())
            .filter(|_| others)
            .map_or("", |u| u.name()),
        ring: if free && !steps { 1. } else { share },
        gem: (own || steps) && cost::actions(g) > 0,
        calls: g.phase == Phase::Player && g.ready() && cost::actions(g) == 0,
        lit: own || steps,
        key: g.keys.hint(if act == Action::End {
            Bind::End
        } else {
            Bind::Scout
        }),
        act: Some(act),
        off: refused.then(|| plain(&g.reason(act))),
        side: if free {
            Side {
                word: "Steps",
                fight: false,
                on: steps,
                act: Some(turns),
                off: None,
            }
        } else {
            let next = (g.settings.foes + 1) % pace::SPEEDS.len();
            Side {
                word: pace::SPEEDS[g.settings.foes].0,
                fight: true,
                on: g.settings.foes > 0,
                act: Some(Action::Adjust(Adjust::Foes(next))),
                off: None,
            }
        },
    }
}

pub(in crate::gate) fn tip(g: &Gate, v: &CloseView, id: Id) -> Option<Tip> {
    if id == SIDE && v.act.is_some() {
        let fight = g.phase != Phase::Explore;
        let mut rows = if fight {
            vec![
                Row::Text("How fast the turns of all others play. Yours stay as they are.".into()),
                Row::Text("Click for the next speed.".into()),
            ]
        } else {
            lines(&g.hint(Action::ToggleTurns))
        };
        rows.extend(v.side.off.clone().map(Row::Reason));
        return Some(Tip {
            title: match (fight, v.side.on) {
                (true, _) => format!("Enemy turns: {}", v.side.word),
                (_, true) => "Leave turns".into(),
                _ => "Take turns".into(),
            },
            rows,
            foot: if fight {
                String::new()
            } else {
                g.keys.hint(Bind::Step)
            },
            ..Tip::default()
        });
    }
    let act = v.act.filter(|_| id == ID)?;
    let mut rows = vec![];
    if !v.who.is_empty() {
        rows.push(Row::Text(format!("{} acts.", v.who)));
        rows.push(Row::Text("Click to let this turn run faster.".into()));
    } else if v.off.is_none() {
        rows.extend(lines(&g.hint(act)));
    }
    if v.lit && v.gem {
        rows.push(Row::Text("You still have an action.".into()));
    }
    rows.extend(v.off.clone().map(Row::Reason));
    Some(Tip {
        title: v.word.into(),
        rows,
        foot: v.key.clone(),
        ..Tip::default()
    })
}

/// Only the first click of two counts, so a hasty hand ends one turn, not two.
/// The speed has three steps, there every click is meant.
pub(in crate::gate) fn touch(v: &CloseView, _: &mut State, t: &Touch) -> Option<Does> {
    let speed = t.id == SIDE && v.side.fight;
    if !matches!(t.kind, Kind::Click(1)) && !(speed && matches!(t.kind, Kind::Click(_))) {
        return None;
    }
    match t.id {
        // In front of an attack this would mean taking the hit. The box asks.
        ID if v.off.is_none() => v.act,
        SIDE if v.side.off.is_none() => v.side.act,
        _ => None,
    }
    .map(Does::Act)
}
