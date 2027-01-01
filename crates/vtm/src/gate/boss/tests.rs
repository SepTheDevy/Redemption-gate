//! Bosses in rooms made by hand.
use super::*;
use crate::gate::choice::tests::{hold, scene, step};
use crate::gate::pack::tests::{NEAR, field, logged, turn};
use Resident::*;

/// Both heroes on one side of the room, the boss a few steps off.
const APART: [Pos; 2] = [[0.; 3], [0., 500., 0.]];

fn met(boss: Resident, heroes: [Pos; 2], at: Pos, round: u32) -> (Gate, Handle) {
    let (mut g, h) = field(heroes, &[(boss, at)]);
    g.round = round;
    (g, h)
}

/// A blow that lands for so many wounds, after the boss's rule.
fn land(g: &mut Gate, who: usize, kind: Attack, lost: u8) -> (Strike, Option<&'static str>) {
    let (mut a, mut b) = (g.offense(who, kind, 2), g.units[2].f);
    let mut s = vtm_game::rpg::dark_ages::strike(&mut a, &mut b, Defense::None, kind, || 6);
    s.connected = true;
    s.counter = false;
    s.staked = kind == Attack::Stake;
    s.damage_type = Damage::Lethal;
    s.lost = lost;
    let hit = Impact {
        who,
        to: 2,
        kind,
        defense: Defense::None,
    };
    let word = g.guard_blow(&hit, &mut s);
    (s, word)
}

fn wounds(g: &Gate) -> [u8; 2] {
    [g.units[0].f.wounds, g.units[1].f.wounds]
}

const ALL: [Resident; 18] = [
    Vukodlak,
    Zulo,
    Vozhd,
    Lucretia,
    Cobra,
    Underprince,
    Vaclav,
    StowawayElder,
    Etrius,
    Regent,
    Ardan,
    Virstania,
    Mercurio,
    Allatius,
    ModernOrsi,
    Maqqabah,
    Wolf,
    Corpse,
];

#[test]
fn every_boss_has_one_rule_and_can_pay_for_it() {
    let mut rules = Vec::new();
    for r in ALL {
        let (mut g, _) = met(r, NEAR, [300., 0., 0.], 1);
        let u = &g.units[2];
        let Some(boss) = u.boss() else {
            assert!(matches!(r, Wolf | Corpse), "{r:?}");
            assert!(!u.elder() && u.lives() == 0 && u.condition.boss.empty());
            continue;
        };
        assert!(boss.rule.ends_with('.'), "{r:?}");
        assert!(!boss.rule.contains("round 1"), "{r:?}");
        assert_eq!(
            u.elder(),
            u.lives() > 0,
            "{r:?} starts with a fall to spare"
        );
        assert_eq!(Gate::lives_text(u).is_some(), u.elder());
        rules.push(boss.rule);
        g.portend();
        assert!(logged(&g, boss.rule), "{r:?} says it at the start");
        let told = |g: &Gate| g.history.iter().filter(|x| x.contains(boss.rule)).count();
        g.round = 2;
        g.portend();
        assert_eq!(told(&g), 1, "{r:?} says it once");
    }
    rules.sort_unstable();
    rules.dedup();
    assert_eq!(
        rules.len(),
        13,
        "the lurkers share one, and so do two Tremere"
    );
}

#[test]
fn an_elder_pays_for_every_fall_until_the_blood_is_gone() {
    let (mut g, _) = met(Underprince, NEAR, [300., 0., 0.], 1);
    let u = &mut g.units[2];
    assert_eq!((u.blood, u.lives()), (20, 6));
    assert_eq!(u.suffer(Damage::Lethal, 0, 1), Toll::None);
    assert_eq!(u.suffer(Damage::Lethal, 3, 1), Toll::None);
    assert_eq!(u.f.wounds, 3, "a wound that does not bring him down stays");
    (u.condition.dazed, u.condition.crippled, u.condition.arm) = (1, 2, 1);
    u.condition.blinded = 2;
    (u.acted, u.condition.powers.pending) = (false, 2);
    let last = u.f.health() - 3;
    assert!(!u.ended_by(Damage::Lethal, last, 1));
    assert_eq!(u.suffer(Damage::Lethal, last, 1), Toll::Rose(3, true));
    assert!(u.alive() && u.risen(1) && !u.risen(2));
    assert_eq!((u.f.wounds, u.blood), (0, 17));
    assert!(u.acted, "getting up is the rest of his round");
    let c = &u.condition;
    assert_eq!(c.powers.pending, 0, "his quick actions too");
    assert_eq!(
        (c.dazed, c.crippled, c.arm, c.blinded),
        (0, 0, 0, 0),
        "whole again"
    );
    // Once a round. Whatever else hits him in it costs him blood alone.
    assert_eq!(u.suffer(Damage::Lethal, 9, 1), Toll::Spilled(1));
    assert_eq!(u.suffer(Damage::Aggravated, 9, 1), Toll::Spilled(2));
    assert_eq!((u.f.wounds, u.blood), (0, 14));
    // Wounds from fire make the next rise dearer.
    assert_eq!(u.suffer(Damage::Aggravated, 2, 2), Toll::None);
    let last = u.f.health() - 2;
    assert_eq!(u.suffer(Damage::Lethal, last, 3), Toll::Rose(5, true));
    assert_eq!((u.blood, u.lives()), (9, 3));
    u.blood = 3;
    // So does a blow that was more than enough. He cannot pay for this one.
    let all = u.f.health();
    assert!(!u.ended_by(Damage::Lethal, all, 4));
    assert!(u.ended_by(Damage::Lethal, all + 1, 4));
    u.blood = 2;
    assert_eq!(u.lives(), 0);
    assert!(u.ended_by(Damage::Lethal, all, 4));
    assert_eq!(u.suffer(Damage::Lethal, all, 4), Toll::None);
    assert!(!u.alive(), "without blood the fall lasts");
}

