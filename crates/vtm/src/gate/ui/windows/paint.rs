//! Draws what every item window shares: search and filters, a pane with its
//! grids, a worn place, the weight line and the words of the foot. It reads the
//! `Items` and what lies in the hand, and decides nothing.
use super::{
    grid::{HEADING, Part, plan, settle, whole},
    *,
};
use crate::gate::ui::{
    carry::{Load, Verdict},
    look::{
        BAR, Button, CELL, Item as Look, Note, Paint, Shine, Size, hue::*, inner, plain,
        sign::Sign, strong,
    },
    screen::place::{NOTE, Part::Dock, Screen},
    scroll::Scroll,
    spot::{Button as Press, Point, Rect, Track, Traits, within},
    view::line,
};

/// Height of the search line, of the signs below it, and the gaps.
const SEARCH: f32 = 36.;
const SIGNS: [f32; 2] = [46., 34.];
/// Height of the whole head of a grid: search, filters and the gap to the well.
pub const TOOLS: f32 = SEARCH + 8. + SIGNS[1] + 10.;
/// Height of the weight line with its words.
pub const WEIGHT: f32 = 44.;

/// What lies in the hand, looked up once per pane.
struct Hand {
    from: Option<Grid>,
    /// The one jewel that is carried.
    gem: Option<Item>,
    /// It is carried to the open item card: only jewels matter now.
    bench: bool,
    coins: u32,
}

impl Items {
    /// Outer size of the well of a pane for a height of the window. A pane that
    /// must scroll has its bar in the `BAR` units beside the well.
    pub fn pane_wide(&self, win: Win, pane: u8) -> f32 {
        let own = self.pane(win, pane);
        own.iter().map(|l| l.deal.width()).fold(0., f32::max)
    }
    /// Things, weight in tenths of a kilogram and worth of a whole pane.
    pub fn sum(&self, win: Win, pane: u8) -> (usize, u32, u32) {
        let own = self.pane(win, pane);
        let add = |s: (usize, u32, u32), l: &&List| (s.0 + l.things, s.1 + l.weight, s.2 + l.worth);
        own.iter().fold((0, 0, 0), add)
    }
}

impl Gate {
    fn dragged(&self, ui: &Ui) -> Hand {
        let load = ui.carry.as_ref().map(|c| c.load);
        let from = match load {
            Some(Load::Items(grid)) => Some(grid),
            _ => None,
        };
        let gem = match (from, &ui.picked.keys[..]) {
            (Some(_), &[spot::Key::Kind(i)]) if i.is_stone() => Some(i),
            _ => None,
        };
        Hand {
            from,
            gem,
            bench: gem.is_some()
                && self
                    .items
                    .card
                    .as_ref()
                    .is_some_and(|c| c.piece().is_some()),
            coins: self.campaign.bag.wealth(),
        }
    }

    /// Search field, sorting and the filters: `TOOLS` high.
    pub(in crate::gate) fn items_tools(
        &self,
        p: &mut Paint<'_, '_>,
        [x, y, w]: [f32; 3],
        win: Win,
        grid: Grid,
        hint: &str,
    ) {
        let sort = Button::new(
            Id::Button(Press::Sort(grid)),
            self.campaign.tags.sort.name(),
        );
        let sort = sort.sign(Sign::Order).size(Size::Middle).list();
        let left = p.button_left_of([x + w, y], sort);
        // A window has one search on a side: a second bag there passes no hint.
        if !hint.is_empty() {
            let deals = self.items.stamp.as_ref().map_or(&[][..], |s| &s.deals);
            let field = searched_by(deals, win, grid);
            p.search_in([x, y, left - 8. - x, SEARCH], field, hint);
        }
        let on = self.items.filter(grid);
        for (n, f) in Filter::ALL.into_iter().enumerate() {
            let at = x + n as f32 * (SIGNS[0] + 4.);
            let r = [at, y + SEARCH + 8., SIGNS[0], SIGNS[1]];
            let id = Id::Button(Press::Filter(grid, n as u8));
            match kinds::filter(f) {
                Some(sign) => p.square(r, id, sign, on == f, None),
                None => p.choice(r, id, f.name(), on == f, None),
            };
        }
    }

