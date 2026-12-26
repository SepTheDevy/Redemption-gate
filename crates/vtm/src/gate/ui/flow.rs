//! Puts the parts together: an event goes in, what the game has to do comes out.
use super::{
    Ui,
    ask::{self, Answer, Ask, Reply, Then},
    carry::{Before, Carry, Load, Verdict},
    field::{Code, Entry, Stroke},
    gesture::{Hit, Kind, Mods, Motion, Ms, Sample, Side, Stage, Touch},
    menu::{Does, Line, Menu, Pick},
    pick::Picked,
    spot::{
        Button, Field, Grid, Id, Key, Point, Reason, Rect, Spot, Spots, Surface, Track, Traits,
        Unit, within,
    },
    tip::{self, Tip},
    window::Win,
    windows::parts,
};
use crate::gate::{inventory::Slot, party::Person};

/// A command for the selected things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verb {
    /// Wear, use or take: the most useful thing of the place.
    Main,
    /// Put on, take off or use, also where a double-click sells or stores.
    Wear,
    Compare,
    Split,
    Give(Person),
    Store,
    Drop,
    Take,
    Buy,
    Sell,
    Ware,
    Favourite,
    Bar,
    Examine,
    /// Set the picked jewel into the piece with this mark.
    Set(u64),
    /// Learn this power from the picked scroll.
    Learn(u8),
    /// So many of the picked stack, after the question for the number.
    Part(u16, Part),
}
/// Where a part of a stack goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Give(Person),
    Store,
    Drop,
    Sell,
}
/// New commands. They stand in the shared enum as `Action::Ui(Order)`, so they
/// stay small and `Copy`, and must never hold an `Id` or an `Action`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Toggle(Win, u8),
    Close(Win),
    /// Show somebody, without changing who acts.
    Look(Person),
    /// Show somebody on this page of a window.
    Open(Person, Win, u8),
    Items(Verb),
    Press(Button),
    /// Something a part of a window does itself.
    Deed(parts::Deed),
}

/// What the kit has to know from the game. The rules stay there.
pub trait Game {
    fn worn(&self, who: Person, slot: Slot) -> Option<Key>;
    /// The keys a grid shows, filtered and sorted: `Id::Cell(grid, n)` holds the
    /// n-th of them. Empty for a closed grid.
    fn order(&self, grid: Grid) -> Vec<Key>;
    /// What Ctrl+A means. Differs where a search only dims the rest.
    fn found(&self, grid: Grid) -> Vec<Key> {
        self.order(grid)
    }
    /// Somebody has it on: a range and Ctrl+A leave it where it is.
    fn equipped(&self, _grid: Grid, _key: Key) -> bool {
        false
    }
    fn count(&self, grid: Grid, key: Key) -> u16;
    /// What it is, for the sound it makes.
    fn item(&self, _grid: Grid, _key: Key) -> Option<super::super::Item> {
        None
    }
    /// May this be dropped there? `Id::World` is the ground.
    fn verdict(&self, load: Load, picked: &Picked, onto: Id) -> Verdict;
    /// Title and rows of the menu of a thing, always the same rows.
    fn menu(&self, id: Id, picked: &Picked) -> Option<(String, Vec<Line>)>;
    fn tip(&self, id: Id, long: bool) -> Option<Tip>;
    /// What is carried from a row, button or old zone that can be lifted.
    fn load(&self, id: Id) -> Option<Load>;
    /// What is seen at the pointer while this is carried.
    fn held(&self, _load: Load, _picked: &Picked) -> super::look::Held {
        super::look::Held::default()
    }
    /// What the selected things weigh together, for the head of their menu.
    fn weight(&self, _picked: &Picked) -> String {
        String::new()
    }
    /// What each number of the question "how many" costs or brings.
    fn worth(&self, _grid: Grid, _key: Key, _then: &Then, _most: u16) -> Vec<String> {
        Vec::new()
    }
    /// Whether this window can be drawn. The command for any other one goes
    /// back to the game.
    fn stands(&self, _win: Win, _page: u8) -> bool {
        true
    }
}

/// What the kit cannot finish itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// A click, a menu or the wheel on something the game knows. A click on a
    /// cell has already changed the selection.
    Touch(Touch),
    Do(Does),
    /// `count` is set if the player chose a number.
    Drop {
        load: Load,
        onto: Id,
        mods: Mods,
        count: Option<u16>,
    },
    Reply(Then, Reply),
    /// A click on something that is off: say this at the pointer.
    Refused(Id, Reason),
    /// Something carried was let go where it cannot lie.
    Unfit(Id, Reason),
    /// A key nobody in front wanted.
    Key(Stroke),
}

/// Which menu and question the shown picture belongs to, so that a second click
/// in the same picture never answers something the player has not seen.
#[derive(Clone, Debug, Default)]
pub struct Layers {
    menu: u32,
    ask: u32,
    drawn_menu: u32,
    drawn_ask: u32,
    /// The row whose submenu the shown picture holds.
    drawn_sub: Option<u8>,
    /// Where the menu came from. It closes with that surface.
    menu_on: Surface,
    menu_items: bool,
    /// The pointer is over the window at all.
    present: bool,
    /// An old full window is open: no input for the new surfaces.
    asleep: bool,
    /// The list of the picture before, to be filled again.
    spare: Vec<Spot>,
    /// The front window of the shown picture.
    front: Option<Win>,
}