#[test]
fn a_boss_that_falls_loses_the_blow_it_announced() {
    let (mut g, h) = met(Etrius, APART, [400., 200., 0.], 1);
    g.round = 2;
    g.portend();
    assert_eq!(g.omens().count(), 1);
    let omen = g.units[2].condition.boss.portent;
    // A wound alone does not stop it.
    let u = &mut g.units[2];
    assert_eq!(u.suffer(Damage::Lethal, 1, 2), Toll::None);
    assert!(!u.acted);
    assert_eq!(g.omens().count(), 1);
    let u = &mut g.units[2];
    assert!(matches!(
        u.suffer(Damage::Lethal, 30, 2),
        Toll::Rose(_, true)
    ));
    assert!(u.acted && u.alive());
    assert_eq!(g.omens().count(), 0, "the ground is safe again");
    assert!(!g.boss_turn(&h, 2));
    // Nobody is kept down like that two rounds running.
    for (round, slow) in [(3, false), (4, false), (6, true)] {
        g.round = round;
        let u = &mut g.units[2];
        (u.blood, u.acted) = (30, false);
        u.condition.boss.portent = omen;
        let toll = u.suffer(Damage::Lethal, 30, round);
        assert!(matches!(toll, Toll::Rose(_, s) if s == slow), "{round}");
        assert_eq!((u.acted, u.f.wounds), (slow, 0));
        assert_eq!(u.condition.boss.portent.is_none(), slow);
        g.tell_toll(2, toll);
    }
    let told = |s: &str| g.history.iter().filter(|x| x.contains(s)).count();
    assert_eq!(told("up at once"), 2);
    assert_eq!(told("the rest of the round"), 1);
    // The last of them never loses a moment.
    let (mut g, _) = met(Vukodlak, NEAR, [300., 0., 0.], 1);
    for round in [1, 3, 6] {
        let u = &mut g.units[2];
        u.blood = 30;
        let toll = u.suffer(Damage::Lethal, 30, round);
        assert!(matches!(toll, Toll::Rose(_, false)) && !u.acted);
    }
}

#[test]
fn clay_and_a_mortal_have_a_number_of_falls() {
    for (r, falls) in [(Maqqabah, 2), (Allatius, 1)] {
        let (mut g, _) = met(r, NEAR, [300., 0., 0.], 1);
        let u = &mut g.units[2];
        for n in 1..=falls {
            let toll = u.suffer(Damage::Lethal, 30, n);
            assert_eq!(toll, Toll::Rose(0, n == 1), "{r:?}");
            assert!(u.alive());
            assert_eq!(u.f.wounds, 0);
            assert_eq!(
                u.suffer(Damage::Lethal, 30, n),
                if n < falls {
                    Toll::Spilled(0)
                } else {
                    Toll::None
                }
            );
            if n == falls {
                break;
            }
        }
        assert_eq!(u.lives(), 0);
    }
}

