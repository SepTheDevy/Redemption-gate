//! The waits themselves: the same at every frame rate, after every load.
use super::*;

/// One fight. The player decides at moments that all frame rates share.
fn fight(seed: u64, frame: u32) -> (Vec<String>, Vec<u32>, u32) {
    played(Bout::new(seed, 2, frame), |_| {}, |b, _| play_on(b))
}

/// Plays a fight to its end. `press` comes before every picture, `decide`
/// whenever the player is asked.
fn played(
    mut b: Bout,
    press: impl Fn(&mut Gate),
    decide: impl Fn(&mut Bout, usize),
) -> (Vec<String>, Vec<u32>, u32) {
    const STEP: u32 = 32;
    let frame = b.frame;
    let mut turns = Vec::new();
    let mut asked = 0;
    let mut last = (b.g.round, b.g.turn);
    for _ in 0..2_000 {
        for _ in 0..(STEP / frame).max(1) {
            press(&mut b.g);
            b.picture();
            if (b.g.round, b.g.turn) != last {
                last = (b.g.round, b.g.turn);
                turns.push(b.now);
            }
        }
        if !matches!(b.g.phase, Phase::Player | Phase::React) || !b.g.ready() {
            if matches!(b.g.phase, Phase::Defeat | Phase::Explore) {
                break;
            }
            continue;
        }
        decide(&mut b, asked);
        asked += 1;
    }
    (b.g.history.to_vec(), turns, b.now)
}

/// Strikes who stands close and hands the turn on after it.
fn play_on(b: &mut Bout) {
    let near = (1..b.g.units.len()).find(|&i| b.g.units[i].alive() && b.g.range(i) < 260.);
    match near {
        Some(i) if b.g.phase == Phase::Player && !b.g.hero().acted => {
            b.g.act(&b.h, Action::Against(i, Attack::Strike));
            if matches!(b.g.panel, Panel::Targeting(..)) {
                b.g.act(&b.h, Action::ConfirmAttack);
            }
        }
        _ => b.g.act(&b.h, Action::End),
    }
}

#[test]
fn a_fight_takes_as_long_at_every_frame_rate() {
    let mut count = 0;
    for seed in 1..12 {
        let (events, turns, all) = fight(seed, 4);
        count += turns.len();
        for frame in [16, 32] {
            let (e, t, a) = fight(seed, frame);
            assert_eq!(e, events, "{frame} ms");
            assert_eq!(t.len(), turns.len(), "{frame} ms");
            for (n, (a, b)) in t.iter().zip(&turns).enumerate() {
                assert!(a.abs_diff(*b) <= frame, "turn {n}: {a} and {b}");
            }
            assert!(a.abs_diff(all) <= 32, "{a} and {all}");
        }
    }
    assert!(count > 100, "{count} turns");
}

#[test]
fn the_dice_do_not_know_how_fast_a_fight_is_shown() {
    for seed in 1..12 {
        let normal = fight(seed, 16);
        for (foes, hurry) in [(1, false), (2, false), (0, true), (2, true)] {
            let mut b = Bout::new(seed, 2, 16);
            b.g.settings.foes = foes;
            let press = |g: &mut Gate| g.tempo.hurry = hurry && g.others_act();
            let (events, turns, all) = played(b, press, |b, _| play_on(b));
            assert_eq!(events, normal.0, "speed {foes}, hurry {hurry}");
            assert_eq!(turns.len(), normal.1.len());
            assert!(all <= normal.2, "{all} and {}", normal.2);
        }
    }
}

/// Everything a turn can be spent on, one after the other.
fn play_all(b: &mut Bout, n: usize) {
    use Action as A;
    let foe = (1..b.g.units.len())
        .filter(|&i| b.g.units[i].alive())
        .min_by(|&i, &j| b.g.range(i).total_cmp(&b.g.range(j)));
    let Some(foe) = foe else {
        return;
    };
    b.g.target = Some(foe);
    let at = b.g.hero().at;
    let blow = Some(Step::Attack(Attack::Strike, None));
    let all = [
        A::Plan(Plan::Series(Series([blow, blow, None, None]))),
        A::Move([at[0] * 0.5, at[1] + 60., 0.]),
        A::Delay,
        A::Against(foe, Attack::Kick),
        A::WaitFor(foe),
        A::Plan(Plan::Torch),
        A::Against(foe, Attack::Tackle),
        A::Defend(Defense::Dodge(0)),
        A::Plan(Plan::Aim),
        A::Plan(Plan::Prone),
        A::Against(foe, Attack::Great),
        A::Plan(Plan::Rise(false)),
        A::Sprint,
        A::Plan(Plan::Guard(Defense::Parry(0))),
    ];
    let cmd = all[n % all.len()];
    let before = (b.g.phase, b.g.turn, b.g.history.len());
    if b.g.usable(cmd) || matches!(cmd, A::Against(..)) {
        b.g.act(&b.h, cmd);
    }
    if b.g.ready() && before == (b.g.phase, b.g.turn, b.g.history.len()) {
        play_on(b);
    }
}

