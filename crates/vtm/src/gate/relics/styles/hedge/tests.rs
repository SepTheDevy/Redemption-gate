use super::super::super::tests::{Script, fight, logged, probe, styles::style};
use super::*;
use resume::tests::reloaded;

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const BEHIND: Pos = [-40., 0., 0.];
const BESIDE: Pos = [0., -40., 0.];

/// Christof looks ahead and has Wilhem beside him. The first foe comes from
/// behind. This one of the two wears so many emeralds.
fn scene(wearer: usize, stones: usize) -> (Gate, Handle) {
    // The cellar has two sword guards and one greatsword. They must keep
    // their real resident keys for the mid-fight save.
    let (mut g, h) = fight(&[SWORD, SWORD, Kind::Resident(Resident::BoneGreat)]);
    style(&mut g, &h, wearer, Family::Emerald, stones);
    g.units[0].condition.facing = [1., 0.];
    g.units[2].at = BEHIND;
    (g, h)
}
/// This foe strikes the hero in control.
fn comes(g: &mut Gate, h: &Handle, foe: usize) {
    g.turn = g.order.iter().position(|&i| i == foe).unwrap();
    g.open_turn(foe);
    g.units[foe].acted = false;
    g.phase = Phase::Enemy;
    g.enemy_attack(h);
}
/// The blow under way does its work.
fn lands(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if g.pending.is_none() && g.rules.effects.is_empty() && g.phase != Phase::Resolve {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Wilhem wears five emeralds and holds a guard. The foe is at Christof.
fn guarded() -> (Gate, Handle) {
    let (mut g, h) = scene(1, 5);
    g.units[2].at = [40., 0., 0.];
    g.turns[0].guard = Defense::Dodge(0);
    g.units[0].acted = true;
    g.units[1].acted = true;
    (g, h)
}
fn lead(g: &Gate) -> Option<Person> {
    g.units[HERO].person
}

#[test]
fn an_ally_close_by_closes_the_open_side_of_both() {
    for wearer in [0, 1] {
        let (g, _) = scene(wearer, 2);
        assert_eq!(g.open_side(2, 0), 2);
        let open = g.offense(2, Attack::Strike, 0).mods.attack_bonus;
        let (mut g, _) = scene(wearer, 3);
        assert_eq!(g.open_side(2, 0), 0);
        let closed = g.offense(2, Attack::Strike, 0).mods.attack_bonus;
        assert_eq!(open - closed, 2, "wearer {wearer}");
        // From the side it is one die.
        g.units[2].at = BESIDE;
        assert_eq!(g.open_side(2, 0), 0);
        // The numbers around him still count.
        g.units[2].at = BEHIND;
        g.units[3].at = [-40., 20., 0.];
        g.units[4].at = [-40., -20., 0.];
        assert!(g.outnumbered(None) >= 2);
        assert!((2..5).all(|foe| g.open_side(foe, 0) == 0));
        // Three metres and no more.
        g.units[1].at = [0., NEAR, 0.];
        assert_eq!(g.open_side(2, 0), 0);
        g.units[1].at = [0., NEAR + 1., 0.];
        assert_eq!(g.open_side(2, 0), 2);
    }
}

#[test]
fn an_ally_who_is_gone_closes_nothing_and_a_beast_wears_nothing() {
    let (mut g, h) = scene(0, 3);
    let calm = g.units[1].wild().clone();
    g.units[1].wild_mut().wolf = true;
    assert_eq!(g.open_side(2, 0), 0, "a wolf at his side is an ally");
    g.units[1].wild_mut().shelter = Some(discipline::Art::Meld);
    assert_eq!(g.open_side(2, 0), 2, "nobody in the earth is");
    *g.units[1].wild_mut() = calm;
    assert_eq!(g.open_side(2, 0), 0);
    g.units[0].wild_mut().wolf = true;
    assert_eq!(g.open_side(2, 0), 2, "a wolf has no use for his stones");
    g.units[0].wild_mut().wolf = false;
    g.units[1].f.wounds = g.units[1].f.health();
    assert_eq!(g.open_side(2, 0), 2, "the fallen closes nothing");
    // Two wearers are each the ally of the other.
    let (mut g, _) = scene(0, 3);
    style(&mut g, &h, 1, Family::Emerald, 3);
    g.units[1].condition.facing = [1., 0.];
    assert_eq!((g.open_side(2, 0), g.open_side(2, 1)), (0, 0));
    // Nobody but heroes has a hedge, and a hero still finds an open back.
    g.units[2].at = [40., 0., 0.];
    g.units[2].condition.facing = [1., 0.];
    assert_eq!(g.open_side(0, 2), 2);
}

#[test]
fn the_log_tells_it_once_a_round_and_only_when_dice_are_gone() {
    let (mut g, h) = scene(1, 3);
    g.units[0].acted = true;
    comes(&mut g, &h, 2);
    lands(&mut g, &h);
    let line = "Covers the back of Christof. This blow gets 2 dice fewer.";
    assert!(logged(&g, line));
    assert_eq!(g.units[1].condition.relics.styles.told, 2);
    let lines = g.history.len();
    g.units[0].condition.facing = [1., 0.];
    g.tell_hedge(2, 0);
    assert_eq!(g.history.len(), lines);
    let (mut g, _) = scene(0, 3);
    g.units[0].condition.facing = [-1., 0.];
    g.tell_hedge(2, 0);
    assert_eq!(g.units[0].condition.relics.styles.told, 0, "from the front");
    g.units[0].condition.facing = [0., 1.];
    g.tell_hedge(2, 0);
    assert!(logged(&g, "No open side. This blow gets 1 die fewer."));
}

#[test]
fn a_guard_meets_one_close_blow_a_round_for_an_ally() {
    let (mut g, h) = guarded();
    let (meant, wearer) = (g.units[0].person, g.units[1].person);
    comes(&mut g, &h, 2);
    assert_eq!(lead(&g), wearer);
    assert!(logged(&g, "Takes the blow meant for Christof"));
    let hit = g.pending.as_ref().unwrap();
    assert_eq!((hit.to, hit.defense), (HERO, Defense::Dodge(0)));
    let _watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.lost) = (true, 1)),
        ..Default::default()
    });
    lands(&mut g, &h);
    let hurt = |g: &Gate, who| {
        let u = g.units.iter().find(|u| u.person == who).unwrap();
        u.f.wounds + u.f.bashing > 0
    };
    assert!(hurt(&g, wearer) && !hurt(&g, meant));
    // The second blow of the round finds the one it is meant for.
    if lead(&g) == wearer {
        g.take_control(1);
    }
    assert_eq!(g.units[1].condition.relics.styles.met, 2);
    assert_ne!(g.turns[0].guard, Defense::Dodge(0), "the guard is weaker");
    g.turns[0].guard = Defense::Dodge(1);
    g.pass_blow(&h, 3, Attack::Strike);
    assert_eq!(lead(&g), meant);
    (g.phase, g.turn, g.timer) = (Phase::Player, 0, 0);
    g.rules = Default::default();
    g.units[HERO].acted = false;
    g.order = (0..g.units.len()).collect();
    g.target = Some(2);
    reloaded(&mut g);
    assert_eq!(g.units[1].condition.relics.styles.met, 2);
    // The next round brings the next one.
    g.round = 3;
    g.pass_blow(&h, 3, Attack::Strike);
    assert_eq!(lead(&g), wearer);
}

