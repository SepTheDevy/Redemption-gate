//! The page Character, experience and the window of a creature with the real hand.
use super::album::{Shot, album, fits};
use super::*;
use crate::gate::{
    Site, SiteKind,
    chronicle::Commission,
    humanity::HUMANITY,
    keys::Bind,
    prague,
    ui::{
        look::words,
        spot::{List, Surface},
        window::{DEFENSES, MOVES, POWERS, SHEET},
    },
    vitae::Vitae,
};

const SHEETS: Win = Win::Character;
const UNDO: u16 = 5300;
const LEARN: u16 = 5301;
const RECOVER: u16 = 5310;
const CONTINUE: u16 = 5320;

/// The tests of the hand bring a window of their own; here the real ones show.
fn real(t: &mut Table) {
    t.g.ui.wire.probe = None;
}
fn table(start: &str, fill: Fill) -> Table {
    let mut t = Table::with(start, fill, |_| {});
    real(&mut t);
    t
}
fn furnished(change: fn(&mut Gate)) -> Table {
    let mut t = Table::with("world", Fill::Plain, change);
    real(&mut t);
    t.frame();
    t
}
fn button(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
fn bound(t: &Table, b: Bind) -> Dik {
    Dik(t.g.keys.primary(b) as u8)
}
/// Enough experience for many lessons.
fn rich(t: &mut Table) {
    t.g.campaign.journey.night.defeated = (0..400).collect();
    t.wait(64);
}
fn open(t: &mut Table) {
    let key = bound(t, Bind::Sheet);
    t.key(key);
    t.wait(500);
    assert_eq!(page(t), Some(SHEET));
}
fn page(t: &Table) -> Option<u8> {
    t.g.ui
        .windows
        .get(SHEETS)
        .filter(|w| w.dies.is_none())
        .map(|w| w.page)
}
fn marked(t: &Table) -> usize {
    t.g.ui.screen.windows.sheet.marked()
}
fn xp(t: &Table) -> u32 {
    t.g.campaign.available_xp()
}
/// The plus buttons that can be clicked, from the top.
fn prices(t: &Table) -> Vec<Id> {
    let plus =
        |s: &&Spot| matches!(s.id, Id::Button(Button::Other(n)) if (5200..5300).contains(&n));
    let found = t.g.ui.spots.iter().filter(plus);
    found.filter(|s| !s.off.is_some()).map(|s| s.id).collect()
}
fn has(t: &Table, id: Id) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == id)
}
fn learner() -> Table {
    // A Cainite learns beside the sarcophagus.
    let mut t = furnished(coffin);
    rich(&mut t);
    open(&mut t);
    t
}

#[test]
fn the_key_opens_the_sheet_and_closes_it() {
    let mut t = table("world", Fill::Plain);
    open(&mut t);
    assert!(has(&t, Id::Title(SHEETS)));
    let key = bound(&t, Bind::Sheet);
    t.key(key);
    t.wait(500);
    assert_eq!(page(&t), None);
}

#[test]
fn the_sheet_opens_in_a_fight_too() {
    let mut t = table("world fight", Fill::Plain);
    open(&mut t);
    assert!(
        t.g.ui
            .spots
            .iter()
            .any(|s| matches!(s.id, Id::Row(List::Traits, _)))
    );
}

#[test]
fn every_line_says_what_it_is() {
    let mut t = learner();
    let rows: Vec<Id> =
        t.g.ui
            .spots
            .iter()
            .filter(|s| matches!(s.id, Id::Row(List::Traits, _)))
            .map(|s| s.id)
            .collect();
    assert!(rows.len() > 20, "{}", rows.len());
    for id in rows {
        t.rest(id);
        assert!(t.tip(), "{id:?} says nothing");
    }
    let plus = prices(&t)[0];
    t.rest(plus);
    assert!(t.tip(), "a price says what it brings");
}

