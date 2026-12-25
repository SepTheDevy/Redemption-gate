//! Each habit on a long floor, then whole fights with all of them.
use super::super::{drill::*, tests::*};
use super::*;
use choice::tests::hold;
use inventory::Slot;
use party::{Partner, Person};
use std::collections::HashSet;

const WAIT: Input = Input::Act(Action::Delay);

/// Christof's turn. The foes stand this many metres before him, his friends far
/// behind.
fn scene(friends: Vec<Partner>, foes: &[f32]) -> (Gate, Handle) {
    let (mut g, h) = floor(1, friends, &vec![Role::WarGhoul; foes.len()]);
    g.map = nav::Map::rooms(&[(-2000., 2000., 500.)], &[]);
    let team = g.team();
    // The fastest of them is in front.
    let lead = |u: &Unit| u.person == Some(Person::Christof);
    g.take_control(g.units.iter().position(lead).unwrap());
    for (i, u) in g.units.iter_mut().enumerate() {
        u.at = match i.checked_sub(team) {
            Some(n) => [foes[n] * METRE, 40. * n as f32, 0.],
            None if i == HERO => [0.; 3],
            None => [-25. * METRE, 45. * i as f32, 0.],
        };
    }
    // A spare point of Willpower would come first.
    g.campaign.willpower = 4;
    g.order = (0..g.units.len()).collect();
    (g.turn, g.timer) = (0, 0);
    g.activate();
    redraw(&mut g, &h);
    assert!(g.phase == Phase::Player && g.current() == HERO && lead(g.hero()));
    (g, h)
}

/// Puts a piece on a member of the party, a weapon into the hand.
fn give(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.add(item, 1);
    if item == Item::Bow {
        bag.add(Item::Arrow, 12);
    }
    assert!(bag.worn(item) || bag.equip(item), "{item:?}");
    match item.slot() {
        Some(Slot::Ranged) => bag.ranged = true,
        Some(Slot::Main) => bag.ranged = false,
        _ => {}
    }
    assert!(bag.valid(), "{item:?}");
    g.refit(h, i);
}

/// How many of twenty people at each level make this choice. Nobody does who
/// does not know the rules.
fn share(g: &Gate, h: &Handle, want: impl Fn(Input) -> bool) -> [usize; 3] {
    measure::SKILLS.map(|s| {
        let dull = people(g, h, s, false);
        assert_eq!(count(&dull, &want), 0, "{s:?} {dull:?}");
        count(&people(g, h, s, true), &want)
    })
}

/// Beginners often forget a rule, average players now and then.
fn known([new, average, expert]: [usize; 3]) {
    let fits = (2..13).contains(&new) && (12..20).contains(&average) && expert > 17;
    assert!(fits, "{new} {average} {expert}");
}

/// What an expert who knows the rules sees. Without them there is nothing.
fn sees<T: PartialEq + std::fmt::Debug + Default>(
    g: &Gate,
    h: &Handle,
    f: impl Fn(&Mind) -> T,
) -> T {
    let [dull, keen] = [false, true].map(|finds| {
        let mut me = Habits::new(1, Skill::Expert);
        me.finds = finds;
        me.look(g);
        f(&Mind::new(g, h, &me))
    });
    assert_eq!(dull, T::default());
    keen
}

#[test]
fn a_spear_waits_for_a_foe_that_has_to_come() {
    let (mut g, h) = scene(vec![], &[6.]);
    let waits = |g: &Gate| share(g, &h, |i| i == WAIT);
    assert_eq!(waits(&g), [0; 3]);
    give(&mut g, &h, HERO, Item::Spear);
    known(waits(&g));
    // Whoever is in reach is struck at once, and nobody comes from so far away.
    for metres in [1., 25.] {
        g.units[1].at[0] = metres * METRE;
        assert_eq!(waits(&g), [0; 3], "{metres} m");
    }
    g.units[1].at[0] = 6. * METRE;
    g.units[1].acted = true;
    assert_eq!(waits(&g), [0; 3]);
    g.units[1].acted = false;
    g.rules.delayed = true;
    assert_eq!(waits(&g), [0; 3]);
    g.rules.delayed = false;
    known(waits(&g));
    // A gun does not come.
    let c = g.campaign.clone();
    g.units[1].kind = Kind::Resident(Resident::GioRevolver);
    g.units[1].assign(Role::Resident(Resident::GioRevolver), &c);
    assert_eq!(waits(&g), [0; 3]);
}

