//! Flanks, firing places and doorways in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{company, hold, play, read, scene, step};
use Resident::*;
use choice::{Ask, Pick};
use field::CrateCover;
use instinct::Intent;
use tactics::Condition;

const HALL: fn(f32) -> nav::Map = |x| nav::Map::rooms(&[(-x, x, 400.)], &[]);

/// Why each turn of this enemy ended as it did, over many whims.
fn turns(who: usize, set: impl Fn(&mut Gate), kinds: &[Kind]) -> Vec<(Why, Pos, Pos)> {
    let mut all = Vec::new();
    for seed in 1..40 {
        let (mut g, h) = scene(kinds);
        g.campaign.floor = 2;
        g.units[HERO].condition.facing = [1., 0.];
        set(&mut g);
        g.wits = wits::Wits::from_dice(seed);
        let rows = play(&mut g, &h);
        let turn = rows
            .iter()
            .rfind(|c| c.ask == Ask::Turn && c.key == 49 + who);
        if let Some(c) = turn {
            all.push((c.options[0].why, g.units[who].at, g.units[HERO].at));
        }
    }
    all
}

fn count(all: &[(Why, Pos, Pos)], why: Why) -> usize {
    all.iter().filter(|t| t.0 == why).count()
}

/// The hero shoots.
fn archer(g: &mut Gate) {
    g.campaign.bag.ranged = true;
    g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
    assert!(g.primary().bow());
}

/// This enemy has the turn, with this much way left.
fn turn(g: &mut Gate, who: usize, left: f32) {
    g.turn = g.order.iter().position(|&i| i == who).unwrap();
    g.phase = Phase::Enemy;
    g.remaining = left;
}

const PAIR: [Kind; 2] = [Kind::Szlachta, Kind::Szlachta];

fn scouts(g: &mut Gate) {
    for u in &mut g.units[1..] {
        u.role = Role::Scout;
    }
}

#[test]
fn a_busy_hero_is_taken_from_the_side_and_from_behind() {
    let faced = Condition {
        facing: [1., 0.],
        ..Default::default()
    };
    let all = turns(1, scouts, &PAIR);
    let (side, back) = (count(&all, Why::Flank), count(&all, Why::Behind));
    assert!(
        side + back >= 30 && side >= 5 && back >= 10,
        "{side} {back}"
    );
    // The other one keeps the hero's eyes.
    for (_, at, hero) in turns(2, scouts, &PAIR) {
        assert_eq!(faced.flank(at, hero), 0, "{at:?}");
    }
    for (why, at, hero) in all {
        match why {
            Why::Behind => assert_eq!(faced.flank(at, hero), 2, "{at:?}"),
            Why::Flank => assert_eq!(faced.flank(at, hero), 1, "{at:?}"),
            _ => {}
        }
        assert!(distance(at, hero) > BODY, "{at:?}");
    }
}

#[test]
fn on_the_first_floor_they_come_from_the_side_at_most() {
    let first = |g: &mut Gate| {
        scouts(g);
        g.campaign.floor = 1;
    };
    let all = turns(1, first, &PAIR);
    assert!(count(&all, Why::Flank) >= 10);
    assert_eq!(count(&all, Why::Behind), 0);
}

#[test]
fn nobody_goes_round_alone_or_without_a_mind() {
    let alone = turns(1, scouts, &[Kind::Szlachta]);
    let dead = [1, 2].map(|i| turns(i, |_| {}, &[Kind::Resident(BoneSword); 2]));
    // A guard rushes straight in.
    let post = |g: &mut Gate| g.units[1..].iter_mut().for_each(|u| u.role = Role::Guard);
    let guard = turns(1, post, &PAIR);
    for all in dead.into_iter().chain([alone, guard]) {
        assert!(all.len() >= 10);
        assert_eq!(count(&all, Why::Flank) + count(&all, Why::Behind), 0);
    }
}

