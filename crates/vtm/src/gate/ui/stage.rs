//! A stage for tests: runs the whole kit without a graphics card and without a
//! level. Time is given, never measured. A toy game with a few bags answers the
//! questions of the kit; every surface is drawn by a function.
mod scripts;
mod storm;

use super::{
    Ui, ask,
    carry::{Load, Verdict},
    field::Stroke,
    flow::{Game, Order, Out, Verb},
    gesture::{Mods, Motion, Ms, Sample, Side},
    look::Held,
    menu::{Does, Line},
    pick::Picked,
    spot::{Button, Field, Grid, Id, Key, Point, Rect, Spots, Surface, Track, Traits, Unit},
    tip::{Row, Tip, Tone},
    window::{BAG, POWERS, Win},
};
use crate::gate::{
    Action,
    inventory::{Item, Slot},
    party::Person,
};

pub const PARTY: [Person; 4] = [
    Person::Christof,
    Person::Wilhem,
    Person::Serena,
    Person::Erik,
];
pub const BODY: Grid = Grid::Found(7);

/// Bags with things and their counts, in place of the real game.
#[derive(Clone, Debug, Default)]
pub struct Toy {
    pub bags: Vec<(Grid, Vec<(Key, u16)>)>,
    /// Shows every grid the other way round.
    pub sorted: bool,
}
impl Toy {
    pub fn new() -> Self {
        let pieces = |from: u64, n: u64| (from..from + n).map(|i| (Key::Exact(i), 1));
        let mut own: Vec<_> = pieces(100, 11).collect();
        own.insert(0, (Key::Kind(Item::ALL[0]), 12));
        let mut bags = vec![
            (Grid::Bag(Person::Christof), own),
            (Grid::Worn(Person::Christof), pieces(50, 3).collect()),
            (BODY, pieces(200, 30).collect()),
            (Grid::Storage, pieces(300, 40).collect()),
        ];
        bags.extend(PARTY[1..].iter().map(|p| (Grid::Bag(*p), vec![])));
        Self {
            bags,
            sorted: false,
        }
    }
    pub fn all(&self, grid: Grid) -> &[(Key, u16)] {
        let bag = self.bags.iter().find(|(g, _)| *g == grid);
        bag.map_or(&[], |(_, b)| b)
    }
    fn bag(&mut self, grid: Grid) -> Option<&mut Vec<(Key, u16)>> {
        self.bags.iter_mut().find(|b| b.0 == grid).map(|b| &mut b.1)
    }
    fn give(&mut self, keys: &[Key], from: Grid, to: Grid, count: Option<u16>) {
        if from == to || self.bag(to).is_none() {
            return;
        }
        for key in keys {
            let Some(bag) = self.bag(from) else { return };
            let Some(i) = bag.iter().position(|b| b.0 == *key) else {
                continue;
            };
            let n = count.unwrap_or(bag[i].1).min(bag[i].1);
            bag[i].1 -= n;
            bag.retain(|b| b.1 > 0);
            if let Some(to) = self.bag(to) {
                match to.iter_mut().find(|b| b.0 == *key) {
                    Some(b) => b.1 += n,
                    None => to.push((*key, n)),
                }
            }
        }
    }
    /// An invented look for a thing: its picture and how good it is.
    pub fn looks(key: Key) -> (&'static str, Tone) {
        let n = match key {
            Key::Kind(item) => Item::ALL.iter().position(|i| *i == item).unwrap_or(0),
            Key::Exact(n) => n as usize,
        };
        let tones = [
            Tone::Common,
            Tone::Common,
            Tone::Fine,
            Tone::Rare,
            Tone::Epic,
        ];
        (
            Item::ALL[n % Item::ALL.len()].icon(),
            tones[n % tones.len()],
        )
    }
    fn key(&self, id: Id) -> Option<Key> {
        match id {
            Id::Cell(grid, i) => self.order(grid).get(usize::from(i)).copied(),
            Id::Worn(p, slot) => self.worn(p, slot),
            _ => None,
        }
    }
    fn target(onto: Id) -> Option<Grid> {
        match onto {
            Id::Face(p) => Some(Grid::Bag(p)),
            Id::Cell(g, _) => Some(g),
            Id::Worn(p, _) => Some(Grid::Worn(p)),
            _ => None,
        }
    }
    /// What `Gate::touch` will do with the answers of the kit.
    fn apply(&mut self, out: &Out, picked: &Picked) {
        match *out {
            Out::Drop {
                load: Load::Items(from),
                onto,
                count,
                ..
            } => {
                if let Some(to) = Self::target(onto) {
                    self.give(&picked.keys, from, to, count);
                }
            }
            Out::Do(Does::Order(Order::Items(Verb::Give(p)))) => {
                if let Some(from) = picked.grid {
                    self.give(&picked.keys, from, Grid::Bag(p), None);
                }
            }
            _ => {}
        }
    }
}
impl Game for Toy {
    fn worn(&self, who: Person, slot: Slot) -> Option<Key> {
        self.order(Grid::Worn(who)).get(slot as usize).copied()
    }
    fn order(&self, grid: Grid) -> Vec<Key> {
        let keys = self.all(grid).iter().map(|b| b.0);
        if self.sorted {
            keys.rev().collect()
        } else {
            keys.collect()
        }
    }
    fn count(&self, grid: Grid, key: Key) -> u16 {
        let bag = self.all(grid).iter().find(|b| b.0 == key);
        bag.map_or(0, |b| b.1)
    }
    fn verdict(&self, load: Load, _: &Picked, onto: Id) -> Verdict {
        match (load, onto) {
            (Load::Items(_), Id::Face(Person::Erik)) => Verdict::No("Too far away".into()),
            (Load::Items(_), Id::Face(_) | Id::Cell(..)) => Verdict::Yes("Give".into()),
            (Load::Items(_), Id::World) => Verdict::Yes("Drop".into()),
            (Load::Face(_), Id::Face(_)) => Verdict::Yes("Change places".into()),
            _ => Verdict::No("Does not fit here".into()),
        }
    }
    fn menu(&self, id: Id, picked: &Picked) -> Option<(String, Vec<Line>)> {
        let item = |verb| Does::Order(Order::Items(verb));
        match id {
            Id::Cell(grid, _) => {
                let give = PARTY[1..]
                    .iter()
                    .map(|p| Line::new(p.name(), item(Verb::Give(*p))));
                let one = picked.keys.len() == 1 && self.count(grid, picked.keys[0]) > 1;
                let split = Line::new("Split", item(Verb::Split));
                Some((
                    format!("{} items", picked.keys.len()),
                    vec![
                        Line::new("Wear", item(Verb::Main)),
                        if one { split } else { split.off("Only one") },
                        Line::more("Give to", give.collect()),
                        Line::more("Mark", vec![Line::new("Ware", item(Verb::Ware))]),
                        Line::new("Drop", item(Verb::Drop)),
                    ],
                ))
            }
            Id::Face(p) => Some((
                p.name().into(),
                vec![
                    Line::new("Look", Does::Order(Order::Look(p))),
                    Line::new("Bag", Does::Order(Order::Toggle(Win::Character, BAG))),
                ],
            )),
            _ => None,
        }
    }
    fn tip(&self, id: Id, long: bool) -> Option<Tip> {
        Some(Tip {
            title: format!("{:?}", self.key(id)?),
            rows: vec![Row::Text(if long { "long" } else { "short" }.into())],
            ..Tip::default()
        })
    }
    fn load(&self, _: Id) -> Option<Load> {
        None
    }
    fn held(&self, _: Load, picked: &Picked) -> Held {
        let mut held = Held::default();
        for (place, key) in held.icons.iter_mut().zip(&picked.keys) {
            *place = Some(Self::looks(*key));
        }
        let count = |k: &Key| picked.grid.map_or(0, |g| u32::from(self.count(g, *k)));
        held.count = picked.keys.iter().map(count).sum();
        held
    }
}

