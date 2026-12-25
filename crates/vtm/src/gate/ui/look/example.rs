//! A whole window made only from the blocks: a few words, twenty things that
//! can be chosen, carried, split and looked at, faces to give them to. The
//! pattern for the windows of the game, played through on the stage.
use super::super::{
    flow::Game,
    spot::{Button as Press, Grid, Key, Surface, Track},
    stage::{PARTY, Stage, Toy},
    tip::Tone,
    window::Win,
};
use super::{hue::*, *};
use crate::{
    gate::{canvas::View, inventory::Item as Thing, party::Person},
    present::UiImages,
};
use std::cell::RefCell;

pub const CHEST: Grid = Grid::Found(9);
const ACROSS: usize = 6;
const PLACES: usize = 24;

/// Twenty things, the first one a stack of twelve.
pub fn filled() -> Toy {
    let mut toy = Toy::new();
    let mut things = vec![(Key::Kind(Thing::ALL[0]), 12)];
    things.extend((1..20).map(|n| (Key::Exact(400 + n), 1)));
    toy.bags.push((CHEST, things));
    toy
}

/// What the window shows. On the stage a toy answers, in the game the game.
pub struct Chest<'a> {
    pub game: &'a dyn Game,
    pub grid: Grid,
    pub looks: fn(Key) -> (&'static str, Tone),
    pub faces: &'a [Person],
}

/// The window: one call for the frame, one for the part that scrolls, one for
/// every cell. What the pointer does with them is the matter of the kit.
pub fn chest(p: &mut Paint<'_, '_>, c: &Chest<'_>) {
    let head = Head {
        title: "Iron chest",
        sub: "6 m away",
        foot: Foot {
            keys: &[("Shift", "several"), ("Right", "menu")],
            right: "",
        },
        ..Head::default()
    };
    p.window(Win::Examine, &head, |p, body| {
        let about = "Oak and iron, with the arms of a house nobody remembers. The lock is broken.";
        let ([x, y, w, _], rest) = top(body, 72.);
        p.lines([x, y, w], about, 3, plain(16., SILVER));
        let (row, list) = top(rest, 44.);
        for (n, &who) in c.faces.iter().enumerate() {
            let at = [row[0] + 18. + 44. * n as f32, row[1] + 18.];
            p.face(at, 36., Id::Face(who), who, false, None);
        }
        let all = Button::new(Id::Button(Press::TakeAll), "Take all").size(Size::Small);
        p.button_left_of([row[0] + row[2], row[1] + 3.], all.key("Space"));
        grid(p, c, list);
    });
}
fn grid(p: &mut Paint<'_, '_>, c: &Chest<'_>, r: Rect) {
    let keys = c.game.order(c.grid);
    let rows = keys.len().max(PLACES).div_ceil(ACROSS);
    let full = rows as f32 * PITCH - (PITCH - CELL);
    p.scroll(Track::Grid(c.grid), r, full, |p, [x, y, ..], [from, to]| {
        for n in 0..rows * ACROSS {
            let (col, row) = ((n % ACROSS) as f32, (n / ACROSS) as f32);
            let r = [x + col * PITCH, y + row * PITCH, CELL, CELL];
            if r[1] > to || r[1] + CELL < from {
                continue;
            }
            let id = Id::Cell(c.grid, n as u16);
            let Some(key) = keys.get(n) else {
                p.cell(r, id, &Item::empty(None));
                continue;
            };
            let (icon, tone) = (c.looks)(*key);
            let item = Item::new(icon, tone)
                .count(c.game.count(c.grid, *key))
                .chosen(p.ui.picked.has(c.grid, *key));
            p.cell(r, id, &item);
        }
    });
}

pub fn on_stage(toy: &Toy) -> Chest<'_> {
    Chest {
        game: toy,
        grid: CHEST,
        looks: Toy::looks,
        faces: &PARTY,
    }
}

/// One picture of it, with everything that lies above.
pub fn paint(images: &mut UiImages, ui: &mut Ui, toy: &Toy, spots: &mut Spots) {
    let (unit, area) = (ui.unit, ui.windows.area);
    let view = View {
        size: (
            (area[0] * unit.scale).round() as u32,
            (area[1] * unit.scale).round() as u32,
        ),
        scale: unit.scale,
        free: unit.scale,
        text: 1.,
        pointer: ui.gesture.at,
    };
    let mut c = Canvas::new(images, view);
    let now = ui.now;
    let mut p = Paint::new(&mut c, spots, ui, now);
    p.spots.on(Surface::World);
    chest(&mut p, &on_stage(toy));
    p.overlay(toy, &[]);
    c.finish(&mut vec![], &mut vec![]);
}
thread_local! {
    static IMAGES: RefCell<UiImages> =
        RefCell::new(super::super::check::stage::Stage::bare().images);
}
fn picture(ui: &mut Ui, toy: &Toy, spots: &mut Spots) {
    IMAGES.with_borrow_mut(|images| paint(images, ui, toy, spots));
}
/// The window open on the stage.
pub fn open(screen: [u32; 2], size: f32) -> Stage {
    let mut s = Stage::new(screen, size, picture);
    s.toy = filled();
    s.toggle(Win::Examine, 0);
    s.wait(300);
    s
}

