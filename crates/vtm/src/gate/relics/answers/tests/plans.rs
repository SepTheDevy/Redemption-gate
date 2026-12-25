//! What a plan promises with these rings, and what comes of it.
use super::*;

const DODGE: Defense = Defense::Dodge(0);
const PARRY: Defense = Defense::Parry(0);
const BARE: Kind = Kind::Szlachta;
const RIPOSTE: Plan = Plan::Pair(PARRY, Attack::Riposte);

/// Christof has to answer the first foe, with this ring or without one.
fn pressed(ring: Option<Item>, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = fight(foes);
    if let Some(ring) = ring {
        arm(&mut g, &h, 0, ring);
    }
    attacked(&mut g, &h);
    wants(&mut g, Person::Christof);
    (g, h)
}
fn plan(steps: &[Step]) -> Series {
    Series(std::array::from_fn(|i| steps.get(i).copied()))
}
/// What the two lines of the short tooltip say.
fn tip(g: &Gate, a: Action) -> Vec<String> {
    let mut t = canvas::Tooltip {
        source: [0; 4],
        title: String::new(),
        lines: g.hint(a),
        badge: None,
        accent: canvas::SILVER,
        more: None,
        peek: None,
    };
    g.finish_tip(a, &mut t, false);
    assert!(t.lines.len() <= 2, "{:?}", t.lines);
    t.lines
}
/// The log tells how many dice each defense has rolled.
fn counted() -> Script {
    Script {
        settled: Some(|g, _, b| {
            let r = &b.s.defense;
            let n = r.dice.len() - usize::from(r.extra_dice);
            g.log(format!("guard with {n}"));
        }),
        ..script(rolled::<0, 1>)
    }
}
/// All of them, the first one first.
fn guards(g: &Gate) -> Vec<u8> {
    let said = g.history.iter().rev();
    said.filter_map(|x| x.split("guard with ").nth(1)?.parse().ok())
        .collect()
}

#[test]
fn several_foes_close_by_do_not_hinder_a_riposte() {
    let mut others = Vec::new();
    for ring in [Some(Item::Raven), None] {
        let (mut g, _h) = pressed(ring, &[BARE, BARE, BARE]);
        g.units[3].at = [20., 35., 0.];
        g.units[4].at = [20., -35., 0.];
        let costs = g.checked_series(RIPOSTE).map(|x| x.1[1].1);
        if ring.is_some() {
            assert_eq!(costs, Ok(9));
        } else {
            assert_eq!(costs, Err("A multiple action cannot reach difficulty 10."));
        }
        let other = g.checked_series(Plan::Pair(PARRY, Attack::Strike));
        others.push(other.map(|x| x.1[1].1));
    }
    // Any other second action minds them as ever.
    assert_eq!(others[0], others[1]);
}

#[test]
fn a_quick_plan_finds_a_foe_that_can_be_struck() {
    let (g, _h) = pressed(None, &[SWORD, BARE]);
    assert!(g.checked_series(RIPOSTE).is_err());

    let (mut g, h) = pressed(Some(Item::Raven), &[SWORD, BARE]);
    let (series, costs) = g.checked_series(RIPOSTE).unwrap();
    assert_eq!(series.0[1], Some(Step::Attack(Attack::Riposte, Some(3))));
    let name = g.log_name(3);
    let line = format!("Raven signet: Riposte goes to {name} or any other foe within reach.");
    assert_eq!(tip(&g, Action::Plan(RIPOSTE))[1], line);
    for u in [1, 3] {
        g.units[u].acted = true;
    }
    let _watch = probe(script(rolled::<0, 3>));
    g.declare(&h, RIPOSTE);
    run(&mut g, &h);
    let a = g.rules.extra.expect("the Riposte is due");
    assert_eq!(
        (a.attack, a.target, g.target),
        (Attack::Riposte, 3, Some(3))
    );
    let f = g.attack_profile(Attack::Riposte, 3);
    let live = (
        f.attack_pool(Attack::Riposte),
        Attack::Riposte.difficulty(f, g.profile(3)),
    );
    assert_eq!(live, costs[1], "what was promised");
    // The sword is too much, and that is what the refusal says.
    g.target = Some(2);
    g.attack(&h, Attack::Riposte);
    assert!(g.pending.is_none());
    assert_eq!(g.note, "The attack would reach difficulty 10.");
    g.target = Some(3);
    g.attack(&h, Attack::Riposte);
    assert_eq!(g.pending.as_ref().unwrap().to, 3);

    // Nobody else is there: refused as without the ring.
    let (g, _h) = pressed(Some(Item::Raven), &[SWORD]);
    assert!(g.checked_series(RIPOSTE).is_err());
}

