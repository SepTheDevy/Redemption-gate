//! What a clean defense earns: the Wind knot, the quarterstaff, the Raven
//! signet and the Sentinel band.
use super::*;

const DODGE: Defense = Defense::Dodge(0);
const PARRY: Defense = Defense::Parry(0);
/// Nothing in its hands, so a Riposte within a plan can hit it at all.
const BARE: Kind = Kind::Szlachta;
const RIPOSTE: Plan = Plan::Pair(PARRY, Attack::Riposte);
/// Out of reach of everybody.
const AWAY: Pos = [280., 0., 0.];

/// One defended blow. The first foe strikes at the hero in control.
fn answered(g: &mut Gate, h: &Handle, d: Defense) {
    attacked(g, h);
    g.defend(h, d);
    assert!(
        g.phase == Phase::Resolve && g.guard == d,
        "{d:?} is refused"
    );
    until(g, h, |g| g.units[2].acted && g.pending.is_none());
}
/// He stands at the back of the first foe.
fn behind(g: &Gate, p: Person) -> bool {
    let (at, foe) = (body(g, p).at, &g.units[2]);
    foe.condition.flank(at, foe.at) == 2
}

#[test]
fn a_clear_dodge_ends_behind_the_attacker() {
    for (item, strike, leaps) in [
        (
            Some(Item::Wind),
            rolled::<1, 3> as fn(&Gate, &Impact, &mut Strike),
            true,
        ),
        (Some(Item::Wind), rolled::<0, 2>, true),
        (Some(Item::Wind), rolled::<2, 3>, false),
        (Some(Item::Wind), rolled::<3, 1>, false),
        (None, rolled::<1, 3>, false),
    ] {
        let (mut g, h) = fight(&[SWORD]);
        if let Some(item) = item {
            arm(&mut g, &h, 0, item);
        }
        let _watch = probe(script(strike));
        let walked = g.hero().condition.moved;
        answered(&mut g, &h, DODGE);
        let hero = body(&g, Person::Christof);
        assert_eq!(behind(&g, Person::Christof), leaps, "{:?}", hero.at);
        assert_eq!(hero.condition.moved, walked);
        let line = "Christof / Wind knot > stands behind ";
        assert_eq!(lines(&g, line), usize::from(leaps), "{:#?}", g.history);
        if leaps {
            let gone = distance(hero.at, g.units[2].at) / METRE;
            assert!((0.9..1.6).contains(&gone), "{gone}");
            assert_eq!(g.map.locate(hero.at).0, hero.cell);
            let [x, y] = hero.condition.facing;
            assert!(x < -0.9 && y.abs() < 0.4, "he looks at the foe");
        } else {
            assert_eq!(hero.at, [0.; 3]);
        }
    }
}

#[test]
fn the_next_blow_comes_from_behind() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    let front = g.open_side(HERO, 2);
    let _watch = probe(script(rolled::<0, 3>));
    attacked(&mut g, &h);
    let plan = Plan::Pair(DODGE, Attack::Strike);
    let line = "Wind knot: dodge a close blow by 2 or more and you stand behind the attacker.";
    assert!(g.relic_words(plan, Some(2)).iter().any(|x| x == line));
    g.declare(&h, plan);
    until(&mut g, &h, |g| g.phase == Phase::Player);
    // The rest of his plan is due if he is still in control, or else later.
    if g.rules.extra.is_none() {
        g.end_turn();
        until(&mut g, &h, |g| g.phase == Phase::Player);
    }
    assert_eq!(g.hero().person, Some(Person::Christof));
    assert!(g.rules.extra.is_some());
    assert_eq!((front, g.open_side(HERO, 2)), (0, 2));
    assert!(g.possible(Attack::Strike, 2));
}

