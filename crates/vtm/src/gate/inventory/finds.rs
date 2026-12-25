//! Version one of the find table. These indices and deck order are part of
//! the save format. A seed of zero preserves pre-expansion expeditions.
use super::{Item, Item::*};

const SITES: [(u8, usize); 12] = [
    (1, 126),
    (1, 187),
    (1, 160),
    (1, 117),
    (2, 134),
    (2, 147),
    (2, 149),
    (2, 135),
    (2, 146),
    (2, 207),
    (2, 208),
    (3, 35),
];
// Rows are hands, neck and ring. Columns are related builds, so the first
// eight caches cover the full range of styles. The second pass repeats a
// style in another slot, never the same accessory.
const DECK: [[Item; 8]; 3] = [
    [Hewer, Kestrel, Warden, FineCut, Gallows, Swift, Relay, Bell],
    [Vow, Hunter, IronCollar, Maker, Fang, Mercy, Ash, Censer],
    [Boar, Yew, Sentinel, Star, Wrestler, Wind, Twins, Raven],
];

fn shuffle<T>(deck: &mut [T], state: &mut u64) {
    for k in (1..deck.len()).rev() {
        // SplitMix64. Fixed integer operations keep saves portable. This
        // stream never calls the initiative, attack or damage roller.
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut n = *state;
        n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        n ^= n >> 31;
        deck.swap(k, (n % (k as u64 + 1)) as usize);
    }
}

pub(super) fn find(seed: u64, floor: u8, key: usize) -> Option<Item> {
    if seed == 0 {
        return None;
    }
    let i = SITES.iter().position(|&s| s == (floor, key))?;
    Some(draw(seed, i))
}

/// Everything the twelve sites hide in this campaign.
pub(in crate::gate) fn placed(seed: u64) -> impl Iterator<Item = Item> {
    SITES
        .into_iter()
        .filter_map(move |(floor, key)| find(seed, floor, key))
}

/// Shops which sell one card of the deal. The order picks the card, append only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Stall {
    Smith,
    Unorna,
    Orvus,
}
// The stalls follow the twelve mine sites in the same 24-card deal.
// No access to combat RNG, no repeat for the whole length of the deck.
pub(in crate::gate) fn merchant(seed: u64, stall: Stall) -> Item {
    draw(seed, SITES.len() + stall as usize)
}
pub(in crate::gate) fn draw(mut seed: u64, i: usize) -> Item {
    let mut slots = [0, 1, 2];
    let mut themes = [0, 1, 2, 3, 4, 5, 6, 7];
    shuffle(&mut slots, &mut seed);
    shuffle(&mut themes, &mut seed);
    DECK[slots[i % slots.len()]][themes[i % themes.len()]]
}

/// How many cards the mines and the three stalls deal. This is part of the save
/// format too, so another stall must not change it.
const EARLIER: usize = SITES.len() + 3;
/// The find of a later chest by its place in the story. The first nine places
/// deal the cards that no mine and no stall has in this campaign, the next
/// fifteen the others in an order of their own. Then the deal starts again.
pub(in crate::gate) fn later(seed: u64, place: usize) -> Item {
    let mut deck: [Item; 24] = std::array::from_fn(|i| draw(seed, (EARLIER + i) % 24));
    shuffle(&mut deck[24 - EARLIER..], &mut !seed);
    deck[place % deck.len()]
}

pub(crate) fn new_seed(current: u64, entropy: u64) -> u64 {
    let first = |seed| find(seed, SITES[0].0, SITES[0].1);
    let mut seed = entropy.wrapping_add(current.rotate_left(21)).max(1);
    // New game from the pause menu should offer a different first find
    // even if the player immediately restarts without making any rolls.
    while first(seed) == first(current) {
        seed = seed.wrapping_add(1).max(1);
    }
    seed
}

#[cfg(test)]
mod tests {
    use super::super::{Bag, Slot, contents};
    use super::*;
    use crate::gate::Campaign;
    use std::collections::HashSet;
    use vtm_game::rpg::dark_ages::{Attack, Defense, Delivery, Location, RAT, Technique, strike};