#[test]
fn a_wall_covers_the_back_and_a_neighbour_the_side() {
    let wall = |g: &mut Gate| {
        let leaf = crate::gate::choice::tests::wall(-25.);
        g.map.doors.push(leaf);
        scouts(g);
    };
    let all = turns(1, wall, &PAIR);
    assert!(count(&all, Why::Flank) >= 10);
    assert_eq!(count(&all, Why::Behind), 0);
    // Nobody ends up inside another fighter.
    let crowd = [Kind::Szlachta, Kind::Szlachta, Kind::Szlachta];
    for seed in 1..20 {
        let (mut g, h) = scene(&crowd);
        g.campaign.floor = 2;
        scouts(&mut g);
        g.units[HERO].condition.facing = [1., 0.];
        g.wits = wits::Wits::from_dice(seed);
        play(&mut g, &h);
        for i in 0..g.units.len() {
            let at = g.units[i].at;
            let stand = |j: usize| g.units[j].alive() && distance(g.units[j].at, at) < 38.;
            assert!(!(0..i).any(stand), "{seed}: {i}");
        }
    }
}

/// A gunman ten metres off, with a crate beside him.
fn gunman(armed: bool) -> (Gate, Handle) {
    let (mut g, h) = scene(&[Kind::Resident(VenPistol)]);
    g.map = HALL(900.);
    g.units[1].at = [400., 0., 0.];
    let tall = g.units[1].kind.height();
    for y in [-1., 1.] {
        let block = CrateCover::block([330., 150. * y, 0.], [20., 70., tall * 0.55]);
        g.crates.push(block);
    }
    if armed {
        archer(&mut g);
    }
    g.sample_cover(&h);
    turn(&mut g, 1, 6. * METRE);
    (g, h)
}

#[test]
fn a_gunman_steps_behind_a_crate_to_shoot() {
    let kind = |g: &Gate| g.shots(1)[0];
    let (mut sheltered, mut stayed) = (0, 0);
    for seed in 1..30 {
        let (mut g, h) = gunman(true);
        g.wits = wits::Wits::from_dice(seed);
        let (k, dice) = (kind(&g), g.rng);
        if !g.take_ground(&h, 1, k) {
            stayed += 1;
            continue;
        }
        let w = g.walk.as_ref().unwrap();
        assert!(w.goal == Goal::Spot && w.who == 1);
        g.units[1].at = *w.route.back().unwrap();
        g.walk = None;
        assert!(g.clear_shot(&h, 1, g.units[1].at, HERO, k));
        sheltered += u32::from(g.cover(&h, HERO, 1) >= 2);
        // Where he stands now is good enough.
        g.sample_cover(&h);
        g.units[1].condition.moved = 0.;
        assert_eq!(g.rng, dice);
    }
    assert!(sheltered >= 20, "{sheltered} {stayed}");
    // A blade across the room is no reason to hide.
    let (mut g, h) = gunman(false);
    let k = kind(&g);
    assert!(!g.take_ground(&h, 1, k));
    // Someone who has no more way left shoots where he is.
    let (mut g, h) = gunman(true);
    g.remaining = 20.;
    assert!(!g.take_ground(&h, 1, k));
}

#[test]
fn a_blade_under_a_drawn_bow_runs_from_cover_to_cover() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.map = HALL(1400.);
    archer(&mut g);
    g.units[HERO].at = [-600., 0., 0.];
    g.units[1].at = [700., 0., 0.];
    let tall = g.units[1].kind.height();
    let block = CrateCover::block([280., 0., 0.], [15., 90., tall * 0.75]);
    g.crates.push(block);
    turn(&mut g, 1, 7. * METRE);
    let kind = Attack::Strike;
    assert!(g.under_aim(g.units[1].at));
    assert!(g.take_ground(&h, 1, kind));
    let end = *g.walk.as_ref().unwrap().route.back().unwrap();
    assert!(g.walk.as_ref().unwrap().goal == Goal::Cover);
    assert!(distance(end, g.units[HERO].at) + METRE <= 1300.);
    let high = g.hero().kind.height();
    assert!(g.obstructions(&h, g.hero().at, high, end, tall) >= 2);
    // Without cover on the way, or without a bow, it simply runs on.
    g.walk = None;
    g.crates.clear();
    assert!(!g.take_ground(&h, 1, kind));
    g.crates.push(block);
    g.campaign.bag.ranged = false;
    g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
    assert!(!g.take_ground(&h, 1, kind));
}

