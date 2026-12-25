//! Every block at every size: inside its box, no text cut without three dots,
//! readable, and told apart in every state without its colour.
use super::{
    super::{
        check::stage::{SHAPES, Stage as Bare},
        field::Entry,
        spot::{Button as Press, Field, Grid, Key, Surface, Track},
        tip::{Cost, Row, Tip, Tone},
        window::Win,
    },
    hue::*,
    sign::Sign,
    words::{self, Said},
    *,
};
use crate::{
    gate::canvas::{EDGE, RUBY, View},
    present::UiImages,
};
use render::ui2d::soft::Picture;

fn id(n: u16) -> Id {
    Id::Button(Press::Other(n))
}
fn view(screen: [u32; 2], size: f32, text: f32) -> (Unit, View) {
    let unit = Unit::of(screen, size, None);
    let view = View {
        size: (screen[0], screen[1]),
        scale: unit.scale,
        free: unit.scale,
        text,
        pointer: [-4000., -4000.],
    };
    (unit, view)
}
/// Draws with an empty interface and returns the spots.
fn draw(
    images: &mut UiImages,
    unit: Unit,
    view: View,
    f: impl FnOnce(&mut Paint<'_, '_>),
) -> Vec<Spot> {
    let mut ui = Ui::default();
    let screen = [view.size.0, view.size.1];
    ui.frame(unit, unit.area(screen), 1000);
    let mut spots = Spots::new(unit);
    let mut c = Canvas::new(images, view);
    f(&mut Paint::new(&mut c, &mut spots, &mut ui, 1000));
    c.finish(&mut vec![], &mut vec![]);
    spots.list
}

