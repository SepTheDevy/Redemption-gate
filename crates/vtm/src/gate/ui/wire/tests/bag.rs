//! The character window and its page Bag with the real hand.
use super::{
    album::{Shot, album, fits},
    *,
};
use crate::gate::{
    acoustics::Line,
    canvas::{Canvas, View},
    inventory::{Item, Slot, forge::Quality},
    party::Person,
    transfer::Holder,
    ui::{
        look::words::{self, Said},
        spot::{List, Spots},
        tip::Row,
        window::{BAG, SHEET},
        windows::parts,
    },
};
use std::time::Instant;

mod outfits;

const HERE: Win = Win::Character;
const NICHE: Id = Id::Button(Button::Other(5101));
const SHUT: Id = Id::Button(Button::Other(5103));

fn face(n: u16) -> Id {
    Id::Button(Button::Other(5000 + n))
}
/// Key I with the real window in place of the one the other tests bring.
fn opened(t: &mut Table) {
    t.g.ui.wire.probe = None;
    t.key(Dik::I);
    t.wait(400);
}
fn world(fill: Fill, change: fn(&mut Gate)) -> Table {
    let mut t = Table::with("world", fill, change);
    opened(&mut t);
    t
}
/// The first thing in the shown bag that goes to a place of the body, or that
/// does not.
fn thing(t: &Table, who: Person, wanted: impl Fn(Item) -> bool) -> Id {
    let grid = Grid::Bag(who);
    let all = t.g.items_order(grid);
    let loose = |k: &Key| {
        let cell = t.g.items_cell(grid, *k);
        cell.is_some_and(|c| !c.worn && wanted(c.item))
    };
    let n = all.iter().position(loose).expect("such a thing");
    Id::Cell(grid, n as u16)
}
fn lead(t: &Table) -> Person {
    t.g.campaign.party.lead
}
fn shown(t: &Table) -> Person {
    t.g.ui.screen.windows.frame.who
}
fn place(t: &Table, slot: Slot) -> Id {
    Id::Worn(shown(t), slot)
}
fn weapon(t: &Table) -> Id {
    thing(t, lead(t), |i| i.slot() == Some(Slot::Main))
}
fn hold(t: &mut Table, dik: Dik, down: bool) {
    t.input.inject(Injection::Key { dik, down }, t.now);
}
/// Marks a row of things with a click and a click with Shift.
fn mark(t: &mut Table, grid: Grid, from: u16, to: u16) {
    t.click(Id::Cell(grid, from));
    hold(t, Dik::LSHIFT, true);
    t.click(Id::Cell(grid, to));
    hold(t, Dik::LSHIFT, false);
    t.frame();
}
fn several(t: &mut Table) {
    let grid = own(&t.g);
    mark(t, grid, 3, 6);
}
/// So many loose things side by side that somebody else could carry.
fn run(t: &Table, grid: Grid, many: usize, to: Option<Person>) -> u16 {
    let cells: Vec<_> =
        t.g.items_order(grid)
            .iter()
            .map(|k| t.g.items_cell(grid, *k))
            .collect();
    let good = |n: &usize| {
        let part: Option<Vec<_>> = cells[*n..n + many].iter().cloned().collect();
        part.is_some_and(|part| {
            let light = to.is_none_or(|p| {
                let load = t.g.would_carry(p, &part);
                load.then <= load.limit
            });
            light && part.iter().all(|c| !c.worn && !c.favourite)
        })
    };
    let from = (0..=cells.len() - many).find(good);
    from.expect("enough loose things side by side") as u16
}
/// Chooses in the open menu: a row, and a row of its submenu.
fn choose(t: &mut Table, text: &str, sub: Option<&str>) {
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let at = menu.rows.iter().position(|r| r.text == text);
    let at = at.unwrap_or_else(|| panic!("no {text}"));
    let Some(sub) = sub else {
        t.click(Id::Menu(0, at as u8));
        return;
    };
    let inner = menu.rows[at].sub.iter().position(|r| r.text == sub);
    let inner = inner.unwrap_or_else(|| panic!("no {sub}"));
    t.over(Id::Menu(0, at as u8));
    t.wait(300);
    t.click(Id::Menu(1, inner as u8));
}
fn row_of(t: &Table, text: &str) -> crate::gate::ui::menu::Line {
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let row = menu.rows.iter().find(|r| r.text == text);
    row.unwrap_or_else(|| panic!("no {text}")).clone()
}
fn on(t: &Table, who: Person, slot: Slot) -> Option<Item> {
    t.g.campaign.bag_of(who).and_then(|b| b.get(slot))
}
fn is_open(t: &Table) -> bool {
    t.g.ui.windows.open(HERE)
}
/// Whether the list of a worn place is there.
fn listed(t: &Table) -> bool {
    t.g.ui.spots.iter().any(|s| s.id == SHUT)
}
fn rows(t: &Table) -> usize {
    let row = |s: &&Spot| matches!(s.id, Id::Row(List::Fits, _));
    t.g.ui.spots.iter().filter(row).count()
}
/// The words of one picture.
fn read(t: &mut Table) -> Vec<Said> {
    let said = words::listen(|| t.frame());
    let mine = |s: &Said| s.on == Surface::Win(HERE);
    said.into_iter().filter(mine).collect()
}
/// What stands on the line of a number of the left column.
fn line(t: &mut Table, name: &str) -> Vec<String> {
    let said = read(t);
    let at = said.iter().find(|s| s.whole == name);
    let at = at.unwrap_or_else(|| panic!("no {name}")).rect;
    let same = |s: &&Said| {
        let middle = |r: crate::gate::ui::spot::Rect| r[1] + r[3] / 2.;
        (middle(s.rect) - middle(at)).abs() < 6. && s.rect[0] < at[0] + 250. && s.whole != name
    };
    let mut there: Vec<_> = said.iter().filter(same).collect();
    there.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    there.iter().map(|s| s.whole.clone()).collect()
}
/// Gives somebody a thing without asking the rules.
fn hand_to(g: &mut Gate, who: Person, i: Item, n: u16) {
    g.campaign.bag_of_mut(who).expect("in the party").add(i, n);
}
/// Wilhem gets a blade that hits harder than what Christof holds.
fn better(t: &mut Table) -> Item {
    let me = lead(t);
    for &i in Item::ALL {
        if i.slot() != Some(Slot::Main) || on(t, me, Slot::Main) == Some(i) {
            continue;
        }
        hand_to(&mut t.g, Person::Wilhem, i, 1);
        let all = t.g.wearable(me, Slot::Main);
        let his = |c: &&crate::gate::transfer::Choice| {
            c.owner == Holder::Person(Person::Wilhem) && c.cell.item == i
        };
        let c = all.iter().find(his).expect("it is in his bag");
        if c.reason.is_none() && c.then[1] > c.now[1] {
            t.frame();
            return i;
        }
        t.g.campaign.bag_of_mut(Person::Wilhem).unwrap().take(i);
    }
    panic!("no better blade");
}