#[test]
fn a_parry_or_a_shot_moves_nobody() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    let _watch = probe(script(rolled::<0, 4>));
    answered(&mut g, &h, PARRY);
    assert_eq!(body(&g, Person::Christof).at, [0.; 3]);

    let blow = |kind| Blow {
        who: 2,
        to: HERO,
        kind,
        s: Strike {
            defended_by: Some(DODGE),
            defense: Roll {
                successes: 4,
                ..Default::default()
            },
            ..Default::default()
        },
        follow: false,
        by: None,
        fell: false,
        killed: false,
        meant: None,
        spare: 0,
        away: 1.,
        stays: false,
    };
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    Answers.settled(&mut g, &h, &blow(Attack::Shot));
    assert_eq!(g.hero().at, [0.; 3]);
    // Nor does anybody leap behind a dead foe, or from the ground.
    let life = g.units[2].f;
    g.units[2].f.injure(Damage::Lethal, 99);
    Answers.settled(&mut g, &h, &blow(Attack::Strike));
    assert_eq!(g.hero().at, [0.; 3]);
    g.units[2].f = life;
    g.units[0].condition.prone = true;
    Answers.settled(&mut g, &h, &blow(Attack::Strike));
    assert_eq!(g.hero().at, [0.; 3]);
    g.units[0].condition.prone = false;
    // Whoever holds somebody stays with him.
    g.rules.grip = hold(2, false, HERO);
    Answers.settled(&mut g, &h, &blow(Attack::Strike));
    assert_eq!(g.hero().at, [0.; 3]);
    g.rules.grip = None;
    Answers.settled(&mut g, &h, &blow(Attack::Strike));
    assert!(behind(&g, Person::Christof));
}

#[test]
fn a_companion_leaps_as_well() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 1, Item::Wind);
    g.units[2].at = [40., 50., 0.];
    let _watch = probe(script(rolled::<0, 2>));
    attacked(&mut g, &h);
    if g.hero().person != Some(Person::Wilhem) {
        wants(&mut g, Person::Wilhem);
    }
    g.defend(&h, DODGE);
    until(&mut g, &h, |g| g.units[2].acted && g.pending.is_none());
    assert!(behind(&g, Person::Wilhem));
    assert!(logged(&g, "Wilhem / Wind knot > stands behind"));
}

#[test]
fn without_a_free_place_he_stays() {
    // The floor ends right behind the foe.
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    g.units[0].at = [255., 0., 0.];
    g.units[2].at = [295., 0., 0.];
    let _watch = probe(script(rolled::<0, 5>));
    answered(&mut g, &h, DODGE);
    assert_eq!(body(&g, Person::Christof).at, [255., 0., 0.]);
    assert!(!logged(&g, "Wind knot"));

    // A closed door is right behind it.
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    g.map.doors.push(wall(60.));
    answered(&mut g, &h, DODGE);
    assert_eq!(body(&g, Person::Christof).at, [0.; 3]);

    // Somebody stands there: beside him is room enough, unless two do.
    let (mut g, h) = fight(&[SWORD, SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    g.units[3].at = [93., -20., 0.];
    g.units[3].acted = true;
    answered(&mut g, &h, DODGE);
    let at = body(&g, Person::Christof).at;
    assert!(behind(&g, Person::Christof), "{at:?}");
    assert!(distance(at, g.units[3].at) > 0.8 * METRE, "{at:?}");
}

#[test]
fn he_only_gets_as_far_as_his_legs_carry_him() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Wind);
    let (cell, at) = g.back_of(&h, HERO, 2).unwrap();
    assert_eq!((cell, at[1]), (0, 0.));
    assert!((at[0] - 93.).abs() < 0.1, "{at:?}");
    // Two metres are always left, whatever he has walked.
    g.units[0].condition.moved = 10_000.;
    assert!(g.back_of(&h, HERO, 2).is_none() || distance(at, [0.; 3]) <= 2. * METRE);
    g.units[0].at = [-60., 0., 0.];
    assert!(g.back_of(&h, HERO, 2).is_none());
    g.units[0].condition.moved = 0.;
    assert!(g.back_of(&h, HERO, 2).is_some());
}

#[test]
fn a_clear_parry_with_the_staff_unbalances() {
    for (item, d, strike, stumbles) in [
        (
            Item::Staff,
            PARRY,
            rolled::<1, 3> as fn(&Gate, &Impact, &mut Strike),
            true,
        ),
        (Item::Staff, PARRY, rolled::<0, 2>, true),
        (Item::Staff, PARRY, rolled::<2, 3>, false),
        (Item::Staff, DODGE, rolled::<0, 5>, false),
        (Item::Axe, PARRY, rolled::<0, 5>, false),
    ] {
        let (mut g, h) = fight(&[SWORD]);
        arm(&mut g, &h, 0, item);
        let line = "Quarterstaff: parry by 2 or more and the attacker stumbles.";
        let told = g.relic_words(Plan::Guard(d), Some(2));
        let staff = item == Item::Staff && d == PARRY;
        assert_eq!(told.iter().any(|x| x == line), staff);
        let pool = |g: &Gate| {
            let i = find(g, Person::Christof);
            g.offense(2, Attack::Strike, i).attack_pool(Attack::Strike)
        };
        let before = pool(&g);
        let _watch = probe(script(strike));
        answered(&mut g, &h, d);
        assert_eq!(g.units[2].condition.stumble, stumbles, "{item:?} {d:?}");
        let name = g.units[2].name();
        let line = format!(
            "Christof / Quarterstaff > {name} stumbles. One fewer die on their next attack."
        );
        assert_eq!(lines(&g, &line), usize::from(stumbles), "{:#?}", g.history);
        assert_eq!(pool(&g), before - u8::from(stumbles));
    }
}

