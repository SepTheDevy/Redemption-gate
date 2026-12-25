//! Moves, targets and powers picked by worth, and what never happens twice.
use super::*;
use crate::gate::choice::tests::{act, company, hold, play, read, scene, spent, step, turn_of};
use choice::Act;
use discipline::Gift;
use instinct::Intent;
use tactics::Condition;

/// The first foe has the turn.
fn acting(kind: Kind) -> (Gate, Handle) {
    let (mut g, h) = scene(&[kind]);
    g.turn = 1;
    g.phase = Phase::Enemy;
    (g, h)
}

fn worth_of(g: &Gate, h: &Handle, k: Attack) -> Option<f32> {
    let rated = g.rate_attacks(h, 1, false);
    rated.into_iter().find(|m| m.0 == k).map(|m| m.1)
}

/// Christof carries a bow instead of a blade.
fn archer(g: &mut Gate) {
    g.campaign.bag.ranged = true;
    g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
}

#[test]
fn poor_options_never_win_and_good_ones_share() {
    assert_eq!(
        weights(&[1., 0.5, 0.49, 0., -1.], 0.5),
        [1000, 250, 0, 0, 0]
    );
    assert_eq!(weights(&[0., -1.], 0.5), [0, 0]);
    assert!(weights(&[], 0.5).is_empty());
    let shares = [1000, 250];
    let picks = [0, 799, 800, 999, u16::MAX].map(|w| by_whim(w, &shares));
    assert_eq!(picks, [Some(0), Some(0), Some(1), Some(1), Some(1)]);
    assert_eq!(by_whim(500, &[0, 0]), None);
    assert_eq!(by_whim(500, &[]), None);
}

#[test]
fn the_attack_an_enemy_settles_on_is_the_one_it_makes() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..60 {
        let (mut g, h) = scene(&[Kind::Szlachta]);
        g.wits = wits::Wits::from_dice(seed);
        let dice = g.rng;
        g.end_turn();
        // One who still can defend is asked how before the blow falls.
        g.units[HERO].acted = false;
        for _ in 0..500 {
            if g.phase == Phase::React {
                break;
            }
            step(&mut g, &h);
        }
        // Picking a move costs the fight none of its dice.
        assert_eq!((g.phase == Phase::React, g.rng), (true, dice));
        let (round, kind) = g.units[1].condition.settled.unwrap();
        assert_eq!((round, g.maneuver()), (2, kind));
        let rows = read(&mut g, Ask::Attack);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0].pick, Pick::Attack(kind));
        assert!(rows[0].len() > 1, "{rows:#?}");
        seen.insert(dice::attack_name(kind, g.units[1].attack_weapon()).to_string());
    }
    assert!(seen.len() >= 3, "{seen:?}");
}

#[test]
fn nobody_is_brought_down_twice_running() {
    let falls = |k: &Attack| matches!(k, Attack::Tackle | Attack::Sweep | Attack::Clinch);
    let (mut g, h) = acting(Kind::Captain);
    let downs = |g: &Gate| g.rate_attacks(&h, 1, false).iter().any(|m| falls(&m.0));
    assert!(downs(&g));
    let marks: [fn(&mut Condition); 2] = [|c| c.floored = 5, |c| c.dazed = 5];
    for mark in marks {
        g.units[HERO].condition = Condition::default();
        mark(&mut g.units[HERO].condition);
        for (round, free) in [(5, false), (6, false), (7, true)] {
            g.round = round;
            assert_eq!(downs(&g), free, "round {round}");
            let special = g.signature(1).unwrap().1;
            assert_eq!(special.is_ok(), free, "round {round}");
        }
    }
    g.units[HERO].condition.prone = true;
    assert!(!downs(&g));
    assert_eq!(g.signature(1), Some((Attack::Tackle, Err(Why::Reeling))));
}

#[test]
fn a_hold_never_opens_a_fight_and_needs_a_pause() {
    let (mut g, h) = acting(Kind::Ahzra);
    let ready = |g: &mut Gate, round| {
        g.round = round;
        g.signature(1).unwrap()
    };
    assert_eq!(ready(&mut g, 1), (Attack::Clinch, Err(Why::Unready)));
    assert_eq!(ready(&mut g, 2), (Attack::Clinch, Ok(Why::Rhythm)));
    // While it holds somebody, the last round of the hold is what counts.
    g.rules.grip = hold(1, true, 1);
    g.round = 4;
    g.settle_attack(&h, 1, false);
    assert_eq!(g.units[1].condition.clinched, 4);
    assert_eq!(ready(&mut g, 4), (Attack::Clinch, Err(Why::Held)));
    g.rules.grip = None;
    for (round, free) in [(5, false), (6, false), (7, true)] {
        assert_eq!(ready(&mut g, round).1.is_ok(), free, "round {round}");
        // Other moves in between don't cut the pause short.
        g.units[1].condition.settled = Some((round, Attack::Strike));
    }
}