#[test]
fn an_archer_waits_only_while_nobody_is_near_enough() {
    let (mut g, h) = scene(vec![], &[12.]);
    let waits = |g: &Gate| share(g, &h, |i| i == WAIT);
    give(&mut g, &h, HERO, Item::Bow);
    assert_eq!(waits(&g), [0; 3]);
    give(&mut g, &h, HERO, Item::Yew);
    known(waits(&g));
    g.units[1].at[0] = 9. * METRE;
    assert_eq!(waits(&g), [0; 3]);
    // The ring does nothing for a blade.
    g.units[1].at[0] = 12. * METRE;
    give(&mut g, &h, HERO, Item::Sword);
    assert_eq!(waits(&g), [0; 3]);
}

#[test]
fn an_archer_watches_over_a_friend_too() {
    let (mut g, h) = scene(Partner::cast(false), &[20.]);
    // Eyes that see a foe twenty metres away in the dark.
    g.campaign.journey.vitae.as_mut().unwrap().eyes = true;
    redraw(&mut g, &h);
    give(&mut g, &h, HERO, Item::Bow);
    give(&mut g, &h, HERO, Item::Yew);
    let mut waits = |metres: f32| {
        g.units[2].at = [metres * METRE, 0., 0.];
        sees(&g, &h, |m| m.await_foe())
    };
    assert_eq!(waits(-20.), None);
    assert_eq!(waits(8.), Some(WAIT));
    assert_eq!(waits(11.), None);
}

#[test]
fn the_boar_signet_looks_for_a_run_up() {
    let (mut g, h) = scene(vec![], &[3., 5.]);
    let far = |i| matches!(i, Input::Attack(2, _) | Input::Close(2));
    give(&mut g, &h, HERO, Item::Boar);
    // An expert weighs the charge against everything else.
    let [new, average, _] = share(&g, &h, far);
    known([new, average, 20]);
    let charge = |g: &Gate, i, walk| sees(g, &h, |m| m.extra(i, Attack::Strike, walk));
    assert!(charge(&g, 2, true) > 0.);
    assert_eq!([charge(&g, 1, true), charge(&g, 2, false)], [0.; 2]);
    g.units[2].condition.prone = true;
    assert_eq!(charge(&g, 2, true), 0.);
    g.units[2].condition.prone = false;
    // Whoever stands beside a foe has no time for a run-up.
    g.units[1].at[0] = METRE;
    assert_eq!(share(&g, &h, far), [0; 3]);
}

