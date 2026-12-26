//! A plan changes nothing until it is confirmed, and then exactly once.
use super::super::proof::{company, sound};
use super::*;
use training::enemy_xp;

/// The company between two fights with experience to spend.
fn rested() -> Gate {
    let mut g = company();
    // The companions begin to learn in Prague.
    g.campaign.journey.room = prague::Room::Place(0);
    for (n, floor) in (1..).zip(&mut g.campaign.floors) {
        floor.defeated = (0..=255).filter(|&key| enemy_xp(n, key) > 0).collect();
    }
    for m in &mut g.campaign.party.others {
        m.vitality = None;
    }
    let team = g.team();
    g.units.truncate(team);
    for u in &mut g.units {
        u.engaged = false;
    }
    g.order.clear();
    g.target = None;
    g.round = 0;
    g.phase = Phase::Explore;
    g.startup = false;
    g
}
fn handle() -> Handle {
    Handle(crate::live::Live::new(Default::default()))
}
fn open(g: &Growth) -> Vec<usize> {
    let open = g.lessons.iter().filter(|l| l.standing == Standing::Open);
    open.map(|l| l.slot).collect()
}

#[test]
fn a_plan_is_paid_once_by_its_owner() {
    let h = handle();
    let mut g = rested();
    for i in 0..g.team() {
        let who = g.units[i].person.unwrap();
        let others: Vec<u32> = (0..g.team()).map(|k| g.sheet_of(k).spent_xp()).collect();
        let had = g.sheet_of(i).available_xp();
        let mut plan = StudyPlan::new(who);
        let first = g.growth(&plan).unwrap();
        assert_eq!(
            (first.left, first.cost, first.why),
            (had, 0, None),
            "{who:?}"
        );
        // Take the first open dot until two are planned.
        for _ in 0..2 {
            let slot = open(&g.growth(&plan).unwrap())[0];
            g.plan_dot(&mut plan, slot).unwrap();
        }
        let planned = g.growth(&plan).unwrap();
        assert_eq!(planned.left + planned.cost, had);
        let prices = planned
            .lessons
            .iter()
            .filter(|l| l.standing == Standing::Planned);
        assert_eq!(prices.map(|l| l.price).sum::<u32>(), planned.cost);
        // Planning alone spends nothing.
        assert_eq!(g.sheet_of(i).available_xp(), had);
        let slots = plan.slots().to_vec();
        assert_eq!(g.commit_plan(&h, &mut plan), Ok(planned.cost));
        assert!(plan.is_empty());
        assert_eq!(g.sheet_of(i).available_xp(), planned.left);
        assert!(g.sheet_of(i).valid_training());
        assert_eq!(g.sheet_of(i).party.lead, who);
        // A second click finds nothing to buy.
        assert!(g.commit_plan(&h, &mut plan).is_err());
        assert_eq!(g.sheet_of(i).available_xp(), planned.left);
        // The same dot is taught once in a chapter.
        for slot in slots {
            assert!(g.plan_dot(&mut plan, slot).is_err());
        }
        for k in (0..g.team()).filter(|&k| k != i) {
            assert_eq!(g.sheet_of(k).spent_xp(), others[k], "{who:?} paid for {k}");
        }
        assert_eq!(g.campaign.party.lead, g.units[HERO].person.unwrap());
    }
}

#[test]
fn nobody_spends_more_than_there_is() {
    let g = rested();
    for i in 0..g.team() {
        let mut plan = StudyPlan::new(g.units[i].person.unwrap());
        let had = g.sheet_of(i).available_xp();
        let mut last = had;
        // Buy whatever is offered until nothing is.
        while let Some(&slot) = open(&g.growth(&plan).unwrap()).last() {
            let price = {
                let now = g.growth(&plan).unwrap();
                now.lessons.iter().find(|l| l.slot == slot).unwrap().price
            };
            g.plan_dot(&mut plan, slot).unwrap();
            let left = g.growth(&plan).unwrap().left;
            assert_eq!(left + price, last);
            last = left;
        }
        let end = g.growth(&plan).unwrap();
        assert!(end.cost <= had);
        for l in &end.lessons {
            if let Standing::Closed(why) = l.standing {
                assert!(!why.is_empty());
                assert!(g.plan_dot(&mut plan.clone(), l.slot).is_err());
            }
        }
        // Undo gives everything back, step by step.
        while plan.undo().is_some() {
            let left = g.growth(&plan).unwrap().left;
            assert!(left > last);
            last = left;
        }
        assert_eq!(last, had);
    }
}

