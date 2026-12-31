//! Plans of a group in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{hold, play, read, scene, step};
use Resident::*;
use choice::{Act, Ask, Pick};
use discipline::{Gift, Spell};

/// Christof and Wilhem with these enemies in one hall. A turn has the same
/// number as its fighter.
pub(in crate::gate) fn field(heroes: [Pos; 2], foes: &[(Resident, Pos)]) -> (Gate, Handle) {
    let kinds: Vec<Kind> = foes.iter().map(|f| Kind::Resident(f.0)).collect();
    let (mut g, h) = scene(&kinds);
    g.campaign.floor = 2;
    g.campaign.recruit_wilhem();
    g.map = nav::Map::rooms(&[(-1500., 1500., 800.)], &[]);
    let mut u = Unit::new(9, 9, Kind::Knight, [0.; 3], 0);
    u.person = Some(Person::Wilhem);
    u.engaged = true;
    u.score = 18;
    g.units.insert(1, u);
    let places = heroes.into_iter().chain(foes.iter().map(|f| f.1));
    for (u, at) in g.units.iter_mut().zip(places) {
        u.at = at;
    }
    g.turns = vec![Default::default()];
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    assert_eq!(g.team(), 2);
    (g, h)
}

/// The same fight once for each of many whims, right after the planning.
pub(in crate::gate) fn planned(
    make: impl Fn() -> (Gate, Handle),
    mut see: impl FnMut(&mut Gate, &Handle),
) {
    for seed in 1..60 {
        let (mut g, h) = make();
        g.wits = wits::Wits::from_dice(seed);
        let dice = g.rng;
        g.plan_pack();
        assert_eq!(g.rng, dice, "a plan rolls no dice");
        // Two never have the same job.
        let mut taken: Vec<(Job, Option<Person>, Option<usize>)> = Vec::new();
        for d in (2..g.units.len()).filter_map(|i| g.duty(i)) {
            if !matches!(d.job, Job::Strike | Job::Wait | Job::Retreat) {
                assert!(!taken.contains(&(d.job, d.hero, d.ward)), "{seed} {d:?}");
                taken.push((d.job, d.hero, d.ward));
            }
        }
        see(&mut g, &h);
    }
}

fn with(g: &Gate, job: Job) -> Vec<usize> {
    let has = |&i: &usize| g.duty(i).is_some_and(|d| d.planned && d.job == job);
    (g.team()..g.units.len()).filter(has).collect()
}

/// This enemy's turn, up to the point where it would attack.
pub(in crate::gate) fn turn(g: &mut Gate, h: &Handle, who: usize) -> bool {
    g.turn = who;
    g.phase = Phase::Enemy;
    g.remaining = g.units[who].f.movement() * METRE;
    let over = g.enemy_choice(h);
    for _ in 0..200 {
        if g.walk.is_none() {
            break;
        }
        step(g, h);
    }
    over
}

pub(in crate::gate) fn logged(g: &Gate, text: &str) -> bool {
    g.history.iter().any(|x| x.contains(text))
}

pub(in crate::gate) const NEAR: [Pos; 2] = [[0.; 3], [0., 100., 0.]];

/// Three men around both heroes.
fn close() -> (Gate, Handle) {
    let foes = [
        (WatchBlade, [150., 50., 0.]),
        (WatchBlade, [150., -50., 0.]),
        (WatchBlade, [-150., 50., 0.]),
    ];
    field(NEAR, &foes)
}

/// Wilhem is far off, and the enemies are on Christof.
fn apart() -> (Gate, Handle) {
    let foes = [
        (GreatGhoul, [150., 60., 0.]),
        (GreatGhoul, [150., -60., 0.]),
        (GreatGhoul, [300., 0., 0.]),
    ];
    field([[0.; 3], [700., 0., 0.]], &foes)
}

/// A gunman behind two men, eight metres from the heroes.
fn guns() -> (Gate, Handle) {
    let foes = [
        (VenPistol, [600., 0., 0.]),
        (WatchBlade, [450., 100., 0.]),
        (WatchBlade, [450., -100., 0.]),
    ];
    field(NEAR, &foes)
}

/// Christof is right in front of a magus with a guard at each side.
fn master() -> (Gate, Handle) {
    let foes = [
        (Magus, [250., 0., 0.]),
        (WatchBlade, [280., 120., 0.]),
        (WatchBlade, [280., -120., 0.]),
    ];
    field(NEAR, &foes)
}

