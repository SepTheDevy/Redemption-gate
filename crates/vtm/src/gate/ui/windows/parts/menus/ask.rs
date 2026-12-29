//! The questions on leaving, in place of the old panels: a new game, the main
//! menu, the end of the program and the way out of a town.
use super::*;
use crate::gate::ui::ask::{Ask, Then};

const FIRST: u16 = 7850;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Question {
    New,
    Title,
    Quit,
    Leave,
}
impl Question {
    const ALL: [Self; 4] = [Self::New, Self::Title, Self::Quit, Self::Leave];
    fn panel(self) -> Panel {
        match self {
            Self::New => Panel::Confirm,
            Self::Title => Panel::ReturnToTitle,
            Self::Quit => Panel::Quit,
            Self::Leave => Panel::Departure,
        }
    }
    fn number(self) -> u16 {
        FIRST + self as u16
    }
}

#[derive(Default)]
pub(super) struct State {
    /// Asked for, not yet on the screen.
    pending: Option<Question>,
    /// The question on the screen.
    open: Option<Question>,
}

/// Takes over an old panel that only asks. False leaves it to the old screen.
pub(in crate::gate) fn asks(g: &mut Gate, old: Panel) -> bool {
    let Some(q) = Question::ALL.into_iter().find(|q| q.panel() == old) else {
        return false;
    };
    let was = (g.panel, g.hud.hidden);
    g.panel = if g.startup {
        Panel::Start
    } else {
        Panel::World
    };
    g.hud.hidden = false;
    if g.backdrop().is_none() {
        (g.panel, g.hud.hidden) = was;
        return false;
    }
    g.menu.back.clear();
    state(g).ask.pending = Some(q);
    true
}

/// The world stands still while such a question waits for its answer.
pub(in crate::gate) fn holds(g: &Gate) -> bool {
    let s = &g.ui.screen.windows.menus.ask;
    s.pending.is_some() || s.open.is_some()
}
pub(in crate::gate) fn question(g: &Gate) -> Option<Panel> {
    let open = g.ui.screen.windows.menus.ask.open?;
    (g.ui.ask.as_ref()?.then == Then::Game(open.number())).then(|| open.panel())
}

fn build(g: &Gate, q: Question) -> Ask {
    let then = Then::Game(q.number());
    // The autosave failed: the question says what is lost.
    let lost = g.menu.warned;
    let unwritten = "Your autosave could not be written.";
    let loses = "Leaving now loses your latest progress.";
    match q {
        Question::New => {
            let now = std::time::SystemTime::now();
            // Only the last game is kept. The one before it makes room.
            let older = g.desk.slots.get(crate::gate::resume::PREVIOUS);
            let keeps = older.map_or("Your other saves stay in place.".into(), |s| {
                format!("It replaces the one saved {}.", s.since(now))
            });
            let (text, about) = if g.unreadable {
                (
                    "Your autosave could not be read.",
                    "Starting over will replace it.",
                )
            } else {
                (
                    "Your autosave stays in the list as Previous game.",
                    keeps.as_str(),
                )
            };
            let failed = &g.hud.slot_message;
            let failed = &failed.replace("back up the expedition", "keep your last game");
            let about = if failed.starts_with("Could not keep") {
                failed.as_str()
            } else {
                about
            };
            Ask::confirm("Start a new game?", text, "Start new game", "Cancel", then)
                .about(about, None)
        }
        Question::Title | Question::Quit => {
            let (title, yes) = if q == Question::Title {
                ("Go to the main menu?", "Main menu")
            } else {
                ("Quit the game?", "Quit game")
            };
            let fight = super::super::saves::lost(g, std::time::SystemTime::now());
            let text = if lost {
                unwritten
            } else if g.startup {
                ""
            } else if g.phase == Phase::Explore {
                "Your progress is saved first."
            } else {
                &fight
            };
            let ask = Ask::confirm(title, text, yes, "Cancel", then);
            if lost { ask.about(loses, None) } else { ask }
        }
        Question::Leave => {
            let vienna = g.leaving_vienna();
            let (title, yes, no, about) = if vienna {
                (
                    "Leave Vienna?",
                    "Return to Prague",
                    "Stay in Vienna",
                    "Vienna’s shops and streets will close. Your Vienna save keeps this moment.",
                )
            } else {
                (
                    "Leave Prague?",
                    "Leave for Vienna",
                    "Stay in Prague",
                    "All four travel together. Prague shops close. A Departure save keeps this moment.",
                )
            };
            Ask::confirm(title, g.departure_warning(), yes, no, then).about(about, None)
        }
    }
}

/// Puts a waiting question on the screen and notices when one was put away.
pub(super) fn watch(g: &mut Gate) {
    if let Some(q) = state(g).ask.pending.take() {
        let ask = build(g, q);
        g.ui.question(ask);
        state(g).ask.open = Some(q);
    } else if let Some(q) = state(g).ask.open
        && g.ui
            .ask
            .as_ref()
            .is_none_or(|a| a.then != Then::Game(q.number()))
    {
        state(g).ask.open = None;
        g.menu.warned = false;
    }
}

pub(super) fn reply(g: &mut Gate, h: &Handle, n: u16, reply: &Reply) {
    let Some(q) = Question::ALL.into_iter().find(|q| q.number() == n) else {
        return;
    };
    state(g).ask.open = None;
    if *reply != Reply::Yes {
        g.menu.warned = false;
        return;
    }
    match q {
        Question::Quit => g.act(h, Action::Exit),
        Question::Title => g.act(h, Action::Title),
        Question::New => {
            g.panel = Panel::Confirm;
            let story = if g.menu.story {
                Action::Story
            } else {
                Action::New
            };
            g.act(h, story);
            if g.reload.is_some() {
                g.panel = Panel::Start;
            }
        }
        Question::Leave => {
            g.panel = Panel::Departure;
            g.act(h, Action::Depart);
            if g.panel == Panel::Departure {
                g.panel = Panel::World;
            }
        }
    }
}