#[test]
fn a_named_foe_stumbles_and_a_companion_can_do_it() {
    let (mut g, h) = fight(&[Kind::Ahzra]);
    arm(&mut g, &h, 1, Item::Staff);
    assert!(g.named(2));
    let _watch = probe(script(rolled::<0, 2>));
    attacked(&mut g, &h);
    wants(&mut g, Person::Wilhem);
    assert!(g.can_guard(PARRY, 0));
    g.defend(&h, PARRY);
    until(&mut g, &h, |g| g.units[2].acted && g.pending.is_none());
    assert!(g.units[2].condition.stumble);
    assert!(logged(&g, "Wilhem / Quarterstaff > "));
    // Nobody has lost an action by it.
    assert_eq!(g.units[2].condition.denied, 0);
}

/// Christof parries and plans a Riposte. It is due, and this foe opened itself.
fn opened(ring: bool, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    // Nobody can answer a sword this way, so they have lost theirs.
    for i in 2..g.units.len() {
        g.units[i].condition.disarmed = foes[i - 2] == SWORD;
    }
    if ring {
        arm(&mut g, &h, 0, Item::Raven);
    }
    attacked(&mut g, &h);
    wants(&mut g, Person::Christof);
    for i in 3..g.units.len() {
        g.units[i].acted = true;
        if !ring {
            g.units[i].at = AWAY;
        }
    }
    g.units[1].acted = true;
    let _watch = probe(script(rolled::<0, 3>));
    assert!(g.checked_series(RIPOSTE).is_ok());
    g.declare(&h, RIPOSTE);
    until(&mut g, &h, |g| g.phase == Phase::Player);
    (g, h)
}

#[test]
fn a_riposte_may_strike_any_foe_within_reach() {
    let (mut g, h) = opened(true, &[BARE, BARE]);
    let a = g.rules.extra.unwrap();
    assert_eq!((a.attack, a.target), (Attack::Riposte, 2));
    assert_eq!(g.target, Some(2));
    assert!(g.possible(Attack::Riposte, 2) && g.possible(Attack::Riposte, 3));
    let line = "Christof / Raven signet > Riposte may strike any foe within reach";
    assert_eq!(lines(&g, line), 1);
    assert_eq!(g.plan_target(), Some(2));
    g.target = Some(3);
    assert_eq!(g.plan_target(), Some(3));
    g.attack(&h, Attack::Riposte);
    let hit = g.pending.as_ref().unwrap();
    assert_eq!((hit.to, hit.kind), (3, Attack::Riposte));
    // It is still one single strike.
    until(&mut g, &h, |g| {
        g.pending.is_none() && g.phase != Phase::Resolve
    });
    assert!(g.round == 3 || !g.possible(Attack::Riposte, 2));
}

#[test]
fn without_the_ring_it_stays_with_the_attacker() {
    let (mut g, h) = opened(false, &[BARE, BARE]);
    assert!(g.possible(Attack::Riposte, 2) && !g.possible(Attack::Riposte, 3));
    assert!(!logged(&g, "Raven"));
    g.target = Some(3);
    assert_eq!(g.plan_target(), Some(2));
    g.attack(&h, Attack::Riposte);
    assert!(g.pending.is_none());
    assert_eq!(g.note, "Use the declared follow-up or end the turn.");
}

#[test]
fn a_riposte_out_of_reach_is_refused_and_not_lost() {
    let (mut g, h) = opened(true, &[BARE, BARE]);
    g.units[3].at = [200., 58., 0.];
    g.target = Some(3);
    assert!(!g.possible(Attack::Riposte, 3));
    g.attack(&h, Attack::Riposte);
    assert!(g.pending.is_none());
    assert_eq!(g.note, "Riposte needs a foe within reach.");
    assert!(g.rules.extra.is_some() && !g.hero().acted);
    // Another attack is refused as always.
    g.target = Some(2);
    g.attack(&h, Attack::Kick);
    assert!(g.pending.is_none());
    assert_eq!(g.note, "Use the declared follow-up or end the turn.");
    g.attack(&h, Attack::Riposte);
    assert_eq!(g.pending.as_ref().unwrap().to, 2);
}