/// Christof west of a doorway, enemies where the test wants them.
fn doorway(foes: &[(Kind, f32, f32)]) -> (Gate, Handle) {
    let kinds: Vec<Kind> = foes.iter().map(|f| f.0).collect();
    let (mut g, h) = scene(&kinds);
    g.campaign.floor = 2;
    g.map = nav::Map::twin_rooms();
    g.units[HERO].at = [-250., 0., 0.];
    for (i, f) in foes.iter().enumerate() {
        g.units[i + 1].at = [f.1, f.2, 0.];
    }
    g.remaining = 10. * METRE;
    (g, h)
}

const EAST: [(Kind, f32, f32); 2] = [(Kind::Szlachta, 200., 0.), (Kind::Szlachta, 250., 100.)];

#[test]
fn a_doorway_is_worth_holding_from_either_side() {
    // Between their own room and the hero.
    let (g, _) = doorway(&EAST);
    let post = g.doorway(1).unwrap();
    assert!(
        !post.exit && (0. ..=60.).contains(&post.gap.at[0]),
        "{post:?}"
    );
    // The hero's only way out, with all of them inside.
    let inside = [
        (Kind::Szlachta, -100., 100.),
        (Kind::Szlachta, -100., -100.),
    ];
    let (mut g, _) = doorway(&inside);
    assert!(g.doorway(1).unwrap().exit);
    assert!(g.takes_post(1).is_some());
    // The hero stands in it or too close to it, or a friend already does.
    g.units[HERO].at = [-20., 0., 0.];
    assert_eq!(g.doorway(1), None);
    g.units[HERO].at = [-250., 0., 0.];
    g.units[2].at = post.gap.at;
    assert_eq!(g.doorway(1), None);
    // A hero on each side leaves nothing to close.
    let (mut g, _) = company();
    g.map = nav::Map::twin_rooms();
    g.units[HERO].at = [-250., 0., 0.];
    g.units[2].at = [-100., 100., 0.];
    g.units[1].at = [-250., 90., 0.];
    assert!(g.doorway(2).is_some());
    g.units[1].at = [350., 0., 0.];
    assert_eq!(g.doorway(2), None);
}

#[test]
fn beasts_the_risen_and_the_lame_hold_no_doorway() {
    for kind in [
        Kind::Rat,
        Kind::Resident(BoneSword),
        Kind::Resident(Corpse),
        Kind::Resident(Wolf),
        Kind::Resident(Hellhound),
    ] {
        let (g, _) = doorway(&[(kind, 200., 0.), (Kind::Szlachta, 250., 100.)]);
        assert_eq!(g.doorway(1), None, "{kind:?}");
    }
    let (mut g, _) = doorway(&EAST);
    g.units[1].condition.crippled = 2;
    assert_eq!(g.doorway(1), None);
    // Nobody waits in a doorway for the next arrow.
    let (mut g, _) = doorway(&EAST);
    archer(&mut g);
    assert_eq!(g.doorway(1), None);
}