impl Ui {
    /// Before drawing: the unit and area of this picture, and what time ended.
    pub fn frame(&mut self, unit: Unit, area: Point, now: Ms) {
        self.now = now;
        let was = std::mem::replace(&mut self.unit, unit);
        if was != unit {
            // The same places on the glass in the new measure.
            let moved = |p: Point| unit.design(was.real(p));
            if let Some(c) = &mut self.carry {
                (c.start, c.at) = (moved(c.start), moved(c.at));
            }
            if let Some(m) = &mut self.menu {
                m.at = moved(m.at);
            }
        }
        self.windows.area = area.map(|n| n.max(1.));
        self.windows.tick(now, self.motion);
        self.tips.now(now);
    }
    /// An empty list for the next picture. It keeps the room of an older one.
    pub fn collect(&mut self) -> Spots {
        Spots::again(self.unit, std::mem::take(&mut self.layers.spare))
    }
    /// After drawing: this is the picture the next events belong to.
    pub fn drawn(&mut self, spots: Spots, now: Ms, game: &dyn Game) {
        self.layers.spare = std::mem::replace(&mut self.spots, spots.list);
        self.name(game);
        self.layers.drawn_menu = self.layers.menu;
        self.layers.drawn_sub = self.menu.as_ref().and_then(|m| m.sub.and(m.hot));
        self.layers.drawn_ask = self.layers.ask;
        let gone = self.gesture.hold().is_some_and(|h| {
            // A carried thing may scroll out of sight, a pressed one may not.
            let own = self.carry.as_ref().is_some_and(|c| c.load.own());
            let old = self.carry.as_ref().is_some_and(|c| c.load == Load::Old);
            let tied = own && !old || h.stage == Stage::Pressed;
            // Another thing in the pressed cell is not the one that was meant.
            let there = |s: &Spot| s.id == h.hit.id && (own || s.key == h.hit.key);
            tied && !self.spots.iter().any(there)
        });
        if gone {
            self.cancel();
        }
        let front = self.windows.front();
        if std::mem::replace(&mut self.layers.front, front) != front && front.is_some() {
            // The words of a place beside it would lie over the window just called.
            self.tips.hush();
        }
        self.walk_ends();
        self.step_on(now);
        self.settle(now, game, false);
    }
    /// Writes into every cell what the player sees there. Until the next picture
    /// an event means this thing, even if the bag changes in between.
    fn name(&mut self, game: &dyn Game) {
        let mut grids: Vec<(Grid, Vec<Key>)> = vec![];
        for s in &mut self.spots {
            s.key = match s.id {
                Id::Cell(grid, n) => {
                    let known = grids.iter().position(|(g, _)| *g == grid);
                    let i = known.unwrap_or_else(|| {
                        grids.push((grid, game.order(grid)));
                        grids.len() - 1
                    });
                    grids[i].1.get(usize::from(n)).copied()
                }
                Id::Worn(who, slot) => game.worn(who, slot),
                _ => None,
            };
        }
    }
    /// The thing under a hit, if it is still where the player saw it.
    fn thing(hit: &Hit, game: &dyn Game) -> Option<(Grid, Key)> {
        let grid = match hit.id {
            Id::Cell(grid, _) => grid,
            Id::Worn(who, _) => Grid::Worn(who),
            _ => return None,
        };
        let key = hit.key.filter(|k| game.order(grid).contains(k))?;
        Some((grid, key))
    }
    /// Shift, Ctrl or Alt went down or up without the pointer moving.
    pub fn held(&mut self, mods: Mods) {
        self.gesture.mods = mods;
        if let Some(c) = &mut self.carry {
            c.mods = mods;
        }
    }
    /// While an old full window is open the new windows are away. What the old
    /// one hands over as a spot still gets its events.
    pub fn sleep(&mut self, asleep: bool) {
        if asleep && !self.layers.asleep {
            self.cancel();
            (self.menu, self.focus) = (None, None);
            // The old window may change what was chosen.
            self.picked.clear();
            self.tips.hush();
        }
        self.layers.asleep = asleep;
    }
    pub fn sleeping(&self) -> bool {
        self.layers.asleep
    }
    /// Forgets the held button. Its release belongs to nobody any more.
    pub fn forget(&mut self) {
        self.cancel();
        self.gesture.forget();
    }
    fn asking(&self) -> bool {
        self.ask.is_some() && !self.layers.asleep
    }
    fn alive(&self, on: Surface) -> bool {
        match on {
            Surface::World | Surface::Screen => true,
            _ if self.layers.asleep => false,
            Surface::Win(w) => self.windows.open(w),
            Surface::Menu => self.menu.is_some() && self.layers.menu == self.layers.drawn_menu,
            Surface::Ask => self.ask.is_some() && self.layers.ask == self.layers.drawn_ask,
        }
    }
    fn spot_at(&self, at: Point) -> Option<&Spot> {
        let front = |s: &&Spot| !self.asking() || s.on == Surface::Ask;
        let mut hits = self.spots.iter().rev().filter(|s| within(s.rect, at));
        hits.find(|s| front(s) && self.alive(s.on))
    }
    /// The later spot wins. Closing surfaces let the pointer through, a question
    /// lets nothing through.
    pub fn hit(&self, at: Point) -> Hit {
        match self.spot_at(at) {
            Some(s) => s.into(),
            None if self.asking() => Hit::block(Surface::Ask),
            None => Hit::WORLD,
        }
    }
    /// An arrow key has gone on to this thing.
    pub fn lead(&mut self, grid: Grid, key: Key) {
        self.led = Some((grid, key));
        self.walk_off();
        self.tips.led();
    }
    /// Not there while the list still rolls to it.
    fn led_spot(&self) -> Option<&Spot> {
        let (grid, key) = self.led?;
        let here = |s: &&Spot| matches!(s.id, Id::Cell(g, _) if g == grid) && s.key == Some(key);
        self.spots.iter().find(here)
    }
    /// Where a thing was drawn in the last picture.
    pub fn spot(&self, id: Id) -> Option<&Spot> {
        self.spots.iter().rev().find(|s| s.id == id)
    }
    /// Under the pressed button now: 1 px lower and darker.
    pub fn sunk(&self, id: Id) -> bool {
        let pressed = |h: super::gesture::Hold| h.hit.id == id && h.stage == Stage::Pressed;
        self.gesture.hold().is_some_and(pressed) && self.hot.is_some_and(|h| h.0 == id)
    }
    /// The tooltip to draw, the spot it belongs to in real pixels, and how much
    /// of it has faded in.
    pub fn tip(&mut self, now: Ms, game: &dyn Game) -> Option<(Tip, Rect, f32)> {
        let (id, _) = self.tips.now(now)?;
        let spot = self.spot(id)?;
        let rect = spot.rect;
        // A block that is not possible now always says why.
        let why = || spot.off.as_deref().map(super::look::reason);
        let tip = game.tip(id, self.gesture.mods.alt).or_else(why)?;
        Some((tip, rect, self.tips.strength(now, self.motion)))
    }
    /// Ctrl+F: the next letters go into the search of this window.
    pub fn write_in(&mut self, win: Win) {
        self.write(Field::Search(win));
    }
    pub fn write(&mut self, field: Field) {
        self.entry(field).select_all();
        self.focus = Some(field);
    }
    pub fn search(&mut self, win: Win) -> &mut Entry {
        self.entry(Field::Search(win))
    }
    pub fn entry(&mut self, field: Field) -> &mut Entry {
        let i = self
            .searches
            .iter()
            .position(|(f, _)| *f == field)
            .unwrap_or_else(|| {
                self.searches.push((field, Entry::new("", 40)));
                self.searches.len() - 1
            });
        &mut self.searches[i].1
    }