#[test]
fn a_hold_is_noted_and_never_called_unready_in_the_same_breath() {
    let mut holds = 0;
    for seed in 1..80 {
        let (mut g, h) = acting(Kind::Resident(Resident::Vozhd));
        g.wits = wits::Wits::from_dice(seed);
        g.settle_attack(&h, 1, false);
        let c = &g.units[1].condition;
        let held = c.settled == Some((2, Attack::Clinch));
        assert_eq!(c.clinched, if held { 2 } else { 0 });
        assert!(!g.choices.reasons.is_empty());
        assert!(g.choices.reasons.iter().all(|r| r.why != Why::Unready));
        holds += u32::from(held);
    }
    assert!(holds > 0);
}

#[test]
fn a_planned_grenade_stays_in_hand_next_to_the_hero() {
    let (mut g, h) = acting(Kind::Resident(Resident::Grenadier));
    g.units[1].at = [90., 0., 0.];
    g.units[1].condition.settled = Some((2, Attack::Grenade));
    assert_eq!(g.signature(1), Some((Attack::Grenade, Err(Why::TooClose))));
    g.enemy_attack(&h);
    assert_ne!(g.maneuver(), Attack::Grenade);
}

#[test]
fn the_marker_tells_finding_its_feet_from_an_attack() {
    use marks::Stance;
    let sign = |kind, set: fn(&mut Gate)| {
        let (mut g, _) = scene(&[kind]);
        g.units[1].at = [200., 0., 0.];
        g.units[1].condition.intent = Intent::Press;
        set(&mut g);
        g.stance(1)
    };
    let prone = |g: &mut Gate| g.units[1].condition.prone = true;
    let ghoul = Kind::Szlachta;
    assert_eq!(sign(ghoul, |_| ()), Some(Stance::Attack));
    assert_eq!(sign(ghoul, prone), Some(Stance::Rise));
    // This one shoots from the ground.
    let gunman = Kind::Resident(Resident::LeopoldAide);
    assert_eq!(sign(gunman, prone), Some(Stance::Attack));
    let stumble = |g: &mut Gate| {
        spent(g);
        g.units[1].condition.stumble = true;
    };
    assert_eq!(sign(ghoul, stumble), Some(Stance::Rise));
}

#[test]
fn a_repeated_move_wears_off_and_the_plain_blow_does_not() {
    let (mut g, h) = acting(Kind::Szlachta);
    for (k, wears) in [(Attack::Limb, true), (Attack::Strike, false)] {
        g.units[1].condition.settled = None;
        let fresh = worth_of(&g, &h, k).unwrap();
        g.units[1].condition.settled = Some((1, k));
        let again = worth_of(&g, &h, k).unwrap();
        assert_eq!(again < fresh * 0.7, wears, "{k:?} {fresh} {again}");
        g.units[1].condition.settled = Some((0, k));
        assert_eq!(worth_of(&g, &h, k), Some(fresh));
    }
}

#[test]
fn a_gunman_aims_at_the_head_after_a_steady_round_and_with_room() {
    let (mut g, h) = acting(Kind::Resident(Resident::LeopoldAide));
    let head = |g: &Gate| {
        g.rate_attacks(&h, 1, false)
            .iter()
            .any(|m| m.0.ranged() && matches!(m.0.aimed(), Some((_, Location::Head, _))))
    };
    g.units[1].at = [200., 0., 0.];
    assert!(!head(&g));
    let shot = g.shots(1)[0];
    assert!(shot.ranged());
    g.units[1].condition.settled = Some((1, shot));
    assert!(head(&g));
    g.units[1].at = [150., 0., 0.];
    assert!(!head(&g));
}

#[test]
fn a_grenade_counts_everybody_near_the_target() {
    let k = Kind::Resident(Resident::Grenadier);
    let (mut g, _) = scene(&[k, Kind::Szlachta]);
    g.units[1].at = [250., 0., 0.];
    g.units[2].at = [250., 80., 0.];
    assert_eq!(g.blast(1, HERO), 1.);
    // A friend at the target's side, and one more fool too close himself.
    g.units[2].at = [60., 0., 0.];
    assert!((g.blast(1, HERO) - 0.4).abs() < 1e-3);
    g.units[1].at = [90., 0., 0.];
    assert!((g.blast(1, HERO) - 0.16).abs() < 1e-3);
    let (mut g, _) = company();
    g.units[2].at = [250., 0., 0.];
    assert!((g.blast(2, HERO) - 1.6).abs() < 1e-3);
}