    #[test]
    fn twelve_distinct_finds_without_rerolls_or_changes_to_guarantees() {
        let deck = DECK.into_iter().flatten().collect::<HashSet<_>>();
        assert_eq!(deck.len(), 24);
        assert!(
            Item::ALL
                .iter()
                .all(|i| i.trade().is_some() == deck.contains(i))
        );
        // The campaign adds equipment after the original deck. Keep the mine indices stable.
        assert_eq!(Raven as usize + 1 - deck.len() + SITES.len(), 34);
        let mut seen = HashSet::new();
        let mut opening = HashSet::new();
        let mut layouts = HashSet::new();
        for seed in 1..=512 {
            let picks = SITES.map(|(floor, key)| find(seed, floor, key).unwrap());
            seen.extend(picks);
            opening.insert(picks[0]);
            layouts.insert(picks);
            assert_eq!(HashSet::from(picks).len(), 12);
            for slot in [Slot::Hands, Slot::Neck, Slot::Ring] {
                assert_eq!(picks.iter().filter(|i| i.slot() == Some(slot)).count(), 4);
                assert!(picks[..3].iter().any(|i| i.slot() == Some(slot)));
            }
            assert_ne!(picks[0], find(new_seed(seed, 1), 1, 126).unwrap());
            for ((f, k), expected) in SITES.into_iter().zip(picks) {
                let name = match (f, k) {
                    (1, 117) => "container_fancychest",
                    (2, 135) => "container_smallchest",
                    (3, 35) => "fleshchest_md",
                    _ => "container_barrel1",
                };
                let original = contents(f, k, name, 0);
                let mut loot = contents(f, k, name, seed);
                assert!(loot.len() <= 5);
                assert_eq!(loot.pop(), Some((expected, 1)));
                assert_eq!(loot, original);
            }
        }
        assert_eq!(seen, deck);
        assert_eq!(opening, deck);
        assert!(layouts.len() > 500);
        assert_eq!(find(1234, 1, 126), Some(Boar));
        assert_eq!(find(1234, 3, 35), Some(Ash));
        assert_eq!(find(1234, 1, 100), None);
        println!(
            "{} layouts and {} distinct first finds for 512 seeds.",
            layouts.len(),
            opening.len()
        );
    }

    #[test]
    fn later_chests_deal_every_find_once_before_one_comes_again() {
        let mut orders = HashSet::new();
        for seed in 0..=512 {
            let deal: [Item; 24] = std::array::from_fn(|i| later(seed, i));
            assert_eq!(HashSet::from(deal).len(), 24, "campaign {seed}");
            // First the nine that no mine and no stall has.
            let stalls = [Stall::Smith, Stall::Unorna, Stall::Orvus].map(|s| merchant(seed, s));
            let mut earlier: HashSet<_> = (0..SITES.len()).map(|i| draw(seed, i)).collect();
            assert!(placed(seed).all(|i| earlier.contains(&i)));
            earlier.extend(stalls);
            assert_eq!(earlier, HashSet::from_iter(deal[9..].iter().copied()));
            for slot in [Slot::Hands, Slot::Neck, Slot::Ring] {
                let n = deal[..9].iter().filter(|i| i.slot() == Some(slot));
                assert_eq!(n.count(), 3);
            }
            assert!((24..216).all(|i| later(seed, i) == deal[i % 24]));
            orders.insert(deal);
        }
        assert_eq!(orders.len(), 513);
        // The order is part of the save format.
        let order = [
            Sentinel, Hewer, Hunter, Wind, Relay, Fang, Star, Bell, IronCollar, Censer, Gallows,
            Raven, FineCut, Boar, Swift, Yew, Kestrel, Maker, Warden, Mercy, Twins, Wrestler, Ash,
            Vow,
        ];
        assert_eq!(std::array::from_fn(|i| later(1234, i)), order);
    }