type Draw = fn(&mut Ui, &Toy, &mut Spots);

/// Party column, a bar, an old zone and every open window with its grid.
pub fn room(ui: &mut Ui, toy: &Toy, spots: &mut Spots) {
    use Traits as T;
    let area = ui.windows.area;
    spots.on(Surface::World);
    spots.put([900., 500., 60., 100.], Id::Actor(3), T::TIP | T::MENU);
    spots.on(Surface::Screen);
    for (i, p) in PARTY.iter().enumerate() {
        let y = 300. + 118. * i as f32;
        spots.put(
            [16., y, 78., 112.],
            Id::Face(*p),
            T::TIP | T::LIFT | T::TAKES | T::MENU,
        );
    }
    for i in 0..4u8 {
        let r = [600. + 54. * f32::from(i), area[1] - 120., 50., 50.];
        spots
            .put(r, Id::Bar(i), T::TIP | T::LIFT | T::TAKES | T::MENU)
            .wheel = Some(Track::Deck(0));
    }
    spots
        .put(
            [1000., area[1] - 120., 60., 60.],
            Id::Act(Action::End),
            T::NONE,
        )
        .act = Some(Action::End);
    let wait = spots.put(
        [1070., area[1] - 120., 60., 60.],
        Id::Button(Button::Sneak),
        T::TIP,
    );
    wait.off = Some("Not in a fight".into());
    for i in 0..ui.windows.drawn().len() {
        let win = ui.windows.drawn()[i].win;
        window(ui, toy, spots, win);
    }
    if let Some(menu) = &ui.menu {
        menu.spots(area, spots);
    }
    if ui.ask.is_some() {
        question(area, spots);
    }
}
fn window(ui: &mut Ui, toy: &Toy, spots: &mut Spots, win: Win) {
    use Traits as T;
    let [x, y, w, h] = ui.windows.place(win);
    spots.on(Surface::Win(win));
    spots.put([x, y, w, h], Id::Block(Surface::Win(win)), T::NONE);
    spots.put([x, y, w, 48.], Id::Title(win), T::LIFT);
    spots.put([x + w - 40., y + 8., 32., 32.], Id::Close(win), T::TIP);
    if win.least().is_some() {
        spots.put([x + w - 24., y + h - 24., 24., 24.], Id::Grip(win), T::LIFT);
    }
    let who = ui.windows.person(win).unwrap_or_default();
    let (grid, left) = match win {
        Win::Character => (Grid::Bag(who), x + w - 416.),
        Win::Loot => (BODY, x),
        Win::Storage => (Grid::Storage, x),
        _ => return,
    };
    if win == Win::Character {
        for page in BAG..=POWERS {
            let px = x + 300. + 110. * f32::from(page);
            spots.put([px, y + 4., 100., 40.], Id::Page(win, page), T::TIP);
        }
        for (i, slot) in Slot::ALL.into_iter().enumerate() {
            let r = [x + 24., y + 60. + 50. * i as f32, 46., 46.];
            spots.put(
                r,
                Id::Worn(who, slot),
                T::TIP | T::LIFT | T::TAKES | T::MENU,
            );
        }
        let r = [left + 24., y + 54., 200., 30.];
        spots.put(r, Id::Field(Field::Search(win)), T::NONE);
    }
    let body: Rect = [left + 24., y + 90., x + w - left - 66., h - 114.];
    let across = ((body[2] + 4.) / 50.).floor().max(1.);
    let shown = toy.order(grid).len().max(28);
    let track = Track::Grid(grid);
    let full = (shown as f32 / across).ceil() * 50. - 4.;
    ui.scrolls.measure(track, body[3], full);
    let scroll = ui.scrolls.get(track);
    let rail = [x + w - 34., body[1], 18., body[3]];
    let (at, len) = scroll.thumb(rail[3], scroll.to);
    spots.put(rail, Id::Rail(track), T::SLIDE).wheel = Some(track);
    spots.put(
        [rail[0], rail[1] + at, 18., len],
        Id::Thumb(track),
        T::SLIDE,
    );
    spots.clip(Some(body));
    spots.put(body, Id::Block(Surface::Win(win)), T::NONE).wheel = Some(track);
    for i in 0..shown {
        let (col, row) = (i as f32 % across, (i as f32 / across).floor());
        let r = [
            body[0] + col * 50.,
            body[1] + row * 50. - scroll.to,
            46.,
            46.,
        ];
        if r[1] + 46. > body[1] && r[1] < body[1] + body[3] {
            let id = Id::Cell(grid, i as u16);
            spots
                .put(r, id, T::TIP | T::LIFT | T::TAKES | T::MENU)
                .wheel = Some(track);
        }
    }
    spots.clip(None);
}
pub(super) fn question(area: Point, spots: &mut Spots) {
    use Traits as T;
    let [x, y] = [area[0] / 2. - 200., area[1] / 2. - 100.];
    spots.on(Surface::Ask);
    spots.put([0., 0., area[0], area[1]], Id::Block(Surface::Ask), T::NONE);
    spots.put([x + 20., y + 60., 360., 30.], ask::SLIDER, T::SLIDE);
    for i in 0..5u8 {
        let r = [x + 20. + 74. * f32::from(i), y + 140., 70., 36.];
        spots.put(r, Id::Answer(i), T::NONE);
    }
}

