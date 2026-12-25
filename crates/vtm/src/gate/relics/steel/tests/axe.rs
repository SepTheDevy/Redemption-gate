//! The Evil Axe: the first kill drives it on.
use super::*;
use series::Series;
use tactics::Grip;

const DRIVEN: &str = "The kill drives it on";
const NEAREST: &str = "First kill: then strikes the nearest body within 2 m.";

/// One hero has the axe and is up. The first foe is his to kill.
fn scene(wearer: usize, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    wear(&mut g, &h, wearer, EvilAxe);
    let me = person(&g, wearer);
    up(&mut g, me);
    (g, h)
}
/// Everybody uses the turn for nothing much until this hero is up.
fn up(g: &mut Gate, me: Option<Person>) {
    for _ in 0..40 {
        if g.phase == Phase::Player && person(g, HERO) == me && !g.hero().acted {
            return;
        }
        spend(g);
    }
    panic!("never up, {:?}", g.phase);
}
/// What the forecast says about a body after the kill.
fn named(g: &Gate, p: Plan) -> Option<String> {
    let lines = told(g, p);
    let mut found = lines.iter().filter(|l| l.contains("then strikes"));
    let one = found.next().cloned();
    assert!(found.next().is_none(), "{lines:?}");
    one
}
/// The swing is due and falls.
fn swing(g: &mut Gate, h: &Handle) -> usize {
    assert!(g.compelled(), "{}", g.note);
    let to = g.rules.extra.unwrap().target;
    choice::tests::step(g, h);
    assert_eq!(g.pending.as_ref().map(|p| p.to), Some(to), "{}", g.note);
    settle(g, h);
    to
}
fn hurt(g: &Gate, i: usize) -> bool {
    g.units[i].f.wounds + g.units[i].f.bashing > 0
}

#[test]
fn the_first_kill_ends_in_a_swing_at_the_nearest_body() {
    for (wearer, near) in [(0, true), (0, false), (1, true), (1, false)] {
        let (mut g, h) = scene(wearer, &[SWORD, SWORD, SWORD]);
        let (me, him) = (person(&g, 0), person(&g, 1));
        if !near {
            g.units[1].at = [-300., 0., 0.];
        }
        // Nobody would run out of bodies, so a chain would show.
        g.units[4].at = [-70., 40., 0.];
        let dead = 2 + wearer;
        let next = if near { 1 } else { 5 - dead };
        g.target = Some(dead);
        let line = format!("Kill: then strikes {}.", g.log_name(next));
        assert_eq!(named(&g, single(Attack::Strike)), Some(line));
        let _watch = deadly();
        blow(&mut g, &h, Attack::Strike, dead);
        assert!(!g.units[dead].alive() && memory(&g, slot(&g, me)).axe == 2);
        assert!(logged(&g, DRIVEN) && !hurt(&g, next));
        to_the_swing(&mut g);
        let a = g.rules.extra.expect("the swing is due");
        assert_eq!((a.relic, a.step, a.fixed), (Some(EvilAxe), 2, true));
        assert_eq!((g.round, person(&g, HERO)), (2, me));
        // The body of the forecast is the body that is struck.
        let to = swing(&mut g, &h);
        if near {
            assert_eq!(person(&g, to), him);
            let f = g.units[to].f;
            assert!(g.units[to].alive() && f.wounds == f.health() - 1);
        } else {
            assert!(to == next && !g.units[to].alive());
        }
        // This one killed as well, and that is where it ends.
        assert!(g.rules.queue.is_empty() && g.units[HERO].acted);
        assert_ne!(g.phase, Phase::Defeat);
        spend(&mut g);
        assert!(g.round == 3 && g.rules.extra.is_none());
        assert_eq!(g.history.iter().filter(|l| l.contains(DRIVEN)).count(), 1);
    }
}

