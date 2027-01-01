//! The tooltip of a thing, for the person shown. Its numbers come from the
//! same trial and the same rules as the fight.
use super::*;
use crate::gate::ui::{
    spot::{Button as Press, List as Rows},
    tip::{Row, Tip},
};
use inventory::{
    Piece,
    gems::Family,
    shelves::{DELIVERY, SOLD_OUT},
};
use relics::styles::ROSARY;
use transfer::{Figures, Tried};

/// The last tooltip. The kit asks for it in every picture.
pub struct Told {
    ask: Asked,
    tip: Option<Tip>,
}
#[derive(Clone, Copy, PartialEq)]
struct Asked {
    who: Person,
    grid: Grid,
    key: spot::Key,
    long: bool,
    /// Fight, turns and a walk change what is possible.
    state: [bool; 3],
    clock: (u32, u32),
}

/// "Christof's bag"
pub(super) fn of(p: Person) -> String {
    format!("{}'s", p.name())
}

impl Gate {
    /// `flow::Game::tip` for the spots of the item windows.
    pub(in crate::gate) fn items_tip(&self, id: Id, long: bool) -> Option<Tip> {
        match id {
            Id::Cell(grid, super::HEAD) => self.head_tip(grid),
            Id::Cell(grid, n) => {
                let key = *self.items.list(grid)?.shown().get(usize::from(n))?;
                self.thing_tip(grid, key, long)
            }
            Id::Worn(p, s) => match self.items_worn(p, s) {
                Some(key) => self.thing_tip(Grid::Worn(p), key, long),
                None => Some(Tip {
                    title: s.name().into(),
                    rows: vec![Row::Text("Nothing equipped here.".into())],
                    ..Tip::default()
                }),
            },
            Id::Row(Rows::Sockets, n) => self.socket_tip(n as u16),
            // The signs above a grid have no words of their own.
            Id::Button(Press::Filter(_, n)) => {
                let f = Filter::ALL.get(usize::from(n)).copied()?;
                Some(Tip {
                    title: if f == Filter::All {
                        "Everything"
                    } else {
                        f.name()
                    }
                    .into(),
                    ..Tip::default()
                })
            }
            Id::Button(Press::Sell) => Some(self.wares_tip()),
            Id::Button(Press::Sort(_)) => Some(Tip {
                title: "Order".into(),
                ..Tip::default()
            }),
            _ => None,
        }
    }
    pub(in crate::gate) fn thing_tip(&self, grid: Grid, key: spot::Key, long: bool) -> Option<Tip> {
        // Its card says the same beside it.
        let card = self.items.card.as_ref();
        if card.is_some_and(|c| c.key == key && c.grid == grid) {
            return None;
        }
        let ask = Asked {
            who: self.items.who?,
            grid,
            key,
            long,
            state: [self.fighting(), self.rules.stepping, self.walk.is_some()],
            clock: (self.campaign.rounds, self.round),
        };
        if let Some(t) = &*self.items.told.borrow()
            && t.ask == ask
        {
            return t.tip.clone();
        }
        let tip = self.tell(ask);
        let told = Told {
            ask,
            tip: tip.clone(),
        };
        *self.items.told.borrow_mut() = Some(told);
        tip
    }
    fn tell(&self, ask: Asked) -> Option<Tip> {
        let Asked {
            who,
            grid,
            key,
            long,
            ..
        } = ask;
        let cell = self.items_cell(grid, key)?;
        let mine = self.items.mine(grid);
        let fit = self.items.fitting.as_ref().filter(|f| f.who == who);
        let on = mine && cell.worn;
        let slot = cell.item.slot();
        let (tried, shown) = fit.map_or((None, None), |f| figures_of(self, f, &cell, mine));
        let mut tip = facts(cell.item, cell.n, cell.piece, shown, long);
        if let Some(text) = self.gear_rule(cell.item, cell.piece) {
            let description = cell.item.description(true);
            if let Some(row) = tip
                .rows
                .iter_mut()
                .find(|r| matches!(r, Row::Text(s) if s == description))
            {
                *row = Row::Text(text);
            } else {
                tip.rows.push(Row::Text(text));
            }
        }
        tip.place = self.place_of(grid, &cell);
        match cell.piece {
            Some(p) => {
                if p.stats[0].is_some()
                    && let Some((f, a, target)) =
                        fit.and_then(|fit| fit.with_item(self, &cell, mine))
                    && !(f.weapon == Weapon::Feral
                        && matches!(slot, Some(Slot::Main | Slot::Off | Slot::Ranged)))
                {
                    tip.rows
                        .push(Row::Text(kinds::attack_note(f, a, self.round, target)));
                }
                tip.rows.extend(self.doubles(who, &p));
                if !long && crowded(&p) {
                    let key = self.keys.name(Bind::Examine);
                    let how = if key.is_empty() {
                        "Right-click".into()
                    } else {
                        key
                    };
                    tip.rows
                        .push(Row::Key(how, "Examine powers and gem sets".into()));
                } else {
                    let set: Vec<Item> = p.stones.into_iter().flatten().collect();
                    tip.rows.extend(self.style_rows(who, &set, long));
                }
            }
            None => tip.rows.extend(self.style_rows(who, &[cell.item], long)),
        }
        let changes: Vec<_> = tried.iter().flat_map(|t| t.changes()).collect();
        if !changes.is_empty() {
            tip.rows.push(Row::Rule);
            if self.campaign.people().len() > 1 {
                tip.rows.push(Row::Text(format!("For {}", who.name())));
            }
            tip.rows.extend(changes.into_iter().map(compare));
        }
        if cell.item.is_stone() {
            tip.rows.extend(self.gem_rows(cell.item));
        }
        if cell.item.is_scroll() {
            tip.rows.extend(self.scroll_rows(grid, cell.item));
        }
        let stays = self.kept_back(grid, &cell);
        let why = stays.clone().or_else(|| self.why_not(grid, &cell));
        tip.rows.extend(why.map(Row::Reason));
        tip.foot = foot(&cell, grid);
        tip.price = cell.price.map(|p| match grid {
            Grid::Trader | Grid::Sold => p.coins,
            _ => u32::from(p.paid(cell.n)),
        });
        let main = self.main_verb(grid, &cell);
        // The trade window says what one click and Shift do.
        if !self.trade_tip(grid, &cell, &mut tip) && main != Verb::Examine && stays.is_none() {
            let does = self.main_word(grid, &cell);
            // What lies in the loot window goes with one click.
            let how = match grid {
                Grid::Found(_) => "Click",
                _ => "Double-click",
            };
            tip.rows.push(Row::Key(how.into(), does));
        }
        let old = slot.and_then(|s| fit.and_then(|f| f.worn(s)));
        if let Some((item, piece)) = old.filter(|_| !on) {
            let mut twin = facts(item, 1, piece, tried.map(|t| t.now), long);
            twin.place = "Equipped".into();
            twin.foot = format!("{} kg", kilos(item.weight().into()));
            tip.twin = Some(Box::new(twin));
        }
        Some(tip)
    }
    pub(super) fn place_of(&self, grid: Grid, cell: &Cell) -> String {
        match grid {
            Grid::Bag(p) | Grid::Worn(p) if cell.worn => format!("Equipped by {}", p.name()),
            Grid::Bag(p) | Grid::Worn(p) => format!("In {} bag", of(p)),
            Grid::Storage => "In storage".into(),
            Grid::Trader => match cell.left {
                None => "For sale".into(),
                Some(0) => "For sale, none left".into(),
                Some(_) => match cell.held() {
                    1 => "For sale, the last one".into(),
                    n => format!("For sale, {n} left"),
                },
            },
            Grid::Sold => "Sold here".into(),
            Grid::Goods => "Arrows and supplies".into(),
            Grid::Found(n) => match self.items.found_place(n) {
                Some((name, far)) if far >= 1. => format!("{name}, {} m", kinds::figure(far)),
                Some((name, _)) => name.into(),
                None => String::new(),
            },
        }
    }
    /// The whole name of a place on the floor, which a narrow heading cuts.
    fn head_tip(&self, grid: Grid) -> Option<Tip> {
        let Grid::Found(n) = grid else { return None };
        let list = self.items.list(grid)?;
        let kg = kilos(list.weight);
        Some(Tip {
            title: self.items.found_place(n)?.0.into(),
            kind: match list.things {
                1 => format!("1 item, {kg} kg"),
                n => format!("{n} items, {kg} kg"),
            },
            ..Tip::default()
        })
    }
    /// The powers of this thing that something worn has already. Each works
    /// once, however many pieces carry it.
    fn doubles(&self, who: Person, piece: &Piece) -> Vec<Row> {
        let Some(bag) = self.campaign.bag_of(who) else {
            return vec![];
        };
        let powers = |p: &Piece| p.inscription().into_iter().chain(p.bond());
        let worn = |p: &&Piece| p.mark != piece.mark && p.in_use(bag);
        let twin = |gift| {
            let mut all = bag.pieces.0.iter().filter(worn);
            all.find(|p| powers(p).any(|r| r.gift == gift))
        };
        let row = |r: wonders::Rule| {
            let (name, on) = (r.gift.name(), twin(r.gift)?.item.name());
            Some(Row::Text(format!(
                "{name} is on {}'s {on} already and counts once.",
                who.name()
            )))
        };
        powers(piece).filter_map(row).collect()
    }
    /// The ways of fighting that the colours of these stones wake: what each
    /// does, how many are worn and how many it takes.
    pub(super) fn style_rows(&self, who: Person, of: &[Item], long: bool) -> Vec<Row> {
        let Some(bag) = self.campaign.bag_of(who) else {
            return vec![];
        };
        let worn = bag.colours();
        let mut rows = Vec::new();
        for f in Family::ALL {
            let mine = |i: &Item| i.cut().is_some_and(|c| c.family == f);
            if !of.iter().any(mine) {
                continue;
            }
            let (style, n) = (f.style(), worn.count(f));
            let (all, awake) = (worn.five(f), worn.three(f));
            let state = match (all, awake) {
                (true, _) => "all of it works".to_owned(),
                (_, true) => format!("works, {} equipped for the rest", stones(f, n, 5)),
                _ => format!("{} equipped", stones(f, n, 3)),
            };
            rows.push(Row::Rule);
            rows.push(Row::Text(format!("{}: {state}", style.name)));
            let rules = style.rules.iter().zip([3, 5]);
            for (rule, need) in rules.take(if long || awake { 2 } else { 1 }) {
                rows.push(Row::Text(format!("With {need}: {rule}")));
            }
            if long && n > 0 {
                let has = |p: &&Piece| p.in_use(bag) && p.stones.iter().flatten().any(mine);
                let on: Vec<_> = (bag.pieces.0.iter().filter(has))
                    .map(|p| p.item.name())
                    .collect();
                if !on.is_empty() {
                    rows.push(Row::Text(format!("Equipped in {}", on.join(", "))));
                }
            }
        }
        if !rows.is_empty() && (long || worn.rosary()) {
            let state = match worn.rosary() {
                true => "works".to_owned(),
                false => {
                    let n = Family::ALL.iter().filter(|&&f| worn.count(f) > 0).count();
                    format!("{n} of 5 colours equipped")
                }
            };
            rows.push(Row::Rule);
            rows.push(Row::Text(format!("{}: {state}", ROSARY.name)));
            let rules = ROSARY.rules.iter();
            rows.extend(rules.map(|r| Row::Text((*r).to_owned())));
        }
        rows
    }
    /// What the fitting jewel would change in the piece on the item card.
    fn gem_rows(&self, gem: Item) -> Vec<Row> {
        let own = self.items.card.as_ref().and_then(card::Card::piece);
        let fit = self.items.fitting.as_ref();
        let Some(((p, mark), f)) = own.zip(fit).filter(|(own, f)| own.0 == f.who) else {
            return vec![];
        };
        let piece = self.campaign.exact(Holder::Person(p), mark);
        let Some(tried) = piece.and_then(|_| f.with_gem(self, mark, gem)) else {
            return vec![];
        };
        let tried = levelled(self, f, tried);
        let name = piece.map_or("it", |p| p.item.name());
        let head = [Row::Rule, Row::Text(format!("In {name}"))];
        let rows: Vec<_> = tried.changes().map(compare).collect();
        match rows.is_empty() {
            true => vec![],
            false => head.into_iter().chain(rows).collect(),
        }
    }
    /// What can be learned from a scroll, and by whom it is held.
    fn scroll_rows(&self, grid: Grid, scroll: Item) -> Vec<Row> {
        let Grid::Bag(p) = grid else { return vec![] };
        let line = |&path: &usize| {
            let name = training::lesson_name(path);
            Row::Text(match self.scroll_reason(p, scroll, path) {
                None => format!("{name}: {} can learn it.", p.name()),
                Some(why) => format!("{name}: {why}"),
            })
        };
        scroll.schools().iter().map(line).collect()
    }
    pub(super) fn scroll_reason(
        &self,
        p: Person,
        scroll: Item,
        path: usize,
    ) -> Option<&'static str> {
        let Some(k) = self.campaign.party.index(p) else {
            return Some("Not with you.");
        };
        self.campaign.sheet(k).check_scroll(scroll, path).err()
    }
    /// Why a double-click does not take this out of the storage or off the
    /// floor now.
    fn kept_back(&self, grid: Grid, cell: &Cell) -> Option<String> {
        if !matches!(grid, Grid::Storage | Grid::Found(_)) {
            return None;
        }
        let word = |goal| self.word_of(goal, grid, std::slice::from_ref(cell));
        self.taking(grid).map_err(String::from).and_then(word).err()
    }
    /// Why the thing cannot be worn, used or bought by the person shown.
    fn why_not(&self, grid: Grid, cell: &Cell) -> Option<String> {
        let who = self.items.who?;
        match grid {
            Grid::Trader if cell.left == Some(0) => return Some(format!("{SOLD_OUT} {DELIVERY}")),
            Grid::Trader | Grid::Sold => {
                let short = cell
                    .price
                    .is_some_and(|p| p.coins > self.campaign.bag.wealth());
                return short.then(|| format!("Not enough {}.", self.campaign.currency()));
            }
            Grid::Bag(p) | Grid::Worn(p) if bar::USABLE.contains(&cell.item) => {
                return self.use_reason(p, cell.item);
            }
            _ => {}
        }
        cell.item.slot()?;
        let from = self.items_holder(grid)?;
        // In a chest or on the floor it must be taken first, which is no fault.
        match from {
            Holder::Person(_) | Holder::Storage => self.may_wear(from, Some(cell.item), who).err(),
            _ => None,
        }
    }
    fn socket_tip(&self, n: u16) -> Option<Tip> {
        let (p, mark) = self.items.card.as_ref()?.piece()?;
        let piece = self.campaign.exact(Holder::Person(p), mark)?;
        let mut tip = match piece.stones.get(usize::from(n)).copied()? {
            Some(gem) => facts(gem, 1, None, None, true),
            None => Tip {
                title: "Empty socket".into(),
                rows: vec![Row::Text("A fitting gem goes in here.".into())],
                ..Tip::default()
            },
        };
        let why = self.may_rework().err();
        tip.rows.extend(why.map(Row::Reason));
        Some(tip)
    }
}

