//! The bar under a real hand: every event goes through the kit to the view and
//! back, and the picture is the one the player would see.
use super::*;
use crate::gate::bar::Tile;
use crate::gate::{
    Handle,
    inventory::Slot,
    party::Person,
    ui::{
        Ui,
        carry::{Load, Verdict},
        check::stage::{self, Fill, Stage},
        flow::{Game, Out},
        gesture::{Mods, Motion, Ms, Sample, Side},
        hotbar::Cost,
        look,
        menu::{Does, Line},
        pick::Picked,
        screen::{
            hand,
            place::Part,
            shots::{AWAY, draw_with},
        },
        spot::{Grid, Key, Point, Spots},
        tip::{Tip, Tone},
        view::Show,
    },
};
use bar::{GROUND, LOCK, MINUS, PLATE, PLUS};
use render::ui2d::soft::Picture;

/// What the joined game answers for the bar.
struct Rules<'g>(&'g Gate);
impl Game for Rules<'_> {
    fn worn(&self, _: Person, _: Slot) -> Option<Key> {
        None
    }
    fn order(&self, _: Grid) -> Vec<Key> {
        vec![]
    }
    fn count(&self, _: Grid, _: Key) -> u16 {
        0
    }
    fn verdict(&self, load: Load, picked: &Picked, onto: Id) -> Verdict {
        bar::verdict(self.0, load, picked, onto).unwrap_or(Verdict::No("Not here.".into()))
    }
    fn menu(&self, id: Id, _: &Picked) -> Option<(String, Vec<Line>)> {
        bar::menu(self.0, id)
    }
    fn tip(&self, id: Id, long: bool) -> Option<Tip> {
        bar::tip(self.0, id, long)
    }
    fn load(&self, id: Id) -> Option<Load> {
        bar::load(id)
    }
    fn held(&self, load: Load, _: &Picked) -> look::Held {
        let Load::Bar(n) = load else {
            return Default::default();
        };
        let icon = self.0.face(self.0.bar_picture()[usize::from(n)]).2;
        look::Held {
            icons: [Some((icon, Tone::default())), None, None],
            count: 1,
        }
    }
}

struct Desk {
    stage: Stage,
    g: Gate,
    h: Handle,
    ui: Ui,
    at: Point,
    now: Ms,
}
impl Desk {
    fn new(stage: Stage, window: &str, pixels: (u32, u32), fill: Fill) -> Self {
        let open = stage::WINDOWS.iter().find(|w| w.0 == window).unwrap().1;
        let (mut g, h) = stage::open(open, pixels, fill);
        g.settings.interface_size = 100;
        g.settings.locked = true;
        g.settings.rows = 2;
        g.keys.places = true;
        g.sync_bar();
        let mut desk = Self {
            stage,
            g,
            h,
            ui: Ui::default(),
            at: AWAY,
            now: 1000,
        };
        desk.see();
        desk
    }
    fn fight(pixels: (u32, u32)) -> Self {
        Self::new(Stage::bare(), "world fight", pixels, Fill::Full)
    }
    fn dock(&self) -> Dock {
        let screen = self.g.arranged(self.g.display.pixels);
        Dock::of(&self.g, screen.at(Part::Dock))
    }
    /// One picture, as the joined screen makes it.
    fn see(&mut self) {
        self.now += 100;
        let hot = self.ui.hit(self.at).id;
        // The game's own way in, so that a drag is read here as it is there.
        let load = self
            .ui
            .carry
            .as_ref()
            .map(|c| (c.load, &self.ui.picked, hot));
        hand::prepare(&mut self.g, &mut self.ui.screen, Some(hot), load, self.at);
        let screen = self.g.arranged(self.g.display.pixels);
        let unit = self.ui.unit.scale;
        let dock = screen.at(Part::Dock).rect.map(|n| n / unit);
        let rules = Rules(&self.g);
        let images = &mut self.stage.images;
        let (at, now) = (self.at, self.now);
        let spots: Spots = draw_with(images, &self.g, &mut self.ui, at, now, |p| {
            p.overlay(&rules, &[dock]);
        });
        self.ui.drawn(spots, now, &rules);
    }
    fn feed(&mut self, what: Motion, shift: bool) {
        let mods = Mods {
            shift,
            ..Mods::default()
        };
        let s = Sample {
            what,
            at: self.at,
            ms: self.now,
            mods,
        };
        for out in self.ui.feed(s, &Rules(&self.g)) {
            let does = match out {
                Out::Touch(t) => bar::touch(&self.g, &mut self.ui.screen, &t),
                Out::Drop { load, onto, .. } => hand::drop(
                    &self.g,
                    &mut self.ui.screen,
                    load,
                    &self.ui.picked,
                    onto,
                    self.at,
                ),
                _ => None,
            };
            if let Some(Does::Act(a)) = does {
                self.g.act(&self.h, a);
            }
        }
        self.see();
    }
    fn over(&mut self, id: Id) {
        let [x, y, w, h] = self.rect(id);
        self.to([x + w / 2., y + h / 2.]);
    }
    fn to(&mut self, at: Point) {
        self.at = at;
        self.feed(Motion::Move, false);
    }
    fn press(&mut self, side: Side) {
        self.feed(Motion::Down(side), false);
        self.feed(Motion::Up(side), false);
        // Slower than a double click.
        self.now += 1000;
        self.see();
    }
    fn click(&mut self, id: Id) {
        self.over(id);
        self.press(Side::Left);
    }
    fn rect(&self, id: Id) -> Rect {
        let spot = self.ui.spot(id);
        spot.unwrap_or_else(|| panic!("{id:?} is not in the picture"))
            .rect
    }
    fn view(&self) -> View {
        bar::view(&self.g, &self.ui.screen)
    }
    fn wait(&mut self, ms: Ms) {
        self.now += ms;
        self.see();
        self.see();
    }
}