#[test]
fn it_happens_once_in_a_fight() {
    let (mut g, h) = scene(0, &[SWORD, SWORD, SWORD]);
    let me = person(&g, 0);
    g.units[4].at = [-70., 40., 0.];
    g.units[1].at = [-300., 0., 0.];
    let _watch = deadly();
    blow(&mut g, &h, Attack::Strike, 2);
    // The rest of the round passes without the swing.
    g.rules_mut(slot(&g, me)).queue.clear();
    up(&mut g, me);
    until(&mut g, |g| g.round > 2);
    up(&mut g, me);
    g.units[1].at = [0., 50., 0.];
    g.target = Some(3);
    assert_eq!(named(&g, single(Attack::Strike)), None);
    blow(&mut g, &h, Attack::Strike, 3);
    assert!(!g.units[3].alive() && g.rules.queue.is_empty());
    assert_eq!(memory(&g, slot(&g, me)).axe, 2);
}

#[test]
fn with_nobody_near_it_waits_for_the_next_kill() {
    for wearer in [0, 1] {
        let (mut g, h) = scene(wearer, &[SWORD, SWORD, SWORD]);
        let me = person(&g, 0);
        g.units[1].at = [-400., 0., 0.];
        g.units[3].at = [400., 0., 0.];
        g.units[4].at = [400., 60., 0.];
        g.target = Some(2);
        assert_eq!(named(&g, single(Attack::Strike)), None);
        let _watch = deadly();
        blow(&mut g, &h, Attack::Strike, 2);
        let i = slot(&g, me);
        assert!(!g.units[2].alive() && memory(&g, i).axe == 0);
        assert!(!logged(&g, DRIVEN) && g.rules_of(i).queue.is_empty());
        until(&mut g, |g| g.round > 2);
        up(&mut g, me);
        g.units[3].at = [40., 0., 0.];
        g.units[4].at = [40., 58., 0.];
        g.target = Some(3);
        let line = format!("Kill: then strikes {}.", g.log_name(4));
        assert_eq!(named(&g, single(Attack::Strike)), Some(line));
        blow(&mut g, &h, Attack::Strike, 3);
        assert_eq!(memory(&g, slot(&g, me)).axe, 3);
        assert!(logged(&g, DRIVEN));
    }
}

#[test]
fn the_last_foe_leaves_nobody_to_drive_it_at() {
    for alone in [false, true] {
        let (mut g, h) = if alone {
            choice::tests::scene(&[SWORD])
        } else {
            fight(&[SWORD])
        };
        wear(&mut g, &h, 0, EvilAxe);
        let foe = g.team();
        g.target = Some(foe);
        assert_eq!(named(&g, single(Attack::Strike)), None);
        let _watch = deadly();
        blow(&mut g, &h, Attack::Strike, foe);
        assert_eq!(g.phase, Phase::Explore);
        assert!(!logged(&g, DRIVEN) && g.rules.queue.is_empty());
        assert!((0..g.team()).all(|i| !hurt(&g, i)));
        assert!(g.units.iter().all(|u| u.condition.relics.empty()));
    }
}

#[test]
fn a_hero_alone_strikes_the_next_foe() {
    let (mut g, h) = choice::tests::scene(&[Kind::Szlachta; 2]);
    // The story of this scene is not one that can be saved.
    g.campaign.journey = Default::default();
    g.checkpoint = g.campaign.clone();
    wear(&mut g, &h, 0, EvilAxe);
    let line = format!("Kill: then strikes {}.", g.log_name(2));
    assert_eq!(named(&g, single(Attack::Strike)), Some(line));
    let _watch = deadly();
    blow(&mut g, &h, Attack::Strike, 1);
    saved(&mut g);
    to_the_swing(&mut g);
    saved(&mut g);
    assert_eq!(swing(&mut g, &h), 2);
    assert_eq!(g.phase, Phase::Explore);
}