    pub fn feed(&mut self, s: Sample, game: &dyn Game) -> Vec<Out> {
        self.said.clear();
        let mut out = vec![];
        let lost = s.what == Motion::Lost;
        let moved = !self.layers.present || s.what == Motion::Move && s.at != self.gesture.at;
        self.fresh(game);
        if moved || matches!(s.what, Motion::Down(_) | Motion::Wheel(_) | Motion::Lost) {
            self.led = None;
            self.walk_off();
        }
        self.layers.present = !lost;
        let mut hit = if lost { Hit::WORLD } else { self.hit(s.at) };
        let mut outside = false;
        match s.what {
            Motion::Down(side) => {
                self.tips.hush();
                if self.menu.is_some() && hit.on != Surface::Menu {
                    // A left click beside the menu closes it and does nothing
                    // else. The right button may open the next one.
                    self.menu = None;
                    outside = side == Side::Left;
                }
                // The second half of a double-click on a cross, a row or an
                // answer must not reach what lay behind it.
                let first = self.gesture.second_of(s.at, s.ms, self.unit.scale);
                let gone = |f: Hit| {
                    let row = f.on == Surface::Screen && hit.on == Surface::World;
                    !self.alive(f.on) || row && self.spot(f.id).is_none()
                };
                outside |= side == Side::Left && first.is_some_and(gone);
                if outside {
                    hit = Hit::block(Surface::Menu);
                }
            }
            Motion::Wheel(_) => self.tips.again(),
            Motion::Lost => {
                self.tips.hush();
                self.menu = None;
            }
            _ => {}
        }
        self.sounds.mouse(s.what);
        for t in self.gesture.feed(s, hit, self.unit.scale) {
            self.said.push(t);
            self.touch(t, hit, s.ms, game, &mut out);
        }
        if outside {
            self.gesture.spend();
        }
        self.settle(s.ms, game, moved);
        out
    }

