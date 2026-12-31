//! Breaking points in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{hold, play, read, scene, step};
use crate::gate::pack::tests::{NEAR, field, logged, turn};
use Resident::*;

/// The heroes' last blow killed these.
pub(in crate::gate) fn kill(g: &mut Gate, h: &Handle, who: &[usize]) {
    for &i in who {
        let f = &mut g.units[i].f;
        f.wounds = f.health();
    }
    g.finish(h);
}

/// The planning at the start of the next round.
pub(in crate::gate) fn next(g: &mut Gate) {
    g.round += 1;
    for i in 1..g.units.len() {
        g.units[i].acted = false;
    }
    let dice = g.rng;
    g.plan_pack();
    assert_eq!(g.rng, dice, "nerve rolls no dice");
}

fn moods(g: &Gate) -> Vec<Mood> {
    let mood = |i: usize| g.units[i].condition.nerve.mood;
    g.standing().map(mood).collect()
}

/// This enemy has had enough.
pub(in crate::gate) fn broken(g: &mut Gate, who: usize, way: Way) {
    g.units[who].condition.nerve.broke = Some((g.round, way));
    g.units[who].condition.nerve.shock = 9;
}

fn quarry(kind: Resident, x: f32) -> (Gate, Handle) {
    field(NEAR, &[(kind, [x, 0., 0.]), (Corpse, [-150., 0., 0.])])
}

#[test]
fn a_pack_breaks_with_its_losses() {
    let (mut g, h) = scene(&[Kind::Rat; 3]);
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Confident; 3]);
    kill(&mut g, &h, &[1]);
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Shaken; 2]);
    assert_eq!(read(&mut g, Ask::Nerve), [] as [Vec<_>; 0]);
    kill(&mut g, &h, &[2]);
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Broken]);
    assert_eq!(g.giving_way(3), Some(Way::Run));
    assert_eq!(g.units[3].condition.intent, Intent::Flee);
    let broke = Pick::Mood(Mood::Broken).why(Why::Runs);
    assert_eq!(read(&mut g, Ask::Nerve), [vec![broke]]);
    assert_eq!(g.plan_text(3).as_deref(), Some("Runs for its life"));
}

#[test]
fn a_quiet_round_among_friends_helps() {
    let (mut g, h) = scene(&[Kind::Rat; 3]);
    next(&mut g);
    kill(&mut g, &h, &[1]);
    next(&mut g);
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Confident; 2]);
    // One that has not run yet can come round as well.
    g.units[2].condition.nerve.broke = Some((g.round, Way::Run));
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Confident; 2]);
    assert!(logged(&g, "takes heart again."), "{:#?}", g.history);
    g.units[2].condition.nerve.broke = Some((g.round, Way::Run));
    g.units[2].condition.nerve.ran = 1;
    next(&mut g);
    assert_eq!(g.units[2].condition.nerve.mood, Mood::Broken, "too late");
}

#[test]
fn a_shaken_enemy_strikes_with_one_die_less() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    let pool = |g: &Gate| {
        g.offense(1, Attack::Strike, HERO)
            .attack_pool(Attack::Strike)
    };
    let whole = pool(&g);
    g.units[1].condition.nerve.mood = Mood::Shaken;
    assert_eq!(pool(&g) + 1, whole);
}

#[test]
fn a_leader_steadies_the_others_once() {
    let foes = [
        (Magus, [450., 0., 0.]),
        (WatchBlade, [250., 100., 0.]),
        (WatchBlade, [250., -100., 0.]),
        (WatchBlade, [250., 0., 0.]),
    ];
    let (mut g, h) = field(NEAR, &foes);
    next(&mut g);
    kill(&mut g, &h, &[3, 4]);
    next(&mut g);
    assert!(logged(&g, "Stand your ground!"), "{:#?}", g.history);
    assert_eq!(g.giving_way(5), None);
    let calm = Pick::Mood(Mood::Steady).why(Why::Rallied);
    assert_eq!(read(&mut g, Ask::Nerve), [vec![calm]]);
    // Without the leader there is no holding them.
    kill(&mut g, &h, &[2]);
    next(&mut g);
    assert_eq!(g.giving_way(5), Some(Way::Run));
}

