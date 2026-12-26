//! Random input through every window, and the controls that do nothing.
use super::{
    ink, known, regions,
    stage::{self, Fill, Stage, WINDOWS},
    survey::Found,
};
use crate::gate::{canvas::Point, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Mutex,
};
use vtm_platform::input::{DeviceInput, Injection, InputConfig};

const SCREEN: (u32, u32) = (1280, 720);
const FRAME: u32 = 16;
const HANDS: usize = 12;

/// A mouse and a keyboard with a mind of their own, always the same one.
struct Hand {
    dice: u64,
    input: Input,
    now: u32,
    /// What went in during this frame, for the report.
    did: String,
    keys: Vec<Dik>,
    buttons: Vec<MouseButton>,
}
impl Hand {
    fn new(seed: u64) -> Self {
        let mut input = Input::new(InputConfig {
            real_input: true,
            game_size: SCREEN,
            ..Default::default()
        });
        input.set_game_size(SCREEN.0, SCREEN.1);
        Self {
            dice: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            input,
            now: 0,
            did: String::new(),
            keys: vec![],
            buttons: vec![],
        }
    }
    fn roll(&mut self, n: usize) -> usize {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice % n.max(1) as u64) as usize
    }
    fn aim(&mut self, (x, y): Point) {
        let (x, y) = (x as f32, y as f32);
        let motion = DeviceInput::MouseMotion {
            x,
            y,
            xrel: 0.,
            yrel: 0.,
        };
        self.input.device(motion, self.now);
    }
    fn button(&mut self, button: MouseButton, down: bool) {
        self.buttons.retain(|b| *b != button);
        if down {
            self.buttons.push(button);
        }
        let press = Injection::MouseButton { button, down };
        self.input.inject(press, self.now);
    }
    fn key(&mut self, dik: Dik, down: bool) {
        self.keys.retain(|k| *k != dik);
        if down {
            self.keys.push(dik);
        }
        self.input.inject(Injection::Key { dik, down }, self.now);
    }
    /// Mostly a control of the window, now and then any spot.
    fn spot(&mut self, g: &Gate) -> Point {
        let n = g.hud.zones.len();
        if n == 0 || self.roll(8) == 0 {
            return (self.roll(1280) as i32, self.roll(720) as i32);
        }
        let n = self.roll(n);
        let zone = g.hud.regions().nth(n);
        zone.map_or((0, 0), |z| ink::middle(z.0))
    }
    /// The input of one frame.
    fn play(&mut self, g: &Gate) {
        self.now += FRAME;
        let at = self.spot(g);
        let step = self.roll(100);
        self.did = format!("{:?} {step} {at:?} {:?}", g.panel, g.hud.hit(at));
        match step {
            0..45 => {
                self.aim(at);
                self.button(MouseButton::Left, true);
                self.button(MouseButton::Left, false);
            }
            45..58 => {
                self.aim(at);
                self.button(MouseButton::Left, true);
            }
            58..68 => {
                self.aim(at);
                self.button(MouseButton::Left, false);
            }
            68..74 => {
                self.aim(at);
                self.button(MouseButton::Right, true);
                self.button(MouseButton::Right, false);
            }
            74..80 => {
                let notches = if self.roll(2) == 0 { 1 } else { -1 };
                self.aim(at);
                self.input.inject(Injection::Wheel { notches }, self.now);
            }
            80..95 => {
                let k = Dik(1 + self.roll(210) as u8);
                self.did += &format!(" key {}", k.0);
                self.key(k, true);
                if self.roll(6) > 0 {
                    self.key(k, false);
                }
            }
            95..97 => {
                let c = 32 + self.roll(95) as u8;
                self.input.inject(Injection::Char(c), self.now);
            }
            _ => self.aim(at),
        }
    }
    fn let_go(&mut self) {
        self.did = "all let go".into();
        self.now += FRAME;
        for b in std::mem::take(&mut self.buttons) {
            self.button(b, false);
        }
        for k in std::mem::take(&mut self.keys) {
            self.key(k, false);
        }
    }
}

