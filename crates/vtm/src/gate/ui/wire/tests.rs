//! The whole way under a real hand: events of the platform go in, the game
//! runs, the new screen is drawn, and what happened is read from the game.
use super::*;
use crate::gate::{
    bar::{USABLE, offered},
    ui::{
        ask::{Ask, Then},
        check::stage::{self as board, Fill, Stage as Board},
        gesture::DOUBLE,
        look::Paint,
        screen::place::LogSize,
        spot::{Button, Field, Grid, Key, Spot, Track},
        view::{
            arms::MELEE,
            bar::{LOCK, MINUS, PLUS},
        },
        window::Win,
    },
};
use vtm_platform::input::{DeviceInput, Dik, Injection, InputConfig, Viewport};

mod album;
mod arrows;
mod bag;
mod called;
mod careless;
mod chain;
mod chance;
mod crew;
mod frames;
mod gear;
mod keys;
mod learn;
mod menus;
mod older;
mod powers;
mod pull;
mod saves;
mod settings;
mod sheet;
mod sides;
mod sounds;
mod speed;
mod tales;
mod trade;
mod walk;
mod way;
mod whole;

const SCREEN: (u32, u32) = (1280, 720);
const FRAME: u32 = 16;
/// The window these tests open. It shows the bag of the leader.
const WIN: Win = Win::Loot;
const END: Id = Id::Button(Button::EndTurn);
const LEFT: MouseButton = MouseButton::Left;
const RIGHT: MouseButton = MouseButton::Right;

/// A window with everything that can be done in one: a title, a cross, a text
/// field, and a list with things in it.
fn bag(g: &Gate, p: &mut Paint<'_, '_>, win: Win) {
    use Traits as T;
    let [x, y, w, h] = p.ui.windows.place(win);
    let grid = own(g);
    let track = Track::Grid(grid);
    p.spots.on(Surface::Win(win));
    p.put([x, y, w, h], Id::Block(Surface::Win(win)), T::NONE);
    p.put([x, y, w, 40.], Id::Title(win), T::LIFT);
    p.put([x + w - 36., y + 4., 32., 32.], Id::Close(win), T::TIP);
    p.put(
        [x + 10., y + 44., 200., 28.],
        Id::Field(Field::Search(win)),
        T::NONE,
    );
    p.ui.scrolls.measure(track, 100., 2000.);
    let body = [x + 10., y + 80., w - 20., 100.];
    p.put(body, Id::Block(Surface::Win(win)), T::NONE).wheel = Some(track);
    for (n, column) in (0..5).chain([usable(g)]).zip(0u8..) {
        let r = [x + 14. + 50. * f32::from(column), y + 84., 46., 46.];
        let traits = T::TIP | T::LIFT | T::TAKES | T::MENU;
        p.put(r, Id::Cell(grid, n), traits).wheel = Some(track);
    }
}
fn own(g: &Gate) -> Grid {
    Grid::Bag(g.campaign.party.lead)
}

/// Where in the bag the first thing stands that the bar takes.
fn usable(g: &Gate) -> u16 {
    let some = |i| offered(&g.campaign, i) > 0;
    let takes = |k: &Key| matches!(k, Key::Kind(i) if USABLE.contains(i) && some(*i));
    let all = g.items_order(own(g));
    all.iter().position(takes).unwrap_or(5).max(5) as u16
}