#[test]
fn a_click_marks_and_a_second_takes_the_mark_back() {
    let mut t = learner();
    let (plus, before) = (prices(&t)[0], xp(&t));
    assert!(!has(&t, button(LEARN)), "nothing to learn yet");
    t.click(plus);
    assert_eq!((marked(&t), xp(&t)), (1, before), "nothing is paid yet");
    assert!(has(&t, button(LEARN)) && has(&t, button(UNDO)));
    t.click(plus);
    assert_eq!(marked(&t), 0);
    assert!(!has(&t, button(LEARN)));
}

#[test]
fn a_click_on_the_line_marks_it_too() {
    let mut t = learner();
    let Id::Button(Button::Other(n)) = prices(&t)[0] else {
        unreachable!()
    };
    let slot = u32::from(n - 5200);
    t.click(Id::Row(List::Traits, slot));
    assert_eq!(marked(&t), 1);
}

#[test]
fn the_menu_of_a_price_marks_and_takes_back() {
    let mut t = learner();
    let plus = prices(&t)[0];
    t.menu(plus);
    t.click(Id::Menu(0, 0));
    assert_eq!(marked(&t), 1);
    t.menu(plus);
    t.click(Id::Menu(0, 0));
    assert_eq!(marked(&t), 0);
}

#[test]
fn undo_takes_the_last_mark() {
    let mut t = learner();
    let first = prices(&t)[0];
    t.click(first);
    let second = prices(&t).into_iter().find(|&p| p != first).unwrap();
    t.click(second);
    assert_eq!(marked(&t), 2);
    t.click(button(UNDO));
    assert_eq!(marked(&t), 1);
}

#[test]
fn esc_takes_all_marks_back_before_it_closes() {
    let mut t = learner();
    let before = xp(&t);
    let first = prices(&t)[0];
    t.click(first);
    let second = prices(&t).into_iter().find(|&p| p != first).unwrap();
    t.click(second);
    t.key(Dik::ESCAPE);
    assert_eq!((marked(&t), xp(&t), page(&t)), (0, before, Some(SHEET)));
    t.key(Dik::ESCAPE);
    t.wait(500);
    assert_eq!(page(&t), None);
}

#[test]
fn learning_pays_once_for_all_marks() {
    let mut t = learner();
    let (before, lessons) = (xp(&t), t.g.campaign.study.len());
    let first = prices(&t)[0];
    t.click(first);
    let second = prices(&t).into_iter().find(|&p| p != first).unwrap();
    t.click(second);
    t.click(button(LEARN));
    assert_eq!(t.g.campaign.study.len(), lessons + 2, "{}", t.g.note);
    let after = xp(&t);
    assert!(after < before);
    assert_eq!(marked(&t), 0);
    assert!(!has(&t, button(LEARN)), "there is no second paying");
    t.wait(1000);
    assert_eq!((xp(&t), t.g.campaign.study.len()), (after, lessons + 2));
}

#[test]
fn what_cannot_be_paid_cannot_be_marked() {
    let mut t = table("world", Fill::Plain);
    t.g.campaign.journey.night.defeated = (0..3).collect();
    t.wait(64);
    open(&mut t);
    for _ in 0..12 {
        let Some(plus) = prices(&t).into_iter().next() else {
            break;
        };
        let was = marked(&t);
        t.click(plus);
        if marked(&t) <= was {
            break;
        }
    }
    // Whatever was marked is paid in full and nothing more.
    let before = xp(&t);
    if marked(&t) > 0 {
        t.click(button(LEARN));
    }
    assert!(xp(&t) <= before);
    let spent = t.g.campaign.spent_xp();
    assert!(spent <= t.g.campaign.xp(), "{spent}");
}

#[test]
fn without_experience_there_is_nothing_to_click() {
    let mut t = table("world", Fill::Plain);
    open(&mut t);
    assert_eq!(xp(&t), 0);
    assert_eq!(prices(&t), []);
}