#[test]
fn only_the_bar_itself_grows() {
    for pixels in [(1920, 1080), (1280, 720), (2560, 1600)] {
        let mut d = Desk::fight(pixels);
        let fixed: Vec<Id> = [LOCK, PLUS, MINUS]
            .into_iter()
            .chain((0..6).map(bar::tab))
            .collect();
        let places = |d: &Desk| fixed.iter().map(|&id| d.rect(id)).collect::<Vec<_>>();
        let (before, ground) = (places(&d), d.rect(GROUND));
        for rows in 3..=4 {
            d.click(PLUS);
            assert_eq!(d.view().rows, rows);
            assert_eq!(places(&d), before, "{pixels:?}");
            let now = d.rect(GROUND);
            assert!(now[1] < ground[1] && now[3] > ground[3]);
            assert!((now[1] + now[3] - ground[1] - ground[3]).abs() <= 1.);
            assert!(d.ui.spot(Id::Bar(14 * rows - 1)).is_some());
        }
        assert!(d.ui.spot(PLUS).unwrap().off.is_some());
        d.click(MINUS);
        assert_eq!(d.view().rows, 3);
        assert!(d.ui.spot(Id::Bar(42)).is_none());
    }
}

#[test]
fn a_click_presses_the_cell_that_is_seen() {
    let mut d = Desk::fight((1920, 1080));
    d.g.settings.rows = 4;
    d.see();
    let dock = d.dock();
    for n in 0..56 {
        let [x, y, w, h] = dock.group.at(Spot::Cell(n));
        for at in [[x, y], [x + w / 2., y + h / 2.], [x - 1.5, y + h - 1.]] {
            let id = d.ui.hit(at).id;
            assert!(id == Id::Bar(n) || id == bar::more(n), "{n} {id:?}");
        }
    }
    // The gap before the powers belongs to the divider alone.
    let [x, y, w, h] = dock.group.at(Spot::Divider(0));
    assert_eq!(d.ui.hit([x + w / 2., y + h / 3.]).id, Id::Divider(0));
}

#[test]
fn the_lock_opens_and_a_thing_is_carried_over() {
    let mut d = Desk::fight((1920, 1080));
    let was: Vec<_> = d.view().cells.iter().map(|c| c.tile).collect();
    let carry = |d: &mut Desk, from: u8, to: u8| {
        d.over(Id::Bar(from));
        d.feed(Motion::Down(Side::Left), false);
        d.over(Id::Bar(to));
        d.over(Id::Bar(to));
    };
    carry(&mut d, 1, 3);
    d.feed(Motion::Up(Side::Left), false);
    assert_eq!(
        d.view().cells.iter().map(|c| c.tile).collect::<Vec<_>>(),
        was
    );
    d.click(LOCK);
    assert!(!d.view().locked);
    carry(&mut d, 1, 3);
    let seen = d.view();
    assert!(seen.preview, "the result shows before the drop");
    assert_eq!(seen.cells[3].tile, was[1]);
    d.feed(Motion::Up(Side::Left), false);
    let after = d.view();
    assert!(!after.preview);
    let tiles = |v: &View| v.cells.iter().map(|c| c.tile).collect::<Vec<_>>();
    assert_eq!(tiles(&after), tiles(&seen));
    // Out into the world: the place stays empty.
    d.over(Id::Bar(3));
    d.feed(Motion::Down(Side::Left), false);
    d.to([960., 300.]);
    d.to([962., 300.]);
    d.feed(Motion::Up(Side::Left), false);
    assert_eq!(d.view().cells[3].icon, None);
}