struct Table {
    board: Board,
    g: Gate,
    h: Handle,
    input: Input,
    now: u32,
}
impl Table {
    fn new(window: &str) -> Self {
        Self::with(window, Fill::Plain, |_| {})
    }
    fn with(window: &str, fill: Fill, change: fn(&mut Gate)) -> Self {
        Self::shaped(window, fill, (SCREEN, 100), change)
    }
    /// In a picture of so many pixels, with an interface of so many percent.
    fn shaped(
        window: &str,
        fill: Fill,
        (screen, percent): album::Shape,
        change: fn(&mut Gate),
    ) -> Self {
        let open = board::WINDOWS.iter().find(|w| w.0 == window).unwrap().1;
        let (mut g, h) = board::open(open, screen, fill);
        g.settings.interface_size = percent;
        g.settings.locked = true;
        g.settings.rows = 2;
        g.hud.new_screen = true;
        g.ui.wire.probe = Some(bag);
        g.sync_bar();
        change(&mut g);
        let mut input = Input::new(InputConfig {
            real_input: true,
            game_size: screen,
            ..Default::default()
        });
        // The mouse counts in pixels, its events in units, as in the game.
        let units = g.layout().size;
        input.set_game_size(units.0, units.1);
        input.set_viewport(Viewport::full(screen.0, screen.1));
        let real = std::env::var_os("VTM_DATA").is_some();
        let mut t = Self {
            board: if real {
                Board::installed()
            } else {
                Board::bare()
            },
            g,
            h,
            input,
            now: 1000,
        };
        t.to([2., 2.]);
        t.frame();
        t.frame();
        t
    }
    fn fight() -> Self {
        Self::new("world fight")
    }
    /// A fight with a full bar and a foe within arm's reach.
    fn duel() -> Self {
        Self::with("world fight", Fill::Full, |g| {
            let foe = g.team();
            let [x, y, z] = g.units[0].at;
            g.units[foe].at = [x + 45., y, z];
            g.units[foe].engaged = true;
            g.target = Some(foe);
            g.remaining = 12. * crate::gate::METRE;
        })
    }
    /// The first place of the bar whose thing can be used now.
    fn ready_place(&self) -> u8 {
        let ready = |&n: &u8| self.g.place_reason(usize::from(n)).is_none();
        (0..20).find(ready).expect("something can be done")
    }
    /// One round of the program: input, game, picture.
    fn frame(&mut self) {
        self.now += FRAME;
        self.g.clock(self.now);
        self.g.update(&self.h, &mut self.input, FRAME);
        self.g.ui_due();
        self.see();
    }
    fn see(&mut self) {
        let size = self.g.layout().size;
        let views = &mut self.g.hud.views;
        views.look_from([-760., -260., 560.], [60., 120., 30.], size);
        let share = self.input.cursor_share();
        assert!(self.g.draw(&mut self.board.images, share));
    }
    fn wait(&mut self, ms: u32) {
        for _ in 0..ms.div_ceil(FRAME) {
            self.frame();
        }
    }

    // --- the hand -------------------------------------------------------------
    fn to(&mut self, [x, y]: Point) {
        let (xrel, yrel) = (0., 0.);
        let motion = DeviceInput::MouseMotion { x, y, xrel, yrel };
        self.input.device(motion, self.now);
    }
    fn over(&mut self, id: Id) {
        let at = self.middle(id);
        self.to(at);
    }
    fn button(&mut self, button: MouseButton, down: bool) {
        let press = Injection::MouseButton { button, down };
        self.input.inject(press, self.now);
    }
    /// Down and up over a spot, and long enough after the click before.
    fn click(&mut self, id: Id) {
        self.over(id);
        self.push(LEFT);
        self.wait(DOUBLE as u32 + FRAME);
    }
    fn push(&mut self, button: MouseButton) {
        self.button(button, true);
        self.frame();
        self.button(button, false);
        self.frame();
    }
    /// Takes hold of a spot and carries it to a place, without letting go.
    fn carry(&mut self, from: Id, to: Point) {
        self.over(from);
        self.button(LEFT, true);
        self.frame();
        self.to(to);
        self.frame();
        self.frame();
    }
    /// Lets go of what it carries.
    fn release(&mut self) {
        self.button(LEFT, false);
        self.frame();
    }
    /// The menu of a spot.
    fn menu(&mut self, id: Id) {
        self.over(id);
        self.push(RIGHT);
        self.wait(200);
    }
    /// Rests on a spot until its tooltip stands.
    fn rest(&mut self, id: Id) {
        self.over(id);
        self.wait(700);
    }
    /// A key together with Shift, Ctrl or Alt.
    fn chord(&mut self, with: Dik, dik: Dik) {
        self.input.inject(
            Injection::Key {
                dik: with,
                down: true,
            },
            self.now,
        );
        self.key(dik);
        self.input.inject(
            Injection::Key {
                dik: with,
                down: false,
            },
            self.now,
        );
        self.frame();
    }
    fn wheel(&mut self, notches: f32) {
        self.input.device(DeviceInput::Wheel { notches }, self.now);
    }
    fn key(&mut self, dik: Dik) {
        for down in [true, false] {
            self.input.inject(Injection::Key { dik, down }, self.now);
        }
        self.frame();
    }
    /// A key of a letter as the platform sends it: the key and the letter.
    fn letter(&mut self, dik: Dik, text: &str) {
        self.input.inject(Injection::Text(text.into()), self.now);
        self.key(dik);
    }