/// A comparison starts from the numbers that the character window shows.
pub(super) fn levelled(g: &Gate, f: &Fitting, mut t: Tried) -> Tried {
    parts::character::bag::level(g, f.who, &mut t);
    t
}
/// What would change, and the figures with the thing on.
pub(super) fn figures_of(
    g: &Gate,
    f: &Fitting,
    c: &Cell,
    mine: bool,
) -> (Option<Tried>, Option<Figures>) {
    let Some(s) = c.item.slot() else {
        return (None, None);
    };
    let level = |t| levelled(g, f, t);
    if mine && c.worn {
        let now = f.now(g, s);
        return (None, Some(level(Tried { now, then: now }).now));
    }
    let tried = f.try_on(g, c, mine).map(level);
    (tried, tried.map(|t| t.then))
}
pub(super) fn compare((label, now, then): (&'static str, f32, f32)) -> Row {
    Row::Compare {
        label: label.into(),
        now: kinds::figure(now),
        then: kinds::figure(then),
        better: crate::gate::figures::equipment::improves(label, now, then),
    }
}
fn foot(c: &Cell, grid: Grid) -> String {
    let lot = c.price.filter(|_| grid == Grid::Trader).map(|p| p.lot);
    match (c.weight(), lot) {
        (0, _) => String::new(),
        (_, Some(lot)) if lot > 1 => {
            let all = u32::from(c.item.weight()) * lot;
            format!("{} kg for {lot}", kilos(all))
        }
        (_, Some(_)) => format!("{} kg", kilos(c.item.weight().into())),
        (all, None) => format!("{} kg", kilos(all)),
    }
}

/// The large numbers of the person with this thing on. Only what the kind is
/// for; every other change stands in the comparison.
pub(super) fn big(s: Slot, f: &Figures) -> Vec<Row> {
    let row =
        |n: usize, label: &str| Row::Big(kinds::figure(f[n]), String::new(), label.to_owned());
    match s {
        Slot::Main if f[2] > 0. => vec![
            row(0, "dice to hit"),
            row(1, "damage pool"),
            row(2, "parry"),
        ],
        Slot::Main | Slot::Ranged => vec![row(0, "dice to hit"), row(1, "damage pool")],
        Slot::Off => vec![row(3, "dice to block")],
        Slot::Body => vec![row(5, "soak, lethal"), row(6, "soak, bashing")],
        _ => vec![],
    }
}

/// What is true of a thing wherever it lies.
pub(super) fn facts(
    item: Item,
    n: u16,
    piece: Option<Piece>,
    figures: Option<Figures>,
    long: bool,
) -> Tip {
    let word = kinds::word(item);
    let kind = match piece {
        Some(p) => format!("{}, {word}", p.quality.name()),
        None => capital(word),
    };
    let mut rows = Vec::new();
    if let Some((s, f)) = item.slot().zip(figures) {
        rows.extend(big(s, &f));
    }
    let note = item.description(true);
    if !note.is_empty() {
        rows.push(Row::Text(note.into()));
    }
    if let Some(p) = &piece {
        rows.extend(workmanship(p, long).into_iter().map(Row::Text));
    }
    Tip {
        icon: Some(item.icon()),
        title: item.counted(n),
        tone: super::tone_of(piece.map(|p| p.quality)),
        kind,
        rows,
        ..Tip::default()
    }
}
fn capital(s: &str) -> String {
    let mut all = s.chars();
    let first = all.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(all).collect()
}
/// "Iron Vow. Block a hit: Recover 1 Willpower."
fn power(r: wonders::Rule) -> String {
    let (name, cue) = (r.gift.name(), r.cue.label());
    format!("{name}. {cue}: {}.", kinds::plain(r.gift.effect()))
}
/// "2 of 3 emeralds"
fn stones(f: Family, have: u8, of: u8) -> String {
    let name = f.name().to_ascii_lowercase();
    match name.strip_suffix('y') {
        Some(stem) => format!("{have} of {of} {stem}ies"),
        None => format!("{have} of {of} {name}s"),
    }
}
// On a full piece, the set rules and triggered powers alone can take a
// screen. Leave the long explanations to the scrollable Examine card.
fn crowded(p: &Piece) -> bool {
    let gems = p.stones.iter().flatten().count();
    gems >= 3 || (gems == 2 && p.stats.iter().flatten().count() >= 4)
}

/// Properties, curse, sockets. Every name comes with what it does in full.
fn workmanship(p: &Piece, long: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for l in p.stats.iter().flatten() {
        let (name, gain) = (kinds::name(l.stat), kinds::gain(l.stat, 1));
        if l.rank >= 5 && !long {
            lines.push(format!("{name} {gain}"));
        } else {
            let often = kinds::often(l.rank).to_ascii_lowercase();
            lines.push(format!("{name} {gain}, {often}"));
        }
    }
    if long && p.stats.iter().flatten().any(|l| l.rank < 5) {
        lines.push(
            "Matching dots add up. Five give a bonus every round the condition holds.".into(),
        );
    }
    if long && p.stats[0].is_some() {
        lines.push(kinds::LIMITS.into());
    }
    if let Some(c) = p.curse {
        let (why, stat, cost) = c.price();
        let name = kinds::name(stat);
        lines.push(format!(
            "Curse of {why}: {name} {}",
            kinds::gain(stat, cost)
        ));
        if let Some(first) = p.stats[0] {
            let (name, gain) = (kinds::name(first.stat), kinds::gain(first.stat, 1));
            lines.push(format!("Extra {name} {gain} whenever it applies."));
        }
    }
    let set: Vec<Item> = p.stones.into_iter().flatten().collect();
    let own = p.inscription().into_iter().chain(p.bond());
    if !long && crowded(p) {
        let gems: Vec<_> = set.iter().map(|g| g.name()).collect();
        lines.push(format!("Gems: {}", gems.join(", ")));
        let rules = own.chain(set.iter().filter_map(|&gem| p.setting(gem)));
        let names: Vec<_> = rules.map(|r| r.gift.name()).collect();
        if !names.is_empty() {
            lines.push(format!("Powers: {}", names.join(", ")));
        }
    } else {
        lines.extend(own.map(power));
        for &gem in &set {
            lines.push(format!("{}: {}.", gem.name(), kinds::plain(gem.note())));
            lines.extend(p.setting(gem).map(power));
        }
    }
    for f in Family::ALL.into_iter().filter(|&f| p.linked(f)) {
        let (name, gain) = (kinds::name(f.link()), kinds::gain(f.link(), 1));
        lines.push(format!("{} pair: {name} {gain}, always", f.name()));
    }
    match usize::from(p.slots) - set.len().min(p.slots.into()) {
        0 => {}
        1 => lines.push("One empty socket".into()),
        n => lines.push(format!("{n} empty sockets")),
    }
    lines
}
