//! Factions in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{hold, scene, step};
use crate::gate::pack::tests::{NEAR, field, logged, turn};
use Resident::*;

const FAR: [Pos; 2] = [[0.; 3], [0., 600., 0.]];

fn kill(g: &mut Gate, h: &Handle, who: usize) {
    let f = &mut g.units[who].f;
    f.wounds = f.health();
    g.finish(h);
}

/// The planning at the start of the next round.
fn next(g: &mut Gate) {
    g.round += 1;
    for i in 2..g.units.len() {
        g.units[i].acted = false;
    }
    g.plan_pack();
}

/// The first hero, their brother or a companion lights a torch.
fn light(g: &mut Gate) {
    g.campaign.bag.lit = true;
}

/// How often of a hundred an enemy goes for the first hero.
fn first(make: impl Fn() -> Gate) -> usize {
    let goes = |&seed: &u64| {
        let mut g = make();
        g.wits = wits::Wits::from_dice(seed);
        g.pick_quarry(2);
        g.units[2].condition.quarry.map(|q| q.1) == Some(Person::Christof)
    };
    (1..=100).filter(goes).count()
}

#[test]
fn an_order_about_one_hero_names_them() {
    use Faction::*;
    let all = [
        Beasts,
        Tzimisce,
        Nosferatu,
        Cappadocians,
        Tremere,
        Watch,
        Lasombra,
        Teutons,
        Leopold,
        Setites,
        Wraiths,
        Sabbat,
        Giovanni,
        Ventrue,
    ];
    let mut names: Vec<_> = all.iter().map(|f| f.name()).collect();
    let mut lines = Vec::new();
    for f in all {
        for torch in [false, true] {
            assert!(f.hint(torch).ends_with('.'), "{f:?}");
        }
        assert!(!f.hint(false).to_lowercase().contains("torch"), "{f:?}");
        for s in [
            Scheme::Press,
            Scheme::Hold,
            Scheme::Protect,
            Scheme::Isolate,
            Scheme::Withdraw,
        ] {
            let Some(line) = f.order(s, "Pink") else {
                continue;
            };
            let one = matches!(s, Scheme::Press | Scheme::Isolate);
            assert_eq!(line.contains("Pink"), one, "{f:?} {s:?}");
            assert!(!line.contains("{}"));
            lines.push(line);
        }
    }
    let (n, m) = (names.len(), lines.len());
    names.sort_unstable();
    names.dedup();
    lines.sort_unstable();
    lines.dedup();
    assert_eq!((names.len(), lines.len()), (n, m), "nobody shares a line");
}

#[test]
fn beasts_keep_away_from_a_torch() {
    let make = |lit| {
        move || {
            let (mut g, _) = field(NEAR, &[(Wolf, [40., 50., 0.])]);
            g.campaign.bag.lit = lit;
            g
        }
    };
    let (dark, lit) = (first(make(false)), first(make(true)));
    assert!(dark > 20 && lit * 3 < dark, "{dark} {lit}");
    assert_eq!(make(true)().mark(2, 0), Some((0.35, Why::Torch)));
    // The very first rats know fire as well.
    let (mut g, _) = scene(&[Kind::Rat]);
    assert!(g.first_steps());
    assert_eq!(g.mark(1, 0), None);
    light(&mut g);
    assert_eq!(g.mark(1, 0), Some((0.35, Why::Torch)));
}

#[test]
fn creatures_without_a_master_go_for_the_nearest() {
    let (mut g, h) = field(
        [[0.; 3], [0., 400., 0.]],
        &[
            (TzimElder, [300., 0., 0.]),
            (TzimElder, [300., 90., 0.]),
            (Sculpted, [100., 0., 0.]),
            (RevenantGuard, [100., 90., 0.]),
        ],
    );
    kill(&mut g, &h, 2);
    assert!(!g.units[4].condition.nerve.adrift, "one master is left");
    kill(&mut g, &h, 3);
    let adrift = |i: usize| g.units[i].condition.nerve.adrift;
    assert_eq!(
        [adrift(4), adrift(5)],
        [true, false],
        "a guard is no creature"
    );
    assert!(logged(&g, "the creatures strike at whatever is closest."));
    assert_eq!((g.zeal(4), g.zeal(5)), ((0, 1), (0, 0)));
    assert_eq!(g.mark(4, 0), Some((4., Why::Blindly)));
    assert_eq!(g.mark(4, 1), Some((0.25, Why::Blindly)));
    next(&mut g);
    // The first shock drives them wild for a while.
    g.units[4].wild_mut().rage = 0;
    assert!(g.duty(4).is_none_or(|d| !d.planned));
    assert_eq!(g.plan_text(4).as_deref(), Some("Strikes at the nearest"));
}

