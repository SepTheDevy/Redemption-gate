use super::*;
use relics::tests::{Script, Watch, fight, logged, probe, styles::style};
use resume::tests::{refused, reloaded};
use tactics::Grip;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const FREE: f32 = 6. * METRE;

/// Blows of these tests land and draw no blood.
fn soft() -> Watch {
    probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0)),
        ..Default::default()
    })
}
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Christof with so many sapphires has just struck. 6 m of his turn are left.
fn struck(n: usize, foes: &[Kind]) -> (Gate, Handle, Watch) {
    let (mut g, h) = fight(foes);
    style(&mut g, &h, 0, Family::Sapphire, n);
    g.remaining = FREE;
    let watch = soft();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    (g, h, watch)
}
fn walk(g: &mut Gate, h: &Handle, to: Pos) -> bool {
    let sets_out = g.walk_to(h, HERO, to, Goal::Ground);
    for _ in 0..400 {
        if g.walk.is_none() {
            break;
        }
        g.advance(h, 50);
    }
    assert!(g.walk.is_none());
    sets_out
}
/// The foe strikes at Christof, who has only what he kept.
fn blow(g: &mut Gate, h: &Handle, who: usize, kind: Attack) -> Defense {
    g.phase = Phase::Enemy;
    g.turn = g.order.iter().position(|&i| i == who).unwrap();
    g.swing(h, who, HERO, kind);
    let guard = g.pending.as_ref().unwrap().defense;
    settle(g, h);
    guard
}
fn kept(g: &Gate) -> u32 {
    g.units[HERO].condition.relics.styles.dodge
}

#[test]
fn the_rest_of_the_movement_is_walked_after_the_attack_and_nothing_else_is_done() {
    let (mut g, h, _w) = struck(3, &[SWORD]);
    assert!(g.phase == Phase::Player && g.hero().acted && g.walks_on() && g.movable());
    assert!(
        g.note.starts_with("Walk on or end your turn with"),
        "{}",
        g.note
    );
    assert!(logged(&g, "6.0 m left to walk"));
    assert_eq!(g.parting_words(), ["You can still walk 6.0 m."]);
    // No second action of any kind.
    assert!(!g.possible(Attack::Strike, 2) && !g.can_guard(DODGE, 0));
    assert!(!g.can_plan(Plan::Single(Attack::Strike)) && !g.can_plan(Plan::Run));
    assert!(walk(&mut g, &h, [0., -2. * METRE, 0.]));
    assert!(g.hero().at[1] < -1.5 * METRE);
    assert!(
        (g.remaining - 4. * METRE).abs() < 0.3 * METRE,
        "{}",
        g.remaining
    );
    assert!(g.phase == Phase::Player && g.current() == HERO && g.walks_on());
    // The last step ends the turn by itself.
    let me = g.hero().person;
    assert!(walk(&mut g, &h, [-290., -2. * METRE, 0.]));
    assert!(g.turn == 1 && g.hero().person != me, "the turn is over");
}

#[test]
fn two_stones_a_companion_without_them_and_no_movement_leave_the_turn_as_it_was() {
    let (mut g, h, _w) = struck(2, &[SWORD]);
    assert!(g.phase == Phase::Player && g.note.starts_with("Action spent."));
    assert!(!g.movable() && g.parting_words().is_empty());
    assert!(!walk(&mut g, &h, [0., -METRE, 0.]) && g.turn == 0);
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 0, Family::Sapphire, 5);
    let _w = soft();
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(g.note.starts_with("Action spent.") && !g.movable());
    assert!(!logged(&g, "left to walk"));
    g.end_turn();
    assert_eq!(g.turn, 1);
}

#[test]
fn a_companion_walks_on_as_well() {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 1, Family::Sapphire, 3);
    g.units[2].at = [40., 25., 0.];
    let him = g.units[1].person;
    g.end_turn();
    assert_eq!(g.hero().person, him);
    let _w = soft();
    g.target = Some(2);
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    assert!(g.walks_on() && g.remaining > METRE);
    g.end_turn();
    assert!(!g.walks_on());
    g.units
        .iter()
        .for_each(|u| assert!(u.acted || u.person.is_none()));
}