#[test]
fn nobody_runs_from_a_fight_they_are_winning() {
    let (mut g, h) = scene(&[Kind::Resident(WatchBlade); 3]);
    next(&mut g);
    kill(&mut g, &h, &[1, 2]);
    let f = &mut g.units[HERO].f;
    (f.wounds, f.skill, f.potence) = (f.health() - 1, 0, 0);
    assert!(g.balance() > 1., "{}", g.balance());
    next(&mut g);
    assert_eq!(moods(&g), [Mood::Shaken]);
}

#[test]
fn a_torch_frightens_animals_and_nobody_else() {
    for (kind, afraid) in [(Wolf, true), (Whisper, false), (WatchBlade, false)] {
        let (mut g, _) = field(NEAR, &[(kind, [70., 0., 0.]), (kind, [600., 0., 0.])]);
        g.campaign.bag.lit = true;
        // The Lure of Flames is on them all and changes nothing about it.
        g.units[2].condition.powers.magic.rites.burn = 1;
        g.units[3].condition.powers.magic.rites.burn = 1;
        next(&mut g);
        let near = g.units[2].condition.nerve.mood;
        assert_eq!(near == Mood::Steady, afraid, "{kind:?}");
        assert_eq!(g.units[3].condition.nerve.mood, Mood::Confident);
    }
}

#[test]
fn szlachta_go_wild_once() {
    let (mut g, h) = scene(&[Kind::Szlachta; 3]);
    next(&mut g);
    kill(&mut g, &h, &[1, 2]);
    next(&mut g);
    assert!(logged(&g, "goes wild"), "{:#?}", g.history);
    let wild = |g: &Gate| (g.units[3].wild().rage, moods(g));
    assert_eq!(wild(&g), (2, vec![Mood::Steady]));
    // It calms down again and does not break a second time.
    g.units[3].wild_mut().rage = 0;
    g.history.clear();
    next(&mut g);
    assert_eq!(wild(&g), (0, vec![Mood::Steady]));
    assert!(!logged(&g, "goes wild"));
}

#[test]
fn the_mindless_and_the_great_never_break() {
    let great = [
        Corpse, BoneSword, BoneWarden, Entombed, Vozhd, Regent, Vukodlak, Lucretia,
    ];
    for kind in
        great
            .map(Kind::Resident)
            .into_iter()
            .chain([Kind::WarGhoul, Kind::Captain, Kind::Ahzra])
    {
        let (mut g, h) = scene(&[kind; 4]);
        next(&mut g);
        kill(&mut g, &h, &[1, 2, 3]);
        g.units[4].f.wounds = g.units[4].f.health() - 1;
        next(&mut g);
        assert_eq!(moods(&g), [Mood::Confident], "{kind:?}");
    }
}

#[test]
fn a_runner_needs_a_head_start_or_two_turns() {
    // Eight metres away it is gone after one turn. Badly hurt and next to a
    // hero it takes two.
    for (x, hurt, turns) in [(440., 0, 1), (70., 5, 2)] {
        let (mut g, h) = quarry(WatchBlade, x);
        let f = &mut g.units[2].f;
        f.wounds = hurt * f.boxes(1);
        let xp = g.campaign.xp();
        broken(&mut g, 2, Way::Run);
        for n in 1..=turns {
            assert!(g.units[2].alive(), "{x} {n}");
            assert!(turn(&mut g, &h, 2));
        }
        assert!(!g.units[2].alive() && !g.units[2].engaged, "{x}");
        assert!(logged(&g, "escapes."), "{:#?}", g.history);
        assert_eq!(g.units[2].condition.nerve.gone, Some(Way::Run));
        let floor = g.campaign.level();
        assert_eq!((&floor.defeated, &floor.left), (&vec![50], &vec![50]));
        assert!(floor.fallen.is_empty());
        let (mut other, h) = quarry(WatchBlade, x);
        kill(&mut other, &h, &[2]);
        assert_eq!(g.campaign.xp() - xp, other.campaign.xp() - xp);
        let shock = g.units[3].condition.nerve.shock;
        assert_eq!(shock, 0, "nobody mourns a runner");
    }
}

