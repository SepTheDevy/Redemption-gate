//! What a thing would change for one person, wherever it lies now. The same
//! trial and the same figures as the list of a worn place.
use super::wear::{figures, put_on, ready_for};
use super::*;
use inventory::{Bag, Piece};

/// The person as the rules see them, kept while many things are tried on.
pub(in crate::gate) struct Fitting {
    pub who: Person,
    /// This person is in front here.
    pub sheet: Campaign,
    bag: Bag,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Tried {
    pub now: Figures,
    pub then: Figures,
}
impl Tried {
    /// Figures that change by a visible step: name, now, then. The weight is
    /// said elsewhere.
    pub fn changes(&self) -> impl Iterator<Item = (&'static str, f32, f32)> + '_ {
        let both = self.now.iter().zip(&self.then);
        let named = FIGURES.into_iter().zip(both).filter(|c| c.0 != "Weight");
        named
            .map(|(name, (&a, &b))| (name, a, b))
            .filter(|c| (c.1 - c.2).abs() > 0.01)
    }
    /// Only better or only worse. Mixed changes are for the player to judge.
    pub fn better(&self) -> Option<bool> {
        let (mut up, mut down) = (false, false);
        for (name, now, then) in self.changes() {
            match figures::equipment::improves(name, now, then) {
                Some(true) => up = true,
                Some(false) => down = true,
                None => {}
            }
        }
        (up != down).then_some(up)
    }
}

impl Fitting {
    pub fn new(c: &Campaign, who: Person) -> Option<Self> {
        let k = c.party.index(who)?;
        Some(Self {
            who,
            sheet: c.sheet(k),
            bag: c.bag_of(who)?.clone(),
        })
    }
    pub fn bag(&self) -> &Bag {
        &self.bag
    }
    /// What this person has on at the place of a thing.
    pub fn worn(&self, s: Slot) -> Option<(Item, Option<Piece>)> {
        let i = self.bag.get(s)?;
        let own = self.bag.pieces.0.iter().find(|p| p.item == i && p.worn);
        Some((i, own.copied()))
    }
    /// The figures of the weapon of this place, so that a bow is compared with
    /// the bow and not with the sword in the hand.
    pub fn now(&self, g: &Gate, s: Slot) -> Figures {
        self.with(g, self.bag.clone(), s)
    }
    /// The figures of the weapon of this place with everything in another bag.
    pub fn with_bag(&self, g: &Gate, b: &Bag, s: Slot) -> Tried {
        Tried {
            now: self.now(g, s),
            then: self.with(g, b.clone(), s),
        }
    }
    fn with(&self, g: &Gate, mut b: Bag, s: Slot) -> Figures {
        ready_for(&mut b, s);
        figures(g.tried_on(self.who, &self.sheet, &b), &b)
    }
    /// `mine` means that it is in the bag of this person already.
    pub fn try_on(&self, g: &Gate, cell: &Cell, mine: bool) -> Option<Tried> {
        let s = cell.item.slot()?;
        let mut trial = self.bag.clone();
        if !mine {
            trial.count(cell.item).checked_add(1)?;
            trial.add(cell.item, 1);
            let own = cell.piece.map(|p| Piece { worn: false, ..p });
            trial.pieces.0.extend(own);
        }
        // Goods of a merchant are named by kind, but arrive as a rolled copy.
        let pick = cell.piece.map_or(cell.pick, |p| Pick::Exact(p.mark));
        put_on(&mut trial, pick, s).ok()?;
        Some(Tried {
            now: self.now(g, s),
            then: self.with(g, trial, s),
        })
    }
    /// The same with one jewel more in a piece this person owns.
    pub fn with_gem(&self, g: &Gate, mark: u64, gem: Item) -> Option<Tried> {
        let p = *self.bag.pieces.0.iter().find(|p| p.mark == mark)?;
        let s = p.item.slot()?;
        if jewels::refuses(&p, gem).is_some() {
            return None;
        }
        let mut trial = self.bag.clone();
        if trial.count(gem) == 0 {
            trial.add(gem, 1);
        }
        trial.socket(mark, gem).then_some(())?;
        Some(Tried {
            now: self.now(g, s),
            then: self.with(g, trial, s),
        })
    }
}

impl Gate {
    /// Somebody with another bag, as the fight that runs or comes sees them.
    fn tried_on(&self, p: Person, sheet: &Campaign, b: &Bag) -> Fighter {
        let i = self.campaign.party.index(p);
        match i.filter(|&i| i < self.units.len()) {
            Some(i) => self.profile_in(i, self.clothed(i, sheet, b), Some(b)),
            None => Gate::fighter_with_gear(sheet, b, 0),
        }
    }
}
