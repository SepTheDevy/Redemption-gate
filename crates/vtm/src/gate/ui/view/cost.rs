//! The row above the bar: what there is to spend, and what the thing under the
//! pointer would take of it.
use super::{super::*, Show, State, Toll, arms};
use crate::gate::{Action, Bind, Gate, HERO, METRE, Phase, Plan};
use gesture::{Kind, Touch};
use menu::Does;
use spot::{Button, Id};
use tip::{Cost, Row, Tip};

pub const WILL: u8 = 6;

impl Toll {
    pub const ALL: [Self; 5] = [
        Self::Action,
        Self::Move,
        Self::Blood,
        Self::Will,
        Self::Arrows,
    ];
    pub fn id(self) -> Id {
        Id::Button(Button::Other(1200 + self as u16))
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Action => "Action",
            Self::Move => "Movement",
            Self::Blood => "Blood",
            Self::Will => "Willpower",
            Self::Arrows => "Shots",
        }
    }
}

/// How the thing under the pointer meets this cost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Want {
    #[default]
    No,
    /// So much of it is there.
    Enough(f32),
    /// It lacks. An empty outline.
    Short(f32),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub toll: Toll,
    pub have: f32,
    /// How many there can be. Stones and bars need it.
    pub most: f32,
    pub text: String,
    /// The smaller words behind it.
    pub note: String,
    pub want: Want,
    /// The bar shows only what takes this.
    pub chosen: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostView {
    pub parts: Vec<Part>,
}
impl CostView {
    pub fn part(&self, toll: Toll) -> Option<&Part> {
        self.parts.iter().find(|p| p.toll == toll)
    }
}

/// Actions left. On a foreign turn: what a defense could still take.
pub(in crate::gate) fn actions(g: &Gate) -> u8 {
    if g.units.is_empty() || g.phase == Phase::Defeat {
        return 0;
    }
    u8::from(match g.phase {
        Phase::Explore | Phase::Player => g.action_free(),
        _ => !g.hero().acted && !last_blow(g),
    })
}
/// The own blow is falling: the action is gone from the click on, not only
/// when the dice lie. Other moves of a combined turn come after everyone.
fn last_blow(g: &Gate) -> bool {
    g.pending.as_ref().is_some_and(|p| p.who == HERO)
}
/// Metres left and metres of a whole turn.
pub(super) fn metres(g: &Gate) -> (f32, f32) {
    if g.units.is_empty() {
        return (0., 0.);
    }
    let walk = g.walk_metres(HERO);
    let stepping = g.phase == Phase::Explore && g.rules.stepping;
    let most = if g.sprint { walk * 2. } else { walk };
    match g.phase {
        // The rules let nobody walk on after the action of the turn.
        Phase::Player if g.at_rest(Gate::movable) => ((g.remaining / METRE).clamp(0., most), most),
        Phase::Explore if stepping => ((g.remaining / METRE).clamp(0., most), most),
        Phase::Player | Phase::Defeat => (0., most),
        Phase::Explore => (walk, walk),
        _ if g.hero().acted => (0., walk),
        _ => (walk, walk),
    }
}

