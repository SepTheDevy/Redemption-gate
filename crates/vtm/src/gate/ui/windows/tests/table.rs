//! A table for tests: the real rules, the real kit and a plain layout of spots
//! in place of drawn windows.
use super::*;
use crate::gate::ui::{
    carry::{Load, Verdict},
    field::Stroke,
    flow::Game,
    gesture::{Mods, Motion, Sample, Side},
    look::Held,
    menu::Line,
    spot::{Field, List as Rows, Point, Spots, Surface, Traits, Unit},
    stage::question,
    tip::Tip,
};

fn all() -> Traits {
    Traits::TIP | Traits::LIFT | Traits::TAKES | Traits::MENU
}

/// What the connection asks, answered by the item windows alone.
pub struct View<'a>(pub &'a Gate);
impl Game for View<'_> {
    fn worn(&self, p: Person, s: Slot) -> Option<spot::Key> {
        self.0.items_worn(p, s)
    }
    fn order(&self, grid: Grid) -> Vec<spot::Key> {
        self.0.items_order(grid)
    }
    fn found(&self, grid: Grid) -> Vec<spot::Key> {
        self.0.items_found(grid)
    }
    fn equipped(&self, grid: Grid, key: spot::Key) -> bool {
        self.0.items_equipped(grid, key)
    }
    fn count(&self, grid: Grid, key: spot::Key) -> u16 {
        self.0.items_count(grid, key)
    }
    fn verdict(&self, load: Load, picked: &Picked, onto: Id) -> Verdict {
        let own = self.0.items_verdict(load, picked, onto);
        own.unwrap_or(Verdict::No("Nothing can be put there.".into()))
    }
    fn menu(&self, id: Id, picked: &Picked) -> Option<(String, Vec<Line>)> {
        self.0.items_menu(id, picked)
    }
    fn tip(&self, id: Id, long: bool) -> Option<Tip> {
        self.0.items_tip(id, long)
    }
    fn load(&self, _: Id) -> Option<Load> {
        None
    }
    fn weight(&self, picked: &Picked) -> String {
        self.0.items_weigh(picked)
    }
    fn held(&self, load: Load, picked: &Picked) -> Held {
        self.0.items_held(load, picked).unwrap_or_default()
    }
}

pub struct Table {
    pub g: Gate,
    pub h: Handle,
    pub ui: Ui,
    pub now: Ms,
    pub mods: Mods,
    /// What was said for each deed, in order.
    pub said: Vec<Result<(), String>>,
    /// Events that no item window answered.
    pub rest: Vec<Out>,
    at: Point,
    screen: [u32; 2],
    size: f32,
    /// The real drawing gives the spots, in the window of `crowd`.
    drawn: bool,
}
impl Table {
    pub fn new(world: (Gate, Handle)) -> Self {
        Self::on(world, [1920, 1080], 1., false)
    }
    pub fn drawn(world: (Gate, Handle), screen: [u32; 2], size: f32) -> Self {
        Self::on(world, screen, size, true)
    }
    fn on((g, h): (Gate, Handle), screen: [u32; 2], size: f32, drawn: bool) -> Self {
        let mut t = Self {
            g,
            h,
            ui: Ui::default(),
            now: 1000,
            mods: Mods::default(),
            said: vec![],
            rest: vec![],
            at: [0., 0.],
            screen,
            size,
            drawn,
        };
        t.picture();
        t
    }
    fn deals(&mut self) -> Vec<Deal> {
        if self.drawn {
            return crowd::deals(&self.ui);
        }
        self.g.window_deals(&self.ui)
    }
    pub fn picture(&mut self) {
        let screen = self.screen;
        let deals = self.deals();
        self.g.items_frame(&mut self.ui, &deals, self.now);
        let unit = Unit::of(screen, self.size, None);
        self.ui.frame(unit, unit.area(screen), self.now);
        let mut spots = Spots::new(unit);
        if self.drawn {
            drawn::draw(&self.g, &mut self.ui, &mut spots, screen);
        } else {
            self.lay(&mut spots);
        }
        self.ui.drawn(spots, self.now, &View(&self.g));
    }
    fn lay(&mut self, spots: &mut Spots) {
        spots.on(Surface::Screen);
        for (i, p) in self.g.campaign.people().into_iter().enumerate() {
            let y = 300. + 118. * i as f32;
            spots.put([16., y, 78., 112.], Id::Face(p), all());
        }
        for i in 0..self.ui.windows.drawn().len() {
            let win = self.ui.windows.drawn()[i].win;
            self.window(win, spots);
        }
        let area = self.ui.windows.area;
        if let Some(menu) = &self.ui.menu {
            menu.spots(area, spots);
        }
        if self.ui.ask.is_some() {
            question(area, spots);
        }
    }
    fn window(&mut self, win: Win, spots: &mut Spots) {
        let [x, y, w, h] = self.ui.windows.place(win);
        spots.on(Surface::Win(win));
        spots.put([x, y, w, h], Id::Block(Surface::Win(win)), Traits::NONE);
        spots.put([x, y, w, 40.], Id::Title(win), Traits::LIFT);
        spots.put([x + w - 40., y + 4., 32., 32.], Id::Close(win), Traits::TIP);
        let search = [x + 20., y + 44., 160., 30.];
        let track = |pane| self.g.items.track(win, pane);
        if track(0).is_some() {
            spots.put(search, Id::Field(Field::Search(win)), Traits::NONE);
            if win == Win::Trade {
                let there = [x + w - 180., search[1], search[2], search[3]];
                spots.put(there, Id::Field(Field::Theirs(win)), Traits::NONE);
            }
        }
        let mut left = x + 20.;
        if win == Win::Character {
            let who = self.ui.windows.viewed.unwrap_or_default();
            for (i, slot) in Slot::ALL.into_iter().enumerate() {
                let r = [left, y + 80. + 60. * i as f32, 46., 46.];
                spots.put(r, Id::Worn(who, slot), all());
            }
            left += 80.;
        }
        if win == Win::Examine {
            let sockets = self.g.items.card.as_ref().map(|c| c.shown.sockets.len());
            for n in 0..sockets.unwrap_or(0) {
                let r = [left, y + 80. + 70. * n as f32, 300., 60.];
                spots.put(r, Id::Row(Rows::Sockets, n as u32), all());
            }
        }
        for pane in 0..4 {
            let lists = self.g.items.pane(win, pane);
            let Some(first) = lists.first() else { continue };
            let view = [left, y + 80., first.deal.width(), h - 100.];
            let track = self.g.items.track(win, pane).expect("a grid");
            let scroll = self.ui.scrolls.get(track).to;
            let (parts, full) = grid::plan(&lists, view, scroll);
            self.ui.scrolls.measure(track, view[3], full);
            spots.clip(Some(view));
            for part in parts {
                let id = |n| Id::Cell(part.deal.grid, n);
                spots.put(part.well, id(VOID), Traits::TAKES).wheel = Some(track);
                if let Some(r) = part.head {
                    spots.put(r, id(HEAD), Traits::TAKES).wheel = Some(track);
                }
                for n in part.places.clone() {
                    spots.put(part.place(n), id(n as u16), all()).wheel = Some(track);
                }
            }
            spots.clip(None);
            left += view[2] + 40.;
        }
    }

