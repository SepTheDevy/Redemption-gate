//! From experience to a better turn: the way through the pages of a member and
//! the window of a creature, with the real hand.
use super::*;
use crate::gate::{
    chronicle::Resident,
    keys::Bind,
    prague::Room,
    series::Step,
    tactics::Plan,
    ui::{
        look::words::listen,
        spot::List,
        tip::Row,
        window::{MOVES, POWERS, SHEET},
    },
};
use vtm_game::rpg::dark_ages::Attack;

const WIN: Win = Win::Character;

fn table(shape: album::Shape) -> Table {
    let mut t = Table::shaped("world fight", Fill::Full, shape, |g| {
        let foe = g.team();
        let [x, y, z] = g.units[0].at;
        g.units[foe].at = [x + 45., y, z];
        g.units[foe].kind = crate::gate::Kind::Resident(Resident::TeutonHammer);
        g.units[foe].engaged = true;
        g.target = Some(foe);
    });
    t.g.ui.wire.probe = None;
    t.frame();
    t
}
fn open(t: &mut Table, page: u8) {
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(WIN, page, now);
    t.wait(400);
}
fn button(n: u16) -> Id {
    Id::Button(Button::Other(n))
}

/// The lines stand as far apart as the window has room.
#[test]
fn the_sheet_fills_its_window() {
    for shape in [((1920, 1080), 100), ((2560, 1600), 150)] {
        let mut t = table(shape);
        open(&mut t, SHEET);
        let [_, y, _, h] = t.g.ui.windows.place(WIN);
        let y = y * t.g.ui.unit.scale;
        let h = h * t.g.ui.unit.scale;
        let rows = t.g.ui.spots.iter();
        let rows = rows.filter(|s| matches!(s.id, Id::Row(List::Traits, _)));
        let low = rows.map(|s| s.rect[1] + s.rect[3]).fold(0., f32::max);
        let part = (low - y) / h;
        assert!((0.8..1.).contains(&part), "{shape:?}: {part}");
    }
}

/// A name that is wider than the title bar is written smaller, not cut.
#[test]
fn the_window_of_a_creature_says_its_whole_name() {
    let mut t = table(((1920, 1080), 100));
    let foe = t.g.team();
    let name = t.g.log_name(foe);
    assert!(name.starts_with("Teutonic hammer guard"), "{name}");
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(Win::Foe(foe as u8), 0, now);
    t.wait(400);
    let said = listen(|| t.frame());
    let title = said.iter().filter(|s| s.whole == name);
    let title: Vec<_> = title
        .filter(|s| s.on == Surface::Win(Win::Foe(foe as u8)))
        .collect();
    assert_eq!(title.len(), 1, "said once");
    assert!(title[0].shown == name && !title[0].clipped);
}

/// The chance of a move names the foe on a line of its own.
#[test]
fn the_tooltip_of_a_move_says_the_whole_foe() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, MOVES);
    let foe = t.g.log_name(t.g.team());
    let strike =
        t.g.ui
            .screen
            .windows
            .moves
            .spots(Plan::Single(Attack::Strike))[0];
    t.rest(strike);
    assert!(t.tip());
    let tip =
        t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game).map(|t| t.0))
            .unwrap();
    let text = format!("Against {foe}.");
    let said = |r: &Row| matches!(r, Row::Text(s) if *s == text);
    assert!(tip.rows.iter().any(said), "{:?}", tip.rows);
    assert_eq!(tip.title, Step::Attack(Attack::Strike, None).label());
}

/// A search is about one page and gone with the window.
#[test]
fn every_page_has_a_search_of_its_own() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, POWERS);
    t.g.ui.write_in(WIN);
    for c in ["c", "l", "a", "w"] {
        t.letter(Dik::K, c);
    }
    let text = |t: &mut Table| t.g.ui.search(WIN).text();
    assert_eq!(text(&mut t), "claw");
    open(&mut t, MOVES);
    assert_eq!(text(&mut t), "");
    open(&mut t, POWERS);
    assert_eq!(text(&mut t), "claw");
    t.click(Id::Close(WIN));
    t.wait(500);
    open(&mut t, POWERS);
    assert_eq!(text(&mut t), "");
    open(&mut t, MOVES);
    open(&mut t, POWERS);
    assert_eq!(text(&mut t), "");
}

