//! The five bargains in play: what they give, what they take, and every way a
//! fight can come between the two.
use super::*;
use crate::gate::badges::tests::{mark, number};
use District::*;
use relics::tests::{Script, fight, logged, probe};
use resume::tests::reloaded;
use series::Series;
use tactics::{Effect, Grip};

const SWORD: Kind = Kind::Resident(Resident::BoneSword);
const DEAD: [Kind; 2] = [SWORD, Kind::Resident(Resident::Corpse)];

impl Bargain {
    /// A copy with this bargain, as the game finds them.
    pub(in crate::gate) fn piece(self) -> Piece {
        self.copies(0)
    }
    /// No two copies are the same.
    fn copies(self, n: usize) -> Piece {
        let (slot, region) = match self {
            Bargain::Moneylender => (Slot::Body, Vienna),
            Bargain::Candle => (Slot::Body, London),
            Bargain::Muzzle => (Slot::Head, Vienna),
            Bargain::Judas => (Slot::Feet, Prague),
            Bargain::Sworn => (Slot::Body, Prague),
        };
        (1..400_000)
            .map(|k| {
                let roll = mix(k ^ 0x51_7e);
                Piece::roll(region.equipment(roll), region, roll)
            })
            .filter(|p| p.bargain() == Some(self) && p.item.slot() == Some(slot))
            .nth(n)
            .unwrap()
    }
}
/// Puts it on, in the middle of whatever is going on.
fn don(g: &mut Gate, h: &Handle, i: usize, b: Bargain) -> Item {
    let p = b.copies(i);
    let bag = g.kit_bag_mut(i);
    bag.add(p.item, 1);
    bag.pieces.0.retain(|q| q.item != p.item);
    bag.pieces.0.push(p);
    assert!(bag.wear_piece(p.mark));
    g.refit(h, i);
    assert!(g.bargain(i, b));
    p.item
}
/// Takes everything with a bargain off, as somebody with time for it would.
fn strip(g: &mut Gate, h: &Handle, i: usize, item: Item) {
    let bag = g.kit_bag_mut(i);
    bag.pieces.0.retain(|q| q.item != item);
    g.refit(h, i);
    assert_eq!(g.bargains_on(i).count(), 0);
}
/// Everybody has acted, so the round comes to its end.
fn close(g: &mut Gate) {
    for u in &mut g.units {
        u.acted = true;
    }
    g.turn = g.order.len();
    g.rules.effects.clear();
    g.phase = Phase::Player;
    g.end_turn();
}
/// Lets blows and their wounds run out, until somebody has to decide.
fn settle(g: &mut Gate, h: &Handle) {
    for _ in 0..60 {
        if !matches!(g.phase, Phase::Resolve) && g.pending.is_none() {
            return;
        }
        choice::tests::step(g, h);
    }
    panic!("the blow never ends, {:?}", g.phase);
}
/// The first round of the same fight.
fn first(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    g.round = 1;
    (g, h)
}
fn wound(g: &mut Gate, h: &Handle, to: usize, lost: u8) {
    let s = Strike {
        connected: true,
        damage_type: Damage::Lethal,
        lost,
        ..Default::default()
    };
    g.rules.effects.push(Effect {
        reeled: false,
        follow: false,
        who: 2,
        to,
        kind: Attack::Strike,
        s,
    });
    g.finish(h);
}
fn win(g: &mut Gate, h: &Handle) {
    for u in g.units.iter_mut().skip(2) {
        u.f.wounds = u.f.health();
    }
    g.finish(h);
    assert_eq!((g.phase, g.round), (Phase::Explore, 0));
}
/// The dice the bargains change for this attack, as the breakdown shows them.
fn rows(g: &Gate, kind: Attack, to: usize) -> Vec<(&'static str, i8)> {
    let f = g.attack_profile(kind, to);
    f.mods.relic.attack.into_iter().flatten().collect()
}
fn blood(g: &mut Gate, i: usize) -> &mut vitae::Vitae {
    match i {
        HERO => g.campaign.journey.vitae.as_mut().unwrap(),
        _ => g.campaign.party.others[i - 1].vitality.as_mut().unwrap(),
    }
}
/// Both powers and so much blood for this hero.
fn gifted(g: &mut Gate, h: &Handle, i: usize, pool: u8) {
    let v = blood(g, i);
    (v.potence, v.celerity, v.pool, v.instructed) = (1, 2, pool, true);
    g.refit(h, i);
}

// The Moneylender.

