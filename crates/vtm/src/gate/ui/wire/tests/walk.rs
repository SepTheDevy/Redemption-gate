//! The company between two fights, with the real hand: who leads, who waits,
//! and that the camera stays where the player looks.
use super::*;
use crate::gate::{Campaign, Person, ui::carry::Verdict};

fn company() -> Table {
    // Wilhem has joined in the story as well, so this party can be saved.
    let mut t = Table::with("world", Fill::Plain, |g| {
        g.campaign = Campaign::with_wilhem();
    });
    assert_eq!((t.g.team(), t.g.order_block()), (2, None));
    t.g.note.clear();
    t
}

/// Start on clear ground, then drag up and left around the second member.
fn box_second(t: &mut Table) {
    t.g.formation_held = true;
    t.g.units[0].at = [0., -70., 0.];
    t.g.units[1].at = [0., 180., 0.];
    t.frame();
    let mut at = t.g.units[1].at;
    at[2] += t.g.units[1].kind.height() * 0.5;
    let (a, b) = t.g.hud.views.spot(at).unwrap();
    let scale = t.g.layout().scale;
    let (x, y) = (a * scale, b * scale);
    let start = (4..12)
        .map(|n| [x + 12. * n as f32, y + 60.])
        .find(|&at| t.at(at) == Id::World)
        .unwrap();
    t.to(start);
    t.input.inject(
        Injection::Key {
            dik: Dik::LCONTROL,
            down: true,
        },
        t.now,
    );
    t.button(LEFT, true);
    t.frame();
    assert!(t.g.hud.world.selection.is_some());
    assert!(t.g.walk.is_none());
    let end = [x - 55., y - 55.];
    t.to(end);
    t.frame();
    t.input.inject(
        Injection::Key {
            dik: Dik::LCONTROL,
            down: false,
        },
        t.now,
    );
}

#[test]
fn group_by_box_switches_to_a_scout_and_regroups() {
    let mut t = company();
    let (lead, scout) = (t.g.campaign.party.lead, second(&t));
    box_second(&mut t);
    assert_eq!(t.g.campaign.party.lead, lead);
    t.release();
    assert!(t.g.hud.world.selection.is_none());
    assert_eq!(t.g.campaign.party.lead, scout);
    assert!(t.g.campaign.party.waiting);
    assert!(t.g.snapshot().valid());
    assert_eq!(t.g.checkpoint.party.lead, scout);
    assert!(t.g.checkpoint.party.waiting);
    assert!(t.g.walk.is_none());
    t.click(Id::Button(Button::Group));
    assert!(!t.g.campaign.party.waiting && !waits(&t));
}

#[test]
fn drawing_a_box_can_be_cancelled_by_escape_right_click_or_focus_loss() {
    for stop in 0..3 {
        let mut t = company();
        let lead = t.g.campaign.party.lead;
        box_second(&mut t);
        match stop {
            0 => t.key(Dik::ESCAPE),
            1 => t.push(RIGHT),
            _ => {
                t.input.device(DeviceInput::FocusLost, t.now);
                t.frame();
            }
        }
        t.release();
        assert!(t.g.hud.world.selection.is_none());
        assert_eq!(t.g.campaign.party.lead, lead);
        assert!(!t.g.campaign.party.waiting && !waits(&t));
        assert!(t.g.walk.is_none());
    }
}

