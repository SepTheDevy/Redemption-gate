//! Where things go when they are let go: one answer for the word at the
//! pointer and for the deed itself.
use super::*;
use crate::gate::ui::{
    carry::{Load, Verdict},
    look::Held,
    spot::List as Rows,
};
use inventory::shelves::SOLD_OUT;

/// What letting go of the carried things here means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Goal {
    Stay,
    /// Another place in the same bag: that of this thing, or the end.
    Place(Option<spot::Key>),
    Hold(Holder),
    /// Take off what is worn.
    Off,
    Sell,
    Buy(Person),
    /// Buy it back for whoever sold it.
    Back,
    Wear(Person, Slot),
    Set(Person, u64),
}
const SHOP: &str = "Buy it first.";
const FLOOR: &str = "Take it first.";

impl Gate {
    /// None where the things of a grid mean nothing to the item windows, such
    /// as on the bar.
    pub(super) fn goal(
        &self,
        grid: Grid,
        picked: &Picked,
        onto: Id,
    ) -> Option<Result<Goal, &'static str>> {
        let shop = matches!(grid, Grid::Trader | Grid::Sold);
        Some(match onto {
            Id::World => match grid {
                Grid::Found(_) => Ok(Goal::Stay),
                Grid::Trader | Grid::Sold => Err(SHOP),
                _ => Ok(Goal::Hold(Holder::Ground(self.hero().at))),
            },
            Id::Face(p) => self.hand(grid, p),
            // The faces at the head of the party, loot and storage windows.
            Id::Button(spot::Button::Other(n)) => self.hand(grid, parts::party::face(self, n)?),
            Id::Cell(to, n) => match self.jewel(grid, picked, to, n) {
                Some(goal) => goal,
                None if to == grid && n != HEAD => Ok(self.place_for(grid, picked, n)),
                None => self.goal_of(grid, to),
            },
            Id::Worn(p, s) => {
                let on = self.items_worn(p, s);
                if let Some(goal) = on.and_then(|k| self.socket_for(grid, picked, (p, k))) {
                    return Some(goal);
                }
                let [key] = picked.keys[..] else {
                    return Some(Err("Drag one item to equip it."));
                };
                let cell = self.items_cell(grid, key)?;
                if on == Some(key) && matches!(grid, Grid::Bag(o) | Grid::Worn(o) if o == p) {
                    Ok(Goal::Stay)
                } else if !transfer::fits(cell.item, s) {
                    Err("That does not fit there.")
                } else if shop {
                    Err(SHOP)
                } else {
                    Ok(Goal::Wear(p, s))
                }
            }
            Id::Row(Rows::Sockets, _) => {
                let (p, mark) = self.items.card.as_ref()?.piece()?;
                if self.in_chest(grid) {
                    return Some(Err(FLOOR));
                }
                let key = spot::Key::Exact(mark);
                self.socket_for(grid, picked, (p, key))
                    .unwrap_or(Err("Only gems go into a socket."))
            }
            _ => return None,
        })
    }
    /// Things let go in their own bag change places, as the player wants them.
    fn place_for(&self, grid: Grid, picked: &Picked, n: u16) -> Goal {
        if !matches!(grid, Grid::Bag(_) | Grid::Storage) {
            return Goal::Stay;
        }
        let list = self.items.list(grid);
        let onto = list.and_then(|l| l.shown().get(usize::from(n)).copied());
        match onto {
            Some(k) if picked.keys.contains(&k) => Goal::Stay,
            onto => Goal::Place(onto),
        }
    }
    /// Into the bag of a member.
    pub(super) fn hand(&self, grid: Grid, p: Person) -> Result<Goal, &'static str> {
        match grid {
            Grid::Bag(own) if own == p => Ok(Goal::Stay),
            Grid::Worn(own) if own == p => Ok(Goal::Off),
            Grid::Trader | Grid::Sold => Ok(Goal::Buy(p)),
            _ => Ok(Goal::Hold(Holder::Person(p))),
        }
    }
    pub(super) fn goal_of(&self, grid: Grid, to: Grid) -> Result<Goal, &'static str> {
        let shop = matches!(grid, Grid::Trader | Grid::Sold);
        match to {
            _ if to == grid => Ok(Goal::Stay),
            Grid::Bag(p) | Grid::Worn(p) => self.hand(grid, p),
            Grid::Trader | Grid::Sold => match grid {
                Grid::Bag(_) | Grid::Worn(_) => Ok(Goal::Sell),
                Grid::Trader | Grid::Sold => Ok(Goal::Stay),
                _ => Err("Take it into a bag first."),
            },
            _ if shop => Err(SHOP),
            Grid::Found(_) if self.in_chest(grid) => Err(FLOOR),
            Grid::Storage => Ok(Goal::Hold(Holder::Storage)),
            Grid::Found(n) => match self.items.known.get(n as usize) {
                Some(&to @ Holder::Ground(_)) => Ok(Goal::Hold(to)),
                _ => Err("Nothing can be put there."),
            },
            Grid::Goods => Err("Nothing can be put there."),
        }
    }
    /// A chest takes nothing in. It gives to a bag or to the storage.
    fn in_chest(&self, grid: Grid) -> bool {
        matches!(self.items_holder(grid), Some(Holder::Site(_)))
    }
    /// A jewel let go on a piece with sockets goes into it. In another bag it
    /// is simply handed over when it does not fit.
    fn jewel(
        &self,
        grid: Grid,
        picked: &Picked,
        to: Grid,
        n: u16,
    ) -> Option<Result<Goal, &'static str>> {
        let Grid::Bag(p) = to else { return None };
        let list = self.items.list(to)?;
        let key = *list.shown().get(usize::from(n))?;
        let goal = self.socket_for(grid, picked, (p, key))?;
        (goal.is_ok() || grid == to).then_some(goal)
    }
    fn socket_for(
        &self,
        grid: Grid,
        picked: &Picked,
        (p, key): (Person, spot::Key),
    ) -> Option<Result<Goal, &'static str>> {
        let [spot::Key::Kind(gem)] = picked.keys[..] else {
            return None;
        };
        let spot::Key::Exact(mark) = key else {
            return None;
        };
        let piece = self.campaign.exact(Holder::Person(p), mark)?;
        // Out of a chest it goes into a bag first.
        if !gem.is_stone() || piece.slots == 0 || self.in_chest(grid) {
            return None;
        }
        Some(match grid {
            Grid::Trader | Grid::Sold => Err(SHOP),
            _ => match transfer::refuses(&piece, gem) {
                Some(why) => Err(why),
                None => Ok(Goal::Set(p, mark)),
            },
        })
    }

    /// The word at the pointer while things are carried. The rule behind it is
    /// asked, so that a yes here is a yes when they are let go.
    pub(in crate::gate) fn items_verdict(
        &self,
        load: Load,
        picked: &Picked,
        onto: Id,
    ) -> Option<Verdict> {
        let Load::Items(grid) = load else { return None };
        let goal = self.goal(grid, picked, onto)?;
        Some(match goal.map_err(String::from) {
            Ok(goal) => match self.word(goal, grid, picked) {
                Ok(text) => Verdict::Yes(text.into()),
                Err(why) => Verdict::No(why.into()),
            },
            Err(why) => Verdict::No(why.into()),
        })
    }
    pub(super) fn word(&self, goal: Goal, grid: Grid, picked: &Picked) -> Result<String, String> {
        let all = picked.keys.iter().filter_map(|&k| self.items_cell(grid, k));
        self.word_of(goal, grid, &all.collect::<Vec<_>>())
    }
    pub(super) fn word_of(&self, goal: Goal, grid: Grid, cells: &[Cell]) -> Result<String, String> {
        let name = |many: &str| match cells {
            [one] => one.item.name().to_owned(),
            all => format!("{} {many}", all.len()),
        };
        let from = self.items_holder(grid);
        let coins = |n: u32| format!("{n} {}", self.campaign.currency());
        match goal {
            Goal::Stay | Goal::Place(_) => Ok(String::new()),
            Goal::Hold(to) => {
                let from = from.ok_or("That is no longer there.")?;
                // The floor within reach has been walked to already.
                match from {
                    Holder::Ground(_) | Holder::Site(_) => {
                        self.may_move_now()?;
                        if !self.can_drop() {
                            return Err("Wait for a free action.".into());
                        }
                    }
                    _ => self.may_move(from, to)?,
                }
                if self.fighting() && cells.len() != 1 {
                    return Err("Only one stack at a time in a fight.".into());
                }
                match to {
                    Holder::Person(p) => {
                        let load = self.would_carry(p, cells);
                        let [then, limit] = [load.then, load.limit].map(kilos);
                        let chest = matches!(from, Holder::Site(_));
                        match load.room {
                            _ if chest && !self.one_fits(p, cells) => {
                                Err(self.too_heavy(p, cells, from))
                            }
                            Room::None => Err(self.too_heavy(p, cells, from)),
                            Room::Some => Ok(format!("Give to {}, not all of it fits", p.name())),
                            Room::All => {
                                Ok(format!("Give to {}, then {then} of {limit} kg", p.name()))
                            }
                        }
                    }
                    Holder::Storage => Ok("Put into storage".into()),
                    _ => Ok(format!("Drop {}", name("items"))),
                }
            }
            Goal::Off => {
                let Grid::Worn(p) = grid else {
                    return Ok(String::new());
                };
                let item = cells.first().map(|c| c.item);
                self.may_wear(Holder::Person(p), item, p)?;
                Ok(format!("Unequip {}", name("items")))
            }
            Goal::Sell => {
                self.shop_open()?;
                let Some(Holder::Person(p)) = from else {
                    return Err("Take it into a bag first.".into());
                };
                if matches!(grid, Grid::Worn(_)) {
                    return Err(transfer::WORN.into());
                }
                let (mut sum, mut why) = (0, None);
                for pick in cells.iter().map(|c| c.pick) {
                    let (sold, stays) = self.campaign.for_sale(p, pick);
                    let paid = |&s: &Pick| match s {
                        Pick::Kind(_, n) => self.campaign.price_of(from?, s).map(|c| c.paid(n)),
                        Pick::Exact(_) => self.campaign.price_of(from?, s).map(|c| c.paid(1)),
                    };
                    sum += sold.iter().filter_map(paid).map(u32::from).sum::<u32>();
                    why = why.or(stays.map(|s| s.1));
                }
                match sum {
                    0 => Err(why.unwrap_or("Nobody buys that here.").into()),
                    _ => Ok(format!("Sell {} for {}", name("items"), coins(sum))),
                }
            }
            Goal::Buy(_) | Goal::Back => {
                self.shop_open()?;
                // What is sold out stays behind.
                let there = cells.iter().filter(|c| c.left != Some(0));
                let there: Vec<Cell> = there.cloned().collect();
                if there.len() < cells.len() {
                    return match &there[..] {
                        [] => Err(SOLD_OUT.into()),
                        some => self.word_of(goal, grid, some),
                    };
                }
                let price = |c: &Cell| c.price.map_or(0, |p| p.coins);
                let sum: u32 = cells.iter().map(price).sum();
                if sum > self.campaign.bag.wealth() {
                    return Err(format!("Not enough {}.", self.campaign.currency()));
                }
                if let Goal::Buy(p) = goal
                    && !self.one_fits(p, cells)
                {
                    return Err(self.too_heavy(p, cells, Holder::Person(p)));
                }
                Ok(match grid {
                    Grid::Sold => format!("Buy {} back for {}", name("items"), coins(sum)),
                    _ => format!("Buy {} for {}", name("items"), coins(sum)),
                })
            }
            Goal::Wear(p, _) => {
                let from = from.ok_or("That is no longer there.")?;
                self.may_wear(from, cells.first().map(|c| c.item), p)?;
                Ok(format!("{} equips {}", p.name(), name("items")))
            }
            Goal::Set(p, mark) => {
                self.may_rework()?;
                let from = from.ok_or("That is no longer there.")?;
                if from != Holder::Person(p) {
                    self.may_move(from, Holder::Person(p))?;
                }
                let own = self.campaign.exact(Holder::Person(p), mark);
                let own = own.map_or("it", |o| o.item.name());
                Ok(format!("Set into {own}"))
            }
        }
    }

    /// What lies in the hand: the first three pictures and how many things.
    pub(in crate::gate) fn items_held(&self, load: Load, picked: &Picked) -> Option<Held> {
        let Load::Items(grid) = load else { return None };
        let cells = picked.keys.iter().map(|&k| self.items_cell(grid, k));
        let cells: Vec<Cell> = cells.flatten().collect();
        let mut held = Held {
            count: match &cells[..] {
                [one] => one.n.into(),
                all => all.len() as u32,
            },
            ..Held::default()
        };
        for (to, c) in held.icons.iter_mut().zip(&cells) {
            *to = Some((c.item.icon(), tone(c)));
        }
        Some(held)
    }
    /// What the selected things weigh together.
    pub(in crate::gate) fn items_weigh(&self, picked: &Picked) -> String {
        let Some(grid) = picked.grid else {
            return String::new();
        };
        let cells = picked.keys.iter().filter_map(|&k| self.items_cell(grid, k));
        format!("{} kg", kilos(cells.map(|c| c.weight()).sum()))
    }
}

