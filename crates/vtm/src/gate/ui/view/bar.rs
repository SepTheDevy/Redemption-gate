//! The bar: cells, tabs, dividers, rows and lock.
//!
//! What a cell shows is always what a key on it presses: both come from
//! `Gate::bar_picture`. The rules decide everything else, this file only asks.
mod hand;
mod price;
#[cfg(test)]
mod tests;
mod words;
use super::super::super::{bar as old, interface::TABS, *};
use super::super::{
    carry::Load,
    hotbar::{self, COLUMNS, Cost, Picture, ROWS, Source},
    spot::{Button, Id},
};
use super::{Show, State as Screen, Toll};
use bar::Tile;
#[allow(unused_imports)]
pub use hand::{drop, escape, hold, load, strayed, touch, verdict};
pub use price::prices;
#[allow(unused_imports)]
pub use words::{Variant, menu, tip, variants};

/// The spots of this part that have no name of their own.
pub const LOCK: Id = Id::Button(Button::Other(700));
pub const PLUS: Id = Id::Button(Button::Other(701));
pub const MINUS: Id = Id::Button(Button::Other(702));
/// The cross on the name plate of a filter.
pub const PLATE: Id = Id::Button(Button::Other(703));
/// The ground of the bar between its spots.
pub const GROUND: Id = Id::Button(Button::Other(704));
const TAB: u16 = 710;
const MORE: u16 = 720;
const NOBODY: &str = "Unavailable now.";
/// The tab below the bar, 0 to 5 from the left.
pub fn tab(n: u8) -> Id {
    Id::Button(Button::Other(TAB + u16::from(n)))
}
/// The small "+" on the cell of this place. It opens the variants alone.
pub fn more(place: u8) -> Id {
    Id::Button(Button::Other(MORE + u16::from(place)))
}
fn numbered(id: Id, from: u16, many: usize) -> Option<usize> {
    let Id::Button(Button::Other(n)) = id else {
        return None;
    };
    let n = usize::from(n.checked_sub(from)?);
    (n < many).then_some(n)
}
/// The tabs from the left and the number the settings know them by.
const LISTS: [(Show, usize); 6] = [
    (Show::All, 0),
    (Show::Moves, old::MOVES),
    (Show::Defense, old::REACTIONS),
    (Show::Powers, old::POWERS),
    (Show::Custom, old::CUSTOM),
    (Show::Items, old::ITEMS),
];
const TOLLS: [(Toll, Cost); 5] = [
    (Toll::Action, Cost::Action),
    (Toll::Move, Cost::Movement),
    (Toll::Blood, Cost::Blood),
    (Toll::Will, Cost::Willpower),
    (Toll::Arrows, Cost::Arrows),
];
fn toll(cost: Cost) -> Toll {
    TOLLS[cost as usize].0
}
fn cost(toll: Toll) -> Cost {
    TOLLS[toll as usize].1
}

/// What the hand holds over the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// A thing and the place under it.
    Thing(Source, Option<u8>),
    /// A divider and the column it would stand in front of.
    Divider(u8, u8),
}
/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// What the game itself showed at the last picture: a key may change it
    /// as well as a hand.
    given: (usize, Option<Cost>),
    pub held: Option<Held>,
    /// What was taken from the bar, and from whose bar.
    lifted: Option<(Load, Person, Tile)>,
    /// Parts of a step of the wheel.
    spare: f32,
}

