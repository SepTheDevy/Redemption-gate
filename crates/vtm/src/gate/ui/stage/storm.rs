//! A storm of random events. Whatever happens: one owner of the pointer, no
//! stuck drag, and every press ends in at most one way.
use super::*;
use crate::gate::ui::{gesture::Kind, spot::within};

/// A small generator of its own (SplitMix64), so a failure can be repeated.
struct Luck(u64);
impl Luck {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn one<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
    /// Mostly on something, sometimes anywhere, even outside.
    fn place(&mut self, s: &Stage) -> Point {
        let anywhere = self.below(5) == 0 || s.ui.spots.is_empty();
        if anywhere {
            let [w, h] = s.screen;
            let to = |n: u32, l: &mut Self| l.below(n as usize + 80) as f32 - 40.;
            return [to(w, self), to(h, self)];
        }
        let i = self.below(s.ui.spots.len());
        let [x, y, w, h] = s.ui.spots[i].rect;
        let part = |l: &mut Self| l.below(100) as f32 / 100.;
        [x + w * part(self), y + h * part(self)]
    }
}

const WINS: [Win; 6] = [
    Win::Character,
    Win::Loot,
    Win::Storage,
    Win::Map,
    Win::Party,
    Win::Examine,
];
const KEYS: [&str; 18] = [
    "Esc",
    "Esc",
    "Enter",
    "Ctrl+A",
    "T",
    "Shift+F10",
    "Up",
    "Down",
    "Left",
    "Right",
    "3",
    "x",
    "Back",
    "Space",
    "F1",
    "Home",
    "Delete",
    "Tab",
];

#[derive(Default)]
struct Ledger {
    presses: usize,
    clicks: usize,
    drags: usize,
    cancels: usize,
    /// Steps with a menu, a question, a carried thing, a moving window.
    seen: [usize; 4],
    ended: bool,
    lifted: bool,
}
impl Ledger {
    /// Books what the last event was recognised as.
    fn book(&mut self, s: &Stage, step: usize) {
        let load = s.ui.carry.as_ref().map(|c| c.load);
        let seen = [
            s.ui.menu.is_some(),
            s.ui.ask.is_some(),
            matches!(load, Some(Load::Items(_))),
            matches!(load, Some(Load::Window(_) | Load::Grip(_))),
        ];
        for (n, yes) in self.seen.iter_mut().zip(seen) {
            *n += usize::from(yes);
        }
        for t in &s.ui.said {
            let ends = match t.kind {
                Kind::Press => {
                    (self.ended, self.lifted) = (false, false);
                    self.presses += 1;
                    continue;
                }
                Kind::Lift => {
                    assert!(!self.lifted && !self.ended, "lifted twice at {step}");
                    self.lifted = true;
                    continue;
                }
                Kind::Click(_) => &mut self.clicks,
                Kind::Drop => {
                    assert!(self.lifted, "dropped without a drag at {step}");
                    &mut self.drags
                }
                Kind::Cancel => &mut self.cancels,
                _ => continue,
            };
            *ends += 1;
            assert!(!self.ended, "a press ended twice at {step}: {t:?}");
            self.ended = true;
        }
    }
}

fn check(s: &Stage, left_down: bool, step: usize) {
    let hold = s.ui.gesture.hold();
    assert_eq!(hold.is_some(), left_down, "owner of the pointer at {step}");
    if s.ui.carry.is_some() {
        assert!(s.ui.gesture.carrying(), "stuck drag at {step}");
        assert!(s.ui.menu.is_none(), "drag and menu at {step}");
    }
    if s.ui.gesture.carrying() {
        assert!(s.ui.carry.is_some(), "drag of nothing at {step}");
    }
    if let (Some(hot), Some(hold)) = (s.ui.hot, hold) {
        assert_eq!(hot.0, hold.hit.id, "another spot lights up at {step}");
    }
    if s.ui.menu.is_some() {
        assert!(s.ui.ask.is_none(), "menu behind a question at {step}");
    }
    let large = s.open().iter().filter(|w| w.large()).count();
    assert!(large <= 1, "two large windows at {step}");
    let [w, h] = s.ui.windows.area;
    for win in s.open() {
        let [x, y, a, b] = s.ui.windows.place(win);
        let inside = x >= -0.01 && y >= -0.01 && x + a <= w + 0.01 && y + b <= h + 0.01;
        assert!(inside, "{win:?} left the screen at {step}");
    }
}