    pub(super) fn touch(
        &mut self,
        t: Touch,
        hit: Hit,
        now: Ms,
        game: &dyn Game,
        out: &mut Vec<Out>,
    ) {
        match t.kind {
            Kind::Press => {
                self.hear_press(t.id);
                if let Surface::Win(w) = hit.on {
                    self.windows.raise(w);
                }
                let search = match t.id {
                    Id::Field(f) if f.searched().is_some() => Some(f),
                    _ => None,
                };
                if let Some(f) = search
                    && self.focus != search
                {
                    self.entry(f).select_all();
                }
                self.focus = search;
            }
            Kind::Lift => self.lift(t, now, game, out),
            Kind::Carry => self.follow(now, game),
            Kind::Drop => self.land(t, now, game, out),
            Kind::Cancel => self.undo(),
            Kind::Click(_)
                if hit.traits.has(Traits::OPENS)
                    && self.open_menu(hit, self.unit.design(t.at), game) => {}
            Kind::Click(_) => self.click(t, hit, now, game, out),
            Kind::Menu => {
                if let Surface::Win(w) = hit.on {
                    self.windows.raise(w);
                }
                if !(hit.traits.has(Traits::MENU)
                    && self.open_menu(hit, self.unit.design(t.at), game))
                    && !matches!(t.id, Id::Block(_) | Id::Menu(..))
                {
                    out.push(Out::Touch(t));
                }
            }
            Kind::Wheel(steps) => self.wheel(t, steps, hit, now, out),
        }
    }

    // --- dragging -----------------------------------------------------------
    fn lift(&mut self, t: Touch, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        let Some(hold) = self.gesture.hold() else {
            return;
        };
        let start = self.unit.design(hold.at);
        let mut before = Before::Nothing;
        let load = match t.id {
            Id::Cell(..) | Id::Worn(..) => Self::thing(&hold.hit, game).map(|(grid, key)| {
                self.picked.grab(grid, key);
                Load::Items(grid)
            }),
            Id::Bar(n) => Some(Load::Bar(n)),
            Id::Face(who) => Some(Load::Face(who)),
            Id::Title(w) => Some(Load::Window(w)),
            Id::Grip(w) if w.least().is_some() => Some(Load::Grip(w)),
            Id::Divider(n) => Some(Load::Divider(n)),
            Id::Thumb(track) | Id::Rail(track) => Some(Load::Thumb(track)),
            ask::SLIDER => Some(Load::Slider),
            id => game.load(id),
        };
        let Some(load) = load else {
            // An empty cell: nothing to carry, the press ends in nothing.
            self.gesture.spend();
            return;
        };
        match load {
            Load::Window(w) | Load::Grip(w) => {
                before = Before::Place(self.windows.place(w), self.windows.chosen(w));
            }
            Load::Thumb(track) => {
                let s = self.scrolls.get(track);
                before = Before::Scroll(s.at(now, self.motion.span(super::ease::SCROLL)));
                // A press beside the thumb brings it to the pointer first.
                if let (Id::Rail(_), Some(rail)) = (t.id, self.rail(track)) {
                    let (_, len) = s.thumb(rail[3], 0.);
                    let by = start[1] - rail[1] - len / 2.;
                    self.scrolls.slide(track, 0., by, rail[3], now);
                    before = Before::Scroll(self.scrolls.get(track).to);
                }
            }
            Load::Slider => before = Before::Number(self.ask.as_ref().map_or(0., Ask::part)),
            Load::Old => out.push(Out::Touch(t)),
            _ => {}
        }
        self.hear_lift(load, game);
        self.carry = Some(Carry {
            load,
            from: t.id,
            on: hold.hit.on,
            start,
            at: start,
            mods: t.mods,
            over: None,
            before,
        });
    }
    fn rail(&self, track: Track) -> Option<Rect> {
        let rail = self.spot(Id::Rail(track))?;
        Some(self.unit.design_rect(rail.rect))
    }
    /// The verdict for a target under the pointer. The same answer lights it up,
    /// gives the word at the pointer and decides at the drop.
    fn verdict(&self, load: Load, onto: Hit, game: &dyn Game) -> Option<Verdict> {
        // A portrait can be let go anywhere: beside the others it leaves them.
        let everywhere = matches!(load, Load::Face(_));
        if load.own() || !(onto.traits.has(Traits::TAKES) || onto.id == Id::World || everywhere) {
            return None;
        }
        if matches!(load, Load::Items(_)) && self.picked.keys.is_empty() {
            return None;
        }
        // A place of the bar is grey for its thing. It still takes another one.
        let taker = !matches!(onto.id, Id::Bar(_));
        if let Some(off) = self.spot(onto.id).and_then(|s| s.off.clone())
            && taker
        {
            return Some(Verdict::No(off));
        }
        Some(game.verdict(load, &self.picked, onto.id))
    }
    /// Whether a place would take what is carried now, for lighting up targets.
    pub fn takes(&self, id: Id, game: &dyn Game) -> Option<Verdict> {
        let load = self.carry.as_ref()?.load;
        self.verdict(load, self.spot(id)?.into(), game)
    }
    /// Brings the drag to the place of the pointer.
    fn follow(&mut self, now: Ms, game: &dyn Game) {
        let Some(mut c) = self.carry.take() else {
            return;
        };
        c.at = self.unit.design(self.gesture.at);
        c.mods = self.gesture.mods;
        let onto = self.hit(self.gesture.at);
        c.over = self.verdict(c.load, onto, game).map(|v| (onto.id, v));
        match c.load {
            Load::Window(w) | Load::Grip(w) => {
                let least = w.least().unwrap_or([0.; 2]);
                if let Some(place) = c.place(least, self.windows.area) {
                    self.windows.put(w, place);
                }
            }
            Load::Thumb(track) => {
                if let (Before::Scroll(from), Some(rail)) = (c.before, self.rail(track)) {
                    self.scrolls.slide(track, from, c.moved()[1], rail[3], now);
                }
            }
            Load::Slider => {
                let rail = self.spot(ask::SLIDER).map(|s| s.rect);
                if let (Some([x, _, w, _]), Some(ask)) = (rail, &mut self.ask)
                    && w > 0.
                {
                    ask.slide((self.gesture.at[0] - x) / w);
                }
            }
            _ => {}
        }
        self.carry = Some(c);
    }
    fn land(&mut self, t: Touch, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        self.follow(now, game);
        let Some(c) = self.carry.take() else { return };
        match c.load {
            Load::Divider(_) => out.push(Out::Drop {
                load: c.load,
                onto: t.id,
                mods: t.mods,
                count: None,
            }),
            Load::Old => out.push(Out::Touch(t)),
            _ => {}
        }
        // Just asked again: the game may have changed since the last picture.
        match c.over {
            Some((onto, Verdict::Yes(_))) => {
                if let (Load::Items(grid), [key], true) =
                    (c.load, &self.picked.keys[..], t.mods.shift)
                {
                    let most = game.count(grid, *key);
                    if most > 1 {
                        let then = Then::Drop(c.load, onto, t.mods);
                        let ask = self.split(most, then, game);
                        self.question(ask);
                        return;
                    }
                }
                self.sounds.landed(c.load);
                out.push(Out::Drop {
                    load: c.load,
                    onto,
                    mods: t.mods,
                    count: None,
                });
            }
            Some((onto, Verdict::No(why))) => out.push(Out::Unfit(onto, why)),
            None => {}
        }
    }
    /// Puts back what a cancelled drag had moved.
    fn undo(&mut self) {
        let Some(c) = self.carry.take() else { return };
        match (c.load, c.before) {
            (Load::Window(w) | Load::Grip(w), Before::Place(_, kept)) => {
                self.windows.unput(w, kept);
            }
            (Load::Thumb(track), Before::Scroll(to)) => self.scrolls.set(track, to, 0),
            (Load::Slider, Before::Number(part)) => {
                if let Some(ask) = &mut self.ask {
                    ask.slide(part);
                }
            }
            _ => {}
        }
    }
    /// Ends a press or drag without a result.
    pub fn cancel(&mut self) {
        if let Some(t) = self.gesture.cancel() {
            self.said.push(t);
        }
        self.undo();
    }