#[test]
fn he_pays_four_times_and_takes_it_back_after_the_fight() {
    let (mut g, h) = fight(&DEAD);
    don(&mut g, &h, 0, Bargain::Moneylender);
    gifted(&mut g, &h, 0, 0);
    let now = "Costs nothing now. 2 blood after the fight";
    for (n, p) in [Power::Potence, Power::Celerity, Power::Celerity]
        .into_iter()
        .enumerate()
    {
        assert_eq!(g.blood_reason(p), None, "even without blood");
        let tip = g.blood_tip(p);
        assert_eq!(tip[0], now);
        let left = format!("The Moneylender   /   {} of 4 left", 4 - n);
        assert!(tip.contains(&left), "{tip:?}");
        g.act(&h, Action::Blood(p));
        assert_eq!(g.pact(0).loans, n as u8 + 1);
        reloaded(&mut g);
        assert_eq!(number(&g, 0, "The Moneylender"), Some(n as u8 + 1));
    }
    let owed = format!("Potence and Celerity on credit. {DEBT} blood each are due after the fight");
    let told = mark(&g, 0, "The Moneylender");
    assert_eq!(told, Some((owed, Lasts::Fight)));
    assert_eq!(mark(&g, 1, "The Moneylender"), None);
    assert!(logged(&g, "The Moneylender pays. 2 blood after the fight"));
    assert!(!logged(&g, "-1 blood"));
    assert_eq!(g.hero().condition.powers.pending, 2);
    assert_eq!(blood(&mut g, 0).pool, 0);
    // A round later there is one time left, and after it blood costs blood.
    g.round_start();
    g.phase = Phase::Player;
    blood(&mut g, 0).pool = 9;
    g.turn = 0;
    g.order = vec![0, 1, 2, 3];
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!((g.pact(0).loans, blood(&mut g, 0).pool), (4, 9));
    let tip = g.blood_tip(Power::Celerity);
    assert!(tip[0].starts_with("1 blood"), "{tip:?}");
    assert!(tip.contains(&"The Moneylender   /   0 of 4 left".into()));
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!((g.pact(0).loans, blood(&mut g, 0).pool), (4, 8));
    assert!(logged(&g, "-1 blood"));
    win(&mut g, &h);
    assert_eq!(blood(&mut g, 0).pool, 0);
    assert!(logged(&g, "Paid after the fight: 8 blood."));
    assert!(g.units[0].condition.relics.empty());
}

#[test]
fn what_the_blood_cannot_pay_costs_wounds_but_never_the_last_level() {
    // Times, blood, wounds before; then blood, wounds and the line after.
    let cases = [
        (2, 9, 0, 5, 0, "4 blood."),
        (3, 5, 0, 0, 0, "5 blood."),
        (3, 2, 1, 0, 3, "2 blood and 2 wounds."),
        (3, 4, 1, 0, 2, "4 blood and 1 wound."),
        (4, 0, 4, 0, 6, "2 wounds."),
        (4, 0, 6, 0, 6, ""),
    ];
    for (loans, pool, wounds, after, hurt, line) in cases {
        let (mut g, h) = fight(&[SWORD]);
        blood(&mut g, 0).pool = pool;
        g.units[0].f.wounds = wounds;
        g.pact_mut(0).loans = loans;
        assert_eq!(g.units[0].f.health(), 7);
        win(&mut g, &h);
        assert_eq!((blood(&mut g, 0).pool, g.units[0].f.wounds), (after, hurt));
        assert!(g.units[0].alive());
        let said = match line {
            "" => "Nothing left to take after the fight.".into(),
            _ => format!("Paid after the fight: {line}"),
        };
        assert!(logged(&g, &said), "{said}");
    }
}

#[test]
fn everybody_owes_for_himself_even_after_the_piece_is_gone() {
    let (mut g, h) = fight(&[SWORD]);
    let item = don(&mut g, &h, 0, Bargain::Moneylender);
    gifted(&mut g, &h, 0, 5);
    gifted(&mut g, &h, 1, 5);
    g.act(&h, Action::Blood(Power::Celerity));
    strip(&mut g, &h, 0, item);
    assert!(!g.lent());
    assert!(g.blood_tip(Power::Celerity)[0].starts_with("1 blood"));
    // The next wearer starts with four of his own.
    don(&mut g, &h, 1, Bargain::Moneylender);
    g.take_control(1);
    assert_eq!(g.lender(), Some(4));
    g.act(&h, Action::Blood(Power::Celerity));
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!((g.pact(0).loans, g.pact(1).loans), (2, 1));
    // The last foe gives up or runs. The fight is over all the same.
    g.leave(&h, 2, nerve::Way::Yield);
    assert_eq!(g.round, 0);
    let mut pools = [0, 1].map(|i| (g.units[i].person, blood(&mut g, i).pool));
    pools.sort_by_key(|&(p, _)| p != Some(Person::Christof));
    assert_eq!(pools.map(|(_, n)| n), [3, 1]);
}

#[test]
fn a_mortal_gets_nothing_from_him_and_a_lost_fight_settles_nothing() {
    let (mut g, h) = fight(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Moneylender);
    g.campaign.journey.vitae = None;
    assert!(!g.lent() && g.lender().is_none());
    assert!(!g.blood_tip(Power::Potence)[0].contains("nothing"));
    win(&mut g, &h);
    assert!(!logged(&g, "after the fight"));

    let (mut g, h) = fight(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Moneylender);
    gifted(&mut g, &h, 0, 5);
    g.act(&h, Action::Blood(Power::Celerity));
    wound(&mut g, &h, 1, 20);
    g.finish(&h);
    assert_eq!(g.phase, Phase::Defeat);
    assert_eq!(blood(&mut g, 0).pool, 5);
    assert!(!logged(&g, "Paid after"));
}