#[test]
fn a_wound_from_behind_or_to_the_casting_arm_interrupts_the_ritual() {
    let (mut g, _) = field(
        NEAR,
        &[(Virstania, [60., 0., 0.]), (Gargoyle, [650., 0., 0.])],
    );
    g.round = 1;
    g.units[3].engaged = false;
    g.units[2].condition.calling = Some(3);
    g.units[2].condition.facing = [-1., 0.];
    land(&mut g, 0, Attack::Strike, 2);
    assert_eq!(g.units[2].condition.calling, Some(3));
    for location in [Location::Arm, Location::Hand] {
        let k = Attack::Called(Delivery::Melee, location, false);
        land(&mut g, 0, k, 0);
        assert_eq!(g.units[2].condition.calling, Some(3));
        land(&mut g, 0, k, 2);
        assert_eq!(g.units[2].condition.calling, None);
        g.units[2].condition.calling = Some(3);
    }
    g.units[2].condition.facing = [0., 1.];
    land(&mut g, 0, Attack::Strike, 2);
    assert_eq!(g.units[2].condition.calling, Some(3));
    g.units[2].condition.facing = [1., 0.];
    land(&mut g, 0, Attack::Strike, 0);
    assert_eq!(g.units[2].condition.calling, Some(3));
    land(&mut g, 0, Attack::Strike, 1);
    assert_eq!(g.units[2].condition.calling, None);
    assert!(logged(&g, "loses the ritual"));
}

#[test]
fn a_guard_yields_to_its_answer() {
    // Stone in front, nothing behind.
    let (mut g, _) = met(Virstania, NEAR, [60., 0., 0.], 1);
    g.units[2].condition.facing = [-1., 0.];
    assert!(g.fronted(0, 2));
    let (s, word) = land(&mut g, 0, Attack::Strike, 5);
    assert_eq!((s.lost, word), (3, None), "half, and never less than half");
    assert!(logged(&g, "faces the blow"));
    assert_eq!(land(&mut g, 0, Attack::Strike, 1).0.lost, 1);
    g.units[2].condition.facing = [1., 0.];
    assert!(!g.fronted(0, 2));
    assert_eq!(land(&mut g, 0, Attack::Strike, 5).0.lost, 5);

    // Clay everywhere but on the brow.
    let (mut g, _) = met(Maqqabah, NEAR, [60., 0., 0.], 1);
    assert_eq!(land(&mut g, 0, Attack::Strike, 4).0.lost, 2);
    assert_eq!(land(&mut g, 0, Attack::Head, 4).0.lost, 4);
    assert!(g.guard_note(0, 2, Attack::Strike).is_some());
    assert!(g.guard_note(0, 2, Attack::Head).is_none());

    // A staff in free hands.
    let (mut g, _) = met(Allatius, NEAR, [60., 0., 0.], 1);
    assert_eq!(land(&mut g, 0, Attack::Strike, 4).0.lost, 2);
    g.rules.grip = hold(2, false, 0);
    assert_eq!(land(&mut g, 0, Attack::Strike, 4).0.lost, 4, "held fast");

    // Only the first wound of a round is read.
    let (mut g, _) = met(Mercurio, NEAR, [60., 0., 0.], 4);
    assert_eq!(land(&mut g, 0, Attack::Strike, 0).0.lost, 0);
    assert_eq!(land(&mut g, 0, Attack::Strike, 4).0.lost, 2, "still unread");
    assert_eq!(land(&mut g, 1, Attack::Strike, 4).0.lost, 4);
    g.round += 1;
    assert_eq!(land(&mut g, 1, Attack::Strike, 4).0.lost, 2);
}

/// A grip, a fall and a lost weapon need no wound, so no guard stops them.
#[test]
fn a_guard_is_only_named_for_what_it_stops() {
    use Attack::*;
    let turned = Some("The wound is turned. The rest still works.");
    let (mut warded, _) = met(Etrius, APART, [400., 200., 0.], 1);
    warded.portend();
    let (mut oath, _) = met(ModernOrsi, NEAR, [60., 0., 0.], 1);
    oath.units[2].condition.boss.barred = oath.units[0].person;
    for mut g in [warded, oath] {
        assert!(g.shut_out(0, 2));
        assert_ne!(g.guard_note(0, 2, Strike), turned);
        assert!(g.guard_note(0, 2, Strike).is_some());
        for k in [Hold, Disarm] {
            assert_eq!(g.guard_note(0, 2, k), None, "{k:?}");
            assert_eq!(land(&mut g, 0, k, 0).1, None);
        }
        for k in [Clinch, Sweep, Tackle] {
            assert_eq!(g.guard_note(0, 2, k), turned, "{k:?}");
            let (s, _) = land(&mut g, 0, k, 3);
            assert!(s.connected && s.lost == 0, "{k:?}");
        }
    }
    for boss in [Allatius, Maqqabah, Mercurio, Virstania] {
        for k in [Hold, Disarm, Clinch, Sweep, Tackle] {
            let (mut g, _) = met(boss, NEAR, [60., 0., 0.], 1);
            g.units[2].condition.facing = [-1., 0.];
            let wounds = !matches!(k, Hold | Disarm);
            let note = g.guard_note(0, 2, k);
            assert_eq!(note.is_some(), wounds, "{boss:?} {k:?}");
            if wounds {
                assert_eq!(note, g.guard_note(0, 2, Strike));
                assert_eq!(land(&mut g, 0, k, 4).0.lost, 2, "{boss:?} {k:?}");
            }
        }
        let (mut g, _) = met(boss, NEAR, [60., 0., 0.], 1);
        g.units[2].condition.facing = [-1., 0.];
        assert_eq!(g.guard_note(0, 2, Feed(1)), None, "blood is never halved");
    }
}

