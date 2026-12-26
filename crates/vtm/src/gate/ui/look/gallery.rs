//! One page with every block in every state, painted without a graphics card.
//! The pictures show the installed game, so they never lie in the source tree.
use super::{
    super::{
        ask::{Ask, Then},
        field::Entry,
        flow::Verb,
        menu::{Does, Line, Menu},
        spot::{Button as Id_, Field, Grid, Key, Surface, Track},
        stage::Toy,
        tip::{Cost, Row, Tip, Tone},
        window::Win,
    },
    hue::*,
    sign::Sign,
    *,
};
use crate::{
    data::GameData,
    gate::{Kind, canvas::View, inventory::Item as Thing, party::Person},
    present::UiImages,
};
use render::ui2d::soft::Picture;

const HOT: Feel = Feel {
    hot: 1.,
    sunk: false,
};
const SUNK: Feel = Feel {
    hot: 1.,
    sunk: true,
};
fn id(n: u16) -> Id {
    Id::Button(Id_::Other(n))
}
fn icon(thing: Thing) -> &'static str {
    thing.icon()
}
/// A page: the state it needs and what it draws.
pub type Page = (
    &'static str,
    fn(&mut Ui, Ms),
    fn(&mut Paint<'_, '_>, [f32; 2]),
);
pub const PAGES: [Page; 7] = [
    ("frame", open_frame, frame),
    ("states", |_, _| {}, states),
    ("words", |_, _| {}, words),
    ("layers", |_, _| {}, layers),
    ("ask", open_ask, ask),
    ("confirm", open_confirm, ask),
    ("example", open_example, example),
];

fn tabs<'t>(on: usize) -> [Tab<'t>; 4] {
    let tab = |i: u8, text, key| Tab {
        id: Id::Page(Win::Character, i),
        text,
        key,
        on: usize::from(i) == on,
    };
    [
        tab(0, "Bag", "I"),
        tab(1, "Character", "N"),
        tab(2, "Powers", "K"),
        tab(3, "Moves", "L"),
    ]
}
fn open_frame(ui: &mut Ui, now: Ms) {
    ui.windows.show(Win::Loot, 0, now);
    ui.windows.show(Win::Character, 0, now);
    ui.windows.raise(Win::Character);
    let [w, h] = ui.windows.area;
    let high = (h - 80.).min(760.);
    let wide = 1050.;
    ui.windows
        .put(Win::Character, [(w - wide - 470.) / 2., 40., wide, high]);
    ui.windows
        .put(Win::Loot, [(w + wide - 470.) / 2. + 20., 40., 440., 360.]);
}

