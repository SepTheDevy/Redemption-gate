//! Matched-seed policy checks. Same sword, starting blood, rolls and
//! opponent. The only player choice that changes is paying for powers.
use super::super::vitae::{Power, Vitae};
use super::*;

#[derive(Default)]
struct Sample {
    wins: u32,
    turns: u32,
    wounds: u32,
    payments: u32,
    enemies: u32,
    late: u32,
}

fn trial(
    h: &Handle,
    role: Resident,
    double: bool,
    active: bool,
    weapon: Weapon,
    seed: u64,
    stats: &mut Sample,
) {
    let mut c = Campaign::starting(true, double, Level::Standard);
    let mut v = Vitae::christof(true);
    v.instructed = true;
    v.pool = 9;
    v.celerity = 2;
    v.potence = 2;
    c.journey.vitae = Some(v);
    // The standard loadout already has a sword. Equipping it twice
    // toggles it off. Assert the actual weapon used in each trial.
    c.bag.sheathed = weapon == Weapon::Unarmed;
    let mut g = Gate::new(seed, c, None);
    g.map = nav::Map::practice_floor();
    g.hud.views.visible = vec![true; 2];
    let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    assert_eq!(hero.f.weapon, weapon);
    hero.person = Some(Person::Christof);
    hero.condition.facing = [1., 0.];
    hero.engaged = true;
    let mut foe = Unit::new(2, 2, Kind::Resident(role), [40., 0., 0.], 0);
    foe.assign(Role::Resident(role), &g.campaign);
    foe.condition.facing = [-1., 0.];
    foe.engaged = true;
    g.units = vec![hero, foe];
    g.target = Some(1);
    g.blood_bar();
    g.round_start();
    g.activate();
    for _ in 0..800 {
        if g.walk.is_some() {
            g.advance(h, 10000);
            continue;
        }
        if g.give_in(h) {
            continue;
        }
        match g.phase {
            Phase::Explore | Phase::Defeat => {
                stats.wins += u32::from(g.phase == Phase::Explore);
                stats.turns += g.campaign.rounds;
                stats.wounds += u32::from(g.hero().f.wounds);
                stats.enemies += g.units[1].hostile().used.len() as u32;
                assert!(g.units[1].blood <= role.blood());
                return;
            }
            Phase::Enemy | Phase::Ally | Phase::Resolve => g.advance(h, 10000),
            Phase::Player if g.hero().acted => g.end_turn(),
            Phase::Player
                if g.rules.grip.is_some_and(|grip| grip.holder != HERO)
                    && g.can_plan(Plan::Escape) =>
            {
                g.declare(h, Plan::Escape)
            }
            Phase::Player if g.can_plan(Plan::Rise(false)) => g.declare(h, Plan::Rise(false)),
            Phase::React => g.enemy_swing(h),
            Phase::Player => {
                // Both policies can pay to fight through severe wounds.
                if g.hero().f.penalty() >= 5 && g.can_plan(Plan::Pain) {
                    g.declare(h, Plan::Pain);
                } else if g.hero().hostile().spell.is_some() && g.can_plan(Plan::Will) {
                    g.declare(h, Plan::Will);
                }
                if g.late_action() {
                    stats.late += 1;
                }
                if active && !g.late_action() {
                    for power in [Power::Potence, Power::Celerity] {
                        if g.usable(Action::Blood(power)) {
                            g.act(h, Action::Blood(power));
                            stats.payments += 1;
                        }
                    }
                }
                // A punch at full wound penalty may have no damage dice
                // against the undead. Use the real grapple -> bite sequence.
                let k = if weapon == Weapon::Unarmed
                    && g.units[1].f.vampire
                    && g.hero().f.penalty() >= 2
                {
                    [Attack::Bite, Attack::Clinch, Attack::Crush, Attack::Kick]
                        .into_iter()
                        .find(|&k| g.can_plan(Plan::Single(k)))
                        .unwrap_or_else(|| g.primary())
                } else {
                    g.primary()
                };
                if g.can_plan(Plan::Single(k)) {
                    g.attack(h, k);
                } else if g.can_plan(Plan::Single(Attack::Crush)) {
                    g.attack(h, Attack::Crush);
                } else {
                    g.end_turn();
                }
            }
        }
        if g.campaign.rounds > 80 {
            break;
        }
    }
    panic!(
        "Stalled against {role:?} {seed} active={active} double={double} {:?} {:?} {} wounds vs {} WP {} grip={:?}",
        g.phase,
        g.hero().f.wounds,
        g.note,
        g.units[1].f.wounds,
        g.campaign.willpower,
        g.rules.grip
    )
}

#[test]
#[ignore = "Run the longer Discipline matchup comparison with --include-ignored --nocapture."]
fn paired_disciplines() {
    use Resident::*;
    let h = Handle(crate::live::Live::new(Default::default()));
    for double in [false, true] {
        let mut totals = [0; 2];
        let mut seen = 0;
        for role in [
            Cantor,
            Stalker,
            RedKnight,
            BlackKnight,
            Magus,
            SerpentBlade,
            GioBat,
            TzimElder,
        ] {
            let mut rows = [Sample::default(), Sample::default()];
            for (index, stats) in rows.iter_mut().enumerate() {
                for seed in 1..=48 {
                    trial(&h, role, double, index == 1, Weapon::Sword, seed, stats);
                }
                totals[index] += stats.wins;
                seen += stats.enemies;
                println!(
                    "Power duel {double} {role:?} {index} wins {} turns {} wounds {} paid {} late {} enemy {}",
                    stats.wins,
                    stats.turns,
                    stats.wounds,
                    stats.payments,
                    stats.late,
                    stats.enemies
                );
            }
            assert_eq!(rows[0].payments + rows[0].late, 0);
            assert!(rows[1].payments > 0 && rows[1].late > 0);
        }
        assert!(seen > 0);
        assert!(totals[1] > totals[0], "{totals:?}");
    }
}

#[test]
#[ignore = "Check that severely wounded, unarmed characters can still finish a fight."]
fn unarmed_comeback() {
    let h = Handle(crate::live::Live::new(Default::default()));
    for role in [Resident::Cantor, Resident::SerpentBlade] {
        for active in [false, true] {
            let mut stats = Sample::default();
            for seed in 1..=48 {
                trial(&h, role, true, active, Weapon::Unarmed, seed, &mut stats);
            }
            println!(
                "Unarmed vs {role:?} active={active} wins {} turns {}",
                stats.wins, stats.turns
            );
        }
    }
}