    #[test]
    fn expanded_pack_stash_and_partial_containers_keep_old_indices_and_seed() {
        let mut c = Campaign::default().with_finds(u64::MAX);
        let first = find(c.loot_seed, 1, 126).unwrap();
        c.bag.add(first, 1);
        c.bag.equip(first);
        c.level_mut().taken.push((126, first));
        // The last of the old indices, and one of the finds of this seed.
        assert!(placed(c.loot_seed).any(|i| i == Raven));
        c.stash[Raven as usize] = 1;
        c.stash[Gold as usize] = 2;
        c.bag.add(Gold, 3);
        assert!(c.valid());
        let json = serde_json::to_value(&c).unwrap();
        let mut restored: Campaign = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(restored, c);
        restored.floor = 2;
        assert_eq!(restored.finds(), 2);
        restored.floor = 1;
        let mut left = contents(1, 126, "container_barrel1", restored.loot_seed);
        left.retain(|(i, _)| !restored.level().taken.contains(&(126, *i)));
        assert_eq!(left, contents(1, 126, "container_barrel1", 0));
        for len in [46, 48, 175] {
            let mut older = json.clone();
            older["bag"]["counts"].as_array_mut().unwrap().truncate(len);
            older["stash"].as_array_mut().unwrap().truncate(len);
            assert_eq!(serde_json::from_value::<Campaign>(older).unwrap(), c);
        }
        for len in [47, 174, 176] {
            let mut wrong = json.clone();
            wrong["bag"]["counts"].as_array_mut().unwrap().truncate(len);
            assert!(serde_json::from_value::<Campaign>(wrong).is_err());
        }
        let mut legacy = Campaign::default();
        legacy.bag.add(Gold, 3);
        legacy.stash[Gold as usize] = 2;
        let mut old = serde_json::to_value(&legacy).unwrap();
        old.as_object_mut().unwrap().remove("loot_seed");
        old["bag"]["counts"].as_array_mut().unwrap().truncate(22);
        old["stash"].as_array_mut().unwrap().truncate(22);
        assert_eq!(serde_json::from_value::<Campaign>(old).unwrap(), legacy);
        old = serde_json::to_value(&legacy).unwrap();
        old.as_object_mut().unwrap().remove("stash");
        let empty: Campaign = serde_json::from_value(old).unwrap();
        assert!(empty.stash.iter().all(|n| *n == 0));
    }

