//! The pages Powers, Moves and Defenses with the real hand.
use super::album::{Shot, album, fits};
use super::*;
use crate::gate::{
    bar::{CUSTOM, Tile},
    keys::{Habit, Reaction, kinds::Against},
    party::Person,
    series::{Series, Step},
    tactics::Plan,
    ui::{
        tip::Row,
        window::{DEFENSES, MOVES, POWERS},
    },
};
use vtm_game::rpg::dark_ages::{Attack, Defense};

/// The page itself instead of the probe window of these tests.
fn own(t: &mut Table, key: Dik) {
    t.g.ui.wire.probe = None;
    t.key(key);
    t.wait(300);
}
fn moves(t: &mut Table) {
    t.g.ui.wire.probe = None;
    t.chord(Dik::LSHIFT, Dik::K);
    t.wait(300);
}
fn button(n: u16) -> Id {
    Id::Button(Button::Other(n))
}
fn card(t: &Table, plan: Plan) -> Id {
    t.g.ui.screen.windows.moves.spots(plan)[0]
}
fn plus(t: &mut Table, k: Attack) {
    let id = t.g.ui.screen.windows.moves.spots(Plan::Single(k))[1];
    reach(t, id);
    t.click(id);
}
/// The fight in a picture with room for the large steps and the name.
fn large() -> Table {
    let shape = ((1920, 1080), 100);
    Table::shaped("world fight", Fill::Full, shape, near)
}
/// Turns the wheel over the defenses until this spot is there.
fn lower(t: &mut Table, id: Id) {
    t.over(button(5840));
    for _ in 0..20 {
        if t.g.ui.spots.iter().any(|s| s.id == id) && t.at(t.middle(id)) == id {
            return;
        }
        t.wheel(-1.);
        t.wait(100);
    }
    panic!("{id:?} is nowhere on the page");
}
/// Turns the wheel over the list until a spot of it is in the picture.
fn reach(t: &mut Table, id: Id) {
    if t.g
        .ui
        .spots
        .iter()
        .any(|s| s.id == Id::Button(Button::Other(5600)))
    {
        t.over(button(5600));
        t.frame();
    }
    for _ in 0..60 {
        if t.g.ui.spots.iter().any(|s| s.id == id) && t.at(t.middle(id)) == id {
            return;
        }
        t.wheel(-1.);
        t.wait(100);
    }
    panic!("{id:?} is nowhere in the list");
}
fn row(t: &Table) -> Vec<Step> {
    let steps = t.g.ui.screen.windows.moves.row.steps;
    steps.0.into_iter().flatten().collect()
}
/// Right-clicks a spot and chooses the line with these words.
fn pick(t: &mut Table, id: Id, text: &str) {
    let n = line(t, id, text);
    t.click(Id::Menu(0, n));
}
fn line(t: &mut Table, id: Id, text: &str) -> u8 {
    t.menu(id);
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let all: Vec<_> = menu.rows.iter().map(|r| r.text.clone()).collect();
    let n = all.iter().position(|r| r == text);
    n.unwrap_or_else(|| panic!("{text} is not in {all:?}")) as u8
}
fn off(t: &Table, id: Id) -> Option<String> {
    t.spot(id).off.as_ref().map(|r| format!("{r:?}"))
}
fn page(t: &Table) -> Option<u8> {
    t.g.ui.windows.get(WIN).map(|w| w.page)
}
/// Writes a name into the question that is open.
fn write(t: &mut Table, name: &str) {
    assert!(t.g.ui.ask.is_some(), "a question for the name");
    // A field with a name in it has all of it marked.
    for c in name.chars() {
        t.letter(Dik::K, &c.to_string());
    }
    t.key(Dik::RETURN);
    t.wait(300);
    assert!(t.g.ui.ask.is_none());
}
fn customs(t: &Table) -> Vec<Tile> {
    t.g.settings.slots[CUSTOM - 1].clone()
}
const WIN: Win = Win::Character;
const LOW: Step = Step::Attack(Attack::Limb, None);
const HIT: Step = Step::Attack(Attack::Strike, None);
const STRIKE: u16 = 5710;
const KEEP: u16 = 5711;