    // --- what is seen ---------------------------------------------------------
    fn spot(&self, id: Id) -> &Spot {
        let spot = self.g.ui.spots.iter().rev().find(|s| s.id == id);
        spot.unwrap_or_else(|| panic!("{id:?} is not in the picture"))
    }
    fn middle(&self, id: Id) -> Point {
        let [x, y, w, h] = self.spot(id).rect;
        [x + w / 2., y + h / 2.]
    }
    fn at(&self, at: Point) -> Id {
        self.g.ui.hit(at).id
    }
    /// A foe in the world that nothing covers.
    fn foe(&self) -> (usize, Point) {
        let foes = self.g.team()..self.g.units.len();
        let marks = &self.g.ui.spots;
        marks
            .iter()
            .find_map(|s| {
                let Id::Act(Action::Target(i)) = s.id else {
                    return None;
                };
                let [x, y, w, h] = s.rect;
                let at = [x + w / 2., y + h / 2.];
                (foes.contains(&i) && s.on == Surface::World && self.at(at) == s.id)
                    .then_some((i, at))
            })
            .expect("a foe can be clicked")
    }
    /// A place in the world where nothing stands.
    fn ground(&self) -> Point {
        let places = (0..40 * 24).map(|n| [(n % 40) as f32 * 32. + 8., (n / 40) as f32 * 30. + 8.]);
        let mut free = places.filter(|&at| self.at(at) == Id::World);
        free.next().expect("some ground")
    }
    fn open(&mut self) {
        self.show(WIN);
    }
    fn show(&mut self, win: Win) {
        let now = self.g.ui.wire.now;
        self.g.ui.windows.toggle(win, 0, now);
        self.wait(400);
        assert!(self.g.ui.spots.iter().any(|s| s.id == Id::Title(win)));
    }
    fn is_open(&self) -> bool {
        self.g.ui.windows.open(WIN)
    }
    fn tip(&mut self) -> bool {
        self.g
            .with_ui(|ui, game| ui.tip(ui.wire.now, game).is_some())
    }
}

/// Without the switch the player sees and touches what was there before.
#[test]
fn the_old_screen_stays_until_the_switch() {
    let mut t = Table::with("world fight", Fill::Full, |g| g.hud.new_screen = false);
    let old = |s: &Spot| matches!(s.id, Id::Act(_));
    assert!(t.g.ui.spots.iter().all(old));
    assert!(!t.g.keys.places);
    t.g.hud.new_screen = true;
    t.frame();
    let mine = |s: &&Spot| !old(s) && !matches!(s.id, Id::Block(_));
    assert!(t.g.ui.spots.iter().filter(mine).count() > 60);
    assert!(t.g.keys.places);
}

/// Two parts with the same name would answer for each other.
#[test]
fn every_spot_has_a_name_of_its_own() {
    for (window, fill) in [
        ("world", Fill::Full),
        ("world fight", Fill::Full),
        ("world reaction", Fill::Plain),
        ("feeding offer", Fill::Plain),
    ] {
        let t = Table::with(window, fill, |_| {});
        let spots = &t.g.ui.spots;
        for (n, s) in spots.iter().enumerate() {
            let shared = matches!(s.id, Id::Act(_) | Id::Block(_));
            let twin = spots[n + 1..].iter().find(|o| o.id == s.id);
            assert!(shared || twin.is_none(), "{window}: {:?} twice", s.id);
        }
    }
}