#[test]
fn a_duty_survives_a_save() {
    let d = Duty {
        round: 3,
        since: 2,
        strong: 4,
        scheme: Scheme::Protect,
        job: Job::Shield,
        planned: true,
        hero: None,
        ward: Some(51),
    };
    let text = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Duty>(&text).unwrap(), d);
}

#[test]
fn one_holds_and_the_next_strikes() {
    let mut seen = 0;
    planned(close, |g, h| {
        let (pin, next) = (with(g, Job::Pin), with(g, Job::Strike));
        let [pin] = pin[..] else {
            assert!(g.order_given().is_none());
            return;
        };
        let [next] = next[..] else { panic!("{next:?}") };
        assert!(pin < next, "the hold comes first");
        let hero = g.duty(pin).unwrap().hero.unwrap();
        assert_eq!(g.duty(next).unwrap().hero, Some(hero));
        let line = format!("Grab {}! Don't let go!", hero.name());
        assert!(logged(g, &line), "{:#?}", g.history);
        let text = format!("Means to hold {}", hero.name());
        assert_eq!(g.plan_text(pin), Some(text));
        let keys = [pin, next].map(|i| g.units[i].key);
        g.choices.drain();
        g.units[1].acted = true;
        let rows = play(g, h);
        let [grab, blow] = keys.map(|key| {
            let row = rows.iter().rfind(|c| c.key == key && c.ask == Ask::Attack);
            row.unwrap_or_else(|| panic!("{rows:#?}"))
        });
        assert_eq!((grab.hero, blow.hero), (hero, hero));
        let held = Pick::Attack(Attack::Hold).why(Why::Pins);
        assert_eq!(grab.options[0], held);
        seen += 1;
    });
    assert!((12..=35).contains(&seen), "{seen}");
}

/// The new screen writes the shout over the leader itself.
#[test]
fn the_old_marks_leave_the_shout_to_the_new_screen() {
    use crate::present::UiImages;
    use canvas::{Canvas, View};
    let mut seen = 0;
    planned(close, |g, _| {
        let Some((leader, _)) = g.order_given() else {
            return;
        };
        let size = (1600, 900);
        g.display.pixels = size;
        g.phase = Phase::Enemy;
        g.hud
            .views
            .look_from([-500., -500., 700.], [50., 0., 40.], size);
        let mut drawn = |new: bool, over: bool| {
            g.hud.new_screen = new;
            g.units[leader].acted = over;
            let mut images = UiImages::new(None);
            let view: View = g.screen((0., 0.));
            let mut c = Canvas::new(&mut images, view);
            g.unit_marks(&mut c);
            c.frame().corners().len()
        };
        let old = [false, true].map(|over| drawn(false, over));
        let new = [false, true].map(|over| drawn(true, over));
        assert!(old[0] > old[1], "the old screen shows it once: {old:?}");
        assert_eq!(new[0], new[1], "a second one below the new one");
        seen += 1;
    });
    assert!(seen > 0);
}

#[test]
fn the_first_fights_know_no_such_orders() {
    let first = || {
        let (mut g, h) = close();
        g.campaign.floor = 1;
        assert!(g.first_steps());
        (g, h)
    };
    planned(first, |g, _| {
        assert!(with(g, Job::Pin).is_empty());
        assert!(g.order_given().is_none());
    });
}

#[test]
fn a_hero_far_from_friends_is_cut_off() {
    let (mut cut, mut stopped) = (0, 0);
    planned(apart, |g, h| {
        let scheme = g.duty(2).unwrap().scheme;
        if scheme != Scheme::Isolate {
            assert!(with(g, Job::Block).is_empty());
            return;
        }
        cut += 1;
        let jobs = [2, 3, 4].map(|i| g.job(i).unwrap());
        assert_eq!(jobs, [Job::Pin, Job::Strike, Job::Block]);
        let hero = g.duty(2).unwrap().hero.unwrap();
        assert!((2..5).all(|i| g.duty(i).unwrap().hero == Some(hero)));
        let line = format!("Let the dark have {}!", hero.name());
        assert!(logged(g, &line), "{:#?}", g.history);
        let text = format!("Keeps help from {}", hero.name());
        assert_eq!(g.plan_text(4), Some(text));
        turn(g, h, 4);
        assert!(g.in_place(4), "{:?} {:?}", g.units[4].at, g.note);
        // Straight on, the other one runs into the guard.
        let [alone, help] = [0, 1].map(|i| {
            let same = g.units[i].person == Some(hero);
            g.units[usize::from(!same)].at
        });
        let shut = g.barred(help, &[alone], Goal::Ground);
        stopped += usize::from(shut.is_some_and(|x| x.0 == 4));
    });
    assert!(cut >= 15 && stopped == cut, "{cut} {stopped}");
    // Together they are safe from that.
    let together = || {
        let (mut g, h) = apart();
        g.units[1].at = NEAR[1];
        (g, h)
    };
    planned(together, |g, _| {
        assert_ne!(g.duty(2).unwrap().scheme, Scheme::Isolate);
    });
}