// --- the pictures ---------------------------------------------------------------
const SHOTS: &[Shot] = &[
    ("bag", "world", Fill::Full, opened),
    ("bag-few", "world", Fill::Plain, opened),
    ("bag-hover", "world", Fill::Full, |t| {
        opened(t);
        let it = weapon(t);
        t.rest(it);
    }),
    ("bag-list", "world", Fill::Full, |t| {
        opened(t);
        let it = place(t, Slot::Main);
        t.click(it);
        t.over(Id::Row(List::Fits, 1));
    }),
    ("bag-list-none", "world", Fill::Plain, |t| {
        opened(t);
        let it = place(t, Slot::Neck);
        t.click(it);
    }),
    ("bag-menu", "world", Fill::Full, |t| {
        opened(t);
        let it = weapon(t);
        t.menu(it);
    }),
    ("bag-drag", "world", Fill::Full, |t| {
        opened(t);
        let it = weapon(t);
        let to = t.middle(place(t, Slot::Main));
        t.carry(it, to);
    }),
    ("bag-many", "world", Fill::Full, |t| {
        opened(t);
        several(t);
        let grid = own(&t.g);
        let to = t.middle(place(t, Slot::Body));
        t.carry(Id::Cell(grid, 4), to);
    }),
    ("bag-fight", "world fight", Fill::Full, |t| {
        opened(t);
        let it = place(t, Slot::Main);
        t.click(it);
    }),
    ("bag-other", "world", Fill::Full, |t| {
        opened(t);
        t.click(face(1));
    }),
    ("bag-alone", "world", Fill::Plain, |t| {
        opened(t);
        alone(&mut t.g);
    }),
    ("bag-long", "world", Fill::Full, |t| {
        for slot in [Slot::Main, Slot::Ranged, Slot::Body] {
            wear_longest(&mut t.g, slot);
        }
        opened(t);
        let it = place(t, Slot::Main);
        t.click(it);
    }),
];
/// The leader wears the thing with the longest name that he can.
fn wear_longest(g: &mut Gate, slot: Slot) {
    let who = g.campaign.party.lead;
    let mut all: Vec<_> = Item::ALL
        .iter()
        .filter(|i| i.slot() == Some(slot))
        .collect();
    all.sort_by_key(|i| std::cmp::Reverse(i.name().len()));
    for &&i in &all {
        hand_to(g, who, i, 1);
        if g.campaign.bag_of_mut(who).unwrap().equip(i) {
            return;
        }
    }
}
/// Everybody but the leader goes home.
fn alone(g: &mut Gate) {
    g.units.drain(1..g.team());
    g.campaign.party.others.clear();
    g.turns.truncate(g.units.len());
}
#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
/// The whole window with a full bag, an open list and a comparison.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    // The check for covered words paints its own map of the screen, in tests only.
    crate::gate::ui::check::ink::deaf(true);
    for (name, open) in [("bag", false), ("bag and list", true)] {
        let mut t = Table::shaped("world", Fill::Full, ((2560, 1600), 100), |_| {});
        opened(&mut t);
        if open {
            let it = place(&t, Slot::Main);
            t.click(it);
            t.over(Id::Row(List::Fits, 1));
        } else {
            let it = weapon(&t);
            t.over(it);
        }
        t.wait(400);
        let view = View {
            size: t.g.layout().pixels,
            scale: t.g.ui.unit.scale,
            free: t.g.ui.unit.scale,
            text: 1.,
            pointer: t.g.ui.gesture.at,
        };
        let mut best = [f64::MAX; 3];
        for _ in 0..400 {
            let mut spots = Spots::new(t.g.ui.unit);
            let mut c = Canvas::new(&mut t.board.images, view);
            let from = Instant::now();
            parts::watch(&mut t.g, &t.h);
            let mut ui = std::mem::take(&mut t.g.ui);
            let mut s = std::mem::take(&mut ui.screen);
            parts::look(&mut t.g, &mut s, &ui.windows);
            ui.screen = s;
            let looked = from.elapsed().as_secs_f64() * 1e3;
            let now = ui.wire.now;
            parts::show(
                &t.g,
                &mut Paint::new(&mut c, &mut spots, &mut ui, now),
                HERE,
            );
            let window = from.elapsed().as_secs_f64() * 1e3;
            t.g.ui = ui;
            c.finish(&mut vec![], &mut vec![]);
            let from = Instant::now();
            t.see();
            let whole = from.elapsed().as_secs_f64() * 1e3;
            for (b, n) in best.iter_mut().zip([looked, window, whole]) {
                *b = b.min(n);
            }
        }
        let [looked, window, whole] = best;
        println!(
            "{name}: looking {looked:.3} ms, window {window:.3} ms, whole picture {whole:.3} ms"
        );
        assert!(window <= 2., "{name}: {window:.3} ms");
    }
}