#[test]
fn a_series_a_run_a_late_and_a_returned_turn_earn_no_walk() {
    let spoil: [fn(&mut Gate); 5] = [
        |g| g.rules.first = 2,
        |g| g.sprint = true,
        |g| g.units[HERO].condition.powers.late = true,
        |g| g.units[HERO].condition.relics.kept = g.round,
        |g| g.rules.guard_step = 2,
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = fight(&[SWORD]);
        style(&mut g, &h, 0, Family::Sapphire, 5);
        g.remaining = FREE;
        spoil(&mut g);
        let _w = soft();
        g.attack(&h, Attack::Strike);
        settle(&mut g, &h);
        assert!(!g.walks_on(), "case {n}");
        assert!(!logged(&g, "left to walk"), "case {n}");
    }
}

#[test]
fn a_hold_a_fall_and_wounds_stop_the_walk_and_the_turn_can_still_end() {
    let spoil: [fn(&mut Gate); 3] = [
        |g| {
            g.rules.grip = Some(Grip {
                foe: 2,
                holder: 2,
                clinch: true,
            })
        },
        |g| g.units[HERO].condition.prone = true,
        |g| g.units[HERO].f.mods.speed_divisor = 0,
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h, _w) = struck(5, &[SWORD]);
        assert!(g.walks_on());
        spoil(&mut g);
        assert!(!g.movable(), "case {n}");
        assert!(!walk(&mut g, &h, [0., -METRE, 0.]));
        g.end_turn();
        assert_eq!(g.turn, 1, "case {n}");
    }
}

#[test]
fn the_last_foe_falls_and_the_fight_is_simply_over() {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 0, Family::Sapphire, 5);
    g.remaining = FREE;
    let _w = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (true, false, 40)),
        ..Default::default()
    });
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    for _ in 0..30 {
        if g.phase == Phase::Explore {
            break;
        }
        choice::tests::step(&mut g, &h);
    }
    assert_eq!(g.phase, Phase::Explore);
    assert!(!g.walks_on() && g.movable() && kept(&g) == 0);
}

#[test]
fn a_turn_that_ends_clear_of_foes_keeps_a_dodge_against_one_close_blow() {
    let (mut g, h, _w) = struck(5, &[SWORD, SWORD]);
    assert_eq!(g.parting_words()[1], "A foe within 5 m. You keep no Dodge.");
    assert!(walk(&mut g, &h, [-5.2 * METRE, 0., 0.]));
    assert_eq!(
        g.parting_words()[1..],
        ["You keep a Dodge for the next close blow."]
    );
    g.end_turn();
    let me = |g: &Gate| {
        (0..2)
            .find(|&i| g.units[i].person == Some(Person::Christof))
            .unwrap()
    };
    assert_eq!(g.units[me(&g)].condition.relics.styles.dodge, 2);
    assert!(logged(&g, "Keeps a Dodge for the next close blow"));
    reloaded(&mut g);
    if me(&g) != HERO {
        g.take_control(me(&g));
    }
    assert_eq!(g.guard, Defense::None);
    let f = g.defending(2, HERO, DODGE);
    let full = (
        f.defense_pool(DODGE),
        f.defense_difficulty(DODGE, Attack::Strike),
    );
    let told = g.kept_dodge(2, Attack::Strike);
    assert_eq!((told.0 + 2, told.1), (full.0, (full.1 + 2).min(10)));
    for i in [2, 3] {
        g.units[i].at = [g.hero().at[0] + 40., g.hero().at[1], 0.];
    }
    // A shot goes by without it.
    assert_eq!(blow(&mut g, &h, 2, Attack::Shot), Defense::None);
    assert_eq!(kept(&g), 2);
    assert_eq!(blow(&mut g, &h, 2, Attack::Strike), DODGE);
    assert!(logged(&g, "The kept Dodge meets the blow"));
    assert_eq!(kept(&g), 0);
    // The second attacker meets nothing.
    assert_eq!(blow(&mut g, &h, 3, Attack::Strike), Defense::None);
}