#[test]
fn a_parry_that_kills_drives_it_too() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    wear(&mut g, &h, 0, EvilAxe);
    let parry = Plan::Guard(Defense::Parry(0));
    // Steel in the other hand cannot be countered.
    assert_eq!(named(&g, parry), None);
    // The guard stands against everybody, not only the foe he looks at.
    g.units[2].f.weapon = Weapon::Unarmed;
    for to in [2, 3] {
        g.target = Some(to);
        assert_eq!(named(&g, parry).as_deref(), Some(NEAREST));
    }
    let _watch = probe(Script {
        strike: Some(|g, hit, s| {
            let foe = hit.who >= g.team();
            (s.connected, s.counter, s.lost) = (true, foe, if foe { 60 } else { 1 });
        }),
        ..Default::default()
    });
    g.order = vec![2, 0, 1, 3];
    g.turn = 0;
    g.open_turn(2);
    g.phase = Phase::Enemy;
    g.enemy_attack(&h);
    assert_eq!(g.phase, Phase::React);
    let line = format!("Kill: then strikes {}.", g.units[1].name());
    assert_eq!(named(&g, parry), Some(line));
    // It also stands against those who come later, when others may be near.
    let places = [1, 3].map(|i| (i, g.units[i].at));
    for (i, _) in places {
        g.units[i].at = [-300., 0., 0.];
    }
    assert_eq!(named(&g, parry).as_deref(), Some(NEAREST));
    for (i, at) in places {
        g.units[i].at = at;
    }
    let (me, him) = (person(&g, 0), person(&g, 1));
    g.defend(&h, Defense::Parry(0));
    settle(&mut g, &h);
    assert!(!g.units[2].alive() && logged(&g, DRIVEN));
    assert_eq!(memory(&g, slot(&g, me)).axe, 2);
    to_the_swing(&mut g);
    // The guard still stands, the swing takes nothing from it.
    assert!(person(&g, HERO) == me && matches!(g.guard, Defense::Parry(_)));
    let to = swing(&mut g, &h);
    assert!(person(&g, to) == him && hurt(&g, to));
}

#[test]
fn a_walk_into_a_crowd_leaves_the_next_body_open() {
    for free in [true, false] {
        let (mut g, h) = scene(0, &[SWORD, SWORD, SWORD]);
        g.remaining = 5. * METRE;
        let him = person(&g, 1);
        // He will stop just inside his reach, about here.
        let stop = 200. - 107.;
        g.units[HERO].at = [0.; 3];
        g.units[1].at = [stop, if free { 60. } else { 30. }, 0.];
        g.units[2].at = [200., 0., 0.];
        g.units[3].at = [-280., 0., 0.];
        g.units[4].at = [-280., 60., 0.];
        g.target = Some(2);
        let line = format!("Kill: then strikes {}.", g.units[1].name());
        let line = if free { &line } else { NEAREST };
        assert_eq!(named(&g, single(Attack::Strike)).as_deref(), Some(line));
        let _watch = deadly();
        g.declare(&h, single(Attack::Strike));
        assert!(g.walk.is_some() && g.pending.is_none(), "{}", g.note);
        for _ in 0..200 {
            if g.walk.is_none() {
                break;
            }
            g.advance(&h, 50);
        }
        settle(&mut g, &h);
        assert!(!g.units[2].alive() && logged(&g, DRIVEN), "{}", g.note);
        to_the_swing(&mut g);
        let to = swing(&mut g, &h);
        assert_eq!(person(&g, to), him);
    }
}

#[test]
fn no_crowd_stops_the_swing() {
    let (mut g, h) = scene(0, &[SWORD, SWORD, SWORD]);
    let me = person(&g, 0);
    g.units[1].at = [-300., 0., 0.];
    g.units[4].at = [-70., 40., 0.];
    let line = format!("Kill: then strikes {}.", g.log_name(3));
    assert_eq!(named(&g, single(Attack::Strike)), Some(line));
    let _watch = deadly();
    blow(&mut g, &h, Attack::Strike, 2);
    to_the_swing(&mut g);
    assert!(person(&g, HERO) == me && g.compelled(), "{}", g.note);
    // Nobody could plan a second action like this one.
    let (f, foe) = (g.attack_profile(Attack::Strike, 3), g.profile(3));
    assert_eq!((f.mods.step, Attack::Strike.difficulty(f, foe)), (2, 10));
    assert!(!Attack::Strike.allowed_in_series(f, foe));
    assert_eq!(swing(&mut g, &h), 3);
    assert!(!g.units[3].alive() && !logged(&g, "is lost"));
}