    // --- clicks -------------------------------------------------------------
    fn click(&mut self, t: Touch, hit: Hit, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        let spot = self.spot(t.id);
        if let Some(why) = spot.and_then(|s| s.off.clone()) {
            out.push(Out::Refused(t.id, why));
            return;
        }
        let act = spot.and_then(|s| s.act);
        self.sounds.clicked(t, act, &hit);
        match t.id {
            Id::Block(Surface::Win(_)) => self.unpick(t.mods),
            Id::Block(_)
            | Id::Title(_)
            | Id::Grip(_)
            | Id::Divider(_)
            | Id::Thumb(_)
            | Id::Rail(_)
            | Id::Ask(_) => {}
            Id::Close(w) => self.close(w, now),
            // A page that has not come over yet is an old window.
            Id::Page(w, page) if !game.stands(w, page) => {
                out.push(Out::Do(Does::Order(Order::Toggle(w, page))));
            }
            Id::Page(w, page) => self.windows.turn(w, page),
            Id::Menu(depth, row) => {
                // The submenu of another row than the one the player saw.
                let hot = self.menu.as_ref().and_then(|m| m.hot);
                if depth > 0 && hot != self.layers.drawn_sub {
                    return;
                }
                if let Some(pick) = self.menu.as_mut().map(|m| m.click(depth, row)) {
                    self.pick(pick, t.id, now, game, out);
                }
            }
            Id::Answer(n) => {
                if let Some(answer) = self.ask.as_mut().map(|a| a.click(n)) {
                    self.answer(answer, now, game, out);
                }
            }
            Id::Cell(..) => {
                match Self::thing(&hit, game) {
                    Some((grid, key)) => {
                        self.picked.click(grid, key, t.mods, &game.order(grid));
                        if t.mods.shift {
                            self.picked.loosen(|g, k| game.equipped(g, k));
                        }
                    }
                    None if hit.key.is_some() => return,
                    None => self.unpick(t.mods),
                }
                out.push(Out::Touch(t));
            }
            _ => out.push(act.map_or(Out::Touch(t), |a| Out::Do(Does::Act(a)))),
        }
    }
    /// A click on empty ground. With Ctrl or Shift it only missed a thing.
    fn unpick(&mut self, mods: Mods) {
        if !(mods.ctrl || mods.shift) {
            self.picked.clear();
        }
    }
    fn wheel(&mut self, t: Touch, steps: f32, hit: Hit, now: Ms, out: &mut Vec<Out>) {
        if let Some(ask) = self.ask.as_mut().filter(|_| !self.layers.asleep) {
            ask.wheel(steps);
            return;
        }
        // The innermost track of the surface that was hit, never one behind it.
        let track = self
            .spots
            .iter()
            .rev()
            .filter(|s| s.on == hit.on && within(s.rect, t.at))
            .find_map(|s| s.wheel);
        match (track, hit.on) {
            // The first column of a deck belongs to the bar and is saved there.
            (Some(Track::Deck(_)), _) => out.push(Out::Touch(t)),
            (Some(track), on) if on != Surface::World => self.scrolls.wheel(track, steps, now),
            (_, Surface::Menu) => {}
            _ => out.push(Out::Touch(t)),
        }
    }

