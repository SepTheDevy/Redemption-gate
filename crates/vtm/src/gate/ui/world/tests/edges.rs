//! Cases at the edge of the table: what changes between two presses, and
//! people a press must not hurt.
use super::*;

#[test]
fn climbing_is_a_line_in_the_menu_of_a_slope() {
    // The key for it is Shift, and Shift only walks.
    let mut p = Play::new(Phase::Player, 200.);
    p.g.map = nav::Map::rooms(&[(-300., 0., 300.), (0., 200., 300.)], &[(0, 1, 0., 300.)]);
    let up = &mut p.g.map.faces[1];
    (up.corners[1][2], up.corners[2][2], up.centre[2]) = (100., 100., 50.);
    p.g.units[HERO].at = [-20., 0., 0.];
    p.g.units[1].at = [-250., 200., 0.];
    let lines = |p: &mut Play| p.g.menu_for(&p.h, Target::Ground([150., 0., 75.])).lines;
    let all = lines(&mut p);
    assert_eq!((all.len(), all[0].text.as_str()), (1, "Climb"));
    let Some(crate::gate::ui::menu::Does::Act(a)) = all[0].does else {
        panic!("no command");
    };
    assert_eq!(all[0].off, None);
    p.g.act(&p.h, a);
    assert!(p.g.hero().acted, "{}", p.g.note);
    let why = lines(&mut p)[0].off.clone();
    assert!(why.is_some(), "the action is gone");
}

/// A low floor and a ledge a metre and a half above it. People can drop down
/// from the ledge, and with `stairs` they can walk up as well.
fn ledge(stairs: bool) -> Play {
    let mut p = Play::new(Phase::Player, 200.);
    let rooms = [(-300., 0., 300.), (0., 200., 300.)];
    p.g.map = nav::Map::rooms(&rooms, &[(0, 1, 0., 300.)]);
    p.g.map.raise(1, 1.5 * METRE);
    if !stairs {
        p.g.map.one_way(1, 0);
    }
    p.g.units[HERO].at = [-20., 0., 0.];
    p.g.units[1].at = [-250., 200., 0.];
    p
}

#[test]
fn a_ledge_without_a_way_on_foot_is_climbed_without_a_key() {
    let top = Pointed {
        on: None,
        ground: Some(([100., 0., 1.5 * METRE], true)),
    };
    let climbs = |g: &Gate| g.walk.as_ref().is_some_and(|w| w.goal == Goal::Climb);
    let mut p = ledge(false);
    let aim = p.aim(top, NONE);
    assert_eq!((aim.deed, aim.works()), (Deed::Climb, true), "{aim:?}");
    assert!(aim.cost.action);
    // Shift only walks, and there is no way for that.
    let walk = p.aim(top, SHIFT);
    assert_eq!(
        (walk.deed, walk.reason()),
        (Deed::Walk, Some("No way there from here."))
    );
    // The same picture asks for nothing twice.
    let count = |p: &Play| {
        let w = &p.g.hud.world;
        w.search.count + w.climb.count
    };
    let before = count(&p);
    p.aim(top, NONE);
    assert_eq!(count(&p), before);
    p.press(top, NONE);
    assert!(p.g.hero().acted && (climbs(&p.g) || p.g.walk.is_none()));
    // Without the action it says so instead of "no way".
    p.g.walk = None;
    let why = p.aim(top, NONE);
    assert!(
        why.reason().is_some_and(|w| w.contains("action")),
        "{why:?}"
    );
}

#[test]
fn a_way_on_foot_is_never_turned_into_a_climb() {
    let top = Pointed {
        on: None,
        ground: Some(([100., 0., 1.5 * METRE], true)),
    };
    let mut p = ledge(true);
    let aim = p.aim(top, NONE);
    assert_eq!((aim.deed, aim.works()), (Deed::Walk, true), "{aim:?}");
    p.press(top, NONE);
    assert!(!p.g.hero().acted, "{}", p.g.note);
    // Down from the ledge people just walk.
    let mut p = ledge(false);
    p.g.units[HERO].at = [100., 0., 1.5 * METRE];
    assert_eq!(p.aim(floor(-100., 0.), NONE).deed, Deed::Walk);
}