#[test]
fn without_dice_for_a_second_action_the_axe_waits() {
    let second = |g: &Gate| {
        let mut f = g.profile(HERO);
        f.mods.step = 2;
        let f = g.offense_profile(HERO, Attack::Strike, 1, f);
        f.attack_pool(Attack::Strike)
    };
    for left in [0, 1] {
        let (mut g, h) = scene(0, &[SWORD, SWORD]);
        while second(&g) > left {
            let f = &mut g.units[HERO].f;
            let low = if f.skill > 0 {
                &mut f.skill
            } else {
                &mut f.dex
            };
            *low -= 1;
        }
        assert!(second(&g) == left && g.possible(Attack::Strike, 2));
        assert_eq!(named(&g, single(Attack::Strike)).is_some(), left == 1);
        let _watch = deadly();
        blow(&mut g, &h, Attack::Strike, 2);
        assert!(!g.units[2].alive());
        assert_eq!(logged(&g, DRIVEN), left == 1);
        let i = slot(&g, Some(Person::Christof));
        assert_eq!(memory(&g, i).axe, 2 * u32::from(left == 1));
    }
}

#[test]
fn an_elder_who_rises_is_no_kill() {
    let elder = Kind::Resident(Resident::Vukodlak);
    let (mut g, h) = scene(0, &[elder, SWORD]);
    let _watch = deadly();
    blow(&mut g, &h, Attack::Strike, 2);
    assert!(g.units[2].alive() && g.units[2].up_again(2));
    assert!(memory(&g, 0).axe == 0 && g.rules.queue.is_empty());
    assert!(!logged(&g, DRIVEN));
}

#[test]
fn an_old_gift_in_the_same_round_keeps_the_axe_for_later() {
    let (mut g, h) = scene(0, &[SWORD, SWORD, SWORD]);
    let me = person(&g, 0);
    g.note_swing(HERO);
    assert_eq!(named(&g, single(Attack::Strike)), None);
    let _watch = deadly();
    blow(&mut g, &h, Attack::Strike, 2);
    let i = slot(&g, me);
    assert!(!g.units[2].alive() && memory(&g, i).axe == 0);
    assert!(!logged(&g, DRIVEN) && g.rules_of(i).queue.is_empty());
    until(&mut g, |g| g.round > 2);
    up(&mut g, me);
    blow(&mut g, &h, Attack::Strike, 3);
    assert_eq!(memory(&g, slot(&g, me)).axe, 3);
}

#[test]
fn a_save_holds_the_swing_before_and_while_it_is_due() {
    for (wearer, near) in [(0, true), (0, false), (1, true), (1, false)] {
        let (mut g, h) = scene(wearer, &[SWORD, SWORD, CORPSE]);
        let me = person(&g, 0);
        if !near {
            g.units[1].at = [-300., 0., 0.];
        }
        let dead = 2 + wearer;
        let next = person(&g, if near { 1 } else { 5 - dead });
        let _watch = deadly();
        blow(&mut g, &h, Attack::Strike, dead);
        saved(&mut g);
        assert_eq!(memory(&g, slot(&g, me)).axe, 2);
        to_the_swing(&mut g);
        saved(&mut g);
        assert!(person(&g, HERO) == me && g.compelled());
        let to = swing(&mut g, &h);
        assert!(person(&g, to) == next && hurt(&g, to));
        saved(&mut g);
        spend(&mut g);
        assert_eq!(g.round, 3);
        saved(&mut g);
    }
}

#[test]
fn two_people_with_a_strike_to_come_both_get_it() {
    let (mut g, h) = scene(0, &[SWORD, SWORD]);
    wear(&mut g, &h, 1, Femur);
    g.units[3].at = [-40., 25., 0.];
    let (me, him) = (person(&g, 0), person(&g, 1));
    let _watch = probe(Script {
        strike: Some(|g, hit, s| {
            let kill = hit.who < g.team() && hit.to == 2;
            (s.connected, s.lost) = (true, if kill { 60 } else { 1 });
        }),
        ..Default::default()
    });
    assert!(g.earn(1, Femur, 3, false));
    blow(&mut g, &h, Attack::Strike, 2);
    let mut seen = Vec::new();
    for _ in 0..20 {
        if g.round != 2 {
            break;
        }
        if let Some(a) = g.rules.extra {
            seen.push((person(&g, HERO), a.relic));
            if a.forced() {
                swing(&mut g, &h);
            } else {
                blow(&mut g, &h, Attack::Strike, 3);
            }
            assert!(g.units[HERO].acted);
        }
        spend(&mut g);
    }
    seen.sort_by_key(|&(p, _)| p != me);
    assert_eq!(seen, [(me, Some(EvilAxe)), (him, Some(Femur))]);
}