#[test]
fn marks_go_with_the_window_and_nothing_is_paid() {
    let mut t = learner();
    let before = xp(&t);
    t.click(prices(&t)[0]);
    let key = bound(&t, Bind::Sheet);
    t.key(key);
    t.wait(500);
    open(&mut t);
    assert_eq!((marked(&t), xp(&t)), (0, before));
}

/// The number beside the tabs is what the shown person can still spend.
#[test]
fn every_page_counts_the_experience_that_is_left() {
    let mut t = learner();
    t.click(prices(&t)[0]);
    t.click(button(LEARN));
    let left = [0, 1].map(|i| t.g.campaign.xp_left(i));
    assert!(left[0] < left[1], "only the first has paid: {left:?}");
    for (face, left) in [(5000, left[0]), (5001, left[1])] {
        t.click(button(face));
        for page in [SHEET, POWERS, MOVES, DEFENSES] {
            t.click(Id::Page(SHEETS, page));
            t.wait(400);
            let said = words::listen(|| t.frame());
            let heading: Vec<_> = (said.iter())
                .filter(|s| s.on == Surface::Win(SHEETS) && s.whole.ends_with(" XP"))
                .map(|s| s.whole.as_str())
                .collect();
            let count = format!("{left} XP");
            assert!(
                heading.contains(&&*count),
                "{face}, page {page}: {heading:?}"
            );
            let all = format!("{} XP", t.g.campaign.xp());
            assert!(all == count || !heading.contains(&&*all), "page {page}");
        }
    }
}

/// Every member keeps marks of his own.
#[test]
fn a_face_shows_another_and_keeps_the_marks() {
    let mut t = learner();
    let lead = t.g.campaign.party.lead;
    t.click(prices(&t)[0]);
    t.click(button(5001));
    assert_eq!(marked(&t), 0, "another one has none");
    assert_eq!(t.g.campaign.party.lead, lead, "looking changes nobody");
    t.click(button(5000));
    assert_eq!(marked(&t), 1);
}

#[test]
fn in_a_fight_learning_says_why_it_cannot() {
    let mut t = table("world fight", Fill::Plain);
    rich(&mut t);
    open(&mut t);
    let before = xp(&t);
    let Some(plus) = prices(&t).into_iter().next() else {
        return;
    };
    t.click(plus);
    if has(&t, button(LEARN)) {
        t.click(button(LEARN));
    }
    assert_eq!(xp(&t), before);
}

#[test]
fn the_game_opens_the_sheet_after_a_rest() {
    let mut t = table("training", Fill::Plain);
    t.wait(500);
    assert_eq!((page(&t), t.g.panel), (Some(SHEET), Panel::World));
}

/// A Cainite at the sarcophagus with wounds that do not close by themselves.
fn coffin(g: &mut Gate) {
    let mut v = Vitae::christof(true);
    (v.pool, v.instructed, v.accepted) = (12, true, true);
    g.campaign.journey.vitae = Some(v);
    g.campaign.journey.story.coffin = true;
    (g.units[0].f.wounds, g.units[0].f.aggravated) = (3, 3);
    g.units.iter_mut().for_each(|u| u.engaged = false);
    g.sites.push(Site {
        stand: None,
        container: false,
        key: 9002,
        id: 9002,
        at: g.units[0].at,
        cell: 0,
        kind: SiteKind::Prague(prague::Visit::Coffin),
        name: "Sarcophagus",
        loot: Vec::new(),
        used: false,
    });
}

#[test]
fn sleeping_off_wounds_costs_blood() {
    let mut t = furnished(coffin);
    open(&mut t);
    let pool = |t: &Table| t.g.campaign.vitae().unwrap().pool;
    let (hurt, blood) = (t.g.units[0].f.aggravated, pool(&t));
    t.click(button(RECOVER + 1));
    assert!(t.g.units[0].f.aggravated < hurt, "{}", t.g.note);
    assert!(pool(&t) < blood);
}