/// The sheet of all parts from the design pictures.
fn frame(p: &mut Paint<'_, '_>, _: [f32; 2]) {
    let foot = Foot {
        keys: &[("Esc", "Close"), ("Right-click", "Menu")],
        right: "3 selected, 1.6 kg",
    };
    let head = Head {
        title: "Loot",
        sub: "Guard 1",
        foot,
        ..Head::default()
    };
    p.window(Win::Loot, &head, |p, [x, y, w, _]| {
        for i in 0..14u16 {
            let r = [
                x + PITCH * f32::from(i % 7),
                y + PITCH * f32::from(i / 7),
                CELL,
                CELL,
            ];
            let item = if i < 9 {
                Item::new(icon(Thing::ALL[usize::from(i) * 3]), Tone::Common)
            } else {
                Item::empty(None)
            };
            p.cell(r, Id::Cell(Grid::Found(7), i), &item);
        }
        p.meter(
            [x, y + 112., w, 22.],
            &Bar {
                part: 0.5,
                pour: Pour::Friend,
                text: "7 / 14",
                ..Bar::default()
            },
        );
    });
    let all = tabs(0);
    let head = Head {
        title: "Window",
        sub: "Small line beside the title",
        purse: Some(85),
        money: "silver",
        tally: None,
        tabs: &all,
        side: 190.,
        foot,
        thin: false,
    };
    p.window(Win::Character, &head, |p, body| {
        let side = beside_tabs(body, 190.);
        for (i, (who, on)) in [
            (portrait(Person::Christof), true),
            (portrait(Person::Wilhem), false),
            (portrait(Person::Serena), false),
            (portrait(Person::Erik), false),
        ]
        .into_iter()
        .enumerate()
        {
            let at = [side[0] + 22. + 44. * i as f32, side[1] + side[3] / 2.];
            p.face(
                at,
                38.,
                Id::Face(super::super::stage::PARTY[i]),
                who,
                on,
                None,
            );
        }
        cells(p, [body[0], body[1], body[2]]);
        let half = (body[2] - 32.) / 2.;
        left(p, [body[0], body[1] + 236., half]);
        right(p, [body[0] + half + 32., body[1] + 236., half]);
    });
}
fn portrait(who: Person) -> crate::gate::portrait::Face {
    if who == Person::Christof {
        Kind::Christof.into()
    } else {
        crate::gate::portrait::Face::Companion(who)
    }
}
fn cells(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3]) {
    use Tone as T;
    p.heading([x, y, w, 24.], "Cells");
    let new = |t: Thing, tone, kind| Item::new(t.icon(), tone).kind(kind);
    let list: [(&str, Option<Feel>, Item); 16] = [
        ("Empty", None, Item::empty(None)),
        ("Common", None, new(Thing::Sword, T::Common, Sign::Blade)),
        (
            "New",
            None,
            new(Thing::Blessed, T::Relic, Sign::Blade).note(Some(Note::New)),
        ),
        (
            "Stack",
            None,
            new(Thing::Arrow, T::Common, Sign::Blade).count(12u32),
        ),
        (
            "Selected",
            None,
            new(Thing::Holy, T::Rare, Sign::Flask)
                .count(2u32)
                .chosen(true),
        ),
        (
            "Hovered",
            Some(HOT),
            new(Thing::Cloth, T::Fine, Sign::Shield),
        ),
        (
            "Worn",
            None,
            new(Thing::Mail, T::Common, Sign::Shield).note(Some(Note::Worn)),
        ),
        (
            "Better",
            None,
            new(Thing::Quilted, T::Fine, Sign::Shield).note(Some(Note::Better)),
        ),
        (
            "Worse",
            None,
            new(Thing::Helm, T::Fine, Sign::Shield).note(Some(Note::Worse)),
        ),
        (
            "Ware",
            None,
            new(Thing::Kestrel, T::Epic, Sign::Shield).ware(true),
        ),
        (
            "Favourite",
            None,
            new(Thing::Raven, T::Epic, Sign::Gem).star(true),
        ),
        (
            "Not here",
            None,
            new(Thing::Brigandine, T::Fine, Sign::Shield)
                .off(Some("Too heavy"))
                .note(Some(Note::Lock)),
        ),
        (
            "Dragged",
            None,
            new(Thing::Elixir, T::Common, Sign::Flask).shine(Shine::Taken),
        ),
        (
            "Drop here",
            None,
            new(Thing::Gloves, T::Common, Sign::Shield).shine(Shine::Now),
        ),
        (
            "Price",
            None,
            new(Thing::Jerkin, T::Fine, Sign::Shield).price(28, true),
        ),
        (
            "Too dear",
            None,
            new(Thing::Spear, T::Common, Sign::Blade).price(120, false),
        ),
    ];
    let pitch = w / 8.;
    for (i, (name, feel, item)) in list.iter().enumerate() {
        let (col, row) = ((i % 8) as f32, (i / 8) as f32);
        let (cx, cy) = (x + pitch * (col + 0.5), y + 34. + 96. * row);
        let high = if item.price.is_some() {
            PRICED[1]
        } else {
            CELL
        };
        let r = [cx - CELL / 2., cy, CELL, high];
        let draw = |p: &mut Paint<'_, '_>| {
            p.cell(r, Id::Cell(Grid::Storage, i as u16), item);
        };
        match feel {
            Some(f) => p.posed(*f, draw),
            None => p.within(Scope::default(), draw),
        }
        p.say(
            [cx - pitch / 2., cy + high + 6., pitch, 20.],
            name,
            strong(16., LABEL).center(),
        );
    }
}
fn left(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3]) {
    p.heading([x, y, w, 24.], "Buttons");
    let row = y + 32.;
    let mut at = p.button([x, row], Button::new(id(1), "Plain")) + 10.;
    at = p.posed(HOT, |p| p.button([at, row], Button::new(id(2), "Hovered"))) + 10.;
    at = p.button([at, row], Button::new(id(3), "Main").key("Space").main()) + 10.;
    p.button([at, row], Button::new(id(4), "Off").off(Some("Not now")));
    let sort = Button::new(id(5), "Kind").sign(Sign::Order).list();
    let start = p.button_left_of([x + w, row + 52.], sort);
    p.search(
        [x, row + 52., start - x - 8., 36.],
        Win::Character,
        "Search",
    );
    let mut at = x;
    for (i, (text, sign)) in [
        ("All", None),
        ("", Some(Sign::Blade)),
        ("", Some(Sign::Shield)),
        ("", Some(Sign::Flask)),
        ("", Some(Sign::Scroll)),
        ("", Some(Sign::Gem)),
    ]
    .into_iter()
    .enumerate()
    {
        let r = [at, row + 97., 46., 34.];
        let one = Id::Button(Id_::Filter(Grid::Bag(Person::Christof), i as u8));
        match sign {
            Some(sign) => p.square(r, one, sign, i == 2, None),
            None => p.choice(r, one, text, false, None),
        };
        at += 50.;
    }
    let load = [x, row + 146., w, 22.];
    p.say(load, "Weight", plain(16., LABEL));
    let parts = [
        ("26.4", strong(16., IVORY).right()),
        (" of 30 kg", strong(16., LABEL)),
    ];
    p.mixed(load, &parts);
    p.weight([x, row + 171., w, 14.], 26.4 / 60., Some(29. / 60.), 0.5);
    let mut at = x;
    for (i, (sign, text, say)) in [
        (Sign::Coin, "Ware", Say::Plain),
        (Sign::Rise, "+2 dice", Say::Good),
        (Sign::Fall, "Slowed", Say::Bad),
    ]
    .into_iter()
    .enumerate()
    {
        at = p.chip([at, row + 200.], Some(id(40 + i as u16)), sign, text, say) + 8.;
    }
    p.cap(at + 8., row + 212., "Ctrl");
}
fn right(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3]) {
    p.heading([x, y, w, 24.], "Bars and rows");
    let bars = [
        (
            "Health",
            Bar {
                part: 11. / 14.,
                pour: Pour::Health,
                text: "11 / 14",
                ..Bar::default()
            },
        ),
        (
            "Blood",
            Bar {
                part: 9. / 14.,
                steps: 14,
                pour: Pour::Blood,
                text: "9 / 14",
                ..Bar::default()
            },
        ),
        (
            "Willpower",
            Bar {
                part: 5. / 6.,
                steps: 6,
                pour: Pour::Will,
                text: "5 / 6",
                ..Bar::default()
            },
        ),
    ];
    for (i, (name, bar)) in bars.iter().enumerate() {
        let top = y + 32. + 29. * i as f32;
        p.say([x, top, 84., 22.], name, strong(16., LABEL));
        p.meter([x + 84., top, w - 84., 22.], bar);
    }
    let row = y + 122.;
    p.say([x, row, 200., 22.], "Strength", plain(16., LABEL));
    p.dots(
        [x + w - 78., row + 5.],
        12.,
        Points {
            have: 3,
            most: 5,
            ..Points::default()
        },
    );
    p.pair([x, row + 24., w, 22.], "Soak", "5 dice", IVORY);
    let r = p.fold([x, row + 56., w, 32.], id(20), "Guard 1", true);
    p.say(r, "5 things   2 m", strong(15., LABEL).right());
    let r = p.posed(HOT, |p| {
        p.fold([x, row + 92., w, 32.], id(21), "Guard 2", false)
    });
    p.say(r, "5 things   4 m", strong(15., LABEL).right());
}