#[test]
fn enemies_see_a_bow_and_never_whether_it_is_loaded() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    let far = [250., 0., 0.];
    assert!(!g.under_aim(far));
    archer(&mut g);
    assert!(g.under_aim(far));
    while g.campaign.bag.take(Item::Arrow) {}
    assert_eq!(g.campaign.bag.count(Item::Arrow), 0);
    assert!(g.under_aim(far));
    assert!(!g.under_aim([90_000., 0., 0.]));
}

#[test]
fn targets_are_picked_for_a_reason() {
    let rate = |set: fn(&mut Gate)| {
        let (mut g, _) = company();
        set(&mut g);
        let r = g.rate_heroes(2);
        assert_eq!((r[0].0, r[1].0), (0, 1));
        ((r[0].1, r[0].2, r[0].3), (r[1].1, r[1].2, r[1].3))
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");
    let base = rate(|_| ());
    assert_eq!((base.0.1, base.1.1), (Why::InReach, Why::Weakest));
    // Nobody hounds the wounded.
    let hurt = rate(|g| g.units[1].f.wounds = 2);
    near(hurt.1.0, base.1.0);
    let grudge = rate(|g| g.units[2].condition.grudge = Some(Person::Wilhem));
    near(grudge.1.0, base.1.0 * 1.3);
    assert_eq!(grudge.1.1, Why::Grudge);
    let again = rate(|g| g.units[2].condition.quarry = Some((1, Person::Wilhem)));
    near(again.1.0, base.1.0 * 1.25);
    assert_eq!(again.1.1, Why::Foe);
    let busy = rate(|g| {
        let mut u = Unit::new(12, 91, Kind::Szlachta, [0., 100., 0.], 0);
        u.engaged = true;
        u.condition.quarry = Some((2, Person::Wilhem));
        g.units.push(u);
    });
    // Two attackers share two heroes, unless there is a reason.
    assert!(busy.1.0 < base.1.0 * 0.05);
    assert_eq!(busy.1.2, Why::Busy);
    let hidden = rate(|g| {
        g.units[1].wild_mut().shelter = Some(discipline::Art::Meld);
    });
    assert!(hidden.1.0 < base.1.0 * 0.05);
    assert_eq!(hidden.1.2, Why::Sheltered);
    // Out of a whole walk's reach, the other one counts for far more.
    let far = rate(|g| {
        g.units[1].at = [-290., -290., 0.];
        g.units[2].f.mods.speed_divisor = 0;
    });
    assert!(far.1.0 < base.1.0 * 0.5);
    assert_eq!((far.1.1, far.1.2), (Why::Nearest, Why::Farther));
}

#[test]
fn a_stake_hunter_prefers_the_vampire() {
    let (mut g, _) = company();
    let u = &mut g.units[2];
    u.kind = Kind::Resident(Resident::StakeHunter);
    g.units[1].f.vampire = false;
    assert!(g.units[0].f.vampire);
    let r = g.rate_heroes(2);
    assert_eq!((r[0].2, r[1].2), (Why::Prey, Why::Weakest));
}

#[test]
fn both_heroes_are_attacked_over_many_fights() {
    let mut count = [0; 2];
    for seed in 1..80 {
        let (mut g, _) = company();
        g.wits = wits::Wits::from_dice(seed);
        let dice = g.rng;
        g.pick_quarry(2);
        assert_eq!(g.rng, dice);
        let who = g.hero().person.unwrap();
        assert_eq!(g.units[2].condition.quarry, Some((2, who)));
        let rows = read(&mut g, Ask::Target);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].len(), rows[0][0].pick), (2, Pick::Hero(who)));
        count[usize::from(who == Person::Wilhem)] += 1;
    }
    assert!(count.iter().all(|&n| n >= 15), "{count:?}");
}

#[test]
fn a_fallen_enemy_gets_up_and_does_nothing_else() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.units[1].condition.prone = true;
    let rows = play(&mut g, &h);
    let turns: Vec<_> = rows.iter().filter(|c| c.ask == Ask::Turn).collect();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].options, [act(Act::Rise, Why::Prone)]);
    assert!(!g.units[1].condition.prone);
    assert_eq!(g.hero().f.wounds, 0);
    // A gunman shoots from where he lies.
    let shot = turn_of(Kind::Resident(Resident::LeopoldAide), |g| {
        g.units[1].at = [200., 0., 0.];
        g.units[1].condition.prone = true;
    });
    assert_eq!(shot[0].pick, Pick::Turn(Act::Attack));
}