const SHOTS: &[Shot] = &[
    ("moves", "world fight", Fill::Full, moves),
    ("moves-row", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        moves(t);
        plus(t, Attack::Strike);
        plus(t, Attack::Strike);
        plus(t, Attack::Limb);
        assert_eq!(row(t).len(), 3, "{}", t.g.note);
        t.to([2., 2.]);
        t.wait(300);
    }),
    ("moves-drag", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        moves(t);
        for _ in 0..3 {
            plus(t, Attack::Strike);
        }
        let limb = card(t, Plan::Single(Attack::Limb));
        reach(t, limb);
        t.carry(limb, t.middle(button(5701)));
        t.wait(300);
    }),
    ("moves-tip", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        moves(t);
        let strike = card(t, Plan::Single(Attack::Strike));
        reach(t, strike);
        t.rest(strike);
    }),
    ("moves-own", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        let mut keep = |steps: &[Step], name: &str| {
            let mut s = Series::default();
            for (to, &step) in s.0.iter_mut().zip(steps) {
                *to = Some(step);
            }
            t.g.keep_own(s, name, None).unwrap();
        };
        keep(
            &[HIT, HIT, LOW],
            "Two high and one low for the knights of the castle",
        );
        keep(&[HIT, HIT], "");
        keep(&[Step::Guard(Defense::Parry(0)), HIT], "Careful");
        moves(t);
        t.click(button(5606));
    }),
    ("moves-nothing", "world", Fill::Plain, |t| {
        moves(t);
        t.over(Id::Field(Field::Search(WIN)));
        t.push(LEFT);
        for c in ["x", "y", "z"] {
            t.letter(Dik::K, c);
        }
    }),
    ("moves-other", "world fight", Fill::Full, |t| {
        moves(t);
        t.click(button(5001));
    }),
    ("defenses", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        own(t, Dik::L);
    }),
    ("defenses-tip", "world fight", Fill::Full, |t| {
        near(&mut t.g);
        own(t, Dik::L);
        t.g.choose_habit_for(Against::Missiles, Habit::Auto(Reaction::Dodge));
        t.g.choose_habit_for(Against::Teeth, Habit::Never);
        t.wait(100);
        t.rest(button(5821));
    }),
    ("defenses-other", "world", Fill::Plain, |t| {
        own(t, Dik::L);
        t.click(button(5001));
    }),
    ("powers", "world", Fill::Full, |t| own(t, Dik::K)),
    ("powers-plain", "world fight", Fill::Plain, |t| {
        own(t, Dik::K)
    }),
    ("powers-down", "world fight", Fill::Full, |t| {
        t.g.units[1].f.wounds = 40;
        own(t, Dik::K);
        t.click(button(5001));
    }),
    ("moves-down", "world fight", Fill::Full, |t| {
        t.g.units[1].f.wounds = 40;
        moves(t);
        t.click(button(5001));
    }),
];
/// A foe within arm's reach is the target.
fn near(g: &mut Gate) {
    let foe = g.team();
    let [x, y, z] = g.units[0].at;
    g.units[foe].at = [x + 45., y, z];
    g.units[foe].engaged = true;
    g.target = Some(foe);
}
#[test]
fn three_strikes_are_four_clicks_and_strike_three_times() {
    // Not with every thing there is in the bag: its weight makes blows harder.
    let mut t = Table::with("world fight", Fill::Plain, near);
    let foe = t.g.target.unwrap();
    // Only these two act. Anybody else would come close, fell the foe or fall
    // himself, and each of it changes what the later strikes need.
    for i in (1..t.g.units.len()).filter(|&i| i != foe) {
        t.g.units[i].acted = true;
        if i >= t.g.team() {
            t.g.units[i].at[1] += 4_000.;
        }
    }
    moves(&mut t);
    for n in 1..=3 {
        plus(&mut t, Attack::Strike);
        assert_eq!(row(&t), vec![HIT; n]);
    }
    let dice: Vec<_> = (t.g.ui.screen.windows.moves.row.beats.iter())
        .map(|b| b.roll.value())
        .collect();
    assert!(dice[0] > dice[1] && dice[1] > dice[2], "{dice:?}");
    t.click(button(STRIKE));
    let left = t.g.rules.queue.len();
    assert_eq!(left, 2, "{}", t.g.note);
    let round = t.g.round;
    let struck = |t: &Table| {
        let mine = |line: &&String| line.starts_with("Christof   Strike   ");
        t.g.history.iter().filter(mine).count()
    };
    for _ in 0..40 {
        // No wound of the round makes the later strikes impossible.
        for i in [0, foe] {
            t.g.units[i].f.wounds = 0;
            t.g.units[i].condition.crippled = 0;
        }
        t.wait(400);
        if struck(&t) == 3 {
            break;
        }
        let told = t.g.history.iter().rev().take(24).rev();
        let told: Vec<_> = told.collect();
        assert_eq!(t.g.round, round, "all in the same round: {told:#?}");
        t.key(Dik::RETURN);
    }
    assert_eq!(struck(&t), 3);
}
/// A row out of reach walks there first, as a single strike does. The strikes
/// are declared where the way ends.
#[test]
fn a_row_walks_to_its_foe_like_a_single_strike() {
    let mut t = Table::with("world fight", Fill::Plain, near);
    let foe = t.g.target.unwrap();
    let from = t.g.units[0].at;
    t.g.units[foe].at[0] = from[0] + 6. * crate::gate::METRE;
    t.g.remaining = 10. * crate::gate::METRE;
    for i in (1..t.g.units.len()).filter(|&i| i != foe) {
        t.g.units[i].acted = true;
        t.g.units[i].at[1] += 4_000.;
    }
    moves(&mut t);
    plus(&mut t, Attack::Strike);
    plus(&mut t, Attack::Strike);
    let heard = crate::gate::ui::look::words::listen(|| t.frame());
    assert!(
        heard.iter().any(|s| s.whole.contains("a walk of")),
        "{heard:#?}"
    );
    assert_eq!(off(&t, button(STRIKE)), None);
    t.click(button(STRIKE));
    assert!(t.g.walk.is_some(), "{}", t.g.note);
    assert!(t.g.rules.queue.is_empty(), "nothing is declared on the way");
    for _ in 0..40 {
        t.wait(100);
        if t.g.walk.is_none() {
            break;
        }
    }
    assert_eq!(t.g.rules.queue.len(), 1, "{}", t.g.note);
    assert_ne!(t.g.units[0].at, from);
    // Farther than the legs carry it is refused, and the button says why.
    let mut t = Table::with("world fight", Fill::Plain, near);
    t.g.units[foe].at[0] = from[0] + 60. * crate::gate::METRE;
    moves(&mut t);
    plus(&mut t, Attack::Strike);
    plus(&mut t, Attack::Strike);
    let why = off(&t, button(STRIKE)).expect("too far");
    assert!(why.contains("Move within reach"), "{why}");
}
/// Three equal strikes are one picture with their number on it.
#[test]
fn the_bar_tells_how_often_a_kept_move_strikes() {
    use crate::gate::ui::view::bar;
    let mut t = Table::duel();
    let tiles = [[HIT, HIT, HIT], [HIT, HIT, LOW]]
        .map(|[a, b, c]| Tile::Skill(Plan::Series(Series([Some(a), Some(b), Some(c), None]))));
    t.g.settings.slots[CUSTOM - 1] = tiles.to_vec();
    t.click(bar::tab(4));
    t.wait(100);
    let cells = bar::view(&t.g, &t.g.ui.screen).cells;
    let of = |tile| cells.iter().find(|c| c.tile == tile).unwrap();
    let told = tiles.map(|tile| (of(tile).times, of(tile).second.is_some()));
    assert_eq!(told, [(3, false), (0, true)]);
    // Its tooltip has the chance of every strike, and its name only once.
    let tip = bar::tip(&t.g, of(tiles[0]).id, false).unwrap();
    let Plan::Series(row) = (match tiles[0] {
        Tile::Skill(plan) => plan,
        _ => unreachable!(),
    }) else {
        unreachable!()
    };
    let steps = t.g.drafted_figures(row);
    for (n, beat) in steps.iter().enumerate() {
        let chance = beat.roll.percent().unwrap();
        let there = tip.rows.iter().any(|r| {
            matches!(r, Row::Compare { label, then, .. }
                if label.starts_with(&format!("{}. ", n + 1)) && *then == chance)
        });
        assert!(there, "{n}: {chance} in {tip:#?}");
    }
    let twice = |r: &Row| matches!(r, Row::Text(s) if *s == tip.title);
    assert!(!tip.rows.iter().any(twice), "{tip:#?}");
    // And it is painted whole.
    t.rest(of(tiles[0]).id);
    let said = crate::gate::ui::look::words::listen(|| t.frame());
    for (n, beat) in steps.iter().enumerate() {
        let [name, chance] = [format!("{}. ", n + 1), beat.roll.percent().unwrap()];
        let whole = |l: &str| said.iter().any(|s| s.shown == s.whole && s.whole == l);
        let named = said.iter().find(|s| s.whole.starts_with(&name)).unwrap();
        assert!(whole(&named.whole) && whole(&chance), "{named:?}, {chance}");
    }
}
/// The chance of every step is seen before the order, also in a small window.
#[test]
fn every_step_shows_its_chance_at_any_size() {
    for shape in [
        ((1920, 1080), 200),
        ((2560, 1600), 150),
        ((2560, 1600), 100),
    ] {
        let mut t = Table::shaped("world fight", Fill::Full, shape, near);
        moves(&mut t);
        plus(&mut t, Attack::Strike);
        plus(&mut t, Attack::Strike);
        t.wait(200);
        let steps = t.g.ui.screen.windows.moves.row.steps;
        let chances: Vec<_> = (t.g.drafted_figures(steps).iter())
            .filter_map(|b| b.roll.percent())
            .collect();
        assert_eq!(chances.len(), 2);
        let said = crate::gate::ui::look::words::listen(|| t.frame());
        for c in chances {
            let there = said.iter().any(|s| s.shown.starts_with(&c));
            assert!(there, "{c} at {shape:?}");
        }
    }
}
/// The dice of the row are the dice of the order, for every row the rules take.
#[test]
fn the_row_shows_the_dice_that_are_rolled() {
    let t = Table::duel();
    let parry = Step::Guard(Defense::Parry(0));
    let mut taken = 0;
    for steps in [
        vec![HIT, HIT],
        vec![HIT, HIT, HIT],
        vec![HIT, LOW],
        vec![parry, HIT],
        vec![parry, Step::Attack(Attack::Riposte, None)],
        vec![parry, Step::Guard(Defense::Dodge(0))],
    ] {
        let mut s = Series::default();
        for (to, step) in s.0.iter_mut().zip(steps) {
            *to = Some(step);
        }
        let Ok(rolled) = t.g.combined_figures(Plan::Series(s)) else {
            continue;
        };
        taken += 1;
        let shown = t.g.drafted_figures(s);
        let told = |all: &[crate::gate::figures::arms::Beat]| -> Vec<_> {
            all.iter()
                .map(|b| (b.name.to_string(), b.roll.value(), b.roll.percent()))
                .collect()
        };
        assert_eq!(told(&shown), told(&rolled));
    }
    assert!(taken >= 4, "{taken}");
}
#[test]
fn steps_come_go_and_change_places() {
    let mut t = Table::duel();
    moves(&mut t);
    assert!(off(&t, button(STRIKE)).is_some(), "nothing to do yet");
    plus(&mut t, Attack::Strike);
    plus(&mut t, Attack::Limb);
    assert_eq!(row(&t), [HIT, LOW]);
    // The second step goes before the first.
    t.carry(button(5701), t.middle(button(5700)));
    t.release();
    t.wait(300);
    assert_eq!(row(&t), [LOW, HIT]);
    // A card from the list goes between them.
    let strike = card(&t, Plan::Single(Attack::Strike));
    reach(&mut t, strike);
    t.carry(strike, t.middle(button(5701)));
    t.release();
    t.wait(300);
    assert_eq!(row(&t), [LOW, HIT, HIT]);
    // The first goes by its cross, the last by the key.
    t.click(button(5704));
    assert_eq!(row(&t), [HIT, HIT]);
    t.key(Dik::BACK);
    assert_eq!(row(&t), [HIT]);
    for _ in 0..3 {
        plus(&mut t, Attack::Strike);
    }
    assert_eq!(row(&t).len(), 4);
    let full =
        t.g.ui
            .screen
            .windows
            .moves
            .spots(Plan::Single(Attack::Strike))[1];
    assert!(off(&t, full).is_some());
    t.click(full);
    assert_eq!(row(&t).len(), 4);
    pick(&mut t, button(5700), "Remove");
    assert_eq!(row(&t).len(), 3);
    t.click(button(5712));
    assert!(row(&t).is_empty());
}
/// Esc takes the menu, then what the hand holds, then the window.
#[test]
fn escape_closes_one_thing_after_the_other() {
    let mut t = large();
    moves(&mut t);
    plus(&mut t, Attack::Strike);
    plus(&mut t, Attack::Strike);
    t.click(button(5713));
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.ask.is_none() && page(&t) == Some(MOVES));
    t.menu(button(5700));
    assert!(t.g.ui.menu.is_some());
    t.key(Dik::ESCAPE);
    t.wait(200);
    assert!(t.g.ui.menu.is_none() && page(&t) == Some(MOVES));
    t.carry(button(5701), t.middle(button(5700)));
    t.key(Dik::ESCAPE);
    t.release();
    assert_eq!(row(&t), [HIT, HIT]);
    assert_eq!(page(&t), Some(MOVES));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(page(&t).is_none());
    assert_eq!(t.g.panel, Panel::World);
    // The row is still there when the page comes back.
    moves(&mut t);
    assert_eq!(row(&t), [HIT, HIT]);
}
#[test]
fn an_own_move_is_kept_named_changed_and_deleted() {
    let mut t = large();
    moves(&mut t);
    let before = customs(&t).len();
    plus(&mut t, Attack::Strike);
    assert!(off(&t, button(KEEP)).is_some(), "one step is no own move");
    plus(&mut t, Attack::Strike);
    t.click(button(5713));
    write(&mut t, "Twice");
    t.click(button(KEEP));
    assert_eq!(customs(&t).len(), before + 1, "{}", t.g.note);
    let two = *customs(&t).last().unwrap();
    let Tile::Skill(plan @ Plan::Series(s)) = two else {
        panic!("{two:?}")
    };
    assert_eq!(t.g.own_name(s), "Twice");
    // Its card uses it, goes onto the bar and back into the row.
    let id = card(&t, plan);
    reach(&mut t, id);
    pick(&mut t, id, "Put on the bar");
    assert!(t.g.own_bar().layout().find(two).is_some(), "{}", t.g.note);
    t.click(button(5712));
    pick(&mut t, id, "Change");
    assert_eq!(row(&t), [HIT, HIT]);
    plus(&mut t, Attack::Limb);
    t.click(button(KEEP));
    let three = *customs(&t).last().unwrap();
    assert_eq!(customs(&t).len(), before + 1);
    assert_ne!(three, two);
    assert!(t.g.own_bar().layout().find(two).is_none());
    assert!(t.g.own_bar().layout().find(three).is_some());
    let Tile::Skill(plan @ Plan::Series(s)) = three else {
        panic!("{three:?}")
    };
    assert_eq!(t.g.own_name(s), "Twice");
    let id = card(&t, plan);
    reach(&mut t, id);
    pick(&mut t, id, "Rename");
    write(&mut t, "Thrice");
    assert_eq!(t.g.own_name(s), "Thrice");
    let id = card(&t, plan);
    pick(&mut t, id, "Delete");
    t.key(Dik::ESCAPE);
    assert!(customs(&t).contains(&three), "Esc keeps it");
    pick(&mut t, id, "Delete");
    t.key(Dik::RETURN);
    t.wait(300);
    assert!(!customs(&t).contains(&three));
    assert!(t.g.own_bar().layout().find(three).is_none());
}
/// A longer row built on from one that was just kept does not take its place.
#[test]
fn a_kept_move_stays_when_the_row_grows() {
    let mut t = large();
    moves(&mut t);
    let before = customs(&t).len();
    plus(&mut t, Attack::Strike);
    plus(&mut t, Attack::Strike);
    t.click(button(5713));
    write(&mut t, "Twice");
    t.click(button(KEEP));
    t.wait(64);
    assert!(off(&t, button(KEEP)).is_some(), "it stands there already");
    plus(&mut t, Attack::Strike);
    t.click(button(KEEP));
    assert_eq!(customs(&t).len(), before + 2, "{}", t.g.note);
    let names = customs(&t).into_iter().rev().take(2).map(|own| match own {
        Tile::Skill(Plan::Series(s)) => t.g.own_name(s),
        other => panic!("{other:?}"),
    });
    let names: Vec<_> = names.collect();
    assert_eq!(names[1], "Twice");
    assert_ne!(names[0], "Twice");
}
/// A small window has no field for the name. There the button asks for it.
#[test]
fn a_small_window_asks_for_the_name() {
    let mut t = Table::duel();
    moves(&mut t);
    let before = customs(&t).len();
    for name in ["Twice", ""] {
        plus(&mut t, Attack::Strike);
        plus(
            &mut t,
            if name.is_empty() {
                Attack::Limb
            } else {
                Attack::Strike
            },
        );
        t.click(button(KEEP));
        assert!(t.g.ui.ask.is_some());
        t.key(Dik::ESCAPE);
        assert!(t.g.ui.ask.is_none() && page(&t) == Some(MOVES));
        t.click(button(KEEP));
        write(&mut t, name);
        let Some(&Tile::Skill(Plan::Series(s))) = customs(&t).last() else {
            panic!("nothing kept: {}", t.g.note)
        };
        let steps = s.name();
        let told = if name.is_empty() { &steps } else { name };
        assert_eq!(t.g.own_name(s), told);
        t.click(button(5712));
    }
    assert_eq!(customs(&t).len(), before + 2);
}
/// The interface file of a build without names, and one with them.
#[test]
fn combined_moves_of_older_builds_are_there() {
    let mut t = Table::duel();
    let two = Series([Some(HIT), Some(LOW), None, None]);
    t.g.keep_own(two, "Mine", None).unwrap();
    let mut file = serde_json::to_value(&t.g.settings).unwrap();
    let read = |v: &serde_json::Value| -> crate::gate::interface::Settings {
        serde_json::from_value(v.clone()).unwrap()
    };
    assert!(read(&file) == t.g.settings);
    file.as_object_mut().unwrap().remove("own_names").unwrap();
    t.g.settings = read(&file);
    moves(&mut t);
    let id = card(&t, Plan::Series(two));
    reach(&mut t, id);
    assert_eq!(t.g.own_name(two), two.name());
}
/// Every key and button of the old pages leads to the new one.
#[test]
fn the_old_pages_open_the_new_ones() {
    let mut t = Table::duel();
    t.g.ui.wire.probe = None;
    for (old, new) in [
        (Panel::Maneuvers(0), MOVES),
        (Panel::Maneuvers(1), DEFENSES),
        (Panel::Maneuvers(2), MOVES),
        (Panel::Maneuvers(3), POWERS),
        (Panel::Maneuvers(4), MOVES),
    ] {
        t.g.told(&t.h, Action::Open(old));
        t.wait(300);
        assert_eq!(page(&t), Some(new), "{old:?}");
        assert_eq!(t.g.panel, Panel::World);
        t.key(Dik::ESCAPE);
        t.wait(300);
    }
}
/// The shield of the dock leads to its page. The button beside the note and the
/// key of the old planner combine moves on the screen itself.
#[test]
fn the_screen_leads_to_the_pages() {
    use crate::gate::ui::view::{arms::GUARD, line::PLAN};
    let linking = |t: &Table| page(t).is_none() && t.g.hud.world.chain.is_some();
    let mut t = Table::duel();
    t.g.ui.wire.probe = None;
    t.over(GUARD);
    t.push(RIGHT);
    t.wait(300);
    assert_eq!(page(&t), Some(DEFENSES));
    t.key(Dik::ESCAPE);
    t.wait(300);
    t.chord(Dik::LCONTROL, Dik::K);
    t.wait(300);
    assert!(linking(&t), "{}", t.g.note);
    t.chord(Dik::LCONTROL, Dik::K);
    t.wait(300);
    assert!(!linking(&t) && page(&t).is_none());
    t.click(PLAN);
    t.wait(300);
    assert!(linking(&t), "{}", t.g.note);
}
/// A click on a card strikes, a pull lays an own move onto a place of the bar.
#[test]
fn a_card_strikes_and_goes_onto_the_bar() {
    let mut t = large();
    t.g.settings.locked = false;
    let two = Series([Some(HIT), Some(LOW), None, None]);
    t.g.keep_own(two, "Mine", None).unwrap();
    moves(&mut t);
    let id = card(&t, Plan::Series(two));
    reach(&mut t, id);
    t.carry(id, t.middle(Id::Bar(3)));
    t.release();
    t.wait(300);
    let place = t.g.bar_picture().get(3).cloned();
    assert_eq!(place, Some(Tile::Skill(Plan::Series(two))), "{}", t.g.note);
    assert!(row(&t).is_empty());
    let id = card(&t, Plan::Single(Attack::Strike));
    t.over(button(5601));
    t.click(button(5601));
    reach(&mut t, id);
    assert!(off(&t, id).is_none());
    t.click(id);
    t.wait(400);
    assert_eq!(t.g.armed, Some(Attack::Strike), "{}", t.g.note);
    // It aims as a place of the bar does: the click on the foe strikes.
    let foe = t.g.target.unwrap();
    let on = Id::Act(Action::Target(foe));
    let spots = t.g.ui.spots.iter().filter(|s| s.id == on);
    let mut middles = spots.map(|s| [s.rect[0] + s.rect[2] / 2., s.rect[1] + s.rect[3] / 2.]);
    let at = middles.find(|&at| t.at(at) == on);
    t.to(at.expect("the foe or his portrait is not covered"));
    t.push(LEFT);
    t.wait(400);
    let struck =
        t.g.history
            .iter()
            .any(|l| l.starts_with("Christof   Strike   "));
    assert!(struck, "{} {:?}", t.g.note, t.g.history.last());
}
#[test]
fn of_another_member_the_pages_are_only_read() {
    let mut t = Table::duel();
    moves(&mut t);
    let before = t.g.history.len();
    let armed = t.g.armed;
    t.click(button(5001));
    assert_ne!(t.g.ui.screen.windows.frame.who, Person::Christof);
    let strike = card(&t, Plan::Single(Attack::Strike));
    reach(&mut t, strike);
    t.click(strike);
    t.over(strike);
    let _ = line(&mut t, strike, "Put on the bar");
    let menu = t.g.ui.menu.as_ref().unwrap();
    assert!(menu.rows.iter().all(|r| r.off.is_some()));
    t.key(Dik::ESCAPE);
    assert!(page(&t) == Some(MOVES) && row(&t).is_empty());
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert_eq!((t.g.history.len(), t.g.armed), (before, armed));
}
/// The attacked member answers as it stands here, so the setting is seen and
/// changed on the page of everybody. Willpower stays with the one who leads.
#[test]
fn the_defenses_are_set_on_any_page() {
    let mut t = Table::duel();
    t.g.choose_habit(Habit::Ask);
    own(&mut t, Dik::L);
    t.click(button(5001));
    let who = t.g.ui.screen.windows.frame.who;
    assert_ne!(who, t.g.campaign.party.lead);
    assert!(off(&t, button(5800)).is_none());
    t.click(button(5802));
    assert_eq!(t.g.keys.habit_for(Against::Weapons), Habit::Never);
    t.click(button(5821));
    t.click(button(5801));
    let now = t.g.keys.habit_for(Against::Weapons);
    assert_eq!(now, Habit::Auto(Reaction::Dodge));
    let there = |t: &Table, id| t.g.ui.spots.iter().any(|s| s.id == id);
    assert!(!there(&t, button(5850)));
    t.click(button(5000));
    lower(&mut t, button(5850));
    assert_eq!(t.g.ui.screen.windows.frame.who, t.g.campaign.party.lead);
}
#[test]
fn a_power_is_found_used_and_put_on_the_bar() {
    let mut t = Table::duel();
    own(&mut t, Dik::K);
    let cards = |t: &Table| -> Vec<Id> {
        let rows = t.g.ui.spots.iter().map(|s| s.id);
        rows.filter(|id| matches!(id, Id::Row(crate::gate::ui::spot::List::Powers, _)))
            .collect()
    };
    let all = cards(&t).len();
    t.click(button(5402));
    let ready = cards(&t);
    assert!(!ready.is_empty() && ready.len() < all);
    // The one that burns blood for strength or the like: used at once.
    let first = ready[0];
    // The sheet beside the list tells of it, so nothing covers its neighbours.
    t.rest(first);
    assert!(!t.tip());
    pick(&mut t, first, "Use now");
    assert!(page(&t).is_none() || !t.g.note.is_empty());
}
#[test]
fn defenses_are_chosen_for_each_kind_of_attack() {
    let mut t = Table::duel();
    t.g.choose_habit(Habit::Ask);
    own(&mut t, Dik::L);
    let habit = |t: &Table, to| t.g.keys.habit_for(to);
    // Weapons: by itself, with a parry.
    t.click(button(5820));
    assert_eq!(t.g.keys.wished(Against::Weapons), Some(Reaction::Parry));
    assert_eq!(habit(&t, Against::Weapons), Habit::Ask, "it still asks");
    t.click(button(5801));
    assert_eq!(habit(&t, Against::Weapons), Habit::Auto(Reaction::Parry));
    // Teeth: never, by the heart. The others still ask.
    t.click(button(5820 + 4 * 3 + 3));
    assert_eq!(habit(&t, Against::Teeth), Habit::Never);
    assert_eq!(habit(&t, Against::Missiles), Habit::Ask);
    // What cannot be done says why and changes nothing.
    let shut = (0..16u16).find(|n| off(&t, button(5820 + n)).is_some());
    if let Some(n) = shut {
        let all = Against::ALL.map(|to| habit(&t, to));
        t.click(button(5820 + n));
        assert_eq!(all, Against::ALL.map(|to| habit(&t, to)));
    }
    pick(&mut t, button(5840), "The same for every kind of attack");
    for to in Against::ALL {
        assert_eq!(habit(&t, to), Habit::Auto(Reaction::Parry));
    }
    assert_eq!(t.g.keys.habit(), Habit::Auto(Reaction::Parry));
    // The shield of the dock asks again, for all of them.
    t.g.choose_habit(Habit::Ask);
    t.wait(100);
    assert_eq!(habit(&t, Against::Teeth), Habit::Ask);
}
/// The fight does what the page says, for the kind of attack that comes.
#[test]
fn an_attack_gets_the_answer_of_its_kind() {
    for (to, habit, asks) in [
        (0, Habit::Never, false),
        (1, Habit::Never, true),
        (0, Habit::Auto(Reaction::Dodge), false),
        (1, Habit::Auto(Reaction::Dodge), true),
        (0, Habit::Ask, true),
    ] {
        let mut t = Table::duel();
        t.g.choose_habit(Habit::Ask);
        let foe = t.g.target.unwrap();
        t.g.phase = Phase::Enemy;
        t.g.turn = t.g.order.iter().position(|&i| i == foe).unwrap();
        t.g.units[0].acted = false;
        let kind = t.g.against_kind(foe, Attack::Strike);
        let other = Against::ALL.into_iter().find(|&k| k != kind).unwrap();
        t.g.choose_habit_for([kind, other][to], habit);
        t.g.enemy_attack(&t.h);
        // The foe chose its attack itself; the test wants the plain one.
        if t.g.against_kind(foe, t.g.maneuver()) != kind {
            continue;
        }
        assert_eq!(t.g.phase == Phase::React, asks, "{to} {habit:?}");
    }
}
/// The question of the fight starts at the first choice of the page.
#[test]
fn the_question_offers_the_first_choice() {
    use crate::gate::ui::view::{State, choice};
    let mut t = Table::new("world reaction");
    let kind = t.g.against_kind(t.g.current(), t.g.maneuver());
    for (first, defense) in [
        (Reaction::Dodge, Defense::Dodge(0)),
        (Reaction::Parry, Defense::Parry(0)),
        (Reaction::Dodge, Defense::Dodge(0)),
    ] {
        t.g.choose_habit_for(kind, Habit::Ask);
        t.g.choose_first(kind, first);
        assert_eq!(t.g.keys.habit_for(kind), Habit::Ask);
        let v = choice::view(&t.g, &State::default()).unwrap();
        let hot = &v.rows[v.hot.unwrap()];
        if v.rows
            .iter()
            .any(|r| r.act == Action::Defend(defense) && r.off.is_none())
        {
            assert_eq!(hot.act, Action::Defend(defense));
        }
    }
}
#[test]
fn willpower_is_spent_from_the_page() {
    let mut t = Table::duel();
    own(&mut t, Dik::L);
    let left = |t: &Table| t.g.willpower_figure(0).value();
    let before = left(&t);
    lower(&mut t, button(5850));
    let shut = off(&t, button(5850));
    t.click(button(5850));
    t.wait(200);
    assert_eq!(shut.is_none(), left(&t) != before, "{shut:?} {}", t.g.note);
}
/// Time of one picture of each page, with what is read for it.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    for (name, keys) in [
        ("powers", &[Dik::K][..]),
        ("moves", &[Dik::LSHIFT, Dik::K]),
        ("defenses", &[Dik::L]),
    ] {
        let mut t = Table::shaped("world fight", Fill::Full, ((2560, 1600), 100), near);
        t.wait(200);
        let time = |t: &mut Table| {
            let mut best = f64::MAX;
            for _ in 0..300 {
                t.now += FRAME;
                t.g.clock(t.now);
                let from = std::time::Instant::now();
                t.g.update(&t.h, &mut t.input, FRAME);
                t.see();
                best = best.min(from.elapsed().as_secs_f64() * 1e3);
            }
            best
        };
        t.g.ui.wire.probe = None;
        let without = time(&mut t);
        if let [with, key] = keys {
            t.chord(*with, *key);
        } else {
            t.key(keys[0]);
        }
        t.wait(400);
        if name == "moves" {
            for _ in 0..3 {
                plus(&mut t, Attack::Strike);
            }
        }
        let whole = time(&mut t);
        println!(
            "{name}: screen {without:.3} ms, with the page {whole:.3} ms, page {:.3} ms",
            whole - without
        );
    }
}
#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