    // --- menus, questions, windows ------------------------------------------
    fn open_menu(&mut self, hit: Hit, at: Point, game: &dyn Game) -> bool {
        let items = matches!(hit.id, Id::Cell(..) | Id::Worn(..));
        if items {
            match Self::thing(&hit, game) {
                Some((grid, key)) => self.picked.grab(grid, key),
                None => return true,
            }
        }
        let Some((title, rows)) = game.menu(hit.id, &self.picked) else {
            return false;
        };
        if rows.is_empty() {
            return false;
        }
        self.cancel();
        self.tips.hush();
        self.focus = None;
        let mut menu = Menu::new(at, title, rows);
        if let (true, Some(grid)) = (items && self.picked.keys.len() > 1, self.picked.grid) {
            let held = game.held(Load::Items(grid), &self.picked);
            menu.icons = held.icons.into_iter().flatten().map(|i| i.0).collect();
            menu.note = game.weight(&self.picked);
        }
        self.menu = Some(menu);
        self.layers.menu += 1;
        self.layers.menu_on = hit.on;
        self.layers.menu_items = items;
        true
    }
    /// A menu below a button, or without one a second menu for the picked
    /// things, where the first one was.
    pub fn show_menu(&mut self, by: Option<Id>, title: String, rows: Vec<Line>) {
        let picked = self.picked.grid.zip(self.picked.keys.first());
        let mut spots = self.spots.iter().rev();
        let own = spots.find(|s| match (s.id, picked) {
            (id, _) if by.is_some() => by == Some(id),
            (Id::Cell(g, _), Some((grid, key))) => g == grid && s.key == Some(*key),
            _ => false,
        });
        let Some((on, r)) = own.map(|s| (s.on, s.rect)) else {
            return;
        };
        let at = self.unit.design([r[0] + r[2] / 2., r[1] + r[3] / 2.]);
        self.cancel();
        self.tips.hush();
        (self.focus, self.menu) = (None, Some(Menu::new(at, title, rows)));
        self.layers.menu += 1;
        (self.layers.menu_on, self.layers.menu_items) = (on, by.is_none());
    }
    /// The menu key: the thing under the pointer, else the last one selected.
    fn menu_by_key(&mut self, game: &dyn Game) -> bool {
        let last = self.picked.grid.zip(self.picked.keys.last().copied());
        let spot = match self.hot.and_then(|(id, _)| self.spot(id)) {
            Some(s) if s.traits.has(Traits::MENU) => Some(s),
            _ => self.spots.iter().rev().find(|s| {
                matches!((s.id, last), (Id::Cell(g, _), Some((grid, key)))
                    if g == grid && self.alive(s.on) && s.key == Some(key))
            }),
        };
        let Some((hit, r)) = spot.map(|s| (Hit::from(s), s.rect)) else {
            return false;
        };
        let at = self.unit.design([r[0] + r[2] / 2., r[1] + r[3] / 2.]);
        let open = self.open_menu(hit, at, game) && self.menu.is_some();
        if open && let Some(m) = &mut self.menu {
            // The first row is ready for Enter.
            m.stroke(Stroke::new(Code::Down, Mods::default()));
        }
        open
    }
    fn pick(&mut self, p: Pick, id: Id, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        match p {
            Pick::Stay => {}
            Pick::Close => self.menu = None,
            Pick::Off(why) => out.push(Out::Refused(id, why.into())),
            Pick::Run(does) => {
                self.menu = None;
                self.run(does, now, game, out);
            }
        }
    }
    /// Does what concerns only the interface, and passes on the rest.
    pub fn run(&mut self, does: Does, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        match does {
            Does::Order(Order::Toggle(w, page) | Order::Open(_, w, page))
                if !game.stands(w, page) =>
            {
                out.push(Out::Do(does));
            }
            Does::Order(Order::Toggle(w, page)) => self.windows.toggle(w, page, now),
            Does::Order(Order::Close(w)) => self.close(w, now),
            Does::Order(Order::Look(who)) => self.windows.viewed = Some(who),
            Does::Order(Order::Open(who, w, page)) => {
                self.windows.viewed = Some(who);
                self.windows.show(w, page, now);
            }
            Does::Order(Order::Items(Verb::Split)) => {
                let one = match (self.picked.grid, &self.picked.keys[..]) {
                    (Some(grid), [key]) => game.count(grid, *key),
                    _ => 0,
                };
                if one > 1 {
                    // Beside a merchant a number sells or buys.
                    let then = Then::Items(match self.picked.grid {
                        Some(Grid::Trader) => Verb::Buy,
                        Some(Grid::Bag(_)) if self.windows.open(Win::Trade) => Verb::Sell,
                        _ => Verb::Split,
                    });
                    let ask = self.split(one, then, game);
                    self.question(ask);
                }
            }
            _ => out.push(Out::Do(does)),
        }
    }
    /// The question how many of the one selected thing, with its picture.
    fn split(&self, most: u16, then: Then, game: &dyn Game) -> Ask {
        let load = Load::Items(self.picked.grid.unwrap_or(Grid::Storage));
        let icon = game.held(load, &self.picked).icons[0].map(|i| i.0);
        let mut ask = Ask::split(&self.title(game), most, then).about("", icon);
        if let (Some(grid), [key]) = (self.picked.grid, &self.picked.keys[..]) {
            ask.worth = game.worth(grid, *key, &ask.then, most);
        }
        ask
    }
    /// The name of the one selected thing.
    fn title(&self, game: &dyn Game) -> String {
        let key = self.picked.keys.first();
        let spot = self
            .spots
            .iter()
            .find(|s| key.is_some() && s.key.as_ref() == key);
        let tip = spot.and_then(|s| game.tip(s.id, false));
        tip.map_or(String::new(), |t| t.title)
    }
    /// Opens a question in front of everything. A running drag ends.
    pub fn question(&mut self, ask: Ask) {
        self.cancel();
        self.tips.hush();
        (self.menu, self.focus) = (None, None);
        self.ask = Some(ask);
        self.layers.ask += 1;
    }
    fn answer(&mut self, a: Answer, now: Ms, game: &dyn Game, out: &mut Vec<Out>) {
        let reply = match a {
            Answer::Stay => return,
            Answer::Drop => {
                self.ask = None;
                return;
            }
            Answer::Give(reply) => reply,
        };
        let Some(ask) = self.ask.take() else { return };
        match (ask.then, reply) {
            (Then::Drop(load, onto, mods), Reply::Number(n)) => {
                match game.verdict(load, &self.picked, onto) {
                    Verdict::Yes(_) if self.picked.keys.is_empty() => {}
                    Verdict::Yes(_) => out.push(Out::Drop {
                        load,
                        onto,
                        mods,
                        count: Some(n),
                    }),
                    Verdict::No(why) => out.push(Out::Unfit(onto, why)),
                }
            }
            (Then::Do(does), Reply::Yes) => self.run(does, now, game, out),
            (then, reply) => out.push(Out::Reply(then, reply)),
        }
    }
    fn close(&mut self, w: Win, now: Ms) {
        if self.windows.close(w, now) {
            self.windows.shut_by_hand(now);
        }
        if let Win::Tip(n) = w {
            self.pins.drop(n);
        }
    }
    /// T: the tooltip that shows now becomes a small window.
    fn pin(&mut self, now: Ms, game: &dyn Game) -> bool {
        let Some((tip, rect, _)) = self.tip(now, game) else {
            return false;
        };
        self.keep_tip(tip, rect, now);
        true
    }
    /// Keeps a tooltip as a small window beside its thing.
    pub fn keep_tip(&mut self, tip: Tip, rect: Rect, now: Ms) {
        let slot = self.pins.pin(tip);
        let win = Win::Tip(slot);
        let [_, _, w, h] = win.start(self.windows.area);
        let spot = self.unit.design_rect(rect);
        let [x, y] = tip::place(spot, [w, h], self.windows.area, &[]);
        self.windows.put(win, [x, y, w, h]);
        self.windows.show(win, 0, now);
        self.tips.hush();
    }

