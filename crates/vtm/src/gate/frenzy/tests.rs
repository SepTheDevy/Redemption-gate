//! The Beast in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{hold, scene, step};
use crate::gate::pack::tests::{NEAR, field, logged};
use Resident::*;

fn beast(g: &Gate, i: usize) -> Beast {
    g.units[i].condition.beast
}
fn vitae(g: &mut Gate) -> &mut vitae::Vitae {
    g.campaign.journey.vitae.as_mut().unwrap()
}
/// Christof beside a guard, with these traits and blood for a test.
fn man(pool: u8) -> (Gate, Handle) {
    let (mut g, h) = scene(&[Kind::Resident(WatchBlade)]);
    vitae(&mut g).pool = pool;
    (g, h)
}
/// The Beast has the turn, and the player knows it.
pub(in crate::gate) fn loose(g: &mut Gate, spur: Spur, cause: usize) {
    g.units[HERO].condition.beast = Beast {
        pull: Some((spur, Some(cause))),
        rolled: g.round,
        since: g.round,
        shown: true,
        ..Default::default()
    };
}
/// Plays the turn out without holding anything back.
fn give_way(g: &mut Gate, h: &Handle) {
    for _ in 0..400 {
        if !g.give_in(h) {
            if g.phase == Phase::Player && g.current() == HERO && !g.hero().acted {
                return;
            }
            if g.walk.is_none() && g.pending.is_none() {
                return;
            }
            step(g, h);
        }
    }
    panic!("the turn never ends: {:?}", g.history.last());
}
/// The first dice that give a test this result.
fn rolled(make: impl Fn() -> Gate, wanted: impl Fn(&Gate) -> bool) -> Gate {
    for seed in 1..4_000 {
        let mut g = make();
        g.rng = seed;
        g.hold_beast();
        if wanted(&g) {
            return g;
        }
    }
    panic!("no such dice")
}

#[test]
fn the_dice_follow_the_virtues_and_the_clan() {
    let (mut g, _h) = man(5);
    let test = |g: &Gate, spur: Spur| {
        let (dice, difficulty, _) = g.restraint(HERO, spur).unwrap();
        (dice, difficulty)
    };
    // A Brujah has it harder against hunger and anger, not against fire.
    assert_eq!(test(&g, Spur::Sight), (3, 6));
    assert_eq!(test(&g, Spur::Wound), (3, 6));
    assert_eq!(test(&g, Spur::Taste), (3, 8));
    assert_eq!(test(&g, Spur::Flames), (4, 6));
    assert_eq!(test(&g, Spur::Burned), (4, 7));
    // Blood holds back Self-Control, never Courage.
    vitae(&mut g).pool = 1;
    assert_eq!(test(&g, Spur::Sight), (1, 6));
    assert_eq!(test(&g, Spur::Burned), (4, 7));
    let source = g.restraint(HERO, Spur::Sight).unwrap().2;
    assert_eq!(source, "Self-Control 3, 1 dice by blood pool");
    // Humanity holds back both.
    vitae(&mut g).humanity = 2;
    vitae(&mut g).pool = 9;
    assert_eq!(test(&g, Spur::Wound), (2, 6));
    assert_eq!(test(&g, Spur::Flames), (2, 6));
    // The other clans roll as the book has it.
    g.units[HERO].person = Some(Person::Serena);
    assert_eq!(test(&g, Spur::Wound), (2, 4));
    assert_eq!(test(&g, Spur::Taste), (2, 6));
}

#[test]
fn hunger_depends_on_blood_and_self_control() {
    let (mut g, _h) = man(4);
    assert!(!g.famished(HERO));
    vitae(&mut g).pool = 3;
    assert!(g.famished(HERO));
    vitae(&mut g).control = 5;
    assert!(!g.famished(HERO));
    vitae(&mut g).pool = 1;
    assert!(g.famished(HERO));
    assert!(!g.famished(1), "enemies have no such pool");
}

/// Two heroes and a foe with fire.
fn fire(kind: Resident) -> (Gate, Handle) {
    let (mut g, h) = field(NEAR, &[(kind, [300., 0., 0.])]);
    g.units[HERO].person = Some(Person::Christof);
    (g, h)
}