/// Every block at rest, touched, pressed, chosen and not possible.
fn states(p: &mut Paint<'_, '_>, [w, h]: [f32; 2]) {
    p.slab([0., 0., w, h], Edge::default());
    let looks = [
        ("At rest", None),
        ("Pointer", Some(HOT)),
        ("Pressed", Some(SUNK)),
    ];
    let mut n = 100;
    let mut next = || {
        n += 1;
        id(n)
    };
    for (c, (name, feel)) in looks.into_iter().enumerate() {
        let x = 24. + 400. * c as f32;
        p.heading([x, 14., 380., 24.], name);
        let ids: Vec<Id> = (0..24).map(|_| next()).collect();
        let draw = |p: &mut Paint<'_, '_>| {
            let mut y = 48.;
            for (i, size) in [Size::Small, Size::Middle, Size::Large]
                .into_iter()
                .enumerate()
            {
                let b = |k: usize, text| Button::new(ids[i * 4 + k], text).size(size);
                let at = p.button([x, y], b(0, "Take")) + 8.;
                let at = p.button([at, y], b(1, "Take").on(true)) + 8.;
                let at = p.button([at, y], b(2, "Take").off(Some("No"))) + 8.;
                let last = b(3, "Take").sign(Sign::Hand);
                let key = if size == Size::Large { "" } else { "R" };
                p.button([at, y], last.key(key));
                y += size.high() + 10.;
            }
            for (k, (on, off)) in [(false, None), (true, None), (false, Some("No"))]
                .into_iter()
                .enumerate()
            {
                let a = x + 56. * k as f32;
                p.square([a, y, 46., 34.], ids[12 + k], Sign::Blade, on, off);
                p.switch([a, y + 50.], ids[15 + k], on, off);
                p.round([a + 190., y + 20.], 34., ids[18 + k], Sign::Lock, on, off);
            }
            p.cross([x + 200., y + 44., 32., 32.], ids[21]);
            y += 88.;
            p.slider([x, y, 200., 30.], ids[22], 0.4, None);
            p.choose(
                [x, y + 36., 240., 36.],
                [ids[23], id(99)],
                "150 percent",
                None,
            );
            y += 84.;
            p.small_tabs(
                [x, y],
                &[
                    Tab {
                        id: ids[0],
                        text: "All",
                        key: "",
                        on: true,
                    },
                    Tab {
                        id: ids[1],
                        text: "Moves",
                        key: "",
                        on: false,
                    },
                    Tab {
                        id: ids[2],
                        text: "Items",
                        key: "",
                        on: false,
                    },
                ],
            );
        };
        match feel {
            Some(f) => p.posed(f, draw),
            None => p.within(Scope::default(), draw),
        }
    }
    let y = 440.;
    p.heading([24., y, 970., 24.], "Hotbar");
    p.tray([24., y + 36., 900., 120.], true);
    let bar = |icon, key, dues| Power {
        icon,
        key,
        dues,
        ..Power::default()
    };
    let cells = [
        (None, bar("swordBroadIcon", "1", Dues::Action)),
        (Some(HOT), bar("CelerityIcon", "2", Dues::Blood)),
        (Some(SUNK), bar("PotenceIcon", "3", Dues::Will)),
        (
            None,
            Power {
                count: Some(12),
                ..bar("compositeBowIcon", "4", Dues::Action)
            },
        ),
        (
            None,
            Power {
                plus: true,
                ..bar("TrueSightIcon", "5", Dues::Free)
            },
        ),
        (
            None,
            Power {
                off: Some("Not enough blood"),
                ..bar("BloodStrengthIcon", "6", Dues::Blood)
            },
        ),
        (
            None,
            Power {
                on: true,
                ..bar("beckoningIcon", "7", Dues::Blood)
            },
        ),
        (
            None,
            Power {
                rest: Some((2, 3)),
                ..bar("bondsIcon", "8", Dues::Blood)
            },
        ),
        (
            None,
            Power {
                shine: Shine::Goal,
                ..bar("", "9", Dues::Free)
            },
        ),
        (
            None,
            Power {
                shine: Shine::Now,
                ..bar("", "0", Dues::Free)
            },
        ),
        (
            None,
            Power {
                shine: Shine::Taken,
                ..bar("bloodRageIcon", "-", Dues::Free)
            },
        ),
        (None, bar("", "=", Dues::Free)),
    ];
    for (i, (feel, cell)) in cells.iter().enumerate() {
        let r = [36. + 54. * i as f32, y + 46., 50., 50.];
        let one = Id::Bar(i as u8);
        match feel {
            Some(f) => p.posed(*f, |p| p.slot(r, one, cell)),
            None => p.slot(r, one, cell),
        };
    }
    p.divider([690., y + 42., 12., 108.], Id::Divider(0), true);
    p.round([740., y + 60.], 34., id(90), Sign::Unlock, true, None);
    p.round([740., y + 98.], 27., id(91), Sign::Plus, false, None);
    p.round(
        [740., y + 131.],
        27.,
        id(92),
        Sign::Minus,
        false,
        Some("No"),
    );
    p.costs(
        [950., y + 60.],
        26.,
        &[
            Cost::Action(1),
            Cost::Blood(2),
            Cost::Will(1),
            Cost::Arrows(3),
        ],
        true,
    );
    let y = 620.;
    p.heading([24., y, 970., 24.], "Meters");
    let pours = [
        Pour::Health,
        Pour::Friend,
        Pour::Blood,
        Pour::Will,
        Pour::Silver,
    ];
    for (i, pour) in pours.into_iter().enumerate() {
        let r = [24., y + 36. + 30. * i as f32, 260., 22.];
        p.meter(
            r,
            &Bar {
                part: 0.6,
                loss: if i == 0 { 0.2 } else { 0. },
                gain: if i == 1 { 0.2 } else { 0. },
                was: if i == 2 { 0.75 } else { 0. },
                steps: if i == 3 { 10 } else { 0 },
                pour,
                text: "6 / 10",
            },
        );
    }
    p.tube([310., y + 36., 14., 100.], 0.6, 0.2);
    p.tube([334., y + 36., 14., 100.], 0.1, 0.);
    let points = Points {
        have: 4,
        more: 1,
        spend: 2,
        most: 8,
    };
    p.stones([370., y + 40.], 18., points);
    p.actions([370., y + 70.], 20., points);
    p.dots([370., y + 104.], 12., points);
    p.ring([596., y + 112.], 40., 8., 0.7, IVORY);
    p.costs(
        [680., y + 40.],
        26.,
        &[
            Cost::Action(1),
            Cost::Move(7.),
            Cost::Blood(2),
            Cost::Will(1),
            Cost::Arrows(3),
        ],
        false,
    );
    signs(p, [1240., 14., w - 1264., h]);
}
fn signs(p: &mut Paint<'_, '_>, [x, y, w, _]: Rect) {
    p.heading([x, y, w, 24.], "Signs at 16, 24 and 40");
    let across = 20;
    for (i, sign) in Sign::LIST.iter().enumerate() {
        let (c, r) = ((i % across) as f32, (i / across) as f32);
        p.c.sign(*sign, [x + 28. * c, y + 40. + 28. * r, 16., 16.], IVORY);
        let r = r + 0.;
        p.c.sign(*sign, [x + 38. * c, y + 200. + 34. * r, 24., 24.], SILVER);
    }
    for (i, sign) in Sign::LIST.iter().take(36).enumerate() {
        let (c, r) = ((i % 12) as f32, 46. * (i / 12) as f32);
        p.c.sign(*sign, [x + 46. * c, y + 400. + r, 40., 40.], IVORY);
    }
}