/// Changes to a scene with a word for each.
type Changes<'a> = &'a [(&'a str, fn(&mut Gate))];

#[test]
fn a_strong_foe_is_held_for_a_friend_with_a_blade() {
    let grabs = |change: fn(&mut Gate)| {
        let (mut g, h) = scene(Partner::cast(false), &[1.]);
        give(&mut g, &h, HERO, Item::Gallows);
        g.units[1].at = [2. * METRE, 45., 0.];
        change(&mut g);
        sees(&g, &h, |m| m.grab())
    };
    let hold_it = Some(Input::Attack(4, Attack::Hold));
    assert_eq!(grabs(|_| ()), hold_it);
    let none: Changes = &[
        ("too far away", |g| g.units[1].at[0] = -25. * METRE),
        ("an archer", |g| g.kit_bag_mut(1).ranged = true),
        ("on the ground", |g| g.units[1].condition.prone = true),
        ("nearly dead", |g| {
            let f = &mut g.units[4].f;
            f.wounds = f.health() - 3;
        }),
        ("held already", |g| {
            g.rules_mut(1).grip = hold(4, false, HERO)
        }),
        ("a boss", |g| g.units[4].kind = Kind::Ahzra),
        ("a bow in hand", |g| g.campaign.bag.ranged = true),
        ("no gloves", |g| {
            g.campaign.bag.equip(Item::Gallows);
        }),
    ];
    for (why, change) in none {
        assert_eq!(grabs(*change), None, "{why}");
    }
}

#[test]
fn the_knot_holds_one_foe_against_another() {
    let (mut g, h) = scene(vec![], &[1., 1.2]);
    let holds = |g: &Gate| share(g, &h, |i| matches!(i, Input::Attack(_, Attack::Hold)));
    assert_eq!(holds(&g), [0; 3]);
    give(&mut g, &h, HERO, Item::Wrestler);
    known(holds(&g));
    // Nobody else is left to strike.
    g.units[2].at[0] = 30. * METRE;
    assert_eq!(holds(&g), [0; 3]);
}

#[test]
fn a_held_foe_is_struck_and_let_go_only_when_no_blow_is_possible() {
    let (mut g, h) = scene(vec![], &[1.]);
    let strike = Input::Attack(1, Attack::Strike);
    g.rules.grip = hold(1, false, HERO);
    let [new, average, expert] = share(&g, &h, |i| i == strike);
    assert!(new > 14 && average > 17 && expert == 20);
    let does =
        |g: &Gate, grip: Option<tactics::Grip>| sees(g, &h, |m| m.strike_held(grip.unwrap()));
    assert_eq!(does(&g, hold(1, false, HERO)), Some(strike));
    for foreign in [hold(1, false, 1), hold(1, true, HERO)] {
        assert_eq!(does(&g, foreign), None);
    }
    g.units[1].at[0] = 4. * METRE;
    let free = Input::Declare(None, Plan::Release);
    assert_eq!(does(&g, hold(1, false, HERO)), Some(free));
}

#[test]
fn friends_turn_on_the_foe_that_the_gallows_grip_holds() {
    let (mut g, h) = scene(Partner::cast(false), &[1., 1.2]);
    let marked = |g: &Gate| sees(g, &h, |m| m.mark() == Some(5));
    give(&mut g, &h, 1, Item::Gallows);
    assert!(!marked(&g));
    g.rules_mut(1).grip = hold(5, false, HERO);
    assert!(marked(&g));
    // The foe holds him, or he has no such gloves.
    g.rules_mut(1).grip = hold(5, false, 5);
    assert!(!marked(&g));
    g.rules_mut(1).grip = hold(5, false, HERO);
    g.kit_bag_mut(1).equip(Item::Gallows);
    assert!(!marked(&g));
    // A dagger and the Wolf tooth like any held foe.
    for item in [Item::Dagger, Item::Fang] {
        give(&mut g, &h, HERO, item);
        assert!(marked(&g), "{item:?}");
        g.campaign.bag.equip(item);
        assert!(!marked(&g), "{item:?}");
    }
}

#[test]
fn a_friend_in_a_hold_or_on_the_ground_is_freed_once() {
    let (mut g, h) = scene(Partner::cast(false), &[12.]);
    g.units[1].at = [-5. * METRE, 0., 0.];
    g.units[2].at = [-5. * METRE, 3. * METRE, 0.];
    let help = |g: &Gate| sees(g, &h, |m| m.rescue());
    g.units[1].condition.prone = true;
    assert_eq!(help(&g), None);
    give(&mut g, &h, HERO, Item::Mercy);
    let near = |g: &Gate, a: usize| match help(g) {
        Some(Input::Beside(who, p)) => {
            let walk = distance(p, g.hero().at);
            who == a && distance(p, g.units[a].at) <= 1.5 * METRE && walk >= METRE
        }
        i => panic!("{i:?}"),
    };
    assert!(near(&g, 1));
    // Nobody walks to a friend who stands, holds a foe himself or is too far.
    g.units[1].condition.prone = false;
    assert_eq!(help(&g), None);
    g.rules_mut(1).grip = hold(4, false, HERO);
    assert_eq!(help(&g), None);
    g.rules_mut(1).grip = hold(4, false, 4);
    assert!(near(&g, 1));
    g.remaining = METRE;
    assert_eq!(help(&g), None);
    g.remaining = 10. * METRE;

    let mut me = Habits::new(1, Skill::Expert);
    me.finds = true;
    decide(&mut g, &h, &mut me);
    assert!(matches!(me.last, Some(Input::Beside(1, _))));
    assert!(g.walk.take().is_some() && me.rescues.is_empty());
    // Whatever came of it, this friend has had his help. Another has not.
    let again = |g: &Gate| Mind::new(g, &h, &me).rescue();
    assert_eq!(again(&g), None);
    g.units[2].condition.prone = true;
    assert!(matches!(again(&g), Some(Input::Beside(2, _))));
}

#[test]
fn a_vampire_with_the_wolf_tooth_steps_up_to_a_held_foe() {
    let steps = |change: fn(&mut Gate)| {
        let (mut g, h) = scene(Partner::cast(false), &[5.]);
        give(&mut g, &h, HERO, Item::Fang);
        g.rules_mut(1).grip = hold(4, false, HERO);
        change(&mut g);
        let foe = g.units[4].at;
        sees(&g, &h, |m| m.lean_in()).map(|i| match i {
            Input::Walk(p) => distance(p, foe) <= METRE,
            _ => panic!("{i:?}"),
        })
    };
    assert_eq!(steps(|_| ()), Some(true));
    let none: Changes = &[
        ("nobody holds it", |g| g.rules_mut(1).grip = None),
        ("near enough", |g| g.units[4].at[0] = 0.9 * METRE),
        ("a mortal", |g| g.units[HERO].f.vampire = false),
        ("no tooth", |g| {
            g.campaign.bag.equip(Item::Fang);
        }),
    ];
    for (why, change) in none {
        assert_eq!(steps(*change), None, "{why}");
    }
}

#[test]
fn each_piece_brings_the_blow_it_was_made_for() {
    use Attack::*;
    for (item, foes, k) in [
        (Item::Scythe, 1, Limb),
        (Item::Hammer, 1, Great),
        (Item::FineCut, 1, Bypass),
        (Item::Claymore, 2, Great),
        (Item::Bell, 2, Sweep),
    ] {
        let (mut g, h) = scene(vec![], &[1., 1.2][..foes]);
        let blow = |g: &Gate| sees(g, &h, |m| m.favourite(1));
        let more = |g: &Gate, k| sees(g, &h, |m| m.extra(1, k, false));
        assert_eq!((blow(&g), more(&g, k)), (None, 0.), "{item:?}");
        give(&mut g, &h, HERO, item);
        assert_eq!(blow(&g), Some(k), "{item:?}");
        assert!(more(&g, k) > 0. && more(&g, Strike) == 0., "{item:?}");
        let strikes = |s| {
            let all = people(&g, &h, s, true);
            count(&all, |i| matches!(i, Input::Attack(_, blow) if blow == k))
        };
        known([strikes(Skill::New), strikes(Skill::Average), 20]);
        // One foe alone is not worth it, nor one that lies there already.
        match item {
            Item::Claymore => g.units[2].at[0] = 9. * METRE,
            Item::Bell => g.units[2].condition.prone = true,
            Item::Scythe => g.units[1].condition.prone = true,
            Item::Hammer => {
                let f = &mut g.units[HERO].f;
                f.wounds = EXPERT.mend * f.boxes(1);
            }
            _ => continue,
        }
        assert_eq!(blow(&g), None, "{item:?}");
    }
}

#[test]
fn whole_fights_with_this_gear_stay_legal() {
    use Item::*;
    let sets = [
        [
            vec![Yew, Bow],
            vec![Boar, Spear],
            vec![Mercy, Bell, Staff],
            vec![Gallows, Hammer],
        ],
        [
            vec![Fang, Gallows, Dagger],
            vec![FineCut, Claymore],
            vec![Wrestler, Scythe],
            vec![Mercy, Spear],
        ],
    ];
    let foes = [Role::WarGhoul, Role::Resident(Resident::WatchPole)];
    // What this gear brings into a fight.
    let habits = [
        "Delay", "Beside", "Hold", "Sweep", "Limb", "Great", "Bypass", "Head", "Bite",
    ];
    let name = |i: Input| match i {
        Input::Attack(_, k) => format!("{k:?}"),
        Input::Act(a) => format!("{a:?}"),
        Input::Beside(..) => "Beside".into(),
        _ => String::new(),
    };
    let mut seen = HashSet::new();
    for n in 0..8 {
        // Any change to the rules leads to other fights. Then a few more may be
        // needed until every habit has had its part.
        if n > 1 && habits.iter().all(|&h| seen.contains(h)) {
            break;
        }
        for (sets, foe) in sets.iter().flat_map(|s| foes.map(|f| (s, f))) {
            for skill in measure::SKILLS {
                let (mut g, h) = floor(seed(n), Partner::cast(false), &[foe; 4]);
                company::gear(&mut g.campaign, sets);
                for i in 0..g.team() {
                    g.refit(&h, i);
                }
                // Somebody for the Pilgrim's cord.
                let last = *g.order.iter().rev().find(|&&i| i < g.team()).unwrap();
                g.units[last].condition.prone = true;
                let mut me = Habits::new(seed(n), skill);
                me.finds = true;
                let all = watched(&mut g, &h, &mut me);
                seen.extend(all.into_iter().map(name));
            }
        }
    }
    let missing: Vec<_> = habits.into_iter().filter(|&h| !seen.contains(h)).collect();
    assert_eq!(missing, [""; 0]);
}