#[test]
fn only_an_enemys_fire_frightens_and_only_whom_it_is_meant_for() {
    for kind in [Incinerator, SerpentFire, VenFire] {
        let (mut g, h) = fire(kind);
        g.wake_beasts(&h, (2, 1), Attack::Jet, (Damage::Aggravated, 0));
        assert_eq!(beast(&g, 1).pull, Some((Spur::Flames, Some(2))));
        assert!(beast(&g, HERO).empty(), "{kind:?} did not aim at Christof");
        g.wake_beasts(&h, (2, HERO), Attack::Jet, (Damage::Aggravated, 1));
        assert_eq!(beast(&g, HERO).pull, Some((Spur::Burned, Some(2))));
        // The same foe with its claws is no fire.
        let (mut g, h) = fire(kind);
        g.wake_beasts(&h, (2, HERO), Attack::Strike, (Damage::Lethal, 1));
        assert!(beast(&g, HERO).empty());
    }
    // Neither is what a magus throws in the same way.
    let (mut g, h) = fire(Regent);
    g.wake_beasts(&h, (2, HERO), Attack::Jet, (Damage::Lethal, 1));
    assert!(beast(&g, HERO).empty());
}

#[test]
fn a_torch_and_the_lure_of_flames_leave_the_beast_asleep() {
    // Torches in every hand.
    let (mut g, h) = fire(Incinerator);
    for lit in [false, true] {
        g.campaign.bag.lit = lit;
        g.campaign.bag.add(Item::Torch, 1);
        g.hold_beast();
        assert!(beast(&g, HERO).empty() && beast(&g, 1).empty());
    }
    // A blow with one burns the foe and frightens nobody.
    g.wake_beasts(&h, (HERO, 2), Attack::Strike, (Damage::Aggravated, 1));
    assert!(beast(&g, HERO).empty() && beast(&g, 1).empty());

    // The Lure of Flames at its worst: an enemy throws it at Christof.
    let mut burned = 0;
    for seed in 1..40 {
        let (mut g, h) = fire(Regent);
        g.rng = seed;
        (g.turn, g.phase) = (2, Phase::Enemy);
        g.throw_flame(2, HERO, 3);
        for _ in 0..20 {
            if !g.pending_wounds() {
                break;
            }
            g.advance(&h, 10_000);
        }
        burned += u32::from(g.units[HERO].f.wounds > 0);
        assert!(beast(&g, HERO).empty() && beast(&g, 1).empty(), "{seed}");
    }
    assert!(burned > 10, "{burned} throws burned");
}

#[test]
fn a_success_buys_a_turn_and_five_master_the_urge() {
    let make = || {
        let (mut g, _h) = man(9);
        g.stir(HERO, Spur::Wound, Some(1));
        g
    };
    let g = rolled(make, |g| beast(g, HERO).gathered == 1);
    let b = beast(&g, HERO);
    assert_eq!((b.until, b.since), (g.round + 1, 0));
    assert!(!g.ridden(HERO));
    let g = rolled(make, |g| beast(g, HERO).gathered == 3);
    assert_eq!(beast(&g, HERO).until, g.round + 3);
    let (title, story, left) = g.beast_mark(HERO).unwrap();
    assert_eq!((title, left), (STIRS, 2));
    assert!(story.contains("3 of 5 successes"), "{story}");
    // A turn that is paid for needs no test, the one after it does.
    let mut g = g;
    let dice = g.rng;
    g.round += 2;
    g.hold_beast();
    assert_eq!(g.rng, dice);
    g.round += 1;
    g.hold_beast();
    assert_ne!(g.rng, dice);
    // The fifth success ends it, and the same urge sleeps for this fight.
    let nearly = || {
        let mut g = make();
        g.units[HERO].condition.beast.gathered = 4;
        g
    };
    let mut g = rolled(nearly, |g| beast(g, HERO).pull.is_none());
    assert_eq!(beast(&g, HERO).calm, Urge::Anger.bit());
    g.stir(HERO, Spur::Wound, Some(1));
    assert!(beast(&g, HERO).pull.is_none());
    g.stir(HERO, Spur::Burned, Some(1));
    assert_eq!(beast(&g, HERO).urge(), Some(Urge::Fear));
}