    // --- keys ---------------------------------------------------------------
    /// A key going down: text field, question, menu, drag, front window, game.
    pub fn key(&mut self, s: Stroke, now: Ms, game: &dyn Game) -> Vec<Out> {
        self.said.clear();
        self.held(s.mods);
        self.fresh(game);
        let mut out = vec![];
        if !self.layers.asleep && !self.own_key(s, now, game, &mut out) {
            out.push(Out::Key(s));
        }
        self.settle(now, game, false);
        out
    }
    fn own_key(&mut self, s: Stroke, now: Ms, game: &dyn Game, out: &mut Vec<Out>) -> bool {
        if let Some(f) = self.focus {
            if matches!(s.code, Code::Esc | Code::Enter) {
                self.focus = None;
                // The save window ends its name field itself.
                return f != Field::Search(Win::Saves);
            }
            // Letters with Ctrl never reach the game from here either.
            if self.entry(f).stroke(s) || matches!(s.code, Code::Char(_)) {
                return true;
            }
        }
        if let Some(ask) = &mut self.ask {
            let answer = ask.stroke(s);
            self.answer(answer, now, game, out);
            return true;
        }
        if s.repeat && !s.repeats() {
            return true;
        }
        if let Some(m) = &mut self.menu {
            let row = m.hot.unwrap_or(0);
            let pick = m.stroke(s);
            self.pick(pick, Id::Menu(0, row), now, game, out);
            return true;
        }
        if s.code == Code::Esc && self.carry.is_some() {
            self.cancel();
            return true;
        }
        match s.code {
            Code::Esc => match self.windows.front() {
                // Defeat and the end of a chapter close by their answers only.
                Some(Win::End) => false,
                Some(w) => {
                    self.close(w, now);
                    true
                }
                None => false,
            },
            Code::Char('A') if s.mods.ctrl => {
                let Some(grid) = self.grid() else {
                    return false;
                };
                self.picked.all(grid, &game.found(grid));
                self.picked.loosen(|g, k| game.equipped(g, k));
                true
            }
            // A thing is examined instead, which the item windows know. With
            // Alt its long tooltip stays.
            Code::Char('T') if !s.mods.ctrl && !s.mods.shift => {
                let hot = self.hot.and_then(|h| self.spot(h.0));
                let thing = hot.is_some_and(|spot| spot.key.is_some());
                (s.mods.alt || !thing) && self.pin(now, game)
            }
            Code::Menu => self.menu_by_key(game),
            Code::F(10) if s.mods.shift => self.menu_by_key(game),
            _ => false,
        }
    }
    /// The grid that keys mean: the one under the pointer, the one with the
    /// selection, or the first one of the front window.
    fn grid(&self) -> Option<Grid> {
        let of = |id| match id {
            Id::Cell(grid, _) => Some(grid),
            _ => None,
        };
        let front = Surface::Win(self.windows.page()?);
        let shown = |g: &Grid| {
            let cell = |s: &Spot| of(s.id) == Some(*g) && self.alive(s.on);
            self.spots.iter().any(cell)
        };
        self.hot
            .and_then(|h| of(h.0))
            .or(self.picked.grid.filter(shown))
            .or_else(|| {
                let mut cells = self.spots.iter().filter(|s| s.on == front);
                cells.find_map(|s| of(s.id))
            })
    }

