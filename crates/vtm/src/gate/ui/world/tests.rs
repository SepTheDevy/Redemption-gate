use super::*;
use vtm_platform::input::{Injection, InputConfig};

mod edges;
mod lines;
mod marked;
mod quiet;
mod signs;

const FRAME: u32 = 16;

/// A fight on an empty floor. The foe stands beside the hero or far away.
struct Play {
    g: Gate,
    h: Handle,
    input: Input,
    now: u32,
}
impl Play {
    fn new(phase: Phase, away: f32) -> Self {
        let c = Campaign::starting(true, false, Level::Standard);
        let mut g = Gate::new(442, c, None);
        g.map = nav::Map::practice_floor();
        for (i, (kind, x)) in [(Kind::Christof, 0.), (Kind::Szlachta, away)]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new(1 + i as i32, 50 + i, kind, [x, 0., 0.], 0);
            u.score = 9 - 5 * i as i16;
            u.engaged = phase == Phase::Player;
            u.f = kind.opponent(&g.campaign);
            g.units.push(u);
        }
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        g.hud.views.visible = vec![true; 2];
        g.phase = phase;
        if phase == Phase::Player {
            g.order = vec![0, 1];
            g.round = 1;
            g.remaining = 12. * METRE;
        }
        g.note.clear();
        let mut p = Self {
            g,
            h: Handle(crate::live::Live::new(Default::default())),
            input: Input::new(InputConfig::default()),
            now: 0,
        };
        p.input.inject(Injection::MouseMove { x: 300, y: 200 }, 0);
        p.frames(1);
        p.g.note.clear();
        p
    }
    fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.now += FRAME;
            self.g.update(&self.h, &mut self.input, FRAME);
        }
    }
    fn aim(&mut self, at: Pointed, held: Held) -> Aim {
        self.g.aim(&self.h, at, held)
    }
    fn press(&mut self, at: Pointed, held: Held) {
        self.g.note.clear();
        self.g.press(&self.h, at, held);
    }
    fn mouse(&mut self, button: MouseButton, down: bool) {
        self.input
            .inject(Injection::MouseButton { button, down }, self.now);
    }
    /// A real click on a box of the picture.
    fn click(&mut self, a: Action) {
        self.g.hud.lay(&[([200, 100, 200, 200], a)]);
        self.mouse(MouseButton::Left, true);
        self.mouse(MouseButton::Left, false);
        self.frames(1);
    }
    fn key(&mut self, dik: Dik) {
        for down in [true, false] {
            self.input.inject(Injection::Key { dik, down }, self.now);
        }
        self.frames(1);
    }
    fn until(&mut self, ms: u32, done: impl Fn(&Gate) -> bool) -> bool {
        for _ in 0..ms / FRAME {
            if done(&self.g) {
                return true;
            }
            self.frames(1);
        }
        done(&self.g)
    }
    fn chest(&mut self, at: Pos) {
        self.g.sites.push(Site {
            stand: None,
            container: true,
            key: 9000,
            id: 9000,
            at,
            cell: 0,
            kind: SiteKind::Loot,
            name: "Chest",
            loot: vec![(Item::Elixir, 1)],
            used: false,
        });
    }
}

const FOE: Pointed = Pointed {
    on: Some(Action::Target(1)),
    ground: None,
};
const NONE: Held = Held {
    walk: false,
    force: false,
    climb: false,
};
const SHIFT: Held = Held { walk: true, ..NONE };
const CTRL: Held = Held {
    force: true,
    ..NONE
};
fn floor(x: f32, y: f32) -> Pointed {
    Pointed {
        on: None,
        ground: Some(([x, y, 0.], true)),
    }
}
fn swinging(g: &Gate) -> bool {
    g.pending.as_ref().is_some_and(|p| p.who == HERO) || g.hero().acted
}

#[test]
fn one_click_strikes_the_foe_beside_me() {
    // It took three: one opened the window, one chose, one confirmed.
    let mut p = Play::new(Phase::Player, 60.);
    p.click(Action::Target(1));
    assert!(p.until(1500, swinging), "{}", p.g.note);
    assert_eq!(p.g.panel, Panel::World);
}

