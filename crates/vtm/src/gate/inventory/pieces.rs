//! A stack still owns quantities. Only rolled copies carry an individual record.
//! A record belongs to exactly one physical copy, including when that copy is
//! stored or dropped. Old unrolled copies do not silently acquire a curse.
use super::affix::{Curse, Line};
use super::forge::Quality;
use super::{Bag, Item, Slot};
use serde::{Deserialize, Deserializer, Serialize, de::Error};

pub(super) fn slots<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<[Option<Item>; Slot::ALL.len()], D::Error> {
    let mut gear = Vec::<Option<Item>>::deserialize(d)?;
    if gear.len() == 8 {
        gear.push(None);
    }
    gear.try_into()
        .map_err(|_| D::Error::custom("Unknown equipment layout"))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(in crate::gate) enum District {
    Mines,
    Prague,
    Vienna,
    Castle,
    London,
    NewYork,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(in crate::gate) struct Piece {
    pub item: Item,
    pub district: District,
    /// Generated from the campaign's loot stream and the original source.
    pub mark: u64,
    pub quality: Quality,
    pub stats: [Option<Line>; 5],
    pub curse: Option<Curse>,
    pub slots: u8,
    pub stones: [Option<Item>; 4],
    pub worn: bool,
    /// Which tables its rules are read from. Everything found before there
    /// was a second one is 0 and keeps the rules it was found with.
    #[serde(default, skip_serializing_if = "first")]
    pub edition: u8,
}
/// The edition of everything found from now on.
pub(in crate::gate) const EDITION: u8 = 2;
fn first(edition: &u8) -> bool {
    *edition == 0
}
impl Item {
    pub(in crate::gate) fn capacity(self) -> u8 {
        use Item::*;
        match self.slot() {
            Some(Slot::Body) => 4,
            Some(Slot::Head) => 1,
            Some(Slot::Feet | Slot::Hands | Slot::Off) => 2,
            Some(Slot::Main | Slot::Ranged) => match self {
                Halberd | Hammer | Claymore | Axe | Scythe | EvilAxe | BerserkerHammer => 3,
                Dagger | Pistol | HeavyPistol | Magnum | Revolver | Compact | SisterBlades => 1,
                _ => 2,
            },
            _ => 0,
        }
    }
    pub(in crate::gate) fn is_stone(self) -> bool {
        self.cut().is_some()
    }
}
impl Piece {
    #[cfg(test)]
    pub(in crate::gate) fn example(item: Item, mark: u64, stone: Item) -> Self {
        Self {
            item,
            district: District::Mines,
            mark,
            slots: 1,
            stones: [Some(stone), None, None, None],
            ..Self::roll(item, District::Mines, mark)
        }
    }
    fn valid(self) -> bool {
        self.mark != 0
            && self.edition <= EDITION
            && self.item.slot().is_some()
            && self.valid_stats()
            && self.slots <= self.item.capacity()
            && self.stones.iter().enumerate().all(|(j, stone)| {
                stone.is_none_or(|s| {
                    j < usize::from(self.slots)
                        && s.cut().is_some_and(|c| c.fits(self.item))
                        && !self.stones[..j].contains(stone)
                })
            })
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub(in crate::gate) struct Stock(pub Vec<Piece>);
impl Stock {
    pub(in crate::gate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(in crate::gate) fn valid(
        &self,
        count: impl Fn(Item) -> u16,
        worn: impl Fn(Item) -> bool,
    ) -> bool {
        if self.is_empty() {
            return true;
        }
        let mut totals = [0_u16; Item::ALL.len()];
        let mut on = [false; Item::ALL.len()];
        let mut seen = std::collections::BTreeSet::new();
        for p in &self.0 {
            let k = p.item as usize;
            if !p.valid()
                || !seen.insert(p.mark)
                || totals[k] >= count(p.item)
                || p.worn && (!worn(p.item) || on[k])
            {
                return false;
            }
            totals[k] += 1;
            on[k] |= p.worn;
        }
        // If a worn item has no roll, at least one ordinary copy must exist.
        Item::ALL.iter().copied().all(|i| {
            let k = i as usize;
            !worn(i) || on[k] || totals[k] < count(i)
        })
    }
    pub(in crate::gate) fn copy_from(&mut self, src: &Self, i: Item, n: u16) {
        self.0.extend(
            src.0
                .iter()
                .filter(|p| p.item == i)
                .take(usize::from(n))
                .map(|&p| Piece { worn: false, ..p }),
        );
    }
    pub(in crate::gate) fn transfer(&mut self, dst: &mut Self, i: Item, mut n: u16) {
        self.0.retain(|p| {
            if p.item != i || n == 0 {
                return true;
            }
            n -= 1;
            dst.0.push(Piece { worn: false, ..*p });
            false
        });
    }
}
impl Bag {
    fn copies(&self, i: Item) -> impl Iterator<Item = &Piece> {
        self.pieces.0.iter().filter(move |p| p.item == i)
    }
    /// An ordinary copy is one more than there are records.
    fn ordinary(&self, i: Item) -> bool {
        self.copies(i).count() < usize::from(self.count(i))
    }
    /// The copy the inventory shows, compares and puts on: the worn one, else
    /// the one worn last, else the first rolled one. `None` is an ordinary copy.
    /// Sales and transfers, in contrast, take an ordinary spare first.
    pub(in crate::gate) fn displayed(&self, i: Item) -> Option<Piece> {
        i.slot()?;
        if self.worn(i) {
            return self.copies(i).find(|p| p.worn).copied();
        }
        let last = self.last_worn.iter().find(|l| l.0 == i).map(|l| l.1);
        if last == Some(0) && self.ordinary(i) {
            return None;
        }
        self.copies(i)
            .find(|p| Some(p.mark) == last)
            .or_else(|| self.copies(i).next())
            .copied()
    }
    /// Every copy of a piece of gear by its mark, the shown one first and `0`
    /// for an ordinary one. Gear never stacks: each copy has its own cell.
    /// Empty for things that are not worn.
    pub(in crate::gate) fn cells(&self, i: Item) -> Vec<u64> {
        if i.slot().is_none() || self.count(i) == 0 {
            return vec![];
        }
        let shown = self.displayed(i).map_or(0, |p| p.mark);
        let plain = usize::from(self.count(i)).saturating_sub(self.copies(i).count());
        let mut marks = vec![shown];
        marks.extend(self.copies(i).map(|p| p.mark).filter(|&m| m != shown));
        marks.extend(std::iter::repeat_n(
            0,
            plain.saturating_sub(usize::from(shown == 0)),
        ));
        marks
    }
    /// An ordinary copy lies in the pack while a rolled one is shown.
    pub(in crate::gate) fn ordinary_beside(&self, i: Item) -> bool {
        self.displayed(i).is_some() && self.ordinary(i)
    }
    /// Put on one exact copy: a rolled one by its mark, the ordinary one with 0.
    pub(in crate::gate) fn put_on(&mut self, i: Item, mark: u64) -> bool {
        let Some(s) = i.slot() else { return false };
        let carried = if mark == 0 {
            self.ordinary(i)
        } else {
            self.copies(i).any(|p| p.mark == mark)
        };
        if !carried {
            return false;
        }
        if i.two_hands() {
            self.clear_slot(Slot::Off);
        }
        if s == Slot::Off && self.get(Slot::Main).is_some_and(Item::two_hands) {
            self.clear_slot(Slot::Main);
        }
        self.clear_slot(s);
        self.gear[s as usize] = Some(i);
        for p in self.pieces.0.iter_mut().filter(|p| p.item == i) {
            p.worn = p.mark == mark;
        }
        self.draw(s);
        true
    }

    /// The rolled dagger in the off hand. `None` with an ordinary one there.
    pub(super) fn off_hand(&self) -> Option<Piece> {
        if self.dual {
            self.displayed(Item::Dagger)
        } else {
            None
        }
    }
    /// Take the shown dagger in the off hand, or put it away. It is not worn,
    /// so the remembered copy says which one is held. Without that, a dagger
    /// found later could turn up in the hand.
    pub(in crate::gate) fn hold_dagger(&mut self, on: bool) {
        let mark = self.displayed(Item::Dagger).map_or(0, |p| p.mark);
        self.last_worn.retain(|l| l.0 != Item::Dagger);
        if on || self.copies(Item::Dagger).next().is_some() {
            self.last_worn.push((Item::Dagger, mark));
        }
        self.dual = on;
    }
    /// The same for one exact copy: a rolled one by its mark, the ordinary
    /// one with 0.
    pub(in crate::gate) fn hold_copy(&mut self, mark: u64) {
        self.last_worn.retain(|l| l.0 != Item::Dagger);
        self.last_worn.push((Item::Dagger, mark));
        self.hold_dagger(true);
    }

    /// Saves from before the remembered copies hold a dagger without saying
    /// which. It is the one that is shown now.
    pub(in crate::gate) fn recall_dagger(&mut self) {
        if self.dual && !self.last_worn.iter().any(|l| l.0 == Item::Dagger) {
            self.hold_dagger(true);
        }
    }

    /// Rolled copies that are neither worn nor held in the off hand.
    fn loose(&self, i: Item) -> impl Iterator<Item = &Piece> {
        self.copies(i).filter(move |p| !p.in_use(self))
    }
    pub(in crate::gate) fn next_spare(&self, i: Item) -> Option<Piece> {
        i.slot()?;
        if self.loose(i).count() < usize::from(self.spare(i)) {
            return None;
        }
        self.loose(i).next().copied()
    }
    fn pull(&mut self, mark: u64) -> Option<Piece> {
        let k = self.pieces.0.iter().position(|p| p.mark == mark)?;
        Some(Piece {
            worn: false,
            ..self.pieces.0.remove(k)
        })
    }
    /// Remember what comes off, so that the same copy goes back on. Taking off
    /// an ordinary copy is only a choice while there is a rolled one beside it.
    /// Otherwise a better copy found later would stay hidden.
    pub(in crate::gate) fn clear_slot(&mut self, s: Slot) {
        let Some(i) = self.get(s) else { return };
        if self.copies(i).next().is_some() {
            let mark = self.displayed(i).map_or(0, |p| p.mark);
            match self.last_worn.iter_mut().find(|l| l.0 == i) {
                Some(l) => l.1 = mark,
                None => self.last_worn.push((i, mark)),
            }
        }
        self.gear[s as usize] = None;
        for p in self.pieces.0.iter_mut().filter(|p| p.item == i) {
            p.worn = false;
        }
    }
    /// Move the selected rolled copy, even if an ordinary spare also exists.
    pub(in crate::gate) fn send_piece(
        &mut self,
        mark: u64,
        dst: &mut Stock,
    ) -> Result<(), &'static str> {
        let p = self.by_mark(mark).ok_or("Select an item.")?;
        if !p.worn && p.in_use(self) {
            return Err("Put away the off-hand dagger first.");
        }
        if p.worn || !self.subtract(p.item) {
            return Err("Unequip it first.");
        }
        dst.0.extend(self.pull(mark));
        Ok(())
    }
    /// Spares are removed first, ordinary before rolled. If every spare has
    /// a record, move that exact record together with the item and its stones.
    pub(in crate::gate) fn move_one(&mut self, i: Item, dst: &mut Stock) -> bool {
        if self.spare(i) == 0 {
            return false;
        }
        if let Some(p) = self.next_spare(i) {
            dst.0.extend(self.pull(p.mark));
        }
        self.subtract(i)
    }
    pub(in crate::gate) fn move_worn(&mut self, s: Slot, dst: &mut Stock) {
        let Some(i) = self.get(s) else { return };
        let worn = self.displayed(i);
        self.clear_slot(s);
        if let Some(p) = worn {
            dst.0.extend(self.pull(p.mark));
        }
        if matches!(s, Slot::Main) && self.dual {
            self.hold_dagger(false);
        }
        if matches!(s, Slot::Ranged) {
            self.ranged = false;
        }
        self.subtract(i);
    }
    fn return_stones(&mut self, lost: Stock) {
        for p in lost.0 {
            for gem in p.stones.into_iter().flatten() {
                self.add(gem, 1);
            }
        }
    }
    pub(in crate::gate) fn shatter(&mut self, s: Slot) {
        let mut lost = Stock::default();
        self.move_worn(s, &mut lost);
        self.return_stones(lost);
    }
    /// Consumption and sale are destructive to the base only.
    pub fn take(&mut self, i: Item) -> bool {
        let mut sold = Stock::default();
        if !self.move_one(i, &mut sold) {
            return false;
        }
        self.return_stones(sold);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::*;
    use Item::*;

    #[test]
    fn armoury_a_fitted_coat_breaks_before_its_spare_and_returns_its_stone() {
        let mut b = Bag::empty();
        b.add(Mail, 2);
        b.pieces.0.extend([
            Piece::example(Mail, 41, Thorn),
            Piece::example(Mail, 42, Rain),
        ]);
        assert!(b.equip(Mail));
        let mut b: Bag = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert!(b.valid());
        b.break_armor();
        assert_eq!((b.count(Mail), b.count(Thorn), b.count(Rain)), (1, 1, 0));
        assert_eq!(b.pieces.0, [Piece::example(Mail, 42, Rain)]);
        assert!(b.valid());
        assert!(b.take(Mail));
        assert_eq!(b.count(Rain), 1);
        assert!(b.valid() && b.pieces.is_empty());
    }

    #[test]
    fn fitted_pieces_survive_the_long_sleep_and_wilhems_return() {
        use crate::gate::{Person, prague::Room::Place, turns::story};
        let mut c = story(|c| c.journey.room == Place(74));
        c.journey.story.castle.fallen = true;
        c.bag.add(Blessed, 1);
        c.bag.pieces.0.push(Piece::example(Blessed, 22, Quill));
        c.stash[Boots as usize] += 1;
        c.stored.0.push(Piece::example(Boots, 23, Thorn));
        let next = c.to_london().unwrap();
        assert!(next.stored.is_empty());
        assert_eq!(next.bag.order, [Knot]);
        assert_eq!(next.bag.pieces.0.len(), 1);
        assert_eq!(next.bag.displayed(Knot), c.bag.displayed(Knot));
        let sealed = next.journey.story.legacy.unwrap();
        assert_eq!(sealed.pack.pieces, c.bag.pieces);
        assert_eq!(sealed.stored, c.stored);
        let mut c = story(|c| c.journey.room == Place(105));
        let old = c
            .journey
            .story
            .legacy
            .as_mut()
            .unwrap()
            .companions
            .iter_mut()
            .find(|m| m.person == Person::Wilhem)
            .unwrap();
        old.bag.add(Halberd, 1);
        old.bag.pieces.0.push(Piece::example(Halberd, 77, Rain));
        let pink = c
            .party
            .others
            .iter_mut()
            .find(|m| m.person == Person::Pink)
            .unwrap();
        pink.bag.add(Pistol, 1);
        pink.bag.pieces.0.push(Piece::example(Pistol, 88, Matins));
        c.journey.story.warehouse.answer = 1;
        let next = c.reunite().unwrap();
        assert!(next.stored.0.iter().any(|p| p.mark == 77));
        let sheet = next.sheet(next.party.index(Person::Wilhem).unwrap());
        assert!(sheet.bag.pieces.0.iter().any(|p| p.mark == 88));
        assert!(next.valid());
    }

    #[test]
    fn armoury_legacy_66_items_and_eight_slots_keep_every_index() {
        let c = Campaign::default();
        let mut old = serde_json::to_value(&c).unwrap();
        old["bag"]["gear"].as_array_mut().unwrap().truncate(8);
        old["bag"]["counts"].as_array_mut().unwrap().truncate(66);
        old["stash"].as_array_mut().unwrap().truncate(66);
        assert_eq!(Bracelet as usize, 65);
        assert_eq!(
            Campaign::decode(&serde_json::to_vec(&old).unwrap()).unwrap(),
            c
        );
        old["bag"]["gear"].as_array_mut().unwrap().truncate(7);
        assert!(Campaign::decode(&serde_json::to_vec(&old).unwrap()).is_err());
    }
    #[test]
    fn armoury_copy_has_to_exist_and_stones_have_to_fit() {
        let mut c = Campaign::default();
        let p = Piece::example(Boots, 1, Rain);
        c.bag.pieces.0.push(p);
        assert!(!c.valid());
        c.bag.add(Boots, 1);
        assert!(c.bag.equip(Boots));
        assert!(c.valid());
        c.bag.pieces.0[0].slots = 3;
        assert!(!c.valid());
        c.bag.pieces.0[0].slots = 2;
        c.bag.pieces.0[0].stones[1] = Some(Rain);
        assert!(!c.valid());
        c.bag.pieces.0[0].stones[1] = Some(Sword);
        assert!(!c.valid());
        c.bag.pieces.0[0].stones[1] = Some(Cinder);
        assert!(c.valid());
        assert!(c.bag.equip(Boots));
        assert!(c.bag.move_one(Boots, &mut c.stored));
        assert!(!c.valid());
        c.stash[Boots as usize] = 1;
        assert!(c.valid());
        let next = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(next, c);
    }

    #[test]
    fn armoury_choosing_another_copy_of_a_weapon_also_draws_it() {
        let mut b = Bag::empty();
        for i in [Sword, Bow] {
            b.add(i, 2);
        }
        b.pieces.0.extend([
            Piece::example(Sword, 41, Quill),
            Piece::example(Sword, 42, Rain),
            Piece::example(Bow, 43, Quill),
            Piece::example(Bow, 44, Rain),
        ]);
        assert!(b.equip(Sword) && b.equip(Bow));
        assert!(b.ranged);
        assert!(b.wear_piece(42));
        assert!(!b.ranged && b.by_mark(42).unwrap().active(&b, false));
        b.sheathed = true;
        assert!(b.wear_piece(44));
        assert!(b.ranged && b.by_mark(44).unwrap().active(&b, false));
        assert!(b.valid());
    }

    /// Two rolled swords. The second one was worn last and is off again.
    fn swords() -> Bag {
        let mut b = Bag::empty();
        b.add(Sword, 2);
        b.pieces.0.extend([
            Piece::example(Sword, 41, Quill),
            Piece::example(Sword, 42, Rain),
        ]);
        assert!(b.wear_piece(42) && b.equip(Sword));
        assert!(!b.worn(Sword));
        b
    }
    fn reload(b: &Bag) -> Bag {
        let b: Bag = serde_json::from_slice(&serde_json::to_vec(b).unwrap()).unwrap();
        assert!(b.valid());
        b
    }

    #[test]
    fn armoury_putting_a_weapon_back_on_keeps_the_chosen_copy() {
        let mut b = swords();
        assert_eq!(b.displayed(Sword).unwrap().mark, 42);
        assert!(b.equip(Sword));
        assert!(b.by_mark(42).unwrap().worn);
        // Another weapon in between or a saved game makes no difference.
        b.add(Spear, 1);
        assert!(b.equip(Spear));
        let mut b = reload(&b);
        assert!(b.equip(Sword));
        assert!(b.by_mark(42).unwrap().worn && b.valid());
    }

    #[test]
    fn armoury_putting_an_ordinary_copy_back_on_does_not_pick_a_rolled_spare() {
        let mut b = Bag::empty();
        b.add(Sword, 1);
        assert!(b.equip(Sword));
        b.add(Sword, 1);
        b.pieces.0.push(Piece::example(Sword, 43, Rain));
        assert!(b.equip(Sword)); // off
        assert_eq!(b.displayed(Sword), None);
        assert!(b.equip(Sword)); // on again
        assert!(b.worn(Sword) && b.pieces.0.iter().all(|p| !p.worn));
        assert!(b.wear_piece(43));
        assert!(b.by_mark(43).unwrap().worn);
    }

    #[test]
    fn armoury_a_copy_that_left_the_bag_is_not_put_on_again() {
        let mut b = swords();
        let mut away = Stock::default();
        b.send_piece(42, &mut away).unwrap();
        let mut b = reload(&b);
        assert_eq!(b.displayed(Sword).unwrap().mark, 41);
        assert!(b.equip(Sword));
        assert!(b.by_mark(41).unwrap().worn);
    }

    #[test]
    fn armoury_a_lost_weapon_that_comes_back_is_still_the_chosen_one() {
        let mut b = swords();
        b.add(Sword, 1);
        assert!(b.equip(Sword));
        let mut away = Stock::default();
        b.move_worn(Slot::Main, &mut away);
        assert_eq!(b.displayed(Sword).unwrap().mark, 41);
        b.add(Sword, 1);
        away.transfer(&mut b.pieces, Sword, 1);
        assert!(b.equip(Sword));
        assert!(b.by_mark(42).unwrap().worn && b.valid());
    }

    #[test]
    fn armoury_a_save_without_the_last_worn_copies_puts_the_first_rolled_one_on() {
        let mut old = serde_json::to_value(swords()).unwrap();
        old.as_object_mut().unwrap().remove("last_worn");
        let mut b: Bag = serde_json::from_value(old).unwrap();
        assert!(b.valid());
        assert!(b.equip(Sword));
        assert!(b.by_mark(41).unwrap().worn);
    }

    fn game() -> (Gate, Handle) {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        (g, Handle(crate::live::Live::new(Default::default())))
    }

    #[test]
    fn armoury_the_dagger_in_the_off_hand_is_not_a_spare() {
        let mut b = Bag::empty();
        b.add(Sword, 1);
        b.add(Dagger, 3);
        b.pieces.0.extend([
            Piece::example(Dagger, 11, Quill),
            Piece::example(Dagger, 12, Thorn),
        ]);
        assert!(b.equip(Sword));
        b.dual = true;
        let mut away = Stock::default();
        assert_eq!(
            b.send_piece(11, &mut away),
            Err("Put away the off-hand dagger first.")
        );
        // The ordinary one goes first, then the other rolled one.
        assert_eq!(b.next_spare(Dagger), None);
        assert!(b.move_one(Dagger, &mut away) && away.is_empty());
        assert_eq!(b.next_spare(Dagger).unwrap().mark, 12);
        assert!(b.move_one(Dagger, &mut away));
        assert_eq!(away.0, [Piece::example(Dagger, 12, Thorn)]);
        assert!(!b.move_one(Dagger, &mut away));
        assert!(b.valid() && b.by_mark(11).unwrap().active(&b, false));
    }

    #[test]
    fn armoury_a_dagger_found_later_leaves_the_off_hand_alone() {
        let (mut g, h) = game();
        g.phase = Phase::Explore;
        g.field_action(&h, Plan::Dual);
        let b = &mut g.campaign.bag;
        assert!(b.dual);
        b.add(Dagger, 1);
        b.pieces.0.push(Piece::example(Dagger, 11, Quill));
        *b = reload(b);
        let found = b.by_mark(11).unwrap();
        assert!(!found.active(b, false));
        assert_eq!(
            (b.displayed(Dagger), b.next_spare(Dagger)),
            (None, Some(found))
        );

        // Worn once and put back, it is the one that is taken up next.
        assert!(b.wear_piece(11) && !b.dual);
        assert!(b.equip(Sword));
        g.field_action(&h, Plan::Dual);
        let b = &g.campaign.bag;
        assert!(b.dual && b.by_mark(11).unwrap().active(b, false));
    }

    #[test]
    fn gear_never_stacks_and_each_piece_is_handled_on_its_own() {
        let (mut g, h) = game();
        g.phase = Phase::Explore;
        g.panel = Panel::Inventory;
        let b = &mut g.campaign.bag;
        b.add(Sword, 2);
        b.pieces.0.push(Piece::example(Sword, 41, Rain));
        // The ordinary sword in the hand leads. The other two have a cell each.
        assert_eq!(b.cells(Sword), [0, 41, 0]);
        assert!(b.cells(Silver).is_empty());
        assert!(b.wear_piece(41));
        assert_eq!(b.cells(Sword), [41, 0, 0]);

        g.act(&h, Action::DropCopy(Sword, 0));
        let b = &g.campaign.bag;
        assert_eq!((b.cells(Sword), b.count(Sword)), (vec![41, 0], 2));
        g.act(&h, Action::Copy(Sword, 0));
        assert_eq!(g.campaign.bag.cells(Sword), [0, 41]);
        assert!(g.campaign.bag.valid());
    }

    #[test]
    fn armoury_an_ordinary_copy_goes_on_beside_a_rolled_one_like_any_other_gear() {
        let (mut g, h) = game();
        g.phase = Phase::Player;
        g.panel = Panel::Inventory;
        let b = &mut g.campaign.bag;
        assert!(b.worn(Sword) && !b.ordinary_beside(Sword));
        b.add(Sword, 1);
        b.pieces.0.push(Piece::example(Sword, 41, Rain));
        // The plain one is in the hand already, so there is nothing to offer.
        assert!(!b.ordinary_beside(Sword));
        assert!(b.wear_piece(41) && b.ordinary_beside(Sword));
        assert!(g.compare_copy(Sword, None).starts_with("If equipped"));

        g.hud.details = Some(Sword);
        g.act(&h, Action::Ordinary(Sword));
        let b = &g.campaign.bag;
        assert!(b.worn(Sword) && !b.by_mark(41).unwrap().worn);
        assert!(!b.ordinary_beside(Sword) && b.valid());
        assert_eq!(g.note, format!("Equipped {}", Sword.name()));
        assert!(g.hero().acted && g.hud.details.is_none());
        assert!(g.compare_copy(Sword, None).starts_with("If removed"));

        // It costs the action of the turn, so it cannot be done a second time.
        assert!(g.campaign.bag.wear_piece(41));
        g.act(&h, Action::Ordinary(Sword));
        assert!(g.campaign.bag.by_mark(41).unwrap().worn);
        assert_eq!(g.note, "Wait for a free action.");
    }
}