#[test]
fn the_short_tooltip_has_room_for_the_rule() {
    let (g, _h) = pressed(Some(Item::Raven), &[BARE]);
    let line = "Raven signet: Riposte may strike any foe within reach. Being outnumbered does not hinder it.";
    assert_eq!(tip(&g, Action::Plan(RIPOSTE))[1], line);
    let (g, _h) = pressed(Some(Item::Wind), &[BARE]);
    let line = "Wind knot: dodge a close blow by 2 or more and you stand behind the attacker.";
    let dodge = Plan::Pair(DODGE, Attack::Strike);
    assert_eq!(tip(&g, Action::Plan(dodge))[1], line);
    let (g, _h) = pressed(None, &[BARE]);
    assert_eq!(tip(&g, Action::Plan(dodge)).len(), 1);

    let old = [
        "Move to the end of initiative this round.",
        "Available before you move or act.",
    ];
    let (mut g, h) = fight(&[BARE]);
    assert_eq!(tip(&g, Action::Delay), old);
    arm(&mut g, &h, 0, Item::Spear);
    let line = "Spear: strikes the first foe that comes within reach.";
    assert_eq!(tip(&g, Action::Delay), [old[0], line]);
    let (mut g, h) = fight(&[BARE]);
    archer(&mut g, &h, 0);
    let line = "Yew seal: shoots the first foe that comes within 10 m.";
    assert_eq!(tip(&g, Action::Delay), [old[0], line]);
    g.campaign.bag.sheathed = true;
    assert_eq!(tip(&g, Action::Delay), old);
}

#[test]
fn a_split_plan_keeps_the_dice_of_its_parries() {
    let three = plan(&[
        Step::Guard(PARRY),
        Step::Guard(PARRY),
        Step::Attack(Attack::Strike, None),
    ]);
    for (stands, driven) in [(true, false), (true, true), (false, false)] {
        let (mut g, h) = fight(&[BARE, BARE]);
        arm(&mut g, &h, 0, Item::Sentinel);
        g.units[3].at = [130., 58., 0.];
        g.order = vec![3, 0, 1, 2];
        if stands {
            g.note_stand(0);
        }
        attacked(&mut g, &h);
        wants(&mut g, Person::Christof);
        let first = g.defending(2, HERO, PARRY).defense_pool(PARRY);
        let costs = g.checked_series(Plan::Series(three)).unwrap().1;
        let words = g.relic_words(Plan::Series(three), Some(2));
        let line = "Sentinel band: each Parry in this plan loses no dice.";
        assert_eq!(words.iter().any(|x| x == line), stands);
        let promised = if stands {
            [first, first]
        } else {
            [first - 1, first - 2]
        };
        assert_eq!([costs[0].0, costs[1].0], promised);
        // The blow that follows them pays for its place as ever.
        let alone = g
            .attack_profile(Attack::Strike, 2)
            .attack_pool(Attack::Strike);
        assert_eq!(costs[2].0, alone - 3);

        let _watch = probe(counted());
        g.declare(&h, Plan::Series(three));
        until(&mut g, &h, |g| g.units[2].acted && g.pending.is_none());
        if driven {
            // Something moves him before the second one is due.
            let i = find(&g, Person::Christof);
            g.units[i].at[0] -= 30.;
        }
        until(&mut g, &h, |g| g.phase == Phase::Enemy && g.current() == 3);
        wants(&mut g, Person::Christof);
        until(&mut g, &h, |g| g.units[3].acted && g.pending.is_none());
        let second = if driven { first - 2 } else { promised[1] };
        assert_eq!(guards(&g), [promised[0], second], "{:#?}", g.history);
    }
}