#[test]
fn a_guard_steps_in_front_of_the_master() {
    let mut seen = 0;
    planned(master, |g, h| {
        let [guard] = with(g, Job::Shield)[..] else {
            return;
        };
        seen += 1;
        assert_eq!(g.duty(guard).unwrap().ward, Some(g.units[2].key));
        let name = g.units[2].name();
        assert_eq!(g.plan_text(guard), Some(format!("Shields {name}")));
        assert!(
            logged(g, "Keep them off me while I work!"),
            "{:#?}",
            g.history
        );
        turn(g, h, guard);
        assert!(g.in_place(guard), "{:?} {:?}", g.units[guard].at, g.note);
        let (from, way) = (g.units[HERO].at, [g.units[2].at]);
        let shut = g.barred(from, &way, Goal::Enemy(2));
        assert_eq!(shut.map(|x| x.0), Some(guard));
    });
    assert!(seen >= 20, "{seen}");
    // Nobody is in danger from far away.
    let far = || {
        let (mut g, h) = master();
        g.units[HERO].at = [-600., 0., 0.];
        g.units[1].at = [-600., 100., 0.];
        (g, h)
    };
    planned(far, |g, _| assert!(with(g, Job::Shield).is_empty()));
}

#[test]
fn the_line_waits_while_the_guns_talk() {
    let mut seen = 0;
    planned(guns, |g, h| {
        if g.duty(2).unwrap().scheme != Scheme::Hold {
            return;
        }
        seen += 1;
        let jobs = [2, 3, 4].map(|i| g.job(i).unwrap());
        assert_eq!(jobs, [Job::Strike, Job::Wait, Job::Wait]);
        assert!(logged(g, "Hold your position."));
        assert_eq!(g.plan_text(3).unwrap(), "Keeps the line");
        // They stand until somebody comes within reach.
        let at = g.units[3].at;
        assert!(turn(g, h, 3));
        assert_eq!(g.units[3].at, at);
        g.units[HERO].at = [390., 100., 0.];
        assert!(!turn(g, h, 3), "it strikes");
    });
    assert!(seen >= 20, "{seen}");
    // Never more than two rounds of it, and not without a gun.
    planned(guns, |g, _| {
        let mut run = 0;
        for round in 2..14 {
            g.round = round;
            g.plan_pack();
            let waits = g.duty(3).unwrap().scheme == Scheme::Hold;
            run = if waits { run + 1 } else { 0 };
            assert!(run <= 2);
        }
    });
    let unarmed = || {
        let (mut g, h) = guns();
        let role = Role::Resident(WatchBlade);
        g.units[2].kind = Kind::Resident(WatchBlade);
        g.units[2].assign(role, &g.campaign);
        (g, h)
    };
    planned(unarmed, |g, _| {
        assert_ne!(g.duty(3).unwrap().scheme, Scheme::Hold);
    });
}

/// Four of them, and a round later only two.
fn beaten(kind: Resident) -> (Gate, Handle) {
    let foes = [
        (kind, [150., 60., 0.]),
        (kind, [150., -60., 0.]),
        (kind, [300., 0., 0.]),
        (kind, [300., 120., 0.]),
    ];
    let (mut g, h) = field(NEAR, &foes);
    g.round = 1;
    g.plan_pack();
    for i in [2, 3] {
        g.units[i].f.wounds = 99;
        g.units[i].engaged = false;
    }
    for i in [4, 5] {
        g.units[i].f.wounds = 2 * g.units[i].f.boxes(1);
    }
    g.round = 2;
    (g, h)
}