#[test]
fn no_success_gives_the_turn_away_and_a_botch_gives_away_the_fight() {
    let make = || {
        let (mut g, _h) = man(9);
        g.stir(HERO, Spur::Wound, Some(1));
        g
    };
    let lost = |g: &Gate| beast(g, HERO).since > 0;
    let mut g = rolled(make, |g| lost(g) && !beast(g, HERO).stuck);
    assert!(g.ridden(HERO) && g.beast_rides());
    assert_eq!(g.beast_title(HERO), "Frenzy");
    let text = g.regain(HERO);
    assert!(
        text.contains("Self-Control, 3 dice at difficulty 6"),
        "{text}"
    );
    // Not a second time in the same round, whatever the blood allows.
    let dice = g.rng;
    g.hold_beast();
    assert_eq!(g.rng, dice);
    // Any success of a later turn brings control back.
    let back = (1..200).any(|seed| {
        g.rng = seed;
        g.round += 1;
        g.hold_beast();
        !g.ridden(HERO)
    });
    assert!(back);

    let mut g = rolled(make, |g| beast(g, HERO).stuck);
    let dice = g.rng;
    g.round += 1;
    g.hold_beast();
    assert_eq!(g.rng, dice, "a botch asks for no more dice");
    assert!(g.ridden(HERO));
    assert!(g.regain(HERO).starts_with("A botch."));
    // The end of whoever woke it is the end of this rage.
    g.units[1].f.wounds = g.units[1].f.health();
    g.settle_beast(HERO);
    assert!(!g.ridden(HERO));
}

/// Everything the player owns and could be made to spend.
fn purse(g: &Gate) -> (u8, u8, inventory::Bag) {
    let c = &g.campaign;
    (c.willpower, c.vitae().unwrap().pool, c.bag.clone())
}

#[test]
fn the_beast_attacks_whoever_woke_it_and_spends_nothing() {
    for seed in 1..30 {
        let (mut g, h) = scene(&[Kind::Resident(WatchBlade); 3]);
        vitae(&mut g).pool = 9;
        g.rng = seed;
        // The third man did it, although another one stands closer.
        g.units[3].at = [90., 0., 0.];
        g.target = Some(1);
        loose(&mut g, Spur::Wound, 3);
        let before = purse(&g);
        assert_eq!(g.beast_plan(), format!("Attacks {}.", g.units[3].name()));
        assert!(g.give_in(&h), "the player lets it");
        g.advance(&h, 10_000);
        assert_eq!(g.target, Some(3));
        let blow = g.pending.as_ref().map(|p| (p.who, p.to, p.kind));
        if let Some((who, to, kind)) = blow {
            assert_eq!((who, to), (HERO, 3));
            assert!(matches!(
                kind,
                Attack::Strike | Attack::Punch | Attack::Kick
            ));
        } else {
            assert!(g.walk.is_some(), "it goes there first");
        }
        give_way(&mut g, &h);
        assert_eq!(purse(&g), before);
    }
}

#[test]
fn willpower_buys_one_turn_and_ends_the_frenzy_of_a_brujah() {
    // Any other clan: one turn, and the Beast stays loose.
    let (mut g, h) = man(9);
    g.units[HERO].person = Some(Person::Serena);
    loose(&mut g, Spur::Wound, 1);
    let will = g.campaign.willpower;
    assert!(g.beast_asks());
    assert_eq!(g.rein_words(), "One turn under control.");
    g.act(&h, Action::Plan(Plan::Will));
    assert_eq!(g.campaign.willpower, will - 1);
    assert!(!g.ridden(HERO) && !g.beast_rides());
    assert!(g.usable(Action::Attack(Attack::Strike)));
    g.round += 1;
    assert!(g.ridden(HERO), "it is still loose");

    // A Brujah: the point ends it, and this rage sleeps for the fight.
    let (mut g, h) = man(9);
    loose(&mut g, Spur::Wound, 1);
    assert_eq!(g.rein_words(), "Ends the frenzy.");
    g.act(&h, Action::Plan(Plan::Will));
    assert_eq!(g.campaign.willpower, will - 1);
    g.round += 1;
    assert!(!g.ridden(HERO));
    g.stir(HERO, Spur::Wound, Some(1));
    assert!(beast(&g, HERO).pull.is_none());

    // Terror is not anger, not even for a Brujah.
    let (mut g, h) = man(9);
    loose(&mut g, Spur::Burned, 1);
    assert_eq!(g.rein_words(), "One turn under control.");
    g.act(&h, Action::Plan(Plan::Will));
    g.round += 1;
    assert!(g.ridden(HERO));

    // Nobody asks without a point to spend.
    let (mut g, _h) = man(9);
    loose(&mut g, Spur::Wound, 1);
    g.campaign.willpower = 0;
    assert!(g.beast_rides() && !g.beast_asks());
}

