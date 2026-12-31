use super::*;
use vtm_platform::input::{Injection, InputConfig};

const FRAME: u32 = 16;
const SPOT: (i32, i32) = (300, 200);

/// A fight on an empty floor, driven by the real update and real input.
struct Play {
    g: Gate,
    h: Handle,
    input: Input,
    now: u32,
}

impl Play {
    fn new(phase: Phase) -> Self {
        let c = Campaign::starting(true, false, crate::gate::Level::Standard);
        let mut g = Gate::new(442, c, None);
        g.map = nav::Map::practice_floor();
        for (i, (kind, x)) in [(Kind::Christof, 0.), (Kind::Szlachta, 230.)]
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
            g.target = Some(1);
            g.round = 1;
            g.remaining = 12. * METRE;
        }
        let mut input = Input::new(InputConfig::default());
        input.inject(
            Injection::MouseMove {
                x: SPOT.0,
                y: SPOT.1,
            },
            0,
        );
        let mut p = Self {
            g,
            h: Handle(crate::live::Live::new(Default::default())),
            input,
            now: 0,
        };
        p.frames(1);
        p
    }
    fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.now += FRAME;
            self.g.update(&self.h, &mut self.input, FRAME);
        }
    }
    /// Puts a command under the pointer, presses and lets go.
    fn click(&mut self, a: Action) {
        let cursor = self.input.cursor();
        self.g.hud.lay(&[([cursor.0 - 9, cursor.1 - 9, 18, 18], a)]);
        for down in [true, false] {
            self.input.inject(
                Injection::MouseButton {
                    button: MouseButton::Left,
                    down,
                },
                self.now,
            );
        }
        self.frames(1);
    }
    fn key(&mut self, dik: Dik) {
        for down in [true, false] {
            self.input.inject(Injection::Key { dik, down }, self.now);
        }
        self.frames(1);
    }
    fn walk(&mut self, to: Pos) {
        assert!(self.g.walk_to(&self.h, HERO, to, Goal::Ground), "no walk");
        self.frames(1);
        assert!(self.g.walk.is_some());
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
}

fn swinging(g: &Gate) -> bool {
    g.pending.as_ref().is_some_and(|p| p.who == HERO)
}

#[test]
fn the_rule_table() {
    use Busy::*;
    use Class::*;
    use Verdict::*;
    let busy = [
        Roaming, Moving, Casting, Closing, Striking, Spent, Landed, Loading, Warned, Ridden, Others,
    ];
    let rows = [
        (Free, [Go; 11]),
        (
            Deed,
            [
                Halt, Keep, Keep, Refuse, Refuse, Refuse, Keep, Refuse, Keep, Refuse, Refuse,
            ],
        ),
        (
            Walk,
            [
                Go, Go, Keep, Go, Refuse, Refuse, Keep, Refuse, Refuse, Refuse, Refuse,
            ],
        ),
        (
            Aside,
            [
                Pause, Keep, Keep, Keep, Keep, Keep, Keep, Keep, Keep, Refuse, Refuse,
            ],
        ),
        (
            End,
            [
                Go, Keep, Keep, Keep, Keep, Keep, Keep, Keep, Keep, Go, Refuse,
            ],
        ),
    ];
    for (class, expected) in rows {
        assert_eq!(busy.map(|b| verdict(class, b)), expected, "{class:?}");
    }
}

#[test]
fn five_hundred_clicks_during_a_walk_lose_none() {
    let mut seed = 77_u32;
    let mut die = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) % n
    };
    let mut kept = 0;
    for n in 0..500 {
        let mut p = Play::new(Phase::Player);
        let far = 90. + die(110) as f32;
        p.walk([far, 40. - die(80) as f32, 0.]);
        p.frames(die(10));
        assert!(p.g.walk.is_some(), "click {n} came too late");
        p.g.campaign.bag.add(Item::Torch, 1);
        let lit = p.g.campaign.bag.lit;
        let kind = die(7);
        let to = [-100., 60., 0.];
        p.click(match kind {
            0 => Action::Move(to),
            1 => Action::Attack(Attack::Strike),
            2 => Action::Target(1),
            3 => Action::Defend(Defense::Dodge(0)),
            4 => Action::Item(Item::Torch),
            5 => Action::Sprint,
            _ => Action::End,
        });
        kept += u32::from(p.g.queue.waiting());
        assert!(!p.g.note.is_empty() || kind == 0);
        let done = p.until(PATIENCE + 2_000, |g| match kind {
            0 => distance(g.hero().at, to) < 3.,
            1 | 2 => swinging(g),
            3 => g.guard == Defense::Dodge(0),
            4 => g.campaign.bag.lit != lit,
            5 => g.sprint,
            _ => g.turn != 0 || g.phase != Phase::Player,
        });
        assert!(done, "click {n} of kind {kind} was lost. {}", p.g.note);
    }
    assert!(kept > 300, "{kept} waited");
}

