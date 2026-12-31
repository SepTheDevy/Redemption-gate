use super::*;
use crate::gate::badges::tests::number;
use relics::tests::{Script, Watch, fight, logged, probe, styles::style};
use resume::tests::{refused, reloaded};
use series::{Series, Step};
use vtm_game::rpg::dark_ages::{Delivery, Location};

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const BLOCK: Defense = Defense::Block(0);

fn soft() -> Watch {
    probe(Script {
        strike: Some(|_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0)),
        ..Default::default()
    })
}
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// Christof with so many diamonds and so many dice in store.
fn waits(stones: usize, dice: u8) -> (Gate, Handle) {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 0, Family::Diamond, stones);
    g.units[HERO].condition.relics.styles.dice = dice;
    (g, h)
}
fn stored(g: &Gate, who: Person) -> u8 {
    let u = g.units.iter().find(|u| u.person == Some(who)).unwrap();
    u.condition.relics.styles.dice
}
fn pool(g: &Gate, k: Attack) -> u8 {
    g.attack_profile(k, 2).attack_pool(k)
}

#[test]
fn a_turn_on_guard_stores_one_die_and_two_are_the_most() {
    let (mut g, h) = waits(3, 0);
    let words = |g: &Gate| g.relic_words(Plan::Guard(BLOCK), None);
    assert_eq!(words(&g), ["Stores a die for your next attack."]);
    assert_eq!(number(&g, HERO, "Vigil"), None);
    for (n, line) in [
        (1, "1 die stored for the next attack"),
        (2, "2 dice stored for the next attack"),
        (2, ""),
    ] {
        g.units[HERO].acted = false;
        (g.turn, g.phase, g.guard) = (0, Phase::Player, Defense::None);
        g.history.clear();
        assert!(g.can_guard(BLOCK, 0));
        g.defend(&h, BLOCK);
        assert_eq!(stored(&g, Person::Christof), n);
        assert!(line.is_empty() || logged(&g, line), "{line}");
        if g.hero().person != Some(Person::Christof) {
            g.take_control(1);
        }
        assert_eq!(number(&g, HERO, "Vigil"), Some(n));
    }
    assert_eq!(words(&g), ["2 dice already wait for your next attack."]);
}

#[test]
fn passing_waiting_a_step_of_a_plan_and_a_late_turn_store_nothing() {
    let (mut g, _) = waits(5, 0);
    g.end_turn();
    assert_eq!(stored(&g, Person::Christof), 0);
    let spoil: [fn(&mut Gate); 3] = [
        |g| g.rules.guard_step = 2,
        |g| g.units[HERO].condition.powers.late = true,
        |g| g.units[HERO].condition.relics.kept = g.round,
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let (mut g, _) = waits(5, 0);
        spoil(&mut g);
        g.units[HERO].acted = true;
        g.relic_guards();
        assert_eq!(stored(&g, Person::Christof), 0, "case {n}");
        assert!(n == 0 || g.relic_words(Plan::Guard(BLOCK), None).is_empty());
    }
    // Two stones are only stones.
    let (mut g, h) = waits(2, 0);
    assert!(g.relic_words(Plan::Guard(BLOCK), None).is_empty());
    g.defend(&h, BLOCK);
    assert_eq!(stored(&g, Person::Christof), 0);
}

#[test]
fn the_next_attack_has_the_dice_and_takes_them_hit_or_miss() {
    for hit in [false, true] {
        let (mut g, h) = waits(3, 2);
        let shown = pool(&g, Attack::Strike);
        let told = g.dice_hint(Action::Select(Attack::Strike), true).unwrap();
        assert!(told.join(" ").contains("+2 Vigil"), "{told:?}");
        g.units[HERO].condition.relics.styles.dice = 0;
        assert_eq!(shown, pool(&g, Attack::Strike) + 2);
        g.units[HERO].condition.relics.styles.dice = 2;
        let _w = probe(Script {
            strike: Some(if hit {
                |_, _, s| (s.connected, s.counter, s.lost) = (true, false, 0)
            } else {
                |_, _, s| (s.connected, s.counter, s.lost) = (false, false, 0)
            }),
            ..Default::default()
        });
        g.attack(&h, Attack::Strike);
        assert_eq!(stored(&g, Person::Christof), 2, "still in the arm");
        settle(&mut g, &h);
        assert_eq!(stored(&g, Person::Christof), 0);
        assert!(logged(&g, "The 2 stored dice go into the attack"));
    }
}