/// The windows a hand can use. A talk needs the voices of the installed game
/// to go on, which this stage has not.
fn windows() -> Vec<(&'static str, stage::Open)> {
    let mut all = WINDOWS.to_vec();
    all.retain(|w| !w.0.starts_with("talk"));
    all
}

/// Every copy of every item: carried, worn, stored and on the ground.
pub(in crate::gate) fn goods(g: &Gate) -> Vec<u32> {
    let c = &g.campaign;
    let count = |i: Item| {
        let party = c.party.others.iter().map(|p| u32::from(p.bag.count(i)));
        let ground = g.sites.iter().filter(|s| !s.used).flat_map(|s| &s.loot);
        u32::from(c.bag.count(i))
            + u32::from(c.stash[i as usize])
            + party.sum::<u32>()
            + ground
                .filter(|l| l.0 == i)
                .map(|l| u32::from(l.1))
                .sum::<u32>()
    };
    Item::ALL.iter().map(|&i| count(i)).collect()
}
/// Gear that came or went. Supplies are used up by play and coins change
/// hands, so only things to wear must keep their number.
pub(in crate::gate) fn changed(before: &[u32], after: &[u32]) -> Option<String> {
    let mut both = Item::ALL.iter().zip(before.iter().zip(after));
    both.find(|(i, (a, b))| i.slot().is_some() && a != b)
        .map(|(i, (a, b))| format!("{i:?} {a} to {b}"))
}
fn dragging(g: &Gate) -> bool {
    let h = &g.hud;
    h.drag.is_some() || h.moving.is_some() || h.resize.is_some()
}

/// Twenty frames in one window, then everything is let go.
fn visit(
    stage: &mut Stage,
    hand: &mut Hand,
    window: stage::Open,
    fill: Fill,
    seen: &Mutex<BTreeSet<String>>,
) -> Vec<String> {
    let (mut g, h) = stage::open(window, SCREEN, fill);
    // A restart or a new game brings another campaign without this mark.
    g.campaign.loot_seed = 77;
    let mut out = Vec::new();
    for n in 0..20 {
        // A quick hand is ahead of the picture every other time.
        if n % 2 == 0 {
            let at = hand.input.cursor();
            stage.draw(&mut g, at);
        }
        if n < 19 {
            hand.play(&g);
        } else {
            hand.let_go();
        }
        let before = goods(&g);
        let panel = g.panel;
        let trade = g.story.shop.is_some();
        let fresh = (g.startup, g.campaign.loot_seed);
        g.update(&h, &mut hand.input, FRAME);
        if panel != g.panel {
            let step = format!("{panel:?} {:?}", g.panel);
            seen.lock().expect("No panic while noting").insert(step);
        }
        let same = fresh == (g.startup, g.campaign.loot_seed);
        if let Some(what) = changed(&before, &goods(&g)).filter(|_| !trade && same) {
            println!("{what} by {}", hand.did);
            out.push("gear changed its number".into());
        }
    }
    if dragging(&g) {
        println!("a drag is left after {}", hand.did);
        out.push("a drag is left hanging".into());
    }
    out
}
fn wander(seed: usize, seen: &Mutex<BTreeSet<String>>) -> Found {
    let mut stage = Stage::bare();
    let mut hand = Hand::new(seed as u64 + 1);
    let mut found = Found::new();
    let windows = windows();
    for n in 0..25 {
        let (name, window) = windows[(n * HANDS + seed) % windows.len()];
        let fill = if (n / 2) % 2 == 0 {
            Fill::Full
        } else {
            Fill::Plain
        };
        let walk = AssertUnwindSafe(|| visit(&mut stage, &mut hand, window, fill, seen));
        let told = catch_unwind(walk).unwrap_or_else(|_| {
            println!("panic in {name} by {}", hand.did);
            vec!["panics".into()]
        });
        for what in told {
            let key = (format!("clicks in {name}"), what);
            found.entry(key).or_insert(vec!["1280x720"]);
        }
    }
    found
}

