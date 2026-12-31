use super::super::super::{
    prague::{Room, dialogue::Talk},
    ui::check::stage::{Fill, scene},
};
use super::*;
use std::collections::BTreeMap;
use vtm_formats::{conv::Event, voice::VoiceTables};

/// Every answer of a talk can be reached by a key and leads to an end, also
/// where a talk goes in circles. The risk shown beside an answer is the one the
/// rules take at the end. Returns how many answers were tried.
pub(in crate::gate) fn walk(talk: &Talk, table: &VoiceTables) -> usize {
    // The opening is the first way, each answer in its place is another one.
    let mut ways = BTreeMap::from([((String::new(), vec![], 0, None), 0)]);
    let mut open = vec![(0, talk.clone(), Action::Skip, None)];
    let mut after: Vec<Vec<usize>> = vec![vec![]];
    let mut ends = vec![false];
    while let Some((way, mut t, mut command, risk)) = open.pop() {
        assert!(ways.len() < 3000, "{:?} has too many ways", t.cue);
        let mut lines = 0;
        loop {
            if t.next(table, command).is_none() {
                assert_eq!(sin(t.cue, &t.branch, t.result), risk, "{:?}", t.cue);
                ends[way] = true;
                break;
            }
            if t.waiting {
                assert_eq!(t.choices.len(), t.pages.offers.len());
                assert!((1..=9).contains(&t.choices.len()), "{:?}", t.cue);
                for (i, text) in t.choices.iter().enumerate() {
                    assert!(!text.trim().is_empty(), "{:?} {i}", t.cue);
                    let o = &t.pages.offers[i];
                    let key = (o.key.clone(), t.branch.clone(), t.result, risk);
                    let risk = sin(t.cue, &o.branch, o.result);
                    let next = *ways.entry(key).or_insert_with(|| {
                        after.push(vec![]);
                        ends.push(false);
                        open.push((ends.len() - 1, t.clone(), Action::Answer(i), risk));
                        ends.len() - 1
                    });
                    after[way].push(next);
                }
                break;
            }
            command = Action::Skip;
            lines += 1;
            assert!(lines < 1000, "{:?} never stops", t.cue);
        }
    }
    // Walk back from the ends.
    while let Some(way) =
        (0..ends.len()).find(|&w| !ends[w] && after[w].iter().any(|&next| ends[next]))
    {
        ends[way] = true;
    }
    assert!(ends.iter().all(|&e| e), "{:?} has a dead end", talk.cue);
    ends.len() - 1
}

fn line(key: &str) -> Node {
    Node::Line {
        key: key.into(),
        speaker: b"Wilhem".to_vec(),
        flags: 0,
        extra_ms: 0,
    }
}
fn go(key: &str, name: &str, target: Option<usize>) -> Node {
    Node::AnswerGoto {
        key: key.into(),
        target_name: name.into(),
        target,
        flags: 0,
        extra_ms: 0,
    }
}
fn event(name: &str, nodes: Vec<Node>) -> Event {
    Event {
        name: name.into(),
        nodes,
    }
}
/// Anezka waits. One answer leaves her in danger.
pub(in crate::gate) fn commission() -> Talk {
    Talk::scripted(
        Cue::Commission,
        vec![
            event(
                "ev_0",
                vec![
                    line("Will you stay with her"),
                    go("I stay", "ev_stay", Some(1)),
                    go("I leave", "EV_DENY", Some(2)),
                ],
            ),
            event("ev_stay", vec![line("Good")]),
            event("ev_deny", vec![line("So be it")]),
        ],
    )
}
/// The heart in the hand. One answer drains it.
pub(in crate::gate) fn heart() -> Talk {
    Talk::scripted(
        Cue::HeartChoice,
        vec![
            event(
                "ev_0",
                vec![
                    line("What will you do with the heart"),
                    go("Drink from it.", "ev_1", Some(1)),
                    go("Keep it safe.", "ev_2", Some(2)),
                ],
            ),
            event("ev_1", vec![line("So be it")]),
            event("ev_2", vec![line("Good")]),
        ],
    )
}
/// The talk as the game holds it, at its answers.
fn asked() -> (Gate, Handle) {
    let (mut g, h) = scene(Fill::Plain);
    g.phase = Phase::Explore;
    g.campaign.journey.room = Room::Place(29);
    g.campaign.journey.story.chantry.done = true;
    g.campaign.journey.story.departure.ready = false;
    let v = g.campaign.journey.vitae.as_mut().unwrap();
    (v.humanity, v.conscience) = (7, 3);
    g.story.voices = Some(VoiceTables::default());
    g.story.talk = Some(commission());
    g.scene_tick(&h, 0, Some(Action::Advance));
    g.scene_tick(&h, 0, Some(Action::Advance));
    assert!(g.story.talk.as_ref().unwrap().waiting);
    (g, h)
}

