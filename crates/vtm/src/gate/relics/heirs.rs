//! The heirlooms. Each belongs to one companion, comes with him and grows through
//! deeds. What they share is here: who can use one, how far it has grown, and
//! the words of both steps. The rules live in the files below, and none of them
//! asks for a person itself.
use super::*;
use party::Person;

mod bracelet;
mod conrad;
mod finger;
mod hood;
mod jacket;
mod knot;
mod pelt;
#[cfg(test)]
mod tests;

pub(super) use bracelet::Bracelet;
pub(super) use conrad::Conrad;
pub(super) use finger::Finger;
pub(super) use hood::Hood;
pub(super) use jacket::Jacket;
pub(super) use knot::Knot;
pub(super) use pelt::Pelt;

/// The words and the numbers of one heirloom.
pub(in crate::gate) struct Story {
    /// How the log calls it.
    pub called: &'static str,
    /// The card from the first day on, and the one after the last deed. The
    /// second holds the rule of the first as well.
    pub steps: [Card; 2],
    /// What counts as a deed, and how many it takes.
    pub deed: &'static str,
    pub needs: u8,
    /// What the last one brings, for the log.
    pub grown: &'static str,
}

/// How far one heirloom of this campaign has come. The record belongs to the
/// campaign and not to the piece, so it outlives every loss of the piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) struct Growth {
    pub item: Item,
    #[serde(default)]
    pub deeds: u8,
    /// Its owner has brought it. It is given once in a campaign.
    #[serde(default)]
    pub given: bool,
}

/// For a save. Each heirloom at most once, and no deeds beyond the last.
pub(in crate::gate) fn valid(list: &[Growth]) -> bool {
    list.iter().enumerate().all(|(n, g)| {
        g.item.story().is_some_and(|s| g.deeds <= s.needs)
            && !list[..n].iter().any(|o| o.item == g.item)
    })
}

/// A card for one campaign: the step that works now, then the way to the next
/// one or who alone can use it.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Page {
    card: Card,
    pub deed: Option<String>,
    pub owner: Option<String>,
}
impl std::ops::Deref for Page {
    type Target = Card;
    fn deref(&self) -> &Card {
        &self.card
    }
}
impl Page {
    /// What stands below the rule: the price, the deed and the owner.
    pub(in crate::gate) fn notes(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.card.price)
            .filter(|p| !p.is_empty())
            .chain(self.deed.as_deref())
            .chain(self.owner.as_deref())
    }
}

impl Item {
    /// Who brings this heirloom and can use it. Nothing else has an owner.
    pub(in crate::gate) fn heir(self) -> Option<Person> {
        Some(match self {
            Self::Knot => Person::Christof,
            Self::Conrad => Person::Wilhem,
            Self::Finger => Person::Serena,
            Self::Pelt => Person::Erik,
            Self::Jacket => Person::Pink,
            Self::Bracelet => Person::Lily,
            Self::Hood => Person::Samuel,
            _ => return None,
        })
    }
    pub(in crate::gate) fn story(self) -> Option<&'static Story> {
        Some(match self {
            Self::Knot => &knot::STORY,
            Self::Conrad => &conrad::STORY,
            Self::Finger => &finger::STORY,
            Self::Pelt => &pelt::STORY,
            Self::Jacket => &jacket::STORY,
            Self::Bracelet => &bracelet::STORY,
            Self::Hood => &hood::STORY,
            _ => return None,
        })
    }
}

