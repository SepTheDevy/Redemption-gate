//! Every window drawn without the game's files: nothing may stop the game,
//! leave the screen or be made anew while the picture stands still.
use super::{super::*, scope::*, *};

const SCREENS: [(u32, u32); 8] = [
    (1280, 720),
    (1920, 1080),
    (2560, 1600),
    (1024, 768),
    (3360, 1440),
    (5120, 1440),
    (960, 540),
    (37, 1400),
];
const WINDOWS: [Panel; 24] = [
    Panel::World,
    Panel::Start,
    Panel::Options,
    Panel::Audio,
    Panel::ReturnToTitle,
    Panel::Quit,
    Panel::Display,
    Panel::HudSize,
    Panel::Inventory,
    Panel::Jewels,
    Panel::Maneuvers(0),
    Panel::Planner,
    Panel::Training,
    Panel::Customize(0, None),
    Panel::Camp,
    Panel::Sheet,
    Panel::Keys,
    Panel::Saves,
    Panel::Map,
    Panel::Journal,
    Panel::Log,
    Panel::Menu,
    Panel::Confirm,
    Panel::Victory,
];

fn game() -> (Gate, UiImages) {
    let mut g = Gate::new(19, Campaign::default(), None);
    g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
    g.phase = Phase::Explore;
    let h = Handle(crate::live::Live::new(Default::default()));
    g.refresh(&h);
    (g, UiImages::new(None))
}