#[test]
fn a_stake_brings_an_elder_down_once_and_finds_no_hidden_heart() {
    let (mut g, _) = met(Virstania, NEAR, [60., 0., 0.], 1);
    g.units[2].condition.facing = [1., 0.];
    let (s, _) = land(&mut g, 0, Attack::Stake, 1);
    assert!(!s.staked && s.lost == g.units[2].f.health());
    assert!(logged(&g, "tears it out"));
    g.units[2].blood = 0;
    assert!(land(&mut g, 0, Attack::Stake, 1).0.staked, "no blood left");
    for r in [Lucretia, Cobra, Vukodlak, Zulo] {
        let (mut g, _) = met(r, NEAR, [60., 0., 0.], 1);
        g.units[2].condition.facing = [1., 0.];
        for blood in [g.units[2].blood, 0] {
            g.units[2].blood = blood;
            let (s, _) = land(&mut g, 0, Attack::Stake, 1);
            assert!(!s.staked && s.lost == 1, "{r:?} {blood}");
        }
        assert!(logged(&g, "finds no heart"), "{r:?}");
        assert_eq!(
            g.guard_note(0, 2, Attack::Stake),
            Some("The heart is elsewhere.")
        );
    }
}

#[test]
fn a_visible_ward_is_a_walk_destination_even_without_a_pickable_floor() {
    let (mut g, h) = met(Ardan, APART, [320., 120., 0.], 1);
    g.phase = Phase::Player;
    g.turn = 0;
    g.remaining = 12. * METRE;
    let ward = [160., 0., 0.];
    g.units[2].condition.boss.wards = vec![ward];
    assert_eq!(g.ward_at((300, 240)), None);
    for (size, eye) in [
        ((640, 480), [110., -400., 280.]),
        ((1280, 720), [-170., 230., 450.]),
    ] {
        g.hud.views.look_from(eye, ward.map(f64::from), size);
        let pixel = |x: f32| {
            g.hud
                .views
                .screen([ward[0] + x * METRE, ward[1], MARK_HEIGHT])
                .unwrap()
        };
        let (centre, rim, outside) = (pixel(0.), pixel(0.75), pixel(1.2));
        assert_eq!(g.floor_at(&h, centre), Some((ward, true)));
        assert_eq!(g.ward_at(rim), None);
        assert_eq!(g.ward_step(ward, ward), Some("Breaks the ward"));
        g.units[2].condition.boss.portent = Some(Portent {
            omen: Omen::Sentinel,
            round: 1,
            at: [0.; 3],
            to: ward,
            wounds: 0,
        });
        assert_eq!(g.floor_at(&h, rim), Some((ward, true)));
        assert!(g.ward_step(ward, ward).unwrap().contains("guardian"));
        assert_eq!(g.ward_step(ward, [0.; 3]), Some("Stops short of the ward"));
        assert_eq!(g.ward_at(outside), None);
        g.units[2].condition.boss.portent = None;
        g.units[2].engaged = false;
        assert_eq!(g.ward_at(centre), None);
        g.units[2].engaged = true;
    }
    let centre = g.hud.views.screen(ward).unwrap();
    assert_eq!(g.ward_at(centre), Some(ward));
    g.units[HERO].at = ward;
    g.tread_wards();
    assert_eq!(g.ward_at(centre), None);
    assert_eq!(g.ward_step(ward, ward), None);
}