#[test]
fn a_press_while_a_power_still_plays_is_done_afterwards() {
    let busy = |away| {
        let mut p = Play::new(Phase::Player, away);
        p.g.timer = 380;
        p
    };
    let mut p = busy(60.);
    assert_eq!(p.aim(FOE, NONE).answer, Answer::Later);
    p.press(FOE, NONE);
    assert!(!swinging(&p.g));
    assert!(p.until(2000, swinging), "{}", p.g.note);
    for (at, held) in [(floor(-100., 0.), NONE), (FOE, SHIFT), (FOE, NONE)] {
        let mut p = busy(280.);
        p.press(at, held);
        assert!(p.until(1000, |g| g.walk.is_some()), "{at:?} {}", p.g.note);
    }
    // A run has no action left and still takes a new way.
    let mut p = busy(280.);
    (p.g.units[HERO].acted, p.g.sprint) = (true, true);
    assert_eq!(p.aim(floor(-100., 0.), NONE).answer, Answer::Later);
    // What never works says so at once.
    let mut p = busy(60.);
    p.press(floor(-100., 0.), CTRL);
    assert_eq!(p.g.note, "Nobody stands there.");
    p.g.armed = Some(Attack::Great);
    p.press(floor(-100., 0.), NONE);
    assert_eq!(p.g.note, "Choose a foe, or right-click to stop aiming.");
    p.press(FOE, NONE);
    let great = |g: &Gate| g.pending.as_ref().is_some_and(|q| q.kind == Attack::Great);
    assert!(p.until(2000, great), "{}", p.g.note);
}

#[test]
fn another_weapon_or_an_open_doorway_asks_for_the_way_again() {
    let mut p = Play::new(Phase::Player, 280.);
    p.g.units[HERO].f.weapon = Weapon::Spear;
    let far = p.aim(FOE, NONE).walk.unwrap().stand;
    // A bare hand has to go nearer, and that is a strike too.
    p.g.units[HERO].f.weapon = Weapon::Unarmed;
    let aim = p.aim(FOE, NONE);
    assert_eq!(aim.deed, Deed::Strike(Attack::Strike), "{aim:?}");
    let foe = p.g.units[1].at;
    assert!(distance(aim.walk.unwrap().stand, foe) + 40. < distance(far, foe));
    let gap = nav::Gap {
        at: foe,
        arm: [0., 60.],
    };
    p.g.units[1].condition.post = Some(footing::Post { gap, exit: false });
    assert!(p.g.holds_door(1));
    p.aim(FOE, NONE);
    let count = p.g.hud.world.search.count;
    p.g.units[1].condition.prone = true;
    p.aim(FOE, NONE);
    assert_eq!(p.g.hud.world.search.count, count + 1);
}

#[test]
fn a_walk_towards_one_attack_never_ends_in_another() {
    // The hold needs a shorter way than the spear in hand.
    let mut p = Play::new(Phase::Player, 280.);
    let hold = Pointed::at(Action::Against(1, Attack::Clinch));
    let start = |p: &mut Play| {
        p.g.units[HERO].f.weapon = Weapon::Spear;
        let reach = |k: Attack| k.range(Weapon::Spear) * METRE;
        let (long, short) = (reach(Attack::Strike), reach(Attack::Clinch));
        assert!(long > short + 10., "{long} {short}");
        p.g.remaining = 280. - (long + short) / 2.;
    };
    start(&mut p);
    let aim = p.aim(hold, NONE);
    assert_eq!((aim.deed, aim.toward), (Deed::Walk, Some(Attack::Clinch)));
    p.press(hold, NONE);
    assert!(p.g.walk.is_some());
    assert!(p.until(5000, |g| g.walk.is_none()));
    p.frames(5);
    assert!(!swinging(&p.g), "{}", p.g.note);
}