/// A ten on a dodge counts twice for somebody with the footwork for it.
#[test]
fn the_dodge_tells_of_its_tens() {
    let twice = |on: bool| {
        let mut t = table(((1920, 1080), 100));
        t.g.units[0].f.mods.dodge_specialty = on;
        t.g.units[0].f.dex = 4;
        t.g.campaign.exploding = false;
        t.g.units[0].f.mods.exploding = false;
        let key = Dik(t.g.keys.primary(Bind::Reactions) as u8);
        t.key(key);
        t.wait(400);
        t.rest(button(5821));
        let tip =
            t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game).map(|t| t.0));
        let rows = tip.unwrap().rows;
        rows.iter()
            .any(|r| matches!(r, Row::Text(s) if s == "A ten counts twice."))
    };
    assert!(twice(true));
    assert!(!twice(false));
}

/// What stands below the answers can be read without a guess.
#[test]
fn the_foot_of_the_defenses_speaks_plainly() {
    let mut t = table(((1920, 1080), 100));
    t.g.campaign.willpower_progress = 2;
    let key = Dik(t.g.keys.primary(Bind::Reactions) as u8);
    t.key(key);
    t.wait(400);
    let said = listen(|| t.frame());
    let says = |text: &str| said.iter().any(|s| s.whole == text && s.shown == s.whole);
    assert!(says("One back for all after 3 foes, 2 so far"));
    assert!(says("One setting for the whole party"));
}

/// The heading of the experience says what one dot may cost and when.
#[test]
fn the_experience_tells_its_rules() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, SHEET);
    let mut tip = |room| {
        t.g.campaign.journey.room = room;
        t.wait(700);
        t.rest(Id::Row(List::Traits, 150));
        let tip =
            t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game).map(|t| t.0));
        format!("{:?}", tip.unwrap().rows)
    };
    let old = tip(Room::Place(17));
    assert!(old.contains("10 XP for each point") && !old.contains("This part"));
    assert!(tip(Room::Place(99)).contains("This part: New York docks."));
}

/// Points that are too few for any dot name the cheapest one.
#[test]
fn too_few_points_name_the_cheapest_dot() {
    let mut t = Table::with("world", Fill::Full, |g| {
        g.campaign.journey.room = Room::Refuge;
        g.campaign.journey.night.defeated = (0..6).collect();
    });
    t.g.ui.wire.probe = None;
    open(&mut t, SHEET);
    let had = t.g.campaign.available_xp();
    let said = listen(|| t.frame());
    let all: Vec<_> = said.iter().map(|s| s.whole.as_str()).collect();
    let all = all.join(" ");
    let price = all.split("The cheapest costs ").nth(1);
    let price = price.unwrap_or_else(|| panic!("{had} XP: {all}"));
    let price = price.split(' ').next().unwrap();
    assert!(price.parse::<u32>().unwrap() > had);
}

/// Whoever leads has the first sheet, but keeps the own place in the party.
#[test]
fn the_sheet_says_the_generation_of_the_one_it_shows() {
    let mut t = table(((1920, 1080), 100));
    let party = &mut t.g.campaign.party;
    std::mem::swap(&mut party.lead, &mut party.others[0].person);
    let lead = party.lead;
    assert_eq!(lead.generation(), 10, "{lead:?}");
    open(&mut t, SHEET);
    let said = listen(|| t.frame());
    let says = |text: &str| said.iter().any(|s| s.whole == text);
    assert!(says("10th") && !says("9th"));
}

/// A step the rules do not let through says so before it is in the row.
#[test]
fn a_row_that_would_be_too_hard_says_so_first() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, MOVES);
    let why = crate::gate::series::TOO_HARD;
    let mut told = false;
    for n in 0..4 {
        let moves = &t.g.ui.screen.windows.moves;
        let easy = n == 0 || moves.row.why.is_none();
        assert!(easy && moves.row.count() == n, "{n}");
        let plus = moves.spots(Plan::Single(Attack::Head))[1];
        // A click hushes the tooltip until the pointer comes back.
        t.rest(Id::Title(WIN));
        t.rest(plus);
        assert!(t.tip());
        let said = listen(|| t.frame());
        let all: Vec<_> = said.iter().map(|s| s.whole.as_str()).collect();
        told = all.join(" ").contains(why);
        t.click(plus);
        if told {
            break;
        }
    }
    assert!(told);
    assert_eq!(t.g.ui.screen.windows.moves.row.why, Some(why));
}