// --- the frame ------------------------------------------------------------------
#[test]
fn one_key_and_one_picture_show_the_bag() {
    let mut t = Table::with("world", Fill::Full, |_| {});
    t.g.ui.wire.probe = None;
    t.key(Dik::I);
    // `key` lets exactly one picture pass.
    let grid = own(&t.g);
    for id in [
        Id::Title(HERE),
        Id::Cell(grid, 0),
        place(&t, Slot::Main),
        NICHE,
    ] {
        t.spot(id);
    }
    assert_eq!(t.g.panel, Panel::World);
    t.key(Dik::I);
    assert!(!is_open(&t), "the same key closes it");
}
#[test]
fn the_old_windows_lead_here() {
    for old in [Panel::Inventory, Panel::Jewels] {
        let mut t = Table::new("world");
        t.g.ui.wire.probe = None;
        assert!(t.g.pass_on(old, false), "{old:?}");
        t.wait(400);
        assert_eq!(t.g.ui.windows.get(HERE).map(|w| w.page), Some(BAG));
        t.spot(place(&t, Slot::Body));
        assert_eq!(t.g.panel, Panel::World);
    }
}
#[test]
fn a_face_changes_the_person_and_nothing_else() {
    for start in ["world", "world fight"] {
        let mut t = Table::with(start, Fill::Full, |_| {});
        opened(&mut t);
        let (me, all) = (lead(&t), t.g.members());
        let before = t.g.ui.windows.place(HERE);
        for (n, &who) in all.iter().enumerate().rev() {
            t.click(face(n as u16));
            assert_eq!(shown(&t), who, "{start}");
            assert_eq!(lead(&t), me, "nobody else acts");
            assert_eq!(t.g.ui.windows.place(HERE), before);
            assert_eq!(t.g.ui.windows.get(HERE).map(|w| w.page), Some(BAG));
            assert_eq!(t.g.panel, Panel::World);
            t.spot(Id::Cell(Grid::Bag(who), 0));
            t.spot(Id::Worn(who, Slot::Main));
        }
    }
}
#[test]
fn party_keys_inspect_every_tab_without_changing_the_turn() {
    use crate::gate::ui::window::{DEFENSES, MOVES, POWERS};
    for start in ["world", "world fight"] {
        let mut t = Table::with(start, Fill::Full, |_| {});
        opened(&mut t);
        let all = t.g.members();
        assert_eq!(all.len(), 4);
        let before = (lead(&t), t.g.turn, t.g.phase, t.g.ui.windows.place(HERE));
        for page in [BAG, SHEET, POWERS, MOVES, DEFENSES] {
            t.click(Id::Page(HERE, page));
            for (key, &person) in [Dik::F1, Dik::F2, Dik::F3, Dik::F4].into_iter().zip(&all) {
                t.key(key);
                t.frame();
                assert_eq!(shown(&t), person, "{start}, page {page}, {key:?}");
                assert_eq!(t.g.ui.windows.get(HERE).map(|w| w.page), Some(page));
                assert_eq!(
                    (lead(&t), t.g.turn, t.g.phase, t.g.ui.windows.place(HERE)),
                    before
                );
            }
        }
    }
}
#[test]
fn bag_uses_the_players_rebound_party_key() {
    use crate::gate::keys::Bind;
    let mut t = world(Fill::Full, |_| {});
    t.g.keys.listen = Some((Bind::Person2, 0));
    t.g.try_key(Dik::F6, true);
    assert_eq!(t.g.keys.lookup(Dik::F6), Some(Bind::Person2));
    let before = shown(&t);
    t.key(Dik::F2);
    t.frame();
    assert_eq!(shown(&t), before);
    t.key(Dik::F6);
    t.frame();
    assert_eq!(shown(&t), t.g.members()[1]);
}
#[test]
fn the_tabs_and_the_cross() {
    let mut t = world(Fill::Plain, |_| {});
    t.over(Id::Close(HERE));
    t.push(LEFT);
    assert!(!is_open(&t));
    t.wait(400);
    opened(&mut t);
    // A page that has not come over opens as it always did.
    t.click(Id::Page(HERE, SHEET));
    let page = t.g.ui.windows.get(HERE).map(|w| w.page);
    assert!(page == Some(SHEET) || t.g.panel == Panel::Sheet, "{page:?}");
}
#[test]
fn the_party_can_shrink_behind_the_window() {
    let mut t = world(Fill::Full, |_| {});
    t.click(face(2));
    assert_ne!(shown(&t), lead(&t));
    let it = place(&t, Slot::Main);
    t.click(it);
    assert!(listed(&t));
    alone(&mut t.g);
    t.wait(100);
    assert_eq!(shown(&t), lead(&t));
    assert!(is_open(&t) && !listed(&t));
    t.spot(face(0));
    assert!(t.g.ui.spots.iter().all(|s| s.id != face(1)));
}
#[test]
fn somebody_who_lies_on_the_ground_can_be_looked_at() {
    let mut t = Table::with("world fight", Fill::Full, |g| {
        g.units[1].f.wounds = 7;
        g.units[1].f.aggravated = 7;
    });
    opened(&mut t);
    t.click(face(1));
    let it = place(&t, Slot::Main);
    t.click(it);
    assert!(listed(&t) && rows(&t) > 0);
    t.rest(NICHE);
    let health = line(&mut t, "Health");
    assert!(health.iter().any(|w| w.starts_with("0 /")), "{health:?}");
}