#[test]
fn one_who_would_only_wait_walks_into_the_doorway_and_guards_it() {
    let crowd = [EAST[0], EAST[1], (Kind::Szlachta, 200., -100.)];
    let mut held = 0;
    for seed in 1..12 {
        let (mut g, h) = doorway(&crowd);
        g.wits = wits::Wits::from_dice(seed);
        // The other two are already busy with the hero.
        g.units[1].at = [-205., 0., 0.];
        g.units[2].at = [-250., 48., 0.];
        g.round_start();
        if g.units[3].condition.intent != Intent::Hold {
            continue;
        }
        turn(&mut g, 3, 10. * METRE);
        g.hold_door(&h, 3);
        for _ in 0..200 {
            if g.walk.is_none() {
                break;
            }
            step(&mut g, &h);
        }
        held += 1;
        assert!(g.holds_door(3), "{:?}", g.units[3].at);
        assert!(g.units[3].condition.full_guard.is_some());
        let rows = read(&mut g, Ask::Turn);
        assert_eq!(rows[0][0], Pick::Turn(Act::Guard).why(Why::Exit));
    }
    assert!(held >= 6, "{held}");
}

/// The first enemy stands in the doorway.
fn guarded() -> (Gate, Handle) {
    let (mut g, h) = doorway(&EAST);
    let post = g.doorway(1).unwrap();
    g.units[1].at = post.gap.at;
    g.units[1].condition.post = Some(post);
    assert!(g.holds_door(1));
    g.phase = Phase::Player;
    g.turn = 0;
    (g, h)
}

#[test]
fn a_hero_stops_in_front_of_a_held_doorway() {
    let (mut g, h) = guarded();
    let guard = g.units[1].at;
    assert!(g.walk_to(&h, HERO, [300., 0., 0.], Goal::Ground));
    let end = *g.walk.as_ref().unwrap().route.back().unwrap();
    assert!(end[0] < guard[0] && distance(end, guard) >= BODY, "{end:?}");
    assert_eq!(g.target, Some(1));
    assert!(g.note.contains("holds the doorway"), "{}", g.note);
    // Nor does he strike past the guard at the one behind.
    let way = |g: &Gate, goal| {
        let (from, tree) = (g.hero().at, g.map.tree(g.hero().at));
        let route = g.map.route(&tree, from, g.units[2].at).unwrap();
        g.barred(from, &route, goal).map(|b| b.0)
    };
    g.walk = None;
    assert_eq!(way(&g, Goal::Enemy(2)), Some(1));
    assert_eq!(way(&g, Goal::Enemy(1)), None);
    // A guard who is down, dead, held or gone keeps nobody back.
    g.units[1].condition.prone = true;
    assert_eq!(way(&g, Goal::Ground), None);
    g.units[1].condition.prone = false;
    g.rules.grip = hold(1, false, HERO);
    assert_eq!(way(&g, Goal::Ground), None);
    g.rules.grip = None;
    g.units[1].at = [200., 0., 0.];
    assert_eq!(way(&g, Goal::Ground), None);
    g.units[1].at = guard;
    assert_eq!(way(&g, Goal::Ground), Some(1));
    g.units[1].f.wounds = 99;
    assert!(!g.units[1].alive());
    assert_eq!(way(&g, Goal::Ground), None);
}

#[test]
fn cover_belongs_to_the_hero_in_control_and_is_kept_with_the_save() {
    let (mut g, _) = company();
    let lane = |hero, own, foe| Lane { hero, own, foe };
    g.units[2].condition.lanes = vec![lane(Person::Christof, 2, 1), lane(Person::Wilhem, 0, 4)];
    g.load_cover();
    let seen = |g: &Gate| {
        let c = &g.units[2].condition;
        (c.cover, c.shooter_cover)
    };
    assert_eq!(seen(&g), (2, 1));
    g.turn = 0;
    g.take_control(1);
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    assert_eq!(seen(&g), (0, 3));
    let (door, _) = guarded();
    let mut c = g.units[2].condition.clone();
    c.post = door.units[1].condition.post;
    let text = serde_json::to_string(&c).unwrap();
    let back: Condition = serde_json::from_str(&text).unwrap();
    assert_eq!((back.post, back.lanes), (c.post, c.lanes));
    // A turn saved before there were doorways has neither.
    let old: Condition = serde_json::from_str("{}").unwrap_or_default();
    assert!(old.post.is_none() && old.lanes.is_empty());
}