// Both Ends of the Candle.

const NONE_IN_TWO: &str = "Both Ends of the Candle: no defence in round 2.";

#[test]
fn a_second_turn_in_round_one_and_none_in_round_two() {
    let (mut g, h) = first(&DEAD);
    don(&mut g, &h, 0, Bargain::Candle);
    let plain = g.attack_profile(Attack::Strike, 2);
    g.guard = Defense::Dodge(1);
    g.rules.guard_step = 2;
    g.rules.first = 1;
    close(&mut g);
    assert!(g.second_turn(HERO) && g.phase == Phase::Player && g.round == 1);
    assert_eq!(g.guard, Defense::None);
    assert!(g.note.contains("Second turn"), "{}", g.note);
    assert!(logged(&g, "A second turn. None in round 2."));
    let f = g.attack_profile(Attack::Strike, 2);
    let pool = |f: Fighter| f.attack_pool(Attack::Strike);
    assert_eq!((pool(f), f.mods.step), (pool(plain), plain.mods.step));
    assert!(g.possible(Attack::Strike, 2) && g.remaining > 0.);
    // Nobody is left to strike at him before the round ends.
    assert!(!g.can_guard(Defense::Dodge(0), 0));
    reloaded(&mut g);
    assert!(g.second_turn(HERO));
    // A turn is a turn, so the muzzle counts it.
    (g.pact_mut(HERO).bitten, g.pact_mut(HERO).left) = (1, 2);
    let who = g.hero().person;
    g.relic_pass();
    g.end_turn();
    assert_eq!(g.round, 2);
    let i = (0..2).find(|&i| g.units[i].person == who).unwrap();
    assert_eq!(g.pact(i).left, 1);
    (g.pact_mut(i).bitten, g.pact_mut(i).left, g.pact_mut(i).last) = (0, 0, 0);
    let i = (0..2).find(|&i| g.burnt_out(i)).unwrap();
    assert!(g.units[i].acted && !g.units[1 - i].acted);
    assert_eq!(g.no_defence(i), Some(NONE_IN_TWO));
    assert!(g.profile(i).mods.relic.no_dodge && !g.profile(1 - i).mods.relic.no_dodge);
    assert!(logged(&g, "No turn and no defence in this round."));
    assert!(logged(&g, " no turn"), "the line of the round says it");
    close(&mut g);
    assert!(g.round == 3 && !(0..2).any(|i| g.burnt_out(i) || g.units[i].acted));
}

/// Next to the portrait the price is announced in the second turn already.
#[test]
fn the_mark_of_the_candle_tells_which_round_it_costs() {
    let title = "Both Ends of the Candle";
    let (mut g, h) = first(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Candle);
    let who = g.units[0].person;
    let told = |g: &Gate| {
        let i = (0..2).find(|&i| g.units[i].person == who).unwrap();
        assert_eq!(mark(g, 1 - i, title), None);
        mark(g, i, title)
    };
    let price = |l| Some(("No turn and no defense".to_string(), l));
    assert_eq!(told(&g), None);
    close(&mut g);
    assert!(g.second_turn(HERO));
    assert_eq!(told(&g), price(Lasts::Next));
    close(&mut g);
    assert_eq!((g.round, told(&g)), (2, price(Lasts::Rounds(1))));
    close(&mut g);
    assert_eq!((g.round, told(&g)), (3, None));
}

#[test]
fn round_two_passes_by_itself_when_nobody_can_act() {
    let (mut g, h) = first(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Candle);
    close(&mut g);
    let (hits, wounds) = (g.units[2].f, [g.units[0].f, g.units[1].f]);
    g.units[1].condition.dazed = 2;
    g.end_turn();
    let mut seen = false;
    for _ in 0..400 {
        if g.round == 3 {
            break;
        }
        seen |= g.phase == Phase::Enemy;
        assert!(g.phase != Phase::Player, "nobody has a turn in round 2");
        // Only the foe acts, and nobody asks for a defence.
        assert!(g.phase != Phase::React || !g.units[HERO].acted);
        choice::tests::step(&mut g, &h);
        g.units[0].f = wounds[0];
        g.units[1].f = wounds[1];
        g.units[2].f = hits;
    }
    assert!(seen && g.round == 3, "{:?}", g.phase);
}