/// One place of the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub id: Id,
    pub tile: Tile,
    /// None on an empty place.
    pub icon: Option<&'static str>,
    /// The small second picture of a combined move.
    pub second: Option<&'static str>,
    /// Arrows shot at once, 0 for everything else.
    pub times: u8,
    /// The key that presses it, only in the first row.
    pub key: String,
    pub count: Option<u16>,
    /// The scarcest thing it takes.
    pub mark: Option<Toll>,
    pub variants: bool,
    /// The share of the time left while the command waits for its moment.
    pub kept: Option<f32>,
    /// Chosen and waiting for a target.
    pub aimed: bool,
    /// Its effect lasts.
    pub running: bool,
    pub fresh: bool,
    /// It is in the hand now.
    pub lifted: bool,
    /// The drop would change this place.
    pub changed: bool,
    /// Why it cannot be used, in the words the press would give.
    pub off: Option<&'static str>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub id: Id,
    pub name: &'static str,
    pub on: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knob {
    pub id: Id,
    pub off: Option<&'static str>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub rows: u8,
    pub locked: bool,
    /// The columns the two dividers stand in front of.
    pub cuts: [u8; 2],
    /// The player's own order. Only this one has dividers and can be changed.
    pub arranged: bool,
    /// Row after row, only what is in sight.
    pub cells: Vec<Cell>,
    pub tabs: [Tab; 6],
    /// More columns of each part to the left and to the right.
    pub more: [[bool; 2]; 3],
    pub lock: Knob,
    pub plus: Knob,
    pub minus: Knob,
    /// Things standing in rows that are not in sight.
    pub waiting: usize,
    /// The name of the cost the bar is filtered by.
    pub plate: Option<&'static str>,
    /// The cells show what a drop would do.
    pub preview: bool,
}

/// Brings the bar and the screen to one mind. Asked once before each picture,
/// with what lies under the pointer.
pub fn settle(g: &mut Gate, s: &mut Screen, hot: Option<Id>) {
    g.sync_bar();
    let now = (g.settings.tab, g.campaign.bars.filter);
    let given = s.bar.given;
    if now != given {
        // A tab chosen by key ends a filter, as one chosen by hand does.
        let filter = now.1.filter(|_| now.0 == given.0 || now.1 != given.1);
        s.show = filter.map_or(listed(now.0), |c| Show::Taking(toll(c)));
    }
    match s.show {
        Show::Taking(t) => g.campaign.bars.filter = Some(cost(t)),
        show => {
            g.campaign.bars.filter = None;
            g.settings.tab = LISTS.iter().find(|l| l.0 == show).map_or(0, |l| l.1);
        }
    }
    s.bar.given = (g.settings.tab, g.campaign.bars.filter);
    let at = |id| match id {
        Id::Bar(n) => Some(usize::from(n)),
        id => numbered(id, MORE, hotbar::CELLS),
    };
    let under = (hot.and_then(at)).and_then(|n| g.bar_picture().get(n).copied());
    let aimed = || aimed(g).map(|k| Tile::Skill(Plan::Single(k)));
    let asked = under.filter(|&t| t != Tile::Gap).or_else(aimed);
    s.wants = asked.map_or_else(Vec::new, |t| prices(g, t));
    s.past = asked.is_some_and(price::past);
}
/// The move that waits for a target, chosen on the field or in the old list.
fn aimed(g: &Gate) -> Option<Attack> {
    g.armed.or(match g.panel {
        Panel::Targeting(_, k, _) => Some(k),
        _ => None,
    })
}
fn listed(tab: usize) -> Show {
    LISTS.iter().find(|l| l.1 == tab).map_or(Show::All, |l| l.0)
}