#[test]
fn walking_into_reach_and_striking_are_one_command() {
    let mut p = Play::new(Phase::Player, 280.);
    let aim = p.aim(FOE, NONE);
    assert!(matches!(aim.deed, Deed::Strike(_)), "{aim:?}");
    let way = aim.walk.expect("a way");
    p.press(FOE, NONE);
    assert!(p.g.walk.is_some());
    assert!(p.until(4000, swinging), "{}", p.g.note);
    assert!(
        distance(p.g.hero().at, way.stand) < 6.,
        "stands where it was shown"
    );
}

#[test]
fn a_foe_out_of_reach_is_walked_to_as_far_as_possible() {
    let mut p = Play::new(Phase::Player, 280.);
    p.g.remaining = 1.5 * METRE;
    let aim = p.aim(FOE, NONE);
    assert_eq!(aim.deed, Deed::Walk);
    assert!(aim.warn.iter().any(|w| w.contains("Too far to strike")));
    let way = aim.walk.unwrap();
    assert!(way.short() && way.within < way.metres);
    p.press(FOE, NONE);
    assert!(p.until(4000, |g| g.walk.is_none() && g.remaining < 2.));
    assert!(!p.g.hero().acted, "the action is still there");
    assert!(distance(p.g.hero().at, way.stand) < 6.);
}

#[test]
fn a_press_on_the_ground_walks_and_says_how_far() {
    let mut p = Play::new(Phase::Player, 280.);
    p.g.remaining = 2. * METRE;
    let to = floor(-250., 0.);
    let aim = p.aim(to, NONE);
    assert!(aim.works());
    let text = p.g.deed_name(&aim);
    assert_eq!(text, "Walks 2.0 of 4.5 m");
    let stand = aim.walk.unwrap().stand;
    p.press(to, NONE);
    assert!(p.until(4000, |g| g.walk.is_none()));
    assert!(distance(p.g.hero().at, stand) < 6.);
}

#[test]
fn shift_only_walks_and_ctrl_only_attacks() {
    let mut p = Play::new(Phase::Player, 280.);
    let aim = p.aim(FOE, SHIFT);
    assert_eq!(aim.deed, Deed::Walk);
    p.press(FOE, SHIFT);
    assert!(p.until(5000, |g| g.walk.is_none()));
    assert!(!swinging(&p.g), "Shift never strikes");
    assert!(p.g.range(1) < 200.);
    // Ctrl strikes a foe and never moves to a place.
    p.press(floor(-100., 0.), CTRL);
    assert_eq!(p.g.note, "Nobody stands there.");
    assert!(p.g.walk.is_none());
    p.press(FOE, CTRL);
    assert!(p.until(4000, swinging), "{}", p.g.note);
}

#[test]
fn exploring_a_press_on_a_foe_starts_the_fight() {
    let mut p = Play::new(Phase::Explore, 200.);
    let aim = p.aim(FOE, NONE);
    assert!(matches!(aim.deed, Deed::Strike(_)), "{aim:?}");
    assert_eq!(aim.warn, ["Starts a fight."], "no word of Humanity");
    p.press(FOE, NONE);
    assert!(p.until(6000, |g| g.phase != Phase::Explore), "{}", p.g.note);
}

#[test]
fn the_ground_stops_no_armed_attack_and_right_click_takes_it_back() {
    let mut p = Play::new(Phase::Player, 200.);
    p.g.armed = Some(Attack::Great);
    let at = p.g.hero().at;
    p.press(floor(-100., 0.), NONE);
    assert_eq!(p.g.note, "Choose a foe, or right-click to stop aiming.");
    p.frames(5);
    assert_eq!(p.g.hero().at, at);
    // Shift still walks with it.
    assert!(p.aim(floor(-100., 0.), SHIFT).works());
    p.mouse(MouseButton::Right, true);
    p.mouse(MouseButton::Right, false);
    p.frames(1);
    assert_eq!(p.g.armed, None);
    assert_eq!(p.g.panel, Panel::World);
}