// --- the figure -----------------------------------------------------------------
#[test]
fn the_figure_turns_by_hand_wheel_and_keys() {
    let mut t = world(Fill::Plain, |_| {});
    let start = t.g.hud.yaw;
    let [x, y] = t.middle(NICHE);
    t.carry(NICHE, [x + 40., y]);
    let turned = t.g.hud.yaw;
    assert_ne!(turned, start, "it follows the pointer");
    t.frame();
    assert_eq!(t.g.hud.yaw, turned, "and rests with it");
    t.release();
    t.wait(100);
    assert_eq!(t.g.hud.yaw, turned);
    t.over(NICHE);
    t.frame();
    t.wheel(1.);
    t.frame();
    let wheeled = t.g.hud.yaw;
    assert_ne!(wheeled, turned, "the wheel");
    t.key(Dik::RIGHT);
    assert_ne!(t.g.hud.yaw, wheeled, "an arrow key");
    t.key(Dik::LEFT);
    assert!((t.g.hud.yaw - wheeled).abs() < 0.01);
    assert_eq!(t.g.hud.anchor, None, "the camera stays");
    assert!(is_open(&t));
}

// --- a worn place ---------------------------------------------------------------
#[test]
fn a_better_blade_of_somebody_else_in_two_clicks() {
    let mut t = world(Fill::Plain, |_| {});
    let blade = better(&mut t);
    let me = lead(&t);
    let saves = t.g.shelf.saves;
    let it = place(&t, Slot::Main);
    t.click(it);
    let all = t.g.wearable(me, Slot::Main);
    let his = Holder::Person(Person::Wilhem);
    let n = all
        .iter()
        .position(|c| c.owner == his && c.cell.item == blade);
    let row = Id::Row(List::Fits, n.expect("in the list") as u32);
    t.click(row);
    assert_eq!(on(&t, me, Slot::Main), Some(blade), "{}", t.g.note);
    assert_eq!(t.g.shelf.saves, saves + 1);
    // What the line promised is what the fight will use.
    let now = t.g.wearable(me, Slot::Main);
    assert!(now[0].on);
    assert_eq!(now[0].now, all[n.unwrap()].then);
}
#[test]
fn the_list_opens_and_closes() {
    let mut t = world(Fill::Full, |_| {});
    let main = place(&t, Slot::Main);
    t.click(main);
    assert!(listed(&t) && rows(&t) > 1);
    t.click(main);
    assert!(!listed(&t), "the same place again");
    t.click(main);
    t.click(SHUT);
    assert!(!listed(&t), "its cross");
    t.click(main);
    let body = place(&t, Slot::Body);
    t.click(body);
    assert!(listed(&t), "another place shows its own list");
    t.click(Id::Title(HERE));
    assert!(!listed(&t), "a press beside it");
    t.click(main);
    assert!(listed(&t) && is_open(&t));
    t.key(Dik::ESCAPE);
    assert!(is_open(&t), "Esc does not close both");
    assert!(!listed(&t) && is_open(&t), "Esc: first the list");
    t.key(Dik::ESCAPE);
    assert!(!is_open(&t), "then the window");
    assert_eq!(t.g.panel, Panel::World);
}
#[test]
fn two_clicks_in_one_picture_leave_the_bag_ready() {
    let mut t = world(Fill::Plain, |_| {});
    let me = lead(&t);
    let held = on(&t, me, Slot::Main).unwrap();
    let weapon = place(&t, Slot::Main);
    t.over(weapon);
    for _ in 0..2 {
        t.button(LEFT, true);
        t.button(LEFT, false);
    }
    t.frame();
    t.wait(FRAME * 2);
    assert_eq!(on(&t, me, Slot::Main), None, "{}", t.g.note);
    assert!(!listed(&t), "the chooser covered the removed weapon");
    let _ = thing(&t, me, |i| i == held);
}
#[test]
fn a_double_click_takes_off_and_puts_on() {
    let mut t = world(Fill::Plain, |_| {});
    let me = lead(&t);
    let had = on(&t, me, Slot::Main).expect("he holds something");
    let it = place(&t, Slot::Main);
    t.over(it);
    t.push(LEFT);
    t.push(LEFT);
    t.wait(DOUBLE as u32 + FRAME);
    assert_eq!(on(&t, me, Slot::Main), None, "{}", t.g.note);
    assert!(!listed(&t), "no list was wanted");
    let it = thing(&t, me, |i| i == had);
    t.over(it);
    t.push(LEFT);
    t.push(LEFT);
    t.wait(DOUBLE as u32 + FRAME);
    assert_eq!(on(&t, me, Slot::Main), Some(had), "{}", t.g.note);
}
#[test]
fn a_thing_is_dragged_on_and_off() {
    let mut t = world(Fill::Full, |_| {});
    let me = lead(&t);
    let it = weapon(&t);
    let grid = own(&t.g);
    let Id::Cell(_, n) = it else { unreachable!() };
    let key = t.g.items_order(grid)[usize::from(n)];
    // The wrong place refuses it and says why.
    let boots = t.middle(place(&t, Slot::Feet));
    t.g.sound.voices = Default::default();
    t.carry(it, boots);
    t.release();
    assert!(!t.g.items_cell(grid, key).unwrap().worn);
    assert_eq!(t.g.note, "That does not fit there.");
    assert_eq!(t.g.sound.voices.waits(), Some(Line::Misfit));
    let hand = t.middle(place(&t, Slot::Main));
    t.carry(it, hand);
    t.release();
    assert_eq!(t.g.items_worn(me, Slot::Main), Some(key), "{}", t.g.note);
    // Back into the bag.
    let free = t.middle(Id::Cell(grid, 10));
    t.carry(place(&t, Slot::Main), free);
    t.release();
    assert_eq!(t.g.items_worn(me, Slot::Main), None, "{}", t.g.note);
    // Several at once are not worn.
    several(&mut t);
    let hand = t.middle(place(&t, Slot::Main));
    t.carry(Id::Cell(grid, 4), hand);
    t.release();
    assert_eq!(t.g.items_worn(me, Slot::Main), None);
    assert_eq!(t.g.note, "Drag one item to equip it.");
}
#[test]
fn what_cannot_be_worn_says_why() {
    let mut t = world(Fill::Full, |_| {});
    // The storage is far away.
    let me = lead(&t);
    let it = place(&t, Slot::Main);
    t.click(it);
    let all = t.g.wearable(me, Slot::Main);
    let far = all.iter().position(|c| c.owner == Holder::Storage).unwrap();
    let why = all[far].reason.clone().expect("not from here");
    let row = Id::Row(List::Fits, far as u32);
    let at = t.middle(Id::Row(List::Fits, 0));
    t.to(at);
    for _ in 0..60 {
        // A clipped sliver at the edge can scroll out again while the
        // wheel settles. Wait for the text and the reason to fit.
        if t.g.ui.spots.iter().any(|s| s.id == row && s.rect[3] >= 32.) {
            break;
        }
        t.wheel(-1.);
        t.wait(100);
    }
    t.wait(300);
    assert_eq!(t.spot(row).off.as_deref(), Some(&*why));
    let before = on(&t, me, Slot::Main);
    t.click(row);
    assert_eq!(t.g.note, why);
    assert_eq!(on(&t, me, Slot::Main), before);
}
#[test]
fn in_a_fight_everything_can_be_seen() {
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    opened(&mut t);
    let me = lead(&t);
    let it = place(&t, Slot::Main);
    t.click(it);
    let all = t.g.wearable(me, Slot::Main);
    let mine = |c: &crate::gate::transfer::Choice| c.owner == Holder::Person(me);
    assert!(all.iter().any(mine));
    let n = all
        .iter()
        .position(|c| mine(c) && !c.on && c.reason.is_none());
    t.click(Id::Row(List::Fits, n.unwrap() as u32));
    assert_eq!(on(&t, me, Slot::Main), Some(all[n.unwrap()].cell.item));
    // Somebody else's things stay where they are.
    t.click(face(1));
    let who = shown(&t);
    let grid = Grid::Bag(who);
    let before = t.g.items_order(grid);
    if let Some(first) = before
        .iter()
        .position(|k| t.g.items_cell(grid, *k).is_some_and(|c| !c.worn))
    {
        t.over(Id::Cell(grid, first as u16));
        t.push(LEFT);
        t.push(LEFT);
        assert_eq!(t.g.items_order(grid), before);
        assert!(!t.g.note.is_empty());
    }

    // The turn of a foe: the window opens, shows all and holds the fight.
    let mut t = Table::with("world fight", Fill::Full, |_| {});
    t.g.order = vec![t.g.team(), 0];
    t.g.phase = Phase::Enemy;
    t.g.timer = 300;
    opened(&mut t);
    assert!(is_open(&t));
    let before = t.g.timer;
    let it = place(&t, Slot::Main);
    t.click(it);
    assert!(listed(&t));
    let me = shown(&t);
    let had = on(&t, me, Slot::Main);
    let all = t.g.wearable(me, Slot::Main);
    let other = all.iter().position(|c| !c.on).unwrap();
    t.click(Id::Row(List::Fits, other as u32));
    assert_eq!(on(&t, me, Slot::Main), had, "not on their turn");
    assert!(!t.g.note.is_empty());
    assert_eq!(t.g.timer, before, "they wait");
}