    fn take(&mut self, outs: Vec<Out>) {
        for o in outs {
            match self.g.items_do(&self.h, &mut self.ui, &o, self.now) {
                Some(done) => self.said.push(done),
                None => self.rest.push(o),
            }
        }
    }
    pub fn raw(&mut self, what: Motion, at: Point) {
        self.at = at;
        let (ms, mods) = (self.now, self.mods);
        let s = Sample { what, at, ms, mods };
        let outs = self.ui.feed(s, &View(&self.g));
        self.take(outs);
    }
    pub fn send(&mut self, what: Motion, at: Point) {
        self.raw(what, at);
        self.picture();
    }
    pub fn at(&self) -> Point {
        self.at
    }
    pub fn key(&mut self, name: &str) {
        self.press(name);
        self.picture();
    }
    /// A key before the next picture.
    pub fn press(&mut self, name: &str) {
        let stroke = Stroke::parse(name).expect("a known key");
        let outs = self.ui.key(stroke, self.now, &View(&self.g));
        self.take(outs);
    }
    pub fn wait(&mut self, ms: Ms) {
        for _ in 0..ms / 50 {
            self.now += 50;
            self.picture();
        }
    }
    pub fn show(&mut self, win: Win) {
        self.ui.windows.show(win, 0, self.now);
        self.wait(400);
    }
    /// A point where this spot lies on top, if it is shown at all.
    pub fn reach(&self, id: Id) -> Option<Point> {
        let [x, y, w, h] = self.ui.spots.iter().rev().find(|s| s.id == id)?.rect;
        let mut places = (0..81).map(|k| [(k % 9 * 4 + 4) % 9, (k / 9 * 4 + 4) % 9]);
        let part = |k: i32| (k as f32 + 0.5) / 9.;
        places.find_map(|[i, j]| {
            let p = [x + w * part(i), y + h * part(j)];
            (self.ui.hit(p).id == id).then_some(p)
        })
    }
    /// A point over a part that scrolls.
    pub fn over(&self, track: spot::Track) -> Point {
        let own = |s: &&spot::Spot| s.wheel == Some(track);
        let s = self
            .ui
            .spots
            .iter()
            .find(own)
            .expect("something that scrolls");
        let [x, y, w, h] = s.rect;
        [x + w / 2., y + h / 2.]
    }
    pub fn centre(&self, id: Id) -> Point {
        self.reach(id)
            .unwrap_or_else(|| panic!("{id:?} is not in reach"))
    }
    pub fn hover(&mut self, id: Id) {
        self.send(Motion::Move, self.centre(id));
    }
    pub fn click(&mut self, id: Id) {
        self.wait(400);
        self.again(id);
    }
    /// A second click soon after the first.
    pub fn again(&mut self, id: Id) {
        let at = self.centre(id);
        self.send(Motion::Move, at);
        self.send(Motion::Down(Side::Left), at);
        self.now += 40;
        self.send(Motion::Up(Side::Left), at);
    }
    pub fn with(&mut self, keys: &str, id: Id) {
        self.mods = held(keys);
        self.click(id);
        self.mods = Mods::default();
    }
    pub fn double(&mut self, id: Id) {
        self.click(id);
        self.now += 100;
        self.again(id);
    }
    pub fn lift(&mut self, id: Id) {
        self.wait(400);
        let at = self.centre(id);
        self.send(Motion::Move, at);
        self.send(Motion::Down(Side::Left), at);
        self.now += 30;
        self.send(Motion::Move, [at[0] - 10., at[1]]);
    }
    /// Presses at one point and carries to another.
    pub fn pull(&mut self, a: Point, b: Point) {
        self.send(Motion::Move, a);
        self.send(Motion::Down(Side::Left), a);
        self.now += 30;
        self.send(Motion::Move, [a[0] - 10., a[1]]);
        self.send(Motion::Move, b);
    }
    pub fn release(&mut self) {
        self.send(Motion::Up(Side::Left), self.at);
    }
    pub fn drag(&mut self, from: Id, to: Id) {
        self.lift(from);
        self.hover(to);
        self.release();
    }
    /// Lets go over the empty world.
    pub fn throw(&mut self, from: Id) {
        self.lift(from);
        self.send(Motion::Move, [960., 40.]);
        self.release();
    }
    pub fn right(&mut self, id: Id) {
        self.wait(400);
        let at = self.centre(id);
        self.send(Motion::Down(Side::Right), at);
        self.now += 40;
        self.send(Motion::Up(Side::Right), at);
    }

