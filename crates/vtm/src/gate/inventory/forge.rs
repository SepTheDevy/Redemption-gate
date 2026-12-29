//! Fixed loot streams. Never draw from initiative or the state of a combat roll.
//! Keep original scene keys stable across the night/day and post-quest overlays.
use super::{District, Item, Piece, Slot};
use Item::*;

pub(in crate::gate) fn mix(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}
pub(in crate::gate) fn source(seed: u64, site: &str) -> u64 {
    mix(site.bytes().fold(seed ^ 0x0061_6d62_6572, |v, b| {
        (v ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    }))
}
fn draw<T: Copy>(pool: &[T], roll: u64) -> T {
    pool[(roll % pool.len() as u64) as usize]
}

impl Item {
    /// DA20 pp. 345, 349–350. Medieval armour and later vests use the
    /// same coverage and encumbrance bands. Modern firearms retain V20.
    pub(in crate::gate) fn class(self) -> u8 {
        match self {
            Jerkin | Pilgrim | Oilskin | Pelt => 1,
            Cloth | Quilted | Acolyte | Riding | SoftVest | Jacket => 2,
            Mail | Brigandine | Splint | BoneMail | Flak | Carrier => 3,
            Cuirass | Harness | Tactical => 4,
            Plate | Siege => 5,
            _ => 0,
        }
    }
    pub(in crate::gate) fn two_hands(self) -> bool {
        matches!(
            self,
            Hammer | Halberd | Axe | Staff | Claymore | Scythe | EvilAxe | BerserkerHammer
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) enum Quality {
    Common,
    Fine,
    Rare,
    Epic,
    Relic,
}
impl Quality {
    pub(in crate::gate) fn name(self) -> &'static str {
        match self {
            Self::Common => "Common",
            Self::Fine => "Fine",
            Self::Rare => "Rare",
            Self::Epic => "Epic",
            Self::Relic => "Relic",
        }
    }
    pub(in crate::gate) fn colour(self) -> u32 {
        match self {
            Self::Common => 0xffcabfae,
            Self::Fine => 0xff69c8c0,
            Self::Rare => 0xff82aaff,
            Self::Epic => 0xffc399ff,
            Self::Relic => 0xffedb45d,
        }
    }
}
impl District {
    pub(in crate::gate) fn from_scene(scene: &str) -> Self {
        if scene.starts_with("n1_") {
            Self::NewYork
        } else if scene.starts_with("l1_") {
            Self::London
        } else if scene.starts_with("v1_") {
            Self::Vienna
        } else if scene.starts_with("p2_") {
            Self::Castle
        } else if scene
            .strip_prefix("p1_sim")
            .is_some_and(|s| matches!(s.as_bytes().first(), Some(b'1'..=b'3')))
        {
            Self::Mines
        } else {
            Self::Prague
        }
    }
    pub(in crate::gate) fn label(self) -> &'static str {
        match self {
            Self::Mines => "Silver Mines",
            Self::Prague => "Prague",
            Self::Vienna => "Vienna",
            Self::Castle => "Vysehrad",
            Self::London => "London",
            Self::NewYork => "New York",
        }
    }
    /// Gifts of these two spheres come up three times as often on gear from here.
    pub(in crate::gate) fn spheres(self) -> [&'static str; 2] {
        match self {
            Self::Mines => ["Matter", "Entropy"],
            Self::Prague => ["Spirit", "Prime"],
            Self::Vienna => ["Forces", "Mind"],
            Self::Castle => ["Life", "Entropy"],
            Self::London => ["Correspondence", "Mind"],
            Self::NewYork => ["Time", "Forces"],
        }
    }
    pub(in crate::gate) fn modern(self) -> bool {
        matches!(self, Self::London | Self::NewYork)
    }
    pub(in crate::gate) fn tier(self) -> u8 {
        match self {
            Self::Mines => 1,
            Self::Prague => 2,
            Self::Vienna => 3,
            Self::Castle | Self::London => 4,
            Self::NewYork => 5,
        }
    }
    fn arsenal(self) -> &'static [Item] {
        match self {
            Self::Mines => &[Dagger, Sword, Staff, Bow, Spear],
            Self::Prague => &[Sword, Dagger, Spear, Bow, Mace, Halberd, Scythe, Staff],
            Self::Vienna => &[Hammer, Mace, Spear, Halberd, Bow, Axe, Claymore, Staff],
            Self::Castle => &[Claymore, Axe, Scythe, Sword, Halberd, Hammer, Bow],
            Self::London => &[
                Dagger,
                Revolver,
                Pistol,
                HeavyPistol,
                Compact,
                Shotgun,
                Magnum,
            ],
            Self::NewYork => &[
                Pistol,
                Magnum,
                HeavyPistol,
                Smg,
                Assault,
                Rifle,
                AutoShotgun,
                Shotgun,
                Compact,
            ],
        }
    }
    fn armour(self) -> &'static [Item] {
        match self {
            Self::Mines => &[Jerkin, Quilted, Cloth],
            Self::Prague => &[Pilgrim, Quilted, Brigandine, Mail, Splint],
            Self::Vienna => &[Acolyte, Brigandine, Splint, Cuirass, Harness, Plate],
            Self::Castle => &[BoneMail, Siege, Plate, Cuirass, Harness, Acolyte],
            Self::London => &[Oilskin, Riding, SoftVest, Flak],
            Self::NewYork => &[SoftVest, Flak, Carrier, Tactical, Riding],
        }
    }
    fn other(self) -> &'static [Item] {
        match self {
            Self::Mines => &[Boots, Helm, Shield, Slippers, Gloves],
            Self::Prague => &[Boots, Slippers, Buskins, Kettle, Shield, FineCut, Swift],
            Self::Vienna => &[Buskins, Sabatons, Sallet, Shield, Bell, Warden],
            Self::Castle => &[Sabatons, Visor, Shield, Hewer, Gallows, Relay],
            Self::London => &[Courier, Waders, Runners, Swift, Gloves],
            Self::NewYork => &[Ballistic, Waders, Runners, Treads, Relay, Swift],
        }
    }
    pub(in crate::gate) fn equipment(self, roll: u64) -> Item {
        draw(
            match mix(roll ^ 31) % 100 {
                0..=34 => self.arsenal(),
                35..=65 => self.armour(),
                _ => self.other(),
            },
            mix(roll ^ 32),
        )
    }
}
/// Of a hundred common pieces with a socket, so many carry a line as well.
const LINED: u64 = 38;

