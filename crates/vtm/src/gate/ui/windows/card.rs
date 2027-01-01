//! The item card: one thing with everything about it, and the place where
//! jewels are set and taken out. The window draws `Items::card.shown`.
use super::item_tip::{big, compare};
use super::*;
use crate::gate::ui::tip::Row;
use crate::gate::wonders;
use inventory::Piece;

/// The open card. It follows its thing from bag to bag and closes when the
/// thing is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub grid: Grid,
    pub key: spot::Key,
    /// Which state of the bags `shown` belongs to.
    made: Option<(u32, u32, u32)>,
    pub shown: Shown,
}
/// What the card says, with finished words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub icon: &'static str,
    pub name: String,
    pub kind: String,
    pub tone: Tone,
    /// Who has it on, or in whose hands it lies.
    pub owner: Option<Person>,
    pub place: String,
    /// Origin and total capacity, including sockets that are full.
    pub origin: Option<String>,
    /// Large numbers: value and label.
    pub big: Vec<(String, String)>,
    pub does: String,
    pub lore: &'static str,
    pub traits: Vec<Trait>,
    /// What actually counts on an ordinary attack with the item equipped.
    pub attack: Option<String>,
    /// What the damage pool in the header would actually roll.
    pub roll: Option<String>,
    pub removing: bool,
    /// Why the properties do not count now.
    pub idle: Option<&'static str>,
    pub curse: Option<(String, String)>,
    /// Powers of the piece: name and what they do.
    pub powers: Vec<(String, String)>,
    pub sockets: Vec<Socket>,
    /// Two jewels of one family.
    pub links: Vec<String>,
    /// Full set thresholds, including the colours worn elsewhere.
    pub sets: Vec<String>,
    /// What would change for the person shown.
    pub changes: Vec<Row>,
    pub weight: String,
    pub price: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub name: &'static str,
    pub contribution: Option<vtm_game::rpg::dark_ages::Contribution>,
    /// Out of five.
    pub rank: u8,
    pub gain: String,
    pub often: &'static str,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Socket {
    pub gem: Option<Item>,
    pub name: String,
    pub does: String,
    pub trigger: Option<(String, String)>,
}

impl Card {
    pub fn new(grid: Grid, key: spot::Key) -> Self {
        Self {
            grid,
            key,
            made: None,
            shown: Shown::default(),
        }
    }
    /// Owner and mark, if jewels can be set here at all.
    pub fn piece(&self) -> Option<(Person, u64)> {
        match (self.grid, self.key) {
            (Grid::Bag(p) | Grid::Worn(p), spot::Key::Exact(mark)) => Some((p, mark)),
            _ => None,
        }
    }
}

