//! The page Bag: the figure with everything it wears, the numbers that change
//! with it, and the bag. The grid, its tooltips, menu and drags come from the
//! shared item windows. The list of a worn place is in `bag/fits.rs`, the three
//! outfits are in `bag/outfits.rs`.
use super::*;
use crate::gate::{
    campaign,
    inventory::{self, Slot},
    transfer::{Holder, Pick, Tried, plain_attack},
    ui::{
        gesture::Stage,
        look::{BAR, PITCH, left, plain, sign::Sign, strong, top},
        spot::{self, Grid, Point, Surface, Track},
        tip::{Row, Tone},
        windows::{Deal, Fitting, paint, tone_of},
    },
};

use render::device::Argb;
use vtm_game::rpg::dark_ages;

mod doll;
mod facts;
mod fits;
pub(in crate::gate) mod outfits;
pub(in crate::gate) use facts::level;
pub(in crate::gate) mod recut;

pub const READY: bool = true;

/// The figure itself: it turns.
pub const NICHE: Id = Id::Button(Button::Other(5101));
/// The ground of the open list.
const GROUND: Id = Id::Button(Button::Other(5102));
/// Closes the open list.
const SHUT: Id = Id::Button(Button::Other(5103));
/// Everything that lasts on the person, on the next page.
const MORE: Id = Id::Button(Button::Other(5104));
const ARROWS: Id = Id::Button(Button::Other(5105));
/// The first of the numbers beside the figure. The outfits lie before them.
const NUMBERS: u16 = 5110;

/// The least place for three columns side by side.
const THREE: f32 = 940.;
const LEFT: f32 = 256.;
const GAP: f32 = 32.;
/// What the scroll bar of the bag takes of the margin of the window.
const MARGIN: f32 = 14.;

/// Whether something of this height stands in the part that is shown.
fn sees([from, to]: Point, y: f32, high: f32) -> bool {
    y + high > from + 1. && y < to - 1.
}

#[derive(Default)]
pub struct State {
    facts: Option<facts::Facts>,
    medals: Option<outfits::Medals>,
    /// The place whose list is open.
    open: Option<Slot>,
    /// Something was worn there in the last picture.
    wore: bool,
    fits: Option<fits::Fits>,
    trial: Option<Trial>,
    /// Where the figure was drawn, in real pixels.
    niche: Option<Rect>,
    /// The rows of the bag that had room in the last picture.
    rows: u16,
    /// Where the pointer was when it last turned the figure.
    grip: Option<f32>,
    /// The press that has been looked at already.
    press: Option<Point>,
}
impl State {
    /// Puts the open list away. False when there is none.
    pub fn fold(&mut self) -> bool {
        (self.fits, self.wore) = (None, false);
        self.open.take().is_some()
    }
}

/// Esc puts the open list away, unless something above it wants the key.
pub(in crate::gate) fn escape(ui: &mut crate::gate::ui::Ui) -> bool {
    let above = ui.focus.is_some() || ui.ask.is_some() || ui.menu.is_some();
    let front = ui.windows.front() == Some(WIN);
    front && !above && ui.carry.is_none() && ui.screen.windows.bag.fold()
}

/// What a fight changes for the bag: whose turn it is and what is left of it.
type Moment = (bool, u32, usize, [bool; 4]);
fn moment(g: &Gate) -> Moment {
    let r = &g.rules;
    let now = [r.spent, r.stepping, g.walk.is_some(), g.can_drop()];
    (g.fighting(), g.round, g.turn, now)
}

