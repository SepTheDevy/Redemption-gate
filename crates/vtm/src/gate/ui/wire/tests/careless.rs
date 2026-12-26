//! A careless hand over the whole new screen: every window, every key, several
//! at once, in a fight and outside, in talks and shops, in every size.
//!
//! `STORM_SEEDS=2000 STORM_FROM=100` hunts longer than the ordinary run does.
use super::*;
use crate::gate::{
    Phase,
    ui::{
        check::clicks::{changed, goods},
        older::newer,
    },
};
use std::{
    collections::{BTreeMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
};

const HANDS: u64 = 12;
const STEPS: usize = 120;
/// Where a hand begins.
const SCENES: [&str; 11] = [
    "world",
    "world fight",
    "world",
    "world fight",
    "shop smith",
    "shop unorna",
    "talk answers",
    "start",
    "world defeat",
    "world reaction",
    "world labels",
];
const SHAPES: [((u32, u32), u32); 6] = [
    ((1280, 720), 100),
    ((1280, 720), 200),
    ((2560, 720), 100),
    ((2560, 1600), 100),
    ((1024, 768), 100),
    ((1920, 1080), 150),
];
/// The keys that open, walk and close, more often than the others.
const KNOWN: [Dik; 24] = [
    Dik::ESCAPE,
    Dik::ESCAPE,
    Dik::RETURN,
    Dik::SPACE,
    Dik::TAB,
    Dik::UP,
    Dik::DOWN,
    Dik::LEFT,
    Dik::RIGHT,
    Dik::I,
    Dik::K,
    Dik::B,
    Dik::J,
    Dik::M,
    Dik::L,
    Dik::T,
    Dik::H,
    Dik::N,
    Dik::O,
    Dik::P,
    Dik::F1,
    Dik::F10,
    Dik::DELETE,
    Dik::E,
];
const HELD: [Dik; 6] = [
    Dik::LSHIFT,
    Dik::LCONTROL,
    Dik::LMENU,
    Dik::RSHIFT,
    Dik::RCONTROL,
    Dik::RMENU,
];

struct Luck(u64);
impl Luck {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n.max(1) as u64) as usize
    }
}

struct Hand {
    luck: Luck,
    buttons: Vec<MouseButton>,
    keys: Vec<Dik>,
    did: VecDeque<String>,
    /// Something that takes a thing or gives one away on purpose.
    trade: bool,
}
impl Hand {
    fn new(seed: u64) -> Self {
        Self {
            luck: Luck(seed.wrapping_mul(77_777)),
            buttons: vec![],
            keys: vec![],
            did: VecDeque::new(),
            trade: false,
        }
    }
    fn note(&mut self, what: String) {
        if self.did.len() > 14 {
            self.did.pop_front();
        }
        self.did.push_back(what);
    }
    /// Mostly on a spot, sometimes anywhere, even outside.
    fn aim(&mut self, t: &mut Table) -> Id {
        let [w, h] = [t.g.layout().size.0, t.g.layout().size.1];
        let spots = &t.g.ui.spots;
        let at = if self.luck.below(7) == 0 || spots.is_empty() {
            let mut to = |n: u32| self.luck.below(n as usize + 80) as f32 - 40.;
            [to(w), to(h)]
        } else {
            let [x, y, w, h] = spots[self.luck.below(spots.len())].rect;
            let mut part = || self.luck.below(100) as f32 / 100.;
            [x + w * part(), y + h * part()]
        };
        let id = t.at(at);
        t.to(at);
        id
    }
    fn press(&mut self, t: &mut Table, b: MouseButton, down: bool) {
        self.buttons.retain(|o| *o != b);
        if down {
            self.buttons.push(b);
        }
        t.button(b, down);
    }
    fn stroke(&mut self, t: &mut Table, dik: Dik, down: bool) {
        self.keys.retain(|o| *o != dik);
        if down {
            self.keys.push(dik);
        }
        t.input.inject(Injection::Key { dik, down }, t.now);
    }
    /// What one picture brings.
    fn play(&mut self, t: &mut Table) {
        let step = self.luck.below(100);
        let lost = self.luck.below(60) == 0;
        let word = match step {
            0..34 => {
                let id = self.aim(t);
                for _ in 0..=usize::from(self.luck.below(6) == 0) {
                    self.press(t, LEFT, true);
                    self.press(t, LEFT, false);
                }
                format!("click {id:?}")
            }
            34..46 => {
                let id = self.aim(t);
                self.press(t, LEFT, true);
                format!("down {id:?}")
            }
            46..56 => {
                let id = self.aim(t);
                self.press(t, LEFT, false);
                format!("up {id:?}")
            }
            56..64 => {
                let id = self.aim(t);
                self.press(t, RIGHT, true);
                if self.luck.below(5) > 0 {
                    self.press(t, RIGHT, false);
                }
                format!("right {id:?}")
            }
            64..69 => {
                let id = self.aim(t);
                t.wheel([1., -1., 0.25, -7.][self.luck.below(4)]);
                format!("wheel {id:?}")
            }
            69..92 => {
                let dik = if self.luck.below(4) > 0 {
                    KNOWN[self.luck.below(KNOWN.len())]
                } else {
                    Dik(1 + self.luck.below(220) as u8)
                };
                let with = HELD.get(self.luck.below(24)).copied();
                if let Some(with) = with {
                    self.stroke(t, with, true);
                }
                self.stroke(t, dik, true);
                if self.luck.below(6) > 0 {
                    self.stroke(t, dik, false);
                }
                if let Some(with) = with.filter(|_| self.luck.below(4) > 0) {
                    self.stroke(t, with, false);
                }
                format!("key {with:?} {dik:?}")
            }
            92..95 => {
                let text = ["a", "7", "ß", "é", " ", "."][self.luck.below(6)];
                t.input.inject(Injection::Text(text.into()), t.now);
                format!("text {text:?}")
            }
            95 => {
                let shape = SHAPES[self.luck.below(SHAPES.len())];
                size(t, shape);
                format!("size {shape:?}")
            }
            _ => format!("over {:?}", self.aim(t)),
        };
        self.note(word);
        if lost {
            // Windows tells nobody about buttons and keys let go elsewhere.
            t.input.device(DeviceInput::FocusLost, t.now);
            self.buttons.clear();
            self.keys.clear();
            self.note("focus lost".into());
        }
    }
    fn let_go(&mut self, t: &mut Table) {
        for b in std::mem::take(&mut self.buttons) {
            t.button(b, false);
        }
        for dik in std::mem::take(&mut self.keys) {
            t.input.inject(Injection::Key { dik, down: false }, t.now);
        }
        self.note("all let go".into());
    }
}
/// Another picture and interface size, as when the player pulls the window.
fn size(t: &mut Table, ((w, h), percent): ((u32, u32), u32)) {
    t.g.display.pixels = (w, h);
    t.g.settings.interface_size = percent;
    let units = t.g.layout().size;
    t.input.set_game_size(units.0, units.1);
    t.input.set_viewport(Viewport::full(w, h));
}