#[test]
fn a_beaten_group_falls_back_once() {
    let mut seen = 0;
    planned(
        || beaten(WatchBlade),
        |g, h| {
            let [back] = with(g, Job::Retreat)[..] else {
                return;
            };
            seen += 1;
            assert_eq!(with(g, Job::Cover), [9 - back]);
            assert!(logged(g, "Back! Fall back!"));
            assert_eq!(g.plan_text(back).unwrap(), "Falls back");
            let far = |g: &Gate| g.nearest_hero(g.units[back].at);
            let before = far(g);
            assert!(turn(g, h, back));
            assert!(far(g) > before + 100., "{before} {}", far(g));
            for round in 3..10 {
                g.round = round;
                g.plan_pack();
                assert!(with(g, Job::Retreat).is_empty(), "once is enough");
            }
        },
    );
    assert!(seen >= 20, "{seen}");
    for never in [BoneSword, Zulo] {
        planned(
            || beaten(never),
            |g, _| assert!(with(g, Job::Retreat).is_empty(), "{never:?}"),
        );
    }
}

#[test]
fn nobody_loses_two_turns_in_a_row() {
    let (mut g, _) = close();
    for (round, held) in [(5, true), (6, false)] {
        g.round = round;
        g.rules.grip = hold(2, true, 2);
        g.ease_hold(2);
        assert!(g.rules.grip.is_some(), "a clinch lasts");
        g.ease_hold(HERO);
        assert_eq!(g.rules.grip.is_some(), held, "{round}");
    }
    assert!(logged(&g, "breaks loose"));
    // Who only held on for the others lets go on the next turn.
    g.rules.grip = hold(2, false, 2);
    g.ease_hold(3);
    assert!(g.rules.grip.is_some());
    g.ease_hold(2);
    assert!(g.rules.grip.is_none() && logged(&g, "lets go of"));
    // The same for a spell and for a blow to the head.
    for (round, held) in [(8, true), (9, false), (10, true)] {
        g.round = round;
        g.units[HERO].hostile_mut().spell = Some(Spell {
            art: Gift::Rigor,
            dice: 1,
            left: 9,
        });
        g.ease_hold(HERO);
        assert_eq!(g.units[HERO].hostile().bound(), held, "{round}");
        g.units[HERO].hostile_mut().spell = None;
    }
    assert!(logged(&g, "shakes off the spell"));
    for (round, held) in [(12, true), (13, false), (14, true)] {
        g.round = round;
        for i in [HERO, 2] {
            g.units[i].condition.dazed = round;
            g.shake_off(i);
        }
        assert_eq!(g.units[HERO].condition.dazed == round, held, "{round}");
        assert_eq!(g.units[2].condition.dazed, round, "only the heroes");
    }
    assert!(logged(&g, "shakes off the blow"));
}

#[test]
fn the_attacks_are_shared_out() {
    let four = || {
        let foes = [
            (WatchBlade, [120., 0., 0.]),
            (WatchBlade, [120., 100., 0.]),
            (WatchBlade, [-120., 0., 0.]),
            (WatchBlade, [-120., 100., 0.]),
        ];
        let (mut g, h) = field(NEAR, &foes);
        // Without the rule everybody would go for the weaker one.
        g.units[1].f.stamina = 1;
        g.units[1].f.armor = 0;
        (g, h)
    };
    let mut spread = 0;
    planned(four, |g, _| {
        let mut on = std::collections::BTreeMap::new();
        for round in 2..8 {
            g.round = round;
            g.units.iter_mut().for_each(|u| u.acted = false);
            g.plan_pack();
            for n in 2..6 {
                g.turn = n;
                g.focus_next_actor();
                if g.units[n].condition.intent == Intent::Press {
                    *on.entry(g.hero().person.unwrap()).or_insert(0_usize) += 1;
                }
                g.count_press(n);
                g.units[n].acted = true;
            }
        }
        let (all, top) = (on.values().sum::<usize>(), on.values().max().unwrap());
        assert!(all >= 6 && *top <= all.div_ceil(2) + 1, "{on:?}");
        let busy = read(g, Ask::Target)
            .iter()
            .any(|row| row.iter().any(|x| x.why == Why::Busy));
        spread += usize::from(busy);
    });
    assert!(spread >= 30, "{spread}");
}

/// One enemy between Christof and a badly hurt Wilhem: how often the game says
/// that it turns on him, and how often it does.
pub(in crate::gate) fn hunts(level: level::Level, kind: Resident) -> (usize, usize) {
    let one = || {
        let (mut g, h) = field(NEAR, &[(kind, [120., 50., 0.])]);
        g.campaign.level = level;
        g.units[1].f.wounds = 4 * g.units[1].f.boxes(1);
        (g, h)
    };
    let (mut warned, mut struck) = (0, 0);
    planned(one, |g, _| {
        let hunted = g.hunted(1);
        assert_eq!(hunted, logged(g, "turns on the wounded Wilhem"));
        g.turn = 2;
        g.focus_next_actor();
        let on = g.hero().person == Some(Person::Wilhem);
        assert!(on || !hunted, "a warning is kept");
        warned += usize::from(hunted);
        struck += usize::from(on);
    });
    (warned, struck)
}

