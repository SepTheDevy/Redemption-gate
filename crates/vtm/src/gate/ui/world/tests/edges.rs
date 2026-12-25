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
    assert_eq!(p.aim(FOE, CTRL).deed, Deed::Strike(p.g.primary()));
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