#[test]
fn the_edge_of_five_metres_a_sleeper_and_a_forbidding_state_decide_the_dodge() {
    let (mut g, _, _w) = struck(5, &[SWORD, SWORD]);
    let place = |g: &mut Gate, m: f32| {
        for i in [2, 3] {
            g.units[i].at = [m * METRE, 0., 0.];
        }
    };
    place(&mut g, 5.);
    assert!(g.parting().unwrap().is_err());
    place(&mut g, 5.05);
    assert_eq!(g.parting(), Some(Ok(())));
    // Out of the fight, down for good or unseen, nobody is a threat.
    g.units[3].at = [METRE, 0., 0.];
    assert!(g.parting().unwrap().is_err());
    g.units[3].engaged = false;
    assert_eq!(g.parting(), Some(Ok(())));
    // Four stones are the walk alone.
    let (mut g, _, _w) = struck(4, &[SWORD]);
    place_one(&mut g, 9.);
    assert!(g.parting().is_none());
    g.end_turn();
    assert!(!logged(&g, "Keeps a Dodge"));
    // A piece that forbids it wins.
    let (mut g, _, _w) = struck(5, &[SWORD]);
    place_one(&mut g, 9.);
    let _no = probe(Script {
        refuses: Some("No."),
        ..Default::default()
    });
    assert_eq!(
        g.parting(),
        Some(Err("You cannot dodge now. You keep no Dodge."))
    );
    g.end_turn();
    assert!(!logged(&g, "Keeps a Dodge"));
}
fn place_one(g: &mut Gate, m: f32) {
    g.units[2].at = [m * METRE, 0., 0.];
}

#[test]
fn the_kept_dodge_ends_with_the_next_own_turn_and_never_replaces_a_guard() {
    let (mut g, _h) = fight(&[SWORD]);
    style(&mut g, &_h, 0, Family::Sapphire, 5);
    let mark = |g: &mut Gate, n| g.units[HERO].condition.relics.styles.dodge = n;
    mark(&mut g, 2);
    g.units[HERO].acted = true;
    g.guard = Defense::Block(0);
    g.raise_kept(Attack::Strike);
    assert!(g.guard == Defense::Block(0) && kept(&g) == 2);
    g.guard = Defense::None;
    // The next round, before and after he had his say.
    g.round = 3;
    assert!(!g.keeps_dodge(Attack::Strike));
    g.units[HERO].acted = false;
    assert!(g.keeps_dodge(Attack::Strike) && g.keeps_dodge(Attack::Tackle));
    assert!(!g.keeps_dodge(Attack::Crush) && !g.keeps_dodge(Attack::Shot));
    g.round = 4;
    assert!(!g.keeps_dodge(Attack::Strike), "too old");
    g.round = 3;
    (g.order, g.turn, g.phase) = (vec![2, 0, 1], 0, Phase::Enemy);
    g.end_turn();
    assert!(g.phase == Phase::Player && kept(&g) == 0);
}

#[test]
fn a_save_between_attack_and_walk_goes_on_and_a_mark_from_the_future_is_refused() {
    let (mut g, h, _w) = struck(5, &[SWORD]);
    reloaded(&mut g);
    assert!(g.walks_on() && g.remaining == FREE);
    assert!(walk(&mut g, &h, [0., -METRE, 0.]));
    reloaded(&mut g);
    assert!(g.walks_on());
    for n in 0..2 {
        let own = g.units[HERO].condition.relics.styles.clone();
        let s = &mut g.units[HERO].condition.relics.styles;
        *[&mut s.walk, &mut s.dodge][n] = 3;
        assert!(refused(&g), "{n}");
        g.units[HERO].condition.relics.styles = own;
    }
    assert!(!refused(&g));
}