#[test]
fn an_armed_attack_is_the_one_that_falls() {
    let mut p = Play::new(Phase::Player, 60.);
    p.g.armed = Some(Attack::Great);
    let aim = p.aim(FOE, NONE);
    assert_eq!(aim.deed, Deed::Strike(Attack::Great));
    p.press(FOE, NONE);
    assert!(
        p.until(1500, |g| g
            .pending
            .as_ref()
            .is_some_and(|q| q.kind == Attack::Great)),
        "{}",
        p.g.note
    );
    assert_eq!(p.g.armed, None);
}

#[test]
fn escape_takes_back_one_thing_after_the_other() {
    let mut p = Play::new(Phase::Player, 280.);
    p.g.act(&p.h, Action::Move([-200., 0., 0.]));
    p.g.armed = Some(Attack::Great);
    p.key(Dik::ESCAPE);
    assert!(p.g.armed.is_none() && p.g.walk.is_some(), "first the move");
    p.key(Dik::ESCAPE);
    assert!(p.g.walk.is_none(), "then the walk");
    assert_eq!(p.g.panel, Panel::World);
    p.key(Dik::ESCAPE);
    assert_eq!(p.g.panel, Panel::Menu, "the menu of the game comes last");
}

#[test]
fn a_second_click_confirms_when_it_is_wanted() {
    let mut p = Play::new(Phase::Player, 60.);
    p.g.settings.confirm = true;
    p.press(FOE, NONE);
    assert!(p.g.note.ends_with("Click again to do it."), "{}", p.g.note);
    p.frames(20);
    assert!(!swinging(&p.g), "one click only shows it");
    // Another place in between forgets what was shown.
    p.press(floor(-10., 0.), CTRL);
    p.press(FOE, NONE);
    p.frames(3);
    assert!(!swinging(&p.g));
    p.press(FOE, NONE);
    assert!(p.until(1500, swinging), "{}", p.g.note);
}

#[test]
fn the_setting_is_off_and_old_files_still_load() {
    let old: interface::Settings = serde_json::from_str("{}").unwrap();
    assert!(!old.confirm && !old.names);
}

#[test]
fn a_held_button_keeps_walking_after_the_pointer() {
    let mut p = Play::new(Phase::Explore, 280.);
    p.press(floor(-60., 0.), NONE);
    assert!(p.g.walk.is_some() && p.g.hud.world.follow == Some(0));
    // The pointer of this test has no ground below it. Letting go ends it.
    p.frames(1);
    assert_eq!(p.g.hud.world.follow, None);
    // A fight walks once for every press.
    let mut p = Play::new(Phase::Player, 280.);
    p.press(floor(-60., 0.), NONE);
    assert!(p.g.walk.is_some() && p.g.hud.world.follow.is_none());
}

#[test]
fn the_dead_the_unseen_and_the_own_group_give_a_reason() {
    let mut p = Play::new(Phase::Player, 60.);
    p.press(
        Pointed {
            on: Some(Action::Target(HERO)),
            ground: None,
        },
        CTRL,
    );
    assert_eq!(p.g.note, "You cannot attack your own group.");
    p.g.units[1].f.wounds = 99;
    p.press(FOE, NONE);
    assert_eq!(p.g.note, "They are already down.");
    p.press(Pointed::default(), NONE);
    assert_eq!(p.g.note, "Nobody can walk there.");
    p.press(
        Pointed {
            on: None,
            ground: Some(([0.; 3], false)),
        },
        NONE,
    );
    assert_eq!(p.g.note, "Nobody can walk there.");
}

#[test]
fn a_chest_in_a_fight_says_why_not() {
    let mut p = Play::new(Phase::Player, 200.);
    p.chest([40., 40., 0.]);
    let at = Pointed::at(Action::Site(0));
    p.press(at, NONE);
    assert_eq!(p.g.note, "Not during a fight.");
    let menu = p.g.menu_for(&p.h, Target::Thing(0));
    assert_eq!(menu.title, "Chest");
    assert_eq!(menu.lines[0].off.as_deref(), Some("Not during a fight."));
    // Walking there stays possible.
    p.press(at, SHIFT);
    assert!(p.g.walk.is_some());
}