#[test]
fn a_plain_press_spares_people_who_mean_no_harm() {
    let mut p = Play::new(Phase::Explore, 200.);
    p.g.units[1].kind = Kind::Knight;
    let aim = p.aim(FOE, NONE);
    assert_eq!((aim.deed, aim.answer), (Deed::Walk, Answer::Yes));
    assert_eq!(aim.warn, ["They mean you no harm. Hold Ctrl to attack."]);
    p.press(FOE, NONE);
    assert!(p.g.phase == Phase::Explore && p.g.walk.is_some());
    // Not even with an attack in hand. The key or a line of the menu does it.
    p.g.armed = Some(Attack::Great);
    p.press(FOE, NONE);
    assert!(p.g.phase == Phase::Explore && !p.g.note.is_empty());
    p.g.armed = None;
    let menu = p.g.menu_for(&p.h, Target::Foe(1));
    let lines = |a: Action| {
        let a = Some(crate::gate::ui::menu::Does::Act(a));
        menu.lines.iter().filter(|l| l.does == a).count()
    };
    let strike = Action::Against(1, p.g.primary());
    assert_eq!((lines(Action::Approach(1)), lines(strike)), (1, 1));
    let aim = p.aim(FOE, CTRL);
    assert_eq!(aim.deed, Deed::Strike(p.g.primary()));
    let told = "An innocent. Killing them tests Humanity.";
    assert!(aim.warn.iter().any(|w| w == told), "{:?}", aim.warn);
    p.press(FOE, CTRL);
    assert!(p.g.phase != Phase::Explore, "{}", p.g.note);
}

#[test]
fn a_shot_cannot_begin_a_fight_where_nobody_can_walk() {
    let mut p = Play::new(Phase::Explore, 200.);
    // Two floors without a passage. The foe is seen on the other one.
    p.g.map = nav::Map::rooms(&[(-300., 100., 300.), (100., 300., 300.)], &[]);
    p.g.units[1].cell = 1;
    p.g.campaign.bag.ranged = true;
    p.g.units[HERO].f = Gate::equipped_fighter(&p.g.campaign, 0);
    let at = Pointed::at(Action::Against(1, Attack::Shot));
    let aim = p.aim(at, NONE);
    assert_eq!(aim.reason(), Some("There is no way to that foe on foot."));
    p.press(at, NONE);
    assert!(p.g.phase == Phase::Explore);
}

#[test]
fn an_armed_power_goes_to_the_next_foe_that_is_pressed() {
    let gaze = vitae::Power::Art(discipline::Art::Gaze);
    let play = || {
        let mut p = Play::new(Phase::Player, 90.);
        let mut v = vitae::Vitae::christof(true);
        (v.instructed, v.pool, v.presence) = (true, 9, 2);
        p.g.campaign.journey.vitae = Some(v);
        p.g.act(&p.h, Action::Blood(gaze));
        assert_eq!(p.g.hud.world.power, Some(gaze), "{}", p.g.note);
        p
    };
    let used = |g: &Gate| g.hero().acted;
    let mut p = play();
    assert!(!used(&p.g), "the first press only arms it");
    // The ground does not take it, and Esc or a second press puts it away.
    p.press(floor(-100., 0.), NONE);
    assert_eq!(p.g.hud.world.power, Some(gaze));
    p.g.act(&p.h, Action::Blood(gaze));
    assert_eq!(p.g.hud.world.power, None);
    p.g.act(&p.h, Action::Blood(gaze));
    let aim = p.aim(FOE, NONE);
    assert_eq!((aim.deed, aim.hits), (Deed::Power(gaze), vec![1]));
    p.press(FOE, NONE);
    assert!(used(&p.g) && p.g.hud.world.power.is_none(), "{}", p.g.note);
    // While something small still plays the press waits like any other.
    let mut p = play();
    p.g.timer = 380;
    assert_eq!(p.aim(FOE, NONE).answer, Answer::Later);
    p.press(FOE, NONE);
    assert!(!used(&p.g));
    assert!(p.until(1000, used), "{}", p.g.note);
}