#[test]
fn a_candle_waits_for_nobody_who_cannot_use_it() {
    let lit = |change: fn(&mut Gate)| {
        let (mut g, h) = first(&[SWORD]);
        don(&mut g, &h, 0, Bargain::Candle);
        change(&mut g);
        close(&mut g);
        let owed = (0..2).any(|i| g.pact(i).candle > 0);
        assert_eq!(owed, g.round == 1, "no turn, no price");
        (owed, logged(&g, "Nothing is owed for it."))
    };
    assert_eq!(lit(|_| ()), (true, false));
    assert_eq!(lit(|g| g.units[0].condition.prone = true), (true, false));
    assert_eq!(lit(|g| g.units[0].condition.blinded = 2), (true, false));
    assert_eq!(lit(|g| g.units[0].condition.dazed = 1), (false, true));
    assert_eq!(lit(|g| g.units[0].condition.dazed = 2), (false, true));
    let held = |g: &mut Gate| {
        g.rules.grip = Some(Grip {
            foe: 2,
            clinch: false,
            holder: 2,
        })
    };
    assert_eq!(lit(held), (false, true));
    assert_eq!(lit(|g| g.units[0].wild_mut().wolf = true), (false, false));
    // Later rounds have no use for it either.
    assert_eq!(lit(|g| g.round = 2), (false, false));
    let (mut g, h) = first(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Candle);
    g.units[2].f.wounds = g.units[2].f.health();
    assert!(!g.light_candle() && g.pact(0).candle == 0);
}

#[test]
fn one_candle_burns_in_a_fight_and_the_first_in_line_has_it() {
    let (mut g, h) = first(&DEAD);
    don(&mut g, &h, 0, Bargain::Candle);
    don(&mut g, &h, 1, Bargain::Candle);
    close(&mut g);
    assert_eq!((g.pact(0).candle, g.pact(1).candle), (1, 0));
    // Speed bought now comes after this turn, then the round is over.
    gifted(&mut g, &h, 0, 5);
    g.act(&h, Action::Blood(Power::Celerity));
    g.end_turn();
    assert!(g.round == 1 && g.late_action() && !g.second_turn(HERO));
    reloaded(&mut g);
    g.end_turn();
    assert_eq!(g.round, 2);
    // The first cannot use it, so the second does. He is a companion.
    let (mut g, h) = first(&DEAD);
    don(&mut g, &h, 0, Bargain::Candle);
    don(&mut g, &h, 1, Bargain::Candle);
    g.units[0].condition.dazed = 1;
    let wilhem = g.units[1].person;
    close(&mut g);
    assert!(g.second_turn(HERO) && g.hero().person == wilhem);
    reloaded(&mut g);
}

#[test]
fn a_foe_that_joins_late_makes_a_guard_worth_it() {
    let (mut g, h) = first(&[SWORD, SWORD]);
    don(&mut g, &h, 0, Bargain::Candle);
    close(&mut g);
    let dodge = Plan::Guard(Defense::Dodge(0));
    assert_eq!(
        g.relic_refusal(dodge, None),
        Some("Both Ends of the Candle: nobody attacks after this turn.")
    );
    g.units[3].acted = false;
    assert_eq!(g.relic_refusal(dodge, None), None);
    assert!(g.can_guard(Defense::Dodge(0), 0));
}

// The Red Muzzle.

#[test]
fn the_first_wound_sets_the_wearer_off_for_two_turns() {
    let (mut g, h) = fight(&DEAD);
    let item = don(&mut g, &h, 0, Bargain::Muzzle);
    let dodge = Plan::Guard(Defense::Dodge(0));
    assert_eq!(
        g.relic_words(dodge, None),
        ["The Red Muzzle: your first wound ends this defence."]
    );
    g.guard = Defense::Dodge(0);
    g.rules.guards.push_back((Defense::Dodge(0), 2));
    g.units[HERO].acted = true;
    g.turn = 2;
    wound(&mut g, &h, 0, 3);
    let line = "The first wound. 2 more attack dice and no defence for 2 turns. \
        The planned defence is gone.";
    assert!(logged(&g, line));
    assert!(g.guard == Defense::None && g.rules.guards.is_empty());
    assert_eq!(rows(&g, Attack::Strike, 2), [("The Red Muzzle", 2)]);
    assert!(g.profile(0).mods.ignore_pain && g.profile(0).wounds == 3);
    g.units[HERO].acted = false;
    (g.turn, g.phase, g.timer) = (0, Phase::Player, 0);
    for left in [2, 1] {
        let why = match left {
            2 => "The Red Muzzle: no defence for 2 turns.",
            _ => "The Red Muzzle: no defence for 1 turn.",
        };
        assert_eq!(g.relic_refusal(dodge, None), Some(why));
        for d in [Defense::Dodge(0), Defense::Parry(0), Defense::Block(0)] {
            assert_eq!(g.profile(0).defense_pool(d), 0);
            assert!(!g.can_guard(d, 0));
        }
        assert_eq!(
            g.relic_refusal(Plan::Pain, None),
            Some("The Red Muzzle: wounds cost no dice now.")
        );
        reloaded(&mut g);
        // An extra swing is no turn of its own.
        g.relic_turn_over(0, Turn::Late);
        g.relic_turn_over(0, Turn::Extra);
        assert_eq!(g.pact(0).left, left);
        g.relic_turn_over(0, Turn::Regular);
        assert!(g.numb(0), "the dice stay for what was queued in this turn");
        if left == 2 {
            g.round_start();
            assert!(!logged(&g, "The rage is over."));
            (g.turn, g.order, g.phase) = (0, vec![0, 1, 2, 3], Phase::Player);
        }
    }
    assert_eq!(
        g.no_defence(0),
        Some("The Red Muzzle: no defence before the next round.")
    );
    g.round_start();
    assert!(logged(&g, "The rage is over."));
    assert!(g.no_defence(0).is_none() && !g.numb(0));
    assert!(!g.profile(0).mods.ignore_pain);
    // The second wound is only a wound.
    wound(&mut g, &h, 0, 1);
    assert!(g.no_defence(0).is_none());
    strip(&mut g, &h, 0, item);
}