// --- the numbers ----------------------------------------------------------------
#[test]
fn the_numbers_show_what_would_change_and_keep_their_word() {
    // Large enough to see the armour without scrolling.
    let mut t = Table::shaped("world", Fill::Full, ((1920, 1080), 100), |_| {});
    opened(&mut t);
    let me = lead(&t);
    let grid = own(&t.g);
    let still = line(&mut t, "Soak");
    assert_eq!(still.len(), 1, "{still:?}");
    // The first armour that changes the soak.
    let all = t.g.items_order(grid);
    let mut found = None;
    for (n, k) in all.iter().enumerate() {
        let cell = t.g.items_cell(grid, *k).unwrap();
        let id = Id::Cell(grid, n as u16);
        let seen = t.g.ui.spots.iter().any(|s| s.id == id);
        if cell.worn || !seen || cell.item.slot() != Some(Slot::Body) {
            continue;
        }
        t.over(id);
        t.wait(60);
        let both = line(&mut t, "Soak");
        // The tooltip says the same two numbers.
        let key = t.g.items_order(grid)[n];
        let tip = t.g.thing_tip(grid, key, false).unwrap();
        for r in &tip.rows {
            if let Row::Compare {
                label, now, then, ..
            } = r
                && ["Initiative", "Soak"].contains(&&**label)
            {
                let name = label.as_str();
                assert_eq!(line(&mut t, name), [now.clone(), then.clone()]);
            }
        }
        if both.len() == 2 {
            found = Some((id, both));
            break;
        }
    }
    let (id, both) = found.expect("an armour that changes the soak");
    // Away from it, the old number stands again.
    t.over(NICHE);
    t.wait(60);
    assert_eq!(line(&mut t, "Soak"), still);
    // The same while it is carried, and after that it has come true.
    let to = t.middle(place(&t, Slot::Body));
    t.carry(id, to);
    assert_eq!(line(&mut t, "Soak"), both);
    t.release();
    assert!(on(&t, me, Slot::Body).is_some());
    t.over(NICHE);
    t.wait(60);
    let now = line(&mut t, "Soak");
    assert_eq!(now.len(), 1);
    let number = |s: &str| s.split_whitespace().next().map(str::to_owned);
    assert_eq!(number(&now[0]), number(&both[1]), "{both:?} became {now:?}");
}
/// For every place: what the list promises is what the rules say afterwards.
#[test]
fn every_line_of_the_list_keeps_its_word() {
    use Slot::*;
    let mut seen = 0;
    for slot in [Head, Neck, Body, Hands, Main, Off, Ranged, Ring, Feet] {
        for nth in 0..3 {
            let mut t = world(Fill::Full, |_| {});
            let me = lead(&t);
            let it = place(&t, slot);
            t.click(it);
            let all = t.g.wearable(me, slot);
            let free =
                |c: &(usize, &crate::gate::transfer::Choice)| !c.1.on && c.1.reason.is_none();
            let Some((n, c)) = all.iter().enumerate().filter(free).nth(nth) else {
                continue;
            };
            let row = Id::Row(List::Fits, n as u32);
            if t.g.ui.spots.iter().all(|s| s.id != row) {
                continue;
            }
            t.click(row);
            assert_eq!(t.g.items_worn(me, slot), Some(c.cell.key()), "{}", t.g.note);
            assert_eq!(t.g.wearable(me, slot)[0].now, c.then, "{slot:?} {nth}");
            seen += 1;
        }
    }
    assert!(seen > 12, "only {seen}");
}