#[test]
fn asking_changes_nothing() {
    let mut p = Play::new(Phase::Player, 230.);
    p.chest([40., 40., 0.]);
    p.g.act(&p.h, Action::Move([-100., 40., 0.]));
    p.frames(4);
    let state = |g: &Gate| {
        (
            g.units
                .iter()
                .map(|u| (u.at, u.condition.moved))
                .collect::<Vec<_>>(),
            (g.remaining, g.rng, g.walk.as_ref().map(|w| w.route.clone())),
            (g.target, g.armed, g.panel, g.note.clone(), g.phase),
        )
    };
    let before = state(&p.g);
    for held in [NONE, SHIFT, CTRL] {
        for at in [FOE, floor(-250., 30.), Pointed::at(Action::Site(0))] {
            p.aim(at, held);
        }
    }
    for on in [
        Target::Foe(1),
        Target::Friend(HERO),
        Target::Thing(0),
        Target::Nothing,
    ] {
        p.g.menu_for(&p.h, on);
    }
    assert_eq!(state(&p.g), before);
}

#[test]
fn one_picture_searches_one_way_at_most() {
    let mut p = Play::new(Phase::Player, 230.);
    p.frames(3);
    let count = |p: &Play| p.g.hud.world.search.count;
    let look = |p: &mut Play, at: Pointed| {
        let before = count(p);
        p.g.look_at(&p.h, at);
        count(p) - before
    };
    assert_eq!(look(&mut p, floor(-200., 0.)), 1);
    // The same place, and then a step below a quarter of a metre.
    assert_eq!(look(&mut p, floor(-200., 0.)), 0);
    assert_eq!(look(&mut p, FOE), 1);
    let mut all = 0;
    for x in 0..200 {
        let n = look(&mut p, floor(-200. + x as f32, 0.));
        assert!(n <= 1);
        all += n;
    }
    // Every quarter of a metre, 200 units are 15 of them.
    assert!((14..=17).contains(&all), "{all} searches");
    // The press uses the way that was shown.
    look(&mut p, floor(-100., 0.));
    let before = count(&p);
    p.press(floor(-100., 0.), NONE);
    assert_eq!(count(&p), before);
}

#[test]
fn the_first_line_of_a_menu_is_the_left_button() {
    let mut p = Play::new(Phase::Player, 60.);
    let aim = p.aim(FOE, NONE);
    let menu = p.g.menu_for(&p.h, Target::Foe(1));
    let first = &menu.lines[0];
    assert!(first.strong && first.off.is_none());
    assert!(first.text.starts_with(&p.g.deed_name(&aim)));
    assert!(first.note.ends_with('%'), "{}", first.note);
    let parts = menu.lines.iter().find(|l| l.text == "Called shot").unwrap();
    assert!(
        parts
            .sub
            .iter()
            .any(|l| l.text == "Head" && !l.note.is_empty())
    );
    assert!(menu.lines.iter().any(|l| l.text.starts_with("Great")));
    // Impossible lines stay and say why.
    p.g.units[HERO].acted = true;
    let menu = p.g.menu_for(&p.h, Target::Foe(1));
    let why = menu.lines[0].off.clone().unwrap();
    assert_eq!(why, "No action left");
    // Empty ground offers nothing, except to put away what is armed.
    p.g.units[HERO].acted = false;
    let at = Target::Ground([0.; 3]);
    assert!(p.g.menu_for(&p.h, at).lines.is_empty());
    p.g.armed = Some(Attack::Great);
    assert_eq!(p.g.menu_for(&p.h, at).lines.len(), 1);
}

#[test]
fn no_line_of_a_menu_is_silent() {
    for acted in [false, true] {
        for away in [60., 280.] {
            let menu = {
                let mut p = Play::new(Phase::Player, away);
                p.g.units[HERO].acted = acted;
                p.g.menu_for(&p.h, Target::Foe(1))
            };
            let all: Vec<_> = menu
                .lines
                .iter()
                .flat_map(|l| std::iter::once(l).chain(&l.sub))
                .collect();
            assert!(all.len() > 8);
            for l in all {
                let Some(crate::gate::ui::menu::Does::Act(a)) = l.does else {
                    continue;
                };
                let mut p = Play::new(Phase::Player, away);
                p.g.units[HERO].acted = acted;
                p.g.act(&p.h, a);
                let did =
                    swinging(&p.g) && !acted || p.g.walk.is_some() || p.g.panel != Panel::World;
                assert!(
                    did || !p.g.note.is_empty() || p.g.hud.ping.is_some(),
                    "{} silent",
                    l.text
                );
                // A grey line does nothing but talk.
                assert!(l.off.is_none() || !did, "{} is grey but works", l.text);
            }
        }
    }
}