/// The rounds on the mark are the rounds in which no defence is possible,
/// whether the wound comes before the hero's turn, in it or after it.
#[test]
fn the_mark_of_the_muzzle_counts_the_rounds_without_a_defence() {
    let title = "The Red Muzzle";
    let told = |g: &Gate| match mark(g, 0, title) {
        Some((_, Lasts::Rounds(n))) => n,
        None => 0,
        other => panic!("{other:?}"),
    };
    for (turn, acted, rounds) in [(2, false, 2), (0, false, 3), (2, true, 3)] {
        let (mut g, h) = fight(&DEAD);
        don(&mut g, &h, 0, Bargain::Muzzle);
        assert_eq!(told(&g), 0);
        g.units[0].acted = acted;
        g.turn = turn;
        g.set_off(0, 1);
        for left in (1..=rounds).rev() {
            assert_eq!(told(&g), left, "turn {turn}, acted {acted}");
            assert!(g.no_defence(0).is_some());
            if !g.units[0].acted {
                g.relic_turn_over(0, Turn::Regular);
                g.units[0].acted = true;
                assert_eq!(told(&g), left, "still the same round");
            }
            // A save needs the hero's own turn.
            g.turn = g.order.iter().position(|&i| i == HERO).unwrap();
            reloaded(&mut g);
            g.round_start();
        }
        assert_eq!(told(&g), 0);
        assert!(g.no_defence(0).is_none());
    }
}

#[test]
fn a_wound_in_the_own_turn_does_not_use_it_up() {
    let (mut g, h) = fight(&DEAD);
    don(&mut g, &h, 0, Bargain::Muzzle);
    g.set_off(0, 0);
    assert_eq!(*g.pact(0), Memory::default());
    g.set_off(0, 1);
    assert!(g.pact(0).fresh);
    reloaded(&mut g);
    g.relic_turn_over(0, Turn::Regular);
    assert!(g.pact(0).left == 2 && !g.pact(0).fresh);
    // Fire counts like steel.
    let (mut g, h) = fight(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Muzzle);
    g.queue_burn(2, 0, 2);
    g.finish(&h);
    assert!(g.units[0].f.wounds > 0 && g.pact(0).left == 2);
}

#[test]
fn a_companion_loses_his_guard_and_the_price_outlasts_the_piece() {
    let (mut g, h) = fight(&DEAD);
    let item = don(&mut g, &h, 1, Bargain::Muzzle);
    g.turns[0].guard = Defense::Dodge(0);
    g.guard = Defense::Dodge(0);
    wound(&mut g, &h, 1, 1);
    assert_eq!(g.turns[0].guard, Defense::None);
    assert_eq!(g.guard, Defense::Dodge(0), "the other guard stays");
    g.guard = Defense::None;
    g.take_control(1);
    assert!(g.numb(0) && !g.numb(1));
    let dice = "2 more attack dice and no wound penalties. No defense";
    let told = |g: &Gate| mark(g, 0, "The Red Muzzle").unwrap().0;
    assert_eq!(told(&g), dice);
    strip(&mut g, &h, 0, item);
    assert_eq!(told(&g), "No defense");
    assert!(!g.numb(0) && rows(&g, Attack::Strike, 2).is_empty());
    assert_eq!(
        g.relic_refusal(Plan::Guard(Defense::Dodge(0)), None),
        Some("The Red Muzzle: no defence for 2 turns.")
    );
    // Whoever puts it on now has a first wound of his own ahead.
    don(&mut g, &h, 1, Bargain::Muzzle);
    assert!(g.may_snap(1));
}

// Judas Hand.

