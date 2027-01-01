//! Workmanship rolls and character-specific bonuses. A line is a fifth of
//! a die per dot over five rounds, not a whole extra die per dot.
use super::{
    Bag, District, Item, Piece, Slot,
    forge::{Quality, mix},
};
use serde::{Deserialize, Serialize};
use vtm_game::rpg::dark_ages::{Edge, Kit};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(in crate::gate) struct Line {
    pub stat: Edge,
    pub rank: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(in crate::gate) enum Curse {
    Anchor,
    Toll,
    Glass,
    Exposure,
    Dust,
}
impl Curse {
    pub(super) fn draw(mark: u64, region: District) -> Option<Self> {
        if mix(mark ^ 0xcea5) % 100 >= 4 + 2 * u64::from(region.tier()) {
            return None;
        }
        Some(
            [
                Self::Anchor,
                Self::Toll,
                Self::Glass,
                Self::Exposure,
                Self::Dust,
            ][(mix(mark ^ 0xa56) % 5) as usize],
        )
    }
    pub(in crate::gate) fn price(self) -> (&'static str, Edge, i8) {
        match self {
            Self::Anchor => ("Anchor", Edge::Stride, -2),
            Self::Toll => ("Death knell", Edge::Quick, -2),
            Self::Glass => ("Glass", Edge::Dodge, -1),
            Self::Exposure => ("Exposure", Edge::FirstGuard, -2),
            Self::Dust => ("Ash", Edge::BloodiedGuard, -1),
        }
    }
}

impl Item {
    /// Explicit eligibility. A weapon cannot roll protection, a handgun
    /// cannot roll parry, and a knife cannot roll a burst-fire bonus.
    pub(in crate::gate) fn pool(self) -> &'static [Edge] {
        use Edge::*;
        match self.slot() {
            Some(Slot::Main) => &[
                Blade, Body, Skull, Heart, Limb, Knee, Gap, Great, Counter, Disarm, Sweep, Follow,
                Quick, Opening, Quarry, Fresh, Reprisal, Maul, Vigor, Hunter, Parry, Last,
            ],
            Some(Slot::Ranged) if self == Item::Bow => &[
                Bow, Body, Skull, Heart, Limb, Knee, Gap, Called, Vigor, Ambush, Far, Opening,
                Quarry, Fresh, Reprisal, Covered, Sighted, Hunter, Follow, Quick,
            ],
            Some(Slot::Ranged) if self.gun().is_some_and(|g| g.profile().automatic) => &[
                Gun, Single, Burst, Body, Skull, Heart, Limb, Knee, Gap, Close, Far, Covered,
                Sighted, Follow, Quick, Opening, Fresh, Quarry, Hunter,
            ],
            Some(Slot::Ranged) => &[
                Gun, Body, Skull, Heart, Limb, Knee, Gap, Close, Far, Covered, Sighted, Follow,
                Quick, Opening, Fresh, Quarry, Reprisal, Vigor, Last, Hunter,
            ],
            Some(Slot::Body) => &[
                Block,
                Parry,
                Dodge,
                FirstGuard,
                Light,
                Heavy,
                Duel,
                Surrounded,
                Brace,
                Stride,
                Quick,
                Last,
                Reprisal,
                Clinch,
                Follow,
                Opening,
                BloodiedGuard,
                Vigor,
            ],
            Some(Slot::Head) => &[
                Quick,
                FirstGuard,
                Reprisal,
                Called,
                Skull,
                Opening,
                Duel,
                Surrounded,
                Vigor,
                Fresh,
                Hunter,
                Last,
                Counter,
                Maul,
                Parry,
                Ambush,
                BloodiedGuard,
            ],
            Some(Slot::Off) => &[
                Parry,
                Block,
                Brace,
                FirstGuard,
                Duel,
                Surrounded,
                Quick,
                Counter,
                Tackle,
                Clinch,
                Disarm,
                Blade,
                Opening,
                Reprisal,
                BloodiedGuard,
            ],
            Some(Slot::Feet) => &[
                Stride,
                Dodge,
                Quick,
                Kick,
                Tackle,
                Sweep,
                Clinch,
                Maul,
                Follow,
                Ambush,
                Surrounded,
                Reprisal,
                Close,
                Opening,
                FirstGuard,
                BloodiedGuard,
                Brace,
            ],
            Some(Slot::Hands) => &[
                Clinch, Pressure, Fists, Block, Disarm, Gap, Counter, Blade, Great, Tackle, Sweep,
                Throw, Feed, Follow, Called, Quarry, Hunter, Parry,
            ],
            Some(Slot::Neck) => &[
                Quick, Voice, Mind, Beast, Bone, Sorcery, Claws, FirstGuard, Last, Ambush, Feed,
                Reprisal, Parry, Surrounded, Clinch, Hunter, Opening,
            ],
            Some(Slot::Ring) => &[
                Body, Gap, Skull, Heart, Fresh, Follow, Claws, Voice, Beast, Quick, Quarry, Ambush,
                Opening, Counter, Hunter, Clinch, Dodge,
            ],
            None => &[],
        }
    }
    /// Permanent traits of a particular type of armour, before workmanship.
    fn base_lines(self) -> &'static [(Edge, i8)] {
        use Edge as E;
        use Item::*;
        match self {
            Boots | Jerkin | Riding => &[(E::Stride, 1)],
            Quilted => &[(E::Block, 1)],
            Brigandine | Kettle => &[(E::Parry, 1), (E::Dodge, -1)],
            Pilgrim | Slippers => &[(E::Dodge, 1)],
            Splint | Waders => &[(E::Clinch, 1)],
            Cuirass => &[(E::Blade, 1), (E::Stride, -1)],
            Acolyte => &[(E::Voice, 1)],
            Harness => &[(E::Parry, 1)],
            Plate => &[(E::Great, 1)],
            BoneMail => &[(E::Bone, 1)],
            Siege => &[(E::Block, 1), (E::Stride, -1)],
            Oilskin => &[(E::Single, 1)],
            SoftVest => &[(E::Dodge, 1), (E::Block, -1)],
            Flak => &[(E::Burst, 1)],
            Carrier => &[(E::Covered, 1)],
            Tactical => &[(E::Close, 1), (E::Stride, -1)],
            Sallet => &[(E::Block, 1), (E::Bow, -1)],
            Visor => &[(E::Blade, 1), (E::Dodge, -1)],
            Courier => &[(E::Close, 1), (E::Parry, -1)],
            Ballistic => &[(E::Burst, 1), (E::Dodge, -1)],
            Sabatons => &[(E::Sweep, 2), (E::Stride, -1)],
            Buskins => &[(E::Bow, 1)],
            Runners => &[(E::Stride, 2), (E::Block, -1)],
            Treads => &[(E::Follow, 1)],
            Scythe => &[(E::Sweep, 1)],
            _ => &[],
        }
    }
}