/// Texts, fields, lists, plates and questions of a window.
fn words(p: &mut Paint<'_, '_>, [w, h]: [f32; 2]) {
    p.sheet([0., 0., w, h]);
    let x = 30.;
    p.say([x, 16., 400., 40.], "Redemption", title(34., IVORY));
    p.say(
        [x + 260., 16., 400., 40.],
        "The dead of Prague",
        title(24., SILVER),
    );
    p.say(
        [x, 60., 600., 24.],
        "Plain words 0123456789 at sixteen",
        plain(16., IVORY),
    );
    p.say(
        [x, 84., 600., 24.],
        "Strong words 0123456789 at sixteen",
        strong(16., IVORY),
    );
    p.say(
        [x, 108., 600., 24.],
        "Leaning words for what was told",
        lean(16., DIM),
    );
    let lore = "A long story that needs more than one line, told by the old smith of the \
                quarter on a night when nobody dared to walk the streets, and then it goes on.";
    p.lines([x, 140., 300.], lore, 3, plain(16., LABEL));
    p.say([x, 214., 160., 24.], lore, plain(16., SILVER));
    p.rule(x, 250., 420.);
    p.nothing([x, 260., 420., 90.], "Nothing here yet.");
    p.pair([x, 360., 420., 22.], "Damage", "6 dice", MINT);
    p.pair([x, 384., 420., 22.], "Range", "12 m", IVORY);
    p.link([x, 410., 420., 24.], id(1), "Show the whole record");
    let entry = Entry::new("silver", 40);
    p.field(
        [x, 450., 240., 36.],
        Id::Field(Field::Question),
        &entry,
        "",
        true,
        None,
    );
    p.field(
        [x, 494., 240., 36.],
        id(3),
        &Entry::new("", 40),
        "Name of the save",
        false,
        Some(Sign::Quill),
    );
    p.setting(
        [x, 546., 420., 60.],
        "Tooltip delay",
        "How long the pointer rests before a tooltip opens.",
    );
    p.focus([x, 620., 200., 40.]);
    p.say(
        [x, 620., 200., 40.],
        "Chosen by keys",
        plain(16., IVORY).center(),
    );

    let x = 500.;
    p.heading([x, 16., 380., 24.], "A list that scrolls");
    let track = Track::List(super::super::spot::List::Quests);
    p.scroll(
        track,
        [x, 46., 380., 260.],
        30. * 34.,
        |p, [x, y, w, _], [from, to]| {
            for i in 0..30u32 {
                let r = [x, y + 34. * i as f32, w, 32.];
                if r[1] + r[3] < from + y || r[1] > to + y {
                    continue;
                }
                p.row(
                    r,
                    Id::Row(super::super::spot::List::Quests, i),
                    Traits::TIP,
                    i == 2,
                    (i == 4).then_some("Later"),
                );
                p.say(
                    inner(r, 6.),
                    "An errand for the archbishop of Prague",
                    plain(16., IVORY),
                );
            }
        },
    );
    p.word([x, 330.], Say::Good, "Give to Serena", "");
    p.word([x + 200., 330.], Say::Bad, "Too far away", "");
    p.word(
        [x, 380.],
        Say::Plain,
        "Move here",
        "5 m, 2 of them through the gate",
    );
    p.name_plate(
        [x + 130., 520.],
        &Named {
            name: "Teutonic knight",
            tone: Tone::Foe,
            health: Some(0.6),
            loss: 0.2,
            under: "62% hit",
        },
        1.,
    );
    p.name_plate(
        [x + 300., 520.],
        &Named {
            name: "Serena",
            tone: Tone::Friend,
            health: Some(0.9),
            loss: 0.,
            under: "",
        },
        1.,
    );
    p.float([x + 100., 580.], "-6", title(34., RED), 1.);
    p.float([x + 200., 580.], "Parried", strong(20., IVORY), 1.);
    let x = 910.;
    p.heading([x, 16., 640., 24.], "Worn places");
    let shapes = [
        Sign::Helm,
        Sign::Coat,
        Sign::Glove,
        Sign::Boot,
        Sign::Ring,
        Sign::Neck,
    ];
    for (i, shape) in shapes.into_iter().enumerate() {
        let r = [x + 74. * i as f32, 50., WORN, WORN];
        p.cell(r, id(60 + i as u16), &Item::empty(Some(shape)));
        let tones = [
            Tone::Common,
            Tone::Fine,
            Tone::Rare,
            Tone::Epic,
            Tone::Relic,
            Tone::Plain,
        ];
        let things = [
            Thing::Helm,
            Thing::Mail,
            Thing::Gloves,
            Thing::Boots,
            Thing::Raven,
            Thing::Amulet,
        ];
        let r = [x + 74. * i as f32, 124., WORN, WORN];
        p.cell(r, id(70 + i as u16), &Item::new(things[i].icon(), tones[i]));
        let shines = [
            Shine::Goal,
            Shine::Now,
            Shine::Taken,
            Shine::Dim,
            Shine::None,
            Shine::None,
        ];
        let r = [x + 74. * i as f32, 198., WORN, WORN];
        p.cell(
            r,
            id(80 + i as u16),
            &Item::new(things[i].icon(), tones[i]).shine(shines[i]),
        );
    }
    p.panel([x, 300., 300., 120.]);
    p.say(
        [x + 16., 310., 260., 24.],
        "A quiet box",
        strong(16., IVORY),
    );
    p.well([x + 320., 300., 300., 120.]);
    p.say(
        [x + 336., 310., 260., 24.],
        "A sunken box",
        strong(16., IVORY),
    );
    let tip = Tip {
        icon: Some(Thing::Mail.icon()),
        title: "Chain mail".into(),
        tone: Tone::Fine,
        kind: "Fine body armour".into(),
        rows: vec![Row::Big("4".into(), "dice".into(), "Soak".into())],
        ..Tip::default()
    };
    p.tip_body([x, 440., 300.], &tip);
}

