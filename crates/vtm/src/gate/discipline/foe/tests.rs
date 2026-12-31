use super::super::tests::battle;
use super::*;
#[test]
fn crippled_stalker_never_rolls_zero_dice_or_spends_a_cast() {
    let (mut g, h) = acting(Stalker);
    let enemy = &mut g.units[1];
    enemy.f.wounds = enemy.f.boxes(6);
    enemy.condition.intent = Intent::Guard;
    let seed = g.rng;
    assert!(g.units[1].alive());
    assert_eq!(g.profile(1).pool_for(5, false), 0);
    assert!(!g.enemy_disciplines(&h, 1));
    assert!(g.units[1].hostile().used.is_empty());
    assert_eq!(g.rng, seed);
}

fn acting(r: Resident) -> (Gate, Handle) {
    let (mut g, h) = battle(r);
    g.turn = 1;
    g.phase = Phase::Enemy;
    g.units[1].condition.intent = Intent::Press;
    (g, h)
}

#[test]
fn cast_is_an_action_with_a_group_limit_and_does_not_replace_the_next_turn() {
    let (mut g, h) = acting(Cantor);
    let rng = g.rng;
    assert_eq!(g.stance(1), Some(marks::Stance::Power(Rigor)));
    assert_eq!(g.rng, rng);
    let mut second = acting(Cantor).0.units.pop().unwrap();
    second.at[0] = 80.;
    g.units.push(second);
    assert!(g.enemy_disciplines(&h, 1));
    assert!(g.units[1].hostile().raised(Rigor));
    assert!(g.units[1].acted);
    assert_eq!(g.stance(1), Some(marks::Stance::Open));
    assert!(!g.enemy_disciplines(&h, 1));
    assert!(!g.enemy_disciplines(&h, 2));
    assert!(!g.hero().acted);
}

#[test]
fn command_checks_the_actual_leader_blood_and_eye_contact_and_cannot_cross_a_locked_gate() {
    use crate::gate::doors::{Access, Leaf};
    let (mut g, h) = acting(GioFist);
    g.campaign.journey.vitae.as_mut().unwrap().generation = 7;
    let seed = g.rng;
    assert!(!g.enemy_disciplines(&h, 1));
    g.campaign.journey.vitae.as_mut().unwrap().generation = 8;
    g.units[0].condition.facing = [-1., 0.];
    assert!(!g.enemy_disciplines(&h, 1));
    g.units[0].condition.facing = [1., 0.];
    g.map.doors.push(Leaf {
        key: 500,
        handle: 500,
        access: Access::Switch,
        pivot: false,
        lo: [9., -40., -60.],
        hi: [11., 40., 110.],
        moving: 0,
    });
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.rng, seed);
    g.map.doors.clear();
    assert!(g.enemy_disciplines(&h, 1));
    assert!(g.units[1].hostile().raised(Command));
    assert_ne!(g.rng, seed);
}

/// DA20 p. 357. Powers over the mind have it harder, the others do not.
#[test]
fn a_mind_in_frenzy_is_hard_to_command() {
    use super::cast::Casting;
    use crate::gate::frenzy::{Spur, tests::loose};
    let hard = |g: &Gate, gift: Gift| match g.prepare_gift(1, gift) {
        Some(Casting::Roll { difficulty, .. }) => difficulty,
        _ => panic!("{gift:?} rolls"),
    };
    let (mut g, _h) = acting(GioFist);
    let before = [Command, Fear, Awe, Rigor, Call].map(|x| hard(&g, x));
    loose(&mut g, Spur::Wound, 1);
    let wild = [Command, Fear, Awe, Rigor, Call].map(|x| hard(&g, x));
    for n in 0..3 {
        assert_eq!(wild[n], (before[n] + 2).min(10));
    }
    assert_eq!(wild[3..], before[3..]);
}

#[test]
fn rigor_mortis_has_a_resist_roll_and_does_not_remove_stationary_options() {
    let mut cases = [false; 3];
    for seed in 1..160 {
        let (mut g, h) = acting(Cantor);
        g.rng = seed;
        let before = g.profile(0).attack_pool(Attack::Strike);
        assert!(g.enemy_choice(&h));
        g.turn = 0;
        g.phase = Phase::Player;
        g.timer = 0;
        let m = g.hero().hostile();
        if m.spell.is_none() {
            cases[usize::from(m.protection > 0)] = true;
            continue;
        }
        cases[2] = true;
        let penalty = m.spell.unwrap().dice;
        assert!(m.locked() && !g.movable());
        assert!(!g.usable(Action::Sprint));
        assert!(!g.usable(Action::Guide));
        assert!(g.binding_hint().contains("1 Willpower"));
        assert_eq!(g.profile(0).attack_pool(Attack::Strike) + penalty, before);
        assert!(g.can_plan(Plan::Single(Attack::Strike)));
        assert!(g.blood_reason(Power::Potence).unwrap().contains("Rigor"));
        let wp = g.campaign.willpower;
        assert!(g.can_plan(Plan::Will));
        g.declare(&h, Plan::Will);
        assert_eq!(g.campaign.willpower, wp - 1);
        assert!(g.movable());
        assert!(!g.hero().hostile().locked());
        assert_eq!(g.blood_reason(Power::Potence), None);
        assert!(!g.can_plan(Plan::Will));
        if cases == [true; 3] {
            break;
        }
    }
    assert_eq!(cases, [true; 3]);
}