/// What a member would carry with more in the bag. Weights are in tenths of a
/// kilogram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burden {
    pub now: u32,
    pub then: u32,
    pub limit: u32,
    pub room: Room,
}
/// How much of it the rules let into the bag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    All,
    Some,
    None,
}
impl Burden {
    /// What the load does to this person, in the words of the rule.
    pub fn says(&self, who: Person) -> Option<String> {
        if self.then <= self.limit {
            None
        } else if self.then < 2 * self.limit {
            Some(format!("{} walks slowly.", who.name()))
        } else {
            Some(format!("{} cannot move.", who.name()))
        }
    }
}
impl Gate {
    /// Who is full, and who else could take it. The one who has it already is
    /// no answer.
    fn too_heavy(&self, p: Person, cells: &[Cell], from: Holder) -> String {
        let people = self.campaign.people().into_iter();
        let mut others = people.filter(|&o| o != p && from != Holder::Person(o));
        let free = others.find(|&o| self.would_carry(o, cells).room == Room::All);
        let can = free.map(|o| format!(" {} can.", o.name()));
        format!("{} cannot carry more.{}", p.name(), can.unwrap_or_default())
    }
    /// A shop and a chest hand a stack over whole or not at all. True when one
    /// of these fits.
    fn one_fits(&self, p: Person, cells: &[Cell]) -> bool {
        let room = |i| self.campaign.room_for(Holder::Person(p), i);
        cells.iter().any(|c| room(c.item) >= c.n)
    }
    pub(in crate::gate) fn would_carry(&self, p: Person, more: &[Cell]) -> Burden {
        let c = &self.campaign;
        let now = c.bag_of(p).map_or(0, |b| b.weight_tenths());
        let then = now + more.iter().map(Cell::weight).sum::<u32>();
        let to = Holder::Person(p);
        let limit = c.capacity_of(p).unwrap_or(0);
        let fits = |m: &Cell| c.room_for(to, m.item) >= m.n;
        let room = if more.iter().all(fits) && (then == now || then < 2 * limit) {
            Room::All
        } else if more.iter().any(|m| c.room_for(to, m.item) > 0) {
            Room::Some
        } else {
            Room::None
        };
        Burden {
            now,
            then,
            limit,
            room,
        }
    }
}
