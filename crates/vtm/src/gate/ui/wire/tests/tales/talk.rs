//! Talks with the real hand.
use super::*;
use crate::gate::{
    prague::{Room, dialogue::Talk},
    story::talk::tests::{commission, heart},
};

pub(super) const NEXT: Id = Id::Button(Button::Other(6902));
pub(super) const SKIP: Id = Id::Button(Button::Other(6903));
pub(super) const BACK: Id = Id::Button(Button::Other(6904));
pub(super) const SHUT: Id = Id::Button(Button::Other(6905));
const MENU: Id = Id::Button(Button::Other(6907));
pub(super) const SCENE: Id = Id::Button(Button::Other(6900));

pub(super) fn answer(n: u32) -> Id {
    Id::Row(List::Answers, n)
}
/// Anezka asks, as the story of the game holds it.
pub(super) fn asking(t: &mut Table) {
    ask(t, commission());
}
/// Christof holds the heart, and its price stands under the answer.
pub(super) fn tempted(t: &mut Table) {
    ask(t, heart());
}
fn ask(t: &mut Table, talk: Talk) {
    t.g.phase = Phase::Explore;
    t.g.campaign.journey.room = Room::Place(29);
    t.g.campaign.journey.story.chantry.done = true;
    t.g.campaign.journey.story.departure.ready = false;
    if let Some(v) = t.g.campaign.journey.vitae.as_mut() {
        (v.humanity, v.conscience) = (7, 3);
    }
    t.g.story.voices = Some(Default::default());
    t.g.story.talk = Some(talk);
    for _ in 0..2 {
        t.g.scene_tick(&t.h, 0, Some(Action::Advance));
    }
    assert!(said(t).waiting);
    t.frame();
    t.frame();
}
fn said(t: &Table) -> &Talk {
    t.g.story.talk.as_ref().expect("a talk goes on")
}
pub(super) fn talk(t: &Table) -> &crate::gate::ui::windows::parts::talk::State {
    &t.g.ui.screen.windows.talk
}
fn waiting_still(t: &Table) -> bool {
    said(t).waiting && said(t).text == "Will you stay with her"
}
fn said_it(t: &Table) -> bool {
    !said(t).waiting && said(t).text == "I stay"
}