#[test]
fn acting_early_does_not_skip_the_next_turn_or_permit_a_second_lock() {
    let (mut g, h) = acting(Cultist);
    assert!(
        !g.enemy_disciplines(&h, 1),
        "Do not try to halt a foe in reach"
    );
    g.units[1].at[0] = 4. * METRE;
    g.units[1].condition.intent = Intent::Guard;
    g.units[0].acted = true;
    assert!(g.enemy_disciplines(&h, 1));
    let state: Hostile =
        serde_json::from_str(&serde_json::to_string(g.hero().hostile()).unwrap()).unwrap();
    assert!(state.valid() && state.threatens());
    let mut m = state;
    m.next_round();
    assert!(m.threatens());
    m.next_round();
    assert!(!m.bound() && m.protection > 0);
    m.next_round();
    assert_eq!(m.protection, 0);
    g.units[1].condition.powers.next_round();
    g.units[1].at[0] = 38.;
    g.units[1].acted = false;
    g.units[0].acted = false;
    g.phase = Phase::Enemy;
    g.timer = 0;
    g.enemy_attack(&h);
    assert!(!g.hero().hostile().bound());
    assert!(g.hero().hostile().protection > 0);
}

#[test]
fn scales_soak_claws_at_five_but_flame_never_uses_stamina() {
    let (mut g, h) = acting(Cobra);
    g.units[1].f.wounds = 1;
    let mut attacker = g.hero().f;
    attacker.weapon = Weapon::Feral;
    let old = g.profile(1);
    let claws = Attack::Strike;
    assert!(!g.enemy_disciplines(&h, 1));
    let scaled = g.profile(1);
    assert!(scaled.mods.serpent_skin);
    assert_eq!(
        claws.soak_pool(attacker, scaled),
        claws.soak_pool(attacker, old) + scaled.stamina
    );
    assert_eq!(claws.soak_difficulty(scaled), 5);
    assert_eq!(claws.soak_difficulty(old), 6);
    assert_eq!(Attack::Jet.soak_difficulty(scaled), 6);
    assert_eq!(Attack::Jet.soak_pool(attacker, scaled), scaled.fortitude);
    assert_eq!(Attack::Water.soak_pool(attacker, scaled), 0);
    assert_eq!(g.units[1].blood, Cobra.blood() - 1);
    g.units[1].hostile_mut().next_round();
    assert!(g.profile(1).mods.serpent_skin);
    g.units[1].hostile_mut().next_round();
    assert!(!g.profile(1).mods.serpent_skin);
}

#[test]
fn temple_guard_telegraphs_the_maw_after_a_normal_opening() {
    let (mut g, h) = acting(SerpentBlade);
    g.round = 1;
    let blood = g.units[1].blood;
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.profile(1).weapon, Weapon::Sword);
    assert_eq!(g.units[1].blood, blood);
    g.round = 2;
    assert_eq!(g.ready_gift(1), Some(Maw));
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.profile(1).weapon, Weapon::Feral);
    assert_eq!(g.units[1].blood, blood - 1);
}

#[test]
fn blood_is_finite_and_paid_buffs_cannot_be_bought_twice_or_chain_on_ambush() {
    let (mut g, h) = acting(SerpentBlade);
    g.units[1].blood = 1;
    assert!(!g.enemy_disciplines(&h, 1));
    assert!(!g.units[1].hostile().raised(Maw));
    g.units[1].blood = 3;
    g.rules.enemy_ambush = Some((1, true));
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.units[1].blood, 3);
    g.rules.enemy_ambush = None;
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.profile(1).weapon, Weapon::Feral);
    assert_eq!(g.maneuver(), Attack::Strike);
    assert_eq!(g.profile(1).damage, g.units[1].f.strength);
    let saved = &g.units[1].condition.powers;
    let p: Powers = serde_json::from_str(&serde_json::to_string(saved).unwrap()).unwrap();
    assert!(p.valid(g.units[1].f, true));
    g.units[1].condition.powers = p;
    assert!(!g.enemy_disciplines(&h, 1));
    g.units[1].condition.powers.next_round();
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.units[1].blood, 2);
    assert_ne!(g.profile(1).weapon, Weapon::Feral);
}

