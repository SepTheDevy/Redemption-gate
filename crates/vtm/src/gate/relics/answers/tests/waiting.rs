//! The waiting strike of the spear and the Yew seal.
use super::*;

const BOW: Kind = Kind::Resident(Resident::BoneBow);
const HALL: &[(f32, f32, f32)] = &[(-1500., 1500., 800.)];

/// Christof puts his turn off with this ready, Wilhem passes. Now the first
/// foe is due, and it wants this person.
fn waiting(foes: &[Kind], item: Item, victim: Person) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    match item {
        Item::Yew => archer(&mut g, &h, 0),
        _ => arm(&mut g, &h, 0, item),
    }
    g.delay();
    assert!(g.was_delayed(find(&g, Person::Christof)));
    g.end_turn();
    assert_eq!((g.phase, g.current()), (Phase::Enemy, 2));
    wants(&mut g, victim);
    (g, h)
}
/// Christof's own turn arrives in this round, as it does after any delay.
fn arrives(g: &mut Gate, h: &Handle) -> bool {
    let round = g.round;
    run(g, h);
    let his = g.hero().person == Some(Person::Christof);
    g.phase == Phase::Player && his && g.round == round && !g.hero().acted
}

#[test]
fn a_ready_spear_strikes_before_the_blow() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Spear);
    let dice = g
        .attack_profile(Attack::Strike, 2)
        .attack_pool(Attack::Strike);

    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    let watch = probe(Script {
        settled: Some(|g, _, b| {
            // Tens have rolled some more.
            let r = &b.s.attack;
            let n = r.dice.len() - usize::from(r.extra_dice);
            g.log(format!("{} with {n}", b.who));
        }),
        ..script(scratched)
    });
    until(&mut g, &h, |g| g.was_met(2));
    // It is his strike, with nothing added and nothing taken off.
    assert_eq!(g.hero().person, Some(Person::Christof));
    assert!(g.hero().acted && g.rules.interrupt && !g.units[2].acted);
    assert_eq!(g.hero().condition.relics.answers.struck, 2);
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2", "2 0"]);
    assert_eq!(lines(&g, &format!("0 with {dice}")), 1, "{:#?}", g.history);
    assert_eq!(lines(&g, "Christof / Spear > strikes first"), 1);
    // The blow still goes where it was meant to go.
    assert_eq!(body(&g, Person::Wilhem).f.wounds, 1);
    assert_eq!(body(&g, Person::Christof).f.wounds, 0);
    // That was his turn. Nothing is left of it, and nobody waits any more.
    assert_eq!((g.phase, g.round), (Phase::Player, 3));
    assert!((0..2).all(|i| !g.was_delayed(i)));
    assert_eq!(read(&mut g, Ask::Turn).len(), 1);
}

#[test]
fn it_waits_for_a_foe_that_has_to_walk_up() {
    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Christof);
    g.units[2].at = [280., 0., 0.];
    let watch = probe(script(scratched));
    until(&mut g, &h, |g| g.was_met(2));
    let near = distance(g.hero().at, g.units[2].at);
    assert!(near < 2. * METRE, "{near}");
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2", "2 0"]);
    // He was the one it came for, and he has no action left to defend with.
    assert_eq!(body(&g, Person::Christof).f.wounds, 1);
    assert_eq!(g.round, 3);
}

#[test]
fn a_companion_waits_as_well() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 1, Item::Spear);
    g.end_turn();
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    let line = "Spear: strikes the first foe that comes within reach.";
    assert!(g.hint(Action::Delay).iter().any(|x| x == line));
    g.delay();
    wants(&mut g, Person::Christof);
    let watch = probe(script(scratched));
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2", "2 0"]);
    assert_eq!(lines(&g, "Wilhem / Spear > strikes first"), 1);
    assert_eq!(body(&g, Person::Christof).f.wounds, 1);
    assert_eq!(g.round, 3);
}

#[test]
fn out_of_reach_the_turn_arrives_as_before() {
    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    let i = find(&g, Person::Wilhem);
    g.units[i].at = [0., -280., 0.];
    g.units[2].at = [40., -280., 0.];
    let watch = probe(script(scratched));
    assert!(arrives(&mut g, &h));
    assert_eq!(strikes(&watch), ["2 0"]);
    assert_eq!(body(&g, Person::Wilhem).f.wounds, 1);
    assert!(!logged(&g, "strikes first"));
}