#[test]
fn orders_are_refused_in_one_sentence_and_the_end_key_lets_it_rage() {
    let (mut g, h) = man(9);
    loose(&mut g, Spur::Wound, 1);
    for a in [
        Action::Attack(Attack::Strike),
        Action::QuickAttack,
        Action::Move([60., 60., 0.]),
        Action::Sprint,
        Action::Defend(Defense::Dodge(0)),
        Action::Drink(1),
        Action::Item(Item::Flask),
        Action::Blood(vitae::Power::Mend),
    ] {
        let before = (purse(&g), g.guard, g.sprint, g.hero().at);
        assert!(!g.usable(a), "{a:?}");
        g.note.clear();
        g.act(&h, a);
        assert_eq!(g.note, RIDDEN, "{a:?}");
        assert_eq!((purse(&g), g.guard, g.sprint, g.hero().at), before);
        assert!(g.pending.is_none() && g.walk.is_none(), "{a:?}");
        assert!(g.beast_asks(), "{a:?} changed the question");
    }
    // The whole bar goes dark, whether a press would name a foe first or not.
    // Only the point of Willpower stays lit.
    g.sync_bar();
    let tiles = g.bar_picture().to_vec();
    let mut dark = 0;
    for tile in tiles.into_iter().filter(|&t| t != bar::Tile::Gap) {
        let why = g.tile_reason(tile);
        if tile == bar::Tile::Skill(Plan::Will) {
            assert_eq!(why, None);
        } else if g.beast_bars(g.face(tile).3) {
            assert_eq!(why, Some(RIDDEN), "{tile:?}");
            dark += 1;
        }
    }
    assert!(dark > 8, "{dark}");
    // Looking around stays free.
    assert!(g.usable(Action::Open(Panel::Inventory)));
    g.act(&h, Action::End);
    assert!(g.beast_rides() && !g.beast_asks());
    assert_eq!(beast(&g, HERO).loose, g.round);
    give_way(&mut g, &h);
    assert!(!g.beast_rides());
}

#[test]
fn whoever_is_ridden_does_not_defend() {
    let blow = |ridden: bool| {
        let mut asked = 0;
        for seed in 1..25 {
            let (mut g, h) = man(9);
            g.rng = seed;
            if ridden {
                loose(&mut g, Spur::Wound, 1);
            }
            g.turn = 1;
            g.phase = Phase::Enemy;
            g.units[1].condition.intent = Intent::Press;
            for _ in 0..60 {
                if g.phase != Phase::Enemy {
                    break;
                }
                g.advance(&h, 10_000);
            }
            asked += u32::from(g.phase == Phase::React);
        }
        asked
    };
    assert!(blow(false) > 0, "somebody in control is asked");
    assert_eq!(blow(true), 0);
}

#[test]
fn a_hungry_vampire_smells_only_fresh_blood_it_can_see() {
    let cut = (Damage::Lethal, 1);
    // Not hungry, a bruise, a blow without harm: nothing.
    let (mut g, h) = man(4);
    g.wake_beasts(&h, (HERO, 1), Attack::Strike, cut);
    assert!(beast(&g, HERO).empty());
    let (mut g, h) = man(3);
    g.wake_beasts(&h, (HERO, 1), Attack::Punch, (Damage::Bashing, 1));
    g.wake_beasts(&h, (HERO, 1), Attack::Strike, (Damage::Lethal, 0));
    assert!(beast(&g, HERO).empty());
    g.wake_beasts(&h, (HERO, 1), Attack::Strike, cut);
    assert_eq!(beast(&g, HERO).pull, Some((Spur::Sight, Some(1))));
    // Bones do not bleed.
    let (mut g, h) = scene(&[Kind::Resident(Corpse)]);
    vitae(&mut g).pool = 2;
    g.units[1].blood = 0;
    g.wake_beasts(&h, (HERO, 1), Attack::Strike, cut);
    assert!(beast(&g, HERO).empty());
}