#[test]
fn a_turn_that_changes_hands_drops_the_command() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::Attack(Attack::Strike));
    assert!(p.g.queue.holds(Action::Attack(Attack::Strike)));
    p.g.round = 2;
    p.frames(1);
    assert!(!p.g.queue.waiting());
    assert_eq!(p.g.note, "Strike dropped. The turn has changed.");
}

#[test]
fn a_turn_of_the_beast_takes_no_order_and_keeps_none() {
    use frenzy::{RIDDEN, Spur, tests::loose};
    let mut p = Play::new(Phase::Player);
    loose(&mut p.g, Spur::Wound, 1);
    assert!(p.g.beast_asks());
    for a in [
        Action::Attack(Attack::Strike),
        Action::Move([-100., 60., 0.]),
        Action::Target(1),
        Action::Sprint,
        Action::Defend(Defense::Dodge(0)),
        Action::Item(Item::Flask),
    ] {
        p.g.note.clear();
        p.click(a);
        assert_eq!(p.g.note, RIDDEN, "{a:?}");
        assert!(!p.g.queue.waiting() && p.g.walk.is_none() && p.g.pending.is_none());
    }
    // The question waits as long as the player wants.
    p.frames(200);
    assert!(p.g.beast_asks());
    // The end key gives way. Whatever is pressed on the way to the foe changes
    // nothing any more.
    p.click(Action::End);
    assert!(p.until(1_500, |g| g.walk.is_some()), "{}", p.g.note);
    p.click(Action::End);
    p.click(Action::Move([-100., 60., 0.]));
    assert!(!p.g.queue.waiting());
    assert!(p.until(4_000, swinging), "{}", p.g.note);
    assert!(p.until(9_000, |g| g.turn != 0 || g.phase != Phase::Player));
}

#[test]
fn a_dead_target_a_window_and_patience_drop_it_too() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::Attack(Attack::Strike));
    p.g.units[1].f.wounds = 30;
    p.frames(1);
    assert_eq!(p.g.note, "Strike dropped. The target is gone.");

    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::Attack(Attack::Strike));
    p.click(Action::Open(Panel::Inventory));
    p.frames(1);
    assert!(!p.g.queue.waiting());
    assert_eq!(p.g.note, "Strike dropped. Another window is open.");

    let mut p = Play::new(Phase::Player);
    p.g.timer = 5_000;
    p.click(Action::Attack(Attack::Strike));
    p.frames(PATIENCE / FRAME - 2);
    assert!(p.g.queue.waiting());
    p.frames(4);
    assert!(!p.g.queue.waiting());
    assert_eq!(p.g.note, "Strike dropped. It had to wait too long.");
}

#[test]
fn escape_takes_back_only_the_command() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::Attack(Attack::Strike));
    p.key(Dik::ESCAPE);
    assert!(!p.g.queue.waiting() && p.g.panel == Panel::World);
    assert!(p.g.walk.is_some(), "the walk goes on");
    assert_eq!(p.g.note, "Strike cancelled.");
    p.until(1_500, |g| g.walk.is_none());
    p.frames(60);
    assert!(!swinging(&p.g) && p.g.phase == Phase::Player);
}

#[test]
fn only_the_newest_command_is_kept() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::Attack(Attack::Strike));
    p.click(Action::Defend(Defense::Dodge(0)));
    assert!(p.until(1_500, |g| g.guard == Defense::Dodge(0)));
    assert!(!swinging(&p.g));
}

#[test]
fn nervous_clicks_strike_once_and_never_end_the_turn() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    let mut blows = 0;
    let mut before = false;
    for _ in 0..200 {
        if p.g.hero().acted {
            break;
        }
        p.click(Action::Target(1));
        p.key(Dik::RETURN);
        let now = swinging(&p.g);
        blows += u32::from(now && !before);
        before = now;
        assert_eq!(p.g.turn, 0);
    }
    assert!(p.g.hero().acted);
    p.frames(60);
    assert_eq!(blows, 1);
    assert!(!p.g.queue.waiting());
    assert_eq!((p.g.turn, p.g.phase), (0, Phase::Player));
}