#[test]
fn group_by_box_keys_reach_the_game_without_changing_the_camera_link() {
    let mut t = company();
    let camera = t.g.hud.detached;
    t.chord(Dik::LCONTROL, Dik::G);
    assert_eq!(
        t.g.settings.taste.formation,
        crate::gate::party::Formation::Wedge
    );
    assert_eq!(t.g.hud.detached, camera);
    t.chord(Dik::LCONTROL, Dik::W);
    assert!(t.g.settings.taste.walking);
    assert!(t.g.walk.is_none());
    t.input.inject(
        Injection::Key {
            dik: Dik::W,
            down: true,
        },
        t.now,
    );
    t.frame();
    assert!(t.g.hud.world.steering.is_some());
    t.input.inject(
        Injection::Key {
            dik: Dik::W,
            down: false,
        },
        t.now,
    );
    t.frame();
    assert!(t.g.walk.is_none());
    t.chord(Dik::LCONTROL, Dik::W);
    assert!(!t.g.settings.taste.walking);
}
fn second(t: &Table) -> Person {
    t.g.campaign.party.others[0].person
}
fn waits(t: &Table) -> bool {
    t.g.campaign.party.others[0].waiting
}
/// The word at the pointer.
fn word(t: &Table) -> &str {
    match t.g.ui.carry.as_ref().and_then(|c| c.over.as_ref()) {
        Some((_, Verdict::Yes(w))) => w,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_portrait_leaves_the_group_and_joins_it_again() {
    let mut t = company();
    let (p, lead) = (second(&t), t.g.campaign.party.lead);
    let away = t.ground();
    t.carry(Id::Face(p), away);
    assert_eq!(word(&t), "Leave the group");
    t.release();
    assert!(waits(&t) && t.g.campaign.party.lead == lead);
    // Over a button it is the same as over the ground.
    let map = t.middle(Id::Button(Button::EndTurn));
    t.carry(Id::Face(p), map);
    assert_eq!(word(&t), "");
    t.release();
    assert!(waits(&t) && t.g.phase == Phase::Explore);
    let leader = t.middle(Id::Face(lead));
    t.carry(Id::Face(p), leader);
    assert_eq!(word(&t), "Join the group");
    t.release();
    assert!(!waits(&t));
    // Let go where it was taken nothing happens, and a click still picks.
    let own = t.middle(Id::Face(p));
    t.carry(Id::Face(p), [own[0] + 14., own[1]]);
    assert_eq!(word(&t), "");
    t.release();
    assert!(!waits(&t) && t.g.campaign.party.lead == lead);
    t.click(Id::Face(p));
    assert_eq!(t.g.campaign.party.lead, p);
}

#[test]
fn another_leader_never_moves_the_camera() {
    for figure in [false, true] {
        let mut t = company();
        let (p, at) = (second(&t), t.g.hero().at);
        let n = t.g.members().iter().position(|&m| m == p).unwrap();
        if figure {
            t.g.told(&t.h, Action::Focus(p));
        } else {
            t.key([Dik::F1, Dik::F2, Dik::F3, Dik::F4][n]);
        }
        assert_eq!(t.g.campaign.party.lead, p);
        assert_ne!(t.g.hero().at, at);
        assert_eq!(t.g.hud.anchor, Some(at), "figure {figure}");
        assert!(t.g.note.is_empty(), "{}", t.g.note);
    }
}

#[test]
fn a_member_has_one_menu_everywhere() {
    let mut t = company();
    let p = second(&t);
    let texts = |t: &Table| -> Vec<String> {
        let menu = t.g.ui.menu.as_ref().expect("a menu");
        menu.lines(0).iter().map(|l| l.text.clone()).collect()
    };
    t.menu(Id::Face(p));
    let card = texts(&t);
    assert_eq!(card[0], format!("Lead as {}", p.name()));
    assert_eq!(card[1], "Wait here");
    // Nothing is selected, so nothing can be given.
    assert!(!card.iter().any(|l| l.contains("selected")));
    t.key(Dik::ESCAPE);
    // The figure offers the same, only without showing where it stands.
    let on = crate::gate::ui::world::Target::Friend(1);
    let figure = t.g.menu_for(&t.h, on);
    let world: Vec<_> = figure.lines.iter().map(|l| l.text.clone()).collect();
    let mut card = card;
    card.retain(|l| l != "Show on screen");
    assert_eq!(world, card);
}

#[test]
fn a_tip_says_the_click_and_the_key_in_one_line() {
    use crate::gate::ui::view::{State, goal, map};
    use crate::gate::{keys::Bind, ui::tip::Row};
    let t = company();
    let g = &t.g;
    let tips = [
        goal::view(g).goal.tip,
        map::view(g, &State::default()).map.tip,
    ];
    for (tip, key) in tips.iter().zip([Bind::Journal, Bind::Map]) {
        assert!(tip.kind.is_empty(), "a lone key: {}", tip.kind);
        let both = format!("Click, {}", g.keys.name(key));
        assert!(
            (tip.rows.iter()).any(|r| matches!(r, Row::Key(k, _) if *k == both)),
            "{both}"
        );
    }
}

#[test]
fn a_refusal_and_an_event_stand_in_one_place_of_the_picture() {
    use crate::gate::ui::look::words;
    let mut t = company();
    let count = |t: &mut Table, word: &str| {
        let said = words::listen(|| t.frame());
        said.iter().filter(|s| s.whole.contains(word)).count()
    };
    let at = t.ground();
    t.to(at);
    t.frame();
    assert_eq!(count(&mut t, "Nobody can walk"), 0);
    t.push(MouseButton::Left);
    assert_eq!(count(&mut t, "Nobody can walk"), 1);
    // What the log and the word in the middle tell, the line leaves out.
    t.g.message("A door opens far away.");
    t.frame();
    assert_eq!(t.g.note, "A door opens far away.");
    let line = crate::gate::ui::view::line::view(&t.g, &t.g.ui.screen);
    assert!(line.text.is_empty(), "{}", line.text);
}

#[test]
#[ignore = "paints pictures"]
fn pictures_of_the_company() {
    super::album::album(&[
        ("party-drag", "world", Fill::Full, |t| {
            let p = t.g.campaign.party.others[0].person;
            let away = t.ground();
            t.carry(Id::Face(p), away);
        }),
        ("party-menu", "world", Fill::Full, |t| {
            t.menu(Id::Face(t.g.campaign.party.others[0].person));
        }),
    ]);
}

/// Names of places stand on tags, in menus and in sentences.
#[test]
fn a_place_has_a_name_without_strokes() {
    use crate::gate::prague::Room;
    let names = (6..=114).map(|n| Room::Place(n).name());
    let bad: Vec<_> = names.filter(|n| n.contains('/')).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// The key for the nearest thing answers when there is none, without a word
/// about the marks of the old map.
#[test]
fn the_key_for_things_answers_without_a_thing() {
    let mut t = company();
    t.g.sites.clear();
    t.key(Dik::Z);
    assert_eq!(t.g.note, "Nothing to use within reach.");
}

/// A name at the upper edge is shown while no order of turns stands there.
#[test]
fn between_fights_names_reach_the_upper_edge() {
    use crate::gate::ui::screen::place::Part;
    let mut t = company();
    assert!(!t.g.fills(Part::Turns) && !t.g.fills(Part::Target));
    assert!(t.g.fills(Part::Map) && t.g.fills(Part::Log));
    t.g.phase = Phase::Player;
    assert!(t.g.fills(Part::Turns) && t.g.fills(Part::Target));
}

#[test]
fn every_place_is_written_out_on_the_map() {
    use crate::gate::{prague::Room, ui::look::words};
    let mut t = company();
    for n in 6..=114 {
        t.g.campaign.journey.room = Room::Place(n);
        let name = t.g.campaign.title();
        let said = words::listen(|| t.frame());
        let on = said.iter().find(|s| s.whole == name && s.rect[1] < 60.);
        assert!(on.is_some_and(|s| s.shown == name), "{name}: {on:?}");
    }
}

/// A short line of the log needs no tooltip that says the same again.
#[test]
fn a_whole_line_of_the_log_is_not_said_twice() {
    use crate::gate::ui::view;
    let mut t = company();
    t.g.log("Entered Old Town.".into());
    t.frame();
    let v = view::log::view(&t.g, &t.g.ui.screen, 8);
    let e = v.entries.last().expect("a line");
    let tip = v.tip(&t.g, e.id);
    assert!(tip.is_none(), "{tip:?} of {e:?}");
}

/// A single hero leads nobody, and a tooltip names keys as a player says them.
#[test]
fn a_hero_alone_is_not_told_that_he_leads() {
    use crate::gate::ui::{tip::Row, view::party};
    let mut t = company();
    let leads = |g: &Gate| {
        let v = party::view(g, &g.ui.screen);
        let rows = v.cards[0].tip.rows.clone();
        assert!(
            rows.iter()
                .any(|r| matches!(r, Row::Key(k, _) if k == "Double-click"))
        );
        rows.iter()
            .any(|r| matches!(r, Row::Text(s) if s.contains("group")))
    };
    assert!(leads(&t.g));
    t.g.campaign.party.others.clear();
    t.g.units.truncate(1);
    assert_eq!(t.g.team(), 1);
    assert!(!leads(&t.g));
}

/// Nobody draws the others in Anezka's empty room, so nothing marks them.
#[test]
fn whoever_waits_outside_has_no_mark_and_cannot_lead() {
    use crate::gate::{prague::Room, ui::view};
    let mut t = company();
    let members = |t: &Table| {
        let v = view::map::view(&t.g, &t.g.ui.screen);
        let of = |m: &&view::map::Mark| m.sign == view::map::Sign::Member;
        v.marks.iter().filter(of).count()
    };
    assert_eq!(members(&t), 1);
    t.g.campaign.journey.room = Room::Place(20);
    assert_eq!(members(&t), 0);
    assert!(t.g.left_outside(1) && !t.g.left_outside(0));
    let (lead, other) = (t.g.campaign.party.lead, second(&t));
    t.click(Id::Face(other));
    assert_eq!(t.g.campaign.party.lead, lead);
    t.g.hud.new_screen = false;
    assert!(!t.g.left_outside(1), "the old screen stays as it was");
}