#[test]
fn judas_strikes_from_behind_and_never_blocks() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    let item = don(&mut g, &h, 0, Bargain::Judas);
    assert!(rows(&g, Attack::Strike, 2).is_empty());
    g.units[2].condition.facing = [1., 0.];
    assert_eq!(g.open_side(0, 2), 2);
    assert_eq!(rows(&g, Attack::Strike, 2), [("Judas Hand", 2)]);
    assert!(rows(&g, Attack::Strike, 3).is_empty());
    g.kit_bag_mut(0).add(Item::Shield, 1);
    g.kit_bag_mut(0).equip(Item::Shield);
    g.refit(&h, 0);
    let never = "Judas Hand: you cannot Block or Parry.";
    let all = |d| Series([Some(Step::Guard(d)), Some(Step::Guard(d)), None, None]);
    for taken_off in [false, true] {
        for d in [Defense::Parry(0), Defense::Block(0)] {
            assert!(!g.can_guard(d, 0));
            assert_eq!(g.profile(0).defense_pool(d), 0);
            for p in [
                Plan::Guard(d),
                Plan::Pair(d, Attack::Strike),
                Plan::Series(all(d)),
            ] {
                assert_eq!(g.relic_refusal(p, None), Some(never));
            }
        }
        assert!(g.can_guard(Defense::Dodge(0), 0));
        if !taken_off {
            strip(&mut g, &h, 0, item);
            assert!(rows(&g, Attack::Strike, 2).is_empty());
        }
    }
    win(&mut g, &h);
    assert!(!g.bargain_counts(0, Bargain::Judas));
}

// Sworn Enemy.

#[test]
fn the_first_foe_attacked_is_sworn_until_it_is_gone() {
    let (mut g, h) = fight(&DEAD);
    let item = don(&mut g, &h, 0, Bargain::Sworn);
    let single = Plan::Single(Attack::Strike);
    assert_eq!(
        g.relic_words(single, Some(2)),
        ["Sworn Enemy: then 2 more dice against it, 2 fewer against others."]
    );
    assert!(rows(&g, Attack::Strike, 2).is_empty(), "nobody yet");
    let hits = g.units[2].f;
    // It holds for a miss as well.
    let _miss = probe(Script {
        strike: Some(|_, _, s| s.lost = 0),
        ..Default::default()
    });
    g.attack(&h, Attack::Strike);
    settle(&mut g, &h);
    g.units[2].f = hits;
    let i = (0..2).find(|&i| g.pact(i).sworn.is_some()).unwrap();
    if i != 0 {
        g.take_control(i);
    }
    assert_eq!(g.sworn(0), Some(2));
    assert!(logged(
        &g,
        "is sworn. 2 more dice against it, 2 fewer against others."
    ));
    let (own, others) = ([("Sworn Enemy", 2)], [("Sworn Enemy", -2)]);
    assert_eq!(rows(&g, Attack::Strike, 2), own);
    assert_eq!(rows(&g, Attack::Strike, 3), others);
    assert_eq!(rows(&g, Attack::Crush, 3), []);
    // Both sides of the oath have a mark. Each names the other one.
    let marks = |g: &Gate| [0, 1, 2, 3].map(|i| mark(g, i, "Sworn Enemy").map(|m| m.0));
    let hero = g.units[0].name().to_string();
    let gain = |foe: &str| format!("2 more attack dice against {foe}, 2 fewer against others");
    let on_foe = Some(format!("{hero} has 2 more attack dice against it"));
    let first = g.log_name(2);
    assert_eq!(marks(&g), [Some(gain(&first)), None, on_foe, None]);
    assert!(g.relic_words(single, Some(3)).is_empty());
    assert!(!g.bargain_counts(1, Bargain::Sworn));
    // Striking somebody else changes nothing, and neither does a fall it gets
    // up from.
    g.swear(0, 3);
    assert_eq!(g.sworn(0), Some(2));
    // It leaves. The next one is sworn, and the first one is forgotten.
    g.units[2].engaged = false;
    assert_eq!(g.sworn(0), None);
    assert!(rows(&g, Attack::Strike, 3).is_empty());
    g.swear(0, 3);
    assert_eq!(rows(&g, Attack::Strike, 3), own);
    g.units[2].engaged = true;
    assert_eq!(rows(&g, Attack::Strike, 2), others);
    // Off with it: the price stays, the gift goes.
    strip(&mut g, &h, 0, item);
    assert_eq!(rows(&g, Attack::Strike, 2), others);
    assert_eq!(rows(&g, Attack::Strike, 3), []);
    let price = format!("2 fewer attack dice against anyone but {}", g.log_name(3));
    assert_eq!(marks(&g), [Some(price), None, None, None]);
    win(&mut g, &h);
    assert!(g.sworn(0).is_none() && g.pact(0).sworn.is_none());
}

#[test]
fn an_oath_is_kept_in_a_save() {
    let (mut g, h) = fight(&DEAD);
    don(&mut g, &h, 0, Bargain::Sworn);
    g.swear(0, 3);
    reloaded(&mut g);
    assert_eq!(g.sworn(0), Some(3));
    assert_eq!(rows(&g, Attack::Strike, 2), [("Sworn Enemy", -2)]);
}

