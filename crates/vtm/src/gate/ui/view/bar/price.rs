//! What a thing takes, with amounts, and which of it is the scarcest.
use super::super::super::tip::Cost as Price;
use super::*;
use series::Step;

/// Which costs a thing has is known to the rules (`Gate::costs`). This adds
/// how much of each.
pub fn prices(g: &Gate, tile: Tile) -> Vec<Price> {
    (g.costs(tile).into_iter())
        .map(|cost| match cost {
            Cost::Action => Price::Action(1),
            Cost::Movement => Price::Move(g.remaining / METRE),
            Cost::Blood => Price::Blood(match tile {
                Tile::Blood(vitae::Power::Art(a)) => a.cost(),
                _ => 1,
            }),
            Cost::Willpower => Price::Will(1),
            Cost::Arrows => Price::Arrows(arrows(g, tile)),
        })
        .collect()
}
/// Speed is the one thing whose blood may go past the limit of a turn.
pub fn past(tile: Tile) -> bool {
    tile == Tile::Blood(vitae::Power::Celerity)
}
/// Arrows, or the rounds that leave the magazine.
fn arrows(g: &Gate, tile: Tile) -> u16 {
    let rounds = |k: Attack| u16::from(g.rounds(k));
    match tile {
        Tile::Skill(Plan::Hail(n)) => n.into(),
        Tile::Skill(Plan::Single(k) | Plan::Pair(_, k)) => rounds(k).max(1),
        Tile::Skill(Plan::Series(s)) => {
            let shots = (s.0.iter().flatten()).map(|step| match step {
                Step::Attack(k, _) => rounds(*k),
                _ => 0,
            });
            shots.sum::<u16>().max(1)
        }
        _ => 1,
    }
}

/// What the leading person has left. Looked up once for all cells.
pub(super) struct Purse {
    acted: bool,
    metres: f32,
    /// What this turn allows, and all there is.
    blood: u8,
    pool: u8,
    will: u8,
    arrows: u16,
}
impl Purse {
    pub fn of(g: &Gate) -> Self {
        let fight = g.phase != Phase::Explore;
        Self {
            acted: fight && g.units.get(HERO).is_some_and(|u| u.acted),
            metres: if fight { g.remaining / METRE } else { f32::MAX },
            blood: g.campaign.vitae().map_or(0, |v| v.allowance()),
            pool: g.campaign.vitae().map_or(0, |v| v.pool),
            will: g.campaign.willpower,
            // What the gun has loaded, or the arrows.
            arrows: (super::super::arms::shots(g))
                .map_or_else(|| g.campaign.bag.count(Item::Arrow), |(now, _)| now),
        }
    }
    fn short(&self, price: Price, past: bool) -> bool {
        match price {
            Price::Action(_) => self.acted,
            Price::Move(_) => self.metres <= 0.,
            Price::Blood(n) => (if past { self.pool } else { self.blood }) < n,
            Price::Will(n) => self.will < n,
            Price::Arrows(n) => self.arrows < n,
        }
    }
    /// What is missing comes first, else what comes back last.
    pub fn scarcest(&self, prices: &[Price], past: bool) -> Option<Toll> {
        let rank = |p: &Price| match p {
            Price::Will(_) => 0,
            Price::Blood(_) => 1,
            Price::Arrows(_) => 2,
            Price::Action(_) => 3,
            Price::Move(_) => 4,
        };
        let first = (prices.iter()).min_by_key(|p| (!self.short(**p, past), rank(p)))?;
        Some(match first {
            Price::Will(_) => Toll::Will,
            Price::Blood(_) => Toll::Blood,
            Price::Arrows(_) => Toll::Arrows,
            Price::Action(_) => Toll::Action,
            Price::Move(_) => Toll::Move,
        })
    }
}