fn storm(seed: u64, steps: usize) -> Ledger {
    let mut luck = Luck(seed);
    let mut s = Stage::new([1920, 1080], 1., room);
    let mut book = Ledger::default();
    let mut left = false;
    let things = |t: &Toy| -> usize {
        let counts = t.bags.iter().flat_map(|b| &b.1);
        counts.map(|b| usize::from(b.1)).sum()
    };
    let all = things(&s.toy);
    for step in 0..steps {
        s.now += [0, 0, 1, 8, 16, 40, 120, 400][luck.below(8)];
        s.mods = Mods {
            shift: luck.below(6) == 0,
            ctrl: luck.below(6) == 0,
            alt: luck.below(9) == 0,
        };
        let at = match luck.below(3) {
            0 => s.at,
            _ => luck.place(&s),
        };
        s.outs.clear();
        s.ui.said.clear();
        match luck.below(100) {
            0..=29 => s.raw(Motion::Move, at),
            30..=49 => {
                s.raw(Motion::Down(Side::Left), at);
                left = true;
            }
            50..=72 => {
                s.raw(Motion::Up(Side::Left), at);
                left = false;
            }
            73..=76 => s.raw(Motion::Down(Side::Right), at),
            77..=81 => s.raw(Motion::Up(Side::Right), at),
            82..=84 => s.raw(Motion::Wheel(luck.one(&[-1., 1., -3., 2.5])), at),
            85 => {
                s.raw(Motion::Lost, at);
                left = false;
            }
            86..=92 => {
                let mut stroke = Stroke::parse(luck.one(&KEYS)).unwrap();
                stroke.repeat = luck.below(5) == 0;
                let outs = s.ui.key(stroke, s.now, &s.toy);
                s.take(outs);
            }
            93..=95 => {
                s.toggle(luck.one(&WINS), luck.below(3) as u8);
            }
            96 => s.toy.sorted ^= true,
            97 if luck.below(4) == 0 => s.toy = Toy::new(),
            98 => {
                s.size = luck.one(&[0.8, 1., 1.3, 2.]);
                s.screen = luck.one(&[[1920, 1080], [1280, 720], [2560, 1600], [1280, 960]]);
                s.picture();
            }
            99 if luck.below(4) == 0 => {
                let then = ask::Then::Game(1);
                s.ui.question(ask::Ask::confirm("Sure", "", "", "", then));
            }
            _ => {}
        }
        book.book(&s, step);
        check(&s, left, step);
        if luck.below(3) > 0 {
            s.ui.said.clear();
            s.picture();
            book.book(&s, step);
            check(&s, left, step);
            if let Some(grid) = s.ui.picked.grid {
                let order = s.toy.order(grid);
                assert!(s.ui.picked.keys.iter().all(|k| order.contains(k)));
            }
        }
        assert_eq!(things(&s.toy), all, "things got lost at {step}");
    }
    // Let everything go: nothing may be left over.
    s.raw(Motion::Lost, [0., 0.]);
    s.picture();
    check(&s, false, steps);
    assert!(s.ui.carry.is_none());
    s.hover_at([1., 1.]);
    assert!(s.ui.hot.is_none_or(|h| {
        s.ui.spots
            .iter()
            .any(|p| p.id == h.0 && within(p.rect, [1., 1.]))
    }));
    book
}

#[test]
fn a_hundred_thousand_random_events() {
    let mut seen = [0; 4];
    let (mut clicks, mut drags, mut cancels, mut nothing) = (0, 0, 0, 0);
    for seed in 0..10 {
        let b = storm(seed, 10_000);
        nothing += b.presses - b.clicks - b.drags - b.cancels;
        clicks += b.clicks;
        drags += b.drags;
        cancels += b.cancels;
        seen.iter_mut().zip(b.seen).for_each(|(n, m)| *n += m);
    }
    println!("{clicks} clicks, {drags} drags, {cancels} cancelled, {nothing} without an end");
    println!("menu, question, things, window: {seen:?}");
    // The storm must reach every way a press can end.
    for n in [clicks, drags, cancels, nothing].into_iter().chain(seen) {
        assert!(n > 300, "{clicks} {drags} {cancels} {nothing} {seen:?}");
    }
}
