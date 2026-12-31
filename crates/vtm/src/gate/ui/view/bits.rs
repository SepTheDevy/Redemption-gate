//! Small data that several parts of the main screen share: health, a lasting
//! effect, a button.
use super::super::super::{Action, Adjust, Gate, HERO, Lasts, Panel, Phase, Unit, badges::Effect};
use super::super::{
    menu::{Does, Line},
    screen::place::Part,
    spot::Id,
    tip::{Row, Tip, Tone},
    world::Target,
};

/// How bad it is, so that no drawing has to work it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// From 60 of 100 on.
    #[default]
    Good,
    /// From 30 of 100 on.
    Worn,
    Low,
}
impl Level {
    pub fn of(left: u8, most: u8) -> Self {
        let (left, most) = (u32::from(left) * 10, u32::from(most.max(1)));
        match left {
            n if n >= most * 6 => Self::Good,
            n if n >= most * 3 => Self::Worn,
            _ => Self::Low,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Life {
    pub left: u8,
    pub most: u8,
    pub level: Level,
    /// `11 / 14`.
    pub text: String,
    /// `Hurt, -1 die`.
    pub word: String,
}
impl Life {
    pub fn of(u: &Unit) -> Self {
        let (most, lost) = (u.f.health(), u.f.wounds);
        let left = most.saturating_sub(lost);
        let word = match u.f.penalty() {
            0 => u.f.wound().to_owned(),
            1 => format!("{}, -1 die", u.f.wound()),
            n => format!("{}, -{n} dice", u.f.wound()),
        };
        Self {
            left,
            most,
            level: Level::of(left, most),
            text: format!("{left} / {most}"),
            word,
        }
    }
    /// The share that is gone, for the veil over a head.
    pub fn lost(&self) -> f32 {
        1. - f32::from(self.left) / f32::from(self.most.max(1))
    }
}

/// A small square with a lasting effect. The last of a full row counts the
/// others and names them.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: Id,
    /// Empty for the one that only counts.
    pub icon: &'static str,
    /// `+3`, or the rank.
    pub text: String,
    /// Bright. The others are abilities that wait or always work.
    pub active: bool,
    /// Something is missing: the picture gets a break.
    pub broken: bool,
    /// Points on the lower edge, one for every round.
    pub lasts: Lasts,
    pub tip: Tip,
}
impl Mark {
    fn of(id: Id, e: Effect) -> Self {
        Self {
            id,
            icon: e.icon,
            text: match e.rank {
                0 => String::new(),
                n => n.to_string(),
            },
            active: e.active,
            broken: false,
            lasts: e.lasts,
            tip: Tip {
                icon: Some(e.icon),
                title: e.label,
                kind: e.state.into(),
                rows: vec![Row::Text(e.text)],
                foot: e.lasts.words().unwrap_or_default(),
                ..Tip::default()
            },
        }
    }
    /// At most `room` squares for one fighter. `id` numbers them.
    pub fn row(g: &Gate, i: usize, room: usize, id: impl Fn(usize) -> Id) -> Vec<Self> {
        Self::fold(g.effects(i), room, id)
    }
    pub(super) fn fold(all: Vec<Effect>, room: usize, id: impl Fn(usize) -> Id) -> Vec<Self> {
        let shown = if all.len() > room {
            room.saturating_sub(1)
        } else {
            all.len()
        };
        let mut rest = all.into_iter();
        let mut marks: Vec<_> = rest
            .by_ref()
            .take(shown)
            .enumerate()
            .map(|(n, e)| Self::of(id(n), e))
            .collect();
        let rows: Vec<_> = rest
            .map(|e| Row::Text(format!("{}: {}", e.label, e.lasts.after(&e.text))))
            .collect();
        if !rows.is_empty() && room > 0 {
            marks.push(Self {
                id: id(shown),
                icon: "",
                text: format!("+{}", rows.len()),
                active: false,
                broken: false,
                lasts: Lasts::Unsaid,
                tip: Tip {
                    title: "More effects".into(),
                    rows,
                    ..Tip::default()
                },
            });
        }
        marks
    }
}

/// A button or a small place that can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct Knob {
    pub id: Id,
    pub text: String,
    /// As printed on the key.
    pub key: String,
    /// Pressed in, or lit.
    pub on: bool,
    /// Why it cannot be pressed.
    pub off: Option<String>,
    pub does: Option<Does>,
    pub tip: Tip,
}
impl Knob {
    pub fn new(id: Id, text: &str, does: Does) -> Self {
        Self {
            id,
            text: text.into(),
            key: String::new(),
            on: false,
            off: None,
            does: Some(does),
            tip: Tip {
                title: text.into(),
                ..Tip::default()
            },
        }
    }
    /// The key stands in the tooltip and is kept for the button itself.
    pub fn key(mut self, key: String) -> Self {
        self.tip.kind.clone_from(&key);
        self.key = key;
        self
    }
    pub fn say(mut self, text: impl Into<String>) -> Self {
        self.tip.rows.push(Row::Text(text.into()));
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn off(mut self, why: Option<String>) -> Self {
        if let Some(why) = &why {
            self.tip.rows.push(Row::Reason(why.clone()));
        }
        self.off = why;
        self
    }
}

/// What a click on one of these does. Nothing while it is off.
pub fn press<'a>(id: Id, all: impl IntoIterator<Item = &'a Knob>) -> Option<Does> {
    let k = all.into_iter().find(|k| k.id == id)?;
    k.does.filter(|_| k.off.is_none())
}

/// A tooltip that names somebody.
pub fn who(name: String, tone: Tone, kind: &str) -> Tip {
    Tip {
        title: name,
        tone,
        kind: kind.into(),
        ..Tip::default()
    }
}
/// A menu row that stays in its place with its reason.
pub fn line(text: &str, does: Does, off: Option<String>) -> Line {
    let l = Line::new(text, does);
    match off {
        Some(why) => l.off(&why),
        None => l,
    }
}

/// What the right button offers on empty ground of a part.
pub fn ground(g: &Gate, part: Part) -> Vec<Line> {
    let mut rows = vec![
        Line::new(
            "Hide this part",
            Does::Act(Action::Adjust(Adjust::Part(part))),
        ),
        Line::new(
            "Swap portrait and End turn",
            Does::Act(Action::Adjust(Adjust::Swap)),
        ),
        Line::new(
            "Interface settings",
            Does::Act(Action::Open(Panel::HudSize)),
        ),
        Line::new("Game menu", Does::Act(Action::Open(Panel::Menu))),
    ];
    rows[0].gap = true;
    rows[0].does = rows[0].does.filter(|_| g.settings.screen.shows(part));
    rows
}

/// The spot of a fighter that is not a card.
pub fn actor(u: &Unit) -> Id {
    Id::Actor(u.id as u32)
}
/// The torch bearer and the raised dead have no place among the fighters.
pub const TORCH: Id = Id::Actor(u32::MAX);
pub const SERVANTS: Id = Id::Actor(u32::MAX - 1);

/// Who is meant by a spot: the same one for the card, the tile and the figure.
pub fn fighter(g: &Gate, id: Id) -> Option<usize> {
    match id {
        Id::Face(p) => g.campaign.party.index(p),
        Id::Act(Action::Target(i)) => Some(i),
        Id::Actor(_) => g.units.iter().position(|u| actor(u) == id && !u.unseen()),
        _ => super::party::whose(g, id).and_then(|p| g.campaign.party.index(p)),
    }
}
/// Who is under the pointer: over a card or a tile that one, else the figure
/// in the world. A foe chosen by key goes before both until the mouse moves.
pub fn pointed(g: &Gate, hot: Option<Id>) -> Option<usize> {
    let world = || match g.hud.world.aim.as_ref()?.on {
        Target::Foe(i) | Target::Friend(i) => g.units.get(i).filter(|u| !u.unseen()).map(|_| i),
        _ => None,
    };
    let under = || hot.and_then(|id| fighter(g, id)).or_else(world);
    g.by_key().or_else(under)
}
/// A move waits for its target, so a click on somebody means that person.
pub fn armed(g: &Gate) -> bool {
    matches!(g.panel, Panel::Targeting(..))
}

/// What the right button offers on a foe, wherever it is shown. The rows are
/// those of the foe in the world. In a fight the last one lets the turn wait.
/// The camera goes to the foe, so no second row has to mark the place.
pub fn foe_menu(g: &Gate, i: usize) -> Vec<Line> {
    use Action::{Mark, WaitFor};
    let ours = |l: &&Line| matches!(l.does, Some(Does::Act(WaitFor(_) | Mark(_))));
    let mut rows: Vec<_> = (g.menu_of(i).iter())
        .filter(|l| !ours(l))
        .cloned()
        .collect();
    rows.push(Line::new("Show on screen", Does::Act(Action::Centre(i))));
    rows.extend(delay(g, i));
    rows
}
/// The row that lets the own turn wait, only in a fight.
pub fn delay(g: &Gate, i: usize) -> Option<Line> {
    (g.phase != Phase::Explore && i != HERO).then(|| {
        let does = Does::Act(Action::WaitFor(i));
        let why = g.delay_block(i).map(|w| g.brief(&w));
        let mut l = line("Delay until after this one", does, why);
        l.gap = true;
        l
    })
}