/// What the numbers would be with the thing under the pointer.
#[derive(Clone, Debug, PartialEq)]
struct Trial {
    what: What,
    turn: u32,
    /// The places that would change. Only an outfit shows what would lie there.
    places: Vec<(Slot, Option<Shown>)>,
    /// For the lists.
    numbers: Tried,
    /// For the blade or the bare hands, and for the bow or the gun.
    arms: [Option<Arm>; 2],
}
impl Trial {
    fn place(&self, s: Slot) -> Option<Option<Shown>> {
        self.places.iter().find(|x| x.0 == s).map(|x| x.1)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Thing(Grid, spot::Key),
    /// A line of the open list.
    Line(usize),
    Outfit(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Thing(&'static str, Tone),
    Nothing,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arm {
    numbers: Tried,
    /// What the weapon would do: lethal or bashing.
    kind: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Shows what fits there, or puts it away again.
    Open(Slot),
    Wear(Holder, Pick, Person, Slot),
    TakeOff(Person, Slot),
    Turn(f32),
    /// Five jewels of the first kind into one of the second.
    Recut(Person, inventory::Item, inventory::Item),
    /// One of the three outfits goes on.
    Dress(Person, u8),
    /// What is worn is kept there.
    Keep(Person, u8),
    Forget(Person, u8),
}
impl Deed {
    fn order(self) -> Does {
        Does::Order(Order::Deed(super::super::Deed::Bag(self)))
    }
    fn does(self) -> Vec<Does> {
        vec![self.order()]
    }
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    match d {
        Deed::Open(slot) => {
            // Both clicks can land before the next paint. Remember the
            // occupied slot here, before the second press takes it off.
            let who = g.ui.screen.windows.frame.who;
            let wore = g.items_worn(who, slot).is_some();
            let mine = &mut g.ui.screen.windows.bag;
            let same = mine.open == Some(slot);
            mine.fold();
            mine.open = (!same).then_some(slot);
            mine.wore = wore;
        }
        // Why it was refused stands in the line of the game.
        Deed::Wear(owner, pick, who, slot) => {
            let _ = g.wear(h, owner, pick, who, slot);
            g.items.stale();
        }
        Deed::TakeOff(who, slot) => {
            let _ = g.take_off(h, who, slot);
            g.items.stale();
        }
        Deed::Turn(by) => g.turn_preview(by),
        Deed::Recut(who, gem, new) => recut::run(g, h, who, gem, new),
        Deed::Dress(who, n) => {
            let _ = g.wear_outfit(h, who, n.into());
            g.items.stale();
        }
        Deed::Keep(who, n) => {
            let _ = g.keep_outfit(who, n.into());
        }
        Deed::Forget(who, n) => {
            let _ = g.forget_outfit(who, n.into());
        }
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        if let Some(n) = outfits::number(t.id) {
            // The second click of a pair would only answer the first.
            if t.kind != Kind::Click(1) {
                return vec![];
            }
            let (who, at) = (s.windows.frame.who, n as u8);
            return match g.campaign.wardrobe.get(who, n) {
                Some(_) => Deed::Dress(who, at).does(),
                None => Deed::Keep(who, at).does(),
            };
        }
        let mine = &mut s.windows.bag;
        match (t.kind, t.id) {
            (Kind::Click(1), Id::Worn(_, slot)) if t.mods == Mods::default() => {
                Deed::Open(slot).does()
            }
            (Kind::Click(n), Id::Row(List::Fits, k)) => {
                let fits = mine.fits.as_ref();
                fits.and_then(|f| f.click(k as usize, n))
                    .map_or(vec![], Deed::does)
            }
            (Kind::Click(_), SHUT) => {
                mine.fold();
                vec![]
            }
            (Kind::Click(_), MORE) => {
                let who = s.windows.frame.who;
                vec![Does::Order(Order::Open(who, WIN, SHEET))]
            }
            (Kind::Wheel(n), NICHE) => Deed::Turn(15. * n.signum()).does(),
            _ => vec![],
        }
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, long: bool) -> Option<Tip> {
        let mine = &s.windows.bag;
        if let Some(n) = outfits::number(id) {
            return mine.medals.as_ref()?.tip(n);
        }
        match id {
            Id::Row(List::Fits, n) => {
                let fits = mine.fits.as_ref()?;
                let (grid, key) = fits.thing(n as usize)?;
                let mut tip = g.thing_tip(grid, key, long)?;
                // What is worn stands in the first line, and one click wears.
                tip.twin = None;
                tip.rows.retain(|r| !matches!(r, Row::Key(..)));
                let key = fits.key(n as usize);
                tip.rows
                    .extend(key.map(|(k, does)| Row::Key(k.into(), does.into())));
                Some(tip)
            }
            NICHE => Some(Tip {
                title: s.windows.frame.who.name().into(),
                rows: vec![Row::Key("Drag, wheel or arrow keys".into(), "Turn".into())],
                ..Tip::default()
            }),
            id => mine.facts.as_ref()?.tip(id),
        }
    }
    fn menu(&self, _: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let n = outfits::number(id)?;
        s.windows.bag.medals.as_ref()?.menu(n)
    }
    fn load(&self, _: &Gate, _: &view::State, id: Id) -> Option<Load> {
        // The kit only keeps the pointer. `watch` turns the figure with it.
        (id == NICHE).then_some(Load::Old)
    }
    fn press(&self, g: &Gate, _: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        let over = g.ui.hot.is_some_and(|h| h.0 == NICHE);
        if !over || m != Mods::default() {
            return None;
        }
        let by = match k {
            Dik::LEFT => -20.,
            Dik::RIGHT => 20.,
            _ => return None,
        };
        Some(Deed::Turn(by).does())
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let who = s.windows.frame.who;
        let mine = &mut s.windows.bag;
        facts::Facts::renew(&mut mine.facts, g, who);
        outfits::Medals::renew(&mut mine.medals, g, who);
        match mine.open {
            Some(slot) => fits::Fits::renew(&mut mine.fits, g, who, slot),
            None => mine.fits = None,
        }
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let mut mine = std::mem::take(&mut g.ui.screen.windows.bag);
        mine.watch(g);
        g.ui.screen.windows.bag = mine;
    }
    fn called(&self, g: &mut Gate, _: Panel) {
        g.ui.screen.windows.bag.fold();
    }
}

impl State {
    fn watch(&mut self, g: &mut Gate) {
        let here = |w: &crate::gate::ui::window::Window| w.dies.is_none() && w.page == BAG;
        if !g.ui.windows.get(WIN).is_some_and(here) {
            self.fold();
            (self.niche, self.trial, self.grip) = (None, None, None);
            return;
        }
        let who = g.ui.screen.windows.frame.who;
        if self.fits.as_ref().is_some_and(|f| f.who != who) {
            self.fold();
        }
        self.press_elsewhere(g);
        // The first of two clicks opened the list, the second emptied the place.
        if let Some(slot) = self.open {
            let on = g.items_worn(who, slot).is_some();
            let over = g.ui.hot.is_some_and(|h| h.0 == Id::Worn(who, slot));
            if self.wore && !on && over {
                self.fold();
            } else {
                self.wore = on;
            }
        }
        self.turn(g);
        let what = self.meant(g);
        let turn = g.items.turn;
        let known = |t: &Trial| Some(t.what) == what && t.turn == turn;
        if !self.trial.as_ref().is_some_and(known) {
            self.trial = what.and_then(|w| self.attempt(g, w, who));
        }
    }
    /// A press beside the open list closes it.
    fn press_elsewhere(&mut self, g: &Gate) {
        let hold = g.ui.gesture.hold().filter(|h| h.stage == Stage::Pressed);
        let at = hold.map(|h| h.at);
        if self.press == at {
            return;
        }
        self.press = at;
        let own = |id: Id| {
            let track = Track::List(List::Fits);
            matches!(id, Id::Worn(..) | Id::Row(List::Fits, _) | GROUND | SHUT)
                || id == Id::Thumb(track)
                || id == Id::Rail(track)
                || id == Id::Block(Surface::Screen)
        };
        if hold.is_some_and(|h| !own(h.hit.id)) {
            self.fold();
        }
    }
    /// The figure follows the pointer that holds it.
    fn turn(&mut self, g: &mut Gate) {
        let at = g.ui.carry.as_ref().filter(|c| c.from == NICHE);
        let at = at.map(|c| (c.start[0], c.at[0]));
        let Some((start, now)) = at else {
            self.grip = None;
            return;
        };
        let by = now - self.grip.replace(now).unwrap_or(start);
        if by != 0. {
            g.turn_preview(by * 0.9);
        }
    }
    /// The thing that is carried or lies under the pointer.
    fn meant(&self, g: &Gate) -> Option<What> {
        if let Some(c) = &g.ui.carry {
            return match (c.load, &g.ui.picked.keys[..]) {
                (Load::Items(grid), [key]) => Some(What::Thing(grid, *key)),
                _ => None,
            };
        }
        let hot = g.ui.hot?.0;
        if let Some(n) = outfits::number(hot) {
            return Some(What::Outfit(n));
        }
        match hot {
            Id::Row(List::Fits, n) => Some(What::Line(n as usize)),
            Id::Cell(grid, n) => {
                let key = g.items.list(grid)?.shown().get(usize::from(n))?;
                Some(What::Thing(grid, *key))
            }
            _ => None,
        }
    }
    fn attempt(&self, g: &Gate, what: What, who: Person) -> Option<Trial> {
        let (item, slot, numbers) = match what {
            What::Outfit(n) => return self.medals.as_ref()?.trial(g, n),
            What::Line(n) => {
                let (item, numbers) = self.fits.as_ref()?.numbers(n)?;
                (item, self.open?, numbers)
            }
            What::Thing(grid, key) => {
                let cell = g.items_cell(grid, key)?;
                let slot = cell.item.slot()?;
                let mine = matches!(grid, Grid::Bag(p) | Grid::Worn(p) if p == who);
                if mine && cell.worn {
                    return None;
                }
                let fitting = Fitting::new(&g.campaign, who)?;
                let mut numbers = fitting.try_on(g, &cell, mine)?;
                level(g, who, &mut numbers);
                (cell.item, slot, numbers)
            }
        };
        // Everything else changes the weapon that is drawn.
        let bow = match slot {
            Slot::Main | Slot::Off => false,
            Slot::Ranged => true,
            _ => {
                let bow = self.facts.as_ref().and_then(|f| f.bow.as_ref());
                bow.is_some_and(|b| b.ready)
            }
        };
        let kind = held(g, who, item).and_then(|b| harm(g, who, b, bow));
        let arm = Some(Arm { numbers, kind });
        Some(Trial {
            what,
            turn: g.items.turn,
            places: vec![(slot, None)],
            numbers,
            arms: if bow { [None, arm] } else { [arm, None] },
        })
    }
}

/// The bag of this person with this weapon in the hand.
fn held(g: &Gate, who: Person, item: inventory::Item) -> Option<inventory::Bag> {
    if !matches!(item.slot()?, Slot::Main | Slot::Ranged) {
        return None;
    }
    let mut bag = g.campaign.bag_of(who)?.clone();
    bag.add(item, 1);
    (bag.worn(item) || bag.equip(item)).then_some(bag)
}
/// Whether the weapon of this bag wounds or bruises: the bow or the gun, or
/// what the hand holds.
fn harm(g: &Gate, who: Person, mut bag: inventory::Bag, bow: bool) -> Option<&'static str> {
    let sheet = g.campaign.sheet(g.campaign.party.index(who)?);
    (bag.ranged, bag.sheathed) = (bow, false);
    let f = Gate::fighter_with_gear(&sheet, &bag, 0);
    let kind = plain_attack(&bag).inflicted_damage(f, dark_ages::RAT);
    Some(kind.label())
}

/// Whose figure the window shows, with the place and the ground for its live
/// view: the niche in 640 x 480 units and the marble behind it.
pub(in crate::gate) fn live(g: &Gate) -> Option<(usize, (Rect, Argb))> {
    let mine = &g.ui.screen.windows;
    let [x, y, w, h] = mine.bag.niche.filter(|_| g.new_screen())?;
    let i = g.campaign.party.index(mine.frame.who)?;
    let (wide, high) = g.target_size();
    let (a, b) = (640. / wide.max(1) as f32, 480. / high.max(1) as f32);
    let [_, r, green, blue] = doll::STONE.to_be_bytes();
    let rect = [x * a, y * b, (x + w) * a, (y + h) * b];
    let i = Some(i).filter(|&i| i < g.units.len())?;
    Some((i, (rect, Argb::new(255, r, green, blue))))
}

pub(in crate::gate) fn foot(g: &Gate, ui: &Ui) -> Low {
    let (keys, right) = g.items_foot(ui, WIN);
    Low {
        keys: keys.iter().map(|&(k, s)| (k.to_owned(), s)).collect(),
        right: right.unwrap_or_default(),
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, body: Rect, who: Person) {
    // The page reads its own memory while it draws with everything else.
    let mine = std::mem::take(&mut p.ui.screen.windows.bag);
    let wide = g.items.pane_wide(WIN, 0).max(7. * PITCH - 4.);
    // A scroll bar stands in the margin of the window, so that the grid ends
    // under the row of the tabs whether it scrolls or not.
    let bag = wide + BAR - MARGIN;
    let [x, y, w, h] = body;
    let mut niche = None;
    if w >= THREE {
        // What is left over goes to the gaps, at most as in the drawing.
        let middle = (w - LEFT - bag - 2. * GAP).clamp(300., 392.);
        let gap = (w - LEFT - bag - middle) / 2.;
        let seen = [y, y + h];
        facts::column(p, &mine, [x, y, LEFT, h], seen);
        let r = [x + LEFT + gap, y, middle, h];
        niche = doll::show(g, p, &mine, r, seen, who);
    } else {
        // The figure keeps its size. The numbers follow below it.
        let half = (w - bag - 20.).max(200.);
        let doll = h.max(doll::LEAST);
        let full = doll + 16. + facts::HIGH;
        let area = [x, y, half, h];
        p.scroll(Track::Page(WIN), area, full, |p, [x, y, w, _], seen| {
            niche = doll::show(g, p, &mine, [x, y, w, doll], seen, who);
            let below = [x, y + doll + 16., w, facts::HIGH];
            facts::column(p, &mine, below, seen);
        });
    }
    let side = [x + w - bag, y, bag, h];
    let rows = things(g, p, side, who);
    if let (Some(slot), Some(fits)) = (mine.open, &mine.fits) {
        fits::show(g, p, fits, slot, side);
    }
    let back = &mut p.ui.screen.windows.bag;
    *back = mine;
    (back.niche, back.rows) = (niche, rows);
}

/// The grid of the bag: as many empty places as have room, so that only
/// things ever make it scroll.
pub(in crate::gate) fn deal(ui: &Ui, who: Person) -> Deal {
    let bag = Deal::bag(WIN, who);
    match ui.screen.windows.bag.rows {
        0 => bag,
        rows => bag.size(bag.cols, rows),
    }
}

/// The bag with its search, order, filter and weight. Returns the rows that
/// have room.
fn things(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, who: Person) -> u16 {
    let wide = g.items.pane_wide(WIN, 0);
    if wide <= 0. {
        return 0;
    }
    g.items_tools(p, [r[0], r[1], wide], WIN, Grid::Bag(who), "Search the bag");
    let (_, below) = top(r, paint::TOOLS);
    // Whole rows, so that no cell is cut while nothing is scrolled.
    let room = below[3] - paint::WEIGHT - 12.;
    let rows = ((room - 12. + 4.) / PITCH).floor().max(1.);
    let high = rows * PITCH - 4. + 12.;
    let (well, _) = top(below, high);
    g.items_pane(p, left(well, wide).0, WIN, 0);
    g.items_weight(p, [r[0], below[1] + high + 12., wide], who);
    rows as u16
}