/// A block with long and short words, and the box it must stay in.
type Block = (&'static str, [f32; 2], fn(&mut Paint<'_, '_>, Rect));
const LONG: &str = "Blessing of the forgotten cathedral of Prague";
const BLOCKS: &[Block] = &[
    ("button", [120., 36.], |p, r| {
        p.button_in(r, Button::new(id(1), LONG).key("Space"));
    }),
    ("small button", [90., 30.], |p, r| {
        let b = Button::new(id(1), "Take everything").size(Size::Small);
        p.button_in(r, b.sign(Sign::Bag).off(Some("Too heavy")));
    }),
    ("main button", [180., 44.], |p, r| {
        let b = Button::new(id(1), LONG).size(Size::Large).main();
        p.button_in(r, b.key("Enter").list());
    }),
    ("choice", [110., 30.], |p, r| {
        p.choice(r, id(1), LONG, true, None);
    }),
    ("square", [36., 36.], |p, r| {
        p.square(r, id(1), Sign::Order, false, None);
    }),
    ("round", [44., 44.], |p, r| {
        p.round(
            [r[0] + 22., r[1] + 22.],
            44.,
            id(1),
            Sign::Group,
            true,
            None,
        );
    }),
    ("tabs", [620., 48.], |p, r| {
        let tab = |n, text| Tab {
            id: id(n),
            text,
            key: "C",
            on: n == 1,
        };
        p.tabs(r, &[tab(1, "Abilities"), tab(2, LONG), tab(3, "Powers")]);
    }),
    ("row", [260., 32.], |p, r| {
        p.row(r, id(1), Traits::TIP, true, None);
        p.say(inner(r, 8.), LONG, strong(16., IVORY));
    }),
    ("fold", [260., 32.], |p, r| {
        p.fold(r, id(1), LONG, true);
    }),
    ("link", [140., 24.], |p, r| {
        p.link(r, id(1), LONG);
    }),
    ("cell", [CELL, CELL], |p, r| {
        let item = Item::new("", Tone::Relic).kind(Sign::Blade).count(1234_u32);
        p.cell(r, id(1), &item.note(Some(Note::Worn)).star(true).ware(true));
    }),
    ("ware", PRICED, |p, r| {
        p.cell(r, id(1), &Item::new("", Tone::Fine).price(123_456, false));
    }),
    ("worn", [WORN, WORN], |p, r| {
        p.cell(r, id(1), &Item::empty(Some(Sign::Helm)));
    }),
    ("slot", [48., 48.], |p, r| {
        let power = Power {
            key: "Shift 10",
            count: Some(999),
            rest: Some((2, 4)),
            plus: true,
            off: Some("Not yet"),
            ..Power::default()
        };
        p.slot(r, id(1), &power);
    }),
    ("meter", [120., 18.], |p, r| {
        let bar = Bar {
            part: 0.6,
            loss: 0.2,
            gain: 0.1,
            steps: 5,
            text: "1234 / 1234",
            ..Bar::default()
        };
        p.meter(r, &bar);
    }),
    ("weight", [200., 14.], |p, r| {
        p.weight(r, 0.7, Some(1.1), 0.9)
    }),
    ("heading", [180., 28.], |p, r| p.heading(r, LONG)),
    ("pair", [180., 24.], |p, r| p.pair(r, LONG, "+12 %", IVORY)),
    ("nothing", [220., 60.], |p, r| p.nothing(r, LONG)),
    ("field", [150., 30.], |p, r| {
        let entry = Entry::new(LONG, 60);
        p.field(r, id(1), &entry, "Search", true, Some(Sign::Search));
    }),
    ("empty field", [70., 30.], |p, r| {
        p.field(
            r,
            id(1),
            &Entry::new("", 60),
            LONG,
            false,
            Some(Sign::Search),
        );
    }),
    ("slider", [200., 24.], |p, r| {
        p.slider(r, id(1), 1., None);
    }),
    ("choose", [180., 32.], |p, r| {
        p.choose(r, [id(1), id(2)], LONG, None);
    }),
    ("setting", [200., 46.], |p, r| p.setting(r, LONG, LONG)),
    ("closed", [160., 90.], |p, r| p.closed(r, LONG)),
    ("scroll", [160., 90.], |p, r| {
        p.scroll(Track::Grid(Grid::Storage), r, 400., |p, a, _| {
            p.say([a[0], a[1], a[2], 24.], LONG, plain(16., IVORY));
        });
    }),
];

/// How far the pixels of a box may stand over: one line and its rounding.
const OVER: f32 = 1.6;
fn inside(small: Rect, big: Rect, scale: f32) -> bool {
    let by = OVER * scale;
    small[0] >= big[0] - by
        && small[1] >= big[1] - by
        && small[0] + small[2] <= big[0] + big[2] + by
        && small[1] + small[3] <= big[1] + big[3] + by
}
fn cut_well(said: &Said) -> bool {
    said.shown == said.whole || said.shown.ends_with('…') || said.shown.ends_with("...")
}

#[test]
fn every_block_stays_in_its_box_and_shortens_with_dots() {
    let mut images = Bare::bare().images;
    let mut faults = Vec::new();
    let mut cut = 0;
    for (shape, pixels) in &SHAPES[..5] {
        for size in [1., 1.25, 1.5, 2.] {
            for text in [1., 1.25] {
                let (unit, view) = view([pixels.0, pixels.1], size, text);
                for (name, [w, h], block) in BLOCKS {
                    let r = [40., 40., *w, *h];
                    let real = unit.real_rect(r);
                    let mut said = Vec::new();
                    let spots = draw(&mut images, unit, view, |p| {
                        said = words::listen(|| block(p, r));
                    });
                    let at = format!("{name} at {shape}, {size}, {text}");
                    for s in &said {
                        if !inside(s.rect, real, unit.scale) {
                            faults.push(format!("{at}: \"{}\" {:?} in {real:?}", s.shown, s.rect));
                        }
                        let slides = ["field", "scroll"].contains(name);
                        if !cut_well(s) || s.clipped && !slides {
                            faults.push(format!("{at}: \"{}\" is cut", s.shown));
                        }
                        cut += usize::from(s.shown != s.whole);
                    }
                    // Half of the gap between two slots belongs to each.
                    let room = match *name {
                        "slot" => unit.real_rect(inner(r, -2.)),
                        _ => real,
                    };
                    for s in spots.iter().filter(|s| !inside(s.rect, room, unit.scale)) {
                        faults.push(format!("{at}: spot {:?} {:?} in {real:?}", s.id, s.rect));
                    }
                }
            }
        }
    }
    faults.truncate(20);
    assert!(faults.is_empty(), "{faults:#?}");
    assert!(cut > 100, "the long words were really too long");
}

/// Tooltip, menu and questions choose their own size: their words stay in it,
/// and all of it stays on the screen.
#[test]
fn layers_hold_their_words_and_stay_on_the_screen() {
    let rows = vec![
        Row::Big("13 to 20".into(), "damage".into(), LONG.into()),
        Row::Big("1.6".into(), "m".into(), "reach".into()),
        Row::Cost(vec![Cost::Action(1), Cost::Blood(2), Cost::Move(3.5)]),
        Row::Text(LONG.repeat(3)),
        Row::Compare {
            label: LONG.into(),
            now: "13 to 20".into(),
            then: "15 to 24".into(),
            better: Some(true),
        },
        Row::Reason("Too heavy for you".into()),
        Row::Rule,
        Row::Lore(LONG.into()),
        Row::Key("Shift".into(), "compare with the worn one".into()),
        Row::Key("Right".into(), "menu".into()),
    ];
    let half = Tip {
        place: "In the iron chest, 6 m".into(),
        title: LONG.into(),
        kind: "Sword, two hands".into(),
        rows,
        foot: "4.2 kg".into(),
        price: Some(1240),
        ..Tip::default()
    };
    let tip = Tip {
        twin: Some(Box::new(half.clone())),
        ..half
    };
    let mut images = Bare::bare().images;
    for (shape, pixels) in &SHAPES[..5] {
        for size in [1., 1.5, 2.] {
            for text in [1., 1.25] {
                let screen = [pixels.0, pixels.1];
                let (unit, view) = view(screen, size, text);
                let [w, h] = unit.area(screen);
                for at in [
                    [8., 8.],
                    [w - 54., 8.],
                    [8., h - 54.],
                    [w - 54., h - 54.],
                    [w / 2., h / 2.],
                ] {
                    let (mut said, mut frame) = (Vec::new(), [0.; 4]);
                    draw(&mut images, unit, view, |p| {
                        said = words::listen(|| {
                            frame = p.tip(&tip, [at[0], at[1], 46., 46.], &[], 1.)
                        });
                    });
                    let real = unit.real_rect(frame);
                    let screen = [0., 0., pixels.0 as f32, pixels.1 as f32];
                    let name = format!("{shape}, {size}, {text}, {at:?}");
                    assert!(
                        inside(real, screen, unit.scale),
                        "{name}: {frame:?} on {w} x {h}"
                    );
                    for s in &said {
                        assert!(
                            inside(s.rect, real, unit.scale),
                            "{name}: \"{}\" {:?} in {real:?}",
                            s.shown,
                            s.rect
                        );
                        assert!(cut_well(s), "{name}: {}", s.shown);
                    }
                }
            }
        }
    }
}

fn grey(c: [f32; 3]) -> f32 {
    let line = |v: f32| (v / 255.).powf(2.2);
    0.2126 * line(c[0]) + 0.7152 * line(c[1]) + 0.0722 * line(c[2])
}
fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|bit| (c >> bit & 255) as f32)
}
/// The lightest marble that covers more than a hundredth of a panel.
const MARBLE: [f32; 3] = [42., 41., 53.];

