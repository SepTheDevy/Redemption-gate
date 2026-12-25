//! The short word over the world: whose turn it is, the round, what was saved.
//! What is in the way is not said here but in the line above the bar.
use super::super::super::{Gate, Phase};
use super::super::{
    ease::{self, BANNER},
    gesture::Ms,
};

/// So long a word stands there.
const STAYS: Ms = 1600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    pub title: String,
    pub under: String,
    /// Something that happened, not a turn: drawn smaller.
    pub small: bool,
}
/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    word: Word,
    since: Option<Ms>,
    /// What was known in the last picture: the round, whose own turn it is and
    /// the last message.
    round: u32,
    turn: Option<(u32, usize)>,
    note: String,
    awake: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View<'a> {
    pub word: &'a Word,
    /// Its strength, 0 to 1.
    pub by: f32,
}

/// Looks for something new. Called before every picture, costs nothing when
/// all is as it was.
pub fn refresh(g: &Gate, s: &mut State, now: Ms) {
    let fight = !matches!(g.phase, Phase::Explore | Phase::Defeat);
    let turn = (g.phase == Phase::Player).then(|| (g.round, g.current()));
    let round = if fight { g.round } else { 0 };
    let mut new = None;
    // A refusal is never in the history, only what really happened.
    if g.note != s.note {
        s.note.clone_from(&g.note);
        if g.history.first() == Some(&g.note) && !g.note.is_empty() {
            new = Some(Word {
                title: g.note.clone(),
                small: true,
                ..Word::default()
            });
        }
    }
    let own = turn.is_some() && turn != s.turn;
    if own || round != s.round && round > 0 {
        let number = format!("Round {round}");
        new = Some(if own {
            Word {
                title: "Your turn".into(),
                under: number,
                small: false,
            }
        } else {
            Word {
                title: number,
                ..Word::default()
            }
        });
    }
    // Between two own turns another phase is seen, the same turn counts once.
    (s.round, s.turn) = (round, turn.or(s.turn.filter(|_| fight)));
    // The first picture after a start or a load has nothing to tell.
    if let Some(w) = new.filter(|_| std::mem::replace(&mut s.awake, true)) {
        (s.word, s.since) = (w, Some(now));
    }
    s.awake = true;
}
pub fn view(s: &State, now: Ms, less: bool) -> Option<View<'_>> {
    let since = s.since?;
    let age = now.saturating_sub(since);
    if age > STAYS + BANNER {
        return None;
    }
    let span = if less { 0 } else { BANNER };
    let by = if age > STAYS {
        1. - ease::part(since + STAYS, now, span)
    } else {
        ease::part(since, now, span)
    };
    (by > 0.).then_some(View { word: &s.word, by })
}