    #[test]
    fn each_accessory_has_a_live_advantage_and_cost_only_while_worn() {
        use Attack::*;
        let sample = [
            Strike,
            Shot,
            Head,
            Bypass,
            Water,
            Hold,
            Disarm,
            Great,
            Riposte,
            Punch,
            Attack::called(Delivery::Bow, Location::Eye, true),
            Clinch,
            Suppress,
            Tackle,
            Sweep,
        ];
        let guards = [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)];
        let profile = |bag: &Bag| bag.fighter(0, false);
        for item in DECK.into_iter().flatten() {
            let mut bag = Bag::default();
            let base = profile(&bag);
            bag.add(item, 1);
            assert!(bag.equip(item));
            let rule = item.trade().unwrap();
            let mut changes = vec![];
            for step in [0, 2] {
                let (mut f, mut old) = (profile(&bag), base);
                f.mods.step = step;
                old.mods.step = step;
                for attack in sample {
                    let before = old.attack_pool(attack);
                    let after = f.attack_pool(attack);
                    let delta = after as i8 - before as i8;
                    changes.push(delta);
                    assert_eq!(delta, f.attack_gear(attack), "{item:?} {attack:?}");
                    assert_eq!(attack.damage_pool(f, 1), attack.damage_pool(old, 1));
                }
                for d in guards {
                    let delta = f.defense_pool(d) as i8 - old.defense_pool(d) as i8;
                    changes.push(delta);
                    assert_eq!(delta, f.defense_gear(d));
                }
                assert_eq!(f.attack_pool(Crush), 0);
            }
            assert!(changes.contains(&rule.dice), "{item:?} gain");
            assert!(changes.contains(&-1), "{item:?} cost");
            assert_eq!(profile(&bag).innate_soak, 0);
            assert!(bag.equip(item));
            assert_eq!(profile(&bag).gear, [None; 3]);
        }
    }

    #[test]
    fn north_star_trades_plain_shots_for_aimed_ones() {
        let mut b = Bag::default();
        let base = b.fighter(0, false);
        for item in [Star, Hunter, Kestrel] {
            b.add(item, 1);
            b.equip(item);
        }
        let f = b.fighter(0, false);
        for (zone, adjustment) in [
            (Location::Body, 1),
            (Location::Arm, 2),
            (Location::Head, 2),
            (Location::Eye, 2),
        ] {
            let k = Attack::called(Delivery::Bow, zone, false);
            assert_eq!(f.attack_pool(k), base.attack_pool(k) + adjustment);
        }
        let mut boosted = f;
        boosted
            .mods
            .kit
            .add(vtm_game::rpg::dark_ages::Edge::Vigor, 5);
        assert_eq!(boosted.attack_gear(Attack::Shot), 1);
        assert_eq!(
            boosted.attack_gear(Attack::called(Delivery::Bow, Location::Head, false)),
            2
        );
        b.equip(Star);
        assert_eq!(b.fighter(0, false).attack_gear(Attack::Shot), 2);
    }

    #[test]
    fn previews_rolls_and_breakage_obey_the_cap_and_slots() {
        let mut b = Bag::default();
        for item in [Hewer, Vow, Boar, Helm] {
            b.add(item, 1);
            b.equip(item);
        }
        let mut f = b.fighter(0, false);
        assert_eq!(f.attack_gear(Attack::Great), 2);
        assert_eq!(f.defense_gear(Defense::Dodge(0)), -2);
        let expected = f.attack_pool(Attack::Great);
        let result = strike(&mut f, &mut RAT.clone(), Defense::None, Attack::Great, || 7);
        assert_eq!(result.attack.dice.len(), expected as usize);
        b.break_armor_at(Attack::Head);
        assert!(!b.worn(Helm));
        b.break_armor_at(Attack::Strike);
        let stripped = b.fighter(0, false);
        assert_eq!(stripped.armor, 0);
        assert_eq!(stripped.attack_pool(Attack::Great), expected + 1);
        assert_eq!(stripped.gear, f.gear);
        b.add(Ring, 1);
        b.equip(Ring);
        assert!(!b.worn(Boar));
        assert_eq!(b.fighter(0, false).attack_gear(Attack::Strike), 1);
        b.add(Relay, 1);
        b.equip(Relay);
        let mut f = b.fighter(0, false);
        assert_eq!(f.gear[0].unwrap().gain, Technique::Follow);
        assert_eq!(f.attack_gear(Attack::Shot), -1); // Votive cross
        f.mods.step = 2;
        assert_eq!(f.attack_gear(Attack::Shot), 1);
        assert_eq!(f.attack_gear(Attack::Strike), 2);
    }

    #[test]
    fn the_journal_counts_only_the_finds_hidden_in_the_mines() {
        let mut c = Campaign::default().with_finds(13);
        let mut hidden = HashSet::new();
        for (k, (floor, key)) in SITES.into_iter().enumerate() {
            let item = find(13, floor, key).unwrap();
            assert_eq!(c.finds(), k);
            hidden.insert(item);
            c.bag.add(item, 1);
        }
        assert_eq!(c.finds(), 12);
        // Merchants and chests in the city deal the other twelve kinds.
        for item in DECK.into_iter().flatten() {
            if !hidden.contains(&item) {
                c.bag.add(item, 1);
                c.stash[item as usize] = 1;
            }
        }
        assert_eq!(c.finds(), 12);
        // Without a seed the mines hide nothing.
        c.loot_seed = 0;
        assert_eq!(c.finds(), 0);
    }
}