#[test]
fn the_interface_lies_on_top_of_the_world() {
    let t = Table::fight();
    let bar = t.middle(Id::Bar(5));
    assert_eq!(t.at(bar), Id::Bar(5));
    assert_eq!(t.g.hud.hit(t.g.hud.old_units(bar)), Some(Action::Block));
    // An old window puts all of it to sleep.
    let mut t = t;
    t.g.panel = Panel::Customize(0, None);
    t.see();
    let awake = |s: &Spot| !matches!(s.id, Id::Act(_));
    assert!(!t.g.ui.spots.iter().any(awake));
}

#[test]
fn a_press_acts_at_the_release_over_the_same_spot() {
    let mut t = Table::fight();
    // The picture changes in between, the spot is still there.
    t.over(PLUS);
    t.button(LEFT, true);
    t.frame();
    t.g.settings.screen.log = LogSize::Tall;
    t.g.note = "Something else to say.".into();
    t.frame();
    assert_eq!(t.g.settings.rows, 2);
    t.button(LEFT, false);
    t.frame();
    assert_eq!(t.g.settings.rows, 3);

    // The spot is gone when the button comes up.
    t.over(Id::Bar(40));
    t.button(LEFT, true);
    t.frame();
    t.g.settings.rows = 1;
    t.frame();
    t.g.ui.wire.log.clear();
    t.button(LEFT, false);
    t.frame();
    assert_eq!(t.g.ui.wire.log, []);

    // The hand thinks better of it.
    t.over(PLUS);
    t.button(LEFT, true);
    t.frame();
    t.to(t.ground());
    t.frame();
    t.button(LEFT, false);
    t.frame();
    assert_eq!(t.g.settings.rows, 1);
    assert_eq!(t.g.ui.wire.log, []);
}

/// All in one frame, as after a hiccup: the picture is still the old one.
#[test]
fn a_whole_click_between_two_pictures_counts() {
    let mut t = Table::fight();
    t.over(PLUS);
    t.button(LEFT, true);
    t.button(LEFT, false);
    t.to(t.ground());
    t.frame();
    assert_eq!(t.g.settings.rows, 3);
}

#[test]
fn the_world_acts_at_the_press_and_never_through_a_window() {
    let mut t = Table::duel();
    let (foe, at) = t.foe();
    t.g.target = None;
    t.to(at);
    t.button(LEFT, true);
    t.frame();
    assert_eq!(t.g.target, Some(foe), "at the press: {}", t.g.note);
    t.button(LEFT, false);
    t.frame();

    // Down in the world and up over a window.
    let mut t = Table::duel();
    t.open();
    let [x, y] = t.middle(Id::Title(WIN));
    t.carry(Id::Title(WIN), [x - 560., y]);
    t.button(LEFT, false);
    t.frame();
    let cross = t.middle(Id::Close(WIN));
    let ground = t.ground();
    t.to(ground);
    t.button(LEFT, true);
    t.frame();
    t.to(cross);
    t.frame();
    t.button(LEFT, false);
    t.frame();
    assert!(t.is_open());

    // Down in a window and up over a foe.
    let (_, at) = t.foe();
    t.g.target = None;
    t.to(cross);
    t.button(LEFT, true);
    t.frame();
    t.to(at);
    t.frame();
    t.button(LEFT, false);
    t.frame();
    assert_eq!(t.g.target, None);
    assert!(t.is_open());
}

#[test]
fn two_buttons_at_once_do_one_thing_at_most() {
    for first in [LEFT, RIGHT] {
        let second = if first == LEFT { RIGHT } else { LEFT };
        for up in [[first, second], [second, first]] {
            let mut t = Table::fight();
            t.over(PLUS);
            for (b, down) in [
                (first, true),
                (second, true),
                (up[0], false),
                (up[1], false),
            ] {
                t.button(b, down);
                t.frame();
            }
            let menu = usize::from(t.g.ui.menu.is_some());
            assert!(t.g.ui.wire.log.len() + menu <= 1, "{first:?} {up:?}");
            assert!(t.g.ui.gesture.hold().is_none());
        }
    }
}