// --- many things ----------------------------------------------------------------
#[test]
fn five_things_go_to_a_companion_in_four_clicks() {
    let mut t = world(Fill::Full, |_| {});
    let grid = own(&t.g);
    let to = Person::Wilhem;
    let from = run(&t, grid, 5, Some(to));
    let keys = t.g.items_order(grid)[usize::from(from)..][..5].to_vec();
    let saves = t.g.shelf.saves;
    mark(&mut t, grid, from, from + 4); // two clicks
    t.menu(Id::Cell(grid, from + 2)); // the third
    choose(&mut t, "Give to", Some(to.name())); // the fourth
    let now = t.g.items_order(grid);
    assert!(keys.iter().all(|k| !now.contains(k)), "{}", t.g.note);
    let his = t.g.items_order(Grid::Bag(to));
    t.click(face(1));
    let his = if his.is_empty() {
        t.g.items_order(Grid::Bag(to))
    } else {
        his
    };
    assert!(keys.iter().all(|k| his.contains(k)));
    assert_eq!(t.g.shelf.saves, saves + 1, "one move, one save");
}
#[test]
fn ten_things_go_to_the_storage_at_once() {
    let mut t = world(Fill::Full, |g| {
        g.campaign.journey.room = crate::gate::prague::Room::Refuge;
    });
    let grid = own(&t.g);
    let from = run(&t, grid, 10, None);
    let all = t.g.items_order(grid);
    let keys = &all[usize::from(from)..][..10];
    let saves = t.g.shelf.saves;
    mark(&mut t, grid, from, from + 9);
    t.over(Id::Cell(grid, from + 1));
    t.frame();
    t.key(Dik::Z);
    let now = t.g.items_order(grid);
    assert!(keys.iter().all(|k| !now.contains(k)), "{}", t.g.note);
    assert_eq!(t.g.shelf.saves, saves + 1);
    // One key brings all of them back.
    t.chord(Dik::LCONTROL, Dik::Z);
    assert_eq!(t.g.items_order(grid), all, "{}", t.g.note);
}
#[test]
fn a_thing_goes_to_a_face_of_the_window() {
    let mut t = world(Fill::Plain, |_| {});
    hand_to(&mut t.g, Person::Christof, Item::Minor, 3);
    t.frame();
    let me = lead(&t);
    let it = thing(&t, me, |i| i == Item::Minor);
    let his = |t: &Table| {
        t.g.campaign
            .count_in(Holder::Person(Person::Wilhem), Item::Minor)
    };
    let before = his(&t);
    let to = t.middle(Id::Face(Person::Wilhem));
    t.carry(it, to);
    t.release();
    assert!(his(&t) > before, "{}", t.g.note);
}