#[test]
fn a_master_sends_its_dead_first() {
    let foes = [
        (Curator, [400., 0., 0.]),
        (Corpse, [150., 0., 0.]),
        (Corpse, [150., 90., 0.]),
    ];
    let (mut g, h) = field(NEAR, &foes);
    g.round = 3;
    assert_eq!(g.custom(2, 0, false), Some((Intent::Guard, Why::Servants)));
    assert_eq!(g.custom(2, 0, true), None, "with a hero at its throat");
    kill(&mut g, &h, 3);
    kill(&mut g, &h, 4);
    assert_eq!(g.custom(2, 0, false), None, "with nobody left to send");
}

#[test]
fn nosferatu_slip_away_in_the_dark() {
    let (mut g, _) = field(NEAR, &[(Stalker, [60., 0., 0.]), (Hewer, [60., 90., 0.])]);
    g.units[2].condition.intent = Intent::Press;
    g.round = 2;
    assert_eq!(g.custom(2, 0, true), None, "somebody has to attack");
    assert_eq!(g.custom(2, 1, true), Some((Intent::Circle, Why::Slips)));
    assert!(g.slips(2));
    light(&mut g);
    assert_eq!(g.custom(2, 1, true), None);
    assert!(!g.slips(2));
    g.tell_weakness();
    g.tell_weakness();
    let told = |x: &&String| x.contains("nowhere to hide");
    assert_eq!(g.history.iter().filter(told).count(), 1, "{:#?}", g.history);
}

#[test]
fn nobody_vanishes_in_torchlight() {
    let vanishes = |lit| {
        (1..40).any(|seed| {
            let (mut g, _) = field(NEAR, &[(StowawayElder, [100., 0., 0.])]);
            g.rng = seed;
            g.campaign.bag.lit = lit;
            g.units[2].f.wounds = 3;
            assert!(g.units[2].f.wound_level() >= 2 && g.units[2].alive());
            g.try_vanish(2);
            g.units[2].condition.powers.vanished_once
        })
    };
    assert!(vanishes(false));
    assert!(!vanishes(true));
}

#[test]
fn a_tremere_burns_again_once_it_has_room() {
    let near = |kind| field(NEAR, &[(kind, [50., 0., 0.])]);
    let (mut g, h) = near(Sorcerer);
    g.round = 2;
    g.plan_pack();
    assert!(g.cramped(2));
    let c = &mut g.units[2].condition;
    (c.intent, c.invoked) = (Intent::Circle, true);
    assert_eq!(g.ready_gift(2), Some(Gift::Flame));
    assert!(turn(&mut g, &h, 2));
    assert!(logged(&g, "steps back to cast."), "{:#?}", g.history);
    assert!(!g.cramped(2));
    assert_eq!(g.units[2].hostile().burnt, 2);
    for (round, used) in [(3, true), (4, false)] {
        g.round = round;
        assert_eq!(g.used_up(2, Gift::Flame), used, "round {round}");
    }
    // In a hero's grip it has no room to make.
    let (mut g, h) = near(Sorcerer);
    g.round = 2;
    g.plan_pack();
    let c = &mut g.units[2].condition;
    (c.intent, c.invoked) = (Intent::Circle, true);
    g.rules.grip = hold(2, true, HERO);
    assert!(!g.makes_room(&h, 2));
    // Its lords burn at any distance.
    let (g, _) = near(Virstania);
    assert!(!g.cramped(2));
}