mod tests {
    use super::super::super::{
        ask,
        carry::Verdict,
        flow::{Order, Out, Verb},
        menu::Does,
    };
    use super::*;

    fn cell(n: u16) -> Id {
        Id::Cell(CHEST, n)
    }
    const SCREENS: [[u32; 2]; 3] = [[1920, 1080], [1280, 720], [2560, 1600]];

    #[test]
    fn several_things_go_to_a_face_in_one_drag() {
        for screen in SCREENS {
            let mut s = open(screen, 1.);
            s.click(cell(1));
            s.with("Shift", cell(4));
            assert_eq!(s.keys().len(), 4);
            s.lift(cell(2));
            s.hover(Id::Face(Person::Wilhem));
            let over = s.ui.carry.as_ref().and_then(|c| c.over.clone());
            assert!(matches!(over, Some((_, Verdict::Yes(_)))), "{over:?}");
            s.release();
            assert_eq!(s.toy.all(CHEST).len(), 16, "{screen:?}");
            assert_eq!(s.toy.all(Grid::Bag(Person::Wilhem)).len(), 4);
            // Not everybody is near enough.
            s.drag(cell(1), Id::Face(Person::Erik));
            assert!(matches!(s.outs.last(), Some(Out::Refused(..))));
            assert_eq!(s.toy.all(CHEST).len(), 16);
        }
    }
    #[test]
    fn the_menu_splits_a_stack_with_the_drawn_question() {
        for screen in SCREENS {
            let mut s = open(screen, 1.);
            s.right(cell(0));
            assert!(s.ui.menu.is_some());
            let row = s.ui.menu.as_ref().unwrap().rows.iter();
            let row = row.clone().position(|r| r.text == "Split").unwrap() as u8;
            s.click(Id::Menu(0, row));
            assert!(s.ui.menu.is_none());
            let ask = s.ui.ask.as_ref().expect("the question is open");
            assert_eq!(ask.number(), Some(6));
            s.pull(ask::SLIDER, [-400., 0.]);
            assert_eq!(s.ui.ask.as_ref().unwrap().number(), Some(1));
            s.key("Enter");
            assert!(s.ui.ask.is_none());
            assert!(
                matches!(s.outs.last(), Some(Out::Reply(..))),
                "{:?}",
                s.outs.last()
            );
        }
    }
    #[test]
    fn a_submenu_opens_beside_its_row_and_gives() {
        let mut s = open([1920, 1080], 1.);
        s.right(cell(3));
        let rows = &s.ui.menu.as_ref().unwrap().rows;
        let give = rows.iter().position(|r| r.text == "Give to").unwrap() as u8;
        s.hover(Id::Menu(0, give));
        s.wait(400);
        s.click(Id::Menu(1, 0));
        let gave = Out::Do(Does::Order(Order::Items(Verb::Give(PARTY[1]))));
        assert_eq!(s.outs.last(), Some(&gave));
        assert_eq!(s.toy.all(CHEST).len(), 19);
    }
    #[test]
    fn a_tooltip_comes_after_a_rest_and_goes_with_the_window() {
        let mut s = open([1920, 1080], 1.);
        s.hover(cell(5));
        assert_eq!(s.tip(), None);
        s.wait(400);
        assert!(s.tip().is_some());
        s.key("Esc");
        s.wait(400);
        assert!(!s.ui.windows.open(Win::Examine));
        assert_eq!(s.tip(), None);
        let left =
            s.ui.spots
                .iter()
                .find(|x| x.on == Surface::Win(Win::Examine));
        assert!(left.is_none(), "{left:?}");
    }
    #[test]
    fn a_closing_window_is_seen_but_no_longer_touched() {
        let mut s = open([1920, 1080], 1.);
        s.click(Id::Close(Win::Examine));
        assert_eq!(s.ui.windows.drawn().len(), 1, "it still fades");
        assert!(
            s.ui.spots
                .iter()
                .all(|x| x.on != Surface::Win(Win::Examine))
        );
    }
}