impl Gate {
    pub(super) fn card_frame(&mut self, ui: &mut Ui, now: Ms) {
        self.card_fresh(ui, now);
        // The window is as high as what it says.
        let Some(card) = &self.items.card else { return };
        let w = &mut ui.windows;
        let [x, y, wide, room] = Win::Examine.start_above(w.area, w.higher);
        let high = card.shown.height(wide).min(room);
        w.want(Win::Examine, [x, y, wide, high], 0.);
    }
    fn card_fresh(&mut self, ui: &mut Ui, now: Ms) {
        if self.items.card.is_some() && !ui.windows.open(Win::Examine) {
            self.items.card = None;
        }
        let Some(card) = &self.items.card else { return };
        let stamp = (self.items.turn, self.campaign.rounds, self.round);
        if card.made == Some(stamp) {
            return;
        }
        let key = card.key;
        let Some(grid) = self.where_now(card.grid, key) else {
            self.items.card = None;
            ui.windows.close(Win::Examine, now);
            return;
        };
        let shown = self.card_of(grid, key);
        self.items.card = shown.map(|shown| Card {
            grid,
            key,
            made: Some(stamp),
            shown,
        });
    }
    /// Things are carried about while their card is open.
    fn where_now(&self, grid: Grid, key: spot::Key) -> Option<Grid> {
        let people = self.campaign.people().into_iter().map(Grid::Bag);
        let mut all = std::iter::once(grid).chain(people).chain([Grid::Storage]);
        all.find(|&g| self.items_cell(g, key).is_some())
    }
    pub(super) fn card_of(&self, grid: Grid, key: spot::Key) -> Option<Shown> {
        let cell = self.items_cell(grid, key)?;
        let owner = match grid {
            Grid::Bag(p) | Grid::Worn(p) => Some(p),
            _ => None,
        };
        // Worn things are shown with the numbers of whoever wears them.
        let who = owner.filter(|_| cell.worn).or(self.items.who)?;
        let fit = Fitting::new(&self.campaign, who)?;
        let mine = owner == Some(who);
        let (mut tried, figures) = super::item_tip::figures_of(self, &fit, &cell, mine);
        let removing = mine && cell.worn;
        if removing {
            tried = fit
                .without_item(self, &cell)
                .map(|t| super::item_tip::levelled(self, &fit, t));
        }
        let slot = cell.item.slot().zip(figures);
        let large = slot.map_or(vec![], |(s, f)| big(s, &f));
        let tip = super::item_tip::facts(cell.item, cell.n, None, None, true);
        let part = |r| match r {
            Row::Big(value, unit, label) => Some((value + &unit, label)),
            _ => None,
        };
        let mut shown = Shown {
            icon: cell.item.icon(),
            name: tip.title,
            kind: match cell.piece {
                Some(p) => format!("{} {}", p.quality.name(), kinds::word(cell.item)),
                None => tip.kind,
            },
            tone: tone(&cell),
            owner,
            place: self.place_of(grid, &cell),
            big: large.into_iter().filter_map(part).collect(),
            roll: slot.and_then(|(slot, f)| {
                if !matches!(slot, Slot::Main | Slot::Ranged) || f[0] == 0. || f[1] == 0. {
                    return None;
                }
                let hard = f[12] as u8;
                let dice = (f[1] - f[10]).max(0.) as u8;
                let dice = if dice == 1 {
                    "1 damage die".into()
                } else {
                    format!("{dice} damage dice")
                };
                let sure = match f[10] as u8 {
                    0 => String::new(),
                    1 => " and 1 automatic success".to_owned(),
                    n => format!(" and {n} automatic successes"),
                };
                Some(format!(
                    "Base difficulty {hard} to hit. One net success gives {dice}{sure} before soak."
                ))
            }),
            does: self
                .gear_rule(cell.item, cell.piece)
                .unwrap_or_else(|| cell.item.description(true).to_owned()),
            lore: "",
            removing,
            changes: tried
                .iter()
                .flat_map(|t| t.changes().map(compare))
                .collect(),
            weight: format!("{} kg", kilos(cell.weight())),
            price: cell.price.map(|p| match grid {
                Grid::Trader | Grid::Sold => p.coins,
                _ => u32::from(p.paid(cell.n)),
            }),
            ..Shown::default()
        };
        if let Some(p) = cell.piece {
            self.workshop(&mut shown, p, owner);
            let gems: Vec<_> = p.stones.into_iter().flatten().collect();
            shown.sets = self
                .style_rows(who, &gems, true)
                .into_iter()
                .filter_map(|row| match row {
                    Row::Text(text) => Some(text),
                    _ => None,
                })
                .collect();
            if !shown.traits.is_empty()
                && let Some((f, a, target)) = fit.with_item(self, &cell, mine)
            {
                if f.weapon == Weapon::Feral
                    && matches!(
                        cell.item.slot(),
                        Some(Slot::Main | Slot::Off | Slot::Ranged)
                    )
                {
                    shown.idle = Some("Weapons do not count in beast form.");
                } else {
                    shown.attack = Some(kinds::attack_note(f, a, self.round, target));
                    for (line, row) in p.stats.iter().flatten().zip(&mut shown.traits) {
                        row.contribution = f.attack_property(a, line.stat, line.rank);
                    }
                }
            }
        }
        Some(shown)
    }
    /// Properties, curse and sockets of one own piece.
    fn workshop(&self, shown: &mut Shown, p: Piece, owner: Option<Person>) {
        let district = p.district.label();
        shown.origin = Some(match p.slots {
            0 => format!("{district} · No sockets"),
            1 => format!("{district} · 1 socket"),
            n => format!("{district} · {n} sockets"),
        });
        let all = p.stats.iter().flatten();
        shown.traits = all
            .map(|l| Trait {
                name: kinds::name(l.stat),
                contribution: None,
                rank: l.rank,
                gain: kinds::gain(l.stat, 1),
                often: kinds::often(l.rank),
            })
            .collect();
        let bag = owner.and_then(|p| self.campaign.bag_of(p));
        shown.idle = match bag {
            Some(b) if p.active(b, false) => None,
            Some(b) if p.in_use(b) => Some("Counts while it is in hand."),
            _ => Some("Counts while it is equipped."),
        };
        shown.curse = p.curse.map(|c| {
            let (why, stat, cost) = c.price();
            let cost = format!("{} {}", kinds::name(stat), kinds::gain(stat, cost));
            let gift = p.stats[0].map(|l| (kinds::name(l.stat), kinds::gain(l.stat, 1)));
            let text = match gift {
                Some((name, gain)) => {
                    format!("Extra {name} {gain} every round it applies. {cost} while active.")
                }
                None => cost,
            };
            (format!("Curse of {why}"), text)
        });
        let own = p.inscription().into_iter().chain(p.bond());
        let rule = |r: wonders::Rule| {
            let does = format!("{}: {}.", r.cue.label(), kinds::plain(r.gift.effect()));
            (r.gift.name().to_owned(), does)
        };
        shown.powers = own.map(rule).collect();
        let places = p.stones.iter().take(p.slots.into());
        let socket = |gem: &Option<Item>| match *gem {
            None => Socket {
                name: "Empty socket".into(),
                does: "Drag a gem here or click.".into(),
                ..Socket::default()
            },
            Some(gem) => {
                let family = gem.cut().map_or("Gem", |c| c.family.name());
                let does = format!("{family}. {}.", kinds::plain(gem.note()));
                Socket {
                    gem: Some(gem),
                    name: gem.name().into(),
                    does,
                    trigger: p.setting(gem).map(rule),
                }
            }
        };
        shown.sockets = places.map(socket).collect();
        let pairs = inventory::gems::Family::ALL
            .into_iter()
            .filter(|&f| p.linked(f));
        let pair = |f: inventory::gems::Family| {
            let gain = kinds::gain(f.link(), 1);
            format!(
                "{} pair: {} {gain}, always",
                f.name(),
                kinds::name(f.link())
            )
        };
        shown.links = pairs.map(pair).collect();
    }

    /// The jewels of the whole company and of the storage that fit a piece,
    /// those of its owner first.
    pub(in crate::gate) fn gems_for(&self, (owner, mark): (Person, u64)) -> Vec<(Item, Holder)> {
        let to = Holder::Person(owner);
        let Some(piece) = self.campaign.exact(to, mark) else {
            return vec![];
        };
        let others = self.campaign.people().into_iter().filter(|p| *p != owner);
        let others = others.map(Holder::Person).chain([Holder::Storage]);
        let open = |h: &Holder| self.may_move(*h, to).is_ok();
        let from: Vec<Holder> = std::iter::once(to).chain(others.filter(open)).collect();
        let fits = |i: &Item| i.is_stone() && transfer::refuses(&piece, *i).is_none();
        let held = |i: Item| {
            let mut all = from.iter().filter(|h| self.campaign.count_in(**h, i) > 0);
            Some((i, *all.next()?))
        };
        Item::ALL
            .iter()
            .copied()
            .filter(fits)
            .filter_map(held)
            .collect()
    }
}