fn sword() -> Tip {
    let row = |label: &str, now: &str, then: &str, better| Row::Compare {
        label: label.into(),
        now: now.into(),
        then: then.into(),
        better,
    };
    let twin = Tip {
        icon: Some(Thing::Sword.icon()),
        title: "Broadsword".into(),
        tone: Tone::Common,
        kind: "Common weapon, one hand".into(),
        rows: vec![
            Row::Big("5".into(), String::new(), "dice to hit".into()),
            Row::Big("8".into(), String::new(), "lethal".into()),
            Row::Text("Straight and double-edged.".into()),
        ],
        ..Tip::default()
    };
    Tip {
        icon: Some(Thing::Blessed.icon()),
        title: "Blessed sword".into(),
        tone: Tone::Relic,
        kind: "Relic weapon, one hand".into(),
        rows: vec![
            Row::Big("7".into(), String::new(), "dice to hit".into()),
            Row::Big("9".into(), String::new(), "aggravated".into()),
            Row::Cost(vec![Cost::Action(1), Cost::Blood(1)]),
            Row::Rule,
            row("Damage", "5", "7", Some(true)),
            row("Parry", "3", "2", Some(false)),
            row("Weight", "2.0 kg", "2.0 kg", None),
            Row::Text(
                "Every hit burns the dead. A second hit in the same turn costs one blood less."
                    .into(),
            ),
            Row::Reason("Needs Strength 4".into()),
            Row::Lore("Blessed by a bishop who had doubts.".into()),
            Row::Rule,
            Row::Key("E".into(), "Wear".into()),
            Row::Key("T".into(), "Pin this".into()),
        ],
        place: "In the iron chest, 6 m".into(),
        foot: "2.0 kg".into(),
        price: Some(85),
        twin: Some(Box::new(twin)),
    }
}
fn open_ask(ui: &mut Ui, _: Ms) {
    let ask = Ask::split("How many arrows?", 12, Then::Items(Verb::Split));
    ui.question(ask.about("12 in Christof's bag", Some(Thing::Arrow.icon())));
}
fn open_confirm(ui: &mut Ui, _: Ms) {
    let ask = Ask::confirm(
        "Load this save?",
        "You will lose what happened since 14:05.",
        "Load",
        "Cancel",
        Then::Game(1),
    );
    ui.question(ask.about("Before the tower, Vysehrad, yesterday 22:47", None));
}
/// What lies above everything: tooltip with twin, menu, question.
fn layers(p: &mut Paint<'_, '_>, area: [f32; 2]) {
    p.tip(&sword(), [40., 60., 46., 46.], &[], 1.);
    let item = |verb| Does::Order(super::super::flow::Order::Items(verb));
    let give = [
        ("26.1 of 40 kg", 1),
        ("6.2 of 20 kg", 2),
        ("20.5 of 40 kg", 3),
    ]
    .map(|(kg, n)| {
        let who = super::super::stage::PARTY[n];
        let mut line = Line::new(who.name(), item(Verb::Give(who))).note(kg);
        line.who = Some(who);
        line
    })
    .to_vec();
    let lines = vec![
        Line::new("Wear", item(Verb::Main))
            .main()
            .sign(Sign::Shield)
            .key("E"),
        Line::new("Split", item(Verb::Split))
            .sign(Sign::Split)
            .off("Only one"),
        Line::more("Give to", give).sign(Sign::Give),
        Line::new("To storage", item(Verb::Store))
            .sign(Sign::Chest)
            .key("Z"),
        Line::new("Drop", item(Verb::Drop))
            .sign(Sign::LetGo)
            .key("Delete"),
        Line::new("Mark as ware", item(Verb::Ware))
            .sign(Sign::Coin)
            .key("V")
            .gap(),
        Line::new("Favourite", item(Verb::Favourite))
            .sign(Sign::Star)
            .key("H"),
        Line::new("Examine", item(Verb::Examine))
            .sign(Sign::Look)
            .key("T")
            .gap(),
    ];
    let toy = Toy::new();
    let mut menu = Menu::new([780., 80.], "Chain mail".into(), lines);
    menu.icons = vec![Thing::Mail.icon()];
    menu.note = "7 kg".into();
    let row = menu.row(0, 2, area).unwrap_or_default();
    menu.over([row[0] + 20., row[1] + 9.], Some((0, 2)), p.now, area);
    p.ui.menu = Some(menu);
    p.overlay(&toy, &[[0., 0., area[0], area[1]]]);
    p.spots.on(Surface::Screen);
    p.goal([40., 700., 78., 112.], true);
    p.goal([140., 700., 78., 112.], false);
    p.closed([240., 700., 200., 112.], "Too far away");
}

