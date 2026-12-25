use super::*;
use crate::gate::tactics::Grip;

/// Christof and Wilhem in a fight with one foe. Christof has the first turn.
fn company() -> Gate {
    let mut c = Campaign::default();
    c.journey.vitae = Some(vitae::Vitae::christof(true));
    c.journey.story.fealty = 2;
    c.recruit_wilhem();
    let mut g = Gate::new(1, c, None);
    g.map = nav::Map::practice_floor();
    for i in 0..3 {
        let kind = if i < 2 {
            Kind::Christof
        } else {
            Kind::Szlachta
        };
        let mut u = Unit::new(15 + i as i32, 100 + i, kind, [40. * i as f32, 0., 0.], 0);
        if i < 2 {
            let c = g.campaign.sheet(i);
            u.person = Some(c.party.lead);
            u.f = Gate::equipped_fighter(&c, i as u8);
        }
        u.engaged = true;
        g.units.push(u);
    }
    g.order = vec![0, 1, 2];
    g.round = 1;
    g.phase = Phase::Player;
    g.remaining = g.hero().f.movement() * METRE;
    g.target = Some(2);
    g
}

#[test]
fn a_friend_is_never_offered_as_a_target() {
    let mut g = company();
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut offered = |i| {
        g.open_context(&h, i, (0, 0));
        g.context_rows()
            .iter()
            .any(|(_, a)| *a == Action::Choose(i))
    };
    assert!(offered(2), "the foe can be selected");
    assert!(!offered(1), "a companion cannot");
    assert!(g.can_select(2) && !g.can_select(1) && !g.can_select(HERO));
    // Waiting for a companion stays on the menu.
    g.open_context(&h, 1, (0, 0));
    assert!(
        g.context_rows()
            .iter()
            .any(|(_, a)| *a == Action::WaitFor(1))
    );
}

#[test]
fn the_heal_button_is_lit_only_when_an_elixir_can_be_drunk() {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.map = nav::Map::practice_floor();
    for (i, k) in [Kind::Christof, Kind::Szlachta].into_iter().enumerate() {
        let mut u = Unit::new(1 + i as i32, i, k, [40. * i as f32, 0., 0.], 0);
        u.engaged = true;
        g.units.push(u);
    }
    g.order = vec![0, 1];
    g.round = 1;
    g.phase = Phase::Player;
    g.campaign.bag.add(Item::Elixir, 1);
    g.units[HERO].f.wounds = 2;
    assert!(g.usable(Action::Heal));
    for clinch in [false, true] {
        g.rules.grip = Some(Grip {
            foe: 1,
            clinch,
            holder: 1,
        });
        let item = g.best_heal().unwrap();
        assert_eq!(g.usable(Action::Heal), g.item_reason(item).is_none());
        assert_eq!(g.usable(Action::Heal), !clinch);
    }
}

const GENERAL: &str = "Unavailable now. Check your turn, target and equipment.";

/// The hero carries one of everything that the moves below ask for.
fn armed() -> Gate {
    let mut g = company();
    let b = &mut g.campaign.bag;
    for i in [Item::Sword, Item::Bow, Item::Dagger, Item::Arrow] {
        b.add(i, 10);
        if !b.worn(i) {
            b.equip(i);
        }
    }
    b.ranged = false;
    g.units[HERO].f.weapon = Weapon::Sword;
    g.units[2].kind = Kind::Knight;
    g.units[2].f = KNIGHT;
    g.units[2].f.weapon = Weapon::Sword;
    g
}

#[test]
fn disarm_blames_the_weapons_only_when_one_is_missing() {
    let mut g = armed();
    let p = Plan::Single(Attack::Disarm);
    let weapons = "Both of you need a weapon in hand.";
    assert!(g.can_plan(p));
    g.units[HERO].acted = true;
    assert_eq!(g.plan_reason(p), GENERAL);
    g.units[HERO].acted = false;
    g.units[HERO].condition.prone = true;
    assert_eq!(g.plan_reason(p), "Stand first.");
    g.units[HERO].condition.prone = false;
    g.rules.grip = Some(Grip {
        foe: 2,
        clinch: true,
        holder: HERO,
    });
    assert_eq!(g.plan_reason(p), "Break free first.");
    g.rules.grip = None;
    g.units[2].condition.disarmed = true;
    assert!(!g.can_plan(p));
    assert_eq!(g.plan_reason(p), weapons);
    // A combination that begins with standing up still names the weapon.
    g.units[HERO].condition.prone = true;
    let mut s = series::Series::default();
    s.0[0] = Some(series::Step::Rise);
    s.0[1] = Some(series::Step::Attack(Attack::Disarm, Some(2)));
    assert_eq!(g.series_preview(s).err(), Some(weapons));
}