#[test]
fn only_the_first_attack_of_a_plan_has_them_and_a_refused_one_keeps_them() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    style(&mut g, &h, 0, Family::Diamond, 3);
    g.units[HERO].condition.relics.styles.dice = 2;
    let b = &mut g.campaign.bag;
    b.clear_slot(Slot::Ranged);
    b.add(Item::Pistol, 1);
    b.add(Item::Nine, 15);
    assert!(b.equip(Item::Pistol) && b.reload(Gun::Pistol) > 0);
    g.units[HERO].f.armor = 0;
    g.units[HERO].f.mods.firearms = 5;
    assert!(g.stone(HERO, Family::Diamond).is_some());
    let shot = |i| Some(Step::Attack(Gun::Pistol.shot(FireMode::Single), Some(i)));
    let s = Series([shot(2), shot(3), None, None]);
    let with = g.series_preview(s).unwrap();
    g.units[HERO].condition.relics.styles.dice = 0;
    let without = g.series_preview(s).unwrap();
    assert_eq!(with[0].0, without[0].0 + 2);
    assert_eq!(with[1], without[1]);
    g.units[HERO].condition.relics.styles.dice = 2;
    g.units[2].at = [3000., 0., 0.];
    g.attack(&h, Attack::Strike);
    assert!(g.pending.is_none());
    assert_eq!(stored(&g, Person::Christof), 2);
}

#[test]
fn a_fall_and_a_hold_take_the_dice_and_walking_does_not() {
    let (mut g, h) = waits(3, 2);
    g.remaining = 3. * METRE;
    assert!(g.walk_to(&h, HERO, [-METRE, 0., 0.], Goal::Ground));
    while g.walk.is_some() {
        g.advance(&h, 50);
    }
    assert_eq!(stored(&g, Person::Christof), 2);
    let fell = (0..200).any(|_| g.knockdown(HERO));
    assert!(fell && stored(&g, Person::Christof) == 0);
    assert!(logged(&g, "The fall takes the stored dice"));
    let (mut g, _) = waits(3, 1);
    g.unsettle(HERO, "The hold takes the stored dice");
    assert_eq!(stored(&g, Person::Christof), 0);
    // Whoever has none hears nothing, and foes have no styles.
    g.history.clear();
    g.unsettle(HERO, "again");
    g.unsettle(2, "again");
    assert!(!logged(&g, "again"));
}

#[test]
fn two_dice_and_five_stones_make_every_called_shot_an_ordinary_one() {
    for zone in Location::ALL {
        for bypass in [false, true] {
            let k = Attack::called(Delivery::Melee, zone, bypass);
            let at = |stones, dice| {
                let (g, _) = waits(stones, dice);
                let f = g.attack_profile(k, 2);
                k.difficulty(f, g.profile(2))
            };
            let plain = at(5, 0);
            let extra = zone.difficulty();
            assert_eq!([at(5, 1), at(4, 2), at(3, 2)], [plain; 3], "{zone:?}");
            assert_eq!(at(5, 2), plain - extra, "{zone:?} {bypass}");
        }
    }
}

#[test]
fn the_dice_share_the_four_that_gear_can_give() {
    let (g, _) = waits(3, 2);
    let own = pool(&g, Attack::Strike) - 2;
    let _w = probe(Script {
        dice: Some(|_, _, d| d.attack("Probe", 3)),
        ..Default::default()
    });
    assert_eq!(pool(&g, Attack::Strike), own + 4);
}

#[test]
fn the_dice_go_with_a_companion_and_through_a_save() {
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 1, Family::Diamond, 5);
    g.end_turn();
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    g.defend(&h, BLOCK);
    assert_eq!(stored(&g, Person::Wilhem), 1);
    let i = (0..2)
        .find(|&i| g.units[i].person == Some(Person::Wilhem))
        .unwrap();
    g.units[i].condition.relics.styles.dice = 2;
    let (mut g, h) = fight(&[SWORD]);
    style(&mut g, &h, 1, Family::Diamond, 5);
    g.end_turn();
    g.units[HERO].condition.relics.styles.dice = 2;
    let before = g
        .attack_profile(Attack::Strike, 2)
        .attack_pool(Attack::Strike);
    reloaded(&mut g);
    assert_eq!(stored(&g, Person::Wilhem), 2);
    let after = g
        .attack_profile(Attack::Strike, 2)
        .attack_pool(Attack::Strike);
    assert_eq!(before, after);
    g.units[HERO].condition.relics.styles.dice = 3;
    assert!(refused(&g));
    let _w = soft();
}