#[test]
fn names_tell_what_is_there_and_what_is_left() {
    let mut p = Play::new(Phase::Explore, 200.);
    p.chest([40., 40., 0.]);
    p.g.hud.views.visible = vec![true; 2];
    let all = p.g.names(&p.h);
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(
        (all[0].text.as_str(), all[0].state),
        ("Chest", Some("Closed"))
    );
    assert_eq!((all[1].on, all[1].state), (Target::Foe(1), None));
    p.g.sites[0].used = true;
    p.g.units[1].f.wounds = 99;
    let all = p.g.names(&p.h);
    assert_eq!((all[0].state, all[1].state), (Some("Empty"), Some("Down")));
    // The key shows them, or the setting without it.
    assert!(!p.g.names_on());
    p.g.settings.names = true;
    assert!(p.g.names_on());
}

#[test]
fn the_guard_is_asked_with_the_hero_turned_to_the_foe() {
    // The back of the hero would give the foe dice for a blow of its own.
    // Turned to it, a hurt foe has none left and defends instead.
    let mut p = Play::new(Phase::Player, 1.2 * METRE);
    let dice = |g: &Gate| {
        g.offense(1, Attack::Strike, HERO)
            .attack_pool(Attack::Strike)
    };
    let foe = p.g.units[1].at;
    let f = &mut p.g.units[1].f;
    (f.dex, f.strength, f.brawl, f.skill, f.athletics) = (1, 1, 1, 1, 9);
    let hurt = (1..12).find(|&n| {
        p.g.units[1].f.wounds = n;
        p.g.units[HERO].condition.face([0.; 3], foe);
        let front = dice(&p.g);
        p.g.units[HERO].condition.face(foe, [0.; 3]);
        front == 0 && dice(&p.g) > 0
    });
    assert!(hurt.is_some(), "no wound makes the difference");
    p.g.units[1].condition.intent = Intent::Press;
    assert_eq!(p.g.enemy_guard(1, Attack::Strike), Defense::None);
    let back = p.g.units[HERO].condition.facing;
    let shown = p.aim(Pointed::at(Action::Target(1)), Held::default());
    assert_eq!(p.g.units[HERO].condition.facing, back);
    p.press(Pointed::at(Action::Target(1)), Held::default());
    let hit = p.g.pending.as_ref().expect("no strike");
    assert_ne!(hit.defense, Defense::None);
    let (f, v, guard) = p.g.meeting(&p.h, hit);
    let real = odds::weigh(f, v, hit.kind, guard, p.g.terms(&p.h, hit))
        .0
        .hit;
    assert!((shown.chance.unwrap() - real).abs() < 0.001);
}