#[test]
fn ward_guardians_are_an_opening_threat_with_a_breakable_source() {
    for role in [Ardan, Regent] {
        let fight = || {
            let (mut g, h) = met(role, [[0.; 3], [0., 80., 0.]], [210., 0., 0.], 1);
            g.campaign.party.others.push(party::Partner::serena());
            g.turns.push(Default::default());
            let mut u = Unit::new(73, 73, Kind::Christof, [0., -80., 0.], 0);
            u.person = Some(Person::Serena);
            u.engaged = true;
            u.f = Gate::equipped_fighter(&g.campaign.sheet(2), 0);
            g.units.insert(2, u);
            g.hud.views.visible = vec![true; g.units.len()];
            g.order = vec![0, 1, 2, 3];
            g.turn = 3;
            g.phase = Phase::Enemy;
            g.campaign.level = Level::Ruthless;
            (g, h)
        };
        let (mut g, h) = fight();
        g.portend();
        let p = g.units[3].condition.boss.portent.expect("warning");
        assert_eq!(p.omen, Omen::Sentinel);
        g.plan_pack();
        assert_eq!(g.units[3].condition.intent, Intent::Press);
        assert!(p.covers(p.at));
        assert!(g.units[3].condition.boss.wards.contains(&p.to));
        let blood = g.units[3].blood;
        g.units[HERO].at = p.to;
        g.tread_wards();
        assert!(g.units[3].condition.boss.portent.is_none());
        assert!(!g.boss_turn(&h, 3));
        assert_eq!(blood, g.units[3].blood);
        assert!(logged(&g, "gold ring breaks"));

        assert!(
            (1..=32).any(|seed| {
                let (mut g, h) = fight();
                g.rng = seed;
                g.portend();
                g.boss_turn(&h, 3);
                g.units[..3].iter().any(|u| u.f.wounds > 0)
            }),
            "A party that stands still must risk injury"
        );

        let (mut g, h) = fight();
        let before = g.units[3].blood;
        let mut spent = 0;
        for r in 1..=7 {
            g.round = r;
            g.portend();
            if !matches!(r, 1 | 3) {
                assert!(g.units[3].condition.boss.portent.is_none());
                continue;
            }
            let original = g.units[3].condition.boss.clone();
            let saved = serde_json::to_vec(&original).unwrap();
            g.units[3].condition.boss = serde_json::from_slice(&saved).unwrap();
            assert_eq!(g.units[3].condition.boss, original);
            assert!(g.omen_text(3).is_some());
            let places: Vec<_> = g.units[..3].iter().map(|u| u.at).collect();
            for u in &mut g.units[..3] {
                u.at[0] -= 400.;
            }
            assert!(!g.boss_turn(&h, 3));
            assert!(!g.boss_turn(&h, 3));
            spent += 1;
            assert_eq!(g.units[3].blood, before - spent);
            assert!(g.units[..3].iter().all(|u| u.f.wounds == 0));
            for (u, p) in g.units[..3].iter_mut().zip(places) {
                u.at = p;
            }
        }

        assert_eq!(spent, 2);
        for n in 0..6 {
            let (mut g, h) = fight();
            match n {
                0 => g.campaign.level = Level::Standard,
                1 => g.campaign.level = Level::Story,
                2 => g.rules.surprise = Some((3, true)),
                3 => g.units[3].blood = 1,
                4 => g.rules.sneaking = true,
                _ => g.turns[0].rules.grip = hold(3, false, 1),
            }
            g.portend();
            assert_eq!(g.omens().count(), 0, "case {n}");
            assert!(!g.boss_turn(&h, 3));
        }
    }
}

#[test]
fn wards_hold_until_the_last_ring_is_broken() {
    let (mut g, _) = met(Etrius, APART, [400., 200., 0.], 1);
    g.portend();
    let wards = g.units[2].condition.boss.wards.clone();
    assert_eq!(wards.len(), 3);
    for (n, a) in wards.iter().enumerate() {
        assert!(g.nearest_hero(*a) > 1.6 * METRE);
        assert!(wards[..n].iter().all(|b| distance(*a, *b) > 2.4 * METRE));
    }
    let (s, word) = land(&mut g, 0, Attack::Strike, 5);
    assert_eq!((s.lost, word), (0, Some("Turned")));
    let (s, _) = land(&mut g, 0, Attack::Stake, 5);
    assert!(!s.staked && !s.dazed && s.lost == 0);
    assert!(g.shut_out(0, 2));
    for (n, at) in wards.into_iter().enumerate() {
        g.units[n % 2].at = at;
        g.tread_wards();
        assert_eq!(g.units[2].condition.boss.wards.len(), 2 - n);
    }
    assert!(logged(&g, "stands open"));
    assert_eq!(land(&mut g, 0, Attack::Strike, 5).0.lost, 5);
    // A new one costs him blood and takes him two rounds.
    let blood = g.units[2].blood;
    (g.units[0].at, g.units[1].at) = (APART[0], APART[1]);
    g.round = 2;
    g.portend();
    assert!(g.units[2].condition.boss.wards.is_empty());
    g.round = 3;
    g.portend();
    assert_eq!(g.units[2].condition.boss.wards.len(), 1);
    assert_eq!(g.units[2].blood, blood - 2);
    // Never with his last blood, and not while somebody holds him.
    for held in [true, false] {
        let (mut g, _) = met(Regent, APART, [400., 200., 0.], 1);
        g.portend();
        g.units[2].condition.boss.wards.clear();
        g.units[2].condition.boss.bare = 1;
        if held {
            g.rules.grip = hold(2, false, 0);
        } else {
            g.units[2].blood = 2;
        }
        g.round = 5;
        g.portend();
        assert!(g.units[2].condition.boss.wards.is_empty(), "{held}");
    }
}