/// The question lies over everything and dims it.
fn ask(p: &mut Paint<'_, '_>, area: [f32; 2]) {
    words(p, area);
    p.overlay(&Toy::new(), &[[0., 0., area[0], area[1]]]);
    p.spots.on(Surface::Screen);
}

/// The window of the example, with two things chosen.
fn open_example(ui: &mut Ui, now: Ms) {
    use super::super::{flow::Game, gesture::Mods};
    ui.windows.show(Win::Examine, 0, now);
    let toy = super::example::filled();
    let order = toy.order(super::example::CHEST);
    ui.picked.only(super::example::CHEST, order[2]);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    ui.picked
        .click(super::example::CHEST, order[4], ctrl, &order);
}
fn example(p: &mut Paint<'_, '_>, _: [f32; 2]) {
    let toy = super::example::filled();
    super::example::chest(p, &super::example::on_stage(&toy));
    p.overlay(&toy, &[]);
    p.spots.on(Surface::Screen);
}

/// Draws one page of `size` pixels.
pub fn draw(
    images: &mut UiImages,
    ui: &mut Ui,
    page: Page,
    screen: [u32; 2],
    size: f32,
    text: f32,
) -> Vec<Spot> {
    let unit = Unit::of(screen, size, None);
    let area = unit.area(screen);
    let now = 10_000;
    ui.frame(unit, area, 1000);
    (page.1)(ui, 1000);
    ui.frame(unit, area, now);
    let view = View {
        size: (screen[0], screen[1]),
        scale: unit.scale,
        free: unit.scale,
        text,
        pointer: [-4000., -4000.],
    };
    let mut spots = Spots::new(unit);
    let mut c = crate::gate::canvas::Canvas::new(images, view);
    {
        let mut paint = Paint::new(&mut c, &mut spots, ui, now);
        (page.2)(&mut paint, area);
    }
    c.finish(&mut vec![], &mut vec![]);
    let _ = Key::Exact(0);
    spots.list
}