#[test]
fn a_second_end_turn_changes_nothing() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::End);
    assert!(p.g.queue.holds(Action::End));
    p.click(Action::End);
    assert!(p.g.queue.holds(Action::End));
    assert!(p.until(1_500, |g| g.phase == Phase::Enemy));
    assert_eq!(p.g.turn, 1);
}

#[test]
fn a_torch_does_not_end_a_walk_outside_a_fight() {
    let mut p = Play::new(Phase::Explore);
    p.g.units[1].at = [290., 290., 0.];
    p.g.units[1].condition.facing = [1., 0.];
    p.g.campaign.bag.add(Item::Torch, 1);
    let lit = p.g.campaign.bag.lit;
    let to = [-200., -100., 0.];
    p.walk(to);
    p.frames(6);
    p.click(Action::Item(Item::Torch));
    assert_ne!(p.g.campaign.bag.lit, lit, "{}", p.g.note);
    assert!(
        p.until(3_000, |g| distance(g.hero().at, to) < 3.),
        "{}",
        p.g.note
    );
}

#[test]
fn a_command_that_cannot_work_does_not_stop_the_walk() {
    let mut p = Play::new(Phase::Explore);
    p.g.units[1].at = [290., 290., 0.];
    p.walk([-200., -100., 0.]);
    for a in [Action::Interact, Action::Item(Item::Remedy), Action::Aim] {
        p.g.note.clear();
        p.click(a);
        assert!(p.g.walk.is_some(), "{a:?}");
        assert!(!p.g.note.is_empty(), "{a:?}");
    }
}

#[test]
fn every_refused_click_says_why() {
    let mut p = Play::new(Phase::Player);
    let ask = |p: &mut Play, a: Action| {
        p.g.note.clear();
        p.click(a);
        let note = std::mem::take(&mut p.g.note);
        assert!(!note.is_empty(), "{a:?} was silent");
        note
    };
    p.g.units[HERO].acted = true;
    for a in [
        Action::Move([50., 0., 0.]),
        Action::Attack(Attack::Strike),
        Action::QuickAttack,
        Action::Target(1),
        Action::Defend(Defense::Dodge(0)),
        Action::Aim,
        Action::Sprint,
        Action::Delay,
    ] {
        let note = ask(&mut p, a);
        assert!(note.starts_with("Your action is spent."), "{a:?} {note}");
    }
    assert_eq!(ask(&mut p, Action::Route), "Not during a fight.");
    assert_eq!(ask(&mut p, Action::Interact), "Not during a fight.");
    assert_eq!(ask(&mut p, Action::ToggleTurns), "Not during a fight.");
    p.g.units[HERO].acted = false;
    p.g.target = None;
    assert_eq!(
        ask(&mut p, Action::Attack(Attack::Strike)),
        "Choose a foe first."
    );
    // Another unit's walk keeps the enemy turn busy while the player clicks.
    p.g.phase = Phase::Enemy;
    p.g.turn = 1;
    p.g.timer = 60_000;
    for a in [
        Action::Attack(Attack::Strike),
        Action::Move([50., 0., 0.]),
        Action::Item(Item::Remedy),
    ] {
        assert_eq!(ask(&mut p, a), "Enemy turn.");
        assert!(!p.g.queue.waiting());
    }
}

#[test]
fn a_fallen_foe_does_not_take_the_torch_along() {
    for (order, stays) in [
        (Action::Item(Item::Torch), true),
        (Action::Plan(Plan::Torch), true),
        (Action::Plan(Plan::Guard(Defense::Dodge(0))), true),
        (Action::Plan(Plan::Single(Attack::Strike)), false),
    ] {
        let mut p = Play::new(Phase::Player);
        p.walk([190., 0., 0.]);
        p.click(order);
        assert!(p.g.queue.waiting(), "{order:?}");
        p.g.units[1].f.wounds = 30;
        p.g.watch_queue();
        assert_eq!(p.g.queue.waiting(), stays, "{order:?}");
    }
}

#[test]
fn a_turn_that_ended_by_itself_fulfils_the_wish_to_end_it() {
    let mut p = Play::new(Phase::Player);
    p.walk([190., 0., 0.]);
    p.click(Action::End);
    p.g.round = 2;
    p.g.note.clear();
    p.g.watch_queue();
    assert!(!p.g.queue.waiting());
    assert_eq!(p.g.note, "");
}