#[test]
fn no_way_to_spend_a_turn_stops_or_changes_a_fight() {
    let (mut won, mut lost, mut rounds) = (0, 0, 0);
    for seed in 1..25 {
        let run = |frame, foes, hurry| {
            let mut b = Bout::new(seed * 31, 1 + seed as usize % 2, frame);
            b.g.settings.foes = foes;
            b.g.campaign.bag.add(Item::Torch, 3);
            let press = |g: &mut Gate| {
                g.tempo.hurry = hurry && g.others_act();
                // Nobody acts out of turn, and the order never runs away.
                assert!(g.turn <= g.order.len() && g.timer <= 2_000);
            };
            played(b, press, play_all)
        };
        let normal = run(16, 0, false);
        let fell = normal.0.iter().any(|e| e.contains("has fallen"));
        lost += usize::from(fell);
        won += usize::from(!fell && normal.2 < 64_000);
        rounds += normal.1.len();
        // 250, 31 and 30 pictures per second, and a hurried fight.
        for (frame, foes, hurry) in [(4, 0, false), (32, 0, false), (33, 1, false), (16, 2, true)] {
            let other = run(frame, foes, hurry);
            let same = normal.0.iter().zip(&other.0).position(|(a, b)| a != b);
            assert_eq!(same, None, "seed {seed}, {frame} ms, speed {foes}");
            assert_eq!(other.0.len(), normal.0.len(), "seed {seed}, {frame} ms");
        }
    }
    let count = format!("{won} won, {lost} lost, {rounds} turns");
    assert!(
        won > 2 && lost > 2 && won + lost > 15 && rounds > 300,
        "{count}"
    );
}

#[test]
fn a_fight_goes_on_soon_after_a_kill() {
    let mut b = Bout::new(442, 2, 4);
    while b.g.units[1].alive() {
        b.g.units[1].f.wounds += 1;
    }
    b.g.units[1].f.wounds -= 1;
    b.g.attack(&b.h, Attack::Strike);
    b.until(|g| g.pending.is_some());
    // The dice may miss. Then the next blow kills.
    for _ in 0..20 {
        b.until(|g| g.pending.is_none());
        let from = b.now;
        if !b.g.units[1].alive() {
            b.until(|g| g.phase == Phase::Player && g.ready());
            assert!(b.now - from <= 304, "{}", b.now - from);
            return;
        }
        b.until(|g| g.ready());
        b.g.units[HERO].acted = false;
        b.g.attack(&b.h, Attack::Strike);
    }
    panic!("twenty blows and no kill");
}

#[test]
fn a_command_after_the_impact_runs_as_soon_as_the_figure_can() {
    let mut b = Bout::new(442, 2, 16);
    b.g.attack(&b.h, Attack::Strike);
    b.until(|g| g.pending.is_some());
    b.until(|g| g.pending.is_none());
    assert!(!b.g.ready());
    b.tap(Dik::SPACE);
    let took = b.until(|g| g.turn == 1);
    assert!(took <= 400, "{took}");
}

/// An empty pistol in the hand and the rounds for it.
fn pistol(g: &mut Gate) {
    let bag = &mut g.campaign.bag;
    bag.clear_slot(Slot::Ranged);
    bag.add(Item::Pistol, 1);
    bag.add(Item::Nine, 15);
    assert!(bag.equip(Item::Pistol));
}