#[test]
fn a_way_around_that_takes_the_last_dice_is_shown_as_a_walk() {
    // The passage lies to the side of both: the way is longer than the gap.
    let start = |wounds, skill| {
        let mut p = Play::new(Phase::Player, 120.);
        p.g.map = nav::Map::twin_rooms();
        for (i, x) in [(HERO, -60.), (1, 120.)] {
            let at = [x, 150., 0.];
            p.g.units[i].at = at;
            p.g.units[i].cell = p.g.map.locate(at).0;
        }
        let f = &mut p.g.units[HERO].f;
        (f.wounds, f.skill) = (wounds, skill);
        p
    };
    let mut seen = [0; 2];
    for wounds in 0..13 {
        for skill in 0..6 {
            let mut p = start(wounds, skill);
            let aim = p.aim(FOE, NONE);
            if !aim.works() {
                continue;
            }
            assert!(aim.walk.is_some(), "{aim:?}");
            p.press(FOE, NONE);
            assert!(p.until(8000, |g| g.walk.is_none()), "{}", p.g.note);
            let strikes = matches!(aim.deed, Deed::Strike(_));
            assert_eq!(swinging(&p.g), strikes, "{} {aim:?}", p.g.note);
            if !strikes {
                assert!(aim.warn.iter().any(|w| w.contains("no dice")), "{aim:?}");
                assert!(!p.g.note.is_empty());
            }
            seen[usize::from(strikes)] += 1;
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
}

#[test]
fn two_hundred_places_do_what_they_promise() {
    use proof::{Outcome, Pick, prove};
    let mut pick = Pick(3);
    let mut seen = std::collections::BTreeMap::<Outcome, usize>::new();
    for _ in 0..200 {
        let away = 45. + 230. * pick.share();
        let mut p = Play::new(Phase::Player, away);
        p.chest([-90., 60., 0.]);
        let turn = pick.share() * std::f32::consts::TAU;
        p.g.units[1].condition.facing = [turn.cos(), turn.sin()];
        p.g.remaining = pick.share() * 12. * METRE;
        p.g.units[HERO].acted = pick.below(8) == 0;
        p.g.units[HERO].f.wounds = pick.below(5) as u8;
        p.g.units[1].f.wounds = pick.below(6) as u8;
        let turn = pick.share() * std::f32::consts::TAU;
        p.g.units[HERO].condition.facing = [turn.cos(), turn.sin()];
        p.g.rng = 1 + pick.below(1 << 20) as u64;
        p.g.armed = [None, None, Some(Attack::Great), Some(Attack::Tackle)][pick.below(4)];
        let place = pick.place(&p.g);
        let Play { g, h, input, .. } = &mut p;
        let end = prove(g, h, place, &mut |g| g.update(h, input, FRAME));
        *seen.entry(end).or_default() += 1;
    }
    println!("{seen:?}");
    for end in [
        Outcome::Struck,
        Outcome::WalkedAndStruck,
        Outcome::Walked,
        Outcome::Refused,
    ] {
        assert!(seen.get(&end).is_some_and(|&n| n >= 10), "{end:?} {seen:?}");
    }
}

#[test]
fn every_silent_refusal_speaks() {
    let say = |p: &mut Play, a: Action| {
        p.g.note.clear();
        p.g.act(&p.h, a);
        p.g.note.clone()
    };
    let mut p = Play::new(Phase::Player, 200.);
    p.chest([40., 40., 0.]);
    // 4 to 7: things of the quiet time, in a fight.
    for a in [Action::Site(0), Action::Interact, Action::ToggleTurns] {
        assert_eq!(say(&mut p, a), "Not during a fight.", "{a:?}");
    }
    assert_eq!(say(&mut p, Action::Regroup), "Nobody is with you.");
    // 10: only a foe can be marked.
    let marked = "Only a foe in this fight can be marked.";
    assert_eq!(say(&mut p, Action::Choose(HERO)), marked);
    // 2: while a blow falls.
    p.g.act(&p.h, Action::Against(1, Attack::Strike));
    p.frames(2);
    assert!(!say(&mut p, Action::Sprint).is_empty());
    // 11: nobody to mark outside a fight.
    let mut p = Play::new(Phase::Explore, 200.);
    p.g.units[1].f.wounds = 99;
    p.key(Dik::RBRACKET);
    assert_eq!(p.g.note, "No foe to mark here.");
}

#[test]
fn a_click_while_reloading_or_seen_says_so() {
    // 3: the turn already belongs to the magazine.
    let mut p = Play::new(Phase::Player, 200.);
    p.g.rules.loading = Some(ballistics::Reload {
        gun: Gun::Pistol,
        ms: 800,
    });
    for at in [FOE, floor(-100., 0.)] {
        p.press(at, NONE);
        assert_eq!(p.g.note, "Reloading.");
    }
    // 8: the click meets a foe that has just seen the walker.
    let mut p = Play::new(Phase::Explore, 120.);
    p.press(floor(-100., 0.), NONE);
    assert!(p.g.walk.is_some());
    p.g.units[1].condition.face([120., 0., 0.], [0.; 3]);
    p.press(floor(-150., 0.), NONE);
    assert_eq!(p.g.note, "Somebody noticed you. Choose again.");
}

#[test]
fn a_press_on_a_companion_leads_as_that_person() {
    let mut p = Play::new(Phase::Explore, 200.);
    p.g.campaign = Campaign::with_wilhem();
    p.g.turns.resize_with(1, Default::default);
    let mut u = Unit::new(9, 90, Kind::Christof, [-60., 0., 0.], 0);
    u.person = Some(Person::Wilhem);
    p.g.units.insert(1, u);
    p.g.units[HERO].person = Some(Person::Christof);
    p.g.units[2].f.wounds = 99;
    p.g.hud.views.visible = vec![true; 3];
    let on = Pointed::at(Action::Target(1));
    assert_eq!(p.aim(on, NONE).deed, Deed::Lead);
    assert!(p.aim(on, CTRL).reason().is_some());
    // Shift walks to the place of that person.
    assert_eq!(p.aim(on, SHIFT).deed, Deed::Walk);
    p.press(on, NONE);
    assert_eq!(p.g.campaign.party.lead, Person::Wilhem);
}

#[test]
fn the_climb_key_climbs_a_slope_and_walks_on_the_flat() {
    let climb = Held {
        climb: true,
        ..NONE
    };
    let mut p = Play::new(Phase::Player, 200.);
    p.g.map = nav::Map::rooms(&[(-300., 0., 300.), (0., 200., 300.)], &[(0, 1, 0., 300.)]);
    let up = &mut p.g.map.faces[1];
    (up.corners[1][2], up.corners[2][2], up.centre[2]) = (100., 100., 50.);
    p.g.units[HERO].at = [-20., 0., 0.];
    p.g.units[1].at = [-250., 200., 0.];
    let top = Pointed {
        on: None,
        ground: Some(([150., 0., 75.], true)),
    };
    let aim = p.aim(top, climb);
    assert_eq!((aim.deed, aim.works()), (Deed::Climb, true), "{aim:?}");
    assert!(aim.cost.action);
    assert_eq!(p.aim(top, NONE).deed, Deed::Walk);
    assert_eq!(p.aim(floor(-100., 0.), climb).deed, Deed::Walk);
    p.press(top, climb);
    let climbs = |g: &Gate| g.walk.as_ref().is_some_and(|w| w.goal == Goal::Climb);
    assert!(climbs(&p.g) && p.g.hero().acted, "{}", p.g.note);
    // The action is gone, and that is said.
    assert!(p.until(8000, |g| g.walk.is_none()));
    p.press(floor(-100., 0.), NONE);
    assert!(!climbs(&p.g));
}

#[test]
fn exploring_a_press_on_a_chest_walks_there_and_opens_it() {
    let mut p = Play::new(Phase::Explore, 280.);
    p.g.units[1].f.wounds = 99;
    p.chest([-200., 0., 0.]);
    let at = Pointed::at(Action::Site(0));
    let aim = p.aim(at, NONE);
    assert!(aim.works() && aim.walk.is_some(), "{aim:?}");
    p.press(at, NONE);
    assert!(p.g.walk.is_some());
    let open = |g: &Gate| matches!(g.panel, Panel::Loot(_)) || g.sites[0].used;
    assert!(p.until(6000, open), "{}", p.g.note);
}

#[test]
fn enter_repeats_the_last_kind_of_attack() {
    let mut p = Play::new(Phase::Player, 60.);
    p.press(
        Pointed {
            on: Some(Action::Against(1, Attack::Great)),
            ground: None,
        },
        NONE,
    );
    assert!(p.until(1500, swinging));
    let mut p2 = Play::new(Phase::Player, 60.);
    p2.g.hud.world.last = p.g.hud.world.last;
    p2.g.target = Some(1);
    p2.key(Dik::RETURN);
    let great = |g: &Gate| g.pending.as_ref().is_some_and(|q| q.kind == Attack::Great);
    assert!(p2.until(1500, great), "{}", p2.g.note);
}