#[test]
fn story_talk_every_way_through_ends() {
    assert_eq!(walk(&commission(), &VoiceTables::default()), 2);
}
#[test]
fn story_talk_the_earlier_lines_do_not_grow_for_ever() {
    let again = Node::Jump {
        target_name: b"ev_0".to_vec(),
        target: Some(0),
    };
    let round = event("ev_0", vec![line("Again"), line("And again"), again]);
    let mut t = Talk::scripted(Cue::LastCry, vec![round]);
    let table = VoiceTables::default();
    for _ in 0..3 * LINES {
        assert!(t.next(&table, Action::Advance).is_some());
    }
    assert_eq!(t.pages.lines.len(), LINES);
}
#[test]
fn story_talk_new_answers_take_no_press_for_a_moment() {
    let (mut g, _h) = asked();
    assert_eq!(g.talk_press(Press::Digit(1), 5000), None);
    assert!(!g.talk_board(5000).unwrap().open);
    for press in [Press::Digit(1), Press::Reply(0)] {
        assert_eq!(g.talk_press(press, 5399), None);
        assert_eq!(g.talk_press(press, 5400), Some(Action::Answer(0)));
    }
    assert!(g.talk_board(5400).unwrap().open);
    assert_eq!(g.talk_press(Press::Digit(2), 5400), Some(Action::Answer(1)));
    for press in [
        Press::Digit(0),
        Press::Digit(3),
        Press::Reply(2),
        Press::Next,
        Press::Escape,
    ] {
        assert_eq!(g.talk_press(press, 9000), None, "{press:?}");
    }
}
#[test]
fn story_talk_the_board_shows_lines_answers_and_the_group() {
    let (mut g, h) = asked();
    let b = g.talk_board(0).unwrap();
    assert_eq!(
        (b.speaker.as_str(), b.text.as_str()),
        ("Wilhem", "Will you stay with her")
    );
    assert!(b.earlier.is_empty() && !b.can_skip);
    let told: Vec<_> = b
        .answers
        .iter()
        .map(|a| (a.number, a.text.as_str(), a.said))
        .collect();
    assert_eq!(told, [(1, "I stay", false), (2, "I leave", false)]);
    assert_eq!(b.group.iter().filter(|s| s.answers).count(), 1);
    assert_eq!(b.group.len(), g.team());
    g.scene_tick(&h, 0, Some(Action::Answer(0)));
    let b = g.talk_board(10).unwrap();
    assert!(b.answers.is_empty() && b.can_skip && !b.open);
    assert_eq!(
        (b.speaker.as_str(), b.text.as_str()),
        ("Christof", "I stay")
    );
    assert_eq!(b.earlier.len(), 1);
    assert_eq!(g.talk_press(Press::Next, 10), Some(Action::Advance));
    assert_eq!(g.talk_press(Press::Escape, 10), Some(Action::Skip));
    assert_eq!(g.talk_press(Press::Digit(1), 10), None);
}
#[test]
fn story_talk_the_risk_is_the_roll_of_the_rules() {
    let (mut g, h) = asked();
    let b = g.talk_board(0).unwrap();
    assert_eq!(b.answers[0].risk, None);
    let risk = b.answers[1].risk.clone().unwrap();
    let roll = risk.roll.unwrap();
    assert_eq!((roll.dice, roll.difficulty), (3, 6));
    assert!(g.campaign.exploding);
    assert_eq!(roll.chance, odds::exploding_chance(3, 6));
    assert_eq!(
        (risk.skill, risk.told().as_str()),
        (
            "Conscience",
            "3 dice at 6. If it fails: Christof loses 1 Humanity."
        )
    );
    // Without the exploding tens the chance is a little smaller.
    g.campaign.exploding = false;
    let other = g.talk_board(0).unwrap().answers[1].risk.clone().unwrap();
    let other = other.roll.unwrap();
    assert_eq!(other.chance, odds::chance(3, 6));
    assert!(other.chance < roll.chance);
    g.campaign.exploding = true;
    // The rules roll the same dice when the talk is over.
    let before = g.feed.len();
    g.scene_tick(&h, 0, Some(Action::Answer(1)));
    g.scene_tick(&h, 0, Some(Action::Skip));
    assert!(g.story.talk.is_none() && g.talk_board(0).is_none());
    assert!(g.campaign.journey.story.departure.ready);
    let told = format!("{:?}", &g.feed[before..]);
    assert!(told.contains("Conscience 3"), "{told}");
    // A road without this stain has no roll and shows none.
    let (mut g, _h) = asked();
    g.campaign.journey.vitae.as_mut().unwrap().humanity = 6;
    assert_eq!(g.talk_board(0).unwrap().answers[1].risk, None);
}
/// The chance beside an answer against many rolls of the rule itself.
#[test]
fn story_talk_the_chance_is_the_one_of_the_rules() {
    use vtm_game::rpg::dark_ages::Roll;
    let mut seed = 7_u64;
    let mut die = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) % 10) as u8 + 1
    };
    for (dice, difficulty) in [(1, 6), (3, 6), (4, 8), (5, 10), (2, 2)] {
        for exploding in [false, true] {
            let all = 60_000;
            let won = (0..all)
                .filter(|_| {
                    let r = Roll::action(dice, difficulty, false, false, exploding, &mut die);
                    r.successes > 0
                })
                .count();
            let told = if exploding {
                odds::exploding_chance(dice, difficulty)
            } else {
                odds::chance(dice, difficulty)
            };
            let real = won as f32 / all as f32;
            assert!(
                (told - real).abs() < 0.008,
                "{dice} {difficulty} {exploding}: {told} {real}"
            );
        }
    }
}
/// A press that comes after the choice, while a scene plays on, gives no answer.
#[test]
fn story_talk_a_late_press_marks_no_answer() {
    let (mut g, h) = asked();
    g.story.talk.as_mut().unwrap().waiting = false;
    g.scene_tick(&h, 0, Some(Action::Answer(1)));
    assert!(!g.campaign.notes.has_said("i leave"));
}
#[test]
fn story_talk_an_answer_given_before_is_remembered_and_saved() {
    let (mut g, h) = asked();
    // Looking on or pressing Escape is no answer.
    g.scene_tick(&h, 0, Some(Action::Skip));
    g.scene_tick(&h, 0, Some(Action::Answer(7)));
    assert!(g.talk_board(0).unwrap().answers.iter().all(|a| !a.said));
    g.scene_tick(&h, 0, Some(Action::Answer(0)));
    let text = serde_json::to_string(&g.campaign).unwrap();
    // Saved and loaded in the middle: the talk begins again, whole.
    let (mut g, h) = asked();
    g.campaign = serde_json::from_str(&text).unwrap();
    let said: Vec<_> = g
        .talk_board(0)
        .unwrap()
        .answers
        .iter()
        .map(|a| a.said)
        .collect();
    assert_eq!(said, [true, false]);
    g.scene_tick(&h, 0, Some(Action::Answer(1)));
    assert!(!g.talk_board(0).unwrap().earlier.is_empty());
}
/// The deed counts once, however often the player goes on pressing.
#[test]
fn story_talk_the_end_comes_only_once() {
    let (mut g, h) = asked();
    g.campaign.journey.vitae.as_mut().unwrap().conscience = 1;
    g.scene_tick(&h, 0, Some(Action::Answer(1)));
    let mut ends = 0;
    for _ in 0..40 {
        let before = g.story.talk.is_some();
        g.scene_tick(&h, 0, Some(Action::Skip));
        ends += usize::from(before && g.story.talk.is_none());
        for i in [0, 1] {
            g.scene_tick(&h, 0, Some(Action::Answer(i)));
        }
        if ends == 1 {
            break;
        }
    }
    assert_eq!(ends, 1);
    let state = |g: &Gate| {
        let c = &g.campaign;
        let v = c.vitae().unwrap();
        (c.xp(), v.humanity, g.history.len(), g.feed.len())
    };
    let after = state(&g);
    for press in [Action::Answer(1), Action::Advance, Action::Skip] {
        (0..5).for_each(|_| g.scene_tick(&h, 0, Some(press)));
    }
    assert_eq!(state(&g), after);
    assert!(g.story.talk.is_none());
}
#[test]
fn story_talk_nothing_is_left_when_it_breaks_off() {
    let (mut g, _h) = asked();
    g.talk_board(0);
    // A death, a fight or a loaded game drops the talk itself.
    g.story.talk = None;
    assert_eq!(g.talk_board(1000), None);
    for press in [Press::Digit(1), Press::Next, Press::Escape, Press::Reply(0)] {
        assert_eq!(g.talk_press(press, 1000), None);
    }
    // The next talk starts with fresh answers and no earlier lines.
    let table = VoiceTables::default();
    let mut t = commission();
    t.next(&table, Action::Skip);
    g.story.talk = Some(t);
    let b = g.talk_board(1000).unwrap();
    assert!(!b.open && b.earlier.is_empty() && b.answers.len() == 2);
}

#[test]
fn notes_for_the_actor_are_not_shown() {
    for (raw, shown) in [
        (
            "In their place! (pause) Thou shalt",
            "In their place! Thou shalt",
        ),
        ("(smiling): It would seem so.", "It would seem so."),
        (
            "Nothing to hide (looks around). Go.",
            "Nothing to hide. Go.",
        ),
        ("Soon...(weeping) Oh Lily", "Soon... Oh Lily"),
        ("(sob)", "(sob)"),
        ("An open (bracket", "An open (bracket"),
    ] {
        assert_eq!(spoken(raw), shown);
    }
}