/// Everything the bar shows now.
pub fn view(g: &Gate, s: &Screen) -> View {
    let sight = g.bar_sight();
    let bar = g.own_bar();
    let arranged = g.bar_arranged();
    let before = g.bar_picture();
    let mut layout = std::borrow::Cow::Borrowed(bar.layout());
    let mut picture = before;
    let mut preview = false;
    let mut from = None;
    match s.bar.held {
        Some(Held::Thing(source, over)) => {
            if let Source::Place(n) = source {
                from = Some(n);
            }
            if let Some(place) = over
                && let Ok(Some(next)) = g.bar_preview(source, usize::from(place))
            {
                (picture, preview) = (next, true);
                from = picture
                    .iter()
                    .position(|&t| t == held_tile(source, &before));
            }
        }
        Some(Held::Divider(which, column)) if arranged => {
            let mut next = bar.clone();
            if next
                .divide(usize::from(which), usize::from(column), sight)
                .is_ok()
            {
                (picture, preview) = (next.layout().picture(), true);
                layout = std::borrow::Cow::Owned(next.layout().clone());
            }
        }
        _ => {}
    }
    let purse = price::Purse::of(g);
    let cells = (picture[..sight.places()].iter().enumerate())
        .map(|(n, &tile)| Cell {
            lifted: from == Some(n) && tile != Tile::Gap,
            changed: preview && tile != before[n],
            ..cell(g, &purse, n, tile)
        })
        .collect();
    let on = |show| s.show == show;
    let knob = |id, off| Knob { id, off };
    View {
        rows: sight.rows as u8,
        locked: sight.locked,
        cuts: layout.dividers().map(|c| c as u8),
        arranged,
        cells,
        tabs: std::array::from_fn(|n| Tab {
            id: tab(n as u8),
            name: TABS[LISTS[n].1],
            on: on(LISTS[n].0),
        }),
        more: std::array::from_fn(|d| match arranged {
            true => layout.beyond(d, sight),
            false => [false; 2],
        }),
        lock: knob(LOCK, None),
        plus: knob(PLUS, words::plus_off(sight.rows)),
        minus: knob(MINUS, words::minus_off(sight.rows)),
        waiting: g.bar_waiting(),
        plate: g.campaign.bars.filter.map(Cost::label),
        preview,
    }
}
fn held_tile(source: Source, picture: &Picture) -> Tile {
    match source {
        Source::Place(n) => picture.get(n).copied().unwrap_or(Tile::Gap),
        Source::Window(tile) => tile,
    }
}

fn cell(g: &Gate, purse: &price::Purse, n: usize, tile: Tile) -> Cell {
    let mut cell = Cell {
        id: Id::Bar(n as u8),
        tile,
        icon: None,
        second: None,
        times: 0,
        key: g.keys.place_key(n),
        count: None,
        mark: None,
        variants: false,
        kept: None,
        aimed: false,
        running: false,
        fresh: false,
        lifted: false,
        changed: false,
        off: None,
    };
    if tile == Tile::Gap {
        return cell;
    }
    if g.units.is_empty() {
        cell.off = Some(NOBODY);
        return cell;
    }
    let (_, _, icon, action) = g.face(tile);
    cell.icon = Some(icon);
    if let Tile::Skill(plan) = tile {
        cell.second = second(plan);
        match plan {
            Plan::Hail(n) => cell.times = n,
            // The same move again and again is told by its number.
            Plan::Series(s) if s.uniform() => {
                cell.second = None;
                cell.times = s.count() as u8;
            }
            _ => {}
        }
    }
    cell.count = count(g, tile);
    cell.mark = purse.scarcest(&prices(g, tile), price::past(tile));
    cell.variants = words::has_variants(g, tile);
    cell.kept = g.kept(action);
    cell.aimed = matches!(action, Action::Select(k) if aimed(g) == Some(k));
    cell.running = match tile {
        Tile::Blood(p) => g.power_lit(p),
        Tile::Use(Item::Torch) => g.campaign.bag.lit,
        _ => false,
    };
    cell.fresh = g.own_bar().is_new(tile);
    cell.off = g.tile_reason(tile);
    cell
}
/// The second half of a move that is made of two.
fn second(plan: Plan) -> Option<&'static str> {
    Some(match plan {
        Plan::Series(s) => s.0.into_iter().flatten().next_back()?.icon(),
        Plan::Pair(_, Attack::Strike) | Plan::Rise(true) | Plan::Ready(true) => Item::Sword.icon(),
        Plan::Pair(_, Attack::Shot) => Item::Bow.icon(),
        Plan::Pair(_, Attack::Riposte) => Item::Dagger.icon(),
        _ => return None,
    })
}
/// How many times it can still be used, for things that run out.
fn count(g: &Gate, tile: Tile) -> Option<u16> {
    let bag = &g.campaign.bag;
    Some(match tile {
        // It burns on without a spare one, and a zero would look like none.
        Tile::Use(Item::Torch) => Some(bag.count(Item::Torch)).filter(|&n| n > 0)?,
        Tile::Use(i) => bag.count(i),
        Tile::Skill(Plan::Single(Attack::Shot)) => match bag.gun() {
            Some(gun) => bag.load(gun).total().into(),
            None => bag.count(Item::Arrow),
        },
        _ => return None,
    })
}
