//! The armoury acts on a specific rolled copy. The normal inventory keeps
//! stack controls for consumables, legacy items and ordinary equipment.
use super::{canvas::*, *};
use inventory::{Piece, gems::Family};
use vtm_game::rpg::dark_ages::Kit;
mod display;
pub(super) use display::words;
#[cfg(test)]
mod tests;

const ROWS: usize = 8;
const GEMS: usize = 20;
const RETRIEVE: &str = "Retrieve this piece first.";
/// The world stands still behind an open window, so waiting does not help.
pub(super) const BUSY: &str = "Close this window and finish your move or action first.";
/// A number with its noun: "1 socket", "2 sockets".
pub(super) fn plural(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Shelf {
    #[default]
    Pack,
    Worn,
    Store,
}
#[derive(Default)]
pub(super) struct Bench {
    scrolls: bool,
    compare: bool,
    triggers: bool,
    trial: bool,
    shelf: Shelf,
    mark: Option<u64>,
    /// The piece changed last. It stays in the list even when the change
    /// means that the search no longer finds it.
    kept: Option<u64>,
    gem: Option<Item>,
    school: Option<Item>,
    path: Option<usize>,
    left: usize,
    right: usize,
    message: String,
    giving: bool,
    pub(super) query: String,
    order: usize,
    recutting: Option<(Item, Item)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edit {
    Find(Item),
    Clear,
    Sort,
    Tab(bool),
    Compare,
    Triggers,
    Trial,
    Shelf(Shelf),
    Select(u64),
    Choose(Item),
    Review(Item),
    Recut(Item, Item),
    Page(bool, i32),
    Wear(u64),
    Store(u64),
    Give(u64),
    Hand(u64, Person),
    Set(u64, Item),
    Lift(u64, usize),
    Book(Item),
    Path(usize),
    Learn(Item, usize),
}
impl Bench {
    pub(super) fn previewing(&self) -> bool {
        self.compare && self.trial
    }
    /// Worn gear stands by body slot where the other lists show the newest
    /// piece first.
    fn sorting(&self) -> usize {
        if self.shelf == Shelf::Worn && self.order == 0 {
            4
        } else {
            self.order
        }
    }
    /// How the list is sorted, for the button that changes it.
    fn sort_label(&self) -> &'static str {
        ["Newest", "Rarity", "Sockets", "Stats", "Slot"][self.sorting()]
    }
}

impl Edit {
    fn changes(self) -> bool {
        matches!(
            self,
            Self::Wear(_)
                | Self::Store(_)
                | Self::Set(..)
                | Self::Lift(..)
                | Self::Hand(..)
                | Self::Recut(..)
                | Self::Learn(..)
        )
    }
}
impl Piece {
    /// Whether the search finds this piece. Every word has to fit. Words that
    /// stand together on the card count as one name: "armour" asks for body
    /// armour, "armour gaps" for the stat.
    fn found(self, words: &[&str], bag: &inventory::Bag) -> bool {
        words.is_empty()
            || self.matches(words[0], bag) && self.found(&words[1..], bag)
            || (2..=words.len())
                .any(|n| self.labelled(&words[..n].join(" ")) && self.found(&words[n..], bag))
    }
    /// A single word. Some of them ask for a state or a kind of gear.
    fn matches(self, word: &str, bag: &inventory::Bag) -> bool {
        word == "worn" && self.in_use(bag) || self.described(word)
    }
    /// The same for a list that knows by itself what is worn.
    pub(super) fn described(self, word: &str) -> bool {
        match word {
            "curse" | "cursed" => self.curse.is_some(),
            "open" | "empty" => self.free() > 0,
            "socket" | "sockets" => self.slots > 0,
            "worn" => false,
            "linked" => self.bond().is_some() || Family::ALL.into_iter().any(|f| self.linked(f)),
            "wonder" | "magic" | "enchanted" => self.inscriptions().any(|r| r.gift.rare()),
            "trigger" | "triggers" => {
                self.item.relic() || self.bargain().is_some() || self.rules().next().is_some()
            }
            "bargain" | "bargains" => self.bargain().is_some(),
            // Two lines that belong together, or the matching gems of a link.
            "pair" | "pairs" => self.paired() || self.labelled("pair"),
            "bond" => self.bond().is_some(),
            "weapon" | "weapons" => matches!(self.item.slot(), Some(Slot::Main | Slot::Ranged)),
            "armour" => self.item.class() > 0,
            _ => self.labelled(word),
        }
    }
    /// Whether one of the names on the card contains this text.
    pub(super) fn labelled(self, text: &str) -> bool {
        let has = |s: &str| s.to_ascii_lowercase().contains(text);
        has(self.item.name())
            || has(self.grade())
            || self
                .item
                .card()
                .is_some_and(|c| has(c.cue) || has(c.result))
            || self.bargain().is_some_and(|b| {
                let c = b.card();
                has("Bargain") || has(b.name()) || has(c.cue) || has(c.result)
            })
            || self.rules().any(|(_, r)| {
                has(r.gift.name()) || has(r.cue.label()) || has(r.kind()) || has(r.gift.effect())
            })
            || has(self.district.label())
            || self.item.slot().is_some_and(|s| has(s.name()))
            || self.stats.iter().flatten().any(|l| has(l.stat.label()))
            || self.stones.iter().flatten().any(|s| {
                has(s.name())
                    || s.cut().is_some_and(|c| {
                        let e = c.echo;
                        [c.family.name(), c.tag, e.limit(), e.cue(), e.result()]
                            .into_iter()
                            .any(has)
                    })
            })
            || Family::ALL
                .into_iter()
                .any(|f| self.linked(f) && has(&format!("{} pair", f.name())))
            || self
                .curse
                .is_some_and(|c| has(&format!("Curse of {}", c.price().0)))
    }

    fn free(self) -> usize {
        self.slots as usize - self.stones.iter().flatten().count()
    }
    fn accepts(self, i: Item) -> bool {
        i.cut().is_some_and(|c| c.fits(self.item))
            && self.free() != 0
            && !self.stones.contains(&Some(i))
    }
    /// How good it is. The eight named relics are more than fine workmanship.
    pub(super) fn grade(self) -> &'static str {
        if self.item.relic() {
            "Named relic"
        } else {
            self.quality.name()
        }
    }
    pub(super) fn summary(self) -> String {
        let stats = if self.item.relic() {
            String::new()
        } else {
            let n = self.stats.iter().flatten().count();
            format!("  /  {}", plural(n, "stat"))
        };
        let sockets = if self.slots > 0 {
            format!("  /  {}", plural(self.slots.into(), "socket"))
        } else if self.item.capacity() > 0 {
            "  /  No sockets".into()
        } else {
            String::new()
        };
        let curse = if self.curse.is_some() {
            "  /  Cursed"
        } else {
            ""
        };
        format!("{}{stats}{sockets}{curse}", self.grade())
    }

    pub(super) fn stamp(self, c: &mut Canvas, [x, y, w, _]: Box2) {
        let col = self.quality.colour();
        for j in 0..self.slots {
            display::pip(
                c,
                x + w - 7 - 8 * i32::from(self.slots - j - 1),
                y + 7,
                3,
                col,
                self.stones[usize::from(j)].is_some(),
            );
        }
        if self.curse.is_some() {
            c.diamond(x + 7, y + 18, 5, INK);
            c.diamond(x + 7, y + 18, 4, RED);
        }
    }

    pub(super) fn curse_terms(self) -> Option<String> {
        let (_, tag, cost) = self.curse?.price();
        let first = self.stats[0]?.stat;
        Some(format!("+1 {}  /  {cost} {}", first.label(), tag.label()))
    }
    pub(super) fn lines(self) -> Vec<String> {
        use ui::windows::kinds;
        let mut lines = vec![format!(
            "{}  /  {}  /  {}",
            self.grade(),
            self.district.label(),
            plural(self.slots.into(), "socket")
        )];
        if let Some(card) = self.item.card() {
            lines.extend([card.rule.into(), card.price.into()]);
        }
        if let Some(b) = self.bargain() {
            let card = b.card();
            lines.push(format!("Bargain / {}", b.name()));
            lines.extend([card.rule.into(), card.price.into()]);
        }
        let bond = self.bond().map(|r| ("", r));
        for (lead, rule) in self.led().chain(bond) {
            lines.push(format!("{lead}{} / {}", rule.kind(), rule.text()));
        }
        for line in self.stats.iter().flatten() {
            lines.push(format!(
                "{} {}   /   {}",
                kinds::name(line.stat),
                kinds::gain(line.stat, 1),
                kinds::often(line.rank)
            ));
        }
        if let Some((c, terms)) = self.curse.zip(self.curse_terms()) {
            lines.push(format!("Curse of {}   /   {terms}", c.price().0));
        }
        for g in self.stones.into_iter().flatten() {
            lines.push(format!("{} passive  /  {}", g.name(), g.note()));
            if let Some(r) = self.setting(g) {
                lines.push(format!("Trigger  /  {}", r.text()));
            }
        }
        lines
    }
}
impl Campaign {
    /// The copy that moves up when one leaves this place in the list, or the
    /// new last one. `align_bench` would jump to a quite different piece.
    fn moved_up(&self, b: &Bench, place: Option<usize>) -> Option<u64> {
        let rest = self.by_shelf(b);
        place
            .and_then(|k| rest.get(k).or(rest.last()))
            .map(|p| p.mark)
    }
    fn by_shelf(&self, b: &Bench) -> Vec<Piece> {
        let shelf = b.shelf;
        // Both spellings find armour.
        let query = b.query.to_ascii_lowercase().replace("armor", "armour");
        let words = query.split_whitespace().collect::<Vec<_>>();
        let bank = shelf == Shelf::Store;
        let stock = if bank { &self.stored } else { &self.bag.pieces };
        let mut v = stock
            .0
            .iter()
            .rev()
            .copied()
            .filter(|p| shelf != Shelf::Worn || p.in_use(&self.bag))
            .filter(|p| b.kept == Some(p.mark) || p.found(&words, &self.bag))
            .collect::<Vec<_>>();
        use std::cmp::Reverse;
        match b.sorting() {
            1 => v.sort_by_key(|p| Reverse(p.quality as u8)),
            2 => v.sort_by_key(|p| Reverse((p.slots, p.free()))),
            3 => v.sort_by_key(|p| {
                Reverse((
                    p.stats.iter().flatten().count(),
                    p.stats.iter().flatten().map(|l| l.rank).sum::<u8>(),
                ))
            }),
            4 => v.sort_by_key(|p| p.item.slot().map(|s| s as usize)),
            _ => {}
        }
        v
    }
    fn loose(&self) -> Vec<Item> {
        let mut list = self
            .bag
            .order
            .iter()
            .copied()
            .filter(|i| i.is_stone())
            .collect::<Vec<_>>();
        list.sort_by_key(|i| {
            let c = i.cut().unwrap();
            (c.family as usize, c.tier, *i as usize)
        });
        list
    }
    pub(super) fn bank_piece(
        &mut self,
        mark: u64,
        from_store: bool,
    ) -> Result<Piece, &'static str> {
        if from_store {
            let k = self
                .stored
                .0
                .iter()
                .position(|p| p.mark == mark)
                .ok_or("Select an item.")?;
            let p = self.stored.0[k];
            if self.bag.count(p.item) == u16::MAX
                || self.bag.weight_tenths() + u32::from(p.item.weight()) >= self.capacity() * 2
            {
                return Err("Too heavy. Store another item first.");
            }
            self.stored.0.remove(k);
            self.stash[p.item as usize] -= 1;
            self.bag.add(p.item, 1);
            self.bag.pieces.0.push(p);
            Ok(p)
        } else {
            let p = self.bag.by_mark(mark).ok_or("Select an item.")?;
            let count = &mut self.stash[p.item as usize];
            if *count == u16::MAX {
                return Err("Storage full.");
            }
            self.bag.send_piece(mark, &mut self.stored)?;
            *count += 1;
            Ok(p)
        }
    }
    pub(super) fn hand_piece(&mut self, mark: u64, who: Person) -> Result<(), &'static str> {
        let p = self.bag.by_mark(mark).ok_or("Select an item.")?;
        let ally = self
            .party
            .others
            .iter_mut()
            .find(|m| m.person == who)
            .ok_or("Choose a companion.")?;
        if ally.bag.count(p.item) == u16::MAX {
            return Err("Pack full.");
        }
        self.bag.send_piece(mark, &mut ally.bag.pieces)?;
        ally.bag.add(p.item, 1);
        Ok(())
    }
}
impl Gate {
    pub(super) fn bench_ready(&self) -> bool {
        self.bench_lock().is_none()
    }
    /// Why gear can only be looked at right now, as a short label and as a
    /// sentence that says when it can be changed again.
    pub(super) fn bench_lock(&self) -> Option<(&'static str, &'static str)> {
        if self.phase != Phase::Explore {
            Some((
                "Combat",
                "Change equipment, fit gems and read scrolls between fights.",
            ))
        } else if self.rules.stepping {
            Some((
                "Exploring in turns",
                "Leave turns to change equipment, fit gems and read scrolls.",
            ))
        } else if !self.ready() || self.cinematic() {
            Some(("Action in progress", BUSY))
        } else {
            None
        }
    }
    pub(super) fn open_bench(&mut self, i: Option<Item>) {
        let mut b = Bench::default();
        let c = &self.campaign;
        if let Some(item) = i {
            if item.is_scroll() {
                b.scrolls = true;
                b.school = Some(item);
            } else if item.is_stone() {
                b.gem = Some(item);
                b.mark = c
                    .bag
                    .pieces
                    .0
                    .iter()
                    .rev()
                    .filter(|p| p.accepts(item))
                    .max_by_key(|p| p.in_use(&c.bag))
                    .map(|p| p.mark);
            } else {
                // The copy the inventory shows. An ordinary one has no record,
                // so the first rolled one is chosen instead.
                b.mark = c
                    .bag
                    .displayed(item)
                    .or_else(|| c.bag.pieces.0.iter().find(|p| p.item == item).copied())
                    .map(|p| p.mark);
            }
        }
        if c.bag.pieces.0.is_empty() && !c.stored.is_empty() {
            b.shelf = Shelf::Store;
        }
        self.hud.bench = b;
        self.panel = Panel::Jewels;
        self.hud.pinned = None;
        self.hud.details = None;
        self.hud.searching = false;
        self.hud.drag = None;
        self.hud.zones.clear();
        self.align_bench();
    }
    /// Typing starts a new search, which lists matching gear only.
    pub(super) fn search_bench(&mut self) {
        self.hud.bench.kept = None;
        self.align_bench();
    }
    fn align_bench(&mut self) {
        let c = &self.campaign;
        let b = &mut self.hud.bench;
        let choices = c.by_shelf(b);
        let gems = c.loose();
        let k = choices
            .iter()
            .position(|p| Some(p.mark) == b.mark)
            .or_else(|| choices.iter().position(|p| p.free() > 0))
            .unwrap_or_default();
        b.mark = choices.get(k).map(|p| p.mark);
        b.left = k / ROWS;
        let j = gems
            .iter()
            .position(|&i| Some(i) == b.gem)
            .or_else(|| {
                gems.iter()
                    .position(|&i| choices.get(k).is_some_and(|p| p.accepts(i)))
            })
            .unwrap_or_default();
        b.gem = gems.get(j).copied();
        b.right = j / GEMS;
        if b.school.is_none() {
            b.school = Item::SCROLLS.into_iter().find(|&i| c.bag.count(i) > 0);
            b.path = None;
        }
        if let Some(book) = b.school
            && b.path.is_none_or(|p| !book.schools().contains(&p))
        {
            b.path = book
                .schools()
                .iter()
                .copied()
                .find(|&p| c.check_scroll(book, p).is_ok())
                .or_else(|| book.schools().first().copied());
        }
    }
    fn jeweller(&mut self, e: Edit) -> Result<String, &'static str> {
        let b = &mut self.hud.bench;
        let c = &mut self.campaign;
        Ok(match e {
            Edit::Wear(mark) => {
                if !c.bag.wear_piece(mark) {
                    return Err("Select carried gear.");
                }
                let p = c.bag.by_mark(mark).unwrap();
                b.shelf = Shelf::Pack;
                format!(
                    "{}  /  {}",
                    p.item.name(),
                    if p.worn { "Equipped" } else { "Removed" }
                )
            }
            Edit::Store(mark) => {
                let from = b.shelf == Shelf::Store;
                let place = c.by_shelf(b).iter().position(|p| p.mark == mark);
                let p = c.bank_piece(mark, from)?;
                if from {
                    b.shelf = Shelf::Pack;
                } else {
                    b.mark = c.moved_up(b, place);
                }
                format!(
                    "{}  /  {}",
                    p.item.name(),
                    if from {
                        "Retrieved"
                    } else {
                        "Stored with its gems"
                    }
                )
            }
            Edit::Hand(mark, who) => {
                let place = c.by_shelf(b).iter().position(|p| p.mark == mark);
                c.hand_piece(mark, who)?;
                b.mark = c.moved_up(b, place);
                format!("Sent to {}", who.name())
            }
            Edit::Set(mark, i) => {
                if !c.bag.socket(mark, i) {
                    return Err("Choose a different cut or an empty socket.");
                }
                format!("{} fitted  /  Click a socket to recover its gem", i.name())
            }
            Edit::Lift(..) if b.shelf == Shelf::Store => return Err(RETRIEVE),
            Edit::Lift(mark, n) => {
                let i = c
                    .bag
                    .by_mark(mark)
                    .and_then(|p| p.stones.get(n).copied().flatten());
                if !c.bag.reclaim(mark, n) {
                    return Err("Select a filled socket.");
                }
                b.gem = i;
                format!("{} returned to your pack", i.unwrap().name())
            }
            Edit::Recut(gem, result) => {
                if b.gem != Some(gem) || b.recutting != Some((gem, result)) {
                    return Err("Review this cut first.");
                }
                c.recut(gem, result)?;
                b.gem = Some(result);
                b.recutting = None;
                format!("Five {} gems became {}", gem.name(), result.name())
            }
            Edit::Learn(book, path) => {
                c.learn_scroll(book, path)?;
                format!(
                    "{} learned {}  /  1 blood spent",
                    c.party.lead.name(),
                    training::lesson_name(path)
                )
            }
            _ => return Err("Select a piece."),
        })
    }
    pub(super) fn edit_bench(&mut self, h: &Handle, e: Edit) {
        if let Edit::Find(i) = e
            && self.panel == Panel::Inventory
        {
            self.open_bench(Some(i));
            return;
        }
        if self.panel != Panel::Jewels {
            return;
        }
        let b = &mut self.hud.bench;
        b.message.clear();
        if e.changes() || matches!(e, Edit::Tab(_) | Edit::Review(_) | Edit::Give(_)) {
            b.compare = false;
            b.triggers = false;
        }
        if !matches!(e, Edit::Trial) {
            b.trial = false;
        }
        if !matches!(e, Edit::Recut(..)) {
            b.recutting = None;
        }
        b.giving = matches!(e,Edit::Give(mark) if Some(mark)==b.mark&&!b.giving);
        match e {
            Edit::Tab(on) => b.scrolls = on,
            Edit::Compare => {
                b.compare = !b.compare;
                b.triggers = false;
            }
            Edit::Triggers => {
                b.triggers = !b.triggers;
                b.compare = false;
            }
            Edit::Trial if b.compare => b.trial = !b.trial,
            Edit::Clear => b.query.clear(),
            Edit::Sort => {
                // By slot comes up once for worn gear, not twice in a row.
                let orders = if b.shelf == Shelf::Worn { 4 } else { 5 };
                b.order = (b.order + 1) % orders;
                b.mark = self.campaign.by_shelf(b).first().map(|p| p.mark);
            }
            Edit::Shelf(s) => {
                b.shelf = s;
                b.mark = None;
                b.kept = None;
            }
            Edit::Select(mark) => {
                b.mark = Some(mark);
                let shelf = self.campaign.by_shelf(b);
                let piece = shelf.iter().find(|p| p.mark == mark);
                let takes = |i: Item| piece.is_some_and(|p| p.accepts(i));
                // The chosen gem stays unless this piece takes another instead.
                if !b.gem.is_some_and(takes) && self.campaign.loose().into_iter().any(takes) {
                    b.gem = None;
                }
            }
            Edit::Choose(i) => b.gem = Some(i),
            Edit::Review(i) if b.gem == Some(i) => match self.campaign.recipe(i) {
                Ok(result) => {
                    b.recutting = Some((i, result));
                    b.message = format!(
                        "Spend 5 loose {} gems for 1 {}. Fitted gems stay in place.",
                        i.name(),
                        result.name()
                    );
                }
                Err(reason) => b.message = reason.into(),
            },
            // The lists are not on the screen while the scrolls are.
            Edit::Page(right, n) if !b.scrolls => {
                let step = |k: usize, len: usize, rows: usize| {
                    k.saturating_add_signed(n as isize)
                        .min(len.saturating_sub(1) / rows)
                        * rows
                };
                if right {
                    let gems = self.campaign.loose();
                    b.gem = gems.get(step(b.right, gems.len(), GEMS)).copied();
                } else {
                    let choices = self.campaign.by_shelf(b);
                    b.mark = choices
                        .get(step(b.left, choices.len(), ROWS))
                        .map(|p| p.mark);
                }
            }
            Edit::Book(i) if i.is_scroll() => {
                b.school = Some(i);
                b.path = None;
            }
            Edit::Path(i) => b.path = Some(i),
            _ if e.changes() => {
                if let Some((_, when)) = self.bench_lock() {
                    self.hud.bench.message = when.into();
                    return;
                }
                match self.jeweller(e) {
                    Ok(message) => {
                        self.hud.bench.message = message;
                        self.hud.bench.kept = self.hud.bench.mark;
                        self.refresh(h);
                        if let Edit::Hand(_, who) = e
                            && let Some(i) = self.campaign.party.index(who)
                        {
                            self.refit(h, i);
                        }
                        if matches!(e, Edit::Learn(..)) {
                            self.blood_bar();
                        }
                        self.save(false);
                    }
                    Err(why) => self.hud.bench.message = why.into(),
                }
            }
            _ => (),
        }
        self.hud.zones.clear();
        self.hud.hover = None;
        self.align_bench();
    }

    pub(super) fn loot_copy(&self, i: Item) -> Option<Piece> {
        let Panel::Loot(k) = self.panel else {
            return None;
        };
        let s = self.sites.get(k)?;
        if s.kind == SiteKind::Dropped {
            return self.ground_copy(s.at, i);
        }
        let id = self
            .campaign
            .pickup_source(self.map.pickups.get(&s.key).map(|p| p.id.as_str()), s.key);
        self.campaign.fresh_piece(&id, i)
    }
}