#[test]
fn the_seal_shoots_once_within_ten_metres() {
    for (x, item, comes) in [
        (-455., Item::Yew, true),
        (-521., Item::Yew, false),
        (-455., Item::Bow, false),
    ] {
        let (mut g, h) = waiting(&[SWORD, SWORD], Item::Yew, Person::Wilhem);
        g.map = nav::Map::rooms(HALL, &[]);
        let i = find(&g, Person::Christof);
        g.units[i].at = [x, 0., 0.];
        if item == Item::Bow {
            assert!(g.kit_bag_mut(i).equip(Item::Yew));
        }
        // Another foe would come within ten metres if it went for him.
        g.units[3].acted = !comes;
        let watch = probe(script(scratched));
        until(&mut g, &h, |g| g.units[2].acted);
        let first = if comes {
            vec!["0 2", "2 0"]
        } else {
            vec!["2 0"]
        };
        assert_eq!(strikes(&watch), first, "{x} {item:?}");
        let left = |g: &Gate| {
            let i = find(g, Person::Christof);
            g.kit_bag(i).count(Item::Arrow)
        };
        assert_eq!(left(&g), 3 - u16::from(comes));
        assert_eq!(logged(&g, "Christof / Yew seal > shoots first"), comes);
        // One arrow a round, however many foes follow.
        until(&mut g, &h, |g| {
            matches!(g.phase, Phase::Player | Phase::Explore)
        });
        assert_eq!(left(&g), 3 - u16::from(comes));
        assert_eq!(lines(&g, "shoots first"), usize::from(comes));
    }
}

#[test]
fn a_dead_foe_strikes_nobody_and_the_next_one_goes_on() {
    let (mut g, h) = waiting(&[SWORD, SWORD], Item::Spear, Person::Wilhem);
    let watch = probe(script(deadly));
    until(&mut g, &h, |g| g.phase == Phase::Enemy && g.current() == 3);
    assert_eq!(strikes(&watch), ["0 2"]);
    assert!(!g.units[2].alive() && !g.rules.interrupt);
    wants(&mut g, Person::Wilhem);
    run(&mut g, &h);
    // He has only the one strike.
    assert_eq!(strikes(&watch), ["3 0"]);
    assert_eq!((g.phase, g.round), (Phase::Player, 3));
    let turns = read(&mut g, Ask::Turn);
    assert_eq!(turns.len(), 2, "{turns:#?}");
}

#[test]
fn the_last_foe_can_die_by_it() {
    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    let _watch = probe(script(deadly));
    run(&mut g, &h);
    assert_eq!((g.phase, g.round), (Phase::Explore, 0));
    assert!(g.order.is_empty() && !g.rules.interrupt && g.pending.is_none());
    let units = &g.units[..2];
    assert!(units.iter().all(|u| !u.acted && !u.engaged));
    assert!(units.iter().all(|u| u.condition.relics.answers.empty()));
    assert!((0..2).all(|i| !g.was_delayed(i)));
}

#[test]
fn a_fall_costs_the_foe_its_blow_but_not_twice_running() {
    let fall = Script {
        settled: Some(|g, _, b| {
            if b.who == HERO {
                g.units[b.to].condition.prone = true;
            }
        }),
        ..script(scratched)
    };
    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    let watch = probe(fall);
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2"]);
    assert!(logged(&g, "gets back up. That was its action."));
    let c = &g.units[2].condition;
    assert!(!c.prone && c.denied == 2 && g.round == 3);
    assert_eq!(read(&mut g, Ask::Turn).len(), 1);

    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    g.units[2].condition.denied = 1;
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2", "2 0"]);
    assert!(logged(&g, "goes down, but is up again at once."));
    assert_eq!(body(&g, Person::Wilhem).f.wounds, 1);
    assert_eq!(g.units[2].condition.denied, 1);
}

#[test]
fn a_boss_that_rises_pays_for_it_as_always() {
    for (boss, goes_on) in [(Resident::Underprince, false), (Resident::Vukodlak, true)] {
        let (mut g, h) = waiting(&[Kind::Resident(boss)], Item::Spear, Person::Wilhem);
        let blood = g.units[2].blood;
        let watch = probe(script(deadly));
        // It is close enough and uses its hands, no Discipline this time.
        g.units[2].at = [20., 25., 0.];
        g.units[2].condition.settled = Some((g.round, Attack::Strike));
        g.enemy_attack(&h);
        until(&mut g, &h, |g| g.round == 3 || g.phase == Phase::Explore);
        let first = if goes_on {
            vec!["0 2", "2 0"]
        } else {
            vec!["0 2"]
        };
        assert_eq!(strikes(&watch), first, "{boss:?}");
        assert!(g.units[2].alive() && g.units[2].blood < blood);
        assert_eq!(g.round, 3);
    }
}

