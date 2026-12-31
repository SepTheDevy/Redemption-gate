//! A closer look tells what is known, and nothing else.
use super::super::proof::{company, sound};
use super::*;

#[test]
fn a_foe_shows_what_the_old_window_told() {
    let g = company();
    for i in g.team()..g.units.len() {
        let d = g.dossier(i);
        figures(&d).into_iter().for_each(sound);
        let f = g.profile(i);
        let blow = g.offense(i, Attack::Strike, HERO);
        assert_eq!(d.name, Fact::Known(g.units[i].name()));
        let traits: Vec<f32> = d
            .traits
            .known()
            .unwrap()
            .iter()
            .map(|t| t.worth.total())
            .collect();
        assert_eq!(
            traits,
            [f.strength, f.dex, f.stamina, f.wits, f.brawl].map(f32::from)
        );
        let total = |x: &Fact<Figure>| x.known().unwrap().worth.total();
        assert_eq!(
            total(&d.attack),
            f32::from(blow.attack_pool(Attack::Strike))
        );
        assert_eq!(
            total(&d.soak[1]),
            f32::from(f.soak(Damage::Lethal, 0, false))
        );
        assert_eq!(total(&d.walk), g.walk_metres(i));
        let harm = d.harm.known().unwrap().as_ref().unwrap();
        assert_eq!(
            harm.worth.total(),
            f32::from(Attack::Strike.damage_pool(blow, 1))
        );
        // What the old window kept to itself.
        assert_eq!(d.weapon, Fact::Unknown);
        assert_eq!([&d.soak[0], &d.soak[2]], [&Fact::Unknown; 2]);
        for x in figures(&d) {
            let secret = [WEAPON, vtm_game::rpg::dark_ages::GEAR, "Melee"];
            assert!(x.parts.iter().all(|p| !secret.contains(&&*p.name)), "{x:?}");
        }
        assert!(d.habit.known().unwrap().is_some());
    }
}

#[test]
fn a_foe_with_powers_does_not_say_what_it_is() {
    let mut g = company();
    g.units
        .push(Unit::new(50, 500, Kind::Rat, [90., 0., 0.], 0));
    g.hud.views.visible.push(true);
    let f = &mut g.units.last_mut().unwrap().f;
    (f.potence, f.celerity, f.fortitude, f.vampire) = (0, 0, 0, false);
    let mut told = [0; 2];
    for i in g.team()..g.units.len() {
        let u = &g.units[i];
        let powers = !u.discipline_ranks().is_empty();
        let nature = g.dossier(i).nature;
        assert_eq!(nature == Fact::Unknown, powers, "{} {nature:?}", u.name());
        told[usize::from(powers)] += 1;
    }
    assert!(told.iter().all(|&n| n > 0), "{told:?}");
}

#[test]
fn a_foe_out_of_sight_keeps_its_troubles_to_itself() {
    let mut g = company();
    let i = g.team();
    g.units[i].thought_mut().sight = 2;
    g.units[i].rites_mut().bent = 2;
    let names = |g: &Gate| -> Vec<String> {
        let d = g.dossier(i);
        let all = figures(&d).into_iter().flat_map(|f| f.parts.clone());
        all.map(|p| p.name.into_owned()).collect()
    };
    let causes = |list: Vec<String>| -> usize {
        let is = |n: &&String| Cause::ALL.iter().any(|c| c.label() == *n);
        list.iter().filter(is).count()
    };
    assert!(causes(names(&g)) > 0, "{:?}", names(&g));
    let near = g.dossier(i);
    g.hud.views.visible[i] = false;
    assert_eq!(causes(names(&g)), 0, "{:?}", names(&g));
    // The numbers stay the same. Only their reasons are gone.
    let far = g.dossier(i);
    let worth = |d: &Dossier| -> Vec<Worth> { figures(d).iter().map(|f| f.worth).collect() };
    assert_eq!(worth(&near), worth(&far));
    figures(&far).into_iter().for_each(sound);
}

#[test]
fn a_member_has_no_secrets() {
    let g = company();
    for i in 0..g.team() {
        let d = g.dossier(i);
        figures(&d).into_iter().for_each(sound);
        assert!(d.weapon.known().is_some() && d.soak.iter().all(|s| s.known().is_some()));
        assert_eq!(d.habit, Fact::Known(None));
        assert_eq!(d.aim, Fact::Known(None));
    }
}

