//! The test window: two grids with hundreds of invented things side by side and
//! the worn places between them, drawn by the real blocks from the real rules.
//! It is painted without a graphics card.
use super::{table::Table, *};
use crate::{
    data::GameData,
    gate::{
        canvas::{Canvas, View},
        ui::{
            check::stage::Stage,
            look::Paint,
            spot::{Spots, Surface},
        },
    },
    present::UiImages,
};
use crowd::WIN;
use render::ui2d::soft::Picture;
use std::{cell::RefCell, time::Instant};

/// Christof's bag and the storage, each with as many different things.
pub fn crowded(many: usize) -> (Gate, Handle) {
    let (mut g, h) = gate();
    g.open_crowd(many, 0);
    g.ui = Ui::default();
    (g, h)
}

thread_local! {
    static IMAGES: RefCell<UiImages> = RefCell::new(Stage::bare().images);
}
/// One picture of everything that is open.
pub fn draw(g: &Gate, ui: &mut Ui, spots: &mut Spots, screen: [u32; 2]) {
    let view = View {
        size: (screen[0], screen[1]),
        scale: ui.unit.scale,
        free: ui.unit.scale,
        text: 1.,
        pointer: ui.gesture.at,
    };
    IMAGES.with_borrow_mut(|images| {
        let mut c = Canvas::new(images, view);
        let now = ui.now;
        let mut p = Paint::new(&mut c, spots, ui, now);
        p.spots.on(Surface::Screen);
        faces(g, &mut p);
        let open: Vec<Win> = p.ui.windows.drawn().iter().map(|w| w.win).collect();
        for win in open {
            match win {
                WIN => crowd::show(g, &mut p),
                Win::Examine => g.items_card(&mut p),
                _ => {}
            }
        }
        p.overlay(&table::View(g), &[]);
        c.finish(&mut vec![], &mut vec![]);
    });
}
/// The company at the left edge, to give things to.
fn faces(g: &Gate, p: &mut Paint<'_, '_>) {
    for (n, who) in g.campaign.people().into_iter().enumerate() {
        let at = [55., 356. + 118. * n as f32];
        p.face(at, 78., Id::Face(who), who, false, None);
    }
}

fn open(screen: [u32; 2], size: f32, many: usize) -> Table {
    let mut t = Table::drawn(crowded(many), screen, size);
    t.show(WIN);
    t
}
const LEFT: Grid = BAG;
const RIGHT: Grid = Grid::Storage;
const SCREENS: [([u32; 2], f32); 5] = [
    ([1920, 1080], 1.),
    ([1280, 720], 1.),
    ([1280, 960], 1.3),
    ([2560, 1080], 0.8),
    ([2560, 1600], 2.),
];

#[test]
fn drawn_cells_take_the_same_gestures_as_the_plain_ones() {
    for (screen, size) in SCREENS {
        let mut t = open(screen, size, 60);
        let order = t.g.items_order(LEFT);
        let before = totals(&t.g.campaign);
        t.click(Id::Cell(LEFT, 0));
        t.with("Shift", Id::Cell(LEFT, 3));
        assert_eq!(t.ui.picked.keys, order[..4], "{screen:?}");
        // The ground of the other grid takes them all with one save.
        t.lift(Id::Cell(LEFT, 1));
        t.hover(Id::Cell(RIGHT, 2));
        assert!(t.word().is_ok(), "{:?}", t.word());
        t.release();
        assert_eq!(t.saves(), 1, "{screen:?}");
        let there = t.g.items_order(RIGHT);
        assert!(order[..4].iter().all(|k| there.contains(k)));
        t.key("Ctrl+Z");
        assert_eq!(t.g.items_order(LEFT), order);
        assert_eq!(totals(&t.g.campaign), before);
    }
}

#[test]
fn a_drawn_wheel_moves_only_the_grid_below_it() {
    let mut t = open([1920, 1080], 1., 300);
    let at = t.centre(Id::Cell(RIGHT, 0));
    t.send(crate::gate::ui::gesture::Motion::Move, at);
    let last = t.g.items_order(RIGHT).len() as u16 - 1;
    assert!(t.reach(Id::Cell(RIGHT, last)).is_none(), "far below");
    for _ in 0..80 {
        t.send(crate::gate::ui::gesture::Motion::Wheel(-1.), at);
        t.wait(50);
    }
    t.wait(400);
    assert!(t.reach(Id::Cell(RIGHT, last)).is_some());
    assert!(t.reach(Id::Cell(LEFT, 0)).is_some(), "the other one stays");
}

#[test]
fn only_visible_cells_become_spots() {
    let t = open([1920, 1080], 1., 300);
    let cells = |grid| {
        let own = |s: &&spot::Spot| matches!(s.id, Id::Cell(g, n) if g == grid && n < VOID);
        t.ui.spots.iter().filter(own).count()
    };
    for grid in [LEFT, RIGHT] {
        assert!(t.g.items_order(grid).len() >= 300);
        assert!((40..160).contains(&cells(grid)), "{}", cells(grid));
    }
}

/// Time of one picture with both grids, without the blocks above them.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    let mut t = open([1920, 1080], 1., 250);
    t.click(Id::Cell(LEFT, 3));
    let mut best = [f64::MAX; 3];
    for _ in 0..400 {
        let mut spots = Spots::new(t.ui.unit);
        let from = Instant::now();
        let deals = crowd::deals(&t.ui);
        t.g.items_frame(&mut t.ui, &deals, t.now);
        let read = from.elapsed().as_secs_f64() * 1e3;
        draw(&t.g, &mut t.ui, &mut spots, [1920, 1080]);
        let whole = from.elapsed().as_secs_f64() * 1e3;
        for (b, n) in best.iter_mut().zip([read, whole - read, whole]) {
            *b = b.min(n);
        }
    }
    let [read, drawn, whole] = best;
    println!("500 things: reading {read:.3} ms, drawing {drawn:.3} ms, together {whole:.3} ms");
}