    /// The cell with this kind of thing, or with this mark.
    pub fn cell(&self, grid: Grid, key: spot::Key) -> Id {
        let order = self.g.items_order(grid);
        let at = order.iter().position(|k| *k == key);
        let at = at.unwrap_or_else(|| panic!("{key:?} is not in {grid:?}: {order:?}"));
        Id::Cell(grid, at as u16)
    }
    /// Chooses a line of the open menu by its words, in a submenu too.
    pub fn choose(&mut self, text: &str) {
        self.choose_by(text, |l| l.text == text);
    }
    pub fn choose_by(&mut self, text: &str, own: impl Fn(&Line) -> bool) {
        self.wait(400);
        let menu = self.ui.menu.as_ref().expect("a menu");
        let find = |rows: &[Line]| rows.iter().position(&own);
        if let Some(n) = find(&menu.rows) {
            return self.again(Id::Menu(0, n as u8));
        }
        let mut under = menu.rows.iter().enumerate();
        let found = under.find_map(|(k, l)| Some((k, find(&l.sub)?)));
        let (k, n) = found.unwrap_or_else(|| panic!("no line {text}"));
        self.hover(Id::Menu(0, k as u8));
        self.wait(400);
        self.again(Id::Menu(1, n as u8));
    }
    /// The line of the open menu, wherever it stands.
    pub fn line(&self, text: &str) -> Line {
        let menu = self.ui.menu.as_ref().expect("a menu");
        let all = menu
            .rows
            .iter()
            .chain(menu.rows.iter().flat_map(|l| &l.sub));
        let mut own = all.filter(|l| l.text == text);
        own.next()
            .unwrap_or_else(|| panic!("no line {text}"))
            .clone()
    }
    pub fn answer(&mut self, n: u16) {
        for c in n.to_string().chars() {
            self.key(&c.to_string());
        }
        self.key("Enter");
    }
    /// The word at the pointer while something is carried.
    pub fn word(&self) -> Result<String, String> {
        let carry = self.ui.carry.as_ref().expect("something is carried");
        match &carry.over.as_ref().expect("a target").1 {
            Verdict::Yes(text) => Ok(text.to_string()),
            Verdict::No(why) => Err(why.to_string()),
        }
    }
    pub fn tip(&mut self) -> Option<Tip> {
        let shown = self.ui.tip(self.now, &View(&self.g))?;
        Some(shown.0)
    }
    pub fn count(&self, h: Holder, i: Item) -> u16 {
        self.g.campaign.count_in(h, i)
    }
    pub fn saves(&self) -> u32 {
        self.g.shelf.saves
    }
    pub fn last(&self) -> Option<&str> {
        self.said.last()?.as_ref().err().map(String::as_str)
    }
}
pub fn held(keys: &str) -> Mods {
    Mods {
        shift: keys.contains("Shift"),
        ctrl: keys.contains("Ctrl"),
        alt: keys.contains("Alt"),
    }
}