/// What may never be, whatever the hand did.
fn wrong(t: &Table, held: &[MouseButton]) -> Option<String> {
    let ui = &t.g.ui;
    let left = held.contains(&LEFT);
    if ui.carry.is_some() && !(left && ui.gesture.carrying()) {
        return Some("something hangs on the pointer".into());
    }
    if ui.gesture.hold().is_some() && held.is_empty() {
        return Some("a press without a button".into());
    }
    if ui.menu.is_some() && ui.ask.is_some() {
        return Some("a menu behind a question".into());
    }
    let open: Vec<Win> = ui.windows.drawn().iter().map(|w| w.win).collect();
    let stands = |w: &&Win| ui.windows.open(**w);
    if open.iter().filter(stands).filter(|w| w.large()).count() > 1 {
        return Some(format!("two large windows, {open:?}"));
    }
    let [w, h] = ui.windows.area;
    for win in open.iter().filter(stands) {
        let [x, y, a, b] = ui.windows.place(*win);
        if x < -0.5 || y < -0.5 || x + a > w + 0.5 || y + b > h + 0.5 {
            return Some(format!("{win:?} leaves the picture"));
        }
    }
    if let Some((win, _)) = newer(t.g.panel) {
        return Some(format!("the old window {:?} for {win:?}", t.g.panel));
    }
    if !matches!(t.g.panel, Panel::World | Panel::Start | Panel::Context(..)) {
        return Some(format!("an old window, {:?}", t.g.panel));
    }
    if t.g.hud.hidden || matches!(t.g.panel, Panel::Context(..)) {
        // The player put the whole interface away. Esc brings it back. The
        // menu of a foe takes every other zone away until it closes.
        return None;
    }
    // Open and not to be seen, it would hold the game and take Esc.
    let floor = |w: &&Win| ui.spots.iter().any(|s| s.on == Surface::Win(**w));
    let unseen = open.iter().filter(stands).find(|w| !floor(w));
    unseen.map(|w| format!("{w:?} is open and not in the picture"))
}
/// Every window goes with Esc, and nothing is left on the pointer.
fn way_out(t: &mut Table) -> Option<String> {
    for _ in 0..14 {
        let ui = &t.g.ui;
        if !ui.windows.any() && ui.menu.is_none() && ui.ask.is_none() {
            return None;
        }
        if ui.windows.front() == Some(Win::End) {
            return None;
        }
        t.key(Dik::ESCAPE);
        t.wait(250);
    }
    let ui = &t.g.ui;
    let ask = ui.ask.as_ref().map(|a| a.title.clone());
    Some(format!("no way out of {:?} {ask:?}", ui.windows.front()))
}