#[test]
fn too_little_blood_is_said_and_nothing_offered() {
    let mut t = furnished(|g| {
        coffin(g);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 3;
    });
    open(&mut t);
    assert!(!has(&t, button(RECOVER + 1)));
}

#[test]
fn the_next_chapter_is_offered_only_when_it_is_ready() {
    let mut t = furnished(coffin);
    open(&mut t);
    assert!(!has(&t, button(CONTINUE)));
    let mut t = furnished(|g| {
        coffin(g);
        g.campaign.journey.story.court.progress = Commission::Ready;
    });
    open(&mut t);
    assert!(has(&t, button(CONTINUE)));
}

#[test]
fn the_party_and_the_tab_show_who_can_learn() {
    let mut t = table("world", Fill::Plain);
    let lead = t.g.campaign.party.lead;
    assert!(!t.g.ui.screen.windows.sheet.learns(lead));
    rich(&mut t);
    t.wait(64);
    assert!(t.g.ui.screen.windows.sheet.learns(lead));
}

// --- the window of a creature ----------------------------------------------

/// Looks at this creature as the game does when it is asked to.
fn examine(t: &mut Table, i: usize) {
    assert!(t.g.pass_on(Panel::Examine(i), false));
    t.wait(500);
}
fn shown(t: &Table, i: usize) -> bool {
    let win = Win::Foe(i as u8);
    t.g.ui.windows.get(win).is_some_and(|w| w.dies.is_none())
}
fn looking() -> (Table, usize) {
    let mut t = table("world fight", Fill::Plain);
    t.g.target = None;
    let foe = t.g.team();
    examine(&mut t, foe);
    assert!(shown(&t, foe));
    (t, foe)
}

#[test]
fn the_key_opens_a_creature_and_closes_it_again() {
    let mut t = table("world fight", Fill::Plain);
    let (foe, at) = t.foe();
    t.to(at);
    t.wait(100);
    let key = bound(&t, Bind::Examine);
    t.key(key);
    t.wait(500);
    assert!(shown(&t, foe), "{}", t.g.note);
    assert_eq!(t.g.panel, Panel::World);
    t.key(key);
    t.wait(500);
    assert!(!shown(&t, foe));
}

#[test]
fn the_menu_of_a_creature_opens_it() {
    let mut t = table("world fight", Fill::Plain);
    let (foe, at) = t.foe();
    t.to(at);
    t.push(RIGHT);
    t.wait(200);
    let menu = t.g.hud.world.menu.as_ref().map(|m| m.on);
    assert!(menu.is_some() || t.g.ui.menu.is_some());
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let row = menu.rows.iter().position(|r| r.text == "Examine");
    t.click(Id::Menu(0, row.expect("to examine it") as u8));
    t.wait(500);
    assert!(shown(&t, foe));
}

#[test]
fn several_creatures_stand_open_at_once() {
    let (mut t, foe) = looking();
    examine(&mut t, foe + 1);
    assert!(shown(&t, foe) && shown(&t, foe + 1));
    t.key(Dik::ESCAPE);
    t.wait(500);
    assert!(shown(&t, foe) && !shown(&t, foe + 1), "one at a time");
}

#[test]
fn tab_shows_the_next_foe_in_the_same_place() {
    let (mut t, foe) = looking();
    t.key(Dik::TAB);
    t.wait(500);
    assert!(!shown(&t, foe) && shown(&t, foe + 1));
    t.key(Dik::TAB);
    t.wait(500);
    assert!(shown(&t, foe), "round again");
}

#[test]
fn a_creature_can_be_made_the_target() {
    let (mut t, foe) = looking();
    let pick = button(6300 + foe as u16);
    t.click(pick);
    assert_eq!(t.g.target, Some(foe));
    assert!(t.spot(pick).off.is_some(), "it is the target already");
}

