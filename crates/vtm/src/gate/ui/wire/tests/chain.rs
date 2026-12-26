//! Several moves in one turn, chosen with clicks on the foes themselves.
use super::*;
use crate::gate::{
    Attack, HERO,
    figures::hundredths,
    ui::queue::SPENT,
    ui::view::{
        choice::row,
        line::{self, PLAN},
    },
    ui::world::{Deed, Pointed},
};

fn count(t: &Table) -> Option<usize> {
    let c = t.g.hud.world.chain.as_ref()?;
    Some(c.steps().count())
}
/// A foe in reach and the moves about to be chosen.
fn begun() -> (Table, usize, Point) {
    let mut t = Table::duel();
    t.wait(400);
    let (foe, at) = t.foe();
    t.click(PLAN);
    assert_eq!(count(&t), Some(0), "{}", t.g.note);
    (t, foe, at)
}
fn strike(t: &mut Table, at: Point) {
    t.to(at);
    t.frame();
    t.push(LEFT);
    t.wait(DOUBLE as u32 + FRAME);
}

/// No window comes up, and a click on a foe adds a strike instead of striking.
#[test]
fn moves_are_chosen_on_the_foes_themselves() {
    let (mut t, foe, at) = begun();
    assert_eq!(t.g.panel, Panel::World);
    assert!(!t.g.ui.windows.any());
    strike(&mut t, at);
    assert_eq!(count(&t), Some(1), "{}", t.g.note);
    let alone = t.g.hud.world.chain.as_ref().unwrap().links[0];
    strike(&mut t, at);
    assert_eq!(count(&t), Some(2), "{}", t.g.note);
    let c = t.g.hud.world.chain.clone().unwrap();
    assert_eq!(c.numbers(foe), [1, 2]);
    assert!(
        c.links[0].dice.0 < alone.dice.0,
        "{:?} {alone:?}",
        c.links[0]
    );
    assert!(c.links.iter().all(|l| l.hit.is_some()));
    // The pointer tells what the next one would be.
    t.g.look_at(&t.h, Pointed::at(Action::Target(foe)));
    let aim = t.g.hud.world.aim.as_ref().expect("the foe is aimed at");
    assert!(matches!(aim.deed, Deed::Strike(_)), "{aim:?}");
    assert_eq!(aim.link.map(|l| l.0), Some(3), "{aim:?}");
    assert!(!t.g.hero().acted);
    assert_eq!(t.g.phase, Phase::Player);

    // A click on a move takes it out, the others close up.
    t.click(row(0));
    assert_eq!(count(&t), Some(1));
}

/// Enter starts all of it, and so does the button.
#[test]
fn one_press_starts_all_of_them() {
    for by_key in [true, false] {
        let (mut t, _, at) = begun();
        // Nothing chosen yet: it says what is missing and stays.
        t.key(Dik::RETURN);
        assert_eq!(count(&t), Some(0));
        strike(&mut t, at);
        strike(&mut t, at);
        assert!(!t.g.hero().acted);
        if by_key {
            t.key(Dik::RETURN);
        } else {
            t.over(row(2));
            t.push(LEFT);
        }
        assert_eq!(count(&t), None);
        let left = t.g.rules.queue.len() + usize::from(t.g.rules.extra.is_some());
        let begun = t.g.rules.first == 1 && left == 1;
        assert!(begun, "{by_key}: {}", t.g.note);
    }
}

/// Esc and the right button go back one step at a time, and no menu opens.
#[test]
fn back_takes_the_last_move_out_and_then_leaves() {
    let (mut t, _, at) = begun();
    strike(&mut t, at);
    strike(&mut t, at);
    for left in [Some(1), Some(0), None] {
        t.key(Dik::ESCAPE);
        t.frame();
        assert_eq!(count(&t), left);
        assert_eq!(t.g.panel, Panel::World);
    }
    // The word itself also leaves, and so does the button at the end.
    t.click(PLAN);
    t.click(PLAN);
    assert_eq!(count(&t), None);
    t.click(PLAN);
    strike(&mut t, at);
    t.click(row(2));
    assert_eq!(count(&t), None);
    assert!(!t.g.hero().acted);
}

/// Another turn or a question knows nothing of the moves of the last one.
#[test]
fn it_ends_with_the_turn() {
    let (mut t, _, at) = begun();
    strike(&mut t, at);
    t.over(END);
    t.push(LEFT);
    t.wait(200);
    assert_eq!(count(&t), None);
}

/// The old screen has its table.
#[test]
fn the_old_screen_keeps_the_window() {
    let mut t = Table::with("world fight", Fill::Plain, |g| g.hud.new_screen = false);
    t.g.act(&t.h, Action::Open(Panel::Planner));
    assert_eq!((t.g.panel, count(&t)), (Panel::Planner, None));
}