#[test]
fn a_helpless_enemy_backs_off_but_can_be_caught() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    spent(&mut g);
    let from = g.units[1].at;
    let rows = play(&mut g, &h);
    assert!(
        rows.iter()
            .any(|c| c.options == [act(Act::Retreat, Why::Helpless)])
    );
    let (to, hero) = (g.units[1].at, g.hero().at);
    let stride = distance(from, to);
    assert!(distance(to, hero) > distance(from, hero) + 0.1 * METRE);
    assert!(stride <= (6. * METRE).min(g.hero().f.movement() * METRE / 2.) + 1.);
    assert!(g.map.sight(&h, hero, to) && g.map.sight(&h, to, hero));
}

#[test]
fn blood_comes_before_flight() {
    let hurt = |blood| {
        turn_of(Kind::Szlachta, |g| {
            spent(g);
            let u = &mut g.units[1];
            u.blood = blood;
            u.f.wounds = u.f.boxes(3);
            // Stay with the plain guard, so the healing is its own idea.
            u.condition.intent = Intent::Guard;
        })
    };
    // Healed, but without dice to defend: it still steps back.
    assert_eq!(hurt(3), [act(Act::Retreat, Why::Helpless)]);
    let (mut g, h) = scene(&[Kind::Szlachta]);
    spent(&mut g);
    g.units[1].blood = 3;
    g.units[1].f.wounds = g.units[1].f.boxes(3);
    let before = g.units[1].f.wounds;
    play(&mut g, &h);
    assert_eq!(g.units[1].blood, 2);
    assert!(g.units[1].f.wounds < before);
}

#[test]
fn nobody_runs_at_a_bow_with_the_guard_down() {
    let walk = |bow: bool| {
        let (mut g, h) = scene(&[Kind::Szlachta]);
        if bow {
            archer(&mut g);
        }
        g.units[HERO].at = [-290., -290., 0.];
        g.units[1].at = [290., 290., 0.];
        g.units[1].condition.hobbled = true;
        let rows = play(&mut g, &h);
        assert!(
            rows.iter()
                .any(|c| c.options[0] == act(Act::Advance, Why::Closing))
        );
        g.history.iter().any(|x| x.contains("advances on guard"))
    };
    assert_eq!((walk(true), walk(false)), (true, false));
}

#[test]
fn the_edge_of_the_fight_is_no_place_under_a_drawn_bow() {
    let circle = |bow: bool| {
        turn_of(Kind::Szlachta, |g| {
            if bow {
                archer(g);
            }
            g.units[1].at = [250., 0., 0.];
            g.units[1].condition.intent = Intent::Circle;
        })
    };
    assert_eq!(circle(false), [act(Act::Circle, Why::Space)]);
    assert_eq!(circle(true), [act(Act::Guard, Why::Aimed)]);
}

#[test]
fn powers_fit_the_moment() {
    let k = Kind::Resident(Resident::Mercurio);
    let gift = |set: fn(&mut Gate)| {
        let (mut g, _) = acting(k);
        g.units[1].condition.intent = Intent::Press;
        set(&mut g);
        g.ready_gift(1)
    };
    let friend = |g: &mut Gate| {
        for n in 0..2 {
            let at = [0., 58. + 58. * n as f32, 0.];
            let mut u = Unit::new(9 + n, 90 + n as usize, Kind::Szlachta, at, 0);
            u.engaged = true;
            g.units.push(u);
            g.hud.views.visible.push(true);
        }
    };
    // Holding a hero down pays when others are there to use it.
    assert_eq!(gift(friend), Some(Gift::Rigor));
    // On a hero who is only just back up it is a waste.
    let (mut g, _) = acting(k);
    friend(&mut g);
    g.units[HERO].condition.floored = 1;
    for whim in 0..1000 {
        g.units[1].condition.whim = whim;
        assert_ne!(g.ready_gift(1), Some(Gift::Rigor));
    }
    // The marker keeps showing the power the turn will use.
    let (mut g, h) = acting(k);
    for whim in [0, 300, 600, 999] {
        g.units[1].condition.whim = whim;
        let shown = g.ready_gift(1);
        assert_eq!(shown, g.ready_gift(1));
        let (mut one, _) = acting(k);
        one.units[1].condition.whim = whim;
        assert_eq!(one.enemy_disciplines(&h, 1), shown.is_some());
        assert_eq!(one.units[1].hostile().used.last().copied(), shown);
    }
}