#[test]
fn who_hides_stays_unknown() {
    let mut g = company();
    let i = g.team();
    // Out of sight, but met before.
    g.hud.views.visible[i] = false;
    let d = g.dossier(i);
    assert!(d.name.known().is_some() && d.health.known().is_some());
    assert_eq!(
        (&d.states, &d.aim, &d.distance),
        (&Fact::Unknown, &Fact::Unknown, &Fact::Unknown)
    );
    // Hidden by a power, even when it stands in plain view.
    g.hud.views.visible[i] = true;
    g.units[i].condition.powers.veil = true;
    assert!(g.units[i].unseen());
    let d = g.dossier(i);
    assert!(figures(&d).is_empty());
    assert_eq!((&d.name, &d.deed), (&Fact::Unknown, &Fact::Unknown));
    assert_eq!((&d.powers, &d.nature), (&Fact::Unknown, &Fact::Unknown));
}

#[test]
fn a_plan_names_its_victim_and_its_reason() {
    use pack::{Duty, Job, Scheme};
    let mut g = company();
    let i = g.team();
    let whom = g.units[2].person;
    let duty = |job, scheme, planned| Duty {
        round: 3,
        since: 3,
        strong: 3,
        scheme,
        job,
        planned,
        hero: whom,
        ward: None,
    };
    for (job, scheme, planned) in [
        (Job::Strike, Scheme::Press, true),
        (Job::Strike, Scheme::Isolate, true),
        (Job::Strike, Scheme::Press, false),
        (Job::Pin, Scheme::Press, true),
        (Job::Block, Scheme::Isolate, true),
        (Job::Cover, Scheme::Withdraw, true),
    ] {
        g.units[i].condition.duty = Some(duty(job, scheme, planned));
        let aim = g.aim_of(i).unwrap();
        assert_eq!(Some(aim.text.clone()), g.plan_text(i));
        assert_eq!(aim.whom, whom, "{aim:?}");
        assert!(!aim.why.is_empty());
    }
    g.units[i].condition.duty = Some(duty(Job::Retreat, Scheme::Withdraw, true));
    assert_eq!(g.aim_of(i).unwrap().whom, None);
    // Fury comes before the plan, and it has another reason.
    g.units[i].condition.nerve.fury = 3;
    assert_eq!(g.aim_of(i).unwrap().why, "One of its own has fallen.");
    g.units[i].acted = true;
    assert_eq!(g.dossier(i).aim, Fact::Known(None));
}

#[test]
fn states_say_how_long_they_last() {
    let mut g = company();
    let i = g.team();
    let (round, next) = (g.round, g.round + 1);
    let c = &mut g.units[i].condition;
    c.unbalanced = next;
    c.disarmed = true;
    c.powers.magic.awe = Some((Person::Christof, 2));
    g.units[i].wild_mut().pacified = 3;
    let list = g.states_of(i);
    let left = |name: &str| list.iter().find(|s| s.name == name).unwrap().lasts;
    assert!(g.units[i].condition.unbalanced_in(next));
    assert_eq!(left("Unbalanced"), Lasts::Next);
    assert_eq!(left("Disarmed"), Lasts::Fight);
    assert_eq!(left(discipline::Art::Awe.label()), Lasts::Rounds(2));
    assert_eq!(left(discipline::Art::Song.label()), Lasts::Rounds(3));
    assert!(
        list.iter()
            .all(|s| !s.text.is_empty() && !s.icon.is_empty())
    );
    assert_eq!(g.round, round);
    let effects = g.foe_effects(i);
    assert_eq!(list.len(), effects.len());
}

#[test]
fn the_last_deed_belongs_to_this_fight() {
    let mut g = company();
    let i = g.team();
    let last = |g: &Gate| g.dossier(i).deed.known().cloned().unwrap();
    assert_eq!(last(&g), None);
    let roll = vtm_game::rpg::dark_ages::Roll::default();
    // An older fight went on for longer.
    g.round = 7;
    g.record_test(i, "Older deed", &roll, 6, String::new(), "");
    g.round = 2;
    assert_eq!(last(&g), None);
    g.record_test(i, "First deed", &roll, 6, String::new(), "");
    g.record_test(HERO, "Somebody else", &roll, 6, String::new(), "");
    g.round = 3;
    let d = last(&g).unwrap();
    assert_eq!((d.round, &*d.action), (2, "First deed"));
    g.record_test(i, "Second deed", &roll, 6, String::new(), "");
    assert_eq!(last(&g).unwrap().action, "Second deed");
    // Outside of a fight nothing is told.
    g.round = 0;
    assert_eq!(last(&g), None);
}