#[test]
fn a_full_defense_against_four_foes_pays_from_the_fourth_on() {
    for (who, stands) in [
        (Person::Christof, true),
        (Person::Christof, false),
        (Person::Wilhem, true),
    ] {
        let (mut g, h) = fight(&[BARE; 4]);
        let i = find(&g, who);
        arm(&mut g, &h, i, Item::Sentinel);
        let y = g.units[i].at[1];
        for (foe, at) in [[40., 0.], [30., 58.], [30., -58.], [95., 30.]]
            .into_iter()
            .enumerate()
        {
            g.units[2 + foe].at = [at[0], at[1] + y, 0.];
        }
        g.units[1 - i].at = [-150., 200., 0.];
        if stands {
            g.note_stand(i);
        }
        g.order = vec![3, 4, 5, 0, 1, 2];
        wants(&mut g, who);
        let settle = |g: &mut Gate| {
            for u in &mut g.units[2..] {
                u.condition.settled = Some((g.round, Attack::Strike));
            }
        };
        settle(&mut g);
        attacked(&mut g, &h);
        wants(&mut g, who);
        let line = "Sentinel band: your second and third Parry lose no dice.";
        let words = g.relic_words(Plan::Guard(PARRY), Some(2));
        assert_eq!(words.iter().any(|x| x == line), stands);
        let lasts = "Later defenses lose one die each, from the fourth on.";
        let told = g.guard_glance(PARRY, true);
        assert_eq!(told.iter().any(|x| x == lasts), stands, "{told:?}");
        let costs = [0, 1, 2, 3].map(|n| {
            let d = Defense::Parry(n);
            g.defending(2, HERO, d).defense_pool(d)
        });
        let less = if stands { [0, 0, 0, 1] } else { [0, 1, 2, 3] };
        assert_eq!(costs, less.map(|n| costs[0] - n));
        let _watch = probe(counted());
        g.defend(&h, PARRY);
        for _ in 0..200 {
            if g.units[2..].iter().all(|u| u.acted) && g.pending.is_none() {
                break;
            }
            if g.phase == Phase::Enemy {
                wants(&mut g, who);
            }
            crate::gate::choice::tests::step(&mut g, &h);
        }
        assert_eq!(guards(&g), costs, "{:#?}", g.history);
    }
}

#[test]
fn a_parry_that_hits_back_unbalances_too() {
    let (mut g, h) = fight(&[BARE]);
    arm(&mut g, &h, 0, Item::Staff);
    let mut blow = Blow {
        who: 2,
        to: HERO,
        kind: Attack::Strike,
        s: Strike {
            connected: true,
            counter: true,
            defended_by: Some(PARRY),
            defense: Roll {
                successes: 3,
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
    Answers.settled(&mut g, &h, &blow);
    assert!(g.units[2].condition.stumble);
    // The blow of a hero never does that to anybody.
    (blow.who, blow.to) = (HERO, 2);
    g.units[HERO].condition.stumble = false;
    Answers.settled(&mut g, &h, &blow);
    assert!(!g.units[HERO].condition.stumble);
}

#[test]
fn the_notes_tell_the_trade_and_the_rule() {
    for (item, gain, cost, rule) in [
        (
            Item::Wind,
            "Dodge",
            "parry",
            "Dodge a close blow by 2 or more",
        ),
        (Item::Raven, "Riposte", "great blow", "any foe within reach"),
        (Item::Sentinel, "Parry", "bow", "second and third Parry"),
        (Item::Yew, "Bow", "armed melee", "Delay with a bow drawn"),
    ] {
        let (note, trade) = (item.note(), item.trade().unwrap());
        let dice = if trade.dice == 1 { "die" } else { "dice" };
        let start = format!("{gain} +{} {dice}, {cost} -1. ", trade.dice);
        assert!(note.starts_with(&start) && note.contains(rule), "{note}");
    }
    assert!(Item::Spear.note().contains("Delay: strike the first foe"));
    assert!(Item::Staff.note().contains("Parry by 2 or more"));
}

#[test]
fn the_planner_says_what_these_rings_change() {
    let riposte = plan(&[Step::Guard(PARRY), Step::Attack(Attack::Riposte, None)]);
    let wall = plan(&[Step::Guard(PARRY), Step::Guard(PARRY)]);
    let (mut g, _h) = pressed(Some(Item::Raven), &[BARE]);
    let line = "Riposte needs a clean defense. It may strike any foe within reach.";
    assert_eq!(g.series_note(riposte), Some(line));
    assert_eq!(g.series_note(wall), None);
    assert!(g.campaign.bag.equip(Item::Raven));
    assert_eq!(g.series_note(riposte), None);
    let (mut g, _h) = pressed(Some(Item::Sentinel), &[BARE]);
    assert_eq!(g.series_note(wall), None);
    g.note_stand(HERO);
    let line = "Full defense. From the fourth on each loses one more die.";
    assert_eq!(g.series_note(wall), Some(line));
}