#[test]
fn a_knight_yields_and_walks_away() {
    // A vampire full of bashing wounds would still count as standing.
    for kind in [TeutonSword, RedKnight] {
        let (mut g, h) = quarry(kind, 70.);
        let f = &mut g.units[2].f;
        f.wounds = f.health() - u8::from(!f.vampire);
        f.bashing = f.wounds;
        assert!(g.units[2].alive(), "{kind:?}");
        broken(&mut g, 2, Way::Yield);
        assert!(turn(&mut g, &h, 2));
        assert!(logged(&g, "gives up the fight."), "{:#?}", g.history);
        assert_eq!(g.units[2].condition.nerve.gone, Some(Way::Yield));
        assert!(!g.units[2].alive(), "{kind:?}");
    }
}

#[test]
fn revenants_are_people_and_give_up() {
    let mut u = Unit::new(3, 118, Kind::Szlachta, [0.; 3], 0);
    assert_eq!(u.mettle(), Some((3, Way::Rage)));
    u.assign(Role::Revenant, &Campaign::default());
    assert_eq!(u.mettle(), Some((3, Way::Yield)));
    assert!(u.pleads());
}

#[test]
fn a_cornered_beast_fights_on_and_a_man_begs() {
    let cell = |kind| {
        let (mut g, h) = quarry(kind, 90.);
        g.map = nav::Map::rooms(&[(-40., 110., 60.)], &[]);
        broken(&mut g, 2, Way::Run);
        g.choices.drain();
        let over = turn(&mut g, &h, 2);
        (g, over)
    };
    let (mut g, _) = cell(Wolf);
    assert!(logged(&g, "is cornered and fights on."), "{:#?}", g.history);
    let n = g.units[2].condition.nerve;
    assert!(n.spent && n.broke.is_none() && g.units[2].alive());
    let stance = Pick::Stance(Intent::Press).why(Why::Cornered);
    assert_eq!(read(&mut g, Ask::Stance)[0][0], stance);
    let (g, over) = cell(WatchBlade);
    assert!(over && !g.units[2].alive());
    assert!(logged(&g, "gives up the fight."), "{:#?}", g.history);
}

#[test]
fn whoever_runs_lets_go_first_and_whoever_is_held_stays() {
    let (mut g, h) = quarry(WatchBlade, 45.);
    broken(&mut g, 2, Way::Run);
    g.rules.grip = hold(2, true, 2);
    assert_eq!(g.giving_way(2), Some(Way::Run));
    assert!(turn(&mut g, &h, 2));
    assert!(g.rules.grip.is_none());
    assert!(logged(&g, "lets go of Christof."), "{:#?}", g.history);
    assert_eq!(g.units[2].condition.nerve.ran, 1);
    let (mut g, _) = quarry(WatchBlade, 45.);
    broken(&mut g, 2, Way::Run);
    g.turns[0].rules.grip = hold(2, false, 1);
    assert_eq!(g.giving_way(2), None, "Wilhem has it");
}