#[test]
fn there_is_no_turn_to_end_outside_a_fight() {
    let mut p = Play::new(Phase::Explore);
    p.g.units[1].at = [290., 290., 0.];
    p.walk([-200., -100., 0.]);
    p.click(Action::End);
    assert!(!p.g.queue.waiting() && p.g.walk.is_some());
    assert_eq!(p.g.note, "There is no turn to end.");
    let mut p = Play::new(Phase::Explore);
    p.g.units[1].at = [290., 290., 0.];
    p.g.timer = 380;
    p.click(Action::End);
    assert!(!p.g.queue.waiting());
    assert_eq!(p.g.note, "There is no turn to end.");
    // Turn mode has turns, and there the wish waits for the walk.
    p.g.timer = 0;
    p.walk([-200., -100., 0.]);
    p.g.rules.stepping = true;
    p.click(Action::End);
    assert!(p.g.queue.holds(Action::End), "{}", p.g.note);
}

#[test]
fn mist_and_a_run_still_take_a_new_destination() {
    let (one, two) = ([-150., 60., 0.], [-60., -90., 0.]);
    let mut p = Play::new(Phase::Player);
    // Both give a walk in place of the action.
    p.g.units[HERO].acted = true;
    p.g.sprint = true;
    p.g.timer = 380;
    p.click(Action::Move(one));
    assert!(p.g.queue.holds(Action::Move(one)), "{}", p.g.note);
    assert!(p.until(1_000, |g| g.walk.is_some()), "{}", p.g.note);
    p.click(Action::Move(two));
    let there = p.until(3_000, |g| distance(g.hero().at, two) < 3.);
    assert!(there, "{}", p.g.note);
    // The attack is gone all the same.
    p.click(Action::Move(one));
    p.click(Action::Against(1, Attack::Strike));
    assert!(
        p.g.note.starts_with("Your action is spent."),
        "{}",
        p.g.note
    );
}

#[test]
fn a_walk_waits_for_a_power_that_still_plays() {
    let to = [-60., 60., 0.];
    let mut p = Play::new(Phase::Player);
    p.g.timer = 380;
    p.click(Action::Move(to));
    assert!(p.g.queue.holds(Action::Move(to)), "{}", p.g.note);
    assert!(
        p.until(3_000, |g| distance(g.hero().at, to) < 3.),
        "{}",
        p.g.note
    );
}

#[test]
fn a_click_waits_for_the_window_that_is_not_on_the_screen_yet() {
    // Esc closes the bag. The bag's button is still in the picture below the pointer.
    let mut p = Play::new(Phase::Player);
    p.g.panel = Panel::Inventory;
    let (x, y) = p.input.cursor();
    p.g.hud.lay(&[([x - 9, y - 9, 18, 18], Action::End)]);
    for (dik, down) in [(Dik::ESCAPE, true), (Dik::ESCAPE, false)] {
        p.input.inject(Injection::Key { dik, down }, p.now);
    }
    for down in [true, false] {
        p.input.inject(
            Injection::MouseButton {
                button: MouseButton::Left,
                down,
            },
            p.now,
        );
    }
    p.frames(1);
    assert!(p.g.panel == Panel::World);
    assert_eq!(
        (p.g.turn, p.g.phase),
        (0, Phase::Player),
        "clicked a button that is gone"
    );
    // The next picture belongs to the open world.
    p.g.hud.lay(&[([x - 9, y - 9, 18, 18], Action::Sprint)]);
    p.frames(1);
    assert!(p.g.sprint, "the click was lost. {}", p.g.note);
}

#[test]
fn a_refused_aim_or_drink_names_the_cause_the_rules_name() {
    let mut p = Play::new(Phase::Player);
    p.g.units[HERO].condition.prone = true;
    p.click(Action::Aim);
    assert_eq!(p.g.note, "Stand first.");
    assert_eq!(p.g.reason(Action::Delay), "Stand first.");
    for i in [Item::Minor, Item::Elixir, Item::Major] {
        while p.g.campaign.bag.take(i) {}
    }
    if p.g.campaign.vitae().is_none() {
        assert_eq!(p.g.reason(Action::Heal), "Out of elixirs.");
    }
    let class = |i| p.g.class(i);
    assert!(class(Action::Ordinary(Item::Sword)) == class(Action::Item(Item::Sword)));
}