#[test]
fn marked_ground_strikes_whoever_stays() {
    for (r, round) in [(Cobra, 2), (Etrius, 2)] {
        let (mut g, h) = met(r, NEAR, [80., 0., 0.], round);
        g.rng = 7;
        g.portend();
        let p = *g.omens().next().expect("announced").1;
        assert!(p.covers(g.units[0].at) && p.covers(g.units[1].at), "{r:?}");
        let last = g.units[..2].iter().map(|u| u.score).min().unwrap();
        assert!(g.units[2].score < last, "{r:?} acts after everybody");
        // One steps out, the other stays.
        g.units[1].at = [0., 900., 0.];
        assert!(!p.covers(g.units[1].at));
        let mut hurt = false;
        for seed in 1..30 {
            let (was, f) = (g.units[2].condition.boss.clone(), g.units[0].f);
            g.rng = seed;
            assert!(turn(&mut g, &h, 2));
            hurt |= wounds(&g)[0] > 0;
            assert_eq!(wounds(&g)[1], 0, "{r:?} spares whoever left");
            assert!(g.omens().next().is_none(), "used up");
            (g.units[2].condition.boss, g.units[0].f) = (was, f);
            g.units[2].acted = false;
        }
        assert!(hurt, "{r:?}");
    }
}

/// The fire is his weapon, so it frightens whoever stands in it. Whoever has
/// left the circle has nothing to fear.
#[test]
fn fire_from_below_wakes_the_red_fear_in_whoever_it_meets() {
    let (mut g, h) = met(Etrius, APART, [300., 0., 0.], 2);
    g.portend();
    let p = *g.omens().next().expect("announced").1;
    let there = g.units[..2].iter().position(|u| p.covers(u.at)).unwrap();
    assert!(turn(&mut g, &h, 2));
    let stirred = [0, 1].map(|i| g.units[i].condition.beast.cause());
    assert_eq!((stirred[there], stirred[1 - there]), (Some(2), None));

    let (mut g, h) = met(Etrius, APART, [300., 0., 0.], 2);
    g.portend();
    g.units[there].at = [-600., -500., 0.];
    assert!(turn(&mut g, &h, 2));
    assert!((0..2).all(|i| g.units[i].condition.beast.empty()));
}

#[test]
fn a_blow_that_was_announced_can_be_stopped() {
    // Held or thrown down, a boss loses it.
    for lie in [true, false] {
        let (mut g, h) = met(Cobra, NEAR, [80., 0., 0.], 2);
        g.portend();
        if lie {
            g.units[2].condition.prone = true;
        } else {
            g.rules.grip = hold(2, false, 0);
        }
        assert!(!g.boss_turn(&h, 2));
        assert_eq!(wounds(&g), [0, 0]);
        assert!(logged(&g, "loses it"));
        assert!(g.omens().next().is_none());
    }
    // A wound breaks the killing word, and only the word.
    for (kind, broken) in [(Kind::Ahzra, true), (Kind::Resident(Cobra), false)] {
        let (mut g, h) = scene(&[kind]);
        g.round = 6;
        g.portend();
        assert!(g.omens().next().is_some(), "{kind:?}");
        g.units[1].f.wounds += 1;
        assert_eq!(g.boss_turn(&h, 1), !broken, "{kind:?}");
    }
    // Yesterday's mark means nothing.
    let (mut g, h) = met(Cobra, NEAR, [80., 0., 0.], 2);
    g.portend();
    g.round = 3;
    assert!(g.omens().next().is_none());
    assert!(!g.boss_turn(&h, 2));
}

#[test]
fn a_charge_that_hits_nobody_costs_the_next_turn() {
    let (mut g, h) = met(Zulo, APART, [400., 0., 0.], 1);
    g.portend();
    let p = *g.omens().next().expect("announced").1;
    assert!(p.covers([0.; 3]) && p.covers([200., 0., 0.]));
    assert!(!p.covers([200., 60., 0.]) && !p.covers(APART[1]));
    g.units[0].at = [0., 200., 0.];
    assert!(turn(&mut g, &h, 2));
    assert_eq!(wounds(&g), [0, 0]);
    assert_eq!(g.units[2].condition.dazed, 2);
    assert!(logged(&g, "crashes and will lose the next turn"));
    assert!(
        distance(g.units[2].at, [400., 0., 0.]) > 300.,
        "it ran the line"
    );

    let mut down = 0;
    for seed in 1..=30 {
        let (mut g, h) = met(Zulo, APART, [400., 0., 0.], 1);
        g.rng = seed;
        g.portend();
        assert!(turn(&mut g, &h, 2));
        assert_eq!(g.units[2].condition.dazed, 0);
        assert_eq!(wounds(&g)[1], 0);
        down += usize::from(g.units[0].condition.floored > 0);
    }
    assert!(down > 0, "run over");
}

