//! Every moment of a fight with relics can be saved, and a record no fight
//! could leave is refused.
use super::*;
use Item::*;
use resume::tests::reloaded;

const DEAD: [Kind; 2] = [
    Kind::Resident(Resident::BoneSword),
    Kind::Resident(Resident::Corpse),
];
const WALL: &str = "is driven into the wall";

#[test]
fn a_save_keeps_what_the_relics_remember_of_a_fight() {
    let (mut g, h) = fight(&DEAD);
    reloaded(&mut g);
    for item in [Femur, Wraps, LongCount, GiantsBlood] {
        wear(&mut g, &h, 0, item);
        reloaded(&mut g);
    }
    for item in [HeartShield, Manipulation] {
        wear(&mut g, &h, 1, item);
        reloaded(&mut g);
    }
    assert!(g.earn(0, Femur, 2, false) && g.earn(1, HeartShield, 3, true));
    g.units[3].acted = true;
    assert!(g.rob(2, WALL) && g.rob(3, WALL));
    // Off with the bone. Its price is in the save as well.
    g.act(&h, Action::Item(Femur));
    g.units[HERO].acted = false;
    let all = |g: &Gate| {
        let of = |u: &Unit| u.condition.relics.clone();
        g.units.iter().map(of).collect::<Vec<_>>()
    };
    for turn in [0, 1] {
        if turn == 1 {
            g.take_control(1);
        }
        g.turn = turn;
        let before = all(&g);
        reloaded(&mut g);
        assert_eq!(all(&g), before);
        assert!(!g.may_earn(0) && !g.may_earn(1) && !g.may_rob(2) && !g.may_rob(3));
        assert!(g.burdened(turn, Femur) && !g.relic(turn, Femur));
        assert_eq!(g.rules_of(turn).queue[0].relic, Some(Femur));
        assert_eq!(g.rules_of(1 - turn).queue[0].relic, Some(HeartShield));
    }
}

#[test]
fn a_fight_without_relics_writes_nothing_about_them() {
    let (mut g, _) = fight(&DEAD);
    g.rules.queue.push_back(tactics::Follow {
        attack: Attack::Strike,
        step: 2,
        target: 2,
        fixed: false,
        forecast: None,
        relic: None,
    });
    let text = String::from_utf8(g.turn_snapshot().unwrap()).unwrap();
    assert!(text.contains("\"queue\":[{\"attack\""));
    // The story has a flag of that name, which has nothing to do with these.
    assert!(!text.contains("\"relic\":") && !text.contains("\"relics\":{"));
}

#[test]
fn a_record_that_no_fight_could_leave_is_refused() {
    assert!(State::default().valid(0, true) && State::default().valid(0, false));
    let hero = State {
        earned: 2,
        swung: 1,
        kept: 2,
        early: 1,
        price: vec![Femur, LongCount],
        ..Default::default()
    };
    assert!(hero.valid(2, true));
    assert!(!hero.valid(2, false) && !hero.valid(0, true));
    let wrong: [fn(&mut State); 11] = [
        |s| s.earned = 3,
        |s| s.swung = 3,
        |s| s.early = 3,
        // A turn that goes on is one of this round, and a relic gave it.
        |s| s.kept = 1,
        |s| s.earned = 1,
        |s| s.price.push(Femur),
        |s| s.price.push(Sword),
        |s| s.passed = Some(Person::Wilhem),
        |s| s.ward.fooled = 1,
        |s| s.tricks.shoved = 1,
        |s| s.steel.blade = Some(Person::Wilhem),
    ];
    for (n, change) in wrong.into_iter().enumerate() {
        let mut s = hero.clone();
        change(&mut s);
        assert!(!s.valid(2, true), "{n}");
    }
    let mut foe = State {
        passed: Some(Person::Wilhem),
        ..Default::default()
    };
    foe.ward.fooled = 2;
    foe.tricks.shoved = 1;
    foe.steel.bled = 1;
    foe.steel.blade = Some(Person::Christof);
    assert!(foe.valid(2, false) && !foe.valid(1, false) && !foe.valid(2, true));
    for change in [
        |s: &mut State| s.ward.guarded = 1,
        |s: &mut State| s.steel.lasted = 1,
        |s: &mut State| s.earned = 1,
        |s: &mut State| s.price.push(Femur),
    ] {
        let mut s = foe.clone();
        change(&mut s);
        assert!(!s.valid(2, false));
    }
}