/// `VTM_SHOTS` names a folder, `VTM_PAGES` a part of a name.
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").expect("VTM_SHOTS"));
    let only = std::env::var("VTM_PAGES").unwrap_or_default();
    let root = std::env::var_os("VTM_DATA").expect("VTM_DATA names the game folder");
    std::fs::create_dir_all(&dir).unwrap();
    let sizes = [
        ([2560, 1600], 1.),
        ([2560, 1600], 1.5),
        ([2560, 1600], 2.),
        ([1280, 720], 1.),
    ];
    for page in PAGES {
        for (screen, size) in sizes {
            let name = format!(
                "{}-{}x{}-{}",
                page.0,
                screen[0],
                screen[1],
                (size * 100.) as u32
            );
            if !name.contains(&only) {
                continue;
            }
            let data = GameData::open(std::path::Path::new(&root), None);
            let mut images = UiImages::new(data);
            let mut ui = Ui::default();
            // The sheets grow in the first frame and are whole in the second.
            draw(&mut images, &mut ui, page, screen, size, 1.);
            let mut ui = Ui::default();
            draw(&mut images, &mut ui, page, screen, size, 1.);
            let (frame, textures) = images.kit().0.hand_over();
            let (w, h) = frame.size();
            let mut img = Picture::filled(w, h, 0xff3a_3a34);
            img.paint(frame, textures);
            let rgb: Vec<u8> = img
                .rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let png = vtm_trace::writer::encode_png_rgb(w, h, &rgb).unwrap();
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
    }
}
