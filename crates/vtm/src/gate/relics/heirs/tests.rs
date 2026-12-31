use super::*;
use crate::gate::badges::tests::mark;
use crate::gate::relics::tests::{Script, fight, logged, probe};
use crate::gate::resume::tests::reloaded;

const GUARD: Kind = Kind::Resident(Resident::BoneSword);
const MORTAL: Kind = Kind::Resident(Resident::Archivist);

fn don(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let b = g.kit_bag_mut(i);
    if b.count(item) == 0 {
        b.add(item, 1);
    }
    if !b.worn(item) {
        assert!(b.equip(item));
    }
    g.refit(h, i);
}

/// Keep the same close combat, changing only the owner being exercised.
fn bearer(item: Item) -> (Gate, Handle) {
    let (mut g, h) = fight(&[MORTAL, MORTAL]);
    let who = item.heir().unwrap();
    if who != Person::Christof {
        g.campaign.party.others[0].person = who;
        g.units[1].person = Some(who);
        g.take_control(1);
    }
    don(&mut g, &h, 0, item);
    assert!(g.relic(HERO, item));
    g.order = (0..4).collect();
    g.round = 1;
    (g, h)
}

fn wound(by: usize, target: usize) -> Blow {
    Blow {
        who: by,
        to: target,
        kind: Attack::Strike,
        s: Strike {
            lost: 1,
            connected: true,
            ..Default::default()
        },
        follow: false,
        by: None,
        fell: false,
        killed: false,
        meant: None,
        spare: 0,
        away: 0.,
        stays: true,
    }
}

#[test]
fn joining_brings_one_named_copy_and_a_retry_keeps_progress() {
    let (mut g, h) = fight(&[GUARD, GUARD]);
    let item = Item::Conrad;
    for _ in 0..3 {
        g.campaign.bring_heirlooms();
    }
    assert_eq!(g.kit_bag(1).count(item), 1);
    assert!(!g.campaign.may_use(Some(Person::Christof), item));
    let mut before = g.campaign.clone();
    don(&mut g, &h, 1, item);
    for _ in 0..3 {
        assert!(g.deed_done(1, item));
    }
    assert!(!g.deed_done(1, item));
    before.remember_deeds(&g.campaign);
    assert!(before.grown(item));
    assert_eq!(before.deeds(item), 3);
    assert_eq!(before.party.others[0].bag.count(item), 1);
    assert!(before.valid());
}

#[test]
fn the_knot_follows_the_foe_through_a_save_and_a_change_of_lead() {
    let (mut g, h) = fight(&[GUARD, GUARD]);
    don(&mut g, &h, 0, Item::Knot);
    let pool = |g: &Gate| {
        g.attack_profile(Attack::Strike, 3)
            .attack_pool(Attack::Strike)
    };
    let before = pool(&g);
    g.relic_rolled(2, Attack::Strike, true);
    assert_eq!(g.sworn_to(2), Some(Person::Christof));
    assert_eq!(pool(&g) + 2, before);
    // Both ends of the knot can be read, whoever leads.
    let marks = |g: &Gate| [0, 1, 2, 3].map(|i| mark(g, i, "Anezka's Knot").map(|m| m.0));
    let sworn = g.log_name(2);
    let bound = Some(format!("2 fewer attack dice against anyone but {sworn}"));
    let foe = Some("Goes for Christof alone".to_string());
    assert_eq!(marks(&g), [bound.clone(), None, foe.clone(), None]);
    reloaded(&mut g);
    g.take_control(1);
    assert_eq!(marks(&g), [None, bound, foe, None]);
    assert_eq!(g.sworn_to(2), Some(Person::Christof));
    let mut b = wound(0, 2);
    b.killed = true;
    Knot.settled(&mut g, &h, &b);
    assert_eq!(g.sworn_to(2), None);
    assert_eq!(g.deeds(Item::Knot), 1);
    assert_eq!(marks(&g), [const { None }; 4]);
}

#[test]
fn the_finger_raises_only_its_first_mark_and_dismisses_it_afterwards() {
    for falls in [2, 3] {
        let (mut g, h) = bearer(Item::Finger);
        assert_eq!(mark(&g, 2, "The Sire's Finger"), None);
        g.relic_round();
        assert!(logged(&g, "points at"));
        let marked = [2, 3].map(|i| mark(&g, i, "The Sire's Finger").is_some());
        assert_eq!(marked, [true, false]);
        let k = g.units[falls].key;
        let at = g.units[falls].at;
        g.campaign.level_mut().defeated.push(k);
        g.campaign.journey.record_corpse(k, at);
        g.first_to_fall(&h, k, true, at);
        assert_eq!(g.servants(Person::Serena), usize::from(falls == 2));
        assert_eq!(g.servants(Person::Christof), 0);
        assert_eq!(g.deeds(Item::Finger), u8::from(falls == 2));
        g.rest_marked(&h);
        assert!(!g.campaign.journey.remains(k).unwrap().raised);
        assert_eq!(g.servants(Person::Serena), 0);
    }
}

#[test]
fn a_fifth_servant_cannot_be_borrowed() {
    let (mut g, h) = bearer(Item::Finger);
    let at = g.hero().at;
    for key in [359, 367, 369, 376, 377] {
        g.campaign.journey.record_corpse(key, at);
        assert_eq!(g.raise_marked(&h, key), key != 377);
    }
}