#[test]
fn every_window_holds_on_every_screen_and_at_every_size() {
    let (mut g, mut images) = game();
    for screen in SCREENS {
        g.display.pixels = screen;
        let (w, h) = g.target_size();
        for (interface, text) in [(100, 100), (80, 150), (200, 120)] {
            g.settings.interface_size = interface;
            g.settings.text_size = text;
            for panel in WINDOWS {
                g.panel = panel;
                assert!(g.draw(&mut images, (0.41, 0.93)));
                assert_eq!(images.kit().0.frame.size(), (w, h));
                for ([x, y, wide, high], action) in &g.hud.zones {
                    let on_screen =
                        *x < w as f32 && *y < h as f32 && x + wide > 0. && y + high > 0.;
                    assert!(
                        on_screen || *wide == 0. || *high == 0.,
                        "{panel:?} {screen:?} {interface} {text}: {action:?} at {x} {y} {wide} {high}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_steady_picture_is_the_same_and_makes_nothing_anew() {
    let (mut g, mut images) = game();
    g.display.pixels = (2560, 1600);
    for panel in WINDOWS {
        g.panel = panel;
        for _ in 0..3 {
            g.draw(&mut images, (0.5, 0.95));
        }
        let made = images.kit().0.memo.made;
        let zones = g.hud.zones.clone();
        g.draw(&mut images, (0.5, 0.95));
        assert_eq!(images.kit().0.memo.made, made, "{panel:?}");
        assert!(zones == g.hud.zones, "{panel:?}");
    }
}

fn canvas(images: &mut UiImages, pointer: [f32; 2]) -> Canvas<'_> {
    let view = View {
        size: (1920, 1080),
        scale: 1.5,
        free: 1.5,
        text: 1.,
        pointer,
    };
    Canvas::new(images, view)
}

#[test]
fn a_group_has_its_own_unit_place_and_window_and_leaves_no_trace() {
    let slot = |lane| bar::Cell {
        lane,
        tile: bar::Tile::Gap,
    };
    let mut images = UiImages::new(None);
    let mut c = canvas(&mut images, [130.25, 80.5]);
    assert_eq!(c.area([10, 10, 100, 20]), [15., 15., 150., 30.]);
    c.anchor(20, 0);
    let scope = Scope {
        unit: Some(2.),
        fade: Some(0.5),
        shift: [50., 20.],
        clip: Some([40., 0., 60., 60.]),
    };
    let inside = c.scoped(scope, |c| {
        // The corner of the screen is the first unit, moved by 50 and 20.
        assert_eq!(c.pointer(), [15.125, 20.25]);
        assert!(c.zone([0., 20., 30.5, 4.], Action::Continue));
        // Outside of what the group may use.
        assert!(!c.zone([60, 0, 30, 30], Action::Title));
        c.cell([60, 0, 30, 30], slot(1), "Axe");
        c.cell([0, 20, 30, 4], slot(0), "Axe");
        c.scoped(Scope::default(), |c| c.unit())
    });
    assert_eq!(inside, 2.);
    // From 100 pixels, cut at 200 and at 120.
    let seen = [100., 80., 61., 8.];
    assert_eq!(c.regions, [(seen, Action::Continue)]);
    // A place one can drop something on ends there too.
    assert_eq!(c.cells, [([100., 80., 60., 8.], slot(0), "Axe")]);
    assert_eq!(c.area([0, 0, 10, 10]), [30., 0., 15., 15.]);
    assert_eq!(c.unit(), 1.5);
}

#[test]
fn the_later_of_two_zones_takes_the_click() {
    let mut images = UiImages::new(None);
    let mut c = canvas(&mut images, [15.6, 16.]);
    c.zone([0, 0, 100, 100], Action::Continue);
    assert_eq!(c.action(), Some(Action::Continue));
    c.zone([10, 10, 5, 5], Action::Title);
    assert_eq!(c.action(), Some(Action::Title));
    // A unit is one and a half pixels: half a unit counts.
    c.zone([10.5, 10., 5., 5.], Action::Continue);
    assert_eq!(c.action(), Some(Action::Title));
}

#[test]
fn new_windows_have_whole_pixels_on_the_usual_screen_and_always_enough_room() {
    let none = (1., 1.);
    assert_eq!(design_unit((1920, 1080), 1., none), 1.);
    assert_eq!(design_unit((3840, 2160), 1., none), 2.);
    assert_eq!(design_unit((1280, 720), 1., none), 0.8);
    assert_eq!(design_unit((1920, 1080), 9., none), 2.);
    assert_eq!(design_unit((1280, 720), 2., (1600., 900.)), 0.8);
    assert_eq!(design_unit((1280, 720), 2., (0., 1440.)), 0.5);
}

#[test]
fn enlarged_text_stops_before_a_sign_beside_it() {
    type Sign = fn(&mut Canvas);
    let wide = |sign: Sign| {
        let mut images = UiImages::new(None);
        let mut wide = 0.;
        for _ in 0..3 {
            let view = View {
                size: (1920, 1080),
                scale: 1.,
                free: 1.,
                text: 1.5,
                pointer: [-1.; 2],
            };
            let mut c = Canvas::new(&mut images, view);
            c.txt(20, 40, "Initiative", IVORY, BODY);
            let ends = c.frame().corners().iter().map(|c| c.pos[0]);
            wide = ends.fold(0., f32::max);
            sign(&mut c);
        }
        wide
    };
    let free = wide(|_| ());
    let signs: [Sign; 3] = [
        |c| c.diamond(98, 35, 5, SILVER),
        |c| c.disc(98, 35, 5, SILVER),
        |c| c.gem(98, 35, 5),
    ];
    for sign in signs {
        let got = wide(sign);
        assert!(got < free && got < 94., "{got} of {free}");
    }
}

/// Presses the pixels at the corners of everything a mouse can press, on its
/// way from the window to the action, as the input passes it on.
#[test]
fn every_button_answers_on_the_pixels_it_is_drawn_on() {
    use vtm_platform::input::{Viewport, mouse::place_in_game};
    let (mut g, mut images) = game();
    let screens = [
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (2560, 1440),
        (2560, 1600),
        (3840, 2160),
    ];
    let (mut pressed, mut wrong) = (0, vec![]);
    for screen in screens {
        g.display.pixels = screen;
        for size in [80, 90, 100, 130, 200] {
            g.settings.interface_size = size;
            for panel in WINDOWS {
                g.panel = panel;
                g.draw(&mut images, (0.5, 0.5));
                let (layout, (w, h)) = (g.layout(), screen);
                let zones = g.hud.zones.clone();
                // A card over a button is another matter.
                g.hud.clear_hover();
                for &([x, y, wide, high], _) in &zones {
                    let pixels = [x, y, wide, high];
                    assert_eq!(
                        pixels,
                        pixels.map(f32::round),
                        "{panel:?} {screen:?} {size}"
                    );
                    let (right, bottom) = (x + wide - 1., y + high - 1.);
                    for at in [(x, y), (right, y), (x, bottom), (right, bottom)] {
                        if at.0 < 0. || at.1 < 0. || at.0 >= w as f32 || at.1 >= h as f32 {
                            continue;
                        }
                        let full = Viewport {
                            x: 0.,
                            y: 0.,
                            width: w as f32,
                            height: h as f32,
                        };
                        let place = place_in_game(at.0, at.1, full, layout.size);
                        let (a, b) = layout.size;
                        g.hud
                            .point(layout, (place.0 / a as f32, place.1 / b as f32));
                        let middle = [at.0 + 0.5, at.1 + 0.5];
                        let top = zones.iter().rev().find(|z| under(z.0, middle));
                        let got = g.hud.hit((place.0 as i32, place.1 as i32));
                        pressed += 1;
                        if got != top.map(|z| z.1) {
                            wrong.push((panel, screen, size, at, got));
                        }
                    }
                }
            }
        }
    }
    let first = &wrong[..wrong.len().min(6)];
    assert!(wrong.is_empty(), "{} of {pressed}: {first:?}", wrong.len());
}

/// What the player sees, without a graphics card: the list of the frame is
/// painted by the processor. Pictures only the card has, such as portraits,
/// are grey.
fn painted(images: &mut UiImages, behind: u32) -> render::ui2d::soft::Picture {
    let (frame, textures) = images.kit().0.hand_over();
    let (w, h) = frame.size();
    let mut picture = render::ui2d::soft::Picture::filled(w, h, behind);
    picture.paint(frame, textures);
    picture
}

#[test]
fn straight_lines_of_a_dial_lie_on_the_same_row_of_pixels() {
    let mut images = UiImages::new(None);
    let mut c = canvas(&mut images, [0.; 2]);
    for i in [0., 0.5_f32] {
        let (s, t) = (std::f32::consts::TAU * i).sin_cos();
        let at = |r: f32| (121. + r * t, 121. + r * s);
        c.line(at(88.), at(81.), SILVER);
    }
    let picture = painted(&mut images, 0xff00_0000);
    let lit = |x: u32| -> Vec<(u32, u8)> {
        let column = (0..300).map(|y| (y, picture.pixel(x, y)[0]));
        column.filter(|p| p.1 > 0).collect()
    };
    // Left and right of the middle, both on whole pixels in full colour.
    assert_eq!(lit(56), lit(310));
    assert!(!lit(56).is_empty() && lit(56).iter().all(|p| p.1 == lit(56)[0].1));
}

/// Writes every window at every usual screen and size as `VTM_SHOTS/*.png`,
/// to be looked at.
#[test]
#[ignore = "Paints with the game's icons and letters in VTM_DATA"]
fn pictures_of_the_windows() {
    let data = std::env::var_os("VTM_DATA").unwrap();
    let shots = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").unwrap());
    let data = crate::data::GameData::open(std::path::Path::new(&data), None);
    let (mut g, _) = game();
    let mut images = UiImages::new(data);
    let windows = [
        (Panel::World, "world"),
        (Panel::Inventory, "bag"),
        (Panel::Sheet, "sheet"),
        (Panel::Planner, "planner"),
        (Panel::Training, "training"),
        (Panel::Options, "options"),
        (Panel::Keys, "keys"),
        (Panel::Map, "map"),
        (Panel::Jewels, "jewels"),
    ];
    for screen in [
        (1280, 720),
        (1920, 1080),
        (2560, 1440),
        (2560, 1600),
        (3840, 2160),
    ] {
        g.display.pixels = screen;
        for size in [80, 100, 130, 200] {
            g.settings.interface_size = size;
            for (panel, name) in windows {
                g.panel = panel;
                for _ in 0..3 {
                    g.draw(&mut images, (0.31, 0.93));
                }
                let picture = painted(&mut images, 0xff30_3438);
                let rgb: Vec<u8> = (picture.rgba.chunks_exact(4))
                    .flat_map(|p| [p[0], p[1], p[2]])
                    .collect();
                let name = format!("{name}-{}x{}-{size}.png", screen.0, screen.1);
                let png = vtm_trace::writer::encode_png_rgb(screen.0, screen.1, &rgb).unwrap();
                std::fs::write(shots.join(name), png).unwrap();
            }
            println!("{screen:?} {size}: {} sheets", images.kit().0.sheets());
        }
    }
}

#[test]
fn every_icon_of_every_window_is_read_ahead() {
    let (mut g, mut images) = game();
    for panel in WINDOWS {
        g.panel = panel;
        g.draw(&mut images, (0.5, 0.5));
    }
    let kit = images.kit().0;
    let late: Vec<_> = (kit.known())
        .filter(|n| !ui::stock::names().contains(n))
        .collect();
    assert_eq!(late, [""; 0]);
    assert!(kit.known().count() > 40, "{}", kit.known().count());
}

/// How long the processor takes for a window that was never open, and for
/// the same one standing still.
#[test]
#[ignore = "Measures with a level of the game in VTM_DATA"]
fn first_pictures_of_the_windows() {
    let data = std::env::var_os("VTM_DATA").unwrap();
    let data = crate::data::GameData::open(std::path::Path::new(&data), None);
    let mut images = UiImages::new(data);
    let (mut g, h) = performance_check::rehearsal(Campaign::default());
    g.refresh(&h);
    g.phase = Phase::Explore;
    g.display.pixels = (2560, 1600);
    images.kit().0.begin((2560, 1600), 2., 1.);
    let (kit, files) = images.kit();
    while kit.known().count() < ui::stock::names().len() {
        kit.prepare(files, 2.);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    kit.marble(2.);
    for panel in WINDOWS {
        g.panel = panel;
        let mut ms = [0.; 12];
        for m in &mut ms {
            let start = std::time::Instant::now();
            g.draw(&mut images, (0.5, 0.1));
            images.kit().0.hand_over();
            *m = start.elapsed().as_secs_f64() * 1000.;
        }
        let rest = &mut ms[1..];
        rest.sort_by(f64::total_cmp);
        let (middle, most) = (rest[5], rest[10]);
        println!(
            "{panel:?}: first {:.2} ms, then {middle:.2}, at most {most:.2}",
            ms[0]
        );
    }
}