    // --- after every event and picture --------------------------------------
    /// Things that were moved away or filtered out are no longer selected.
    fn fresh(&mut self, game: &dyn Game) {
        if let Some(grid) = self.picked.grid {
            self.picked.keep(&game.order(grid));
        }
    }
    /// Drops everything that lost its ground, then looks at what lies under the
    /// pointer now.
    fn settle(&mut self, now: Ms, game: &dyn Game, moved: bool) {
        self.fresh(game);
        let hold = self.gesture.hold();
        if hold.is_some_and(|h| h.stage != Stage::Spent && !self.alive(h.hit.on)) {
            self.cancel();
        }
        let empty = self.picked.keys.is_empty();
        if empty && matches!(&self.carry, Some(c) if matches!(c.load, Load::Items(_))) {
            self.cancel();
        }
        if self.menu.is_some()
            && (!self.alive(self.layers.menu_on) || self.layers.menu_items && empty)
        {
            self.menu = None;
        }
        let open = |f: Field| f.searched().is_some_and(|w| self.windows.open(w));
        if self.focus.is_some_and(|f| !open(f)) {
            self.focus = None;
        }
        // The next time a window opens it shows everything again.
        let drawn = self.windows.drawn();
        let seen = |f: Field| drawn.iter().any(|w| Some(w.win) == f.searched());
        self.searches.retain(|(f, _)| seen(*f));
        self.follow(now, game);
        self.look(now, moved);
    }
    fn look(&mut self, now: Ms, moved: bool) {
        let awake = self.layers.present && !self.layers.asleep;
        let hit = awake.then(|| self.hit(self.gesture.at));
        let hit = if self.led.is_some() {
            self.led_spot().map(Hit::from)
        } else if self.walking() && self.menu.is_none() && !self.asking() {
            self.walk_spot().map(Hit::from)
        } else {
            hit
        };
        let hold = self.gesture.hold();
        let hot = hit.filter(|h| match hold {
            // The pressed spot owns the pointer: nothing else lights up.
            Some(p) => p.stage == Stage::Pressed && p.hit.id == h.id,
            None => self.menu.is_none() || h.on == Surface::Menu,
        });
        let hot = hot.filter(|h| !matches!(h.id, Id::World | Id::Block(_)));
        if self.hot.map(|h| h.0) != hot.map(|h| h.id) {
            self.hot = hot.map(|h| (h.id, now));
            self.hear_reach(moved, now);
        }
        self.glow.set(hot.map(|h| h.id), now, self.motion);
        let quiet = hold.is_some() || self.menu.is_some();
        let tip = hot.filter(|h| !quiet && h.traits.has(Traits::TIP));
        self.tips.rest(tip.map(|h| h.id), moved, now);
        if hold.is_none()
            && let (Some(m), Some(hit)) = (&mut self.menu, hit)
        {
            let row = match hit.id {
                Id::Menu(depth, row) => Some((depth, row)),
                _ => None,
            };
            m.over(
                self.unit.design(self.gesture.at),
                row,
                now,
                self.windows.area,
            );
        }
    }
}