#[test]
fn shadows_do_not_last_in_torchlight() {
    let (mut g, _) = field(NEAR, &[(BowGhoul, [100., 0., 0.])]);
    g.units[2].hostile_mut().used.push(Gift::Shadow);
    g.tear_shadows();
    assert!(g.units[2].hostile().active(Gift::Shadow));
    light(&mut g);
    g.tear_shadows();
    assert!(!g.units[2].hostile().active(Gift::Shadow));
    assert!(logged(&g, "The torchlight tears the shadows"));
}

#[test]
fn knights_side_by_side_have_no_open_back() {
    let pair = |gap: f32| {
        let foes = [(TeutonSword, [60., 0., 0.]), (TeutonMace, [60., gap, 0.])];
        let (mut g, _) = field(NEAR, &foes);
        // Both look away from the heroes.
        for u in &mut g.units[2..] {
            u.condition.facing = [1., 0.];
        }
        g
    };
    let bonus = |g: &Gate| g.offense(HERO, Attack::Strike, 2).mods.attack_bonus;
    let (close, apart) = (pair(80.), pair(300.));
    assert!(close.shielded(2) && !apart.shielded(2));
    assert_eq!(close.open_side(HERO, 2), 0);
    let open = apart.open_side(HERO, 2);
    assert!(open > 0);
    assert_eq!(bonus(&apart), bonus(&close) + open);
    let mut g = close;
    g.units[3].condition.prone = true;
    assert!(!g.shielded(2), "a knight on the ground covers nobody");
}

#[test]
fn a_knight_attacks_from_a_brothers_side() {
    // The second one comes in on the other side of the hero.
    let fight = |kind, brother| {
        let foes = [(brother, [55., 20., 0.]), (kind, [-70., -170., 0.])];
        let (mut g, h) = field(FAR, &foes);
        (g.round, g.turn, g.phase) = (2, 3, Phase::Enemy);
        g.remaining = 8. * METRE;
        assert!(!g.beside(3, g.units[3].at));
        g.take_ground(&h, 3, Attack::Strike);
        while g.walk.is_some() {
            step(&mut g, &h);
        }
        g
    };
    let g = fight(TeutonMace, TeutonSword);
    assert!(logged(&g, "closes ranks."), "{:?} {:?}", g.history, g.note);
    assert!(g.beside(3, g.units[3].at) && g.shielded(2));
    // Others look for an open back instead.
    let g = fight(WatchBlade, WatchBlade);
    assert!(!logged(&g, "closes ranks."));
}

#[test]
fn a_death_in_the_family_is_avenged() {
    let foes = [
        (GioBat, [60., 0., 0.]),
        (GioPipe, [60., 90., 0.]),
        (GioFist, [120., 40., 0.]),
    ];
    let (mut g, h) = field(NEAR, &foes);
    let before = g.offense(HERO, Attack::Strike, 3).mods.attack_bonus;
    assert_eq!(g.zeal(3), (0, 0));
    kill(&mut g, &h, 2);
    assert!(logged(&g, "That was family!"), "{:#?}", g.history);
    assert_eq!(g.zeal(3), (1, 0));
    // Its rage leaves it open.
    let after = g.offense(HERO, Attack::Strike, 3).mods.attack_bonus;
    assert_eq!(after, before + 1);
    assert_eq!(g.units[3].condition.grudge, Some(Person::Christof));
    next(&mut g);
    assert_eq!(g.custom(3, 2, false), Some((Intent::Press, Why::Revenge)));
    next(&mut g);
    assert_eq!((g.zeal(3), g.custom(3, 2, false)), ((0, 0), None));
}

#[test]
fn the_pack_never_waits() {
    let foes = [
        (DockSabbat, [60., 0., 0.]),
        (DockSabbat, [60., 90., 0.]),
        (DockSabbat, [120., 40., 0.]),
    ];
    let (mut g, _) = field(NEAR, &foes);
    g.round = 2;
    for leading in 0..4 {
        let press = Some((Intent::Press, Why::Reckless));
        assert_eq!(g.custom(2, leading, false), press);
    }
    let f = &mut g.units[2].f;
    f.wounds = f.health() - 1;
    assert_eq!(g.custom(2, 2, false), None, "except close to death");
    // Hold one and the others come for you.
    assert_eq!(g.mark(3, 0), None);
    g.rules.grip = hold(2, true, HERO);
    assert_eq!(g.mark(3, 0), Some((1.8, Why::Rescue)));
    g.rules.grip = hold(2, true, 2);
    assert_eq!(g.mark(3, 0), None, "its own hold is no trouble");
}