#[test]
fn a_reserved_guard_is_used_up_and_a_deadly_blow_ends_the_wearer() {
    let (mut g, h) = guarded();
    g.turns[0].rules.guard_step = 1;
    comes(&mut g, &h, 2);
    assert!(logged(&g, "Takes the blow meant for Christof"));
    let watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.lost) = (false, 0)),
        ..Default::default()
    });
    lands(&mut g, &h);
    let n = g
        .units
        .iter()
        .position(|u| u.person == Some(Person::Wilhem));
    let left = match n.unwrap() {
        HERO => g.guard,
        i => g.turns[i - 1].guard,
    };
    assert_eq!(left, Defense::None);
    drop(watch);
    let (mut g, h) = guarded();
    comes(&mut g, &h, 2);
    let _watch = probe(Script {
        strike: Some(|_, _, s| (s.connected, s.lost) = (true, 20)),
        ..Default::default()
    });
    for _ in 0..60 {
        if g.phase != Phase::Defeat {
            choice::tests::step(&mut g, &h);
        }
    }
    assert_eq!(g.phase, Phase::Defeat);
}

#[test]
fn no_guard_no_reach_or_no_wits_means_no_help() {
    let spoil: [fn(&mut Gate); 9] = [
        |g| g.turns[0].guard = Defense::None,
        // So many earlier dodges leave no dice for this one.
        |g| g.turns[0].guard = Defense::Dodge(20),
        |g| g.units[1].condition.prone = true,
        |g| g.units[1].condition.dazed = 3,
        |g| g.units[1].condition.relics.styles.met = 2,
        |g| g.units[1].at = [0., NEAR + 1., 0.],
        |g| g.units[1].wild_mut().wolf = true,
        |g| g.rules.enemy_ambush = Some((2, false)),
        |g| {
            g.turns[0].rules.grip = Some(tactics::Grip {
                foe: 3,
                clinch: false,
                holder: 3,
            })
        },
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, h) = guarded();
        g.turn = 2;
        g.phase = Phase::Enemy;
        spoil(&mut g);
        let (meant, settled) = (lead(&g), g.units[2].condition.settled);
        g.pass_blow(&h, 2, Attack::Strike);
        assert_eq!(lead(&g), meant, "case {n}");
        assert_eq!(g.units[2].condition.settled, settled, "case {n}");
        assert_eq!(g.units[2].condition.relics.passed, None);
    }
    let (mut g, h) = guarded();
    let meant = lead(&g);
    for kind in [Attack::Shot, Attack::Throw, Attack::Crush] {
        g.pass_blow(&h, 2, kind);
        assert_eq!(lead(&g), meant, "{kind:?}");
    }
    style(&mut g, &h, 1, Family::Emerald, 4);
    g.pass_blow(&h, 2, Attack::Strike);
    assert_eq!(lead(&g), meant, "four stones are not enough");
}

