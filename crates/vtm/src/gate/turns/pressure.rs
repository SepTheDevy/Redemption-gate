//! Matched starting positions to isolate decisions from the route and loot.
//! Full plays use the actual navmesh and original AI templates as well.
use super::*;

#[test]
#[ignore = "Read the installed scene and the resolved AI files from VTM_DATA"]
fn mine_enemy_sources() {
    use vtm_formats::{archive::Resource, ent::ai::AiClass};
    let root = std::env::var_os("VTM_DATA").expect("Pass the local game archives directory");
    let mut game = Install::open(std::path::Path::new(&root)).unwrap();
    let mut seen = std::collections::BTreeMap::new();
    let mut roster = std::collections::BTreeMap::new();
    for floor in 0..=3 {
        let (map, scene) = if floor == 0 {
            ("P1_CNVT.nil".into(), "CNVT_3_1.nsd".into())
        } else {
            (format!("P1_SIM{floor}.nil"), format!("SIM{floor}_5_1.nsd"))
        };
        let world = game
            .chronicle_location(map.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        for (i, t) in world.things.iter().enumerate() {
            let Some(kind) = Kind::from(&t.tmpl) else {
                continue;
            };
            // These are Redemption's own AI entries, not tabletop ratings.
            let (ai, powers): (_, &[(&str, i32)]) = match kind {
                Kind::Szlachta if floor == 0 => ("enemySkeleton.nai", &[]),
                Kind::Rat | Kind::Leader => ("enemyGhoulRat.nai", &[]),
                Kind::Szlachta | Kind::Captain => {
                    ("enemySzlachta.nai", &[("BloodHealing", 1), ("Potence", 1)])
                }
                Kind::WarGhoul => (
                    "enemyWarGhoul.nai",
                    &[("BloodHealing", 1), ("Potence", 1), ("Fortitude", 1)],
                ),
                Kind::Ahzra => (
                    "bossAhzra.nai",
                    &[("BloodHealing", 2), ("BloodStrength", 2), ("Beckoning", 2)],
                ),
                Kind::Knight | Kind::Christof | Kind::Resident(_) => unreachable!(),
            };
            let role =
                Role::from_scene(kind, floor, &t.tmpl, t.class.as_deref().unwrap_or_default());
            *roster.entry((floor, role)).or_insert(0_u32) += 1;
            let f = role.fighter();
            assert_eq!(f.ghoul, t.actor_kind == 1);
            assert_eq!(f.vampire, t.actor_kind == 0);
            assert_eq!(
                role.infectious(),
                t.class.as_deref() == Some(&b"ClassInfectious"[..])
            );
            match role {
                Role::Convent => assert_eq!(t.max_health, 40.0),
                Role::WarGhoul => {
                    assert!(
                        t.model
                            .as_deref()
                            .unwrap()
                            .eq_ignore_ascii_case(b"szlachta2.nod")
                    );
                    assert!(
                        t.default_weapon
                            .as_deref()
                            .unwrap()
                            .eq_ignore_ascii_case(b"claw_szlachta2")
                    );
                }
                Role::Ahzra => {
                    assert_eq!(t.stats[9], 7.0);
                    assert!(
                        t.modifier(26)
                            .unwrap()
                            .name()
                            .eq_ignore_ascii_case(b"tzimisce")
                    );
                }
                _ => {}
            }
            assert_eq!(t.actor_kind, if kind == Kind::Ahzra { 0 } else { 1 });
            let name = t.ai.as_deref().unwrap_or_default();
            let text = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
            let mut list = Vec::new();
            if !name.is_empty() {
                let mut stream = game
                    .res
                    .open_resource(&game.fs, &Resource::Ai(name))
                    .unwrap();
                let cfg = AiClass::parse(
                    &crate::data::read_all(&mut stream.stream),
                    &game.tables.disciplines,
                );
                for power in cfg.disciplines {
                    list.push((text(&power.name), power.level));
                }
            }
            assert_eq!(text(name), ai);
            let resolved: Vec<_> = list.iter().map(|(p, n)| (p.as_str(), *n)).collect();
            assert_eq!(resolved, powers, "{ai}");
            let key = format!(
                "floor {floor} {} type {} class {} motion {} weapon {} AI {} {list:?}",
                t.tmpl,
                t.actor_kind,
                text(t.class.as_deref().unwrap_or_default()),
                text(t.motion_set.as_deref().unwrap_or_default()),
                text(t.default_weapon.as_deref().unwrap_or_default()),
                text(name)
            );
            seen.entry(key).or_insert_with(Vec::new).push(i);
        }
    }
    for (profile, slots) in &seen {
        println!("{profile} {slots:?}");
    }
    assert_eq!(seen.values().map(Vec::len).sum::<usize>(), 61);
    use Role::*;
    assert_eq!(
        roster,
        [
            ((0, Convent), 2),
            ((1, Rat), 10),
            ((1, FeverRat), 8),
            ((1, Leader), 2),
            ((1, Feeder), 2),
            ((1, Scout), 2),
            ((1, Guard), 7),
            ((2, FeverRat), 2),
            ((2, Leader), 5),
            ((2, FeverLeader), 3),
            ((2, Sentry), 7),
            ((2, Hunter), 3),
            ((2, Carrier), 4),
            ((2, Captain), 1),
            ((2, FeverCaptain), 1),
            ((2, WarGhoul), 1),
            ((3, Ahzra), 1)
        ]
        .into_iter()
        .collect()
    );
}

fn pack() -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(442, Campaign::starting(true, false, Level::Standard), None);
    g.map = nav::Map::practice_floor();
    for (i, (kind, at)) in [
        (Kind::Christof, [0.; 3]),
        (Kind::Szlachta, [40., -29., 0.]),
        (Kind::Szlachta, [40., 29., 0.]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut u = Unit::new((i + 1) as i32, 29 + i, kind, at, 0);
        u.engaged = true;
        u.f = if i == 0 {
            Gate::equipped_fighter(&g.campaign, 0)
        } else {
            kind.opponent(&g.campaign)
        };
        u.score = 15 - i as i16;
        u.rating = u.f.initiative(1).1;
        u.condition.facing = if i == HERO { [1., 0.] } else { [-1., 0.] };
        g.units.push(u);
    }
    g.order = vec![HERO, 1, 2];
    g.round = 1;
    g.phase = Phase::Player;
    g.target = Some(1);
    g.plan_pack();
    (g, h)
}

#[test]
fn alarm_distance_and_initiative_are_independent_of_frame_time() {
    let run = |dt| {
        let (mut g, h) = pack();
        g.phase = Phase::Explore;
        g.order.clear();
        g.units.truncate(2);
        for u in &mut g.units {
            u.engaged = false;
        }
        g.units[HERO].at = [-200., 0., 0.];
        g.units[1].at = [200., 0., 0.];
        assert!(g.walk_to(&h, HERO, [200., 0., 0.], Goal::Ground));
        for _ in 0..500 {
            if g.walk.is_none() {
                break;
            }
            g.advance(&h, dt);
        }
        assert!(g.walk.is_none() && g.units[1].engaged);
        assert_eq!(g.hero().at, [-50., 0., 0.]);
        (g.hero().at, g.order, g.rng)
    };
    let expected = run(100);
    for dt in [1, 7, 16, 33, 40, 67, 144, 1_000] {
        assert_eq!(run(dt), expected, "{dt} ms");
    }
}

#[test]
fn redirecting_a_walk_inside_an_alarm_still_starts_the_encounter() {
    let (mut g, h) = pack();
    g.phase = Phase::Explore;
    g.order.clear();
    g.units.truncate(2);
    for u in &mut g.units {
        u.engaged = false;
    }
    g.units[HERO].at = [-200., 0., 0.];
    g.units[1].at = [200., 0., 0.];
    assert!(g.walk_to(&h, HERO, [200., 0., 0.], Goal::Ground));
    g.advance(&h, 321);
    assert_eq!(g.phase, Phase::Explore);
    assert!(g.range(1) < 285.);
    g.act(&h, Action::Move([0., 200., 0.]));
    assert!(g.walk.is_none());
    assert!(g.units[1].engaged);
    assert_ne!(g.phase, Phase::Explore);
}

#[test]
fn wounded_approach_preserves_the_last_attack_die_at_every_frame_rate() {
    let run = |dt| {
        let (mut g, h) = pack();
        g.units.truncate(2);
        g.order = vec![1, HERO];
        g.phase = Phase::Enemy;
        g.units[1].assign(Role::Carrier, &g.campaign);
        g.units[1].f.wounds = 4;
        g.units[1].at = [g.reach(1) + 49., 0., 0.];
        g.remaining = 3. * METRE;
        assert!(g.walk_to(&h, 1, g.hero().at, Goal::Enemy(HERO)));
        for _ in 0..500 {
            if g.walk.is_none() {
                break;
            }
            g.advance(&h, dt);
        }
        assert!(g.walk.is_none());
        let f = g.offense(1, Attack::Strike, HERO);
        assert_eq!(f.mods.attack_penalty, 1);
        assert_eq!(f.attack_pool(Attack::Strike), 1);
        assert_eq!(g.phase, Phase::React);
        (
            g.units[1].at,
            g.units[1].condition.moved,
            g.remaining,
            g.rng,
        )
    };
    let expected = run(100);
    for dt in [1, 7, 16, 33, 40, 67, 144, 1_000] {
        assert_eq!(run(dt), expected, "{dt} ms");
    }
}

#[test]
fn walking_charges_each_bend_and_interpolates_between_checks() {
    let (mut g, h) = pack();
    g.remaining = 110.;
    assert!(g.walk_to(&h, HERO, [0., 25., 0.], Goal::Ground));
    g.walk.as_mut().unwrap().route = [[25., 0., 0.], [25., 25., 0.], [0., 25., 0.]].into();
    g.advance(&h, 20);
    assert!(distance(g.hero().at, [7.5, 0., 0.]) < 0.00001);
    assert_eq!(g.remaining, 102.5);
    assert_eq!(g.hero().condition.moved, 7.5);
    g.advance(&h, 180);
    assert!(g.walk.is_none());
    assert_eq!(g.hero().at, [0., 25., 0.]);
    assert_eq!(g.remaining, 35.);
    assert_eq!(g.hero().condition.moved, 75.);
}

#[test]
fn the_pack_does_not_spend_dice_or_turn_the_opening_into_a_double_hit() {
    let (mut g, h) = pack();
    let dice = g.rng;
    assert_eq!(g.units[1].condition.intent, Intent::Press);
    assert_eq!(g.units[2].condition.intent, Intent::Circle);
    assert_eq!(g.enemy_guard(1, Attack::Strike), Defense::None);
    assert_eq!(g.enemy_guard(2, Attack::Strike), Defense::None);
    g.units[2].condition.intent = Intent::Guard;
    assert_eq!(g.enemy_guard(2, Attack::Strike), Defense::Dodge(0));
    // A telegraphed defender who dodges early spends the whole action.
    assert_eq!(g.enemy_defense(2, Attack::Strike), Defense::Dodge(0));
    assert!(g.units[2].acted);
    assert_eq!(g.enemy_defense(2, Attack::Strike), Defense::Dodge(1));
    assert_eq!(dice, g.rng);
    g.order = vec![1, HERO, 2];
    g.activate();
    for _ in 0..20 {
        if g.phase == Phase::React {
            break;
        }
        g.advance(&h, 250);
    }
    assert_eq!(g.phase, Phase::React);
    // The prompt names the attack that was picked this turn.
    let settled = g.units[1].condition.settled;
    assert_eq!(settled, Some((g.round, g.maneuver())));
    let name = dice::attack_name(g.maneuver(), Weapon::Talons);
    assert_eq!(g.incoming_name(), name);
    assert_eq!(
        g.response_title(),
        format!("Szlachta Sentry  /  {name}  /  Christof")
    );
    assert!(!g.hero().acted);
    assert!(g.can_guard(Defense::Parry(0), 0));
    assert_eq!(dice, g.rng);
}

#[test]
fn sidestep_spends_movement_and_leaves_an_opening_without_swinging_or_teleporting() {
    let (mut g, h) = pack();
    g.turn = 2;
    g.activate();
    let (before, budget) = (g.units[2].at, g.remaining);
    g.ai(&h);
    assert_eq!(g.walk.as_ref().map(|w| w.goal), Some(Goal::Circle));
    assert_eq!(before, g.units[2].at);
    g.advance(&h, 20);
    assert!(distance(g.units[2].at, before) < 10.);
    g.advance(&h, 1000);
    assert!(g.walk.is_none());
    assert!(g.units[2].acted);
    assert!(g.remaining < budget);
    assert!(g.range(2) > g.reach(2));
    assert!(g.range(2) < g.reach(HERO));
    assert_eq!(g.units[2].condition.full_guard, None);
    assert_eq!(g.stance(2), Some(marks::Stance::Open));
    assert_eq!(g.phase, Phase::Resolve);
    assert!(g.pending.is_none());
    assert_eq!(g.hero().f.wounds, 0);
}

#[test]
fn blood_healing_is_limited_and_distinct_from_passive_potence() {
    for doubled in [false, true] {
        let (mut g, h) = pack();
        let foe = &mut g.units[1];
        foe.f.double_health = doubled;
        foe.f.wounds = foe.f.boxes(4);
        foe.condition.arm = 1;
        g.plan_pack();
        assert_eq!(g.units[1].condition.intent, Intent::Mend);
        assert_eq!(g.units[2].condition.intent, Intent::Press);
        g.turn = 1;
        g.activate();
        g.ai(&h);
        let foe = &g.units[1];
        assert_eq!(foe.blood, 0);
        assert_eq!(foe.f.wounds, foe.f.boxes(3));
        assert_eq!(foe.condition.arm, 0);
        assert_eq!(foe.f.potence, 1);
        assert!(foe.acted);
        assert!(g.pending.is_none());
        assert!(!foe.can_mend());
        g.round_start();
        assert_ne!(g.units[1].condition.intent, Intent::Mend);
        assert_eq!(g.units[1].condition.full_guard, None);
    }
    let (mut g, _) = pack();
    let foe = &mut g.units[1];
    foe.f.wounds = 4;
    foe.f.aggravated = 4;
    assert!(!foe.can_mend());
}

#[test]
fn feeding_and_wounds_change_the_lead_but_never_override_ambush_or_a_clinch() {
    let (mut g, h) = pack();
    g.units[1].role = Role::Feeder;
    g.plan_pack();
    assert_eq!(g.units[1].condition.intent, Intent::Guard);
    assert_eq!(g.units[2].condition.intent, Intent::Press);
    g.rules.surprise = Some((1, true));
    assert_eq!(g.enemy_guard(1, Attack::Strike), Defense::None);
    g.rules.surprise = None;
    g.rules.grip = Some(Grip {
        foe: 1,
        holder: HERO,
        clinch: true,
    });
    g.turn = 1;
    g.activate();
    g.ai(&h);
    assert_eq!(g.pending.as_ref().map(|hit| hit.kind), Some(Attack::Crush));
    assert!(g.walk.is_none());
    assert_eq!(g.enemy_guard(1, Attack::Strike), Defense::None);
}

#[test]
fn tight_tunnel_falls_back_to_guard_and_reinforcements_do_not_replan_allies() {
    let (mut g, h) = pack();
    g.map = nav::Map::default();
    let prior = g.units[1].condition.intent;
    g.join_pack(2);
    assert_eq!(g.units[1].condition.intent, prior);
    g.turn = 2;
    g.activate();
    g.ai(&h);
    assert!(g.pending.is_none() && g.walk.is_none());
    assert_eq!(g.units[2].condition.full_guard, Some(Defense::Dodge(0)));
    g.units[1].condition.dazed = g.round + 1;
    g.round_start();
    assert_eq!(g.units[2].condition.intent, Intent::Press);
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Sample {
    won: bool,
    rounds: u32,
    attacks: u32,
    defenses: u32,
    pair: u32,
    opening: u32,
    circles: u32,
    blood: u32,
    lost: u8,
}

#[derive(Clone, Copy, Debug)]
enum Style {
    Strike,
    Parry,
    Split,
}

fn clash(h: &Handle, floor: u8, pack: [Role; 2], style: Style, seed: u64) -> Sample {
    battle(h, floor, pack, style, seed, true, false)
}

fn battle(
    h: &Handle,
    floor: u8,
    pack: [Role; 2],
    style: Style,
    seed: u64,
    sword: bool,
    support: bool,
) -> Sample {
    let kind = |role| match role {
        Role::Rat | Role::FeverRat => Kind::Rat,
        Role::Leader | Role::FeverLeader => Kind::Leader,
        Role::Captain | Role::FeverCaptain => Kind::Captain,
        Role::Guard
        | Role::Scout
        | Role::Hunter
        | Role::Carrier
        | Role::Feeder
        | Role::Convent
        | Role::Sentry => Kind::Szlachta,
        _ => unreachable!("No paired encounter for {role:?}"),
    };
    let mut campaign = Campaign::starting(true, false, Level::Standard);
    if floor == 0 {
        campaign = campaign.opening();
        if sword {
            campaign.bag.add(Item::Sword, 1);
            campaign.bag.equip(Item::Sword);
            campaign.journey.sword = true;
        }
    } else {
        campaign.floor = floor;
    }
    let mut g = Gate::new(seed, campaign, None);
    g.map = nav::Map::practice_floor();
    if support {
        assert_eq!(floor, 0);
        let mut a = prague::Anezka::default();
        a.at = [148., 17., 0.];
        g.ally = Some(a);
    }
    for (i, (kind, at)) in [
        (Kind::Christof, [0.; 3]),
        (kind(pack[0]), [40., -29., 0.]),
        (kind(pack[1]), [40., 29., 0.]),
    ]
    .into_iter()
    .enumerate()
    {
        let keys = if floor == 0 { [0, 62, 63] } else { [0, 28, 32] };
        let mut u = Unit::new((i + 1) as i32, keys[i], kind, at, 0);
        if i == 0 {
            u.f = Gate::equipped_fighter(&g.campaign, g.campaign.wounds);
        } else {
            u.assign(pack[i - 1], &g.campaign);
        }
        u.engaged = true;
        u.condition.facing = if i == 0 { [1., 0.] } else { [-1., 0.] };
        g.units.push(u);
    }
    let blood: u32 = g.units.iter().map(|u| u32::from(u.blood)).sum();
    g.target = Some(1);
    g.round_start();
    g.activate();
    let mut stats = Sample::default();
    let pair = Plan::Pair(Defense::Parry(0), Attack::Strike);
    for _ in 0..1800 {
        assert!(
            g.campaign.rounds <= 140,
            "{pack:?} {style:?} {seed} {:?}",
            g.note
        );
        if g.walk.as_ref().is_some_and(|w| w.goal == Goal::Circle) {
            stats.circles += 1;
        }
        // A bare fist can require an approach from the same spawn at
        // which a broadsword is in reach. Finish the step before deciding.
        if g.walk.is_some() {
            g.advance(h, 10000);
            continue;
        }
        if g.give_in(h) {
            continue;
        }
        if let Some(hit) = &g.pending {
            if hit.who != HERO {
                stats.attacks += 1;
                stats.opening += u32::from(g.round == 1);
            } else if hit.defense != Defense::None {
                stats.defenses += 1;
            }
        }
        match g.phase {
            Phase::Explore | Phase::Defeat => {
                stats.won = g.phase == Phase::Explore;
                stats.rounds = g.campaign.rounds;
                stats.lost = g.hero().f.wounds;
                stats.blood = blood - g.units.iter().map(|u| u32::from(u.blood)).sum::<u32>();
                return stats;
            }
            Phase::Enemy | Phase::Ally | Phase::Resolve => g.advance(h, 10000),
            Phase::Player if g.hero().acted => g.end_turn(),
            Phase::Player if g.can_plan(Plan::Escape) => g.declare(h, Plan::Escape),
            Phase::Player if g.can_plan(Plan::Rise(false)) => g.declare(h, Plan::Rise(false)),
            // A strike held back for a counter does not walk after anybody.
            Phase::React | Phase::Player
                if matches!(style, Style::Split)
                    && g.can_plan(pair)
                    && (g.phase == Phase::React
                        || g.target
                            .is_some_and(|i| g.can_hit(h, HERO, i, Attack::Strike))) =>
            {
                stats.pair += 1;
                g.declare(h, pair);
            }
            Phase::React
                if !matches!(style, Style::Strike) && g.can_guard(Defense::Parry(0), 0) =>
            {
                g.defend(h, Defense::Parry(0))
            }
            Phase::React => g.enemy_swing(h),
            Phase::Player => {
                let attack = g.primary();
                if let Some(i) = g.target
                    && g.possible(attack, i)
                {
                    g.attack(h, attack);
                    // Whoever fell back too far is a target for the next round.
                    if g.note.starts_with("Out of reach") {
                        g.end_turn();
                    }
                } else if g.target.is_some_and(|i| g.closer_first(attack, i)) {
                    // Too hurt to walk there and strike in the same turn.
                    g.guide(h);
                    if g.walk.is_none() {
                        g.end_turn();
                    }
                } else {
                    g.end_turn();
                }
            }
        }
    }
    panic!(
        "Encounter stalled at {pack:?} {style:?} {seed} {:?}",
        g.note
    )
}

#[test]
#[ignore = "Compare the convent with and without Anezka over matched seeds."]
fn convent_support() {
    let h = Handle(crate::live::Live::new(Default::default()));
    const RUNS: u32 = 1024;
    for sword in [false, true] {
        let mut wins = [0; 2];
        for support in [false, true] {
            let (mut wounds, mut rounds, mut attacks) = (0, 0, 0);
            let won = &mut wins[usize::from(support)];
            for k in 1..=RUNS {
                let seed = u64::from(k).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let s = battle(
                    &h,
                    0,
                    [Role::Convent; 2],
                    Style::Strike,
                    seed,
                    sword,
                    support,
                );
                wounds += u32::from(s.lost);
                rounds += s.rounds;
                attacks += s.attacks;
                *won += u32::from(s.won);
            }
            println!(
                "Convent sword={sword} support={support} {won}/{RUNS} wins, {wounds} wounds including start, {rounds} rounds, {attacks} attacks"
            );
        }
        assert!(wins[1] > wins[0]);
    }
}

#[test]
fn reproducible_opening_for_three_player_policies() {
    let h = Handle(crate::live::Live::new(Default::default()));
    for style in [Style::Strike, Style::Parry, Style::Split] {
        let run = || clash(&h, 1, [Role::FeverRat, Role::Rat], style, 1337);
        assert_eq!(run(), run());
    }
}

#[test]
#[ignore = "Seeded paired-threat audit. Run with --ignored --nocapture."]
fn paired_pressure() {
    let h = Handle(crate::live::Live::new(Default::default()));
    const RUNS: usize = 512;
    println!(
        "arena,floor,hero,trials,wins,rounds,attacks,first_attacks,enemy_defenses,split_actions,wounds,max_rounds,circles,blood"
    );
    for (name, floor, pack) in [
        ("Convent", 0, [Role::Convent; 2]),
        ("Entrance", 1, [Role::Rat; 2]),
        ("Tunnel", 1, [Role::Guard, Role::Rat]),
        ("Pair", 1, [Role::Guard; 2]),
        ("Depth", 2, [Role::Sentry; 2]),
        ("Captain", 2, [Role::Captain, Role::Sentry]),
        ("Leaders", 2, [Role::Leader; 2]),
        // The real entrance is #137 (infectious) and #141. Other pairs
        // isolate roles under identical conditions, regardless of path.
        ("Mouth", 1, [Role::FeverRat, Role::Rat]),
        ("Feeding", 1, [Role::Feeder, Role::Guard]),
        ("Watch", 1, [Role::Scout, Role::Guard]),
        ("Patrol", 2, [Role::Hunter, Role::Sentry]),
        ("Carriers", 2, [Role::FeverLeader, Role::Carrier]),
        ("Officer", 2, [Role::FeverCaptain, Role::Sentry]),
    ] {
        for style in [Style::Strike, Style::Parry, Style::Split] {
            let mut total = [0u32; 9];
            let mut max_rounds = 0;
            for k in 1..=RUNS {
                let s = clash(
                    &h,
                    floor,
                    pack,
                    style,
                    (k as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                );
                max_rounds = max_rounds.max(s.rounds);
                for (n, v) in total.iter_mut().zip([
                    u32::from(s.won),
                    s.rounds,
                    s.attacks,
                    s.opening,
                    s.defenses,
                    s.pair,
                    u32::from(s.lost),
                    s.circles,
                    s.blood,
                ]) {
                    *n += v;
                }
            }
            let [
                won,
                rounds,
                swings,
                first,
                guards,
                pairs,
                wounds,
                circles,
                blood,
            ] = total;
            println!(
                "{name},{floor},{style:?},{RUNS},{won},{rounds},{swings},{first},{guards},{pairs},{wounds},{max_rounds},{circles},{blood}"
            );
        }
    }
}

fn ambush_position(seed: u64, kind: Attack) -> (Gate, Handle) {
    let (mut g, h) = pack();
    g.rng = seed;
    g.wits = wits::Wits::from_dice(seed);
    g.units.truncate(2);
    g.hud.views.visible = vec![true; 2];
    g.order.clear();
    g.round = 0;
    g.phase = Phase::Explore;
    g.units[1].at = if kind.ranged() {
        [210., 0., 0.]
    } else {
        [39., 0., 0.]
    };
    g.units[1].condition.facing = [1., 0.];
    for u in &mut g.units {
        u.engaged = false;
    }
    assert!(g.possible(kind, 1), "{kind:?}");
    (g, h)
}

#[test]
fn ambush_win_tie_and_loss_keep_the_selected_attack_exactly_once() {
    for k in [Attack::Shot, Attack::Strike] {
        let mut outcomes = [false; 4];
        for seed in 1..=512 {
            let (mut g, h) = ambush_position(seed, k);
            let arrows = g.campaign.bag.count(Item::Arrow);
            g.open_attack(&h, 1, k);
            assert!(
                g.history.iter().any(|s| s.starts_with("Ambush   ")),
                "{:?}",
                g.history
            );
            let outcome = match g.rules.surprise {
                Some((1, true)) => 0,
                Some((1, false)) => 1,
                None if g.current() == HERO => 2,
                None => 3,
                _ => unreachable!(),
            };
            outcomes[outcome] = true;
            if outcome >= 2 {
                assert!(g.history.iter().any(|s| s.contains("Ambush failed")));
            }
            if outcome == 3 {
                assert_eq!(g.phase, Phase::Enemy);
                assert_eq!(g.rules.opening, Some((1, k)));
                assert_eq!(g.campaign.bag.count(Item::Arrow), arrows);
                g.pass_enemy();
                g.advance(&h, 1);
            }
            assert_eq!(
                g.order.iter().filter(|&&i| i == HERO).count(),
                if outcome == 0 { 2 } else { 1 }
            );
            assert_eq!(g.phase, Phase::Resolve);
            let hit = g.pending.as_ref().unwrap();
            assert_eq!((hit.who, hit.to, hit.kind), (HERO, 1, k));
            if outcome == 0 {
                assert_eq!(hit.defense, Defense::None);
            }
            assert!(g.rules.opening.is_none());
            g.advance(&h, 0);
            assert_eq!(
                g.campaign.bag.count(Item::Arrow),
                arrows - u16::from(k.bow())
            );
            if outcomes.iter().all(|&ok| ok) {
                break;
            }
        }
        assert_eq!(outcomes, [true; 4], "{k:?}");
    }
}

#[test]
fn ambush_does_not_spend_an_arrow_on_an_invalid_target_or_after_defending() {
    for defend in [true, false] {
        let (mut g, h) = (1..=512)
            .find_map(|seed| {
                let (mut g, h) = ambush_position(seed, Attack::Shot);
                g.open_attack(&h, 1, Attack::Shot);
                g.rules.opening.map(|_| (g, h))
            })
            .unwrap();
        let arrows = g.campaign.bag.count(Item::Arrow);
        if defend {
            g.units[1].at = [41., 0., 0.];
            g.phase = Phase::React;
            g.defend(&h, Defense::Dodge(0));
            assert!(
                g.history
                    .iter()
                    .any(|s| s.contains("Defense spends the action"))
            );
        } else {
            let limit = Attack::Shot.range(g.hero().f.weapon) * 3. * METRE;
            g.units[1].at = [limit + 1., 0., 0.];
            g.pass_enemy();
            g.advance(&h, 1);
            assert!(
                g.history
                    .iter()
                    .any(|s| s.contains("Target or weapon unavailable"))
            );
            assert!(g.action_free());
        }
        assert!(g.rules.opening.is_none());
        assert_eq!(g.campaign.bag.count(Item::Arrow), arrows);
    }
}

#[test]
fn ambush_follows_the_initiator_across_a_party_swap() {
    let (mut g, h) = ambush_position(382, Attack::Shot);
    g.campaign.recruit_wilhem();
    let mut w = Unit::new(3, 78, Kind::Christof, [11., 0., 0.], 0);
    w.person = Some(Person::Wilhem);
    w.f.dex = 20;
    g.units.insert(1, w);
    g.turns.push(Default::default());
    g.hud.views.visible.push(true);
    g.units[2].condition.facing = [-1., 0.];
    let arrows = g.campaign.bag.count(Item::Arrow);
    g.open_attack(&h, 2, Attack::Shot);
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    assert!(g.rules.opening.is_none());
    assert_eq!(g.turns[0].rules.opening, Some((2, Attack::Shot)));
    assert!(!g.history.iter().any(|s| s.starts_with("Ambush   ")));
    g.end_turn();
    if g.phase == Phase::Enemy {
        g.pass_enemy();
    }
    g.advance(&h, 1);
    assert_eq!(g.hero().person, Some(Person::Christof));
    assert_eq!(g.campaign.bag.count(Item::Arrow), arrows - 1);
    assert_eq!(g.pending.as_ref().unwrap().to, 2);
}

#[test]
fn ambush_requires_a_clear_line_before_and_after_initiative() {
    use crate::gate::doors::{Access, Leaf};
    let barrier = Leaf {
        key: 500,
        handle: 500,
        access: Access::Switch,
        pivot: false,
        lo: [9., -40., -60.],
        hi: [11., 40., 110.],
        moving: 0,
    };
    let (mut g, h) = ambush_position(73, Attack::Shot);
    g.map.doors.push(barrier);
    let dice = g.rng;
    g.open_attack(&h, 1, Attack::Shot);
    assert_eq!(g.phase, Phase::Explore);
    g.units[1].at = [18., 0., 0.];
    assert!(!g.alert(&h, None));
    assert_eq!(g.rng, dice);
    let (mut g, h) = (1..=512)
        .find_map(|seed| {
            let (mut g, h) = ambush_position(seed, Attack::Shot);
            g.open_attack(&h, 1, Attack::Shot);
            g.rules.opening.map(|_| (g, h))
        })
        .unwrap();
    let arrows = g.campaign.bag.count(Item::Arrow);
    g.map.doors.push(barrier);
    g.pass_enemy();
    g.advance(&h, 1);
    assert_eq!(g.campaign.bag.count(Item::Arrow), arrows);
    assert!(g.action_free() && g.rules.opening.is_none());
}

#[test]
fn ambush_after_the_raid_dialogue_draws_all_three_swordsmen() {
    let (mut g, h) = ambush_position(17, Attack::Shot);
    g.campaign.journey.room = prague::Room::Patrol;
    g.units[1].key = 118;
    g.units[1].at = [-112., -768., 0.];
    g.units[0].at = [-112., -547., 0.];
    for (key, at) in [(119, [-272., -696., 0.]), (130, [-432., -776., 0.])] {
        g.units
            .push(Unit::new(key as i32, key, Kind::Szlachta, at, 0));
    }
    for u in g.units.iter_mut().skip(1) {
        u.assign(Role::Revenant, &g.campaign);
    }
    // Translate the authored group to the centre of the test floor.
    for u in &mut g.units {
        u.at[0] += 272.;
        u.at[1] += 680.;
    }
    g.hud.views.visible = vec![true; g.units.len()];
    let arrows = g.campaign.bag.count(Item::Arrow);
    g.open_attack(&h, 1, Attack::Shot);
    assert!(g.cinematic());
    assert_eq!(g.campaign.bag.count(Item::Arrow), arrows);
    assert_eq!(g.story.opener, Some((1, Attack::Shot)));
    g.story.queued = None;
    g.campaign.journey.watch.raid = true;
    assert!(g.resume_opening(&h));
    assert!(g.units.iter().all(|u| u.engaged));
    assert!(!g.resume_opening(&h));
    assert!(
        g.rules.opening == Some((1, Attack::Shot))
            || g.pending
                .as_ref()
                .is_some_and(|hit| hit.to == 1 && hit.kind == Attack::Shot)
    );
}

#[test]
#[ignore = "Matched monastery balance sample at standard health"]
fn temple_pressure() {
    let mut g = Gate::new(1, Campaign::default(), None);
    for role in [Resident::Archivist, Resident::Curator, Resident::Buried] {
        let sentry = role.fighter();
        assert_eq!(sentry.skill, 2);
        for dots in [1, 2] {
            let mut lost = 0;
            let mut fell = 0;
            for seed in 1..=1024 {
                g.rng = seed * 719;
                let mut a = Fighter {
                    skill: dots,
                    ..sentry
                };
                let mut f = Fighter {
                    armor: 0,
                    double_health: false,
                    ..KNIGHT
                };
                vitae::Vitae::christof(true).apply(&mut f);
                for _ in 0..3 {
                    if !f.conscious() {
                        break;
                    }
                    let s = strike(&mut a, &mut f, Defense::None, Attack::Strike, || g.die());
                    lost += i32::from(s.lost);
                }
                fell += i32::from(!f.conscious());
            }
            println!(
                "{role:?} Melee {dots}: {lost} damage, {fell} incapacitated out of 1024, three unopposed swings"
            );
        }
    }
}

#[test]
#[ignore = "Measure holy water independently of Ahzra's tactical choices"]
fn holy_water_pressure() {
    for double in [false, true] {
        let c = Campaign::starting(true, double, Level::Standard);
        let mut g = Gate::new(1, c, None);
        for guard in [Defense::None, Defense::Dodge(0)] {
            let (mut thrown, mut missed, mut dodged, mut hits, mut lost, mut fell) =
                (0, 0, 0, 0, 0, 0);
            for seed in 1..=1024 {
                g.rng = seed * 719;
                // Match the recorded 4 Dexterity + 3 Athletics with no armour penalty.
                let mut a = Gate::tune_fighter(&g.campaign, Fighter { armor: 0, ..KNIGHT });
                let mut d = Gate::tune_fighter(&g.campaign, Role::Ahzra.fighter());
                assert_eq!(a.attack_pool(Attack::Water), 7);
                assert!(!d.can_defend(Defense::Parry(0), Attack::Water, a));
                for _ in 0..3 {
                    if !d.conscious() {
                        break;
                    }
                    let s = strike(&mut a, &mut d, guard, Attack::Water, || g.die());
                    assert!(!s.counter);
                    thrown += 1;
                    if s.connected {
                        hits += 1;
                        lost += u32::from(s.lost);
                    } else if s.attack.successes == 0 {
                        missed += 1;
                    } else {
                        dodged += 1;
                    }
                }
                fell += i32::from(!d.conscious());
            }
            assert_eq!(thrown, hits + missed + dodged);
            println!(
                "Double {double} {guard:?} | {thrown} thrown, {hits} hits, {missed} misses, {dodged} dodges, 0 parries, {lost} damage, {fell}/1024 down"
            );
        }
    }
}

#[test]
fn hidden_attacker_gets_one_contest_and_only_a_win_bypasses_defense() {
    let mut cases = [false; 3];
    for seed in 1..=256 {
        let (mut g, h) = ambush_position(seed, Attack::Strike);
        g.units[1].start_hidden = 1;
        assert!(!g.possible(Attack::Strike, 1));
        g.open_attack(&h, 1, Attack::Strike);
        assert_eq!(g.phase, Phase::Explore);
        let dice = g.rng;
        g.units[1].at = [3. * METRE, 0., 0.];
        assert!(!g.alert(&h, None));
        assert_eq!(g.rng, dice);
        g.units[1].at = [39., 0., 0.];
        assert!(g.alert(&h, None));
        assert!(!g.units[1].dormant());
        assert!(!g.alert(&h, None));
        assert_eq!(
            g.history
                .iter()
                .filter(|s| s.starts_with("Ambush   "))
                .count(),
            1
        );
        assert!(g.rules.surprise.is_none());
        let Some((foe, free)) = g.rules.enemy_ambush else {
            assert!(g.history.iter().any(|e| e.contains("Ambush failed")));
            assert_eq!(g.order.len(), 2);
            cases[2] = true;
            continue;
        };
        assert_eq!(foe, 1);
        assert_eq!(g.current(), 1);
        assert_eq!(
            g.order.iter().filter(|&&i| i == 1).count(),
            1 + usize::from(free)
        );
        assert!(!g.tied(0, 1));
        g.advance(&h, 1000);
        if free {
            let hit = g.pending.as_ref().unwrap();
            assert_eq!((hit.to, hit.defense), (HERO, Defense::None));
            assert_eq!(g.phase, Phase::Resolve);
            g.advance(&h, 1000);
            g.advance(&h, 1000);
            assert!(g.rules.enemy_ambush.is_none());
            assert!(!g.units[1].acted);
            cases[0] = true;
        } else {
            assert_eq!(g.phase, Phase::React);
            assert!(g.pending.is_none());
            g.enemy_swing(&h);
            g.advance(&h, 1000);
            g.advance(&h, 1000);
            assert!(g.rules.enemy_ambush.is_none());
            assert!(g.units[1].acted);
            cases[1] = true;
        }
        if cases.iter().all(|v| *v) {
            break;
        }
    }
    assert_eq!(cases, [true; 3]);
}

#[test]
fn the_nearest_hidden_attacker_rolls_once_and_only_when_it_starts_the_fight() {
    for shot in [false, true] {
        let (mut g, h) = ambush_position(81, Attack::Strike);
        let mut u = Unit::new(3, 31, Kind::Szlachta, [74., 0., 0.], 0);
        u.start_hidden = 1;
        g.units.push(u);
        if shot {
            g.open_attack(&h, 1, Attack::Strike);
            assert!(g.rules.enemy_ambush.is_none());
        } else {
            g.units[1].start_hidden = 1;
            assert!(g.alert(&h, None));
            assert_eq!(g.target, Some(1));
            assert!(g.rules.enemy_ambush.is_none_or(|(i, _)| i == 1));
        }
        assert!(g.units[2].engaged);
        assert_eq!(
            g.history
                .iter()
                .filter(|s| s.starts_with("Ambush   "))
                .count(),
            1
        );
    }
}

/// One sentry in the open, with no cover near it.
fn sentry(at: Pos) -> (Gate, Handle) {
    let (mut g, h) = pack();
    g.units.truncate(2);
    g.hud.views.visible = vec![true; 2];
    g.order = vec![HERO, 1];
    g.units[1].at = at;
    (g, h)
}

/// The same after the game's own bullet dodge has put it on the ground.
fn floored(at: Pos) -> (Gate, Handle) {
    let (mut g, h) = sentry(at);
    g.dive(&h, HERO, 1);
    assert!(g.units[1].condition.prone, "{:?}", g.history);
    (g, h)
}

/// The hero does nothing until the next round starts.
fn wait_out(g: &mut Gate, h: &Handle) {
    let round = g.round;
    for _ in 0..400 {
        if g.round != round {
            return;
        }
        match g.phase {
            Phase::Player => g.end_turn(),
            Phase::React => g.enemy_swing(h),
            _ => g.advance(h, 10_000),
        }
    }
    panic!("round {round} never ends, {:?}", g.history);
}

#[test]
fn a_foe_that_dropped_prone_stands_up_on_its_next_turn_and_then_closes_in() {
    let start = [210., 0., 0.];
    let (mut g, h) = floored(start);
    wait_out(&mut g, &h);
    let told = |g: &Gate, s: &str| g.history.iter().filter(|l| l.contains(s)).count();
    assert!(!g.units[1].condition.prone, "{:?}", g.history);
    assert_eq!(told(&g, "gets back up"), 1, "{:?}", g.history);
    // Getting up is the whole action, as it is for a hero.
    assert_eq!(g.units[1].at, start);
    assert_eq!(told(&g, "advances"), 0, "{:?}", g.history);
    wait_out(&mut g, &h);
    assert!(
        distance(start, g.units[1].at) > 50.,
        "still at {:?}, {:?}",
        g.units[1].at,
        g.history
    );
    assert_eq!(told(&g, "gets back up"), 1, "{:?}", g.history);
}

#[test]
fn a_foe_that_never_left_its_feet_closes_in_at_once() {
    let start = [210., 0., 0.];
    let (mut g, h) = sentry(start);
    wait_out(&mut g, &h);
    assert!(distance(start, g.units[1].at) > 50., "{:?}", g.history);
}

#[test]
fn a_foe_on_the_ground_within_reach_gets_up_before_it_attacks() {
    let (mut g, h) = floored([40., 0., 0.]);
    g.plan_pack();
    // The marker says so before it happens.
    assert_eq!(g.stance(1), Some(marks::Stance::Rise));
    assert!(marks::Stance::Rise.hint().contains("Finding its feet"));
    let dice = g.rng;
    g.end_turn();
    while !g.units[1].acted {
        assert_ne!(g.phase, Phase::React, "{:?}", g.history);
        g.advance(&h, 10_000);
    }
    assert!(!g.units[1].condition.prone);
    assert_eq!(g.stance(1), Some(marks::Stance::Open));
    assert_eq!((g.hero().f.wounds, g.rng), (0, dice));
    // On its feet again, it strikes in the next round.
    let struck = |g: &Gate| g.history.iter().any(|l| l.contains("Talons"));
    wait_out(&mut g, &h);
    assert!(!struck(&g), "{:?}", g.history);
    wait_out(&mut g, &h);
    assert!(struck(&g), "{:?}", g.history);
}

#[test]
fn a_held_or_charmed_foe_does_not_stand_up() {
    let (mut g, h) = floored([40., 0., 0.]);
    g.rules.grip = Some(tactics::Grip {
        foe: 1,
        clinch: true,
        holder: HERO,
    });
    g.turn = 1;
    g.activate();
    g.ai(&h);
    assert!(g.units[1].condition.prone, "{:?}", g.history);

    let (mut g, h) = floored([40., 0., 0.]);
    g.units[1].wild_mut().obey = true;
    wait_out(&mut g, &h);
    assert!(g.units[1].condition.prone, "{:?}", g.history);
    // The command is over, so the next turn is its own again.
    wait_out(&mut g, &h);
    assert!(!g.units[1].condition.prone, "{:?}", g.history);
}

#[test]
fn the_pack_does_not_wait_behind_a_foe_on_the_ground() {
    let (mut g, _) = pack();
    assert_eq!(g.units[2].condition.intent, Intent::Circle);
    g.units[1].condition.prone = true;
    g.plan_pack();
    assert_eq!(g.units[2].condition.intent, Intent::Press);
}

/// A hurt veteran covers up every second round. If a dodge ended on the ground,
/// the round after getting up belongs to its attack.
#[test]
fn a_veteran_that_got_up_attacks_before_it_covers_up_again() {
    let (mut g, _) = sentry([60., 0., 0.]);
    g.units[1].kind = Kind::Resident(Resident::TeutonHammer);
    g.units[1].f.wounds = g.units[1].f.boxes(2);
    g.round = 6;
    let mut plan = |stood| {
        g.units[1].condition.intent = Intent::Press;
        g.units[1].condition.stood = stood;
        g.plan_pack();
        g.units[1].condition.intent
    };
    assert_eq!(plan(5), Intent::Press);
    assert_eq!(plan(4), Intent::Guard);
    assert_eq!(plan(0), Intent::Guard);
}

/// Gunfire every round. Only the answer to a shot matters here, not its harm.
#[test]
fn gunfire_every_round_cannot_keep_a_foe_on_the_ground_for_good() {
    let shot = Gun::Pistol.shot(FireMode::Single);
    let (mut g, h) = sentry([210., 0., 0.]);
    g.units[1].kind = Kind::Captain;
    g.units[1].assign(Role::Captain, &g.campaign);
    g.units[1].f.wounds = g.units[1].f.boxes(2);
    let mut rounds = Vec::new();
    for _ in 0..9 {
        g.units[HERO].f.wounds = 0;
        let ups = |g: &Gate| {
            g.history
                .iter()
                .filter(|l| l.contains("gets back up"))
                .count()
        };
        let before = ups(&g);
        // As when a real shot lands: a dodge without cover ends on the ground.
        let dived = g.enemy_defense(1, shot) != Defense::None;
        if dived {
            g.dive(&h, HERO, 1);
            assert!(g.units[1].condition.prone, "{:?}", g.history);
        }
        wait_out(&mut g, &h);
        rounds.push(match (dived, ups(&g) > before) {
            (true, false) => "drops",
            (false, true) => "rises",
            (false, false) => "acts",
            (true, true) => "drops and rises",
        });
    }
    // The round after a dodge goes into getting up, the next one into its
    // attack. When it dodges is its own choice.
    let after = |s: &str| -> Vec<&str> {
        let pairs = rounds.windows(2).filter(|w| w[0] == s);
        pairs.map(|w| w[1]).collect()
    };
    assert!(after("drops").len() >= 2, "{rounds:?}");
    assert!(after("drops").iter().all(|s| *s == "rises"), "{rounds:?}");
    assert!(after("rises").iter().all(|s| *s == "acts"), "{rounds:?}");
    assert!(!rounds.contains(&"drops and rises"), "{rounds:?}");
}

#[test]
fn a_foe_on_the_ground_that_is_swept_gets_up_only_once() {
    let (mut g, h) = (1..5000)
        .find_map(|seed| {
            let (mut g, h) = floored([40., 0., 0.]);
            g.rng = seed;
            g.knockdown(1);
            (g.units[1].condition.floored > 0).then_some((g, h))
        })
        .expect("a failed roll");
    assert!(g.units[1].condition.grounded(g.round));
    // It lost the action it needed for standing up.
    wait_out(&mut g, &h);
    wait_out(&mut g, &h);
    let told = |s: &str| g.history.iter().filter(|l| l.contains(s)).count();
    assert_eq!(told("Action lost standing up."), 1, "{:?}", g.history);
    assert_eq!(told("gets back up"), 0, "{:?}", g.history);
    assert!(!g.units[1].condition.grounded(g.round));
}

#[test]
fn a_hero_who_is_up_again_at_once_is_off_the_ground() {
    let (mut g, h) = sentry([40., 0., 0.]);
    g.round = 5;
    g.units[HERO].acted = false;
    // A blow took the last turn, so this fall must not cost the next one.
    g.units[HERO].condition.denied = 4;
    let up = |g: &Gate| g.history.iter().any(|l| l.contains("is up again at once"));
    for seed in 1..5000 {
        if up(&g) {
            break;
        }
        g.dive(&h, 1, HERO);
        assert!(g.units[HERO].condition.prone);
        g.rng = seed;
        g.knockdown(HERO);
    }
    assert!(up(&g), "a failed roll");
    assert!(!g.units[HERO].condition.prone && !g.units[HERO].acted);
}

/// Before a fight the odds already hold the way of the first turn and
/// everybody who stands around the target.
#[test]
fn an_opening_blow_rolls_the_dice_it_showed_before_the_fight() {
    for (wounds, crowd) in [(0, 0), (4, 0), (5, 0), (0, 2)] {
        let mut struck = 0;
        for metres in 1..=5 {
            for seed in 1..=30 {
                let (mut g, h) = ambush_position(seed, Attack::Strike);
                g.units[HERO].f.wounds = wounds;
                g.refresh(&h);
                g.rules.sneaking = true;
                // Whatever he walked before the alarm does not tire him.
                g.units[HERO].condition.moved = 9. * METRE;
                let far = metres as f32 * METRE;
                g.units[1].at = [far, 0., 0.];
                for i in 0..crowd {
                    let side = if i == 0 { 1. } else { -1. };
                    let at = [far - 0.5 * METRE, side * METRE, 0.];
                    let mut u = Unit::new(3 + i, 31 + i as usize, Kind::Szlachta, at, 0);
                    u.condition.facing = [1., 0.];
                    g.units.push(u);
                }
                g.hud.views.visible = vec![true; g.units.len()];
                let case = format!("{wounds} wounds, {metres} m, {crowd} around it");
                let told = g.attack_hint(Attack::Strike, Some(1), 0, true);
                g.open_attack(&h, 1, Attack::Strike);
                if !matches!(g.rules.surprise, Some((1, true))) {
                    continue;
                }
                for _ in 0..200 {
                    if g.pending.is_some() || g.walk.is_none() {
                        break;
                    }
                    g.advance(&h, 100);
                }
                assert!(g.pending.is_some(), "{case}: {}", g.note);
                let f = g.offense(HERO, Attack::Strike, 1);
                let rolled = format!(
                    "{}d10   Difficulty {}",
                    f.attack_pool(Attack::Strike),
                    Attack::Strike.difficulty(f, g.profile(1))
                );
                assert!(
                    told[0].starts_with(&rolled),
                    "{case}: {} / {rolled}",
                    told[0]
                );
                struck += 1;
                break;
            }
        }
        assert!(struck >= 3, "{wounds} wounds, {crowd} around it: {struck}");
    }
}

/// A fight may still be opened from far away. The hint says what that brings.
#[test]
fn a_foe_too_far_for_the_first_turn_is_marked_and_still_starts_the_fight() {
    let far = |g: &Gate| {
        let f = g.attack_profile(Attack::Strike, 1);
        let glance = g.hit_glance(Attack::Strike, Some(1), f, false);
        let hint = g.attack_hint(Attack::Strike, Some(1), 0, true);
        [glance, hint].map(|v| v.iter().any(|l| l.contains("Too far to reach")))
    };
    let (mut g, h) = ambush_position(3, Attack::Strike);
    let metres = g.hero().f.movement();
    g.units[1].at = [(metres - 1.) * METRE, 0., 0.];
    assert_eq!(far(&g), [false; 2]);
    g.units[1].at = [(metres + 6.) * METRE, 0., 0.];
    assert_eq!(far(&g), [true; 2]);
    g.open_attack(&h, 1, Attack::Strike);
    assert_ne!(g.phase, Phase::Explore, "{}", g.note);
    assert_eq!(far(&g), [false; 2]);
}

#[test]
fn a_blow_without_dice_after_the_way_does_not_waste_an_ambush() {
    let (mut g, h) = ambush_position(3, Attack::Strike);
    g.units[HERO].f.wounds = 4;
    g.refresh(&h);
    (g.units[HERO].f.dex, g.units[HERO].f.skill) = (2, 2);
    g.units[1].at = [5. * METRE, 0., 0.];
    assert!(!g.possible(Attack::Strike, 1));
    g.open_attack(&h, 1, Attack::Strike);
    assert_eq!(g.phase, Phase::Explore);
    assert_eq!(
        g.note,
        "Wounds and movement leave no attack dice. Move closer first."
    );
    // Walking closer before the fight is free.
    g.units[HERO].at = [3. * METRE, 0., 0.];
    assert!(g.possible(Attack::Strike, 1));
    g.open_attack(&h, 1, Attack::Strike);
    assert_ne!(g.phase, Phase::Explore, "{}", g.note);
}

/// A gunman has fired at Christof before his turn. Somebody with a bat stands
/// beside him, and a screen beside him gives cover or not.
fn under_fire(covered: bool, seed: u64) -> (Gate, Handle) {
    let foes = [Resident::GioRevolver, Resident::GioBat].map(Kind::Resident);
    let (mut g, h) = choice::tests::scene(&foes);
    g.rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    g.units[1].at = [275., 0., 0.];
    g.units[1].score = 25;
    g.units[2].at = [-45., 0., 0.];
    g.target = Some(2);
    g.order = vec![1, HERO, 2];
    if covered {
        g.map.doors.push(doors::Leaf {
            key: 500,
            handle: 500,
            access: doors::Access::Switch,
            pivot: false,
            lo: [20., 30., -60.],
            hi: [24., 80., 110.],
            moving: 0,
        });
    }
    g.phase = Phase::Enemy;
    g.enemy_attack(&h);
    assert!(g.phase == Phase::React && g.maneuver().fire().is_some());
    (g, h)
}

#[test]
fn a_dodge_from_a_bullet_promises_no_blow_from_the_ground() {
    let dodge = Defense::Dodge(0);
    let step = Some(Step::Guard(dodge));
    let strike = Some(Step::Attack(Attack::Strike, None));
    let pair = Plan::Pair(dodge, Attack::Strike);
    let later = Plan::Series(Series([step, strike, step, None]));
    let mut fell = [0, 0];
    for seed in 1..=20 {
        for covered in [false, true] {
            let (mut g, h) = under_fire(covered, seed);
            assert_eq!(g.can_plan(pair), covered, "{:?}", g.checked_series(pair));
            if !covered {
                let why = "No cover is near. This dodge leaves you prone.";
                assert_eq!(g.plan_reason(pair), why);
                assert_eq!(g.plan_reason(later), why);
            }
            let hint = g.defense_hint(dodge, 0, true).join(" ");
            assert!(hint.contains("behind cover or prone"), "{hint}");
            let full = Plan::Guard(dodge);
            assert!(g.can_plan(full));
            g.declare(&h, if covered { pair } else { full });
            for _ in 0..400 {
                if g.history
                    .iter()
                    .any(|s| s.contains("drops prone") || s.contains("for cover"))
                {
                    break;
                }
                g.advance(&h, 1_000);
            }
            assert_eq!(g.hero().condition.prone, !covered, "{:?}", g.history);
            fell[usize::from(covered)] += 1;
        }
    }
    assert_eq!(fell, [20, 20]);
    // Whoever shoots back can do it from the ground.
    let (mut g, _) = under_fire(false, 1);
    g.campaign.bag.ranged = true;
    g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
    let shot = Plan::Pair(dodge, Attack::Shot);
    assert!(g.can_plan(shot), "{}", g.plan_reason(shot));
    // Nobody hears of bullets where nobody has a gun.
    let (g, _) = sentry([41., 0., 0.]);
    let hint = g.defense_hint(dodge, 0, true).join(" ");
    assert!(!hint.contains("bullets"), "{hint}");
}

#[test]
fn a_lost_follow_up_names_its_cause() {
    let told = |set: &dyn Fn(&mut Gate)| {
        let (mut g, _) = sentry([41., 0., 0.]);
        g.rules.queue.push_back(tactics::Follow {
            attack: Attack::Strike,
            target: 1,
            step: 2,
            fixed: false,
            forecast: None,
            relic: None,
        });
        set(&mut g);
        for u in &mut g.units {
            u.acted = true;
        }
        g.end_turn();
        g.history.iter().find_map(|s| {
            s.split_once("Follow-up lost. ")
                .map(|(_, why)| why.to_owned())
        })
    };
    let lost = |why: &str| Some(why.to_owned());
    assert_eq!(told(&|_| ()), None);
    assert_eq!(
        told(&|g| g.units[HERO].condition.prone = true),
        lost("Christof is prone.")
    );
    assert_eq!(
        told(&|g| {
            g.rules.grip = Some(tactics::Grip {
                foe: 1,
                holder: 1,
                clinch: false,
            })
        }),
        lost("Christof is in a grapple.")
    );
    assert_eq!(
        told(&|g| g.units[1].at = [250., 0., 0.]),
        lost("No foe is within reach.")
    );
    assert_eq!(
        told(&|g| g.units[HERO].f.wounds = 6),
        lost("Christof has no attack dice left.")
    );
    assert_eq!(
        told(&|g| g.units[HERO].f.mods.difficulty = 6),
        lost("The attack would reach difficulty 10.")
    );
}