#[test]
fn every_line_of_a_creature_says_more() {
    let (mut t, _) = looking();
    let rows: Vec<Id> =
        t.g.ui
            .spots
            .iter()
            .filter(|s| matches!(s.id, Id::Row(List::Creature, _)))
            .map(|s| s.id)
            .collect();
    assert!(rows.len() > 8, "{}", rows.len());
    for id in rows {
        t.rest(id);
        assert!(t.tip(), "{id:?} says nothing");
    }
}

/// What the old window kept to itself stays unsaid.
#[test]
fn a_foe_tells_no_more_than_before() {
    let (mut t, _) = looking();
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    let words: Vec<&str> = said.iter().map(|s| s.whole.as_str()).collect();
    assert!(words.contains(&"Soak lethal"), "{words:?}");
    for secret in ["Weapon", "Soak bashing", "Soak claws"] {
        assert!(!words.contains(&secret), "{secret}");
    }
}

#[test]
fn a_fallen_creature_is_said_to_be_down_and_the_window_leaves() {
    let (mut t, foe) = looking();
    t.g.units[foe].f.wounds = 40;
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    assert!(said.iter().any(|s| s.whole.ends_with("is down.")));
    assert!(shown(&t, foe), "long enough to read");
    t.wait(3000);
    assert!(!shown(&t, foe));
}

#[test]
fn a_click_closes_the_window_of_a_fallen_creature() {
    let (mut t, foe) = looking();
    t.g.units[foe].f.wounds = 40;
    t.wait(64);
    t.click(button(6400 + foe as u16));
    t.wait(300);
    assert!(!shown(&t, foe));
}

#[test]
fn a_creature_out_of_sight_is_not_followed() {
    let (mut t, foe) = looking();
    t.g.units[foe].id += 500;
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    assert!(said.iter().any(|s| s.whole == "It is gone."));
}

#[test]
fn a_hero_can_be_examined() {
    let mut t = table("world fight", Fill::Plain);
    examine(&mut t, 0);
    assert!(shown(&t, 0));
    assert!(!has(&t, button(6300)), "nobody targets himself");
}

// --- pictures ------------------------------------------------------------

fn sheet(t: &mut Table) {
    real(t);
    open(t);
}
fn lit(t: &mut Table) {
    real(t);
    rich(t);
    open(t);
}
/// Beside the sarcophagus and unhurt, so that the prices can be clicked.
fn study(t: &mut Table) {
    coffin(&mut t.g);
    (t.g.units[0].f.wounds, t.g.units[0].f.aggravated) = (0, 0);
    lit(t);
}
/// A long road with every kind of line that its history can hold.
pub(super) fn road(g: &mut Gate) {
    use crate::gate::{Person, humanity::Cause};
    let c = &mut g.campaign;
    c.journey.night.defeated = (0..400).collect();
    c.journey.vitae = Some(Vitae::christof(true));
    c.journey.oath = Some(true);
    for (cause, change) in [
        (Cause::Companion, -1),
        (Cause::Convent, 0),
        (Cause::Reliquary, 0),
        (Cause::Watch, -1),
        (Cause::Knight, -1),
        (Cause::Heart, -3),
        (Cause::Lucretia, 0),
    ] {
        c.mark(Person::Christof, cause, change);
    }
    c.raise_road().expect("a dot can be paid");
}
fn chosen(t: &mut Table) {
    study(t);
    for n in 0..3 {
        if let Some(&plus) = prices(t).get(n) {
            t.click(plus);
        }
    }
    assert!(marked(t) > 0, "a price can be marked");
    t.to([2., 2.]);
}
const SHOTS: &[Shot] = &[
    ("sheet", "world", Fill::Full, sheet),
    ("sheet-new", "world", Fill::Plain, sheet),
    ("sheet-learn", "world", Fill::Full, study),
    ("sheet-chosen", "world", Fill::Full, chosen),
    ("sheet-road", "world", Fill::Full, |t| {
        road(&mut t.g);
        lit(t);
        let row = Id::Row(List::Traits, HUMANITY as u32);
        // A large interface shows it further down.
        for _ in 0..40 {
            if has(t, row) {
                break;
            }
            let spots = t.g.ui.spots.iter();
            let shown = spots.map(|s| s.id);
            let mut rows = shown.filter(|id| matches!(id, Id::Row(List::Traits, _)));
            let any = rows.next().expect("the sheet has rows");
            t.over(any);
            t.wheel(-1.);
            t.wait(200);
        }
        t.rest(row);
    }),
    ("sheet-fight", "world fight", Fill::Full, lit),
    ("sheet-blood", "world", Fill::Full, |t| {
        coffin(&mut t.g);
        lit(t);
    }),
    ("sheet-friend", "world", Fill::Full, |t| {
        lit(t);
        t.click(button(5001));
    }),
    ("sheet-down", "world fight", Fill::Full, |t| {
        t.g.units[1].f.wounds = 40;
        lit(t);
        t.click(button(5001));
    }),
    ("sheet-alone", "world", Fill::Full, |t| {
        t.g.campaign.party.others.clear();
        lit(t);
    }),
    ("sheet-tip", "world", Fill::Full, |t| {
        study(t);
        let plus = prices(t)[0];
        t.rest(plus);
    }),
    ("foe", "world fight", Fill::Plain, |t| {
        real(t);
        t.g.target = None;
        examine(t, t.g.team());
    }),
    ("foe-full", "world fight", Fill::Full, |t| {
        real(t);
        examine(t, t.g.team());
    }),
    ("foe-gone", "world fight", Fill::Plain, |t| {
        real(t);
        let foe = t.g.team();
        examine(t, foe);
        t.g.units[foe].f.wounds = 40;
    }),
    ("foe-two", "world fight", Fill::Full, |t| {
        real(t);
        let foe = t.g.team();
        examine(t, foe);
        examine(t, foe + 1);
    }),
    ("foe-friend", "world fight", Fill::Full, |t| {
        real(t);
        examine(t, 1);
    }),
];

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}

