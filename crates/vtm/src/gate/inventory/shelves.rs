//! What the merchants have left. Each of them holds a few lots of every kind
//! and gets new goods whenever the party has finished a quest. Only the lots
//! bought since then are kept in the save, so nothing has to happen while
//! nobody looks, and a save from before this rule finds full shelves.
use super::super::{
    Campaign,
    prague::{Room, Visit},
    story::goals,
};
use super::Item;

/// Why nothing of a kind can be bought.
pub(in crate::gate) const SOLD_OUT: &str = "Sold out.";
/// When that changes.
pub(in crate::gate) const DELIVERY: &str = "New goods arrive when you finish a quest.";

/// Whose shelf it is. Two rooms of one merchant share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::gate) enum Keeper {
    Jiri,
    Unorna,
    Orvus,
    Friedrich,
    Otto,
    Sumner,
    Club,
    Hank,
    Emelia,
}
impl Keeper {
    pub fn at(room: Room, v: Visit) -> Self {
        match room {
            Room::Place(47) => Self::Orvus,
            Room::Place(56) => Self::Friedrich,
            Room::Place(79) => Self::Otto,
            Room::Place(90) => Self::Sumner,
            Room::Place(91) => Self::Club,
            Room::Place(109) => Self::Hank,
            Room::Place(111) => Self::Emelia,
            _ if v == Visit::Smith => Self::Jiri,
            _ => Self::Unorna,
        }
    }
    /// "Name / place", as the windows of the shops say it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Jiri => "Jiri    /    Smithy",
            Self::Unorna => "Unorna    /    Apothecary",
            Self::Orvus => "Orvus    /    Order of Hermes",
            Self::Friedrich => "Friedrich / Vienna",
            Self::Otto => "Otto / Van",
            Self::Sumner => "Sumner / Curio shop",
            Self::Club => "Club Tenebrae",
            Self::Hank => "Hank / Gun Haven",
            Self::Emelia => "Emelia / New Moon",
        }
    }
}
/// How many lots of a kind one delivery brings. What a fight uses up comes in
/// plenty, so nobody goes without it. A made piece is a choice.
pub(in crate::gate) fn lots(item: Item) -> u8 {
    use Item::*;
    match item {
        Arrow | Nine | Cartridges | RifleAmmo | Shells | HeavyRounds => 12,
        Minor | Elixir | Flask => 8,
        Holy | Stake => 6,
        Major | Remedy => 4,
        Dagger => 3,
        Assault => 1,
        _ => 2,
    }
}

/// What was bought from one merchant since the last delivery.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Shelf {
    keeper: Keeper,
    /// The quests that were finished then, see `goals::finished`.
    filled: u16,
    gone: Vec<(Item, u8)>,
}
/// The amounts themselves may change with a later version, so a save is not
/// held to them.
pub(super) fn valid(all: &[Shelf]) -> bool {
    let once = |n: usize, s: &Shelf| all[..n].iter().all(|o| o.keeper != s.keeper);
    let sound = |s: &Shelf| {
        let mut kinds = s.gone.iter().enumerate();
        kinds.all(|(n, g)| g.1 > 0 && s.gone[..n].iter().all(|o| o.0 != g.0))
    };
    all.iter().enumerate().all(|(n, s)| once(n, s) && sound(s))
}

impl Campaign {
    /// How many lots this merchant still has.
    pub(in crate::gate) fn left(&self, keeper: Keeper, item: Item) -> u8 {
        let shelf = self.armoury.shelves.iter().find(|s| s.keeper == keeper);
        let gone = shelf.and_then(|s| Some((s, s.gone.iter().find(|g| g.0 == item)?.1)));
        // Counted last: hardly any shelf has a gap.
        let gone = gone.filter(|(s, _)| s.filled == goals::finished(self));
        lots(item).saturating_sub(gone.map_or(0, |g| g.1))
    }
    /// One lot is bought.
    pub(in crate::gate) fn take_lot(&mut self, keeper: Keeper, item: Item) {
        let filled = goals::finished(self);
        let shelves = &mut self.armoury.shelves;
        // What was bought before a delivery no longer counts.
        shelves.retain(|s| s.keeper != keeper || s.filled == filled);
        let at = shelves.iter().position(|s| s.keeper == keeper);
        let at = at.unwrap_or_else(|| {
            shelves.push(Shelf {
                keeper,
                filled,
                gone: Vec::new(),
            });
            shelves.len() - 1
        });
        let gone = &mut shelves[at].gone;
        match gone.iter_mut().find(|g| g.0 == item) {
            Some(g) => g.1 = g.1.saturating_add(1),
            None => gone.push((item, 1)),
        }
    }
}

#[cfg(test)]
mod tests;