#[test]
fn physical_gifts_buy_one_legal_effect_and_never_combine_with_mending() {
    for (role, gift) in [
        (BlackKnight, Endurance),
        (GioBat, Might),
        (RedKnight, Speed),
    ] {
        let (mut g, h) = acting(role);
        let bp = g.units[1].blood;
        g.units[1].f.wounds = 1;
        if gift == Endurance {
            g.enemy_soak(1, Attack::Jet);
            assert!(!g.profile(1).mods.active_fortitude);
            g.enemy_soak(1, Attack::Strike);
            assert!(g.profile(1).mods.active_fortitude);
        } else {
            g.enemy_physical(&h, 1, Attack::Strike);
        }
        assert!(g.units[1].hostile().raised(gift), "{role:?}");
        if gift == Might {
            assert_eq!(g.profile(1).automatic_strength(), 1);
        }
        if gift == Speed {
            assert_eq!(g.profile(1).celerity, 0);
            assert!(g.grant_speed_action());
            assert!(g.units[1].condition.powers.late);
            assert!(!g.enemy_choice(&h));
            assert!(!g.grant_speed_action());
        }
        g.units[1].condition.intent = Intent::Mend;
        g.units[1].f.wounds = 3;
        g.enemy_choice(&h);
        assert_eq!(g.units[1].blood, bp - 1);
    }
}

#[test]
fn giovanni_choose_a_wisp_or_temporary_pain_relief_without_another_lock() {
    let (mut g, h) = acting(GioPipe);
    let enemy = &mut g.units[1];
    enemy.f.wounds = enemy.f.boxes(2);
    assert_eq!(g.profile(1).penalty(), 1);
    let blood = g.units[1].blood;
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.profile(1).penalty(), 0);
    assert_eq!(g.units[1].blood, blood);
    g.units[1].hostile_mut().next_round();
    g.units[1].hostile_mut().next_round();
    assert_eq!(g.profile(1).penalty(), 1);
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.profile(1).penalty(), 1);
    let mut cases = [false; 2];
    for seed in 1..64 {
        let (mut g, h) = acting(GioRifle);
        g.units[1].at[0] = 10. * METRE;
        g.rng = seed;
        let before = g.profile(0).mods.difficulty;
        assert!(g.enemy_disciplines(&h, 1));
        assert_eq!(g.units[1].blood, GioRifle.blood() - 1);
        assert!(!g.hero().hostile().bound());
        let present = g.hero().hostile().spell.is_some();
        cases[usize::from(present)] = true;
        assert_eq!(g.profile(0).mods.difficulty, before + u8::from(present));
        if cases == [true; 2] {
            break;
        }
    }
    assert_eq!(cases, [true; 2]);
}

#[test]
fn shadow_play_spends_the_ghouls_only_point_for_real_ranged_cover() {
    let (mut archer, h) = acting(BowGhoul);
    archer.units[1].at[0] = 4. * METRE;
    assert!(!archer.enemy_disciplines(&h, 1));
    assert!(archer.profile(1).mods.shadow_play);
    assert!(!archer.units[1].acted);

    let (mut g, h) = acting(SwordGhoul);
    g.units[1].at[0] = 4. * METRE;
    assert_eq!(g.units[1].blood, 1);
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.units[1].blood, 1);
    g.campaign.bag.ranged = true;
    let attacker = g.profile(0);
    let victim = g.profile(1);
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.units[1].blood, 0);
    assert!(!g.units[1].acted);
    let under_cover = g.profile(1);
    assert!(under_cover.mods.shadow_play);
    for a in [Attack::Shot, Attack::Strike, Attack::Punch] {
        assert_eq!(
            a.difficulty(attacker, under_cover),
            a.difficulty(attacker, victim) + u8::from(a.ranged())
        );
    }
    assert!(dice::difficulty_source(Attack::Shot, attacker, under_cover).contains("Shadow Play"));
    g.units[1].hostile_mut().next_round();
    assert!(g.profile(1).mods.shadow_play);
    assert!(!g.enemy_disciplines(&h, 1));
    assert_eq!(g.units[1].hostile().used, [Shadow]);
    g.units[1].at[0] = 38.;
    g.enemy_physical(&h, 1, Attack::Strike);
    assert!(!g.units[1].hostile().raised(Might));
    g.units[1].condition = Default::default();
    assert!(!g.profile(1).mods.shadow_play);
}