#[test]
fn hunger_drinks_until_it_is_sated() {
    let (mut g, h) = man(1);
    loose(&mut g, Spur::Sight, 1);
    g.rules.grip = hold(1, true, HERO);
    let c = &mut g.units[HERO].condition;
    (c.bite, c.bite_foe) = (g.round, Some(1));
    assert_eq!(g.beast_plan(), format!("Feeds on {}.", g.units[1].name()));
    // It takes as much as one bite allows, and that is not enough.
    let had = g.units[1].available_blood();
    give_way(&mut g, &h);
    let pool = g.campaign.vitae().unwrap().pool;
    assert!(pool > 1, "{:?}", g.history);
    assert!(g.units[1].available_blood() < had);
    assert_eq!(
        g.famished(HERO),
        g.ridden(HERO) || beast(&g, HERO).pull.is_some()
    );

    // Enough blood quiets it at once, from wherever it comes.
    let (mut g, _h) = man(2);
    loose(&mut g, Spur::Sight, 1);
    vitae(&mut g).pool = 6;
    g.slake(HERO, true, 1);
    assert!(!g.ridden(HERO) && beast(&g, HERO).pull.is_none());
    // A drop only makes it worse.
    let (mut g, _h) = man(2);
    g.slake(HERO, true, 1);
    assert_eq!(beast(&g, HERO).pull, Some((Spur::Taste, Some(1))));
    // Whoever was not hungry before does not start with it.
    let (mut g, _h) = man(2);
    g.slake(HERO, false, 1);
    assert!(beast(&g, HERO).empty());
}

#[test]
fn the_struggle_survives_a_save() {
    // These two live where the fight takes place, or no save would take them.
    let (mut g, _h) = relics::tests::fight(&[BoneSword, Corpse].map(Kind::Resident));
    g.units[HERO].condition.beast = Beast {
        pull: Some((Spur::Burned, Some(2))),
        gathered: 2,
        until: g.round + 1,
        rolled: g.round,
        calm: Urge::Anger.bit(),
        ..Default::default()
    };
    let b = beast(&g, HERO);
    let text = serde_json::to_string(&b).unwrap();
    assert!(text.contains("\"burned\""), "{text}");
    assert_eq!(serde_json::from_str::<Beast>(&text).unwrap(), b);
    resume::tests::reloaded(&mut g);
    assert_eq!(beast(&g, HERO), b);
    // The question is asked again, without a second outbreak.
    loose(&mut g, Spur::Wound, 2);
    resume::tests::reloaded(&mut g);
    assert!(g.beast_rides() && g.beast_asks());
    // Older builds know nothing of it, and nobody else's file grows.
    let calm = tactics::Condition::default();
    let text = serde_json::to_string(&calm).unwrap();
    assert!(!text.contains("beast"));
    let older: tactics::Condition = serde_json::from_str(&text).unwrap();
    assert!(older.beast.empty());

    let foes = 2..4;
    let ok = |b: Beast| b.valid(g.round, true, foes.clone());
    assert!(ok(b) && ok(Beast::default()));
    assert!(!b.valid(g.round, false, foes.clone()), "a foe has none");
    assert!(!ok(Beast { gathered: 5, ..b }));
    assert!(!ok(Beast { calm: 8, ..b }));
    assert!(!ok(Beast { rolled: 90, ..b }));
    assert!(!ok(Beast { until: 90, ..b }));
    assert!(!ok(Beast { shown: true, ..b }), "it never broke loose");
    assert!(!ok(Beast {
        strode: Some((90, 0)),
        ..b
    }));
    assert!(!ok(Beast {
        pull: Some((Spur::Wound, Some(7))),
        ..b
    }));
    assert!(!ok(Beast {
        pull: None,
        since: 1,
        ..b
    }));
}

#[test]
fn the_struggle_ends_with_the_fight() {
    let (mut g, h) = man(9);
    loose(&mut g, Spur::Wound, 1);
    let f = &mut g.units[1].f;
    f.wounds = f.health();
    g.finish(&h);
    assert_eq!(g.phase, Phase::Explore);
    assert!(beast(&g, HERO).empty());
    g.stir(HERO, Spur::Wound, Some(1));
    assert!(beast(&g, HERO).empty(), "nothing stirs outside a fight");
}