/// Twelve hands of five hundred frames.
#[test]
fn random_input_loses_nothing_and_leaves_no_drag() {
    let seen = Mutex::default();
    let found = std::thread::scope(|s| {
        let hands: Vec<_> = (0..HANDS)
            .map(|n| {
                let seen = &seen;
                s.spawn(move || wander(n, seen))
            })
            .collect();
        hands
            .into_iter()
            .flat_map(|w| w.join().expect("Panics are caught within"))
            .collect()
    });
    let steps = seen.into_inner().expect("No panic while noting").len();
    println!("{steps} different ways from one window to another");
    assert!(steps > 40, "The clicks no longer reach the windows");
    known::check(&found, false, "clicks");
}

/// What a player could notice after a click: the picture, words and state.
type Answer = (u64, String, String, usize);
fn answer(stage: &mut Stage, g: &mut Gate, at: Point) -> Answer {
    let ink = stage.draw(g, at);
    let h = &g.hud;
    let said = format!("{}{}{}", g.note, h.bar_message, h.slot_message);
    let state = format!(
        "{:?}{:?}{:?}{:?}",
        g.panel,
        g.phase,
        g.armed.is_some(),
        g.exit
    );
    (ink.trace, said, state, g.history.len())
}
/// Controls whose click shows in the camera, the program or the folder of
/// saves, which this stage lacks.
fn elsewhere(a: Action) -> bool {
    use Action::*;
    matches!(
        a,
        Move(_)
            | Block
            | Recenter
            | Rotate(_)
            | Screen(_)
            | WindowSize(_)
            | TurnModel
            | ReadSlot(_)
            | WriteSlot(_)
            | New
            | Depart
    )
}
/// One click at a spot of a fresh window, or only the cursor there.
fn press(stage: &mut Stage, window: stage::Open, at: Point, click: bool) -> Answer {
    let (mut g, h) = stage::open(window, SCREEN, Fill::Full);
    stage.draw(&mut g, at);
    let mut hand = Hand::new(1);
    hand.aim(at);
    g.update(&h, &mut hand.input, FRAME);
    stage.draw(&mut g, at);
    if click {
        hand.button(MouseButton::Left, true);
        hand.button(MouseButton::Left, false);
    }
    g.update(&h, &mut hand.input, FRAME);
    answer(stage, &mut g, at)
}
/// Clicks the controls of a window. The page that is open already, or the
/// person in the lead, has nothing to tell. So a kind of control is dead only
/// when none of its first six answers.
fn dead(stage: &mut Stage, part: usize) -> Found {
    let mut found = Found::new();
    for &(name, window) in windows().iter().skip(part).step_by(HANDS) {
        let (mut g, _) = stage::open(window, SCREEN, Fill::Full);
        stage.draw(&mut g, stage::AWAY);
        let mut kinds = BTreeMap::<String, Vec<(Point, Action)>>::new();
        for (r, a) in g.hud.regions() {
            let at = ink::middle(r);
            let dark = g.panel == Panel::World && !g.usable(a);
            if g.hud.hit(at) == Some(a) && !elsewhere(a) && !dark {
                kinds.entry(regions::kind(a)).or_default().push((at, a));
            }
        }
        for (kind, spots) in kinds {
            let mut six = spots.iter().take(6);
            if six.all(|s| press(stage, window, s.0, false) == press(stage, window, s.0, true)) {
                println!("{name}: {:?}", &spots[..spots.len().min(6)]);
                found
                    .entry((
                        format!("answers in {name}"),
                        format!("{kind} gives no answer"),
                    ))
                    .or_insert(vec!["1280x720"]);
            }
        }
    }
    found
}
#[test]
fn a_control_answers_its_click() {
    let found = std::thread::scope(|s| {
        let work: Vec<_> = (0..HANDS)
            .map(|n| s.spawn(move || dead(&mut Stage::bare(), n)))
            .collect();
        work.into_iter()
            .flat_map(|w| w.join().expect("Every control can be pressed"))
            .collect()
    });
    known::check(&found, false, "answers");
}
