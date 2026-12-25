//! The one line above the row of costs: what is in the way, else what is being
//! aimed, else nothing. Until the world shows them itself it also carries the
//! place in reach and the last note.
use super::{super::*, State};
use crate::gate::{
    Action, Bind, Gate, METRE, Panel, Phase,
    turns::{ASKS, Maneuver as _},
};
use gesture::{Kind as Hand, Touch};
use menu::Does;
use spot::{Button, Id};
use tip::{Row, Tip};

pub const ID: Id = Id::Button(Button::Other(1300));
/// Opens the planner for several moves in one round.
pub const PLAN: Id = Id::Button(Button::Other(1301));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Nothing,
    /// In the way of acting.
    Block,
    /// Waits for a target or a second click.
    Aim,
    /// Lasts: hiding, aiming, outnumbered.
    State,
    /// A place in reach.
    Offer,
    Note,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineView {
    pub kind: Kind,
    pub text: String,
    /// The key that does it, drawn as a key cap in front.
    pub key: String,
    /// A click does this.
    pub act: Option<Action>,
    /// The turn has room for several moves: a button for the planner.
    pub plan: bool,
}
impl LineView {
    fn new(kind: Kind, text: String) -> Self {
        Self {
            kind,
            text,
            ..Self::default()
        }
    }
}

/// Old lines part their thoughts with wide strokes. Here they are sentences.
pub fn plain(old: &str) -> String {
    // "No blood / No roll" are two sentences, "4 / 6" and "shot / bypass" one.
    fn strokes(part: &str) -> Vec<&str> {
        let mut out = vec![];
        let mut from = 0;
        for (at, stroke) in part.match_indices(" / ") {
            let next = at + stroke.len();
            if part[next..].starts_with(char::is_uppercase) {
                out.push(&part[from..at]);
                from = next;
            }
        }
        out.push(&part[from..]);
        out
    }
    let mut out = String::with_capacity(old.len());
    let parts = old.split("   ").flat_map(strokes).map(str::trim);
    for part in parts.filter(|p| !p.is_empty()) {
        if part == "/" {
            continue;
        }
        let part = part.trim_start_matches("/ ").trim_end_matches(" /");
        if !out.is_empty() {
            out.push_str(if out.ends_with(['.', ':', '?']) {
                " "
            } else {
                ". "
            });
        }
        out.push_str(part);
    }
    out
}
/// The lines of an old hint as rows of a tooltip.
pub fn lines(old: &[String]) -> Vec<Row> {
    (old.iter().map(|l| plain(l)))
        .filter(|l| !l.is_empty())
        .map(Row::Text)
        .collect()
}

/// What keeps the person from acting, in the words of the rules.
fn blocked(g: &Gate) -> Option<String> {
    let u = g.hero();
    match g.phase {
        Phase::Explore if !g.rules.stepping => None,
        Phase::Defeat | Phase::React => None,
        Phase::Enemy | Phase::Resolve | Phase::Ally => {
            let who = g.units.get(g.current())?;
            Some(format!("{} acts.", who.name()))
        }
        _ if u.hostile().spell.is_some() => {
            let s = u.hostile().spell?;
            Some(format!("{}. {}", s.art.label(), s.effect()))
        }
        _ if g.following() => None,
        _ => {
            if let Some(p) = g
                .rules
                .grip
                .filter(|p| p.clinch || p.holder != crate::gate::HERO)
                && let Some(foe) = g.units.get(p.foe)
                && !u.acted
            {
                return Some(format!(
                    "{} and {} are locked together. {}",
                    u.name(),
                    foe.name(),
                    g.reason(Action::Guide)
                ));
            }
            let spent = u.acted && g.phase == Phase::Player;
            spent.then(|| g.reason(Action::QuickAttack))
        }
    }
}
fn aimed(g: &Gate) -> Option<String> {
    let k = g.armed?;
    if let Some(a) = g.rules.extra
        && let Some(to) = g.target
    {
        let f = g.attack_profile(k, to);
        return Some(format!(
            "Action {}: {}, {} dice at {}.",
            a.step,
            k.label(),
            f.attack_pool(k),
            k.difficulty(f, g.profile(to)),
        ));
    }
    Some(format!(
        "{}. Click a foe, right-click puts it away.",
        k.label()
    ))
}
fn lasting(g: &Gate) -> Option<String> {
    let own = g.phase == Phase::Player;
    if own
        && let Some((i, d)) = g.aim
        && g.target == Some(i)
        && let Some(foe) = g.units.get(i)
    {
        let (more, tail) = match g.campaign.bag.gun() {
            Some(gun) => (gun.aim(g.hero().f.mods.firearms, 3, d), String::new()),
            None => (
                d,
                format!(" {} looses the arrow.", g.keys.hint(Bind::Slot4)),
            ),
        };
        return Some(format!("Aiming at {}: +{more} dice.{tail}", foe.name()));
    }
    if !own && g.phase != Phase::Explore {
        None
    } else if g.in_shadow() {
        Some("Unseen Presence. Attack or interact to reveal.".into())
    } else if g.silence() {
        Some("Silence of Death. Quiet within 7 m.".into())
    } else if g.rules.sneaking {
        Some("Hiding. Approach to ambush.".into())
    } else {
        None
    }
}
/// The first strike that waits for the fight to begin.
fn opening(g: &Gate) -> Option<String> {
    let rules = std::iter::once(&g.rules).chain(g.turns.iter().map(|t| &t.rules));
    let (who, (to, k)) = (rules.enumerate()).find_map(|(i, r)| r.opening.map(|x| (i, x)))?;
    let foe = g.units.get(to).filter(|u| u.alive())?;
    let own = g.units.get(who)?;
    Some(format!("{}: {} on {}.", own.name(), k.label(), foe.name()))
}