/// A blow can break the armour it hits: then a piece is gone by the rules.
fn armour_broke(t: &Table) -> bool {
    let late = t.g.feed.iter().rev().take(6);
    let mut told = late.filter_map(|e| serde_json::to_string(e).ok());
    told.any(|e| e.contains(" broke"))
}

fn visit(t: &mut Table, hand: &mut Hand) -> Result<(), String> {
    t.g.campaign.loot_seed = 77;
    for _ in 0..STEPS {
        let before = goods(&t.g);
        let fresh = (t.g.startup, t.g.campaign.loot_seed);
        hand.trade |= t.g.story.shop.is_some();
        hand.play(t);
        for _ in 0..1 + hand.luck.below(3) * hand.luck.below(5) {
            t.frame();
        }
        // The hand has left the game, or begun another one.
        if t.g.exit || fresh != (t.g.startup, t.g.campaign.loot_seed) {
            return Ok(());
        }
        if let Some(what) = wrong(t, &hand.buttons) {
            return Err(what);
        }
        let gone = changed(&before, &goods(&t.g));
        if let Some(what) = gone.filter(|_| !hand.trade && !armour_broke(t)) {
            return Err(format!("gear changed its number, {what}"));
        }
    }
    hand.let_go(t);
    t.wait(400);
    if t.g.exit {
        return Ok(());
    }
    if t.g.ui.carry.is_some() || t.g.ui.gesture.hold().is_some() {
        return Err("a drag is left hanging".into());
    }
    if let Some(what) = way_out(t) {
        return Err(what);
    }
    if t.g.keyboard_taken() || !t.g.keys.taken.is_empty() {
        return Err("the keyboard still belongs to something closed".into());
    }
    Ok(())
}
fn run(seed: u64) -> Option<(String, String)> {
    let scene = SCENES[(seed % SCENES.len() as u64) as usize];
    let shape = SHAPES[(seed / SCENES.len() as u64 % SHAPES.len() as u64) as usize];
    let mut hand = Hand::new(seed);
    let walk = AssertUnwindSafe(|| {
        let mut t = Table::shaped(scene, Fill::Full, shape, |g| {
            g.settings.rows = 4;
            g.settings.locked = false;
            g.ui.wire.probe = None;
            g.story.voices = Some(Default::default());
        });
        if scene == "world labels" {
            // The chest at the feet of the leader, opened.
            t.g.phase = Phase::Explore;
            t.g.panel = Panel::Loot(t.g.sites.len() - 1);
            t.wait(400);
        }
        visit(&mut t, &mut hand).map_err(|e| {
            let phase = matches!(t.g.phase, Phase::Explore);
            let open: Vec<_> = t.g.ui.windows.drawn().iter().map(|w| w.win).collect();
            format!("{e} [explore {phase}, {open:?}, {:?}]", t.g.panel)
        })
    });
    let told = catch_unwind(walk).unwrap_or_else(|e| {
        let text = e.downcast_ref::<String>().cloned();
        Err(format!("panics {}", text.unwrap_or_default()))
    });
    let what = told.err()?;
    let kind = what.split([',', '[']).next().unwrap_or("").to_owned();
    let did = hand.did.iter().map(|d| format!("\n    {d}"));
    let tale = did.collect::<String>();
    Some((
        kind,
        format!("seed {seed} in {scene} {shape:?}: {what}{tale}"),
    ))
}
fn number(name: &str, usual: u64) -> u64 {
    let said = std::env::var(name).ok();
    said.and_then(|s| s.parse().ok()).unwrap_or(usual)
}

/// Nothing is lost, nothing hangs on the pointer, no window is without a way
/// out, and the game never stops.
#[test]
fn a_careless_hand_breaks_nothing() {
    let (from, many) = (number("STORM_FROM", 0), number("STORM_SEEDS", 48));
    let told: Vec<_> = std::thread::scope(|s| {
        let work: Vec<_> = (0..HANDS)
            .map(|n| {
                let mine = (from + n..from + many).step_by(HANDS as usize);
                s.spawn(move || mine.filter_map(run).collect::<Vec<_>>())
            })
            .collect();
        let done = work.into_iter().map(|w| w.join().expect("caught within"));
        done.flatten().collect()
    });
    let mut kinds = BTreeMap::<String, Vec<String>>::new();
    for (kind, tale) in told {
        kinds.entry(kind).or_default().push(tale);
    }
    for (kind, tales) in &kinds {
        println!("== {kind}: {} times\n{}", tales.len(), tales[0]);
        for more in tales.iter().skip(1).take(2) {
            println!("{more}");
        }
    }
    assert!(kinds.is_empty(), "{:?}", kinds.keys());
}