/// A grey thing keeps its place against nothing: the new one goes in, and the
/// corner of a cell takes and gives like the rest of it.
#[test]
fn grey_cells_and_corners_take_and_give_like_every_other() {
    let mut d = Desk::fight((1920, 1080));
    d.click(LOCK);
    let v = d.view();
    let grey = v.cells.iter().position(|c| c.off.is_some()).unwrap() as u8;
    let thing = |n: &u8| v.cells[usize::from(*n)].tile != Tile::Gap && *n != grey;
    let from = (0..8).find(thing).unwrap();
    d.over(Id::Bar(from));
    d.feed(Motion::Down(Side::Left), false);
    d.over(Id::Bar(grey));
    d.over(Id::Bar(grey));
    d.feed(Motion::Up(Side::Left), false);
    let now = d.view();
    assert_eq!(
        now.cells[usize::from(grey)].tile,
        v.cells[usize::from(from)].tile
    );

    let n = now.cells.iter().position(|c| c.variants).unwrap() as u8;
    d.over(bar::more(n));
    let corner = d.at;
    d.feed(Motion::Down(Side::Left), false);
    d.to([corner[0] - 20., corner[1] - 60.]);
    let load = d.ui.carry.as_ref().map(|c| c.load);
    assert_eq!(load, Some(Load::Bar(n)));
    // On the way every corner belongs to its cell.
    let other = now.cells.iter().rposition(|c| c.variants).unwrap() as u8;
    let [x, y, w, _] = d.rect(Id::Bar(other));
    d.to([x + w - 6., y + 6.]);
    d.see();
    assert_eq!(d.ui.hit(d.at).id, Id::Bar(other));
    // Every corner has the bar as its owner, also those of the last row.
    for n in 0..56 {
        assert_eq!(hand::owner(bar::more(n)), Some(hand::Owner::Bar), "{n}");
    }
}

/// Closed, a full place sends the thing to a free one, and the words say so.
#[test]
fn a_closed_bar_says_where_the_thing_goes() {
    let mut d = Desk::fight((1920, 1080));
    d.click(LOCK);
    let gone = d.view().cells[0].tile;
    let Tile::Skill(plan) = gone else { panic!() };
    d.g.act(
        &d.h,
        crate::gate::Action::Bar(crate::gate::ui::hotbar::Edit::Clear(0)),
    );
    d.click(LOCK);
    let words = |place| match bar::verdict(&d.g, Load::Card(plan), &d.ui.picked, Id::Bar(place)) {
        Some(Verdict::Yes(words)) => words.to_string(),
        other => panic!("{other:?}"),
    };
    assert_eq!(words(0), "Put it here");
    assert_eq!(words(1), "It goes to the first free place");
}

#[test]
fn a_tooltip_never_covers_the_bar() {
    for pixels in [(1280, 720), (1920, 1080), (2560, 1600)] {
        let d = Desk::fight(pixels);
        let unit = d.ui.unit.scale;
        let area = [pixels.0, pixels.1].map(|n| n as f32 / unit);
        let screen = d.g.arranged(pixels);
        let dock = screen.at(Part::Dock).rect.map(|n| n / unit);
        for n in 0..28 {
            let spot = d.rect(Id::Bar(n)).map(|n| n / unit);
            let [_, y] = crate::gate::ui::tip::place(spot, [390., 300.], area, &[dock]);
            assert!(y >= 0. && y + 300. <= dock[1], "{pixels:?} {n}");
        }
    }
}