#[test]
fn the_undead_halve_the_bruises_of_a_charge() {
    let mut most = 0;
    for seed in 1..=30 {
        let [undead, mortal] = [true, false].map(|vampire| {
            let (mut g, h) = met(Zulo, APART, [400., 0., 0.], 1);
            g.rng = seed;
            g.units[0].f.vampire = vampire;
            g.portend();
            assert!(turn(&mut g, &h, 2));
            wounds(&g)[0]
        });
        assert_eq!(undead, mortal / 2, "seed {seed}");
        most = most.max(mortal);
    }
    assert!(most > 1, "it hurts");
}

#[test]
fn a_call_takes_blood_and_no_health() {
    let (mut g, h) = met(Vukodlak, NEAR, [120., 0., 0.], 2);
    g.units[2].blood = 40;
    let mine = g.campaign.journey.vitae.as_ref().unwrap().pool;
    g.portend();
    assert!(turn(&mut g, &h, 2));
    let left = g.campaign.journey.vitae.as_ref().unwrap().pool;
    assert_eq!(mine - left, 3.min(mine));
    assert!(g.units[2].blood >= 40 + 3, "{}", g.units[2].blood);
    assert_eq!(wounds(&g), [0, 0]);
}

#[test]
fn an_oath_never_binds_the_same_hero_twice() {
    let (mut g, _) = met(ModernOrsi, NEAR, [300., 0., 0.], 1);
    let mut before = None;
    for round in 1..8 {
        g.round = round;
        g.units[2].condition.grudge = Some(Person::Christof);
        g.portend();
        let now = g.units[2].condition.boss.barred;
        assert!(now.is_some() && now != before, "{round}");
        let (free, bound) = if now == Some(Person::Christof) {
            (1, 0)
        } else {
            (0, 1)
        };
        assert_eq!(land(&mut g, bound, Attack::Strike, 4).0.lost, 0);
        assert_eq!(land(&mut g, free, Attack::Strike, 4).0.lost, 4);
        before = now;
    }
    g.units[1].f.wounds = g.units[1].f.health();
    g.round = 8;
    g.portend();
    assert_eq!(
        g.units[2].condition.boss.barred, None,
        "never the only one standing"
    );
}

#[test]
fn a_lurker_slips_away_unless_he_is_kept_in_sight() {
    let slips = |round, set: fn(&mut Gate)| {
        let (mut g, h) = met(Underprince, APART, [60., 0., 0.], round);
        set(&mut g);
        let gone = g.slip_off(&h, 2);
        assert_eq!(gone, g.units[2].unseen());
        gone
    };
    assert!(slips(2, |_| ()));
    assert!(!slips(3, |_| ()), "every other round");
    assert!(
        !slips(2, |g| g.units[1].at = [60., 60., 0.]),
        "two beside him"
    );
    assert!(!slips(2, |g| g.campaign.bag.lit = true), "a light");
    assert!(!slips(2, |g| g.rules.grip = hold(2, false, 0)), "a hold");
    assert!(!slips(2, |g| g.units[2].condition.prone = true));
}

#[test]
fn a_vozhd_goes_for_the_last_to_hurt_it_and_cannot_walk_and_strike() {
    let mut hunted = 0;
    for seed in 1..=60 {
        let (mut g, _) = met(Vozhd, [[0.; 3], [0., 160., 0.]], [120., 80., 0.], 2);
        g.wits = wits::Wits::from_dice(seed);
        g.units[2].condition.grudge = Some(Person::Wilhem);
        g.pick_quarry(2);
        hunted += usize::from(g.units[2].condition.quarry.map(|q| q.1) == Some(Person::Wilhem));
    }
    assert!(hunted >= 55, "{hunted}");
    let (mut g, h) = met(Vozhd, APART, [400., 0., 0.], 2);
    (g.turn, g.phase, g.remaining) = (2, Phase::Enemy, 500.);
    assert!(g.trudge(&h, 2, Attack::Strike));
    for _ in 0..200 {
        if g.walk.is_none() {
            break;
        }
        step(&mut g, &h);
    }
    assert!(g.units[2].at[0] < 380., "it came closer");
    assert!(g.pending.is_none(), "and did not strike");
    assert_eq!(wounds(&g), [0, 0]);
    // From where it can reach somebody it strikes like anybody else.
    let (mut g, h) = met(Vozhd, APART, [50., 0., 0.], 2);
    (g.turn, g.phase, g.remaining) = (2, Phase::Enemy, 500.);
    assert!(!g.trudge(&h, 2, Attack::Strike));
    assert!(!met(Zulo, APART, [400., 0., 0.], 2).0.units[2].trudges());
}