#[test]
fn only_the_cruel_turn_on_the_wounded() {
    let hunts = |kind| hunts(Default::default(), kind);
    let (sabbat, guard) = (hunts(DockSabbat), hunts(WatchBlade));
    assert!(sabbat.0 == sabbat.1 && sabbat.0 >= 35, "{sabbat:?}");
    assert!(guard.0 == 0 && guard.1 < sabbat.1, "{guard:?}");
}

#[test]
fn a_waiting_line_is_no_wasted_turn() {
    planned(guns, |g, h| {
        if g.duty(2).unwrap().scheme != Scheme::Hold {
            return;
        }
        let key = g.units[3].key;
        g.choices.drain();
        g.units[1].acted = true;
        let rows = play(g, h);
        let last = rows.iter().rfind(|c| c.key == key && c.ask == Ask::Turn);
        let last = &last.unwrap().options[0];
        assert_eq!(*last, Pick::Turn(Act::Guard).why(Why::Stance));
    });
}

/// The warning comes from a duty. Whoever has none yet, or another one,
/// leaves the badly hurt hero alone for now.
#[test]
fn nobody_hunts_without_the_warning() {
    for (kind, level) in [
        (DockSabbat, level::Level::Standard),
        (WatchBlade, level::Level::Ruthless),
    ] {
        let (mut g, _) = field(NEAR, &[(kind, [120., 50., 0.])]);
        g.campaign.level = level;
        g.units[1].f.wounds = 4 * g.units[1].f.boxes(1);
        assert!(g.units[1].alive() && g.cruel(2));
        let wilhem = Some(Person::Wilhem);
        let mut drawn = |job: Option<Job>, hero| {
            g.plan_pack();
            let round = g.round;
            let d = g.duty(2).unwrap();
            g.units[2].condition.duty = job.map(|job| Duty { job, hero, ..d });
            g.units[2].condition.quarry = None;
            assert_eq!(d.round, round);
            let rated = g.rate_heroes(2);
            let worth = |t| rated.iter().find(|x| x.0 == t).unwrap().1;
            (worth(1) > worth(HERO), g.hunted(1))
        };
        assert_eq!(drawn(None, None), (false, false), "just came in");
        assert_eq!(drawn(Some(Job::Wait), None), (false, false));
        assert_eq!(drawn(Some(Job::Strike), wilhem), (true, true));
    }
}

/// Cover is one long step away, but a hold lets nobody take it.
#[test]
fn a_fighter_in_a_hold_does_not_dive_from_the_spot() {
    let beside = doors::Leaf {
        key: 500,
        handle: 500,
        access: doors::Access::Switch,
        pivot: false,
        lo: [30., 15., -60.],
        hi: [33., 80., 110.],
        moving: 0,
    };
    for who in [0, 1] {
        for (clinch, ours) in [(false, false), (false, true), (true, false)] {
            let mut heroes = [[-900., 0., 0.]; 2];
            heroes[who] = [0.; 3];
            let make = || {
                let foes = [(Stalker, [200., 0., 0.]), (Stalker, [-20., 0., 0.])];
                let (mut g, h) = field(heroes, &foes);
                g.map.doors.push(beside);
                (g, h)
            };
            let (mut g, h) = make();
            g.dive(&h, 2, who);
            assert!(distance(g.units[who].at, heroes[who]) > METRE);
            assert!(logged(&g, "dives for cover."));
            let (mut g, h) = make();
            g.rules_mut(who).grip = Some(tactics::Grip {
                foe: 3,
                clinch,
                holder: if ours { HERO } else { 3 },
            });
            g.dive(&h, 2, who);
            assert_eq!(g.units[who].at, heroes[who], "{who} {clinch} {ours}");
            assert!(g.units[who].condition.prone && logged(&g, "drops prone."));
            assert!(g.rules_of(who).grip.is_some());
        }
    }
    // Neither does a foe in a hero's hold.
    let (mut g, h) = field([[200., 0., 0.], [-20., 0., 0.]], &[(Stalker, [0.; 3])]);
    g.map.doors.push(beside);
    g.turns[0].rules.grip = Some(tactics::Grip {
        foe: 2,
        clinch: false,
        holder: HERO,
    });
    g.dive(&h, 0, 2);
    assert_eq!(g.units[2].at, [0.; 3]);
}
