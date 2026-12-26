//! The goal below the small map.
use super::super::super::{Action, Gate, Panel, Phase, keys::Bind};
use super::super::{
    flow::Order,
    gesture::{Kind, Touch},
    menu::{Does, Line},
    screen::place::Part,
    spot::{Button, Id},
    tip::{Row, Tip},
    window::Win,
};
use super::bits::{self, Knob, line};

const FIRST: u16 = 3200;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The sentence. A click opens the journal, or the results.
    pub goal: Knob,
    /// Walks there. Not in a fight.
    pub go: Option<Knob>,
    /// The mine is finished: the line offers its results.
    pub done: bool,
    pub menu: Vec<Line>,
}
impl View {
    pub(super) fn knobs(&self) -> impl Iterator<Item = &Knob> {
        [Some(&self.goal), self.go.as_ref()].into_iter().flatten()
    }
    pub fn tip(&self, id: Id) -> Option<&Tip> {
        self.knobs().find(|k| k.id == id).map(|k| &k.tip)
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        (id == self.goal.id).then(|| ("Goal".into(), self.menu.clone()))
    }
}

/// The left button and the key that does the same, for one line of a tip.
pub(super) fn click_or(key: &str) -> String {
    if key.is_empty() {
        "Click".into()
    } else {
        format!("Click, {key}")
    }
}

pub fn view(g: &Gate) -> View {
    let c = &g.campaign;
    let done = c.mine_results();
    let explore = g.phase == Phase::Explore;
    let target = g.objective_target();
    let results = done && target.is_none();
    let journal = Does::Order(Order::Toggle(Win::Journal, 0));
    let (text, does) = if results {
        ("Results", Does::Act(Action::Route))
    } else {
        (c.objective(), journal)
    };
    let mut goal = Knob::new(Id::Button(Button::Other(FIRST)), text, does);
    goal.tip = Tip {
        title: if done {
            "Expedition complete"
        } else {
            "Current goal"
        }
        .into(),
        rows: vec![
            Row::Text(format!("{}, {}", c.title(), c.progress_label())),
            Row::Key(
                click_or(&if results {
                    String::new()
                } else {
                    g.keys.name(Bind::Journal)
                }),
                if results {
                    "Review the expedition"
                } else {
                    "Open the journal"
                }
                .into(),
            ),
        ],
        ..Tip::default()
    };
    if results {
        goal = goal.off((!g.usable(Action::Route)).then(|| g.reason(Action::Route)));
    }
    let go = (explore && !results).then(|| {
        let mut k = Knob::new(
            Id::Button(Button::Other(FIRST + 1)),
            "Go there",
            Does::Act(Action::Route),
        );
        if let Some((_, _, label)) = target {
            k.tip.title = label.into();
        }
        let says: &[&str] = match target {
            Some((_, _, "Crypt chest")) => &[
                "The chest holds a blessed sword.",
                "Take it, then equip it from the bag.",
            ],
            Some(_) => &[
                "Walk toward the gold ring on the map.",
                "Foes can interrupt you. Right-click to stop.",
            ],
            None => &[],
        };
        let k = says
            .iter()
            .fold(k.key(g.keys.name(Bind::Route)), |k, s| k.say(*s));
        // Nothing to walk to is the reason itself.
        k.off(if target.is_none() {
            Some("Check the map for another passage.".into())
        } else {
            (!g.usable(Action::Route)).then(|| g.reason(Action::Route))
        })
    });
    let mut menu = Vec::new();
    if let Some(k) = &go {
        menu.push(line("Go there", Does::Act(Action::Route), k.off.clone()));
    }
    menu.push(line("Open the journal", journal, None));
    menu.push(line(
        "Open the map",
        Does::Act(Action::Open(Panel::Map)),
        None,
    ));
    menu.extend(bits::ground(g, Part::Goal));
    View {
        goal,
        go,
        done,
        menu,
    }
}

/// What a hand on this part does.
pub fn touch(v: &View, t: &Touch) -> Option<Does> {
    match t.kind {
        Kind::Click(1) => bits::press(t.id, v.knobs()),
        _ => None,
    }
}