// --- the work of the old bench ----------------------------------------------------
#[test]
fn five_jewels_become_one() {
    // Further on in the story there are finer jewels.
    let mut t = world(Fill::Plain, |g| {
        g.campaign.journey.room = crate::gate::prague::Room::Refuge;
    });
    let me = lead(&t);
    let stones = Item::STONES.iter().copied();
    let mut good = stones.filter(|&i| {
        hand_to(&mut t.g, me, i, 5);
        let ok = t.g.sheet_of(0).recipe(i).is_ok();
        for _ in 0..5 {
            t.g.campaign.bag.take(i);
        }
        ok
    });
    let gem = good.next().expect("a jewel that can be recut here");
    drop(good);
    hand_to(&mut t.g, me, gem, 4);
    t.frame();
    let it = thing(&t, me, |i| i == gem);
    t.menu(it);
    let row = row_of(&t, "Recut five");
    assert_eq!(row.off.as_deref(), Some("Requires five loose copies"));
    t.key(Dik::ESCAPE);
    hand_to(&mut t.g, me, gem, 1);
    t.frame();
    let new = t.g.sheet_of(0).recipe(gem).unwrap();
    let mine = Holder::Person(me);
    let (had, saves) = (t.g.campaign.count_in(mine, new), t.g.shelf.saves);
    t.menu(it);
    choose(&mut t, "Recut five", Some(new.name()));
    assert_eq!(t.g.campaign.count_in(mine, gem), 0, "{}", t.g.note);
    assert_eq!(t.g.campaign.count_in(mine, new), had + 1);
    assert_eq!(t.g.shelf.saves, saves + 1);
    assert!(is_open(&t));
    // Anything else has no such line.
    let it = thing(&t, me, |i| !i.is_stone());
    t.menu(it);
    let menu = t.g.ui.menu.as_ref().unwrap();
    assert!(menu.rows.iter().all(|r| r.text != "Recut five"));
}
/// Everything a thing can do stands in its menu, possible or not.
#[test]
fn the_menu_names_every_operation() {
    let mut t = world(Fill::Full, |_| {});
    let it = weapon(&t);
    t.menu(it);
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let names: Vec<&str> = menu.rows.iter().map(|r| r.text.as_str()).collect();
    for name in [
        "Equip",
        "Compare",
        "Split",
        "Give to",
        "To storage",
        "Drop",
        "Mark as ware",
        "Favourite",
        "Put on the bar",
        "Examine",
    ] {
        assert!(names.contains(&name), "{name} is not in {names:?}");
    }
    // Every line that is grey has its reason.
    for name in ["Split", "Put on the bar"] {
        let why = row_of(&t, name).off;
        assert!(
            why.as_ref().is_some_and(|w| !w.is_empty()),
            "{name} {why:?}"
        );
    }
}