#[test]
fn reloading_costs_the_action_but_not_the_turn() {
    let mut b = Bout::new(442, 1, 4);
    pistol(&mut b.g);
    let empty = b.g.campaign.bag.load(Gun::Pistol);
    b.g.begin_reload(false);
    assert!(b.g.rules.loading.is_some(), "{}", b.g.note);
    let took = b.until(|g| g.ready());
    assert!(took.abs_diff(pace::RELOAD) <= 4, "{took}");
    b.wait(1_500);
    assert_eq!((b.g.phase, b.g.turn), (Phase::Player, 0));
    assert!(b.g.hero().acted, "the action is the price");
    assert_ne!(b.g.campaign.bag.load(Gun::Pistol), empty);
}

#[test]
fn a_reload_steadies_nobody_and_a_pass_does() {
    let mut b = Bout::new(442, 1, 16);
    pistol(&mut b.g);
    let dice = |g: &Gate| {
        let blow = Attack::Strike;
        g.attack_profile(blow, 1).attack_pool(blow)
    };
    b.g.units[HERO].condition.stumble = true;
    b.g.units[1].condition.face([40., 0., 0.], [0.; 3]);
    b.g.units[HERO].f.wounds = 6;
    b.g.units[HERO].condition.moved = 2. * METRE;
    assert_eq!(dice(&b.g), 0);
    let before = b.g.units[HERO].condition.clone();
    b.g.begin_reload(false);
    b.until(|g| g.ready());
    assert!(b.g.hero().acted && b.g.hero().condition.stumble);
    b.g.units[HERO].condition = before;
    b.g.units[HERO].acted = false;
    b.g.end_turn();
    assert!(!b.g.hero().condition.stumble);
}

#[test]
fn figures_that_get_up_hold_the_first_command_for_a_moment_only() {
    let mut b = Bout::new(442, 1, 16);
    b.g.waking = (pace::RISE, vec![2]);
    b.picture();
    assert!(!b.g.ready());
    let took = b.until(|g| g.ready());
    assert!(b.own() && took <= pace::RISE, "{took}");
}

#[test]
fn a_fight_goes_on_the_same_after_a_load() {
    let path = std::env::temp_dir().join(format!("vtm-pace-{}.json", std::process::id()));
    let end = |b: &mut Bout| {
        for _ in 0..12 {
            b.decision();
            if b.g.phase == Phase::Defeat {
                break;
            }
            play_on(b);
        }
        b.decision();
        b.g.turn_snapshot().unwrap()
    };
    // At an own turn, at a question and with a weapon half loaded.
    for (asked, loading) in [(false, false), (true, false), (false, true)] {
        let moment = |seed| {
            let mut b = Bout::new(seed, 2, 16);
            if loading {
                pistol(&mut b.g);
            }
            b.g.checkpoint = b.g.campaign.clone();
            for n in 0..40 {
                b.decision();
                if !b.g.can_save_turn() {
                    return None;
                }
                if n > 3 && asked == (b.g.phase == Phase::React) {
                    return Some(b);
                }
                play_on(&mut b);
            }
            None
        };
        let mut b = (5..60).find_map(moment).expect("a fight with this moment");
        if loading {
            b.g.begin_reload(false);
            b.wait(160);
            assert!(!b.g.ready() && b.g.rules.loading.is_some());
        }
        b.g.write_turn(&path).unwrap();
        // A hurried turn and a kept press belong to the moment, not to the save.
        b.g.tempo.quiet = 0;
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut c = Bout::new(5, 2, 16);
        for (new, u) in c.g.units.iter_mut().zip(&b.g.units) {
            new.at = u.at;
            new.f = u.f;
            new.condition = u.condition.clone();
            (new.score, new.rating, new.blood) = (u.score, u.rating, u.blood);
            (new.acted, new.engaged) = (u.acted, u.engaged);
            new.cell = c.g.map.locate(u.at).0;
        }
        c.g.campaign = serde_json::from_value(v["expedition"].clone()).unwrap();
        c.g.checkpoint = serde_json::from_value(v["checkpoint"].clone()).unwrap();
        macro_rules! field {
            ($($name:ident),*) => {
                $(c.g.$name = serde_json::from_value(v[stringify!($name)].clone()).unwrap();)*
            };
        }
        field!(
            phase, round, order, turn, target, guard, armed, aim, sprint, remaining
        );
        field!(rules, turns, rng, wits);
        assert_eq!(end(&mut c), end(&mut b), "asked {asked}, loading {loading}");
    }
    std::fs::remove_file(path).unwrap();
}