pub(in crate::gate) fn view(g: &Gate, _: &State) -> LineView {
    if g.units.is_empty() {
        return LineView::default();
    }
    LineView {
        plan: g.phase == Phase::Player && g.action_free() && !g.late_action(),
        ..words(g)
    }
}
fn words(g: &Gate) -> LineView {
    if let Some(text) = blocked(g) {
        // Somebody else's turn is no obstacle, it passes by itself.
        let own = matches!(g.phase, Phase::Player | Phase::Explore);
        return LineView::new(if own { Kind::Block } else { Kind::State }, text);
    }
    let own = g.phase == Phase::Player;
    let crowd = if own { g.outnumbered(None) } else { 0 };
    let more = if crowd > 0 {
        format!("Outnumbered: +{crowd} difficulty.")
    } else {
        String::new()
    };
    for (kind, text) in [
        (Kind::Aim, aimed(g)),
        (Kind::State, lasting(g)),
        (Kind::State, crowd.gt(&0).then(String::new)),
    ] {
        if let Some(mut text) = text {
            if !more.is_empty() {
                text = format!("{text} {more}").trim_start().to_owned();
            }
            return LineView::new(kind, text);
        }
    }
    let explore = g.phase == Phase::Explore;
    if explore
        && g.walk.is_none()
        && let Some(i) = g.nearby()
    {
        let text = g.site_words(i);
        let key = g.keys.hint(Bind::Slot12);
        let (key, text) = match text.strip_prefix(&key) {
            Some(rest) if !key.is_empty() && rest.starts_with("  ") => (key, plain(rest)),
            _ => (String::new(), plain(&text)),
        };
        return LineView {
            key,
            act: Some(Action::Site(i)),
            ..LineView::new(Kind::Offer, text)
        };
    }
    if let Some(text) = opening(g) {
        return LineView::new(Kind::State, text);
    }
    let said = g.settings.objective && g.note.starts_with(g.campaign.objective());
    // The box above the bar already names the blow.
    let asked = g.phase == Phase::React && g.note.ends_with(ASKS);
    if g.note.is_empty() || said || asked {
        return LineView::default();
    }
    LineView::new(Kind::Note, plain(&g.note))
}

pub(in crate::gate) fn tip(g: &Gate, v: &LineView, id: Id) -> Option<Tip> {
    if id == PLAN && v.plan {
        return Some(Tip {
            title: "Combine actions".into(),
            rows: vec![Row::Text(
                "Several moves in one round, each with fewer dice.".into(),
            )],
            foot: g.keys.hint(Bind::PlanRound),
            ..Tip::default()
        });
    }
    let Some(Action::Site(i)) = v.act.filter(|_| id == ID) else {
        return None;
    };
    let s = g.sites.get(i)?;
    let away = crate::gate::distance(g.hero().at, s.at) / METRE;
    let mut rows = vec![Row::Text(format!("{away:.1} m away."))];
    if !g.action_free() {
        rows.push(Row::Reason(plain(&g.reason(Action::Site(i)))));
    }
    // Not every line prints the key, "Take broadsword" for one. The tooltip does.
    let key = g.keys.hint(Bind::Slot12);
    Some(Tip {
        title: s.name.into(),
        rows,
        foot: if key == "Click" {
            key
        } else {
            format!("Click or {key}")
        },
        ..Tip::default()
    })
}
pub(in crate::gate) fn touch(v: &LineView, _: &mut State, t: &Touch) -> Option<Does> {
    if t.kind != Hand::Click(1) {
        return None;
    }
    match t.id {
        ID => v.act,
        PLAN if v.plan => Some(Action::Open(Panel::Planner)),
        _ => None,
    }
    .map(Does::Act)
}