// --- beside the window ------------------------------------------------------------
#[test]
fn the_game_goes_on_beside_the_window() {
    let mut t = world(Fill::Full, |_| {});
    let first = lead(&t);
    let second = t.g.members()[1];
    t.key(Dik::F2);
    t.frame();
    assert_eq!((lead(&t), shown(&t)), (first, second));
    assert!(is_open(&t) && t.g.world_runs());
    t.key(Dik::ESCAPE);
    t.frame();
    assert!(!is_open(&t));
    t.key(Dik::F2);
    t.frame();
    assert_eq!(lead(&t), second);

    let mut t = Table::duel();
    opened(&mut t);
    let n = t.ready_place();
    t.g.timer = 5_000;
    t.key(Dik(2 + n));
    assert!(t.g.queue.waiting(), "a number key reached the bar");

    // The right part of the picture stays free for the scene.
    let mut t = Table::shaped("world", Fill::Full, ((1920, 1080), 100), |_| {});
    opened(&mut t);
    let [x, _, w, _] = t.spot(Id::Block(Surface::Win(HERE))).rect;
    assert!(x + w <= 1920. * 0.67, "{}", x + w);
}
/// Good, better, best: the garnet of a relic is not the only sign of it.
#[test]
fn a_rolled_piece_has_a_line_of_its_own() {
    let mut t = world(Fill::Full, |_| {});
    let me = lead(&t);
    let it = place(&t, Slot::Main);
    t.click(it);
    let all = t.g.wearable(me, Slot::Main);
    let fine = |c: &&crate::gate::transfer::Choice| {
        c.cell
            .piece
            .as_ref()
            .is_some_and(|p| p.quality == Quality::Relic)
    };
    let mut keys: Vec<_> = all.iter().map(|c| (c.owner, c.cell.key())).collect();
    assert!(all.iter().any(|c| fine(&c)));
    let many = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), many, "no copy twice");
}