#[test]
fn a_foe_that_costs_the_last_die_is_refused_with_the_reason() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    don(&mut g, &h, 0, Bargain::Sworn);
    let pool = |g: &Gate| {
        g.attack_profile(Attack::Strike, 3)
            .attack_pool(Attack::Strike)
    };
    let all = pool(&g);
    g.units[0].f.mods.attack_penalty = 0;
    g.units[0].f.skill = 0;
    g.units[0].f.dex = 0;
    let few = pool(&g);
    assert!(few < all);
    g.swear(0, 2);
    g.units[0].f.dex = 2_u8.saturating_sub(few);
    let why = "Sworn Enemy: 2 fewer dice leave you none for this foe.";
    let told = g.relic_refusal(Plan::Single(Attack::Strike), Some(3));
    assert_eq!(told, (pool(&g) == 0).then_some(why));
    assert_eq!(g.possible(Attack::Strike, 3), pool(&g) > 0);
    assert_eq!(g.relic_refusal(Plan::Single(Attack::Strike), Some(2)), None);
}

#[test]
fn later_steps_of_a_plan_know_whom_the_first_one_swears() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    don(&mut g, &h, 0, Bargain::Sworn);
    // Arrows are what a plan can send at two foes. It takes dice for three.
    (g.units[0].f.dex, g.units[0].f.archery) = (9, 9);
    g.units[2].at = [6. * METRE, 0., 0.];
    g.units[3].at = [0., 6. * METRE, 0.];
    let shot = |to| Some(Step::Attack(Attack::Shot, Some(to)));
    let plan = Series([shot(2), shot(2), shot(3), None]);
    let pools = |g: &Gate| {
        let shown = g.series_preview(plan).unwrap();
        shown.into_iter().map(|(n, _)| n).collect::<Vec<_>>()
    };
    let open = pools(&g);
    g.swear(0, 2);
    let sworn = pools(&g);
    assert_eq!(sworn[0], open[0] + 2, "the first one rolls as usual");
    assert_eq!(sworn[1..], open[1..], "the others have the oath already");
    // Sworn to the other one, every step turns round.
    g.pact_mut(0).sworn = Some(g.units[3].key);
    let other = pools(&g);
    let turned = [sworn[0] - 4, sworn[1] - 4, sworn[2] + 4];
    assert_eq!(other, turned);
}

// Together.

#[test]
fn two_bargains_count_side_by_side_within_the_limit() {
    let (mut g, h) = fight(&[SWORD, SWORD]);
    for b in [Bargain::Judas, Bargain::Muzzle, Bargain::Sworn] {
        don(&mut g, &h, 0, b);
    }
    g.units[2].condition.facing = [1., 0.];
    g.units[3].condition.facing = [0.57, 0.82];
    g.set_off(0, 1);
    g.swear(0, 2);
    let (muzzle, judas) = (("The Red Muzzle", 2), ("Judas Hand", 2));
    // Four dice from gear are the most there is.
    assert_eq!(rows(&g, Attack::Strike, 2), [muzzle, judas]);
    assert_eq!(
        rows(&g, Attack::Strike, 3),
        [muzzle, judas, ("Sworn Enemy", -2)]
    );
    g.phase = Phase::Player;
    let why = g.relic_refusal(Plan::Guard(Defense::Parry(0)), None);
    assert_eq!(why, Some("The Red Muzzle: no defence for 2 turns."));
}

#[test]
fn a_price_is_never_the_line_that_does_not_fit() {
    let (mut g, h) = fight(&[SWORD]);
    don(&mut g, &h, 0, Bargain::Judas);
    let _watch = probe(Script {
        dice: Some(|_, _, d| {
            for (why, n) in [("One", 1), ("Two", 1), ("Three", 1), ("Price", -2)] {
                d.attack(why, n);
            }
        }),
        ..Default::default()
    });
    let f = g.attack_profile(Attack::Strike, 2);
    let bare = g.profile(0).mods;
    let shown: Vec<_> = f.mods.relic.attack.into_iter().flatten().collect();
    assert_eq!(shown, [("One", 1), ("Two", 1), ("Price", -2)]);
    assert!(f.mods.attack_penalty >= bare.attack_penalty + 2);
}

#[test]
fn nobody_without_a_bargain_notices_anything() {
    let (mut g, h) = first(&[SWORD]);
    gifted(&mut g, &h, 0, 5);
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!(blood(&mut g, 0).pool, 4);
    g.set_off(0, 2);
    g.swear(0, 2);
    assert!(!g.light_candle());
    assert!(g.no_defence(0).is_none());
    g.round_start();
    assert!((0..2).all(|i| *g.pact(i) == Memory::default()));
    win(&mut g, &h);
    assert_eq!(blood(&mut g, 0).pool, 4);
}