#[test]
fn a_pulled_divider_takes_its_cells_along() {
    let mut d = Desk::fight((1920, 1080));
    d.click(LOCK);
    let was = d.view().cuts;
    let [x, y, w, h] = d.dock().group.at(Spot::Divider(0));
    d.at = [x + w / 2., y + h / 3.];
    d.see();
    d.feed(Motion::Down(Side::Left), false);
    let step = d.rect(Id::Bar(1))[0] - d.rect(Id::Bar(0))[0];
    d.to([d.at[0] - step, d.at[1]]);
    d.to([d.at[0] - 1., d.at[1]]);
    assert_eq!(d.view().cuts, [was[0] - 1, was[1]]);
    let line = d.rect(Id::Divider(0));
    assert!(
        (line[0] + line[2] / 2. - (x + w / 2. - step)).abs() < 3.,
        "the line follows"
    );
    d.feed(Motion::Up(Side::Left), false);
    assert_eq!(d.view().cuts, [was[0] - 1, was[1]]);
}

/// Pulls a divider by whole columns: press on it, move, let go.
fn pull(d: &mut Desk, n: u8, columns: i32) {
    let step = d.rect(Id::Bar(1))[0] - d.rect(Id::Bar(0))[0];
    let [x, y, w, h] = d.dock().group.at(Spot::Divider(n));
    d.at = [x + w / 2., y + h / 3.];
    d.see();
    d.feed(Motion::Down(Side::Left), false);
    d.to([d.at[0] + columns as f32 * step, d.at[1]]);
    d.to([d.at[0] + 1., d.at[1]]);
    d.feed(Motion::Up(Side::Left), false);
}

#[test]
fn a_section_goes_from_one_column_to_two_and_back() {
    for pixels in [(1280, 720), (1920, 1080), (2560, 1600)] {
        let mut d = Desk::fight(pixels);
        d.click(LOCK);
        let [a, b] = d.view().cuts;
        // The powers, down to one column and out again.
        pull(&mut d, 0, i32::from(b - a) - 1);
        assert_eq!(d.view().cuts, [b - 1, b], "{pixels:?}");
        pull(&mut d, 0, -1);
        assert_eq!(d.view().cuts, [b - 2, b], "{pixels:?}");
        // The same with the items behind the other divider.
        let end = crate::gate::ui::hotbar::COLUMNS as u8;
        pull(&mut d, 1, i32::from(end - b) - 1);
        assert_eq!(d.view().cuts, [b - 2, end - 1], "{pixels:?}");
        pull(&mut d, 1, -1);
        assert_eq!(d.view().cuts, [b - 2, end - 2], "{pixels:?}");
    }
}

#[test]
fn the_plus_of_a_cell_opens_its_forms_by_either_button() {
    let mut d = Desk::fight((1920, 1080));
    let n = d.view().cells.iter().position(|c| c.variants).unwrap() as u8;
    for side in [Side::Left, Side::Right] {
        let armed = d.g.armed;
        d.over(bar::more(n));
        d.press(side);
        assert!(d.ui.menu.is_some(), "{side:?}");
        assert_eq!(d.g.armed, armed);
        d.ui.menu = None;
        d.wait(500);
    }
}

#[test]
fn every_page_and_filter_stands_below_the_bar() {
    for pixels in [(1280, 720), (1920, 1080), (3440, 1440)] {
        let mut d = Desk::fight(pixels);
        for n in 0..6 {
            d.click(bar::tab(n));
            assert!(d.view().tabs[usize::from(n)].on, "{pixels:?} {n}");
        }
        d.click(bar::tab(0));
        for toll in [
            Toll::Action,
            Toll::Move,
            Toll::Blood,
            Toll::Will,
            Toll::Arrows,
        ] {
            d.ui.screen.show = Show::Taking(toll);
            d.see();
            let (plate, last) = (d.rect(PLATE), d.rect(bar::tab(5)));
            let ground = d.rect(GROUND);
            assert!(plate[0] > last[0] + last[2]);
            assert!(plate[0] + plate[2] <= ground[0] + ground[2] + 1.);
        }
        d.click(PLATE);
        assert_eq!(d.view().plate, None);
    }
}

