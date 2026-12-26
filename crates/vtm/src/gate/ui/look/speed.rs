//! What a full screen costs: five open windows with two hundred cells, tabs,
//! buttons, meters, plates and text, in time and in requests for memory.
use super::{
    super::{
        check::{alloc::spent, ink, stage::Stage},
        spot::{Button as Press, Grid, Surface, Track},
        tip::Tone,
        window::Win,
    },
    hue::*,
    sign::Sign,
    *,
};
use crate::{
    gate::{canvas::View, party::Person},
    present::UiImages,
};
use std::time::{Duration, Instant};

const WINDOWS: [(Win, Grid); 5] = [
    (Win::Character, Grid::Bag(Person::Christof)),
    (Win::Examine, Grid::Trader),
    (Win::Tip(0), Grid::Goods),
    (Win::Loot, Grid::Found(1)),
    (Win::Storage, Grid::Storage),
];
const TONES: [Tone; 4] = [Tone::Common, Tone::Fine, Tone::Rare, Tone::Relic];
const SHORT: &str = "Worn by the watch";
const LONG: &str = "Worn by the watch of the old bridge at night, in rain and in snow";

/// The kinds of blocks on the page, to see what each of them costs.
const KINDS: [&str; 5] = ["rows", "meters", "buttons", "things", "tabs"];

/// `without` leaves out one of the [`KINDS`].
fn window(
    p: &mut Paint<'_, '_>,
    n: u16,
    (which, grid): (Win, Grid),
    text: &str,
    without: Option<usize>,
) {
    let with = |kind| without != Some(kind);
    let base = 1000 * n;
    let id = |k: u16| Id::Button(Press::Other(base + k));
    let tabs = [
        ("Bag", "I"),
        ("Sheet", "N"),
        ("Powers", "K"),
        ("Moves", "L"),
    ];
    let mut at = 0;
    let tabs = tabs.map(|(text, key)| {
        at += 1;
        Tab {
            id: id(at),
            text,
            key,
            on: at == 1,
        }
    });
    let head = Head {
        title: "Iron chest",
        sub: "6 m away",
        purse: Some(1250),
        tabs: if with(4) { &tabs } else { &[] },
        foot: Foot {
            keys: &[("Shift", "several"), ("Right", "menu")],
            right: "",
        },
        ..Head::default()
    };
    p.window(which, &head, |p, body| {
        let (above, list) = top(body, 150.);
        let [x, y, w, _] = above;
        p.heading([x, y, w, 26.], "Weapons");
        for k in 0..4 {
            let r = [x, y + 30. + 24. * k as f32, w / 2. - 8., 22.];
            if with(0) {
                p.pair(r, text, "+12", IVORY);
            }
            let bar = Bar {
                part: 0.6,
                loss: 0.1,
                text: "12 / 20",
                ..Bar::default()
            };
            if with(1) {
                p.meter([x + w / 2., r[1], w / 2. - 8., 18.], &bar);
            }
        }
        for k in 0..if with(2) { 3 } else { 0 } {
            let b = Button::new(id(20 + k), "Take all").size(Size::Small);
            p.button_in([x + 110. * f32::from(k), y + 124., 104., 26.], b);
        }
        let across = ((list[2] - CELL) / PITCH).max(0.) as u16 + 1;
        let full = f32::from(40_u16.div_ceil(across)) * PITCH;
        p.scroll(Track::Grid(grid), list, full, |p, [x, y, ..], _| {
            for k in 0..if with(3) { 40 } else { 0 } {
                let (col, row) = (f32::from(k % across), f32::from(k / across));
                let item = Item::new("swordBroadIcon", TONES[usize::from(k % 4)])
                    .count(u32::from(k))
                    .star(k % 7 == 0)
                    .note((k % 5 == 0).then_some(Note::Worn))
                    .chosen(k % 11 == 0);
                p.cell(
                    [x + col * PITCH, y + row * PITCH, CELL, CELL],
                    Id::Cell(grid, k),
                    &item,
                );
            }
        });
        p.square(
            [x + w - 36., y + 118., 32., 32.],
            id(40),
            Sign::Order,
            true,
            None,
        );
    });
}

/// One picture of `size` pixels, as the game makes it anew every time.
struct Page {
    images: UiImages,
    ui: Ui,
    unit: Unit,
    spots: Spots,
    view: View,
    without: Option<usize>,
}
impl Page {
    fn new(screen: [u32; 2]) -> Self {
        let unit = Unit::of(screen, 1., None);
        let mut ui = Ui::default();
        ui.frame(unit, unit.area(screen), 1000);
        let [w, h] = unit.area(screen);
        for (n, (which, _)) in (0_u8..).zip(WINDOWS) {
            ui.windows.show(which, 0, 1000);
            let x = f32::from(n) * (w - 700.) / 4.;
            ui.windows.put(which, [x, 0., 700., h - 60.]);
        }
        let view = View {
            size: (screen[0], screen[1]),
            scale: unit.scale,
            free: unit.scale,
            text: 1.,
            pointer: [600., 500.],
        };
        Self {
            images: Stage::bare().images,
            ui,
            unit,
            spots: Spots::new(unit),
            view,
            without: None,
        }
    }
    /// Draws and returns the time from the first block to the last, and how
    /// often it asked for memory. The record of the tests is not part of it.
    fn draw(&mut self, text: &str) -> (Duration, u64) {
        let area = self.ui.windows.area;
        self.ui.frame(self.unit, area, 10_000);
        self.spots.list.clear();
        let mut c = Canvas::new(&mut self.images, self.view);
        ink::deaf(true);
        let start = Instant::now();
        let (asked, _) = spent(|| {
            let mut p = Paint::new(&mut c, &mut self.spots, &mut self.ui, 10_000);
            p.spots.on(Surface::World);
            for (n, one) in (0..).zip(WINDOWS) {
                window(&mut p, n, one, text, self.without);
            }
        });
        let took = start.elapsed();
        ink::deaf(false);
        c.finish(&mut vec![], &mut vec![]);
        (took, asked)
    }
}