/// How much is written on a piece, one line or two that work together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Writing {
    Nothing,
    Line { wonder: bool },
    Pair { wonder: bool },
}

impl Piece {
    /// Only a common piece with a socket can go without a line, so no find is
    /// blank. The first chest and the heirloom change what was rolled, so this
    /// reads the finished piece.
    pub(in crate::gate) fn writing(self) -> Writing {
        let luck = mix(self.mark ^ 0x11_4e5c_21be);
        match self.quality {
            Quality::Common if self.slots > 0 && luck % 100 >= LINED => Writing::Nothing,
            Quality::Common | Quality::Fine => Writing::Line { wonder: false },
            Quality::Rare => Writing::Line {
                wonder: luck.is_multiple_of(3),
            },
            Quality::Epic => Writing::Pair { wonder: false },
            Quality::Relic => Writing::Pair { wonder: true },
        }
    }

    pub(in crate::gate) fn roll(item: Item, district: District, roll: u64) -> Self {
        let mark = mix(roll ^ (item as u64).wrapping_mul(0x1201_cd93)).max(1);
        // A named relic is the same in every campaign. Only its mark differs.
        if item.relic() {
            return Self {
                item,
                district,
                mark,
                quality: Quality::Relic,
                curse: None,
                stats: [None; 5],
                slots: item.capacity(),
                stones: [None; 4],
                worn: false,
                edition: 0,
            };
        }
        // Capacity and workmanship deliberately use independent draws. Big
        // common sockets remain worth checking throughout the campaign.
        let slots = match mix(mark ^ 0xa5) % 100 {
            0..=33 => 0,
            34..=65 => 1,
            66..=86 => 2,
            87..=96 => 3,
            _ => 4,
        }
        .min(item.capacity());
        let score = mix(mark ^ 0x987) % 1000 + u64::from(district.tier() - 1) * 8;
        let quality = match score {
            0..=519 => Quality::Common,
            520..=799 => Quality::Fine,
            800..=939 => Quality::Rare,
            940..=984 => Quality::Epic,
            _ => Quality::Relic,
        };
        let curse = super::affix::Curse::draw(mark, district);
        let stats = super::affix::lines(item, mark, quality, curse);
        Self {
            item,
            district,
            mark,
            quality,
            curse,
            stats,
            slots,
            stones: [None; 4],
            worn: false,
            edition: super::pieces::EDITION,
        }
    }
    /// This very copy is worn or held in the off hand.
    pub(in crate::gate) fn in_use(self, bag: &super::Bag) -> bool {
        self.worn || bag.off_hand() == Some(self)
    }
    pub(in crate::gate) fn active(self, bag: &super::Bag, transformed: bool) -> bool {
        self.in_use(bag)
            && match self.item.slot() {
                Some(Slot::Main | Slot::Off) => !bag.sheathed && !bag.ranged && !transformed,
                Some(Slot::Ranged) => !bag.sheathed && bag.ranged && !transformed,
                _ => true,
            }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn armoury_quality_does_not_decide_capacity_or_hide_curses() {
        let mut counts = [[0; 5]; 5];
        let mut cursed = [0; 5];
        for seed in 1..=20000 {
            let p = Piece::roll(Mail, District::Prague, source(seed, "p1_mon1#234"));
            counts[p.quality as usize][usize::from(p.slots)] += 1;
            cursed[p.quality as usize] += u32::from(p.curse.is_some());
        }
        println!("Chest rolls by quality {counts:?}, cursed {cursed:?}");
        assert!(counts.into_iter().flatten().all(|n| n > 0));
        assert!(cursed.iter().all(|&n| n > 0));
        assert!(counts[0][3] > 600 && counts[0][0] > 2500);
    }
    #[test]
    fn armoury_pool_caps_and_era() {
        use District::*;
        let mut rolled = std::collections::HashSet::new();
        for d in [Mines, Prague, Vienna, Castle, London, NewYork] {
            for n in 1..=4096 {
                let i = d.equipment(n);
                rolled.insert(i);
                assert!(i.capacity() > 0);
                assert!(d.modern() || i.gun().is_none());
                let p = Piece::roll(i, d, n);
                assert!(p.slots <= i.capacity());
                if !d.modern() {
                    assert!(!matches!(
                        i,
                        Riding | SoftVest | Oilskin | Flak | Tactical | Carrier
                    ));
                }
            }
        }
        for &i in Item::ALL {
            if matches!(i.slot(), Some(Slot::Neck | Slot::Ring) | None) {
                assert_eq!(i.capacity(), 0);
            }
            if i.slot() == Some(Slot::Body) {
                assert!((rolled.contains(&i) || i.relic()) && (1..=5).contains(&i.class()));
            }
            let story = matches!(i, Blessed | Ainkurn) || i.relic();
            if i.slot() == Some(Slot::Main) && !story || i.gun().is_some() {
                assert!(rolled.contains(&i), "{i:?}");
            }
        }
        for (i, n) in [
            (Boots, 2),
            (Helm, 1),
            (Mail, 4),
            (Halberd, 3),
            (Sword, 2),
            (Pistol, 1),
            (Dagger, 1),
            (Shield, 2),
        ] {
            assert_eq!(i.capacity(), n);
        }
    }
    #[test]
    fn armoury_heavy_weapons_displace_a_shield_and_classes_cost_dexterity() {
        use super::super::Bag;
        let mut b = Bag::empty();
        for i in [Axe, Staff, Scythe, Claymore, Hammer, Halberd] {
            b.add(Shield, 1);
            b.add(i, 1);
            b.equip(Shield);
            b.equip(i);
            assert!(!b.worn(Shield) && b.worn(i) && b.valid());
            b.equip(Shield);
            assert!(!b.worn(i) && b.worn(Shield) && b.valid());
            b.equip(Shield);
        }
        for (i, class, cost) in [
            (Jerkin, 1, 0),
            (SoftVest, 2, 1),
            (Mail, 3, 1),
            (Harness, 4, 2),
            (Siege, 5, 3),
        ] {
            b.add(i, 1);
            b.equip(i);
            let f = b.fighter(0, false);
            assert_eq!((f.armor, f.armor_penalty()), (class, cost));
        }
    }
}