/// Every name of a cost is seen in full on its plate.
#[test]
fn the_name_of_a_filter_fits() {
    let mut d = Desk::fight((1280, 720));
    let dock = d.dock();
    let tray = dock.inside(dock.group.tray());
    let last = dock.at(Spot::Tab(5));
    let room = tray[0] + tray[2] - last[0] - last[2] - 4.;
    draw_with(&mut d.stage.images, &d.g, &mut d.ui, AWAY, 9000, |p| {
        for cost in [
            Cost::Action,
            Cost::Movement,
            Cost::Blood,
            Cost::Willpower,
            Cost::Arrows,
        ] {
            let need = p.bar_plate_wide(cost.label());
            assert!(need <= room, "{} {need} {room}", cost.label());
        }
    });
}

/// VTM_DATA and VTM_SHOTS as for `screen::shots`, VTM_PAGES a part of a name.
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn bar_shots() {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").expect("VTM_SHOTS"));
    let only = std::env::var("VTM_PAGES").unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    type Change = fn(&mut Desk);
    let open: Change = |d| {
        d.g.settings.rows = 4;
        d.g.settings.locked = false;
        d.see();
    };
    let page: fn(&mut Desk, u8) = |d, n| {
        d.click(bar::tab(n));
        d.at = AWAY;
        d.see();
    };
    let shots: [(&str, Fill, Change); 13] = [
        ("two-locked", Fill::Plain, |_| {}),
        ("four-open", Fill::Full, open),
        ("drag", Fill::Full, |d| {
            d.g.settings.rows = 4;
            d.g.settings.locked = false;
            d.see();
            d.over(Id::Bar(1));
            d.feed(Motion::Down(Side::Left), false);
            d.over(Id::Bar(18));
            d.over(Id::Bar(18));
        }),
        ("tab-1-all", Fill::Full, |_| {}),
        ("tab-2-moves", Fill::Full, |_| {}),
        ("tab-3-defense", Fill::Full, |_| {}),
        ("tab-4-powers", Fill::Full, |_| {}),
        ("tab-5-custom", Fill::Full, |_| {}),
        ("tab-6-items", Fill::Full, |_| {}),
        ("filter-blood", Fill::Full, |d| {
            d.ui.screen.show = Show::Taking(Toll::Blood);
        }),
        ("tip", Fill::Full, |d| {
            d.over(Id::Bar(0));
            d.wait(1500);
        }),
        ("menu", Fill::Full, |d| {
            d.over(Id::Bar(0));
            d.press(Side::Right);
        }),
        ("divider", Fill::Full, |d| {
            d.g.settings.locked = false;
            d.see();
            let [x, y, w, h] = d.dock().group.at(Spot::Divider(0));
            d.at = [x + w / 2., y + h / 3.];
            d.see();
            d.feed(Motion::Down(Side::Left), false);
            d.to([x - 2. * h / 2., d.at[1]]);
            d.to([x - 2. * h / 2., d.at[1] + 1.]);
        }),
    ];
    let mut stage = Stage::installed();
    for (name, fill, change) in shots {
        for pixels in [(2560, 1600), (1280, 720)] {
            let name = format!("bar-{name}-{}x{}", pixels.0, pixels.1);
            if !name.contains(&only) {
                continue;
            }
            let aims = name.contains("two-locked");
            let window = if aims {
                "targeting strike"
            } else {
                "world fight"
            };
            let mut d = Desk::new(stage, window, pixels, fill);
            change(&mut d);
            if let Some(n) = name.strip_prefix("bar-tab-") {
                page(&mut d, n.as_bytes()[0] - b'1');
            }
            d.see();
            d.see();
            let (frame, textures) = d.stage.images.kit().0.hand_over();
            let (w, h) = frame.size();
            let mut img = Picture::filled(w, h, 0xff3a_3a34);
            img.paint(frame, textures);
            let rgb = |[x, y, w, h]: [usize; 4]| -> Vec<u8> {
                (y..y + h)
                    .flat_map(|row| {
                        let from = (row * img.width as usize + x) * 4;
                        img.rgba[from..from + w * 4]
                            .chunks_exact(4)
                            .flat_map(|p| [p[0], p[1], p[2]])
                    })
                    .collect()
            };
            // The lower part of the screen, where the bar and its tooltips are.
            let (wide, high) = (
                w * 7 / 10,
                h * if name.contains("tip") { 14 } else { 9 } / 20,
            );
            let part = [(w - wide) / 2, h - high, wide, high].map(|n| n as usize);
            let png = vtm_trace::writer::encode_png_rgb(wide, high, &rgb(part)).unwrap();
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
            stage = d.stage;
        }
    }
}