#[test]
fn a_shield_still_steps_in_when_the_hedge_has_been_used() {
    let (mut g, h) = guarded();
    g.units[1].condition.relics.styles.met = 2;
    let _watch = probe(Script {
        meets: Some((1, Item::HeartShield)),
        ..Default::default()
    });
    g.turn = 2;
    g.phase = Phase::Enemy;
    g.pass_blow(&h, 2, Attack::Strike);
    assert_eq!(lead(&g), Some(Person::Wilhem));
    assert!(logged(&g, "steps in front of Christof"));
}

#[test]
fn the_guard_says_for_whom_it_stands() {
    let (mut g, h) = scene(0, 5);
    let p = Plan::Guard(Defense::Parry(0));
    let told = |g: &Gate| g.relic_words(p, None);
    let line = "Hedge: this guard also takes one close blow a round for Wilhem.";
    assert_eq!(told(&g), [line]);
    let hint = g.hint(Action::Plan(p));
    assert!(hint.iter().any(|l| l == line), "{hint:?}");
    assert!(g.relic_words(Plan::Feint, None).is_empty());
    g.units[0].condition.relics.styles.met = 2;
    assert!(told(&g).is_empty());
    g.units[0].condition.relics.styles.met = 1;
    assert_eq!(told(&g).len(), 1);
    g.units[1].at = [0., NEAR + 1., 0.];
    assert!(told(&g).is_empty());
    let (mut g, _) = scene(0, 4);
    assert!(told(&g).is_empty());
    style(&mut g, &h, 0, Family::Emerald, 2);
    assert!(told(&g).is_empty());
}