type Scene = (&'static str, fn(&mut Table));
/// What each picture shows, reached with real gestures.
const SCENES: [Scene; 9] = [
    ("grid", |t| {
        t.click(Id::Cell(LEFT, 9));
        t.with("Ctrl", Id::Cell(LEFT, 10));
        t.with("Ctrl", Id::Cell(LEFT, 11));
        t.hover(Id::Cell(RIGHT, 4));
    }),
    ("carry", |t| {
        t.click(Id::Cell(LEFT, 1));
        t.with("Shift", Id::Cell(LEFT, 3));
        t.lift(Id::Cell(LEFT, 2));
        t.hover(Id::Cell(RIGHT, 14));
    }),
    ("wear", |t| {
        let id = shield(t);
        t.lift(id);
        t.hover(Id::Worn(Christof, Slot::Off));
    }),
    ("menu", |t| {
        let id = exact(t, LEFT, 20_000);
        t.right(id);
        let menu = t.ui.menu.as_ref().expect("a menu");
        let give = menu.rows.iter().position(|l| !l.sub.is_empty());
        t.hover(Id::Menu(0, give.expect("a submenu") as u8));
        t.wait(400);
    }),
    ("several", |t| {
        t.click(Id::Cell(LEFT, 1));
        t.with("Shift", Id::Cell(LEFT, 5));
        t.right(Id::Cell(LEFT, 4));
    }),
    ("tip", |t| {
        let id = exact(t, RIGHT, 40_000);
        t.hover(id);
        t.wait(900);
    }),
    ("split", |t| {
        let id = bring(t, LEFT, kind(Arrow));
        t.lift(id);
        t.mods = table::held("Shift");
        t.hover(Id::Cell(RIGHT, 2));
        t.release();
        t.mods = Default::default();
        t.wait(300);
    }),
    ("card", |t| {
        let id = exact(t, LEFT, 20_000);
        t.click(id);
        t.key("T");
        t.wait(400);
    }),
    ("jewel", |t| {
        let free = |p: &&crate::gate::inventory::pieces::Piece| {
            p.slots > 0 && p.stones[0].is_none() && Rain.cut().is_some_and(|c| c.fits(p.item))
        };
        let own = t.g.campaign.bag.pieces.0.iter().find(free);
        let mark = own.expect("an empty socket").mark;
        let id = exact(t, LEFT, mark);
        t.click(id);
        t.key("T");
        t.wait(400);
        let gem = bring(t, LEFT, kind(Rain));
        // On a small screen the card lies over the whole bag.
        if t.reach(gem).is_none() {
            return;
        }
        t.lift(gem);
        t.hover(Id::Row(spot::List::Sockets, 0));
        t.wait(200);
    }),
];
fn exact(t: &mut Table, grid: Grid, mark: u64) -> Id {
    bring(t, grid, spot::Key::Exact(mark))
}
/// The cell of an item, brought into view with the wheel.
fn bring(t: &mut Table, grid: Grid, key: spot::Key) -> Id {
    let all = t.g.items_order(grid);
    let at = all.iter().position(|k| *k == key).expect("the item");
    let id = Id::Cell(grid, at as u16);
    let track = spot::Track::Grid(grid);
    // Down to the end, then back up: it may lie above what is shown.
    for turn in 0..180 {
        if t.reach(id).is_some() {
            break;
        }
        // An open card may cover the middle of the bag.
        let shown = (0..all.len() as u16).find_map(|n| t.reach(Id::Cell(grid, n)));
        let ground = shown.unwrap_or_else(|| t.over(track));
        t.send(crate::gate::ui::gesture::Motion::Move, ground);
        let way = if turn < 60 { -1. } else { 1. };
        t.send(crate::gate::ui::gesture::Motion::Wheel(way), ground);
        t.wait(200);
    }
    id
}
fn shield(t: &mut Table) -> Id {
    let c = &t.g.campaign;
    let own = c
        .bag
        .pieces
        .0
        .iter()
        .find(|p| p.item.slot() == Some(Slot::Off));
    let mark = own.expect("a shield").mark;
    exact(t, LEFT, mark)
}

/// `VTM_SHOTS` names a folder, `VTM_PAGES` a part of a name.
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").expect("VTM_SHOTS"));
    let only = std::env::var("VTM_PAGES").unwrap_or_default();
    let root = std::env::var_os("VTM_DATA").expect("VTM_DATA names the game folder");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, play) in SCENES {
        for (screen, size) in [([1920, 1080], 1.), ([2560, 1600], 2.), ([1280, 720], 1.)] {
            let (w, percent) = (screen[0], (size * 100.) as u32);
            let name = format!("{name}-{w}-{percent}");
            if !name.contains(&only) {
                continue;
            }
            let data = GameData::open(std::path::Path::new(&root), None);
            IMAGES.set(UiImages::new(data));
            let mut t = open(screen, size, 300);
            play(&mut t);
            t.picture();
            let (w, h, rgba) = IMAGES.with_borrow_mut(|images| {
                let (frame, textures) = images.kit().0.hand_over();
                let (w, h) = frame.size();
                let mut img = Picture::filled(w, h, 0xff3a_3a34);
                img.paint(frame, textures);
                (w, h, img.rgba)
            });
            let rgb: Vec<u8> = rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let png = vtm_trace::writer::encode_png_rgb(w, h, &rgb).unwrap();
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
    }
}