/// The sheet beside the powers never tells of one that a filter took away.
#[test]
fn the_sheet_of_a_power_keeps_to_the_filter() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, POWERS);
    let shown = |t: &mut Table| {
        let said = listen(|| t.frame());
        let spots = t.g.ui.spots.iter();
        let first = spots.filter(|s| matches!(s.id, Id::Row(List::Powers, _)));
        let first = first.map(|s| s.rect).next().unwrap();
        let inside =
            |r: [f32; 4]| r[0] >= first[0] && r[0] < first[0] + first[2] && r[1] >= first[1];
        let name = said.iter().find(|s| inside(s.rect)).unwrap().whole.clone();
        said.iter().filter(|s| s.whole == name).count()
    };
    t.g.ui.write_in(WIN);
    for c in ["c", "e", "l", "e", "r", "i", "t", "y"] {
        t.letter(Dik::K, c);
    }
    t.wait(100);
    // Once on its card, once as the heading of the sheet.
    assert!(shown(&mut t) >= 2);
}

/// Nobody acts behind a window, and it says so instead of looking stuck.
#[test]
fn a_window_says_that_the_fight_waits_for_it() {
    let mut t = table(((1920, 1080), 100));
    let waits = |t: &mut Table| {
        let said = listen(|| t.frame());
        let text = "The fight waits for this window";
        said.iter().any(|s| s.whole == text && s.shown == s.whole)
    };
    for page in [SHEET, POWERS, MOVES] {
        t.g.phase = Phase::Player;
        open(&mut t, page);
        assert!(!waits(&mut t), "{page}");
        t.g.phase = Phase::Enemy;
        assert!(waits(&mut t), "{page}");
    }
}

/// The tooltip of the blood tells each thing once.
#[test]
fn the_tooltip_of_the_blood_repeats_nothing() {
    let mut t = table(((1920, 1080), 100));
    open(&mut t, SHEET);
    let tip = |t: &mut Table| {
        t.rest(Id::Title(WIN));
        t.rest(Id::Row(List::Traits, 121));
        let tip =
            t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game).map(|t| t.0));
        let tip = tip.unwrap();
        assert!(tip.title.starts_with("Blood ") && tip.kind.is_empty());
        format!("{:?}", tip.rows)
    };
    let all = tip(&mut t);
    assert!(all.contains("White lines mark the") && !all.contains("Limit per turn"));
    // What was spent already is part of the answer.
    if let Some(v) = t.g.campaign.journey.vitae.as_mut() {
        (v.pool, v.spent) = (v.pool - 1, 1);
    }
    t.wait(700);
    let all = tip(&mut t);
    assert!(all.contains("Already spent 1"), "{all}");
}

/// Between fights a power of a turn does not speak of a turn.
#[test]
fn between_fights_a_power_says_that_it_needs_one() {
    use crate::gate::vitae::Power;
    let mut t = table(((1920, 1080), 100));
    t.g.phase = Phase::Explore;
    let v = t.g.campaign.vitae().unwrap();
    for (power, dots) in [(Power::Celerity, 1), (Power::Potence, 1)] {
        let f = &mut t.g.units[0].f;
        (f.celerity, f.potence) = (dots, dots);
        assert_eq!(t.g.physical_reason(power, v), Some("Only in a fight."));
    }
}

/// Who lies on the ground is not told to wait for the lead.
#[test]
fn a_member_who_is_down_reads_so_on_every_page() {
    let mut t = table(((1920, 1080), 100));
    t.g.units[1].f.wounds = 40;
    let says = |t: &mut Table, text: &str| {
        let said = listen(|| t.frame());
        said.iter().any(|s| s.whole == text && s.shown == s.whole)
    };
    for page in [POWERS, MOVES] {
        open(&mut t, page);
        t.click(button(5001));
        t.wait(200);
        assert!(says(&mut t, "Wilhem is down."), "{page}");
    }
    open(&mut t, SHEET);
    assert!(says(&mut t, "Incapacitated"));
}