impl Quality {
    /// A separate draw with overlapping pools. Even a Common can have
    /// five lines, and a Relic can have a single exceptional stat.
    fn count(self, mark: u64) -> usize {
        let limits = match self {
            Self::Common => [70, 92, 98, 99],
            Self::Fine => [32, 72, 92, 98],
            Self::Rare => [10, 33, 73, 93],
            Self::Epic => [4, 14, 39, 80],
            Self::Relic => [1, 4, 12, 38],
        };
        let draw = mix(mark ^ 0x6ab) % 100;
        1 + limits.into_iter().take_while(|&n| n <= draw).count()
    }
}
fn possible(item: Item, stat: Edge, curse: Option<Curse>) -> bool {
    curse.is_none_or(|c| c.price().1 != stat) && !item.base_lines().iter().any(|&(s, _)| s == stat)
}
pub(super) fn lines(
    item: Item,
    mark: u64,
    quality: Quality,
    curse: Option<Curse>,
) -> [Option<Line>; 5] {
    let mut list = [None; 5];
    if item.slot().is_none() {
        return list;
    }
    let count = quality.count(mark);
    let mut pool = [Edge::Blade; 32];
    let mut n = 0;
    for &s in item.pool() {
        if possible(item, s, curse) {
            pool[n] = s;
            n += 1;
        }
    }
    for (j, slot) in list.iter_mut().take(count).enumerate() {
        let idx = (mix(mark ^ 0x5341 ^ ((j as u64) << 16)) % n as u64) as usize;
        let stat = pool[idx];
        n -= 1;
        pool[idx] = pool[n];
        // Every strength remains possible in every class. Higher classes
        // sometimes get a second draw and keep the higher one.
        let r = mix(mark ^ 0xe96b ^ ((j as u64) << 24));
        let base = (r % 5) as u8 + 1;
        let second = (mix(r) % 5) as u8 + 1;
        let rank = if mix(r ^ 83) % 5 < quality as u64 {
            base.max(second)
        } else {
            base
        };
        *slot = Some(Line { stat, rank });
    }
    if curse.is_some() {
        place_curse(&mut list);
    }
    list
}
/// A curse enhances the first property. Don't spend it on an already full
/// soak bonus, or cap all weapon attacks before the situational lines count.
/// Only reorder the new draw. Stored pieces keep their original first line.
fn place_curse(lines: &mut [Option<Line>; 5]) {
    use Edge::*;
    let Some(Line { stat, rank: 5 }) = lines[0] else {
        return;
    };
    if !matches!(stat, Blade | Bow | Gun | Heavy | Light) {
        return;
    }
    let candidates = lines.iter().flatten().enumerate().skip(1);
    let best = candidates
        .filter(|(_, l)| !matches!(l.stat, Heavy | Light | Blade | Bow | Gun) || l.rank < 5)
        .min_by_key(|(_, l)| match l.stat {
            Quick | Stride | Block | Dodge | Parry => 0,
            Heavy | Light => 2,
            _ => 1,
        });
    if let Some((i, _)) = best {
        lines.swap(0, i);
    }
}
impl Piece {
    pub(super) fn valid_stats(self) -> bool {
        let n = self.stats.iter().flatten().count();
        if self.item.relic() {
            return n == 0 && self.curse.is_none() && self.quality == Quality::Relic;
        }
        n > 0
            && self.stats[..n].iter().enumerate().all(|(j, l)| {
                l.is_some_and(|s| {
                    (1..=5).contains(&s.rank)
                        && self.item.pool().contains(&s.stat)
                        && possible(self.item, s.stat, self.curse)
                        && !self.stats[..j].iter().flatten().any(|p| p.stat == s.stat)
                })
            })
    }
    fn add_to(self, kit: &mut Kit) {
        for line in self.stats.iter().flatten() {
            kit.add(line.stat, line.rank as i8);
        }
        if let Some(c) = self.curse
            && let Some(l) = self.stats[0]
        {
            kit.add(l.stat, 5);
            let (_, s, price) = c.price();
            kit.add(s, price * 5);
        }
    }
}
impl Bag {
    pub(in crate::gate) fn kit(&self, rounds: u32, transformed: bool) -> Kit {
        let mut kit = Kit::EMPTY;
        kit.beat = (rounds % 5) as u8;
        for s in Slot::ALL {
            if matches!(s, Slot::Main | Slot::Off | Slot::Ranged)
                && (self.sheathed || transformed || self.ranged != (s == Slot::Ranged))
            {
                continue;
            }
            if let Some(item) = self.get(s) {
                for &(tag, v) in item.base_lines() {
                    kit.add(tag, v * 5);
                }
            }
        }
        for &piece in &self.pieces.0 {
            if piece.active(self, transformed) {
                piece.add_to(&mut kit);
            }
        }
        self.socket_effects(&mut kit, transformed);
        kit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Item::*;
    use vtm_game::rpg::dark_ages::{Attack, Defense};
    #[test]
    fn a_new_curse_preserves_the_draw_and_leaves_room_for_conditional_dice() {
        use Edge::*;
        let line = |stat, rank| Some(Line { stat, rank });
        let mut stats = [
            line(Blade, 5),
            line(Limb, 2),
            line(Quarry, 2),
            line(Hunter, 5),
            line(Opening, 5),
        ];
        let old = stats;
        place_curse(&mut stats);
        assert_eq!(stats[0], old[1]);
        assert!(old.iter().all(|l| stats.contains(l)));
        let mut armor = [line(Heavy, 5), line(Light, 5), line(Parry, 2), None, None];
        place_curse(&mut armor);
        assert_eq!(armor[0], line(Parry, 2));
        let mut single = [line(Gun, 5), None, None, None, None];
        place_curse(&mut single);
        assert_eq!(single[0], line(Gun, 5));
    }
    fn choose_five(n: u64) -> u64 {
        (n - 4..=n).product::<u64>() / 120
    }
    #[test]
    fn armoury_legal_lines_have_over_a_million_combinations_on_each_base() {
        let mut min = (u64::MAX, None);
        for &i in Item::ALL.iter().filter(|i| i.slot().is_some()) {
            let pool = i.pool();
            assert!(pool.len() <= 32);
            assert!(pool.iter().enumerate().all(|(j, s)| !pool[..j].contains(s)));
            if i.class() == 0 {
                assert!(!pool.contains(&Edge::Light) && !pool.contains(&Edge::Heavy));
            }
            if i.gun().is_some() {
                assert!(!pool.contains(&Edge::Bow) && !pool.contains(&Edge::Parry));
            }
            if i.slot() == Some(Slot::Main) {
                assert!(!pool.contains(&Edge::Gun) && !pool.contains(&Edge::Burst));
            }
            let legal = pool.iter().filter(|&&s| possible(i, s, None)).count();
            let combinations = choose_five(legal as u64) * 5u64.pow(5);
            if combinations < min.0 {
                min = (combinations, Some(i));
            }
            assert!(combinations > 1_000_000, "{i:?} {combinations}");
            for seed in 1..=256 {
                let p = Piece::roll(i, District::Vienna, seed);
                assert!(p.valid_stats(), "{i:?} {p:?}");
                assert!(p.slots <= i.capacity());
                if matches!(i.slot(), Some(Slot::Neck | Slot::Ring)) {
                    assert_eq!(p.slots, 0);
                }
            }
        }
        println!("Smallest uncursed pool {min:?}, counting only five ranked stats");
    }
    #[test]
    #[ignore = "Sixteen million full campaign rolls, including ordinary qualities"]
    fn armoury_a_million_shields_at_normal_drop_odds() {
        // Count real finds from one ordinary Prague site. Keep neither
        // quality nor curses in the signature, even when they affect play.
        let mut sets = std::collections::HashSet::with_capacity(2_000_000);
        let mut by_quality = [0u32; 5];
        for seed in 1..=16_000_000 {
            let p = super::super::rewards::preview(seed, "p1_mon3@mon3_8_3#10", Shield).unwrap();
            by_quality[p.quality as usize] += 1;
            sets.insert(stat_set(p.stats));
        }
        println!(
            "Campaign shields {} unique, by quality {by_quality:?}",
            sets.len()
        );
        assert!(sets.len() > 1_000_000);
        assert!(by_quality[0] > 8_000_000 && by_quality[4] < 500_000);
    }
    fn stat_set(lines: [Option<Line>; 5]) -> u64 {
        // Non-zero codes and fixed 9-bit fields make the mapping one-to-one
        // for sorted property/strength pairs. Preserve no order or IDs.
        assert!(Edge::ALL.len() * 5 < 512);
        let mut ids = lines.map(|l| l.map_or(0, |l| l.stat as u16 * 5 + u16::from(l.rank)));
        ids.sort_unstable();
        ids.into_iter()
            .fold(0u64, |code, id| code * 512 + u64::from(id))
    }

    #[test]
    #[ignore = "Two million independent draws from a single equipment class"]
    fn armoury_million_real_stat_combinations() {
        let mut found = std::collections::HashSet::with_capacity(2_000_000);
        // Use the narrow shield pool, no sockets, curse, names, order or identity.
        for n in 1..=2_000_000 {
            let stats = lines(Shield, mix(n), Quality::Relic, None);
            found.insert(stat_set(stats));
        }
        println!(
            "Relic shield: {} distinct functional stat sets in 2,000,000 draws",
            found.len()
        );
        assert!(found.len() > 1_000_000);
    }
    #[test]
    fn armoury_five_ranks_are_observable_and_unequipping_removes_every_point() {
        for n in 1..=5 {
            let mut b = Bag::empty();
            b.add(Sword, 1);
            let mut p = Piece::roll(Sword, District::Prague, 82);
            p.quality = Quality::Common;
            p.curse = None;
            p.stats = [None; 5];
            p.stats[0] = Some(Line {
                stat: Edge::Blade,
                rank: n,
            });
            b.pieces.0.push(p);
            b.equip(Sword);
            assert!(b.valid());
            let mut f = b.fighter(0, false);
            let mut count = 0;
            for k in 0..5 {
                f.mods.kit = b.kit(k, false);
                count += f.attack_gear(Attack::Strike);
            }
            assert_eq!(count, n as i8);
            b.sheathed = true;
            assert_eq!(b.kit(3, false).pips(Edge::Blade), 0);
            b.sheathed = false;
            assert_eq!(b.kit(3, true).pips(Edge::Blade), 0);
            b.equip(Sword);
            assert_eq!(b.kit(3, false).pips(Edge::Blade), 0);
        }
    }
    #[test]
    fn armoury_bases_can_change_defense_and_movement_without_a_discipline() {
        let mut b = Bag::empty();
        let f = b.fighter(0, false);
        b.add(Slippers, 1);
        b.equip(Slippers);
        assert_eq!(
            b.fighter(0, false).defense_pool(Defense::Dodge(0)),
            f.defense_pool(Defense::Dodge(0)) + 1
        );
        b.add(Runners, 1);
        b.equip(Runners);
        assert_eq!(b.fighter(0, false).movement(), f.movement() + 2.);
        assert_eq!(
            b.fighter(0, false).defense_pool(Defense::Block(0)),
            f.defense_pool(Defense::Block(0)) - 1
        );
    }
}