#[test]
fn the_fight_ends_with_the_last_runner() {
    // Alone, and in a tie with a hero whose blow has not landed yet.
    for tie in [false, true] {
        let (mut g, h) = field(NEAR, &[(WatchBlade, [440., 0., 0.])]);
        if tie {
            let score = (g.units[1].score, g.units[1].rating);
            (g.units[2].score, g.units[2].rating) = score;
            g.order = vec![0, 2, 1];
            g.turn = 1;
            assert!(g.tied(1, 2));
        }
        broken(&mut g, 2, Way::Run);
        g.units[1].acted = !tie;
        let who = g.order.iter().position(|&i| i == 2).unwrap();
        g.turn = who;
        g.phase = Phase::Enemy;
        g.remaining = 300.;
        assert!(g.enemy_choice(&h));
        for _ in 0..400 {
            if g.phase == Phase::Explore {
                break;
            }
            step(&mut g, &h);
        }
        assert_eq!(g.phase, Phase::Explore, "tie {tie} {:#?}", g.history);
        assert_eq!(g.campaign.level().left, [50]);
    }
}

#[test]
fn a_whole_round_with_a_runner() {
    let (mut g, h) = scene(&[Kind::Rat, Kind::Rat]);
    broken(&mut g, 2, Way::Run);
    g.plan_pack();
    g.choices.drain();
    let rows = play(&mut g, &h);
    let last = |key| {
        let row = rows.iter().rfind(|c| c.key == key && c.ask == Ask::Turn);
        row.unwrap_or_else(|| panic!("{rows:#?}")).options[0]
    };
    assert_eq!(last(51), Pick::Turn(Act::Flee).why(Why::Runs));
    assert_ne!(last(50).pick, Pick::Turn(Act::Flee));
}

#[test]
fn nerve_survives_a_save() {
    let n = Nerve {
        mood: Mood::Broken,
        shock: 3,
        last: 4,
        broke: Some((5, Way::Yield)),
        spent: false,
        rallied: true,
        ran: 1,
        gone: None,
        ..Nerve::default()
    };
    let text = serde_json::to_string(&n).unwrap();
    assert_eq!(serde_json::from_str::<Nerve>(&text).unwrap(), n);
    assert_eq!(
        serde_json::from_str::<Nerve>("{}").unwrap(),
        Nerve::default()
    );
    assert!(n.valid(true));
    let gone = Nerve {
        gone: Some(Way::Run),
        ..n
    };
    assert!(gone.valid(false) && !gone.valid(true));
    assert!(!Nerve { shock: 40, ..n }.valid(true));
}

/// Fear takes a die from an attack, but never the last one.
#[test]
fn fear_leaves_the_last_die() {
    let mut last = 0;
    for kind in [Kind::Rat, Kind::Szlachta, Kind::Resident(TeutonSword)] {
        let (mut g, _) = scene(&[kind; 2]);
        let mut dice = |wounds: u8, mood: Mood| {
            g.units[1].f.wounds = wounds;
            g.units[1].condition.nerve.mood = mood;
            g.offense(1, Attack::Strike, HERO)
                .attack_pool(Attack::Strike)
        };
        for wounds in 0..7 {
            let calm = dice(wounds, Mood::Steady);
            let afraid = dice(wounds, Mood::Shaken);
            assert_eq!(afraid, if calm > 1 { calm - 1 } else { calm });
            last += usize::from(calm == 1);
        }
    }
    assert!(last > 0, "no wound left a single die");
}