/// The rules let everybody act before the second move. The end of the turn, the
/// order and the row of costs all say so, and it comes.
#[test]
fn the_second_move_waits_for_everyone_and_is_seen_waiting() {
    use crate::gate::ui::view::{cost::actions, turns};
    let mut t = Table::duel();
    let (foe, _) = t.foe();
    // Nobody falls before the second move.
    t.g.units[foe].f.wounds = 0;
    t.g.units[foe].f.stamina = 9;
    let later = |t: &Table| {
        let v = turns::view(&t.g, &t.g.ui.screen).unwrap();
        v.tiles.last().filter(|l| l.small).cloned()
    };
    assert!(later(&t).is_none());
    t.g.act(&t.h, Action::Open(Panel::Planner));
    for _ in 0..2 {
        t.g.act(&t.h, Action::Against(foe, Attack::Strike));
    }
    assert_eq!(count(&t), Some(2), "{}", t.g.note);
    t.g.act(&t.h, Action::QuickAttack);
    // From the first moment the action is gone, and the name of the own blow
    // is no message.
    assert_eq!(t.g.phase, Phase::Resolve, "{}", t.g.note);
    assert_eq!(actions(&t.g), 0);
    assert_eq!(line::view(&t.g, &t.g.ui.screen).text, "");
    let tile = later(&t).expect("the second move stands in the order");
    assert!(!tile.done && !tile.acting);
    for _ in 0..400 {
        if t.g.phase != Phase::Resolve {
            break;
        }
        t.wait(50);
    }
    assert_eq!(t.g.phase, Phase::Player, "{}", t.g.note);
    assert!(t.g.note.starts_with("Your next move comes"), "{}", t.g.note);
    // Everybody has acted: now it is this one.
    for u in &mut t.g.units {
        u.acted = true;
    }
    t.g.act(&t.h, Action::End);
    assert!(t.g.following(), "{:?} {}", t.g.phase, t.g.note);
    let v = turns::view(&t.g, &t.g.ui.screen).unwrap();
    let acting: Vec<_> = v.tiles.iter().filter(|t| t.acting).collect();
    assert_eq!(acting.len(), 1);
    assert_eq!(acting[0].id, later(&t).unwrap().id);
}

/// After the action the bare floor asks for nothing.
#[test]
fn a_spent_action_is_not_told_at_the_pointer_over_the_floor() {
    let mut t = Table::duel();
    let (foe, _) = t.foe();
    t.g.units[HERO].acted = true;
    let floor = Pointed::at(Action::Move([60., 40., 0.]));
    t.g.look_at(&t.h, floor);
    assert!(t.g.hud.world.aim.is_some());
    assert_eq!(t.g.pointer_words(&t.g.ui), None);
    t.g.look_at(&t.h, Pointed::at(Action::Target(foe)));
    let said = t.g.pointer_words(&t.g.ui).expect("a foe is another matter");
    assert_eq!(said.rows[0].0, SPENT);
}

/// A foe some steps away is walked up to, and everything that is shown already
/// speaks of the place where the way ends.
#[test]
fn a_foe_out_of_reach_is_walked_up_to_first() {
    use crate::gate::METRE;
    let far = |metres: f32| {
        let (mut t, foe, _) = begun();
        for i in (1..t.g.units.len()).filter(|&i| i != foe) {
            t.g.units[i].acted = true;
            t.g.units[i].at[1] += 4_000.;
        }
        let from = t.g.units[HERO].at;
        t.g.units[foe].at = [from[0] + metres * METRE, from[1], from[2]];
        t.g.remaining = 10. * METRE;
        t.g.look_at(&t.h, Pointed::at(Action::Target(foe)));
        (t, foe)
    };
    let add = |t: &mut Table, foe| {
        let (g, h) = (&mut t.g, &t.h);
        g.act(h, Action::Against(foe, Attack::Strike));
        g.look_at(h, Pointed::at(Action::Target(foe)));
    };
    let aim = |t: &Table| t.g.hud.world.aim.clone().expect("the foe is aimed at");

    let (mut t, foe) = far(6.);
    let first = aim(&t);
    assert!(first.works() && first.warn.is_empty(), "{first:?}");
    assert!(
        first.walk.as_ref().is_some_and(|w| w.within > 1.),
        "{first:?}"
    );
    for n in 1..=2 {
        let told = hundredths(aim(&t).chance.unwrap());
        add(&mut t, foe);
        assert_eq!(count(&t), Some(n), "{}", t.g.note);
        let c = t.g.hud.world.chain.clone().unwrap();
        assert_eq!(c.why, None);
        assert_eq!(c.links[n - 1].hit, Some(told), "move {n}: {:?}", c.links);
    }
    assert!(t.g.walk.is_none(), "it only starts with the last word");
    t.key(Dik::RETURN);
    assert!(t.g.walk.is_some(), "{}", t.g.note);

    // Too far for this turn: one strike may still be the start of a walk, a
    // second one is refused with the reason, and the first stays.
    let (mut t, foe) = far(60.);
    assert_eq!(aim(&t).warn, ["Too far to strike this turn."]);
    add(&mut t, foe);
    assert_eq!(count(&t), Some(1), "{}", t.g.note);
    let next = aim(&t);
    assert!(!next.works(), "{next:?}");
    add(&mut t, foe);
    assert_eq!(count(&t), Some(1));
    assert_eq!(Some(t.g.note.as_str()), next.reason());
}