impl Campaign {
    /// This person never comes back to the party. Wilhem does.
    fn gone(&self, p: Person) -> bool {
        let story = &self.journey.story;
        match p {
            Person::Serena => story.legacy.is_some(),
            Person::Erik => story.hex.erik.is_some() || story.legacy.is_some(),
            Person::Pink => story.warehouse.exposed,
            _ => false,
        }
    }
    /// This item does something for this person. An heirloom works for its owner,
    /// and for Christof once the owner is gone for good. The Jacket then works
    /// for everybody, though in another way. This is the only place that decides.
    pub(in crate::gate) fn may_use(&self, who: Option<Person>, item: Item) -> bool {
        match item.heir() {
            None => true,
            Some(p) if !self.gone(p) => who == Some(p),
            Some(_) => item == Item::Jacket || who == Some(Person::Christof),
        }
    }
    /// Pink is gone and his Jacket gives instead of taking. It has no step and
    /// no price then.
    pub(in crate::gate) fn turned(&self, item: Item) -> bool {
        item == Item::Jacket && self.gone(Person::Pink)
    }
    /// How many deeds this heirloom has seen.
    pub(in crate::gate) fn deeds(&self, item: Item) -> u8 {
        let of = |g: &&Growth| g.item == item;
        self.heirlooms.iter().find(of).map_or(0, |g| g.deeds)
    }
    /// The second step of this heirloom is open.
    pub(in crate::gate) fn grown(&self, item: Item) -> bool {
        item.story().is_some_and(|s| self.deeds(item) >= s.needs)
    }
    /// The record of this heirloom, a new one if there is none.
    pub(in crate::gate) fn growth(&mut self, item: Item) -> &mut Growth {
        let n = self.heirlooms.iter().position(|g| g.item == item);
        let n = n.unwrap_or_else(|| {
            self.heirlooms.push(Growth {
                item,
                deeds: 0,
                given: false,
            });
            self.heirlooms.len() - 1
        });
        &mut self.heirlooms[n]
    }
    /// A retry goes back to an older state. What was learned since then stays,
    /// what was given since then lies where it lay.
    pub(in crate::gate) fn remember_deeds(&mut self, later: &Self) {
        for g in later.heirlooms.iter().filter(|g| g.deeds > 0) {
            let own = self.growth(g.item);
            own.deeds = own.deeds.max(g.deeds);
        }
    }
    /// The card of a relic as this campaign knows it: the step that works now.
    pub(in crate::gate) fn heir_card(&self, item: Item) -> Option<Page> {
        let Some(s) = item.story() else {
            return item.card().map(|card| Page {
                card,
                deed: None,
                owner: None,
            });
        };
        if self.turned(item) {
            return Some(Page {
                card: jacket::SECOND_FACE,
                deed: None,
                owner: None,
            });
        }
        let grown = self.grown(item);
        let n = self.deeds(item);
        let heir = item.heir().filter(|&p| !self.gone(p));
        Some(Page {
            card: s.steps[usize::from(grown)],
            deed: (!grown).then(|| format!("Deed: {} ({n} of {})", s.deed, s.needs)),
            owner: Some(format!(
                "Only {} can use it.",
                heir.unwrap_or(Person::Christof).name()
            )),
        })
    }
    /// Every companion who travels with the party and has not brought his
    /// heirloom yet brings it now. Called when one joins and when the party
    /// enters a room outside a fight.
    pub(in crate::gate) fn bring_heirlooms(&mut self) {
        use Item::*;
        for item in [Knot, Conrad, Finger, Pelt, Jacket, Bracelet, Hood] {
            let Some(i) = item.heir().and_then(|p| self.party.index(p)) else {
                continue;
            };
            let story = &self.journey.story;
            if item == Knot
                && !(story.city.visited || story.departure.crossed || story.legacy.is_some())
            {
                continue;
            }
            if self.heirlooms.iter().any(|g| g.item == item && g.given) {
                continue;
            }
            self.growth(item).given = true;
            // The archive remains a receipt. Bring back the original piece
            // with its fitted stones, even when the owner had lent it out.
            if self.owns_relic(item) {
                if item != Knot || self.journey.story.legacy.is_none() || self.at_hand(item) {
                    continue;
                }
                let old = self.away_pieces().find(|p| p.item == item).copied();
                if let Some(piece) = old {
                    self.bag.add(item, 1);
                    self.bag.pieces.0.push(inventory::Piece {
                        worn: false,
                        ..piece
                    });
                    continue;
                }
            }
            let piece = self.fresh_piece("heirloom", item);
            let bag = if i == 0 {
                &mut self.bag
            } else {
                &mut self.party.others[i - 1].bag
            };
            bag.add(item, 1);
            bag.pieces.0.extend(piece);
        }
    }
}