#[test]
fn no_sleep_is_offered_while_somebody_fights() {
    let mut t = furnished(|g| {
        coffin(g);
        g.units.iter_mut().skip(1).for_each(|u| u.engaged = true);
    });
    open(&mut t);
    assert!(!has(&t, button(RECOVER + 1)));
}

/// What one picture costs with the window open, and what the look behind it.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    let shape = ((2560, 1600), 100);
    let time = |name: &str, show: fn(&mut Table)| {
        let mut t = Table::shaped("world fight", Fill::Full, shape, coffin);
        real(&mut t);
        show(&mut t);
        t.wait(600);
        let [mut drawn, mut watched] = [f64::MAX; 2];
        for _ in 0..400 {
            let from = std::time::Instant::now();
            t.see();
            drawn = drawn.min(from.elapsed().as_secs_f64() * 1e3);
            let from = std::time::Instant::now();
            t.g.watch_windows(&t.h);
            watched = watched.min(from.elapsed().as_secs_f64() * 1e3);
        }
        println!("{name}: picture {drawn:.3} ms, watch {watched:.4} ms");
    };
    time("no window", |_| {});
    time("sheet", |t| {
        rich(t);
        open(t);
    });
    time("creature", |t| {
        let key = bound(t, Bind::Examine);
        let foe = t.g.team();
        t.g.target = Some(foe);
        t.key(key);
    });
}

/// A second click at another price must hit what the eye chose before the
/// first one.
#[test]
fn a_marked_dot_moves_no_row() {
    let mut t = learner();
    let place = |t: &Table, id: Id| t.g.ui.spots.iter().find(|s| s.id == id).map(|s| s.rect);
    let all = prices(&t);
    assert!(all.len() > 3);
    let before: Vec<_> = all.iter().map(|id| place(&t, *id)).collect();
    for id in &all[..2] {
        t.click(*id);
        t.wait(64);
        let after: Vec<_> = all.iter().map(|id| place(&t, *id)).collect();
        assert_eq!(before, after);
    }
}
