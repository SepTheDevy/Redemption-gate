//! The round portrait at the end of the group: who acts, health, blood, states.
use super::{super::*, State, line::plain};
use crate::gate::{
    Action, Bind, Gate, HERO, Lasts, Panel, party::Person, portrait::Face, vitae::Power,
};
use gesture::{Kind, Touch};
use menu::{Does, Line};
use spot::{Button, Id};
use tip::{Row, Tip, Tone};

pub const ID: Id = Id::Button(Button::Other(1000));
/// So many states stand above the head. The last place counts the others.
pub const MARKS: usize = 5;
pub const fn mark(n: usize) -> Id {
    Id::Button(Button::Other(1001 + n as u16))
}

/// The powers that turn blood into something for the body, in this order.
const SPEND: [Power; 5] = [
    Power::Mend,
    Power::Strength,
    Power::Potence,
    Power::Celerity,
    Power::Fortitude,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    pub now: u8,
    pub most: u8,
    /// No more than one turn could spend.
    pub low: bool,
}
/// Something that works on the person now.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub icon: &'static str,
    pub title: String,
    pub text: String,
    /// Works now. Otherwise it only waits.
    pub live: bool,
    /// The rank or the amount, or nothing to count.
    pub rank: u8,
    pub lasts: Lasts,
}
impl Mark {
    /// What it does and how long, where there is a single line for both.
    fn line(&self) -> String {
        self.lasts.after(&self.text)
    }
}
#[derive(Clone, PartialEq, Default)]
pub struct PortraitView {
    /// Nobody is there if this is empty.
    pub face: Option<Face>,
    pub who: Option<Person>,
    pub name: &'static str,
    /// Clan and generation.
    pub kin: &'static str,
    pub health: u8,
    pub most: u8,
    /// The name of the wound level, empty when unhurt.
    pub wound: &'static str,
    /// Dice lost by wounds.
    pub penalty: u8,
    pub blood: Option<Tube>,
    pub marks: Vec<Mark>,
    pub key: String,
}
impl std::fmt::Debug for PortraitView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {:?}", self.name, self.count(), self.marks)
    }
}
impl PortraitView {
    /// How much of the face the wounds cover, from below.
    pub fn veil(&self) -> f32 {
        1. - f32::from(self.health) / f32::from(self.most.max(1))
    }
    pub fn count(&self) -> String {
        format!("{} / {}", self.health, self.most)
    }
}

pub(in crate::gate) fn view(g: &Gate, _: &State) -> PortraitView {
    let Some(u) = g.units.first() else {
        return PortraitView::default();
    };
    let most = u.f.health();
    let mut marks: Vec<Mark> = (g.buffs(HERO).into_iter())
        .map(|b| Mark {
            icon: b.icon,
            title: b.label(),
            text: plain(&g.badge_words(HERO, b)),
            live: b.state_text() != "Inactive",
            rank: b.rank,
            lasts: b.lasts,
        })
        .collect();
    if g.campaign.infected {
        marks.insert(
            0,
            Mark {
                icon: "AtrophyIcon",
                title: "Fever".into(),
                text: "An antidote cures it.".into(),
                live: true,
                rank: 0,
                lasts: Lasts::Unsaid,
            },
        );
    }
    PortraitView {
        face: Some(u.portrait()),
        who: u.person,
        name: u.name(),
        kin: g.campaign.identity(),
        health: most.saturating_sub(u.f.wounds),
        most,
        wound: if u.f.wounds > 0 { u.f.wound() } else { "" },
        penalty: u.f.penalty(),
        blood: g.campaign.vitae().map(|v| Tube {
            now: v.pool,
            most: v.limits().0,
            low: v.pool <= v.limits().1 || g.famished(HERO),
        }),
        marks,
        key: g.keys.hint(Bind::Sheet),
    }
}

pub(in crate::gate) fn tip(g: &Gate, v: &PortraitView, id: Id) -> Option<Tip> {
    if let Some(n) = (0..MARKS).find(|&n| mark(n) == id) {
        return state(v, n);
    }
    if id != ID || v.face.is_none() {
        return None;
    }
    let mut rows = vec![Row::Big(v.count(), String::new(), "health".into())];
    if !v.wound.is_empty() {
        rows.push(Row::Text(if v.penalty > 0 {
            format!("{}. {} fewer dice.", v.wound, v.penalty)
        } else {
            format!("{}.", v.wound)
        }));
    }
    if let (Some(b), Some(s)) = (v.blood, g.campaign.vitae()) {
        rows.push(Row::Big(
            format!("{} / {}", b.now, b.most),
            String::new(),
            "blood".into(),
        ));
        rows.push(Row::Text(format!(
            "{} of {} left to spend this turn.",
            s.allowance(),
            s.limits().1
        )));
    }
    if !v.marks.is_empty() {
        rows.push(Row::Rule);
        rows.extend(v.marks.iter().map(|m| {
            let wait = if m.live { "" } else { " (waits)" };
            Row::Compare {
                label: format!("{}{wait}", m.title),
                now: String::new(),
                then: m.line(),
                better: None,
            }
        }));
    }
    Some(Tip {
        title: v.name.into(),
        tone: Tone::Friend,
        kind: plain(&v.kin.replace(" / ", ", ").replace("   ", " ")),
        rows,
        foot: "Click: character. Right-click: spend blood.".into(),
        ..Tip::default()
    })
}

/// One state, or all that have no place of their own.
fn state(v: &PortraitView, n: usize) -> Option<Tip> {
    let rest = v.marks.get(n..)?;
    if n + 1 == MARKS && rest.len() > 1 {
        return Some(Tip {
            title: format!("{} more", rest.len()),
            rows: (rest.iter())
                .map(|m| Row::Text(format!("{}: {}", m.title, m.line())))
                .collect(),
            ..Tip::default()
        });
    }
    let m = rest.first()?;
    let mut rows = vec![Row::Text(m.text.clone())];
    if !m.live {
        rows.push(Row::Reason("It waits.".into()));
    }
    Some(Tip {
        icon: Some(m.icon),
        title: m.title.clone(),
        rows,
        foot: m.lasts.words().unwrap_or_default(),
        ..Tip::default()
    })
}

/// Spending blood, the character and the bag.
pub(in crate::gate) fn menu(g: &Gate, v: &PortraitView, id: Id) -> Option<(String, Vec<Line>)> {
    if id != ID || v.face.is_none() {
        return None;
    }
    let mut rows = vec![];
    if v.blood.is_some() {
        rows.extend(SPEND.map(|p| {
            let mut l = Line::new(p.label(), Does::Act(Action::Blood(p)));
            l.icon = Some(p.icon());
            l.off = g.blood_reason(p).map(plain);
            l
        }));
    }
    let open = |text, panel, bind| {
        let mut l = Line::new(text, Does::Act(Action::Open(panel)));
        l.key = g.keys.hint(bind);
        l
    };
    let mut first = open("Character", Panel::Sheet, Bind::Sheet);
    (first.gap, first.strong) = (!rows.is_empty(), true);
    rows.push(first);
    rows.push(open("Bag", Panel::Inventory, Bind::Inventory));
    Some((v.name.into(), rows))
}

pub(in crate::gate) fn touch(v: &PortraitView, _: &mut State, t: &Touch) -> Option<Does> {
    (t.id == ID && t.kind == Kind::Click(1) && v.face.is_some())
        .then_some(Does::Act(Action::Open(Panel::Sheet)))
}