#[test]
fn a_swing_that_cannot_fall_is_lost_and_the_round_goes_on() {
    let hold = |g: &mut Gate, clinch, holder| {
        g.rules.grip = Some(Grip {
            foe: 4,
            clinch,
            holder,
        });
    };
    for case in 0..7 {
        for due in [false, true] {
            let (mut g, h) = scene(0, &[SWORD, SWORD, SWORD]);
            let me = person(&g, 0);
            g.units[1].at = [-300., 0., 0.];
            let _watch = deadly();
            blow(&mut g, &h, Attack::Strike, 2);
            if due {
                to_the_swing(&mut g);
                assert!(g.compelled());
            } else {
                // Everybody has had a turn, only the swing is left.
                until(&mut g, |g| g.turn + 1 >= g.order.len());
            }
            let i = slot(&g, me);
            assert!(due || i == HERO);
            match case {
                0 => g.units[3].f.wounds = g.units[3].f.health(),
                1 => g.units[3].engaged = false,
                2 => g.units[3].at = [2000., 0., 0.],
                3 => g.units[i].condition.prone = true,
                4 => hold(&mut g, true, HERO),
                5 => hold(&mut g, false, 4),
                _ => g.units[i].condition.stumble = true,
            }
            if !due {
                spend(&mut g);
            }
            for _ in 0..20 {
                if g.round != 2 {
                    break;
                }
                choice::tests::step(&mut g, &h);
                if g.units[HERO].acted && g.phase == Phase::Player {
                    g.end_turn();
                }
            }
            assert_eq!(g.round, 3, "case {case}, due {due}: {}", g.note);
            assert!(g.rules.queue.is_empty() && g.rules.extra.is_none());
            assert_eq!(memory(&g, slot(&g, me)).axe, 2);
            let missed = !hurt(&g, 3) || case == 0;
            assert!(missed || case == 6, "case {case}, due {due}");
        }
    }
}

#[test]
fn every_blow_that_can_kill_says_what_follows() {
    let (mut g, h) = scene(0, &[CORPSE, CORPSE]);
    let name = format!("Kill: then strikes {}.", g.units[1].name());
    for k in [Attack::Strike, Attack::Kick] {
        let shown = named(&g, single(k));
        assert_eq!(shown.as_deref(), Some(&*name), "{k:?}");
    }
    for k in [Attack::Hold, Attack::Disarm] {
        assert_eq!(named(&g, single(k)), None, "{k:?}");
    }
    assert_eq!(named(&g, Plan::Feint), None);
    let two = Series([
        Some(Step::Guard(Defense::Parry(0))),
        Some(Step::Attack(Attack::Strike, Some(3))),
        None,
        None,
    ]);
    for p in [
        Plan::Pair(Defense::Parry(0), Attack::Strike),
        Plan::Series(two),
    ] {
        assert_eq!(named(&g, p).as_deref(), Some(NEAREST), "{p:?}");
    }
    g.units[HERO].condition.prone = true;
    assert_eq!(named(&g, Plan::Rise(true)).as_deref(), Some(NEAREST));
    g.units[HERO].condition.prone = false;
    // Drawn first, it does what it does in the hand.
    g.campaign.bag.sheathed = true;
    g.refresh(&h);
    assert_eq!(named(&g, single(Attack::Strike)), None);
    assert_eq!(named(&g, Plan::Ready(true)).as_deref(), Some(NEAREST));
    g.campaign.bag.sheathed = false;
    g.refresh(&h);
    // Before a fight nobody knows who will stand where.
    g.round = 0;
    g.phase = Phase::Explore;
    g.order.clear();
    g.turn = 0;
    assert_eq!(named(&g, single(Attack::Strike)).as_deref(), Some(NEAREST));
}