#[test]
fn a_dot_shows_what_it_changes() {
    let mut g = rested();
    g.campaign.bag.add(Item::Dagger, 1);
    let mut plan = StudyPlan::new(g.units[HERO].person.unwrap());
    let growth = g.growth(&plan).unwrap();
    let mut useful = 0;
    for l in &growth.lessons {
        for s in &l.shifts {
            sound(&s.before);
            sound(&s.after);
            assert!((1..=60).contains(&s.name.chars().count()), "{s:?}");
            assert_ne!(s.before.worth, s.after.worth);
        }
        if l.standing == Standing::Open {
            assert!(
                !l.shifts.is_empty() || l.opens.is_some(),
                "{} is idle",
                l.name
            );
            useful += 1;
        }
    }
    assert!(useful > 0);
    // What was promised is what the fighter rolls after the purchase.
    let slot = open(&growth)[0];
    let promised = growth
        .lessons
        .iter()
        .find(|l| l.slot == slot)
        .unwrap()
        .shifts
        .clone();
    g.plan_dot(&mut plan, slot).unwrap();
    g.commit_plan(&handle(), &mut plan).unwrap();
    let real = g.study_numbers(HERO, &g.campaign);
    for s in promised {
        let (_, now) = real.iter().find(|n| n.0 == s.name).unwrap();
        assert_eq!(now.worth, s.after.worth, "{}", s.name);
    }
}

#[test]
fn a_plan_keeps_its_owner_and_waits_for_a_quiet_moment() {
    let h = handle();
    let mut g = rested();
    let mut nobody = StudyPlan::default();
    assert!(g.growth(&nobody).is_none());
    assert!(g.commit_plan(&h, &mut nobody).is_err());
    let mut plan = StudyPlan::new(g.units[1].person.unwrap());
    let slot = open(&g.growth(&plan).unwrap())[0];
    g.plan_dot(&mut plan, slot).unwrap();
    g.phase = Phase::Player;
    assert!(g.growth(&plan).unwrap().why.is_some());
    assert!(g.commit_plan(&h, &mut plan).is_err());
    // A refused plan is still there.
    assert_eq!(plan.slots(), [slot]);
    // The same dot was bought somewhere else, so only the other one is left.
    let other = open(&{
        g.phase = Phase::Explore;
        g.growth(&plan).unwrap()
    })[0];
    g.plan_dot(&mut plan, other).unwrap();
    assert!(g.trim_plan(&mut plan));
    let mut same = StudyPlan::new(g.units[1].person.unwrap());
    g.plan_dot(&mut same, slot).unwrap();
    // A lesson takes the action of an exploration turn.
    g.rules.stepping = true;
    g.commit_plan(&h, &mut same).unwrap();
    assert!(g.growth(&plan).is_none() && g.commit_plan(&h, &mut plan).is_err());
    assert!(!g.trim_plan(&mut plan));
    assert_eq!(plan.slots(), [other]);
    assert!(g.growth(&plan).unwrap().why.is_some());
    assert!(g.commit_plan(&h, &mut plan).is_err());
    g.units[HERO].acted = false;
    assert_eq!(g.growth(&plan).unwrap().why, None);
    // Its owner has left the party.
    g.phase = Phase::Explore;
    g.campaign.party.others.remove(0);
    let spent = g.campaign.spent_xp();
    assert!(g.commit_plan(&h, &mut plan).is_err());
    assert_eq!(g.campaign.spent_xp(), spent);
}