#[test]
fn what_is_armed_or_shown_ends_with_the_turn() {
    let soul = vitae::Power::Soul;
    let mut p = Play::new(Phase::Player, 60.);
    p.g.settings.confirm = true;
    p.press(FOE, NONE);
    assert!(p.g.hud.world.shown.is_some());
    p.g.hud.world.power = Some(soul);
    p.g.end_turn();
    assert_eq!((p.g.hud.world.shown, p.g.hud.world.power), (None, None));
    // Running asks for a place, so nothing may be aimed at any more.
    let mut p = Play::new(Phase::Player, 280.);
    p.g.hud.world.power = Some(soul);
    p.g.act(&p.h, Action::Sprint);
    assert!(p.g.sprint, "{}", p.g.note);
    p.press(floor(-250., 0.), NONE);
    assert!(p.g.walk.is_some(), "{}", p.g.note);
}

#[test]
fn awkward_moments_keep_the_promise_too() {
    use proof::{Outcome, prove};
    type Set = fn(&mut Gate);
    fn held(g: &mut Gate, clinch: bool, holder: usize) {
        g.rules.grip = Some(tactics::Grip {
            foe: 1,
            clinch,
            holder,
        });
    }
    fn bow(g: &mut Gate, arrows: u16) {
        let b = &mut g.campaign.bag;
        b.ranged = true;
        while b.take(Item::Arrow) {}
        b.add(Item::Arrow, arrows);
        assert!(b.worn(Item::Bow));
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
    }
    let moments: [(&str, Set); 14] = [
        ("no arrows", |g| bow(g, 0)),
        ("the last arrow", |g| bow(g, 1)),
        ("somebody in the line", |g| {
            bow(g, 5);
            let mut u = Unit::new(9, 90, Kind::Szlachta, [g.units[1].at[0] / 2., 0., 0.], 0);
            u.engaged = true;
            u.f = Kind::Szlachta.opponent(&g.campaign);
            g.units.push(u);
            g.hud.views.visible.push(true);
            g.order.push(2);
        }),
        ("held by a foe", |g| held(g, false, 1)),
        ("holding a foe", |g| held(g, false, HERO)),
        ("clinched by a foe", |g| held(g, true, 1)),
        ("clinching a foe", |g| held(g, true, HERO)),
        ("lying down", |g| g.units[HERO].condition.prone = true),
        ("the foe lies down", |g| g.units[1].condition.prone = true),
        ("a dead foe", |g| g.units[1].f.wounds = 99),
        ("a foe outside the fight", |g| g.units[1].engaged = false),
        ("a run", |g| g.sprint = true),
        ("stumbling and hurt", |g| {
            g.units[HERO].condition.stumble = true;
            g.units[HERO].f.wounds = 5;
        }),
        ("a furious foe", |g| g.units[1].condition.nerve.fury = 9),
    ];
    let mut seen = std::collections::BTreeMap::<Outcome, usize>::new();
    for (name, set) in moments {
        for away in [55., 130., 280., 700.] {
            for armed in [None, Some(Attack::Great), Some(Attack::Clinch)] {
                for (at, held) in [
                    (FOE, NONE),
                    (FOE, SHIFT),
                    (FOE, CTRL),
                    (floor(-100., 40.), NONE),
                    (Pointed::at(Action::Target(HERO)), CTRL),
                ] {
                    let mut p = Play::new(Phase::Player, away);
                    set(&mut p.g);
                    p.g.armed = armed;
                    println!("{name} {away} {armed:?} {at:?} {held:?}");
                    let Play { g, h, input, .. } = &mut p;
                    let end = prove(g, h, (at, held), &mut |g| g.update(h, input, FRAME));
                    *seen.entry(end).or_default() += 1;
                }
            }
        }
    }
    println!("{seen:?}");
    assert!(
        seen[&Outcome::Struck] > 20 && seen[&Outcome::Refused] > 100,
        "{seen:?}"
    );
}