/// The one who opened itself is dead before the Riposte is due.
fn bereft(ring: bool) -> Gate {
    let (mut g, h) = fight(&[BARE, BARE]);
    if ring {
        arm(&mut g, &h, 0, Item::Raven);
    }
    attacked(&mut g, &h);
    wants(&mut g, Person::Christof);
    let _watch = probe(script(rolled::<0, 3>));
    g.units[3].acted = true;
    let close = std::mem::replace(&mut g.units[3].at, AWAY);
    g.order = vec![2, find(&g, Person::Wilhem), find(&g, Person::Christof), 3];
    assert!(g.checked_series(RIPOSTE).is_ok());
    g.declare(&h, RIPOSTE);
    g.units[3].at = close;
    until(&mut g, &h, |g| g.phase == Phase::Player);
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    g.units[2].f.injure(Damage::Lethal, 99);
    g.units[2].engaged = false;
    g.end_turn();
    until(&mut g, &h, |g| g.phase == Phase::Player);
    g
}
#[test]
fn it_outlives_the_foe_that_opened_itself() {
    let g = bereft(true);
    assert_eq!(g.hero().person, Some(Person::Christof));
    assert_eq!((g.round, g.target), (2, Some(3)));
    assert!(g.rules.extra.is_some() && g.possible(Attack::Riposte, 3));
    let g = bereft(false);
    let line = "Riposte lost. It needs a successful defense and a living attacker.";
    assert!(logged(&g, line) && g.rules.extra.is_none());
    assert_eq!(g.round, 3);
}

#[test]
fn a_riposte_needs_a_clean_defense_with_the_ring_too() {
    let (mut g, h) = fight(&[BARE, BARE]);
    arm(&mut g, &h, 0, Item::Raven);
    attacked(&mut g, &h);
    wants(&mut g, Person::Christof);
    (g.units[1].acted, g.units[3].acted) = (true, true);
    let _watch = probe(script(rolled::<3, 1>));
    assert!(g.checked_series(RIPOSTE).is_ok());
    g.declare(&h, RIPOSTE);
    until(&mut g, &h, |g| g.phase == Phase::Player);
    assert!(logged(&g, "Riposte lost. It needs a successful defense."));
    assert!(g.rules.extra.is_none() && !logged(&g, "Raven signet"));
}

#[test]
fn a_target_chosen_in_the_plan_comes_first() {
    for ring in [true, false] {
        let (mut g, h) = fight(&[BARE, BARE]);
        if ring {
            arm(&mut g, &h, 0, Item::Raven);
        } else {
            g.units[3].at = AWAY;
        }
        attacked(&mut g, &h);
        wants(&mut g, Person::Christof);
        (g.units[1].acted, g.units[3].acted) = (true, true);
        let _watch = probe(script(rolled::<0, 3>));
        let steps = [
            Some(Step::Guard(PARRY)),
            Some(Step::Attack(Attack::Riposte, Some(3))),
            None,
            None,
        ];
        let plan = Plan::Series(Series(steps));
        if !ring {
            assert!(g.checked_series(plan).is_err());
            continue;
        }
        assert_eq!(g.checked_series(plan).err(), None);
        g.declare(&h, plan);
        until(&mut g, &h, |g| g.phase == Phase::Player);
        let due = g.rules.extra.map(|a| a.target);
        assert_eq!((due, g.target), (Some(3), Some(3)));
        // It may still go to the one who opened itself.
        assert!(g.possible(Attack::Riposte, 2));
    }
}

#[test]
fn a_riposte_that_is_due_survives_a_save() {
    // Two that belong to this place. Both have lost their swords.
    let (mut g, h) = opened(true, &[SWORD, SWORD]);
    reloaded(&mut g);
    assert!(g.possible(Attack::Riposte, 3));
    g.target = Some(3);
    reloaded(&mut g);
    g.attack(&h, Attack::Riposte);
    assert_eq!(g.pending.as_ref().unwrap().to, 3);

    // The ring comes off: it is bound again.
    let (mut g, _) = opened(true, &[BARE, BARE]);
    assert!(g.campaign.bag.equip(Item::Raven));
    g.units[3].at = AWAY;
    assert!(!g.possible(Attack::Riposte, 3) && g.possible(Attack::Riposte, 2));
}