#[test]
fn a_frozen_hero_is_left_for_last() {
    let (mut g, _) = field(NEAR, &[(Cultist, [60., 50., 0.])]);
    g.units[HERO].hostile_mut().spell = Some(discipline::Spell {
        art: Gift::Gaze,
        dice: 1,
        left: 1,
    });
    assert!(g.units[HERO].hostile().threatens());
    assert_eq!(g.mark(2, 0), Some((0.3, Why::Frozen)));
    assert_eq!(g.mark(2, 1), None);
    light(&mut g);
    assert_eq!(g.zeal(2), (0, 1), "dazzled");
}

#[test]
fn a_wraith_haunts_one_hero_and_a_stray_draws_the_dark() {
    let (mut g, _) = field(NEAR, &[(Wraith, [60., 50., 0.])]);
    assert_eq!(g.mark(2, 0), None);
    g.units[2].condition.quarry = Some((1, Person::Christof));
    assert_eq!(g.mark(2, 0), Some((1.6, Why::Haunts)));
    let (mut g, _) = field(FAR, &[(Stalker, [100., 0., 0.])]);
    assert_eq!(g.mark(2, 0), Some((1.4, Why::Strays)));
    // With nobody else left there is no stray.
    let f = &mut g.units[1].f;
    f.wounds = f.health();
    assert_eq!(g.mark(2, 0), None);
}

#[test]
fn a_show_of_power_shakes_the_watch_once() {
    let (mut g, _) = field(
        NEAR,
        &[(WatchBlade, [100., 0., 0.]), (Stalker, [100., 90., 0.])],
    );
    g.phase = Phase::Player;
    let shock = |g: &Gate| [2, 3].map(|i: usize| g.units[i].condition.nerve.shock);
    g.feel_awe(2);
    assert_eq!(shock(&g), [0, 0], "only what a hero does");
    g.feel_awe(HERO);
    g.feel_awe(HERO);
    assert_eq!(shock(&g), [1, 0]);
    assert!(logged(&g, "Mortals fear what they have just seen."));
}

#[test]
fn tastes_stay_out_of_the_first_lessons() {
    let (mut g, _) = scene(&[Kind::Captain, Kind::Szlachta, Kind::Szlachta]);
    assert!(g.first_steps());
    for i in 1..4 {
        assert_eq!((g.custom(i, 1, false), g.mark(i, 0)), (None, None));
    }
    (g.campaign.floor, g.round) = (2, 1);
    assert_eq!(g.custom(1, 1, false), Some((Intent::Guard, Why::Servants)));
    assert_eq!(g.mark(2, 0), Some((1.5, Why::Nearest)));
}

#[test]
fn a_leader_gives_orders_in_the_words_of_its_kind() {
    let heard = |foes: [(Resident, Pos); 3], line: &str| {
        (1..60).any(|seed| {
            let (mut g, _) = field(NEAR, &foes);
            g.wits = wits::Wits::from_dice(seed);
            g.plan_pack();
            logged(&g, line)
        })
    };
    let around = |lord, guard| {
        [
            (lord, [250., 0., 0.]),
            (guard, [280., 120., 0.]),
            (guard, [280., -120., 0.]),
        ]
    };
    assert!(heard(
        around(TzimElder, RevenantGuard),
        "Flesh of mine, to me!"
    ));
    assert!(heard(
        around(Curator, RevenantGuard),
        "Rise, and stand before me!"
    ));
    assert!(heard(
        around(Magus, WatchBlade),
        "Keep them off me while I work!"
    ));
}

/// Without a torch the game names something the party can do.
#[test]
fn advice_fits_the_bags() {
    let (mut g, _) = field(NEAR, &[(SewerGun, [250., 0., 0.])]);
    assert!(g.advice(Faction::Nosferatu).contains("Torchlight"));
    while g.campaign.bag.take(Item::Torch) {}
    for m in &mut g.campaign.party.others {
        while m.bag.take(Item::Torch) {}
    }
    assert!(g.advice(Faction::Nosferatu).contains("Hold one"));
}