#[test]
fn words_can_be_read_on_marble_and_never_wear_the_colour_of_a_line() {
    let mut images = Bare::bare().images;
    let (unit, view) = view([1920, 1080], 1., 1.);
    let mut seen = 0;
    for (name, [w, h], block) in BLOCKS {
        let mut said = Vec::new();
        draw(&mut images, unit, view, |p| {
            said = words::listen(|| block(p, [40., 40., *w, *h]));
        });
        for s in said.iter().filter(|s| !s.dark) {
            assert!(![EDGE, RUBY, SEA].contains(&s.color), "{name}: {}", s.shown);
            // What stands on a coloured button has the button as its ground.
            let ground = if *name == "main button" {
                [125., 18., 41.]
            } else {
                MARBLE
            };
            let got = contrast(grey(channels(s.color)), grey(ground));
            assert!(got >= 4.5, "{name}: \"{}\" {got:.1}", s.shown);
            seen += 1;
        }
    }
    assert!(seen > 20, "{seen}");
    for tone in [
        Tone::Common,
        Tone::Fine,
        Tone::Rare,
        Tone::Epic,
        Tone::Relic,
        Tone::Foe,
        Tone::Friend,
    ] {
        let got = contrast(grey(channels(tone.color())), grey(MARBLE));
        assert!(got >= 4.5, "{tone:?} {got:.1}");
    }
}

