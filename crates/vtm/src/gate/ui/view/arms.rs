//! The weapon block: both places, the four small buttons below them.
use super::{super::*, State, line::plain};
use crate::gate::{
    Action, Bind, Gate, Panel, Plan,
    ballistics::Equipment as _,
    inventory::{Item, Slot},
    keys::{Habit, Reaction},
};
use gesture::{Kind, Touch};
use menu::{Does, Line};
use rpg::dark_ages::Weapon;
use spot::{Button, Id};
use tip::{Row, Tip};
use vtm_game::rpg;

pub const MELEE: Id = Id::Button(Button::Other(1100));
pub const RANGED: Id = Id::Button(Button::Other(1101));
pub const CHANGE: Id = Id::Button(Button::Other(1102));
pub const SHEATHE: Id = Id::Button(Button::Other(1103));
pub const OFF: Id = Id::Button(Button::Other(1104));
pub const GUARD: Id = Id::Button(Button::Other(1105));

/// One of the two places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hand {
    /// None is an empty place.
    pub icon: Option<&'static str>,
    pub name: String,
    /// This is what the person fights with now.
    pub held: bool,
    /// Its attack is being aimed.
    pub armed: bool,
    /// Loaded shots or arrows.
    pub shots: Option<u16>,
    pub spare: Option<u16>,
    pub act: Option<Action>,
    pub off: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knob {
    pub key: String,
    /// The state it stands for is on.
    pub on: bool,
    pub act: Option<Action>,
    pub off: Option<String>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shield {
    #[default]
    Ask,
    Auto,
    Never,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guard {
    pub state: Shield,
    /// The defense that answers by itself.
    pub with: &'static str,
    pub key: String,
}
impl Guard {
    pub fn word(&self) -> &'static str {
        match self.state {
            Shield::Ask => "Ask me",
            Shield::Auto => "By itself",
            Shield::Never => "Never",
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArmsView {
    pub melee: Hand,
    pub ranged: Hand,
    pub change: Knob,
    pub sheathe: Knob,
    pub off: Knob,
    pub guard: Guard,
}

/// Loaded and spare shots of what stands in the ranged place.
pub(super) fn shots(g: &Gate) -> Option<(u16, Option<u16>)> {
    let b = &g.campaign.bag;
    if let Some(gun) = b.gun() {
        return Some((u16::from(b.load(gun).total()), Some(b.count(gun.ammo()))));
    }
    (b.get(Slot::Ranged) == Some(Item::Bow)).then(|| (b.count(Item::Arrow), None))
}

/// The act and the reason why it is not possible, both from the rules.
fn order(g: &Gate, act: Action) -> (Option<Action>, Option<String>) {
    let off = (!g.usable(act)).then(|| plain(&g.reason(act)));
    (Some(act), off)
}

pub(in crate::gate) fn view(g: &Gate, _: &State) -> ArmsView {
    let Some(u) = g.units.first() else {
        return ArmsView::default();
    };
    let b = &g.campaign.bag;
    let wolf = u.wolf_form();
    let far = b.ranged && !wolf;
    let primary = g.primary();
    let hold = g.order_of_hand(primary);
    let armed = g.armed == Some(primary);
    let main = b.get(Slot::Main).filter(|_| !wolf);
    let bare = b.sheathed || main.is_none();
    let (icon, name) = match main {
        Some(i) => (i.icon(), i.name()),
        None if u.f.weapon == Weapon::Feral || wolf => ("ferrelClawsIcon", "Claws"),
        None => ("PotenceIcon", "Unarmed"),
    };
    let mut melee = Hand {
        icon: Some(icon),
        name: name.into(),
        held: !far && (main.is_none() || !bare),
        armed: !far && armed,
        ..Hand::default()
    };
    (melee.act, melee.off) = if far {
        order(g, Action::Plan(Plan::Swap))
    } else if main.is_some() && b.sheathed {
        order(g, Action::Plan(Plan::Sheathe))
    } else {
        hold.clone()
    };
    let bow = b.get(Slot::Ranged);
    let mut ranged = Hand {
        icon: bow.map(|i| i.icon()),
        name: bow.map_or("No ranged weapon", |i| i.name()).into(),
        held: far && bow.is_some(),
        armed: far && armed,
        ..Hand::default()
    };
    if let Some((n, spare)) = shots(g) {
        (ranged.shots, ranged.spare) = (Some(n), spare);
    }
    (ranged.act, ranged.off) = if far {
        hold
    } else {
        order(g, Action::Plan(Plan::Swap))
    };
    let knob = |p, bind, on| {
        let (act, off) = order(g, Action::Plan(p));
        Knob {
            key: g.keys.hint(bind),
            on,
            act,
            off,
        }
    };
    let (state, with) = match g.keys.habit() {
        Habit::Ask => (Shield::Ask, ""),
        Habit::Auto(r) => (Shield::Auto, guard_word(r)),
        Habit::Never => (Shield::Never, ""),
    };
    ArmsView {
        melee,
        ranged,
        change: knob(Plan::Swap, Bind::Swap, false),
        sheathe: knob(Plan::Sheathe, Bind::Sheathe, b.sheathed),
        off: knob(Plan::Dual, Bind::Dual, b.dual),
        guard: Guard {
            state,
            with,
            key: g.keys.hint(Bind::Reactions),
        },
    }
}
fn guard_word(r: Reaction) -> &'static str {
    r.defense()
        .map_or("", |d| crate::gate::series::Step::Guard(d).label())
}
impl Gate {
    fn order_of_hand(&self, k: rpg::dark_ages::Attack) -> (Option<Action>, Option<String>) {
        order(self, Action::Select(k))
    }
}

pub(in crate::gate) fn tip(g: &Gate, v: &ArmsView, id: Id) -> Option<Tip> {
    let small = |title: &str, text: &str, k: &Knob| Tip {
        title: title.into(),
        rows: std::iter::once(Row::Text(text.into()))
            .chain(k.off.clone().map(Row::Reason))
            .collect(),
        foot: k.key.clone(),
        ..Tip::default()
    };
    Some(match id {
        MELEE | RANGED => {
            let h = if id == MELEE { &v.melee } else { &v.ranged };
            let mut rows = vec![];
            if h.held
                && let Some(Action::Select(k)) = h.act
            {
                rows.extend(super::line::lines(&g.hint(Action::Select(k))));
            }
            if let Some(n) = h.shots {
                rows.push(Row::Text(match h.spare {
                    Some(s) => format!("{n} loaded, {s} spare."),
                    None => format!("{n} arrows."),
                }));
            }
            if let Some(gun) = g.campaign.bag.gun().filter(|_| id == RANGED) {
                let p = gun.profile();
                rows.push(Row::Text(format!(
                    "{} m, {} damage dice, rate {}.",
                    p.range, p.damage, p.rate
                )));
            }
            if let Some(why) = &h.off {
                rows.push(Row::Reason(why.clone()));
            }
            Tip {
                icon: h.icon,
                title: h.name.clone(),
                kind: if h.held {
                    "In hand"
                } else if id == MELEE {
                    "Melee"
                } else {
                    "Ranged"
                }
                .into(),
                rows,
                foot: match (h.icon.is_some(), h.held) {
                    (false, _) => "",
                    (_, true) => "Click: attack with it.",
                    _ => "Click: take it in hand.",
                }
                .into(),
                ..Tip::default()
            }
        }
        CHANGE => small(
            "Change weapon",
            "Between the melee and the ranged weapon.",
            &v.change,
        ),
        SHEATHE if v.sheathe.on => small("Draw", "Take the weapon in hand.", &v.sheathe),
        SHEATHE => small("Put away", "Fight with bare hands.", &v.sheathe),
        OFF if v.off.on => small("Off hand", "Put the second dagger away.", &v.off),
        OFF => small("Off hand", "Hold a dagger in the second hand.", &v.off),
        GUARD => Tip {
            title: "Defense".into(),
            kind: v.guard.word().into(),
            rows: vec![Row::Text(match v.guard.state {
                Shield::Ask => "The fight waits for your answer to every attack.".into(),
                Shield::Auto => format!(
                    "{} answers every attack. If it is not possible, you are asked.",
                    v.guard.with
                ),
                Shield::Never => "You take every hit and keep your action.".into(),
            })],
            foot: format!(
                "Click: change ({}). Right-click: all defenses.",
                v.guard.key
            ),
            ..Tip::default()
        },
        _ => return None,
    })
}

/// The two places answer the right button with all that the block can do.
pub(in crate::gate) fn menu(v: &ArmsView, id: Id) -> Option<(String, Vec<Line>)> {
    let h = match id {
        MELEE => &v.melee,
        RANGED => &v.ranged,
        _ => return None,
    };
    let line = |text: &str, k: &Knob| {
        let mut l = Line::new(text, Does::Act(k.act?));
        (l.key, l.off) = (k.key.clone(), k.off.clone());
        Some(l)
    };
    let rows = [
        line("Change weapon", &v.change),
        line(if v.sheathe.on { "Draw" } else { "Put away" }, &v.sheathe),
        line("Off hand", &v.off),
        Some(Line::new("Bag", Does::Act(Action::Open(Panel::Inventory)))),
    ];
    Some((h.name.clone(), rows.into_iter().flatten().collect()))
}

/// Refusals come back as the act too: the game answers with the same reason.
pub(in crate::gate) fn touch(v: &ArmsView, _: &mut State, t: &Touch) -> Option<Does> {
    if (t.id, t.kind) == (GUARD, Kind::Menu) {
        return Some(Does::Act(Action::Open(Panel::Maneuvers(1))));
    }
    let Kind::Click(n) = t.kind else {
        return None;
    };
    let act = match t.id {
        GUARD => return Some(Does::Act(Action::ReactionMode)),
        _ if n > 1 => None,
        MELEE => v.melee.act,
        RANGED => v.ranged.act,
        CHANGE => v.change.act,
        SHEATHE => v.sheathe.act,
        OFF => v.off.act,
        _ => None,
    };
    act.map(Does::Act)
}