/// Letters cost nothing: a text three times as long asks for no more memory,
/// but for the one short copy of each of the 40 lines that have no room for it.
#[test]
fn a_full_screen_asks_for_little_memory() {
    let mut page = Page::new([2560, 1600]);
    for _ in 0..3 {
        page.draw(LONG);
        page.draw(SHORT);
    }
    let long = page.draw(LONG).1;
    let short = page.draw(SHORT).1;
    let cells = page.spots.list.iter();
    let cells = cells.filter(|s| matches!(s.id, Id::Cell(..))).count();
    eprintln!("{cells} cells: {long} long, {short} short");
    assert!(cells >= 200, "{cells}");
    assert!(long <= short + 40, "{long} {short}");
    assert!(short <= 100, "{short}");
}

/// `VOPT=2`, on a quiet computer. The best of many runs is the cost of the
/// work, the middle one what play sees under load.
#[test]
#[ignore = "Only an optimised build on a quiet computer says something"]
fn a_full_screen_is_listed_in_little_time() {
    let mut bests = vec![];
    for screen in [[2560, 1600], [1280, 720]] {
        let mut page = Page::new(screen);
        let times = |page: &mut Page| {
            let mut all: Vec<_> = (0..400).map(|_| page.draw(SHORT).0).collect();
            all.sort();
            (all[0], all[200])
        };
        let (best, middle) = times(&mut page);
        let spots = page.spots.list.len();
        eprintln!("{screen:?}: best {best:?}, middle {middle:?}, {spots} spots");
        for (kind, name) in KINDS.iter().enumerate() {
            page.without = Some(kind);
            let less = best.saturating_sub(times(&mut page).0);
            eprintln!("  {name}: {less:?}");
        }
        bests.push(best);
    }
    assert!(
        bests.iter().all(|b| *b < Duration::from_micros(600)),
        "{bests:?}"
    );
}

#[test]
#[ignore = "temporary"]
fn costs_of_single_calls() {
    let mut page = Page::new([2560, 1600]);
    for _ in 0..3 {
        page.draw(SHORT);
    }
    let area = page.ui.windows.area;
    page.ui.frame(page.unit, area, 10_000);
    page.spots.list.clear();
    let mut c = Canvas::new(&mut page.images, page.view);
    ink::deaf(true);
    for (n, one) in (0..).zip(WINDOWS) {
        let mut p = Paint::new(&mut c, &mut page.spots, &mut page.ui, 10_000);
        window(&mut p, n, one, SHORT, None);
    }
    eprintln!("quads {}", c.frame().corners().len() / 4);
    let mut p = Paint::new(&mut c, &mut page.spots, &mut page.ui, 10_000);
    let r = [300., 300., CELL, CELL];
    let item = Item::new("swordBroadIcon", TONES[1]);
    let mut time = |name: &str, f: &mut dyn FnMut(&mut Paint, u16)| {
        let mut all: Vec<_> = (0..300)
            .map(|_| {
                let start = Instant::now();
                for k in 0..100 {
                    f(&mut p, k);
                }
                start.elapsed().as_nanos() / 100
            })
            .collect();
        all.sort();
        let quads = p.c.frame().corners().len();
        f(&mut p, 1);
        let quads = (p.c.frame().corners().len() - quads) / 4;
        eprintln!("{name}: {} ns, {quads} quads", all[0]);
        p.c.frame().begin((2560, 1600));
        p.spots.list.clear();
    };
    time("nothing", &mut |_, _| {});
    time("fill", &mut |p, _| p.fill(r, IVORY));
    time("border", &mut |p, _| p.border(r, IVORY));
    time("hollow", &mut |p, _| {
        p.thing(r, &Item::empty(None), Feel::default())
    });
    time("icon", &mut |p, _| p.c.icon("swordBroadIcon", r, 1.));
    time("sign", &mut |p, _| p.c.sign(Sign::Star, r, IVORY));
    time("wide 23", &mut |p, _| {
        p.wide("23", strong(15., IVORY));
    });
    time("say 23", &mut |p, _| {
        p.say(r, "23", strong(15., IVORY));
    });
    time("say 23 dark", &mut |p, _| {
        p.say(r, "23", strong(15., IVORY).right().dark());
    });
    time("say Attribute", &mut |p, _| {
        p.say([300., 300., 200., 20.], "Attribute", strong(15., IVORY));
    });
    time("spot", &mut |p, k| {
        p.put(r, Id::Cell(Grid::Storage, k), Traits::TIP);
    });
    time("feel", &mut |p, k| {
        std::hint::black_box(p.feel(Id::Cell(Grid::Storage, k)));
    });
    time("plain thing", &mut |p, _| {
        p.thing(r, &item, Feel::default())
    });
    let fine = Item::new("swordBroadIcon", TONES[2]);
    time("fine thing", &mut |p, _| p.thing(r, &fine, Feel::default()));
    time("worn", &mut |p, _| {
        p.thing(r, &item.note(Some(Note::Worn)), Feel::default())
    });
    time("chosen", &mut |p, _| {
        p.thing(r, &item.chosen(true), Feel::default())
    });
    ink::deaf(false);
    c.finish(&mut vec![], &mut vec![]);
}