    /// A pane: its grids below each other in one well. `r` is the well; the
    /// scroll bar stands beside it if one is needed. No row is cut while it
    /// rests: the well ends with one, and scrolling stops at one.
    pub(in crate::gate) fn items_pane(
        &self,
        p: &mut Paint<'_, '_>,
        mut r: Rect,
        win: Win,
        pane: u8,
    ) {
        let lists = self.items.pane(win, pane);
        let (_, full) = plan(&lists, [0.; 4], 0.);
        let long = full > r[3] + 0.5;
        if long {
            r[3] = whole(&lists, r[3]);
        }
        p.well(r);
        let Some(first) = lists.first() else { return };
        let track = Track::Grid(first.deal.grid);
        let room = if long { r[2] + BAR } else { r[2] };
        if long {
            p.ui.scrolls.measure(track, r[3], full);
            let rest = |s: &Scroll| settle(&lists, s.to, r[3], s.most());
            p.ui.scrolls.rest(track, p.now, rest);
        }
        let hand = self.dragged(p.ui);
        p.scroll(
            track,
            [r[0], r[1], room, r[3]],
            full,
            |p, at, [from, to]| {
                let view = [at[0], from, r[2], to - from];
                let (parts, _) = plan(&lists, view, from - at[1]);
                for part in &parts {
                    if let Some(list) = lists.iter().find(|l| l.deal.grid == part.deal.grid) {
                        self.items_part(p, part, list, &hand);
                    }
                }
            },
        );
        // What cannot take the load says so instead of only refusing it.
        let Some(from) = hand.from else { return };
        if lists.iter().any(|l| l.deal.grid == from) {
            return;
        }
        let onto = Id::Cell(first.deal.grid, VOID);
        match self.items_verdict(Load::Items(from), &p.ui.picked, onto) {
            Some(Verdict::No(why)) if lists.len() == 1 => p.closed(r, &why),
            Some(Verdict::Yes(_)) if lists.len() == 1 => p.goal(r, true),
            _ => {}
        }
    }
    /// Why a grid is empty, in the place of its cells.
    fn no_things(&self, list: &List) -> &'static str {
        match list.deal.grid {
            // Its row says what it is.
            Grid::Sold => "",
            _ if list.things > 0 => "Nothing like that here.",
            Grid::Trader => "Nothing left to buy.",
            _ => "Nothing here.",
        }
    }
    fn items_part(&self, p: &mut Paint<'_, '_>, part: &Part, list: &List, hand: &Hand) {
        let grid = part.deal.grid;
        if !list.folded {
            // The ground takes things as well as the cells do.
            p.put(part.well, Id::Cell(grid, VOID), Traits::TAKES);
        }
        if let Some(r) = part.head {
            self.items_head(p, [r[0] + 3., r[1] + 2., r[2] - 6., r[3] - 4.], list);
        }
        // A storage out of reach may be looked at.
        let shut = list.from == Holder::Storage && self.storage_shut().is_some();
        let by = if shut { 0.66 } else { 1. };
        let why = self.no_things(list);
        if list.shown().is_empty() && !list.folded && !why.is_empty() {
            let [x, y, w, h] = part.well;
            p.nothing([x, y, w, h.min(140.)], why);
            return;
        }
        p.faded(by, |p| {
            for n in part.places.clone() {
                let id = Id::Cell(grid, n as u16);
                let r = part.place(n);
                let Some((cell, &key)) = list.cells.get(n).zip(list.keys.get(n)) else {
                    p.cell(r, id, &Look::empty(None));
                    continue;
                };
                let look = self.look_of(p.ui, list, n, key, cell, hand);
                p.cell(r, id, &look);
                if p.ui.led == Some((grid, key)) {
                    p.focus([r[0], r[1], CELL, CELL]);
                }
            }
        });
    }
    /// Why nothing can be taken out of the storage now.
    pub(in crate::gate) fn storage_shut(&self) -> Option<String> {
        let lead = Holder::Person(self.campaign.party.lead);
        self.may_move(Holder::Storage, lead).err()
    }
    fn look_of(
        &self,
        ui: &Ui,
        list: &List,
        n: usize,
        key: spot::Key,
        cell: &Cell,
        hand: &Hand,
    ) -> Look<'static> {
        let grid = list.deal.grid;
        let chosen = ui.picked.has(grid, key);
        let shine = match cell.piece {
            _ if hand.from == Some(grid) && chosen => Shine::Taken,
            Some(p) if hand.gem.is_some_and(|g| transfer::refuses(&p, g).is_none()) => Shine::Goal,
            _ if hand.bench && !cell.item.is_stone() => Shine::Dim,
            _ if list.dimmed(n) => Shine::Dim,
            _ => Shine::None,
        };
        let own = matches!(grid, Grid::Bag(_));
        let note = if cell.worn && own {
            Some(Note::Worn)
        } else if cell.new {
            Some(Note::New)
        } else {
            let better = |up| if up { Note::Better } else { Note::Worse };
            list.arrows.get(n).copied().flatten().map(better)
        };
        let mut look = Look::new(cell.item.icon(), tone(cell))
            .count(cell.left.map_or(cell.n.into(), u32::from))
            .lot(cell.left.map_or(1, |_| cell.n))
            .note(note)
            .star(cell.favourite)
            .ware(cell.ware)
            .chosen(chosen)
            .shine(shine);
        look.kind = kinds::sign(cell.item);
        if let Some(price) = cell.price.filter(|_| list.deal.prices) {
            let ours = own || matches!(grid, Grid::Worn(_));
            let coins = match grid {
                Grid::Trader | Grid::Sold => price.coins,
                _ => price.paid(cell.n).into(),
            };
            // A stack of wares shows what all of it brings.
            look = look.price(coins, ours || coins <= hand.coins);
        }
        if list.deal.win == Win::Trade {
            look = self.trade_look(grid, cell, look);
        }
        look
    }

    /// Whose things follow: a face or a name, how many, and how far away.
    fn items_head(&self, p: &mut Paint<'_, '_>, r: Rect, list: &List) {
        let id = Id::Cell(list.deal.grid, HEAD);
        p.fold(r, id, "", !list.folded);
        if let Some(s) = p.spots.list.last_mut().filter(|s| s.id == id) {
            s.traits = s.traits | Traits::TAKES | Traits::TIP;
        }
        let [x, y, w, h] = r;
        let (mut left, right) = (x + 34., x + w - 10.);
        let things = match list.things {
            1 => "1 item".to_owned(),
            n => format!("{n} items"),
        };
        let (name, more, far) = match (list.from, list.deal.grid) {
            (_, Grid::Sold) => ("Buy back", "until you leave".into(), None),
            (Holder::Person(who), _) => {
                let side = h - 6.;
                self.small_face(p, [left, y + 3., side, side], who);
                left += side + 9.;
                (who.name(), things, None)
            }
            (Holder::Storage, _) => ("Storage", things, None),
            (_, Grid::Found(n)) => match self.items.found_place(n) {
                Some((name, far)) => (name, things, Some(far)),
                None => return,
            },
            _ => ("Goods", things, None),
        };
        let quiet = plain(15., LABEL).right();
        let mut end = right;
        if let Some(far) = far {
            let far = format!("{far:.0} m");
            p.say([end - 60., y, 60., h], &far, quiet);
            end -= 52.;
        }
        // A long name comes before the count: the word goes first, then the
        // number.
        let ink = strong(16., IVORY);
        let name_wide = p.wide(name, ink) + 1.;
        let fits =
            |p: &Paint<'_, '_>, more: &str| left + name_wide + 14. + p.wide(more, quiet) <= end;
        let more = match more {
            all if fits(p, &all) => all,
            _ => match list.things.to_string() {
                n if list.deal.grid != Grid::Sold && fits(p, &n) => n,
                _ => String::new(),
            },
        };
        let long = p.wide(&more, quiet);
        p.say([end - long - 1., y, long + 1., h], &more, quiet);
        let end = end - long - 14.;
        left = p.say([left, y, end - left, h], name, ink) + 12.;
        // How many of these things are for sale, with the mark they wear. The
        // round coin of the purse would read as money.
        let wares = match list.from {
            Holder::Person(who) if list.deal.prices => p.ui.screen.windows.trade.wares_of(who),
            _ => 0,
        };
        if wares > 0 && left + 40. < end {
            p.c.sign(Sign::Coin, [left, y + h / 2. - 8., 16., 16.], 0xffe2c07a);
            let word = match wares {
                1 => "1 ware".to_owned(),
                n => format!("{n} wares"),
            };
            let room = end - left - 21.;
            let ink = plain(15., LABEL);
            let text = match p.wide(&word, ink) + 1. <= room {
                true => word,
                false => wares.to_string(),
            };
            p.say([left + 21., y, room, h], &text, ink);
        }
    }
    /// The face of a member as a small picture that is no target of its own.
    pub(in crate::gate) fn small_face(&self, p: &mut Paint<'_, '_>, r: Rect, who: Person) {
        p.fill(r, 0xff1d1a25);
        // `bust` takes the units of the drawing and finds the pixels itself.
        let at = r.map(|v| v.round() as i32);
        if !p.c.bust(who, at, false) {
            p.c.sign(Sign::Person, inner(r, r[2] * 0.12), 0xff77758a);
        }
        p.border(r, RIM);
    }

    /// One worn place beside the figure.
    pub(in crate::gate) fn items_worn_place(
        &self,
        p: &mut Paint<'_, '_>,
        r: Rect,
        who: Person,
        slot: Slot,
    ) {
        let (id, grid) = (Id::Worn(who, slot), Grid::Worn(who));
        let from = self.dragged(p.ui).from;
        let says = from.and_then(|g| self.items_verdict(Load::Items(g), &p.ui.picked, id));
        let goal = matches!(&says, Some(Verdict::Yes(what)) if !what.is_empty());
        let key = self.items_worn(who, slot);
        let cell = key.and_then(|k| Some((k, self.items_cell(grid, k)?)));
        let shine = if goal { Shine::Goal } else { Shine::None };
        let Some((key, cell)) = cell else {
            p.cell(r, id, &Look::empty(Some(kinds::place(slot))).shine(shine));
            return;
        };
        let chosen = p.ui.picked.has(grid, key);
        let taken = from == Some(grid) && chosen;
        let look = Look::new(cell.item.icon(), tone(&cell))
            .count(if slot == Slot::Ranged { cell.n } else { 1 })
            .star(cell.favourite)
            .chosen(chosen)
            .shine(if taken { Shine::Taken } else { shine });
        p.cell(r, id, &look);
        if p.ui.led == Some((grid, key)) {
            p.focus(r);
        }
    }

    /// What this bag would weigh after the drop that is being considered, or
    /// after "Take all".
    fn weight_then(&self, ui: &Ui, who: Person, now: u32) -> Option<u32> {
        let own = |id: Id| match id {
            Id::Face(p) | Id::Worn(p, _) => p == who,
            Id::Cell(Grid::Bag(p) | Grid::Worn(p), _) => p == who,
            _ => false,
        };
        let taker = self.items.taker.or(self.items.who) == Some(who);
        if ui.hot.is_some_and(|h| h.0 == Id::Button(Press::TakeAll)) && taker {
            let found = |l: &&List| matches!(l.deal.grid, Grid::Found(_));
            let all: u32 = self
                .items
                .lists
                .iter()
                .filter(found)
                .map(|l| l.weight)
                .sum();
            return (all > 0).then_some(now + all);
        }
        let carry = ui.carry.as_ref()?;
        let Load::Items(grid) = carry.load else {
            return None;
        };
        let Some((onto, Verdict::Yes(what))) = &carry.over else {
            return None;
        };
        let mine = matches!(grid, Grid::Bag(p) | Grid::Worn(p) if p == who);
        if what.is_empty() || mine == own(*onto) {
            return None;
        }
        let cells = ui
            .picked
            .keys
            .iter()
            .filter_map(|&k| self.items_cell(grid, k));
        let more: u32 = cells.map(|c| c.weight()).sum();
        Some(if mine {
            now.saturating_sub(more)
        } else {
            now + more
        })
    }
    /// What somebody carries: words and a bar to twice the limit, `WEIGHT` high.
    pub(in crate::gate) fn items_weight(
        &self,
        p: &mut Paint<'_, '_>,
        [x, y, w]: [f32; 3],
        who: Person,
    ) {
        let load = self.would_carry(who, &[]);
        let then = self.weight_then(p.ui, who, load.now);
        let shown = then.unwrap_or(load.now);
        let tint = if shown > load.limit { RED } else { IVORY };
        let load = drops::Burden {
            then: shown,
            ..load
        };
        let (quiet, value) = (plain(16., LABEL), strong(16., tint).right());
        let more = format!(" of {} kg", kilos(load.limit));
        // A narrow column has no room for a word beside the numbers.
        let narrow = p.wide(&kilos(shown), value) + p.wide(&more, quiet) > w * 0.5;
        let left = if narrow { 0. } else { w * 0.5 };
        let end = p.mixed(
            [x + left, y, w - left, 22.],
            &[(&kilos(shown), value), (&more, quiet.right())],
        );
        debug_assert!(end <= x + w + 1.);
        match load.says(who) {
            _ if narrow => {}
            Some(says) => {
                p.say([x, y, w * 0.6, 22.], &says, strong(16., RED));
            }
            None => {
                p.say([x, y, w * 0.5, 22.], "Weight", quiet);
            }
        };
        let part = |n: u32| n as f32 / (2 * load.limit.max(1)) as f32;
        let bar = [x, y + 27., w, 14.];
        p.weight(bar, part(load.now), then.map(part), 0.5);
    }

    /// Keys and the remark at the lower edge of an item window. `None` for a
    /// remark of the window's own.
    pub(in crate::gate) fn items_foot(&self, ui: &Ui, win: Win) -> (Keys, Option<String>) {
        let own = |g: Grid| self.items.list(g).is_some_and(|l| l.deal.win == win);
        let own = |g: Grid| own(g) || matches!(g, Grid::Worn(_));
        let dragged = self.dragged(ui).from;
        let Some(grid) = ui.picked.grid.filter(|&g| own(g)) else {
            return (keys_of(win, dragged.is_some()), None);
        };
        let (mut n, mut weight) = (0, 0);
        for c in ui
            .picked
            .keys
            .iter()
            .filter_map(|&k| self.items_cell(grid, k))
        {
            n += 1;
            weight += c.weight();
        }
        let word = if dragged.is_some() {
            "dragged"
        } else {
            "selected"
        };
        let says =
            (n > 1 || dragged.is_some()).then(|| format!("{n} {word}, {} kg", kilos(weight)));
        (keys_of(win, dragged.is_some()), says)
    }
}
impl Gate {
    /// Why a click did nothing, at the lower edge of the front window. The line
    /// above the bar says it too, but lies behind the large windows and is gone
    /// with the bar. Whether the window said it.
    pub(in crate::gate) fn answer(&self, p: &mut Paint<'_, '_>, place: &Screen) -> bool {
        let Some((text, say)) = &self.items.said else {
            return false;
        };
        let alive = p.ui.windows.drawn().iter().filter(|w| w.dies.is_none());
        let Some(win) = alive.map(|w| w.win).next_back() else {
            return false;
        };
        // Said before a window came or went, it is no answer to anything here.
        if p.ui.screen.said.before(p.ui.windows.turned()) {
            return false;
        }
        if *text != self.note || self.history.first() == Some(text) || self.line_free(p, place) {
            return false;
        }
        let [x, y, w, h] = p.ui.windows.place(win);
        let text = line::plain(text);
        let most = w - 24.;
        let [wide, high] = p.word_size(*say, &text, "", most);
        let at = [(x + (w - wide) / 2.).round(), (y + h - high - 5.).round()];
        p.worded(at, most, *say, &text, "");
        true
    }
    /// Whether the line above the bar is there, says something and is seen.
    fn line_free(&self, p: &Paint<'_, '_>, place: &Screen) -> bool {
        let dock = place.at(Dock);
        let unit = p.ui.unit.scale;
        let middle = [
            (dock.rect[0] + dock.rect[2] / 2.) / unit,
            (dock.rect[1] + NOTE / 2. * dock.unit) / unit,
        ];
        let windows = &p.ui.windows;
        let mut drawn = windows.drawn().iter();
        self.settings.screen.shows(Dock)
            && !drawn.any(|w| within(windows.place(w.win), middle))
            && !line::view(self, &p.ui.screen).text.is_empty()
    }
}
type Keys = &'static [(&'static str, &'static str)];
fn keys_of(win: Win, dragged: bool) -> Keys {
    match win {
        _ if dragged => &[("Esc", "Cancel"), ("Shift", "Ask how many")],
        Win::Trade => &[
            ("Click", "Sell or buy one"),
            ("Shift + click", "Sell all, buy several"),
            ("Shift + drag", "Ask how many"),
            ("V", "Mark as ware"),
            ("Ctrl+Z", "Undo"),
        ],
        Win::Character | Win::Party => &[
            ("Right-click", "Menu"),
            ("Shift + click", "Select more"),
            ("Shift + drag", "Split"),
        ],
        _ => &[("Right-click", "Menu"), ("Shift + drag", "Split")],
    }
}
/// Where a pane of this height ends: the well and a bar beside it.
pub fn pane_size(deal: &Deal, rows: u16) -> Point {
    [
        deal.width(),
        deal.tall(rows) + if deal.head { HEADING } else { 0. },
    ]
}
/// How many columns fit a well of this width.
pub fn columns(deal: &Deal, wide: f32) -> u16 {
    let (cell, pitch) = deal.cell();
    let free = wide - cell[0] - 2. * grid::PADDING;
    1 + (free / pitch[0]).floor().clamp(0., 40.) as u16
}