#[test]
fn an_announced_blow_is_no_blow_from_close_by() {
    let (mut g, h) = fight(&[Kind::Resident(Resident::Cobra)]);
    arm(&mut g, &h, 0, Item::Spear);
    g.units[2].at = [80., 0., 0.];
    g.portend();
    assert_eq!(g.omens().count(), 1);
    g.delay();
    g.end_turn();
    wants(&mut g, Person::Wilhem);
    assert!(arrives(&mut g, &h));
    assert!(!logged(&g, "strikes first"));

    // A wound has broken the word, so she comes with her hands.
    let (mut g, h) = fight(&[Kind::Ahzra]);
    arm(&mut g, &h, 0, Item::Spear);
    g.round = 3;
    g.portend();
    assert_eq!(g.omens().count(), 1);
    g.delay();
    g.end_turn();
    wants(&mut g, Person::Wilhem);
    g.units[2].f.wounds += 1;
    let watch = probe(script(scratched));
    until(&mut g, &h, |g| g.units[2].acted);
    assert!(logged(&g, "loses it"));
    let seen = strikes(&watch);
    assert_eq!(seen.first().map(String::as_str), Some("0 2"), "{seen:?}");
}

#[test]
fn of_two_who_wait_the_first_in_line_strikes() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    for i in 0..2 {
        arm(&mut g, &h, i, Item::Spear);
    }
    g.delay();
    g.delay();
    assert_eq!((g.phase, g.current()), (Phase::Enemy, 2));
    let line: Vec<_> = g.order[2..].iter().map(|&i| g.units[i].person).collect();
    assert_eq!(line, [Some(Person::Christof), Some(Person::Wilhem)]);
    wants(&mut g, Person::Wilhem);
    let watch = probe(script(scratched));
    until(&mut g, &h, |g| g.phase == Phase::Enemy && g.current() == 3);
    assert_eq!(strikes(&watch), ["0 2", "2 0"]);
    assert_eq!(lines(&g, "Christof / Spear > strikes first"), 1);
    assert!(!logged(&g, "Wilhem / Spear"));
    // He was hit and waits still. The second foe wakes him.
    assert!(!body(&g, Person::Wilhem).acted);
    wants(&mut g, Person::Christof);
    until(&mut g, &h, |g| g.units[3].acted);
    assert_eq!(strikes(&watch), ["0 3", "3 0"]);
    assert_eq!(lines(&g, "Wilhem / Spear > strikes first"), 1);
    run(&mut g, &h);
    assert_eq!(g.round, 3);
}