#[test]
fn terror_runs_and_a_cornered_vampire_fights() {
    let (mut g, h) = fire(Incinerator);
    loose(&mut g, Spur::Burned, 2);
    assert!(g.beast_plan().starts_with("Runs from "));
    let near = distance(g.hero().at, g.units[2].at);
    let who = g.units[HERO].id;
    give_way(&mut g, &h);
    let ran = g.units.iter().find(|u| u.id == who).unwrap().at;
    let foe = g.units.iter().find(|u| u.breathes_fire()).unwrap().at;
    assert!(distance(ran, foe) > near + METRE, "{:?}", g.history);
    assert!(logged(&g, "runs from the fire"));

    // No way out: it strikes whoever is in reach, and walks nowhere.
    let (mut g, h) = man(9);
    g.map.faces.clear();
    loose(&mut g, Spur::Burned, 1);
    assert!(g.give_in(&h));
    g.advance(&h, 10_000);
    assert!(g.pending.is_some() && g.walk.is_none(), "{:?}", g.history);

    // Nobody in reach either: the turn goes by, and the log says why.
    let (mut g, h) = man(9);
    g.map.faces.clear();
    g.units[1].at[0] += 4000.;
    loose(&mut g, Spur::Burned, 1);
    give_way(&mut g, &h);
    assert!(logged(&g, "finds no way out"), "{:?}", g.history);
    assert!(!g.beast_rides());
}

#[test]
fn terror_keeps_to_known_ground_and_calls_nobody_new() {
    // Three rooms in a row. The fire stands beside Christof in the middle one,
    // so both ways out are as good. Strangers have not noticed anybody yet.
    let run = |known: usize, strangers: &[Pos]| {
        let mut foes = vec![(Incinerator, [0., 200., 0.])];
        foes.extend(strangers.iter().map(|&at| (Corpse, at)));
        let (mut g, h) = field([[0.; 3], [0., -280., 0.]], &foes);
        g.units[HERO].person = Some(Person::Christof);
        let rooms = [
            (-1200., -200., 300.),
            (-200., 200., 300.),
            (200., 1200., 300.),
        ];
        g.map = nav::Map::rooms(&rooms, &[(0, 1, -200., 60.), (1, 2, 200., 60.)]);
        for i in 0..g.units.len() {
            g.units[i].cell = g.map.locate(g.units[i].at).0;
            g.units[i].engaged = i < 3;
        }
        let level = g.level_name();
        g.campaign.notes.see(&level, known);
        loose(&mut g, Spur::Burned, 2);
        let who = g.units[HERO].id;
        give_way(&mut g, &h);
        assert!(logged(&g, "runs from the fire"), "{:?}", g.history);
        let ran = g.units.iter().find(|u| u.id == who).unwrap().at;
        (ran, g)
    };
    // It runs where it has been before.
    assert!(run(2, &[]).0[0] > 200.);
    assert!(run(0, &[]).0[0] < -200.);
    // Rather into the dark than past a guard who has seen nothing.
    let (ran, g) = run(2, &[[450., 0., 0.]]);
    assert!(ran[0] < -200., "{ran:?} {:?}", g.history);
    assert!(!g.units[3].engaged, "{:?}", g.history);
    // With guards everywhere it runs all the same.
    let all = [[450., 0., 0.], [-450., 0., 0.], [0., -200., 0.]];
    let (ran, _) = run(2, &all);
    assert!(distance(ran, [0.; 3]) > METRE, "{ran:?}");
}

#[test]
fn a_frenzy_feels_no_wounds() {
    let (mut g, _h) = man(9);
    g.units[HERO].f.wounds = 5;
    assert!(g.units[HERO].f.wound_level() >= GRAVE);
    assert!(g.profile(HERO).penalty() > 0);
    loose(&mut g, Spur::Wound, 1);
    assert_eq!(g.profile(HERO).penalty(), 0);
    // The pain is back with the control.
    g.units[HERO].condition.beast.reined = g.round;
    assert!(g.profile(HERO).penalty() > 0);
}