/// Too badly hurt to strike, it no longer stands there for the rest of the
/// fight.
#[test]
fn whoever_cannot_strike_any_more_gives_up() {
    let mut seen = 0;
    for kind in [Kind::Rat, Kind::Szlachta, Kind::Resident(TeutonSword)] {
        for wounds in 0..7 {
            let (mut g, _) = scene(&[kind; 2]);
            g.units[1].f.wounds = wounds;
            g.units[1].blood = 0;
            let spent = g.units[1].alive() && g.powerless(1) && g.balance() <= 1.;
            next(&mut g);
            if spent && g.bears(1).is_some() {
                // A beast goes wild one last time. The others are done.
                let wild = g.units[1].wild().rage > 0;
                assert!(wild || g.giving_way(1).is_some(), "{kind:?} {wounds}");
                // Nobody takes heart again while they cannot strike.
                next(&mut g);
                assert!(wild || g.giving_way(1).is_some(), "{kind:?} {wounds}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "nobody was too hurt to strike");
}

/// Awe passes again, and pulling a trigger takes less than a blow.
#[test]
fn neither_awe_nor_a_gun_in_hand_makes_anybody_give_up() {
    let dice = |g: &Gate, k| g.offense(1, k, HERO).attack_pool(k);
    let (mut g, _) = scene(&[Kind::Resident(TeutonSword); 2]);
    g.units[1].blood = 0;
    let strike = dice(&g, Attack::Strike);
    assert!(strike > 0);
    g.units[1].hostile_mut().spell = Some(discipline::Spell {
        art: discipline::Gift::Awe,
        dice: strike,
        left: 3,
    });
    assert_eq!(dice(&g, Attack::Strike), 0);
    assert!(!g.powerless(1));
    next(&mut g);
    assert!(g.giving_way(1).is_none());
    let (mut shoots, mut done) = (0, 0);
    for kind in [VenPistol, GioRevolver, LeopoldAide, SewerGun] {
        for wounds in 0..7 {
            let (mut g, _) = scene(&[Kind::Resident(kind)]);
            (g.units[1].f.wounds, g.units[1].blood) = (wounds, 0);
            if !g.units[1].alive() || dice(&g, Attack::Strike) > 0 {
                continue;
            }
            let shot = g.shots(1).into_iter().any(|k| dice(&g, k) > 0);
            assert_eq!(g.powerless(1), !shot, "{kind:?} {wounds}");
            *if shot { &mut shoots } else { &mut done } += 1;
        }
    }
    assert!(shoots + done > 0, "{shoots} {done}");
}

/// Going wild or standing at bay lasts one round or two. Whoever cannot strike
/// after that must not stand there for good: a hero just as badly hurt could
/// not finish the fight either.
#[test]
fn a_spent_fighter_that_cannot_strike_leaves_too() {
    let broke = |g: &Gate| g.units[1].condition.nerve.broke.map(|b| b.1);
    // A ghoul, once its rage is over.
    let (mut g, _) = scene(&[Kind::Szlachta]);
    g.units[1].blood = 0;
    g.units[1].f.wounds = g.units[1].f.health() - 1;
    assert!(g.units[1].alive() && g.powerless(1));
    next(&mut g);
    assert!(g.units[1].wild().rage > 0 && broke(&g).is_none());
    g.units[1].wild_mut().rage = 0;
    next(&mut g);
    assert_eq!(broke(&g), Some(Way::Run), "{:#?}", g.history);
    // In a cell without a way out it gives up, whatever it is.
    for kind in [Wolf, WatchBlade] {
        let (mut g, h) = quarry(kind, 90.);
        g.map = nav::Map::rooms(&[(-40., 110., 60.)], &[]);
        g.units[2].blood = 0;
        let f = &mut g.units[2].f;
        (f.dex, f.brawl, f.skill) = (1, 0, 0);
        f.wounds = f.health() - 1;
        assert!(g.units[2].alive() && g.powerless(2), "{kind:?}");
        broken(&mut g, 2, Way::Run);
        let over = turn(&mut g, &h, 2);
        assert!(over && !g.units[2].alive(), "{kind:?}");
        assert!(logged(&g, "gives up the fight."), "{:#?}", g.history);
    }
    // One that still can strike fights on in its corner, for good.
    let (mut g, h) = quarry(Wolf, 90.);
    g.map = nav::Map::rooms(&[(-40., 110., 60.)], &[]);
    broken(&mut g, 2, Way::Run);
    turn(&mut g, &h, 2);
    assert!(g.units[2].condition.nerve.spent && !g.powerless(2));
    next(&mut g);
    assert!(g.units[2].condition.nerve.broke.is_none());
}