#[test]
fn a_refused_move_names_a_condition_only_when_it_is_missing() {
    let throw = Plan::Single(Attack::Throw);
    let shot = Plan::Single(Attack::Shot);
    let bypass = Plan::Single(Attack::Bypass);
    let block = Plan::Guard(Defense::Block(0));
    let all = [
        throw,
        shot,
        bypass,
        block,
        Plan::Single(Attack::Suppress),
        Plan::Single(Attack::Crush),
        Plan::Will,
        Plan::Reload(false),
        Plan::Dual,
        Plan::Aim,
        Plan::Run,
        Plan::Feint,
    ];
    let mut g = armed();
    g.units[HERO].acted = true;
    for p in all {
        assert!(!g.can_plan(p), "{p:?}");
        assert_eq!(g.plan_reason(p), GENERAL, "{p:?}");
    }
    let mut g = armed();
    g.units[HERO].condition.prone = true;
    for p in [bypass, block, Plan::Single(Attack::Strike)] {
        assert_eq!(g.plan_reason(p), "Stand first.", "{p:?}");
    }
    let mut g = armed();
    g.rules.grip = Some(Grip {
        foe: 2,
        clinch: false,
        holder: 2,
    });
    for p in [throw, shot, bypass, block, Plan::Dual, Plan::Run, Plan::Aim] {
        assert!(!g.can_plan(p), "{p:?}");
        assert_eq!(g.plan_reason(p), "Break free first.", "{p:?}");
    }
    let mut g = armed();
    g.campaign.willpower = 0;
    assert_eq!(g.plan_reason(Plan::Will), "No Willpower left.");
    assert_eq!(g.plan_reason(Plan::Pain), "No Willpower left.");
    g.campaign.willpower = 2;
    let wounds = "Ignore pain needs wounds that cost dice.";
    assert_eq!(g.plan_reason(Plan::Pain), wounds);
    g.rules.spent = true;
    let once = "Only one Willpower point each round.";
    assert_eq!(g.plan_reason(Plan::Will), once);
    // What is really missing is still named.
    let mut g = armed();
    g.units[HERO].f.weapon = Weapon::Sword;
    assert_eq!(
        g.plan_reason(throw),
        "Equip a spear or dagger before throwing."
    );
    while g.campaign.bag.take(Item::Arrow) {}
    assert_eq!(
        g.plan_reason(shot),
        "Equip a bow and carry arrows within shooting range."
    );
    assert_eq!(
        g.plan_reason(Plan::Reload(false)),
        "Check the magazine and spare rounds."
    );
    assert_eq!(
        g.plan_reason(Plan::Single(Attack::Crush)),
        "This requires a grapple."
    );
    g.units[2].f.armor = 0;
    assert_eq!(
        g.plan_reason(bypass),
        "Choose a location protected by armour to bypass it."
    );
}

#[test]
fn aim_run_diversion_and_quick_heal_say_what_stops_them() {
    let mut g = armed();
    g.vitae_mut(HERO).unwrap().instructed = true;
    assert!(g.can_plan(Plan::Aim) && g.can_plan(Plan::Run) && g.can_plan(Plan::Feint));
    let far = "The target has moved too far to aim at.";
    g.units[2].condition.last_moved = METRE * 7.5;
    assert!(!g.can_plan(Plan::Aim));
    assert_eq!(g.plan_reason(Plan::Aim), far);
    g.units[2].condition.last_moved = 0.;
    g.units[2].condition.moved = METRE * 7.5;
    assert_eq!(g.plan_reason(Plan::Aim), far);
    g.units[2].condition.moved = 0.;

    assert_eq!(g.plan_reason(Plan::Salve), "No wounds.");
    let most = g.hero().f.health();
    let bad = (1..most).find(|&w| {
        g.units[HERO].f.wounds = w;
        g.hero().f.wound_level() > 3
    });
    assert!(bad.is_some() && !g.can_plan(Plan::Run));
    assert_eq!(g.plan_reason(Plan::Run), "Too badly wounded to run.");
    g.units[HERO].f.wounds = most - 1;
    assert_eq!(g.profile(HERO).pool_for(5, false), 0);
    assert_eq!(g.plan_reason(Plan::Feint), "No dice left for a diversion.");

    // A mortal drinks an elixir instead.
    g.campaign.journey.vitae = None;
    g.units[HERO].f.wounds = 0;
    g.campaign.bag.add(Item::Minor, 1);
    assert_eq!(g.plan_reason(Plan::Salve), "Already at full health.");
    for i in [Item::Minor, Item::Elixir, Item::Major] {
        while g.campaign.bag.take(i) {}
    }
    assert_eq!(g.plan_reason(Plan::Salve), "None left in this pack.");
}