/// The picture of a block without its colours.
fn shades(images: &mut UiImages, f: &dyn Fn(&mut Paint<'_, '_>, Rect)) -> Vec<f32> {
    let (unit, view) = view([200, 120], 1.25, 1.);
    // The letters and signs come into the sheet in the first picture.
    for _ in 0..2 {
        draw(images, unit, view, |p| f(p, [30., 30., 64., 46.]));
    }
    let (frame, textures) = images.kit().0.hand_over();
    let (w, h) = frame.size();
    let mut img = Picture::filled(w, h, 0xff2a_2935);
    img.paint(frame, textures);
    let rgb = img.rgba.chunks_exact(4);
    rgb.map(|c| grey([c[0], c[1], c[2]].map(f32::from)))
        .collect()
}
/// How many pixels differ so much in brightness that everybody sees it.
fn apart(a: &[f32], b: &[f32]) -> usize {
    a.iter()
        .zip(b)
        .filter(|(a, b)| contrast(**a, **b) > 1.45)
        .count()
}
/// Something that paints itself into a box.
type Look<'a> = &'a dyn Fn(&mut Paint<'_, '_>, Rect);
fn all_apart(what: &str, states: &[(&str, Look<'_>)]) {
    let mut images = Bare::bare().images;
    let all: Vec<_> = states
        .iter()
        .map(|s| (s.0, shades(&mut images, s.1)))
        .collect();
    for (n, (a, one)) in all.iter().enumerate() {
        for (b, two) in &all[n + 1..] {
            let got = apart(one, two);
            assert!(got >= 10, "{what}: {a} and {b} differ in {got} pixels");
        }
    }
}
const HOT: Feel = Feel {
    hot: 1.,
    sunk: false,
};
const SUNK: Feel = Feel {
    hot: 1.,
    sunk: true,
};

#[test]
fn a_button_shows_its_state_without_colour() {
    let b = || Button::new(id(1), "Sell");
    let put = |b: fn(Button<'static>) -> Button<'static>| {
        move |p: &mut Paint<'_, '_>, r: Rect| {
            p.button_in([r[0], r[1], 64., 36.], b(Button::new(id(1), "Sell")));
        }
    };
    let _ = b;
    all_apart(
        "button",
        &[
            ("plain", &put(|b| b)),
            ("hot", &|p, r| p.posed(HOT, |p| put(|b| b)(p, r))),
            ("sunk", &|p, r| p.posed(SUNK, |p| put(|b| b)(p, r))),
            ("on", &put(|b| b.on(true))),
            ("off", &put(|b| b.off(Some("No")))),
            ("wait", &put(|b| b.wait(true))),
        ],
    );
}
#[test]
fn a_cell_shows_its_state_without_colour() {
    let put = |f: fn(Item<'static>) -> Item<'static>| {
        move |p: &mut Paint<'_, '_>, r: Rect| {
            p.cell(
                [r[0], r[1], CELL, CELL],
                id(1),
                &f(Item::new("sword", Tone::Common)),
            );
        }
    };
    all_apart(
        "cell",
        &[
            ("common", &put(|i| i)),
            (
                "fine",
                &put(|i| Item {
                    tone: Tone::Fine,
                    ..i
                }),
            ),
            (
                "rare",
                &put(|i| Item {
                    tone: Tone::Rare,
                    ..i
                }),
            ),
            (
                "epic",
                &put(|i| Item {
                    tone: Tone::Epic,
                    ..i
                }),
            ),
            (
                "relic",
                &put(|i| Item {
                    tone: Tone::Relic,
                    ..i
                }),
            ),
            ("hot", &|p, r| p.posed(HOT, |p| put(|i| i)(p, r))),
            ("chosen", &put(|i| i.chosen(true))),
            ("off", &put(|i| i.off(Some("No")))),
            ("new", &put(|i| i.note(Some(Note::New)))),
            ("worn", &put(|i| i.note(Some(Note::Worn)))),
            ("better", &put(|i| i.note(Some(Note::Better)))),
            ("worse", &put(|i| i.note(Some(Note::Worse)))),
            ("star", &put(|i| i.star(true))),
            ("ware", &put(|i| i.ware(true))),
            ("count", &put(|i| i.count(12_u32))),
            ("goal", &put(|i| i.shine(Shine::Goal))),
            ("now", &put(|i| i.shine(Shine::Now))),
            ("taken", &put(|i| i.shine(Shine::Taken))),
        ],
    );
}
#[test]
fn switches_slots_and_plates_show_their_state_without_colour() {
    let switch = |on: bool, off: Option<&'static str>| {
        move |p: &mut Paint<'_, '_>, r: Rect| {
            p.switch([r[0], r[1]], id(1), on, off);
        }
    };
    all_apart(
        "switch",
        &[
            ("off", &switch(false, None)),
            ("on", &switch(true, None)),
            ("closed", &switch(true, Some("No"))),
        ],
    );
    let slot = |power: Power<'static>| {
        move |p: &mut Paint<'_, '_>, r: Rect| {
            p.slot([r[0], r[1], 46., 46.], id(1), &power);
        }
    };
    let usual = Power {
        icon: "sword",
        key: "3",
        ..Power::default()
    };
    all_apart(
        "slot",
        &[
            ("free", &slot(usual)),
            (
                "action",
                &slot(Power {
                    dues: Dues::Action,
                    ..usual
                }),
            ),
            (
                "blood",
                &slot(Power {
                    dues: Dues::Blood,
                    ..usual
                }),
            ),
            (
                "will",
                &slot(Power {
                    dues: Dues::Will,
                    ..usual
                }),
            ),
            (
                "stronger",
                &slot(Power {
                    plus: true,
                    ..usual
                }),
            ),
            (
                "closed",
                &slot(Power {
                    off: Some("No"),
                    ..usual
                }),
            ),
            ("aimed", &slot(Power { on: true, ..usual })),
            (
                "rests",
                &slot(Power {
                    rest: Some((2, 4)),
                    ..usual
                }),
            ),
        ],
    );
    let word = |say: Say| {
        move |p: &mut Paint<'_, '_>, r: Rect| {
            p.word([r[0] - 20., r[1]], say, "Give", "");
        }
    };
    all_apart(
        "plate",
        &[
            ("plain", &word(Say::Plain)),
            ("yes", &word(Say::Good)),
            ("no", &word(Say::Bad)),
        ],
    );
}

#[test]
fn a_page_names_every_spot_once() {
    let mut images = Bare::bare().images;
    for page in gallery::PAGES
        .iter()
        .filter(|p| ["frame", "ask", "confirm"].contains(&p.0))
    {
        let mut ui = Ui::default();
        let spots = gallery::draw(&mut images, &mut ui, *page, [1920, 1200], 1., 1.);
        for (n, s) in spots.iter().enumerate() {
            if matches!(s.id, Id::Block(_)) {
                continue;
            }
            let twice = spots[n + 1..].iter().any(|t| (t.on, t.id) == (s.on, s.id));
            assert!(!twice, "{}: {:?} twice", page.0, s.id);
        }
    }
}
#[test]
fn a_covered_window_steps_back_and_a_neighbour_does_not() {
    let mut ui = Ui::default();
    ui.frame(Unit::default(), [1920., 1080.], 1000);
    ui.windows.show(Win::Character, 0, 1000);
    ui.windows.show(Win::Examine, 0, 1000);
    let big = ui.windows.place(Win::Character);
    ui.windows
        .put(Win::Examine, [big[0] + big[2] + 10., big[1], 380., 400.]);
    assert!(!ui.windows.covered(Win::Character));
    ui.windows
        .put(Win::Examine, [big[0] + 40., big[1] + 40., 700., 600.]);
    assert!(ui.windows.covered(Win::Character));
    assert!(!ui.windows.covered(Win::Examine));
    ui.windows.close(Win::Examine, 1200);
    assert!(
        !ui.windows.covered(Win::Character),
        "a closing one covers nothing"
    );
    let _ = (Surface::World, Key::Exact(0), Field::Search(Win::Party));
}