/// The dice of these parries against the first foe.
fn parries(g: &Gate) -> [u8; 5] {
    std::array::from_fn(|n| {
        let d = Defense::Parry(n as u8);
        g.defending(2, HERO, d).defense_pool(d)
    })
}

#[test]
fn a_steady_wearer_loses_no_dice_twice() {
    let (mut g, h) = fight(&[SWORD]);
    let [plain, less, ..] = parries(&g);
    assert_eq!(less, plain - 1);
    arm(&mut g, &h, 0, Item::Sentinel);
    let first = plain + 1;
    // Nobody has watched him yet.
    assert_eq!(parries(&g)[1], first - 1);
    g.note_stand(HERO);
    let steady = [first, first, first, first - 1, first - 2];
    assert_eq!(parries(&g), steady);
    // Neither his shield nor his feet have learned it.
    for d in [Defense::Block as fn(u8) -> Defense, Defense::Dodge] {
        let pool = |n| g.defending(2, HERO, d(n)).defense_pool(d(n));
        assert!(pool(0) == 0 || pool(1) == pool(0) - 1);
        assert!(pool(0) < 2 || pool(2) == pool(0) - 2);
    }
    // A step, and it is over until he has stood still for a turn again.
    let u = &mut g.units[0];
    u.at[0] += 20.;
    assert_eq!(parries(&g)[1], first - 1);
    g.units[0].at[0] -= 20.;
    assert_eq!(parries(&g), steady);
    g.units[0].condition.moved += 40.;
    assert_eq!(parries(&g)[1], first - 1);
    g.units[0].condition.moved -= 40.;
    // Ring off.
    assert!(g.campaign.bag.equip(Item::Sentinel));
    g.refit(&h, 0);
    assert_eq!(parries(&g)[..2], [plain, less]);
}

#[test]
fn it_counts_from_the_start_of_his_last_turn() {
    let (mut g, h) = fight(&[SWORD]);
    for i in 0..2 {
        arm(&mut g, &h, i, Item::Sentinel);
    }
    let still = |g: &Gate, p| body(g, p).condition.relics.answers.still.is_some();
    // In the first round it counts from the start of the fight.
    g.round = 0;
    g.round_start();
    assert!(still(&g, Person::Christof) && still(&g, Person::Wilhem));
    g.note_stand(0);
    // He walks in his turn: neither this round nor the next one is quiet.
    g.units[0].at[1] -= 60.;
    g.units[0].condition.moved += 60.;
    assert!(!g.unmoved());
    g.round_start();
    assert!(!still(&g, Person::Christof) && still(&g, Person::Wilhem));
    assert!(!g.unmoved());
    // His next turn begins, and he stays where he is.
    g.note_stand(0);
    assert!(g.unmoved());
    g.round_start();
    assert!(g.unmoved());
    // Steps before that turn, taken in the same round, are forgiven.
    g.units[0].condition.moved = 80.;
    assert!(!g.unmoved());
    g.note_stand(0);
    assert!(g.unmoved());
    g.round_start();
    assert!(g.unmoved(), "nobody has moved since");
    // He comes back to his old place. He has moved all the same.
    g.note_stand(0);
    g.units[0].condition.moved += 100.;
    g.round_start();
    assert!(!g.unmoved());
    // Somebody drives him from his place.
    g.note_stand(0);
    g.units[0].at[0] -= 50.;
    assert!(!g.unmoved());
    g.round_start();
    assert!(!g.unmoved());
    // Getting up is no standing still.
    g.units[0].condition.prone = true;
    g.note_stand(0);
    assert!(!g.unmoved());
}

#[test]
fn a_save_remembers_where_he_stood() {
    let (mut g, h) = fight(&[SWORD]);
    arm(&mut g, &h, 0, Item::Sentinel);
    arm(&mut g, &h, 1, Item::Sentinel);
    g.units[0].condition.moved = 30.;
    g.note_stand(0);
    reloaded(&mut g);
    assert!(g.unmoved());
    let still = |g: &Gate, i: usize| g.units[i].condition.relics.answers.still;
    assert_eq!((still(&g, 0), still(&g, 1)), (Some((30., [0.; 3])), None));
    g.units[0].condition.moved += 30.;
    reloaded(&mut g);
    assert!(!g.unmoved());
}