impl Gate {
    pub(in crate::gate) fn announce_heirlooms(&mut self, next: &Campaign) {
        if self.campaign.journey.story.legacy.is_none() && next.journey.story.legacy.is_some() {
            let kept: Vec<_> = self
                .campaign
                .ground
                .iter()
                .filter(|p| p.one)
                .filter_map(|p| p.pieces.0.first().map(|piece| piece.item))
                .collect();
            for item in kept {
                self.log(format!(
                    "You wake with {} from the fallen in your pack.",
                    item.name()
                ));
            }
        }
        for growth in next.heirlooms.iter().filter(|g| g.given) {
            let item = growth.item;
            if item == Item::Knot
                && self.campaign.journey.story.legacy.is_none()
                && next.journey.story.legacy.is_some()
            {
                self.log("Anezka's Knot is still around your neck.".into());
            } else if !self
                .campaign
                .heirlooms
                .iter()
                .any(|g| g.item == item && g.given)
                && let Some(p) = item.heir()
            {
                self.log(if item == Item::Knot {
                    "You find Anezka's Knot among your things.".into()
                } else {
                    format!("{} brought {}.", p.name(), item.name())
                });
            }
        }
    }
    pub(in crate::gate) fn heir_card(&self, item: Item) -> Option<Page> {
        self.campaign.heir_card(item)
    }
    pub(in crate::gate) fn gear_rule(
        &self,
        item: Item,
        piece: Option<inventory::Piece>,
    ) -> Option<String> {
        if item.heir().is_some() {
            let page = self.heir_card(item)?;
            return Some(
                std::iter::once(page.rule)
                    .chain(page.notes())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        let bargain = piece?.bargain()?;
        let card = bargain.card();
        Some(
            format!(
                "{} {}. {} {}",
                item.description(true),
                bargain.name(),
                card.rule,
                card.price
            )
            .trim()
            .to_owned(),
        )
    }
    /// The second step of this heirloom is open.
    // The rules of the heirs ask.
    #[allow(dead_code)]
    pub(in crate::gate) fn grown(&self, item: Item) -> bool {
        self.campaign.grown(item)
    }
    #[allow(dead_code)]
    pub(in crate::gate) fn deeds(&self, item: Item) -> u8 {
        self.campaign.deeds(item)
    }
    /// One more deed for this heirloom, if it works for hero `i` right now and
    /// there is still something to learn. The log tells how far it has come.
    #[allow(dead_code)]
    pub(in crate::gate) fn deed_done(&mut self, i: usize, item: Item) -> bool {
        let Some(s) = item.story() else { return false };
        let done = self.campaign.turned(item) || self.campaign.grown(item);
        if done || !self.relic(i, item) {
            return false;
        }
        let g = self.campaign.growth(item);
        g.deeds += 1;
        let n = g.deeds;
        self.log(if n < s.needs {
            format!("{}: {n} of {}.", s.called, s.needs)
        } else {
            format!("{} has grown. {}", s.called, s.grown)
        });
        true
    }
}

/// What the heirlooms remember about one fighter until the fight ends. Each has its
/// own small record in its own file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    #[serde(skip_serializing_if = "knot::Memory::empty")]
    pub knot: knot::Memory,
    #[serde(skip_serializing_if = "conrad::Memory::empty")]
    pub conrad: conrad::Memory,
    #[serde(skip_serializing_if = "finger::Memory::empty")]
    pub finger: finger::Memory,
    #[serde(skip_serializing_if = "pelt::Memory::empty")]
    pub pelt: pelt::Memory,
    #[serde(skip_serializing_if = "jacket::Memory::empty")]
    pub jacket: jacket::Memory,
    #[serde(skip_serializing_if = "bracelet::Memory::empty")]
    pub bracelet: bracelet::Memory,
    #[serde(skip_serializing_if = "hood::Memory::empty")]
    pub hood: hood::Memory,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.knot.valid(round, hero)
            && self.conrad.valid(round, hero)
            && self.finger.valid(round, hero)
            && self.pelt.valid(round, hero)
            && self.jacket.valid(round, hero)
            && self.bracelet.valid(round, hero)
            && self.hood.valid(round, hero)
    }
}