#[test]
fn the_cards_name_the_numbers_of_the_rules() {
    let card = |b: Bargain| {
        let c = b.card();
        [c.cue, c.result, c.rule, c.price].join(" ")
    };
    let says = |b: Bargain, text: String| {
        assert!(card(b).contains(&text), "{b:?} {text}");
    };
    says(Bargain::Moneylender, format!("up to {LOANS} times"));
    says(Bargain::Moneylender, format!("{DEBT} blood for each time"));
    says(Bargain::Moneylender, format!("every {PER_WOUND} blood"));
    says(Bargain::Candle, "with full dice".into());
    assert_eq!(CANDLE, 0);
    says(Bargain::Muzzle, format!("{MUZZLE} more attack dice"));
    says(Bargain::Muzzle, format!("next {RAGE} turns"));
    says(Bargain::Judas, format!("{JUDAS} more dice"));
    says(Bargain::Sworn, format!("{SWORN} more dice"));
    says(Bargain::Sworn, format!("{} fewer dice", -OTHERS));
}

/// Whole fights, played by chance. Nothing gets stuck, everything can be saved
/// at every decision, and nobody keeps anything after it.
#[test]
fn whole_fights_with_bargains_come_to_an_end_and_can_be_saved_anywhere() {
    use Bargain::*;
    let sets = [
        [vec![Candle, Muzzle], vec![Sworn, Muzzle, Judas]],
        [vec![Moneylender, Muzzle], vec![Candle, Judas]],
        [vec![Candle, Judas], vec![Moneylender, Muzzle]],
        [vec![Sworn, Judas], vec![Candle, Muzzle]],
    ];
    let mut ends = [0; 2];
    let (mut second, mut enraged, mut lent) = (0, 0, 0);
    for seed in 0..48_u64 {
        let (mut g, h) = first(&DEAD);
        g.rng = mix(seed + 1).max(1);
        for (i, set) in sets[seed as usize % 4].iter().enumerate() {
            gifted(&mut g, &h, i, 3);
            for &b in set {
                don(&mut g, &h, i, b);
            }
        }
        let mut steps = 0_u64;
        while !matches!(g.phase, Phase::Explore | Phase::Defeat) {
            steps += 1;
            assert!(steps < 3000, "seed {seed} hangs in {:?}", g.phase);
            if !matches!(g.phase, Phase::Player | Phase::React) || !g.ready() {
                choice::tests::step(&mut g, &h);
                continue;
            }
            if steps.is_multiple_of(7) {
                reloaded(&mut g);
            }
            assert!(resume::tests::holds(&g.turn_snapshot().unwrap()));
            second = second.max(u32::from(g.second_turn(HERO)));
            enraged += u32::from(g.numb(HERO));
            let roll = mix(seed << 20 | steps);
            let dodge = Defense::Dodge(0);
            if g.phase == Phase::React {
                if roll.is_multiple_of(2) && g.can_guard(dodge, 0) {
                    g.declare(&h, Plan::Guard(dodge));
                } else {
                    g.enemy_swing(&h);
                }
                continue;
            }
            if roll.is_multiple_of(3) && g.lent() && g.blood_reason(Power::Celerity).is_none() {
                g.act(&h, Action::Blood(Power::Celerity));
                lent += 1;
                continue;
            }
            let foe = (2..4).find(|&i| g.possible(Attack::Strike, i));
            let armed = g.rules.extra.is_some();
            if let Some(foe) = foe.filter(|_| armed || !roll.is_multiple_of(5)) {
                g.target = Some(foe);
                g.attack(&h, Attack::Strike);
                if g.phase == Phase::Player && !g.hero().acted {
                    g.end_turn();
                }
            } else if g.can_plan(Plan::Guard(dodge)) {
                g.declare(&h, Plan::Guard(dodge));
            } else {
                g.relic_pass();
                g.end_turn();
            }
        }
        let won = g.phase == Phase::Explore;
        ends[usize::from(won)] += 1;
        if won {
            assert!((0..2).all(|i| g.pact(i).empty() && g.units[i].alive()));
            assert!(resume::tests::holds(&g.turn_snapshot().unwrap()));
        }
    }
    assert!(
        ends[1] > 0 && second > 0 && enraged > 0 && lent > 0,
        "{ends:?}"
    );
}

#[test]
fn a_record_that_no_fight_could_leave_is_refused() {
    let good = Memory {
        price: vec![Bargain::Judas, Bargain::Sworn],
        loans: 4,
        candle: 1,
        bitten: 2,
        left: 1,
        last: 3,
        fresh: false,
        sworn: Some(7),
    };
    assert!(good.valid(3, true) && !good.valid(3, false) && !good.valid(2, true));
    assert!(Memory::default().valid(3, false));
    let wrong: [fn(&mut Memory); 6] = [
        |m| m.price.push(Bargain::Judas),
        |m| m.loans = 11,
        |m| m.candle = 2,
        |m| m.bitten = 0,
        |m| m.last = 1,
        |m| m.left = 11,
    ];
    for (n, change) in wrong.into_iter().enumerate() {
        let mut m = good.clone();
        change(&mut m);
        assert!(!m.valid(3, true), "{n}");
    }
    let empty = serde_json::to_string(&Memory::default()).unwrap();
    assert_eq!(empty, "{}");
    let text = serde_json::to_string(&good).unwrap();
    assert_eq!(serde_json::from_str::<Memory>(&text).unwrap(), good);
}