#[test]
fn the_wheel_belongs_to_what_is_below_the_pointer() {
    let mut t = Table::fight();
    t.open();
    let track = Track::Grid(own(&t.g));
    let turned = |t: &mut Table, at: Point| {
        t.to(at);
        t.frame();
        let before = t.g.ui.scrolls.get(track).to;
        for e in {
            t.wheel(-1.);
            t.input.take_mouse_events().events
        } {
            t.g.mouse(&t.h, e);
        }
        (
            t.g.wheel_in_world() != 0.,
            t.g.ui.scrolls.get(track).to != before,
        )
    };
    let list = t.middle(Id::Cell(own(&t.g), 1));
    let (bar, title, ground) = (t.middle(Id::Bar(3)), t.middle(Id::Title(WIN)), t.ground());
    assert_eq!(turned(&mut t, list), (false, true), "over the list");
    assert_eq!(turned(&mut t, bar), (false, false), "over the bar");
    assert_eq!(turned(&mut t, title), (false, false), "over the title");
    assert_eq!(turned(&mut t, ground), (true, false), "over the world");
}

#[test]
fn a_window_of_the_computer_takes_the_mouse_away() {
    let mut t = Table::fight();
    t.over(PLUS);
    t.button(LEFT, true);
    t.frame();
    t.input.device(DeviceInput::FocusLost, t.now);
    t.frame();
    assert!(t.g.ui.gesture.hold().is_none());
    t.button(LEFT, false);
    t.frame();
    assert_eq!(t.g.settings.rows, 2);
    t.click(PLUS);
    assert_eq!(t.g.settings.rows, 3, "and it works again");
}

#[test]
fn a_double_click_is_two_clicks_within_350_ms() {
    for (gap, clicks) in [(DOUBLE, 2), (DOUBLE + 1, 1)] {
        let mut t = Table::fight();
        t.over(Id::Bar(0));
        t.frame();
        let at = t.input.cursor();
        let mut count = 0;
        for n in 0..2 {
            for down in [true, false] {
                let kind = MouseEventKind::Button(LEFT, down);
                let time_ms = t.now + n * gap as u32;
                let e = MouseEvent {
                    kind,
                    time_ms,
                    seq: 0,
                    at,
                };
                for out in t.g.heard(e) {
                    if let Out::Touch(Touch {
                        kind: Kind::Click(n),
                        ..
                    }) = out
                    {
                        count = n;
                    }
                }
            }
        }
        assert_eq!(count, clicks, "{gap} ms");
    }
}

#[test]
fn the_right_button_opens_a_menu_only_where_it_went_down() {
    let mut t = Table::fight();
    let (_, at) = t.foe();
    t.to(at);
    t.button(RIGHT, true);
    t.frame();
    assert!(t.g.ui.menu.is_none(), "at the release");
    t.button(RIGHT, false);
    t.frame();
    assert!(t.g.ui.menu.is_some());
    t.key(Dik::ESCAPE);
    assert!(t.g.ui.menu.is_none());

    // A hand that turns the camera moves, with either button for it.
    for button in [RIGHT, MouseButton::Middle] {
        t.to(at);
        t.button(button, true);
        t.frame();
        t.to([at[0] + 60., at[1]]);
        t.frame();
        t.to(at);
        t.frame();
        t.button(button, false);
        t.frame();
        assert!(t.g.ui.menu.is_none(), "{button:?}");
    }
}

/// A click beside a menu only closes it, whatever lies there.
#[test]
fn a_menu_takes_the_next_click() {
    let mut t = Table::fight();
    let (_, at) = t.foe();
    t.to(at);
    t.push(RIGHT);
    assert!(t.g.ui.menu.is_some());
    t.over(PLUS);
    t.push(LEFT);
    assert!(t.g.ui.menu.is_none());
    assert_eq!(t.g.settings.rows, 2);
    t.click(PLUS);
    assert_eq!(t.g.settings.rows, 3);
}

#[test]
fn tooltips_wait_once_and_never_take_a_click() {
    let mut t = Table::fight();
    t.over(LOCK);
    t.frame();
    t.wait(200 - 3 * FRAME);
    assert!(!t.tip(), "too early");
    t.wait(4 * FRAME);
    assert!(t.tip());
    let spots = t.g.ui.spots.len();
    t.over(PLUS);
    t.frame();
    assert!(t.tip(), "the neighbour has it at once");
    assert_eq!(t.g.ui.spots.len(), spots, "a tooltip has no spots");
    t.push(LEFT);
    assert_eq!(t.g.settings.rows, 3);
    assert!(!t.tip(), "gone with the press");

    // The setting reaches it.
    t.g.settings.screen.tip_delay = 500;
    t.to(t.ground());
    t.wait(600);
    t.over(LOCK);
    t.wait(400);
    assert!(!t.tip());
    t.wait(160);
    assert!(t.tip());
}