#[test]
fn trading_blows_reverses_the_order_once_the_hand_has_grown() {
    for grown in [false, true] {
        let (mut g, h) = fight(&[GUARD, GUARD]);
        don(&mut g, &h, 1, Item::Conrad);
        g.take_control(1);
        g.order = vec![2, 0, 1, 3];
        g.phase = Phase::Enemy;
        g.timer = 0;
        if grown {
            g.campaign.growth(Item::Conrad).deeds = 3;
        }
        let _watch = probe(Script {
            strike: Some(|_, _, s| (s.connected, s.lost, s.counter) = (true, 1, false)),
            ..Default::default()
        });
        g.enemy_attack(&h);
        assert!(g.trade_prompt().is_some(), "{}", g.note);
        reloaded(&mut g);
        assert!(g.trade_prompt().is_some());
        g.enemy_swing(&h);
        let first = if grown { 0 } else { 2 };
        let mut both = vec![];
        for _ in 0..40 {
            if let Some(b) = &g.pending {
                assert_eq!(b.defense, Defense::None);
                if both.last() != Some(&b.who) {
                    both.push(b.who);
                }
            }
            if !g.trading_blows() {
                break;
            }
            choice::tests::step(&mut g, &h);
        }
        assert_eq!(both, [first, 2 - first]);
        assert!(g.units[2].acted && !g.trading_blows());
        assert_eq!(g.deeds(Item::Conrad), if grown { 3 } else { 1 });
    }
}

#[test]
fn the_hand_never_turns_a_shot_hold_or_stun_into_a_trade() {
    let (mut g, h) = bearer(Item::Conrad);
    for k in [Attack::Shot, Attack::Throw, Attack::Hold, Attack::Clinch] {
        assert!(!g.offer_trade(&h, 2, k));
    }
    g.units[0].condition.dazed = g.round;
    assert!(!g.offer_trade(&h, 2, Attack::Strike));
}

#[test]
fn the_jacket_exposes_the_nearer_ally_until_pink_acts() {
    let (mut g, h) = bearer(Item::Jacket);
    g.units[1].at = [0.; 3];
    g.units[2].at = [0., -2. * METRE, 0.];
    let title = "Pink's Jacket";
    let guard = Defense::Dodge(0);
    let dodge = |g: &Gate| g.defending(2, 1, guard).defense_pool(guard);
    let free = dodge(&g);
    assert_eq!(mark(&g, 1, title), None);
    Jacket.rolled(&mut g, 2, Attack::Shot, true);
    assert!(g.jacket_penalty(1));
    let told = "One defense die fewer until Pink acts".to_string();
    assert_eq!(mark(&g, 1, title), Some((told, Lasts::Unsaid)));
    assert_eq!(dodge(&g) + 1, free);
    Jacket.begins(&mut g, 0);
    assert!(!g.jacket_penalty(1));
    assert_eq!((mark(&g, 1, title), dodge(&g)), (None, free));
    g.campaign.growth(Item::Jacket).deeds = 3;
    assert_eq!(g.jacket_guard(2, 0), Some(1));
    Jacket.settled(&mut g, &h, &wound(2, 1));
}

#[test]
fn the_pelt_preserves_a_walk_and_rewards_breaking_contact() {
    let (mut g, h) = bearer(Item::Pelt);
    g.campaign.bag.sheathed = true;
    g.refit(&h, HERO);
    g.remaining = 0.;
    Pelt.rolled(&mut g, 2, Attack::Bite, true);
    Pelt.settled(&mut g, &h, &wound(0, 2));
    g.units[HERO].acted = true;
    assert!(g.walks_on());
    assert_eq!(g.remaining, 4. * METRE);
    g.units[HERO].at = [-4. * METRE, 0., 0.];
    let title = "The Grey Pelt";
    assert_eq!(mark(&g, 2, title), None, "the turn is not over");
    let walked = g.units[HERO].condition.relics.heirs.pelt.clone();
    Pelt.turn_over(&mut g, HERO, Turn::Regular);
    assert_eq!(g.deeds(Item::Pelt), 1);
    assert_eq!(mark(&g, 2, title), None, "the pelt has yet to learn this");
    // Once it has, Erik may come back for that foe with two more dice.
    let growth = g.campaign.growth(Item::Pelt);
    growth.deeds = Item::Pelt.story().unwrap().needs;
    g.units[HERO].condition.relics.heirs.pelt = walked;
    Pelt.turn_over(&mut g, HERO, Turn::Regular);
    let name = g.units[HERO].name();
    let told = format!("{name} has 2 more attack dice on the next attack against it");
    assert_eq!(mark(&g, 2, title), Some((told, Lasts::Unsaid)));
    assert_eq!(mark(&g, 3, title), None);
}

#[test]
fn the_bracelet_answers_an_ally_and_the_hood_needs_company() {
    let (mut g, h) = bearer(Item::Bracelet);
    Bracelet.settled(&mut g, &h, &wound(1, 2));
    assert!(
        g.rules
            .queue
            .iter()
            .any(|a| a.relic == Some(Item::Bracelet))
    );
    let (mut g, _) = bearer(Item::Hood);
    Hood.round(&mut g);
    assert!(g.hooded(0));
    let (mut g, _) = bearer(Item::Hood);
    g.units[1].f.wounds = g.units[1].f.health();
    Hood.round(&mut g);
    assert!(!g.hooded(0));
}

#[test]
fn growth_belongs_to_one_heirloom_and_stops_at_its_last_deed() {
    let mut c = Campaign::default();
    let item = Item::Knot;
    assert!(valid(&c.heirlooms));
    c.growth(item).deeds = item.story().unwrap().needs;
    assert!(valid(&c.heirlooms) && c.grown(item));
    c.heirlooms.push(c.heirlooms[0]);
    assert!(!valid(&c.heirlooms));
    c.heirlooms.pop();
    c.growth(item).deeds += 1;
    assert!(!valid(&c.heirlooms));
    c.heirlooms.clear();
    c.growth(Item::Arrow);
    assert!(!valid(&c.heirlooms));
}