pub(in crate::gate) fn view(g: &Gate, s: &State) -> CostView {
    if g.units.is_empty() {
        return CostView::default();
    }
    let chosen = match s.show {
        Show::Taking(t) => Some(t),
        _ => None,
    };
    let part = |toll, have: f32, most: f32, text, note| {
        let need = s.wants.iter().map(|w| match (toll, *w) {
            (Toll::Action, Cost::Action(n)) => f32::from(n),
            (Toll::Move, Cost::Move(m)) => m,
            (Toll::Blood, Cost::Blood(n)) => f32::from(n),
            (Toll::Will, Cost::Will(n)) => f32::from(n),
            (Toll::Arrows, Cost::Arrows(n)) => f32::from(n),
            _ => 0.,
        });
        (toll, have, most, text, note, need.sum::<f32>())
    };
    let left = actions(g);
    let mut list = Vec::with_capacity(5);
    let extra = g.phase == Phase::Player && g.rules.extra.is_some() && !g.hero().acted;
    list.push(part(
        Toll::Action,
        f32::from(left.max(u8::from(extra))),
        1.,
        match left.max(u8::from(extra)) {
            0 => "No action".to_owned(),
            n => format!("{n} action"),
        },
        String::new(),
    ));
    let (now, most) = metres(g);
    list.push(part(
        Toll::Move,
        now,
        most,
        format!("{now:.1} m"),
        String::new(),
    ));
    let mut purse = 0.;
    if let Some(v) = g.campaign.vitae() {
        purse = f32::from(if s.past { v.pool } else { v.allowance() });
        list.push(part(
            Toll::Blood,
            f32::from(v.pool),
            f32::from(v.limits().0),
            v.pool.to_string(),
            format!("{} this turn", v.allowance()),
        ));
    }
    let will = g.campaign.willpower;
    list.push(part(
        Toll::Will,
        f32::from(will),
        f32::from(WILL),
        will.to_string(),
        String::new(),
    ));
    if let Some((n, spare)) = arms::shots(g) {
        list.push(part(
            Toll::Arrows,
            f32::from(n),
            f32::from(n.saturating_add(spare.unwrap_or(0))),
            n.to_string(),
            spare.map_or_else(String::new, |s| format!("{s} spare")),
        ));
    }
    let parts = list
        .into_iter()
        .map(|(toll, have, most, text, note, need)| Part {
            want: if need <= 0. {
                Want::No
            } else if need <= 0.05 + if toll == Toll::Blood { purse } else { have } {
                Want::Enough(need)
            } else {
                Want::Short(need)
            },
            chosen: chosen == Some(toll),
            toll,
            have,
            most,
            text,
            note,
        })
        .collect();
    CostView { parts }
}

pub(in crate::gate) fn tip(g: &Gate, v: &CostView, id: Id) -> Option<Tip> {
    let p = v.parts.iter().find(|p| p.toll.id() == id)?;
    let mut rows = vec![];
    match p.toll {
        Toll::Action => {
            rows.push(Row::Text(
                "An attack, a defense or most moves take the action of a turn.".into(),
            ));
            if p.have <= 0. {
                let why = match g.phase {
                    Phase::Player => g.reason(Action::QuickAttack),
                    _ => "It is spent for this round.".into(),
                };
                rows.push(Row::Reason(super::line::plain(&why)));
            }
        }
        Toll::Move => {
            rows.push(Row::Text(format!(
                "{:.1} of {:.1} m left this turn.",
                p.have, p.most
            )));
            if g.sprint {
                rows.push(Row::Text("You run: twice as far.".into()));
            }
            if g.phase == Phase::Player && g.hero().acted {
                let why = "Walk first, then act: the action ends the walking.";
                rows.push(Row::Reason(why.into()));
            }
        }
        Toll::Blood => {
            rows.push(Row::Text(format!("{} of {} points.", p.have, p.most)));
            if let Some(s) = g.campaign.vitae() {
                rows.push(Row::Text(format!(
                    "At most {} a turn. {} left now.",
                    s.limits().1,
                    s.allowance()
                )));
            }
        }
        Toll::Will => {
            rows.push(Row::Text(format!("{} of {WILL}.", p.have)));
            rows.push(Row::Text("Adds one sure success to a roll.".into()));
            if !g.can_plan(Plan::Will) {
                rows.push(Row::Reason(g.plan_reason(Plan::Will).into()));
            }
            rows.push(Row::Key(g.keys.hint(Bind::Spend), "spend one".into()));
        }
        Toll::Arrows => rows.push(Row::Text(match arms::shots(g) {
            Some((n, Some(s))) => format!("{n} loaded, {s} spare."),
            _ => format!("{} arrows left.", p.have),
        })),
    }
    Some(Tip {
        title: p.toll.name().into(),
        rows,
        foot: if p.chosen {
            "Click: show everything again."
        } else {
            "Click: show only what takes this."
        }
        .into(),
        ..Tip::default()
    })
}

pub(in crate::gate) fn touch(v: &CostView, s: &mut State, t: &Touch) -> Option<Does> {
    if !matches!(t.kind, Kind::Click(_)) {
        return None;
    }
    if let Some(p) = v.parts.iter().find(|p| p.toll.id() == t.id) {
        let new = Show::Taking(p.toll);
        s.show = if s.show == new { Show::All } else { new };
    }
    None
}
/// Esc: true if the bar shows everything again and Esc must do nothing else.
pub fn escape(s: &mut State) -> bool {
    let open = matches!(s.show, Show::Taking(_));
    if open {
        s.show = Show::All;
    }
    open
}