#[test]
fn a_fighter_saved_before_there_were_plans_loads_without_one() {
    let c = Condition {
        whim: 512,
        settled: Some((3, Attack::Limb)),
        quarry: Some((3, Person::Wilhem)),
        grudge: Some(Person::Christof),
        floored: 2,
        clinched: 5,
        ..Default::default()
    };
    let mut saved = serde_json::to_value(&c).unwrap();
    let back: Condition = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), saved);
    let map = saved.as_object_mut().unwrap();
    for key in ["whim", "settled", "quarry", "grudge", "floored", "clinched"] {
        assert!(map.remove(key).is_some(), "{key}");
    }
    let old: Condition = serde_json::from_value(saved).unwrap();
    assert_eq!((old.whim, old.settled), (0, None));
    assert_eq!((old.floored, old.clinched), (0, 0));
    assert_eq!((old.quarry, old.grudge), (None, None));
}

/// A knocked-away weapon is gone for the fight. What is left are fists, kicks
/// and whatever the Grenadier has on the belt.
#[test]
fn a_disarmed_foe_plans_with_its_body_alone() {
    use Resident::*;
    for (kind, special) in [
        (LeopoldAide, None),
        (SewerGun, None),
        (StakeAide, None),
        (Harpoon, None),
        (Incinerator, None),
        (BowGhoul, None),
        (RedKnight, None),
        (SewerLauncher, None),
        (Grenadier, Some(Attack::Grenade)),
        (HolyAide, Some(Attack::Vial)),
        (Mercurio, Some(Attack::Sweep)),
        (Stalker, Some(Attack::Tackle)),
    ] {
        let (mut g, h) = acting(Kind::Resident(kind));
        g.units[1].at = [200., 0., 0.];
        g.units[1].condition.disarmed = true;
        assert_eq!(g.signature(1).map(|s| s.0), special, "{kind:?}");
        assert!(g.shots(1).is_empty(), "{kind:?}");
        let throws = matches!(special, Some(Attack::Grenade | Attack::Vial));
        assert_eq!(g.can_shoot(1), throws, "{kind:?}");
        assert_eq!(g.plain_attack(1), (Attack::Punch, Why::Bare), "{kind:?}");
        g.units[1].at = [40., 0., 0.];
        for seed in 1..12 {
            g.wits = wits::Wits::from_dice(seed);
            g.settle_attack(&h, 1, true);
            let k = g.maneuver();
            let armed = matches!(
                k,
                Attack::Stake
                    | Attack::StakeBolt
                    | Attack::Jet
                    | Attack::Shot
                    | Attack::Great
                    | Attack::Strike
            );
            assert!(!armed && k.fire().is_none(), "{kind:?} {k:?}");
        }
    }
}

/// From the ground a gunman fires. It never kicks, walks or reloads there, and
/// the marker says the same.
#[test]
fn a_gunman_on_the_ground_fires_or_gets_up() {
    use marks::Stance;
    let gunman = Kind::Resident(Resident::LeopoldAide);
    for seed in 1..30 {
        for near in [40., 200.] {
            let (mut g, h) = acting(gunman);
            g.wits = wits::Wits::from_dice(seed);
            g.units[1].at = [near, 0., 0.];
            g.units[1].condition.prone = true;
            g.settle_attack(&h, 1, false);
            let k = g.maneuver();
            assert!(k.ranged(), "{near} {k:?}");
            assert!(g.rate_attacks(&h, 1, true).iter().all(|m| m.0.ranged()));
        }
    }
    // Without a round in the gun it gets up, whatever is left in the pouch.
    let (mut g, h) = scene(&[gunman]);
    let start = [200., 0., 0.];
    g.units[1].at = start;
    g.units[1].condition.prone = true;
    g.units[1].condition.intent = Intent::Press;
    assert_eq!(g.stance(1), Some(Stance::Attack));
    let mut a = g.ammo(1).unwrap();
    a.loaded = Default::default();
    a.spare = 3;
    g.store_ammo(a);
    assert_eq!(g.stance(1), Some(Stance::Rise));
    let rows = play(&mut g, &h);
    let turns: Vec<_> = rows.iter().filter(|c| c.ask == Ask::Turn).collect();
    assert_eq!(turns[0].options, [act(Act::Rise, Why::Prone)]);
    let u = &g.units[1];
    assert!(!u.condition.prone && u.condition.stood > 0);
    assert_eq!(u.at, start);
}