/// What happens to the one who waits before anybody comes.
type Change = (&'static str, fn(&mut Gate, &Handle, usize));

#[test]
fn it_asks_for_a_free_and_ready_weapon() {
    let ready: Change = ("ready", |_, _, _| {});
    let spear: &[Change] = &[
        ("held", |g, _, i| g.rules_mut(i).grip = hold(2, false, 2)),
        ("holds", |g, _, i| {
            g.rules_mut(i).grip = hold(2, false, HERO)
        }),
        ("on the ground", |g, _, i| g.units[i].condition.prone = true),
        ("put away", |g, _, i| g.kit_bag_mut(i).sheathed = true),
        ("another weapon", |g, h, i| arm(g, h, i, Item::Axe)),
        ("has acted", |g, _, i| g.units[i].acted = true),
        ("has struck", |g, _, i| {
            g.units[i].condition.relics.answers.struck = g.round;
        }),
        ("not delayed", |g, _, i| g.rules_mut(i).delayed = false),
        ("too far", |g, _, i| g.units[i].at = [-80., 0., 0.]),
        ("a wall", |g, _, _| g.map.doors.push(wall(20.))),
        ("no dice", |g, _, i| {
            g.units[i].f.dex = 0;
            g.units[i].f.skill = 0;
        }),
    ];
    let bow: &[Change] = &[
        ("held", |g, _, i| g.rules_mut(i).grip = hold(2, false, 2)),
        ("bow put away", |g, _, i| g.kit_bag_mut(i).ranged = false),
        ("sheathed", |g, _, i| g.kit_bag_mut(i).sheathed = true),
        ("no ring", |g, _, i| {
            assert!(g.kit_bag_mut(i).equip(Item::Yew));
        }),
        ("no arrow", |g, _, i| {
            let bag = g.kit_bag_mut(i);
            while bag.take(Item::Arrow) {}
        }),
        ("a wall", |g, _, _| g.map.doors.push(wall(20.))),
    ];
    let tries = [
        (Item::Spear, Attack::Strike, spear),
        (Item::Yew, Attack::Shot, bow),
    ];
    for (item, kind, changes) in tries {
        for &(name, change) in changes.iter().chain([&ready]) {
            let (mut g, h) = waiting(&[SWORD], item, Person::Wilhem);
            let i = find(&g, Person::Christof);
            change(&mut g, &h, i);
            let arrows = g.kit_bag(i).count(Item::Arrow);
            let comes = g.waiting_strike(&h, 2, Attack::Strike);
            let ok = name == ready.0;
            assert_eq!(comes, ok.then_some(kind), "{item:?} {name}");
            assert_eq!(g.was_met(2), ok, "{item:?} {name}");
            // Whoever is not needed does not take control.
            let front = if ok { Person::Christof } else { Person::Wilhem };
            assert_eq!(g.hero().person, Some(front), "{item:?} {name}");
            if !ok {
                let i = find(&g, Person::Christof);
                assert_eq!(g.kit_bag(i).count(Item::Arrow), arrows, "{name}");
            }
        }
        // Neither a shot nor a foe that has been met already wakes anybody.
        let (mut g, h) = waiting(&[SWORD], item, Person::Wilhem);
        assert_eq!(g.waiting_strike(&h, 2, Attack::Shot), None);
        g.units[2].condition.relics.answers.met = Met::Back;
        assert_eq!(g.waiting_strike(&h, 2, Attack::Strike), None);
        assert_eq!(g.waiting_strike(&h, 2, Attack::Strike), Some(kind));
    }
    // An archer shoots from the ground, as he always can.
    let (mut g, h) = waiting(&[SWORD], Item::Yew, Person::Wilhem);
    let i = find(&g, Person::Christof);
    g.units[i].condition.prone = true;
    let comes = g.waiting_strike(&h, 2, Attack::Strike);
    assert_eq!(comes, Some(Attack::Shot));
}

#[test]
fn whoever_puts_it_away_in_time_has_his_turn_later() {
    let (mut g, h) = waiting(&[SWORD], Item::Spear, Person::Wilhem);
    let i = find(&g, Person::Christof);
    g.kit_bag_mut(i).sheathed = true;
    g.refit(&h, i);
    let watch = probe(script(scratched));
    assert!(arrives(&mut g, &h));
    assert_eq!(strikes(&watch), ["2 0"]);
}

#[test]
fn an_arrow_from_afar_wakes_nobody() {
    let (mut g, h) = waiting(&[BOW], Item::Yew, Person::Wilhem);
    g.units[2].at = [280., 0., 0.];
    let watch = probe(script(scratched));
    assert!(arrives(&mut g, &h));
    assert_eq!(strikes(&watch), ["2 0"]);
    assert_eq!(g.campaign.bag.count(Item::Arrow), 3);
}

#[test]
fn any_other_weapon_waits_as_it_always_did() {
    for item in [Item::Axe, Item::Bow] {
        let (mut g, h) = waiting(&[SWORD], item, Person::Wilhem);
        assert!(
            g.hint(Action::Delay)
                .iter()
                .all(|x| !x.contains("first foe"))
        );
        let watch = probe(script(scratched));
        assert!(arrives(&mut g, &h));
        assert_eq!(strikes(&watch), ["2 0"]);
        assert!(!logged(&g, " first"));
    }
}

#[test]
fn a_save_while_somebody_waits_changes_nothing() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Spear);
    g.delay();
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    reloaded(&mut g);
    assert!(g.was_delayed(1));
    // Wilhem has not acted either when the foe comes, so he may defend.
    g.delay();
    wants(&mut g, Person::Wilhem);
    let watch = probe(script(scratched));
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["0 2"]);
    // The foe goes on and Wilhem has to answer. His friend is done for now.
    assert_eq!(g.phase, Phase::React);
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    reloaded(&mut g);
    assert_eq!(
        body(&g, Person::Christof).condition.relics.answers.struck,
        2
    );
    g.enemy_swing(&h);
    run(&mut g, &h);
    assert_eq!(strikes(&watch), ["2 0"]);
    assert_eq!((g.phase, g.round), (Phase::Player, 2));
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    g.end_turn();
    run(&mut g, &h);
    assert_eq!((g.phase, g.round), (Phase::Player, 3));
}

#[test]
fn a_save_from_a_round_to_come_is_refused() {
    let mut m = Memory {
        struck: 3,
        ..Default::default()
    };
    assert!(m.valid(3, true) && !m.valid(2, true) && !m.valid(3, false));
    m.struck = 0;
    assert!(m.empty() && m.valid(0, false));
    m.still = Some((10., [0.; 3]));
    assert!(m.valid(1, true) && !m.valid(1, false) && !m.empty());
    for bad in [(f32::NAN, [0.; 3]), (-1., [0.; 3]), (0., [f32::NAN; 3])] {
        m.still = Some(bad);
        assert!(!m.valid(1, true), "{bad:?}");
    }
}