#[test]
fn a_talk_stands_as_a_band_with_numbered_answers() {
    let mut t = table("world");
    asking(&mut t);
    assert!(there(&t, answer(0)) && there(&t, answer(1)));
    assert!(
        !there(&t, NEXT) && !there(&t, SKIP),
        "nothing passes the choice"
    );
    assert!(!there(&t, BACK), "nothing was said before");
    let board = talk(&t).test_board().expect("a board");
    assert_eq!(board.answers.len(), 2);
    // The second answer rolls dice: what it stakes is written under it, so no
    // tooltip has to cover the other answers.
    let high = |t: &Table, id| t.spot(id).rect[3];
    assert!(board.answers[1].risk.is_some());
    assert!(high(&t, answer(1)) > high(&t, answer(0)));
    t.rest(answer(1));
    assert!(!t.tip());
}
#[test]
fn new_answers_take_no_click_and_no_key_for_a_moment() {
    let mut t = table("world");
    asking(&mut t);
    t.over(answer(0));
    t.push(LEFT);
    t.key(Dik(2));
    assert!(waiting_still(&t), "too early");
    t.wait(450);
    t.push(LEFT);
    assert!(said_it(&t));
}
#[test]
fn a_click_on_an_answer_gives_it() {
    let mut t = table("world");
    asking(&mut t);
    t.wait(450);
    t.click(answer(1));
    assert_eq!(said(&t).text, "I leave");
}
#[test]
fn a_number_gives_its_answer_and_other_keys_give_none() {
    let mut t = table("world");
    asking(&mut t);
    t.wait(450);
    for key in [Dik::ESCAPE, Dik::SPACE, Dik::RETURN, Dik(4), Dik(10)] {
        t.key(key);
        assert!(waiting_still(&t), "{key:?}");
    }
    t.key(Dik(2));
    assert!(said_it(&t));
}
#[test]
fn a_talk_in_the_middle_leads_to_the_menu_and_back() {
    let mut t = table("world");
    asking(&mut t);
    t.wait(450);
    t.click(MENU);
    t.wait(450);
    assert!(t.g.ui.windows.open(Win::Pause), "{}", t.g.note);
    // Neither a number nor Space answers behind the menu.
    t.key(Dik(2));
    t.wait(450);
    assert!(waiting_still(&t));
    t.key(Dik::ESCAPE);
    t.wait(450);
    assert!(!t.g.ui.windows.open(Win::Pause));
    assert!(waiting_still(&t));
    t.key(Dik(2));
    assert!(said_it(&t));
}
#[test]
fn a_talk_says_why_it_is_not_saved_and_can_be_left_by_loading() {
    use crate::gate::ui::settings::tests::{Folder, game};
    let folder = Folder::new();
    let mut t = table("world");
    // The game of a stage cannot be saved, this one can.
    let mut g = game(&folder.0);
    g.display.pixels = t.g.display.pixels;
    g.hud.new_screen = true;
    t.g = g;
    t.g.ui.wire.probe = None;
    t.frame();
    t.frame();
    t.key(Dik::F5);
    t.g.settle_saves();
    let quick = folder.0.join("quick.json");
    let before = std::fs::read(&quick).expect("a save before the talk");
    asking(&mut t);
    t.wait(450);
    t.key(Dik::F5);
    t.g.settle_saves();
    t.wait(100);
    assert!(talk(&t).test_refused(), "the band says why");
    assert_eq!(
        std::fs::read(&quick).unwrap(),
        before,
        "nothing half is kept"
    );
    t.wait(4100);
    assert!(!talk(&t).test_refused());
    assert!(waiting_still(&t));
    let away = folder.0.join("away.json");
    std::fs::rename(&quick, &away).unwrap();
    t.key(Dik::F9);
    assert!(t.g.reload.is_none() && talk(&t).test_refused());
    assert!(waiting_still(&t), "no quicksave, the talk goes on");
    std::fs::rename(&away, &quick).unwrap();
    t.key(Dik::F9);
    assert!(t.g.reload.is_some(), "loading ends the talk: {}", t.g.note);
}
#[test]
fn a_click_beside_the_answers_gives_none() {
    let mut t = table("world");
    asking(&mut t);
    t.wait(450);
    t.click(SCENE);
    assert!(waiting_still(&t));
}
#[test]
fn space_next_and_a_click_on_the_scene_go_on() {
    for how in 0..3 {
        let mut t = table("world");
        asking(&mut t);
        t.wait(450);
        t.key(Dik(2));
        t.wait(100);
        assert!(there(&t, NEXT) && there(&t, SKIP), "buttons of a line");
        let go_on = |t: &mut Table| {
            match how {
                0 => t.key(Dik::SPACE),
                1 => t.click(NEXT),
                _ => t.click(SCENE),
            }
            t.wait(100);
        };
        // The second half of a hasty double click does not skip the reply.
        go_on(&mut t);
        assert!(said_it(&t), "way {how}");
        t.wait(400);
        go_on(&mut t);
        assert_eq!(said(&t).text, "Good", "way {how}");
    }
}
#[test]
fn escape_and_skip_end_a_talk_that_waits_for_nothing() {
    for button in [false, true] {
        let mut t = table("world");
        asking(&mut t);
        t.wait(450);
        t.key(Dik(2));
        t.wait(100);
        if button {
            t.click(SKIP);
        } else {
            t.key(Dik::ESCAPE);
        }
        t.wait(200);
        assert!(t.g.story.talk.is_none(), "the talk is over");
        assert!(!there(&t, SCENE) && talk(&t).test_board().is_none());
    }
}
#[test]
fn what_was_said_opens_by_wheel_key_and_button_and_closes_without_skipping() {
    let mut t = table("world");
    asking(&mut t);
    t.wait(450);
    t.key(Dik(2));
    t.wait(100);
    assert!(there(&t, BACK));
    // The wheel.
    t.over(SCENE);
    t.wheel(1.);
    t.wait(100);
    assert!(talk(&t).test_back() && there(&t, SHUT));
    // Beside the lines; over them the wheel turns them.
    t.to([4., 4.]);
    t.frame();
    t.wheel(-1.);
    t.wait(100);
    assert!(!talk(&t).test_back());
    // A key, closed again by Escape, which skips nothing.
    t.key(Dik::PRIOR);
    t.wait(100);
    assert!(talk(&t).test_back());
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert!(!talk(&t).test_back());
    assert!(said_it(&t));
    // The button, closed by its cross.
    t.click(BACK);
    assert!(talk(&t).test_back());
    t.click(SHUT);
    assert!(!talk(&t).test_back());
    // Space closes it as well and does not go on.
    t.click(BACK);
    t.key(Dik::SPACE);
    t.wait(100);
    assert!(!talk(&t).test_back());
    assert!(said_it(&t));
}
#[test]
fn a_pause_of_the_scene_shows_only_the_way_past_it() {
    let mut t = table("world");
    asking(&mut t);
    if let Some(talk) = t.g.story.talk.as_mut() {
        (talk.delay, talk.waiting) = (true, false);
        talk.choices.clear();
        talk.timer = 60_000;
    }
    t.frame();
    t.frame();
    assert!(there(&t, SKIP));
    assert!(!there(&t, NEXT) && !there(&t, answer(0)));
}
/// The answers are given and somebody speaks under the picture of a film.
fn speaking(t: &mut Table, who: &str, text: &str) {
    if let Some(talk) = t.g.story.talk.as_mut() {
        (talk.delay, talk.waiting) = (false, false);
        talk.choices.clear();
        (talk.speaker, talk.text) = (who.to_owned(), text.to_owned());
        talk.timer = 60_000;
    }
}
fn seen(t: &Table) -> Option<(String, String)> {
    let (who, text, strength) = talk(t).test_film()?;
    assert!(!text.is_empty() && strength > 0., "no strip is ever empty");
    Some((who.to_owned(), text.to_owned()))
}
fn line(who: &str, text: &str) -> Option<(String, String)> {
    Some((who.to_owned(), text.to_owned()))
}
#[test]
fn a_spoken_line_rests_in_a_pause_and_what_is_called_out_follows_it() {
    let mut t = table("world");
    asking(&mut t);
    assert_eq!(seen(&t), None, "answers stand in the band");
    speaking(&mut t, "Anezka", "Stay with me.");
    t.frame();
    assert_eq!(
        seen(&t),
        line("Anezka", "Stay with me."),
        "in the first picture"
    );
    if let Some(talk) = t.g.story.talk.as_mut() {
        talk.delay = true;
    }
    t.frame();
    assert_eq!(seen(&t), line("Anezka", "Stay with me."));
    t.g.story
        .originals
        .test_say("Knight", "Make way! (shoves) Make way!");
    t.frame();
    assert_eq!(seen(&t), line("Knight", "Make way! Make way!"));
    assert!(there(&t, SKIP));
    speaking(&mut t, "Anezka", "Who are they?");
    t.frame();
    assert_eq!(
        seen(&t),
        line("Anezka", "Who are they?"),
        "the talk comes first"
    );
}
#[test]
fn a_scene_without_a_talk_shows_who_calls_out() {
    let mut t = table("world");
    t.g.story.originals.test_say("Residents", "Praise God!");
    t.frame();
    assert_eq!(seen(&t), None, "in the game it is a message");
    t.g.story.change_ms = 1000;
    t.frame();
    assert_eq!(seen(&t), line("Residents", "Praise God!"));
    t.g.story.originals.test_hush();
    t.frame();
    assert_eq!(seen(&t), line("Residents", "Praise God!"), "it rests");
    t.wait(800);
    assert_eq!(seen(&t), None, "and leaves");
    t.g.story.originals.test_say("Residents", "Praise God!");
    t.frame();
    assert_eq!(seen(&t), line("Residents", "Praise God!"));
    t.g.story.change_ms = 0;
    t.frame();
    assert_eq!(seen(&t), None, "it ends with the scene");
}
#[test]
fn the_last_line_goes_in_the_picture_in_which_a_shop_opens() {
    let mut t = table("world");
    asking(&mut t);
    speaking(&mut t, "Hank", "I've seen worse in my day.");
    t.frame();
    assert!(seen(&t).is_some());
    // The talk ends inside a tick, when the windows have already looked at it.
    t.g.story.talk = None;
    t.g.story.shop = Some(crate::gate::prague::Visit::Smith);
    t.see();
    assert_eq!(seen(&t), None);
}
#[test]
fn a_journal_over_a_talk_lets_no_key_answer_it() {
    let mut t = table("world");
    t.key(Dik::J);
    t.wait(450);
    // Somebody speaks while the journal is open.
    asking(&mut t);
    t.wait(450);
    assert_eq!(open_on(&t), Some(GOALS), "it stays open");
    for key in [Dik(2), Dik::SPACE, Dik::RETURN] {
        t.key(key);
        t.wait(100);
        assert!(waiting_still(&t), "{key:?}");
    }
    t.key(Dik::ESCAPE);
    t.wait(450);
    assert_eq!(open_on(&t), None, "Escape closes the journal first");
    assert!(waiting_still(&t));
    t.key(Dik(2));
    assert!(said_it(&t));
}