#[test]
fn a_boss_threatens_everybody_in_turn() {
    let again = |r: Resident| {
        let mut same = 0;
        for seed in 1..=100 {
            let (mut g, _) = met(r, [[0.; 3], [0., 160., 0.]], [120., 80., 0.], 5);
            g.wits = wits::Wits::from_dice(seed);
            g.units[2].condition.quarry = Some((4, Person::Christof));
            g.pick_quarry(2);
            same += usize::from(g.units[2].condition.quarry.map(|q| q.1) == Some(Person::Christof));
        }
        same
    };
    let (boss, other) = (again(Zulo), again(RevenantGuard));
    assert!(boss * 2 < other, "{boss} {other}");
}

#[test]
fn an_elder_who_can_rise_never_hides_behind_a_block() {
    let (mut g, _) = met(Virstania, NEAR, [60., 0., 0.], 1);
    g.units[2].condition.intent = Intent::Earth;
    let guard = |g: &Gate| g.enemy_guard(2, Attack::Strike);
    assert_eq!(guard(&g), Defense::None);
    g.units[2].blood = 0;
    assert_eq!(g.units[2].lives(), 0);
}

#[test]
fn the_state_of_a_boss_is_saved() {
    let (mut g, _) = met(Etrius, APART, [400., 200., 0.], 1);
    g.portend();
    g.units[2].suffer(Damage::Lethal, 30, 1);
    g.round = 2;
    g.portend();
    let c = &g.units[2].condition;
    assert!(c.boss.portent.is_some() && !c.boss.wards.is_empty());
    assert!(c.boss.rose > 0);
    let text = serde_json::to_string(c).unwrap();
    let back: Condition = serde_json::from_str(&text).unwrap();
    assert_eq!(back.boss, c.boss);
    // Everybody else's save does not even mention it.
    let plain = serde_json::to_string(&Condition::default()).unwrap();
    assert!(!plain.contains("boss"));
    let old: Condition = serde_json::from_str(&plain).unwrap();
    assert!(old.boss.empty());
}

#[test]
fn the_risen_dead_crumble_with_their_last_master() {
    let (mut g, h) = field(
        APART,
        &[
            (Corpse, [100., 0., 0.]),
            (Cantor, [300., 0., 0.]),
            (Adept, [300., 90., 0.]),
            (BoneSword, [100., 90., 0.]),
        ],
    );
    assert_eq!((g.binds(3), g.binds(4)), (0, 0), "two masters");
    let fell = |g: &mut Gate, who: usize| {
        let f = &mut g.units[who].f;
        f.wounds = f.health();
        g.finish(&h);
    };
    fell(&mut g, 3);
    assert!(g.units[2].alive() && g.units[5].alive());
    assert_eq!((g.binds(4), g.binds(2)), (2, 0));
    fell(&mut g, 4);
    assert!(logged(&g, "They crumble."));
    assert!(g.units[2..].iter().all(|u| !u.alive() && !u.engaged));
    assert_eq!(g.phase, Phase::Explore, "won without another blow");
    let fallen = &g.campaign.level().defeated;
    assert!(g.units[2..].iter().all(|u| fallen.contains(&u.key)));
}

#[test]
fn an_elder_who_rises_again_is_on_his_feet() {
    let (mut g, _) = met(Underprince, NEAR, [300., 0., 0.], 1);
    let u = &mut g.units[2];
    (u.condition.prone, u.condition.floored) = (true, 5);
    let all = u.f.health();
    assert!(matches!(u.suffer(Damage::Lethal, all, 1), Toll::Rose(..)));
    assert!(u.alive() && !u.condition.grounded(1));
}

#[test]
fn a_sweep_after_a_slow_rise_takes_no_second_round() {
    let swept = |falls: bool| {
        let lands = (1..400).find_map(|seed| {
            let (mut g, _) = met(Etrius, NEAR, [60., 0., 0.], 2);
            let u = &mut g.units[2];
            (u.blood, u.acted) = (30, !falls);
            if falls {
                let toll = u.suffer(Damage::Lethal, 30, 2);
                assert!(matches!(toll, Toll::Rose(_, true)));
            }
            assert!(g.units[2].acted);
            g.rng = seed;
            g.knockdown(2);
            let c = &g.units[2].condition;
            (c.floored > 0).then_some(c.dazed)
        });
        lands.expect("a failed roll")
    };
    assert_eq!((swept(true), swept(false)), (0, 3));
}