pub struct Stage {
    pub ui: Ui,
    pub toy: Toy,
    pub now: Ms,
    pub screen: [u32; 2],
    pub size: f32,
    draw: Draw,
    /// Keys held while clicking and dragging.
    pub mods: Mods,
    pub outs: Vec<Out>,
    /// Presses and releases a player would count: a click is one, a drag two.
    pub inputs: usize,
    at: Point,
}
impl Stage {
    pub fn new(screen: [u32; 2], size: f32, draw: Draw) -> Self {
        let mut s = Self {
            ui: Ui::default(),
            toy: Toy::new(),
            now: 1000,
            screen,
            size,
            draw,
            mods: Mods::default(),
            outs: vec![],
            inputs: 0,
            at: [0., 0.],
        };
        s.picture();
        s
    }
    pub fn picture(&mut self) {
        let unit = Unit::of(self.screen, self.size, None);
        self.ui.frame(unit, unit.area(self.screen), self.now);
        let mut spots = Spots::new(unit);
        (self.draw)(&mut self.ui, &self.toy, &mut spots);
        self.ui.drawn(spots, self.now, &self.toy);
    }
    fn take(&mut self, outs: Vec<Out>) {
        for o in &outs {
            self.toy.apply(o, &self.ui.picked);
        }
        self.outs.extend(outs);
    }
    /// One event, without a new picture.
    pub fn raw(&mut self, what: Motion, at: Point) {
        self.at = at;
        let s = Sample {
            what,
            at,
            ms: self.now,
            mods: self.mods,
        };
        let outs = self.ui.feed(s, &self.toy);
        self.take(outs);
    }
    pub fn send(&mut self, what: Motion, at: Point) {
        self.raw(what, at);
        self.picture();
    }
    /// A place on this spot where the pointer really hits it.
    pub fn centre(&self, id: Id) -> Point {
        let spot = self.ui.spots.iter().rev().find(|s| s.id == id);
        let [x, y, w, h] = spot.unwrap_or_else(|| panic!("{id:?} is not shown")).rect;
        let at = |a: f32, b: f32| [x + w * a, y + h * b];
        let places = [at(0.5, 0.5), at(0.2, 0.5), at(0.5, 0.2), at(0.8, 0.8)];
        let hit = places.into_iter().find(|p| self.ui.hit(*p).id == id);
        hit.unwrap_or_else(|| panic!("{id:?} is covered by {:?}", self.ui.hit(places[0]).id))
    }
    pub fn hover_at(&mut self, at: Point) {
        self.send(Motion::Move, at);
    }
    pub fn hover(&mut self, id: Id) {
        self.hover_at(self.centre(id));
    }
    pub fn click_at(&mut self, at: Point) {
        self.inputs += 1;
        self.hover_at(at);
        self.send(Motion::Down(Side::Left), at);
        self.now += 40;
        self.send(Motion::Up(Side::Left), at);
    }
    /// A slow click: never the second half of a double-click.
    pub fn click(&mut self, id: Id) {
        self.wait(400);
        self.click_at(self.centre(id));
    }
    pub fn with(&mut self, keys: &str, id: Id) {
        self.mods = Mods {
            shift: keys.contains("Shift"),
            ctrl: keys.contains("Ctrl"),
            alt: keys.contains("Alt"),
        };
        self.click(id);
        self.mods = Mods::default();
    }
    pub fn double(&mut self, id: Id) {
        self.click(id);
        self.now += 100;
        self.click_at(self.centre(id));
    }
    /// Presses and moves ten design pixels away.
    pub fn lift(&mut self, id: Id) {
        self.inputs += 1;
        let at = self.centre(id);
        self.hover_at(at);
        self.send(Motion::Down(Side::Left), at);
        self.now += 30;
        let far = 10. * self.ui.unit.scale;
        self.send(Motion::Move, [at[0] - far, at[1]]);
    }
    pub fn release(&mut self) {
        self.inputs += 1;
        self.send(Motion::Up(Side::Left), self.at);
    }
    pub fn drag(&mut self, from: Id, to: Id) {
        self.lift(from);
        self.hover(to);
        self.release();
    }
    /// Drags by a distance in design pixels.
    pub fn pull(&mut self, from: Id, by: Point) {
        self.inputs += 2;
        let at = self.centre(from);
        let k = self.ui.unit.scale;
        let to = [at[0] + by[0] * k, at[1] + by[1] * k];
        self.send(Motion::Down(Side::Left), at);
        self.send(Motion::Move, to);
        self.send(Motion::Up(Side::Left), to);
    }
    pub fn right_at(&mut self, at: Point) {
        self.inputs += 1;
        self.send(Motion::Down(Side::Right), at);
        self.now += 40;
        self.send(Motion::Up(Side::Right), at);
    }
    pub fn right(&mut self, id: Id) {
        self.right_at(self.centre(id));
    }
    pub fn wheel(&mut self, id: Id, steps: f32) {
        self.send(Motion::Wheel(steps), self.centre(id));
    }
    pub fn key(&mut self, name: &str) {
        self.inputs += 1;
        let stroke = Stroke::parse(name).expect("a known key");
        let outs = self.ui.key(stroke, self.now, &self.toy);
        self.take(outs);
        self.picture();
    }
    /// Lets time pass, with a picture every 10 ms.
    pub fn wait(&mut self, ms: Ms) {
        for _ in 0..ms / 10 {
            self.now += 10;
            self.picture();
        }
        self.now += ms % 10;
        self.picture();
    }
    pub fn toggle(&mut self, win: Win, page: u8) {
        let mut outs = vec![];
        let order = Does::Order(Order::Toggle(win, page));
        self.ui.run(order, self.now, &self.toy, &mut outs);
        self.take(outs);
        self.picture();
    }
    pub fn keys(&self) -> Vec<Key> {
        self.ui.picked.keys.clone()
    }
    pub fn open(&self) -> Vec<Win> {
        let alive = self.ui.windows.drawn().iter().filter(|w| w.dies.is_none());
        alive.map(|w| w.win).collect()
    }
    /// The tooltip that shows now.
    pub fn tip(&mut self) -> Option<String> {
        self.ui.tip(self.now, &self.toy).map(|t| t.0.title)
    }
}