/// Neither the pointer nor the thing it explains is ever covered.
#[test]
fn a_tooltip_is_never_under_the_pointer() {
    let mut seen = 0;
    for size in [100, 150] {
        let mut t = Table::with("world fight", Fill::Full, |_| {});
        t.g.settings.interface_size = size;
        t.g.settings.screen.tip_delay = 0;
        t.frame();
        let all = t.g.ui.spots.iter().filter(|s| s.traits.has(Traits::TIP));
        let ids: Vec<Id> = all.map(|s| s.id).collect();
        for id in ids {
            let Some(at) = t.g.ui.spot(id).map(|_| t.middle(id)) else {
                continue;
            };
            if t.at(at) != id {
                continue;
            }
            t.to(at);
            t.g.ui.wire.tip = None;
            t.wait(2 * FRAME);
            let Some(sheet) = t.g.ui.wire.tip else {
                continue;
            };
            let unit = t.g.ui.unit;
            assert!(!within(sheet, unit.design(at)), "{size}: {id:?} {sheet:?}");
            seen += 1;
        }
    }
    assert!(seen > 60, "only {seen} tooltips");
}

#[test]
fn a_disabled_spot_says_why() {
    let mut t = Table::fight();
    for _ in 0..2 {
        t.click(PLUS);
    }
    assert_eq!(t.g.settings.rows, 4);
    let why = t.spot(PLUS).off.clone().expect("no fifth row");
    t.g.ui.wire.log.clear();
    t.click(PLUS);
    assert_eq!((t.g.settings.rows, t.g.note.as_str()), (4, &*why));
    assert_eq!(t.g.ui.wire.log, []);
    t.click(MINUS);
    assert_eq!(t.g.settings.rows, 3);
}

/// The interface keeps the last click for 0.8 s, also from the new bar.
#[test]
fn a_click_during_a_movement_is_kept() {
    let place = Table::duel().ready_place();
    for id in [Id::Bar(place), END, MELEE] {
        let mut t = Table::duel();
        t.g.timer = 5_000;
        t.click(id);
        assert!(t.g.queue.waiting(), "{id:?}: {}", t.g.note);
        t.wait(900);
        // The end of the turn waits for the last step, everything else runs out.
        assert_eq!(t.g.queue.waiting(), id == END, "{id:?}");
    }
    // What the figure cannot do at all says so and leaves no trace.
    let mut t = Table::duel();
    t.g.timer = 5_000;
    t.g.units[0].acted = true;
    t.click(Id::Bar(place));
    assert!(!t.g.queue.waiting());
    assert!(t.g.note.starts_with("Your action is spent"), "{}", t.g.note);
}

/// Behind the new windows the world goes on outside a fight only.
#[test]
fn one_answer_whether_the_world_goes_on() {
    let mut t = Table::new("world");
    assert!(t.g.world_runs());
    t.open();
    assert!(t.g.world_runs());
    t.g.rules.stepping = true;
    assert!(!t.g.world_runs());
    t.g.rules.stepping = false;
    t.g.panel = Panel::Inventory;
    assert!(!t.g.world_runs());

    let mut t = Table::fight();
    assert!(t.g.world_runs());
    let who = t.g.campaign.party.lead;
    t.click(END);
    assert_ne!(t.g.campaign.party.lead, who, "the turn is over");

    let mut t = Table::fight();
    t.open();
    assert!(!t.g.world_runs());
    t.g.order = vec![t.g.team(), 0];
    t.g.phase = Phase::Enemy;
    t.g.timer = 300;
    t.wait(800);
    assert_eq!(t.g.timer, 300, "they wait for the window");
    t.over(Id::Close(WIN));
    t.push(LEFT);
    assert!(!t.is_open());
    t.wait(200);
    assert!(t.g.timer != 300 || t.g.phase != Phase::Enemy);
}
