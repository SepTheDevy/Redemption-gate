//! Five families, five tiers. A socket holds one named cut. Wearers get
//! one copy of each effect, and at most one matching pair per family.
use super::{Bag, Item, Piece, Slot};
use vtm_game::rpg::dark_ages::{Edge, Kit};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::gate) enum Family {
    Emerald,
    Ruby,
    Sapphire,
    Diamond,
    Bloodstone,
}
impl Family {
    pub(in crate::gate) const ALL: [Self; 5] = [
        Self::Emerald,
        Self::Ruby,
        Self::Sapphire,
        Self::Diamond,
        Self::Bloodstone,
    ];
    pub(in crate::gate) fn name(self) -> &'static str {
        match self {
            Self::Emerald => "Emerald",
            Self::Ruby => "Ruby",
            Self::Sapphire => "Sapphire",
            Self::Diamond => "Diamond",
            Self::Bloodstone => "Bloodstone",
        }
    }
    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Emerald => "emeraldsIcon",
            Self::Ruby => "rubiesIcon",
            Self::Sapphire => "sapphiresIcon",
            Self::Diamond => "diamondsIcon",
            Self::Bloodstone => "bloodStoneIcon",
        }
    }
    pub(in crate::gate) fn colour(self) -> u32 {
        match self {
            Self::Emerald => 0xff65d5a4,
            Self::Ruby => 0xffff796f,
            Self::Sapphire => 0xff82bfff,
            Self::Diamond => 0xffe6edf9,
            Self::Bloodstone => 0xffeb89ba,
        }
    }
    pub(in crate::gate) fn link(self) -> Edge {
        match self {
            Self::Emerald => Edge::BloodiedGuard,
            Self::Ruby => Edge::Follow,
            Self::Sapphire => Edge::Stride,
            Self::Diamond => Edge::Quick,
            Self::Bloodstone => Edge::Quarry,
        }
    }
}
/// How many stones of each colour somebody wears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) struct Colours([u8; 5]);
impl Colours {
    pub(in crate::gate) fn count(self, family: Family) -> u8 {
        self.0[family as usize]
    }
    /// Enough for the style of this colour.
    pub(in crate::gate) fn three(self, family: Family) -> bool {
        self.count(family) >= 3
    }
    /// Enough for all of it.
    pub(in crate::gate) fn five(self, family: Family) -> bool {
        self.count(family) >= 5
    }
    /// One of each colour and no three alike.
    pub(in crate::gate) fn rosary(self) -> bool {
        self.0.iter().all(|n| (1..3).contains(n))
    }
    /// Some style is awake.
    pub(in crate::gate) fn any(self) -> bool {
        self.rosary() || Family::ALL.iter().any(|&f| self.three(f))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(in crate::gate) enum Echo {
    None,
    Bind,
    Drain,
    Mark,
    Flow,
    Rally,
    Crack,
    Answer,
    Wind,
    Mend,
    Kin,
    Hobble,
    Shock,
    Rescue,
    Cadence,
    Pin,
    Dread,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::gate) struct Cut {
    pub tier: u8,
    pub tag: &'static str,
    pub family: Family,
    pub stats: &'static [(Edge, i8)],
    pub echo: Echo,
}
impl Cut {
    pub(in crate::gate) fn cursed(self) -> bool {
        self.stats.iter().any(|&(_, n)| n < 0)
    }
    pub(super) fn firearm(self) -> bool {
        use Edge::*;
        self.stats
            .iter()
            .any(|(s, _)| matches!(s, Gun | Single | Burst | Crossfire))
    }
    pub(in crate::gate) fn fits(self, item: Item) -> bool {
        use Edge::*;
        let melee = matches!(item.slot(), Some(Slot::Main | Slot::Off));
        let ranged = item.slot() == Some(Slot::Ranged);
        let gun = item.gun();
        let support = !melee && !ranged;
        item.capacity() > 0
            && self.stats.iter().all(|&(s, _)| match s {
                Light | Heavy => item.class() > 0,
                Gun | Crossfire | Single => support || gun.is_some(),
                Burst => support || gun.is_some_and(|g| g.profile().automatic),
                Bow | Arrow => support || item == Item::Bow,
                Far | Covered | Sighted => !melee,
                Blade | Great | HeavyBlow | Counter | Return | Sweep | Disarm | Parry | Block => {
                    !ranged
                }
                Fists | Fangs | Claws | Feed | Pressure | Clinch | Kick | Tackle => support,
                _ => true,
            })
    }
}
impl Item {
    pub(in crate::gate) const SCROLLS: [Self; 5] = [
        Self::ScrollVigor,
        Self::ScrollWild,
        Self::ScrollVeil,
        Self::ScrollCourt,
        Self::ScrollRite,
    ];
    pub(in crate::gate) fn is_scroll(self) -> bool {
        Self::SCROLLS.contains(&self)
    }
}
impl Piece {
    pub(in crate::gate) fn linked(self, family: Family) -> bool {
        self.stones
            .iter()
            .flatten()
            .filter(|s| s.cut().is_some_and(|c| c.family == family))
            .take(2)
            .count()
            == 2
    }
    /// Whether this gem would be the second of its family in here.
    pub(in crate::gate) fn pairs_with(self, gem: Item) -> bool {
        gem.cut().is_some_and(|new| {
            !self.linked(new.family)
                && self
                    .stones
                    .iter()
                    .flatten()
                    .any(|s| s.cut().is_some_and(|c| c.family == new.family))
        })
    }
}
impl Bag {
    pub(in crate::gate) fn socket_effects(&self, kit: &mut Kit, transformed: bool) {
        let mut cuts = [false; Item::ALL.len()];
        let mut links = [false; 5];
        for &piece in self.pieces.0.iter().filter(|p| p.active(self, transformed)) {
            for gem in piece.stones.into_iter().flatten() {
                let Some(cut) = gem.cut() else { continue };
                if !std::mem::replace(&mut cuts[gem as usize], true) {
                    for &(stat, amount) in cut.stats {
                        kit.add(stat, amount * 5);
                    }
                }
                if !links[cut.family as usize] && piece.linked(cut.family) {
                    links[cut.family as usize] = true;
                    kit.add(cut.family.link(), 5);
                }
            }
        }
    }
    pub(in crate::gate) fn has_stone(&self, gem: Item, transformed: bool) -> bool {
        self.pieces
            .0
            .iter()
            .any(|p| p.active(self, transformed) && p.stones.contains(&Some(gem)))
    }
    pub(in crate::gate) fn has_link(&self, family: Family, transformed: bool) -> bool {
        self.pieces
            .0
            .iter()
            .any(|p| p.active(self, transformed) && p.linked(family))
    }
    /// Every stone in the gear that is worn, the stowed weapon included.
    fn worn_stones(&self) -> impl Iterator<Item = Item> + '_ {
        let off = self.off_hand();
        self.pieces
            .0
            .iter()
            .filter(move |p| p.worn || off == Some(**p))
            .flat_map(|p| p.stones.into_iter().flatten())
    }
    /// The stones that are worn, counted by colour. Two equal ones in different
    /// pieces count twice.
    pub(in crate::gate) fn colours(&self) -> Colours {
        let mut n = Colours::default();
        for cut in self.worn_stones().filter_map(Item::cut) {
            n.0[cut.family as usize] += 1;
        }
        n
    }
    /// The first worn stone of a colour.
    pub(in crate::gate) fn stone(&self, family: Family) -> Option<Item> {
        self.worn_stones()
            .find(|s| s.cut().is_some_and(|c| c.family == family))
    }
}

impl Bag {
    pub(in crate::gate) fn by_mark(&self, mark: u64) -> Option<Piece> {
        self.pieces.0.iter().find(|p| p.mark == mark).copied()
    }
    pub(in crate::gate) fn wear_piece(&mut self, mark: u64) -> bool {
        let Some(p) = self.by_mark(mark) else {
            return false;
        };
        // Another copy of the worn kind takes its place. Only the worn copy
        // itself comes off.
        if p.worn {
            self.equip(p.item)
        } else {
            self.put_on(p.item, mark)
        }
    }
    pub(in crate::gate) fn socket(&mut self, mark: u64, stone: Item) -> bool {
        let Some(cut) = stone.cut() else { return false };
        let Some(p) = self.by_mark(mark) else {
            return false;
        };
        if !cut.fits(p.item) || p.stones.contains(&Some(stone)) {
            return false;
        }
        let Some(k) = p.stones[..p.slots as usize]
            .iter()
            .position(Option::is_none)
        else {
            return false;
        };
        if !self.take(stone) {
            return false;
        }
        self.pieces
            .0
            .iter_mut()
            .find(|a| a.mark == mark)
            .unwrap()
            .stones[k] = Some(stone);
        true
    }
    pub(in crate::gate) fn reclaim(&mut self, mark: u64, slot: usize) -> bool {
        let Some(p) = self.by_mark(mark) else {
            return false;
        };
        let Some(&Some(i)) = p.stones.get(slot) else {
            return false;
        };
        if self.count(i) == u16::MAX {
            return false;
        }
        self.pieces
            .0
            .iter_mut()
            .find(|a| a.mark == mark)
            .unwrap()
            .stones[slot] = None;
        self.add(i, 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Item::*;
    use vtm_game::rpg::dark_ages::{Attack, Defense, Fighter, KNIGHT};
    fn knight_with(stats: &[(Edge, i8)]) -> Fighter {
        let mut f = KNIGHT;
        for &(stat, n) in stats {
            f.mods.kit.add(stat, n * 5);
        }
        f
    }
    #[test]
    fn armoury_every_stat_on_a_cut_counts_beside_the_others() {
        use vtm_game::rpg::{
            dark_ages::{Damage, Delivery, Location, Weapon},
            firearms::{Gun, Mode},
        };
        let at = |zone| Attack::called(Delivery::Melee, zone, false);
        let attacks = [
            Attack::Strike,
            Attack::Head,
            Attack::Bypass,
            at(Location::Heart),
            at(Location::Hand),
            at(Location::Leg),
            Attack::Great,
            Attack::Sweep,
            Attack::Disarm,
            Attack::Riposte,
            Attack::Punch,
            Attack::Kick,
            Attack::Bite,
            Attack::Clinch,
            Attack::Hold,
            Attack::Tackle,
            Attack::Shot,
            Gun::Smg.shot(Mode::Single),
            Gun::Smg.shot(Mode::Burst),
        ];
        // One circumstance at a time. Together they would reach the limit
        // of two dice, and nothing could be told apart.
        let scenes: [fn(&mut Fighter); 13] = [
            |_| {},
            |f| f.mods.kit.first = true,
            |f| f.mods.kit.far = true,
            |f| f.mods.kit.surprise = true,
            |f| f.mods.kit.aimed = true,
            |f| f.mods.kit.enemy_hurt = true,
            |f| f.mods.kit.enemy_prone = true,
            |f| f.mods.kit.enemy_vampire = true,
            |f| f.mods.step = 2,
            |f| f.mods.cover = 1,
            |f| f.outnumbered = 1,
            |f| f.wounds = 4,
            |f| f.weapon = Weapon::Feral,
        ];
        let numbers = |stats: &[(Edge, i8)], scene: fn(&mut Fighter)| {
            let mut f = knight_with(stats);
            scene(&mut f);
            let kit = f.mods.kit;
            let mut all = Vec::new();
            for k in attacks {
                all.extend([f.attack_gear(k), kit.damage(k)]);
            }
            for d in [Defense::Dodge(1), Defense::Parry(1), Defense::Block(1)] {
                all.push(f.defense_gear(d));
            }
            all.extend([Damage::Bashing, Damage::Lethal].map(|d| kit.protection(d)));
            all.extend(
                [
                    Edge::Stride,
                    Edge::Quick,
                    Edge::Shear,
                    Edge::Voice,
                    Edge::Mind,
                    Edge::Beast,
                    Edge::Bone,
                    Edge::Sorcery,
                ]
                .map(|s| kit.value(s)),
            );
            all
        };
        let mut idle = Vec::new();
        for &i in Item::STONES {
            let stats = i.cut().unwrap().stats;
            for (n, (stat, _)) in stats.iter().enumerate() {
                let mut rest = stats.to_vec();
                rest.remove(n);
                if scenes
                    .iter()
                    .all(|&s| numbers(stats, s) == numbers(&rest, s))
                {
                    idle.push((i.name(), stat.label()));
                }
            }
        }
        assert!(idle.is_empty(), "never add anything: {idle:?}");
    }
    #[test]
    fn armoury_the_hangmans_knot_names_the_dice_it_gives() {
        let f = knight_with(Noose.cut().unwrap().stats);
        let grapple = f.attack_gear(Attack::Clinch);
        for k in [Attack::Hold, Attack::Tackle] {
            assert_eq!(f.attack_gear(k), grapple, "{k:?}");
        }
        let dodge = f.defense_gear(Defense::Dodge(0));
        assert_eq!(
            Noose.note(),
            format!("{grapple:+} grapple / {dodge:+} dodge")
        );
    }
    #[test]
    fn armoury_slots_are_legal_reusable_and_do_not_eat_items() {
        let mut b = Bag::default();
        for (i, t) in [
            (Mail, 1),
            (Mail, 2),
            (Helm, 3),
            (Pistol, 4),
            (Halberd, 5),
            (Boots, 6),
        ] {
            b.add(i, 1);
            let mut p = Piece::roll(i, super::super::District::Prague, t);
            p.slots = i.capacity();
            p.mark = t;
            b.pieces.0.push(p);
        }
        for i in [Ward, Rain, Thorn, Fletching, Flint, Bold, Matins] {
            b.add(i, 2);
        }
        assert!(b.wear_piece(1));
        assert!(b.socket(1, Ward));
        assert!(!b.socket(1, Ward));
        for n in 3..=6 {
            assert!(!b.socket(n, Ward));
        }
        assert!(!b.socket(4, Fletching) && !b.socket(5, Fletching));
        assert!(b.socket(1, Thorn) && b.socket(1, Flint) && b.socket(1, Rain));
        assert!(!b.socket(1, Matins));
        assert!(b.socket(3, Matins) && !b.socket(3, Rain));
        assert!(b.valid());
        assert!(b.by_mark(1).unwrap().linked(Family::Emerald));
        assert!(b.wear_piece(2));
        assert!(!b.has_stone(Ward, false));
        assert!(b.wear_piece(1));
        assert!(b.has_stone(Ward, false));
        assert!(!b.reclaim(1, 4));
        for n in 0..4 {
            assert!(b.reclaim(1, n) && !b.reclaim(1, n));
        }
        assert_eq!(b.count(Ward), 2);
        assert!(b.valid());
    }
    #[test]
    fn armoury_all_seventy_cuts_change_stats_and_revert_without_drift() {
        let mut counts = [0; 5];
        let mut families = [[0; 5]; 5];
        let mut cursed = 0;
        let mut sets = std::collections::HashSet::new();
        let mut b = Bag::default();
        let mut p = Piece::example(Mail, 45, Rain);
        p.stones = [None; 4];
        b.add(Mail, 1);
        b.pieces.0.push(p);
        b.wear_piece(45);
        let baseline = b.kit(3, false);
        for &i in Item::STONES {
            let cut = i.cut().unwrap();
            let tier = usize::from(cut.tier) - 1;
            counts[tier] += 1;
            families[tier][cut.family as usize] += 1;
            let mut identity = cut.stats.to_vec();
            identity.sort_by_key(|s| s.0 as u8);
            assert!(sets.insert((identity, cut.echo)), "duplicate {i:?}");
            if cut.cursed() {
                cursed += 1;
            }
            assert!(cut.stats.iter().any(|&(_, v)| v > 0));
            b.add(i, 1);
            assert!(b.socket(45, i));
            let k = b.kit(3, false);
            for &(e, n) in cut.stats {
                assert_eq!(k.pips(e) - baseline.pips(e), n * 5, "{i:?} {e:?}");
            }
            assert!(b.reclaim(45, 0));
            assert_eq!(b.kit(3, false), baseline);
        }
        assert_eq!(counts, [10, 10, 10, 20, 20]);
        assert_eq!(families, [[2; 5], [2; 5], [2; 5], [4; 5], [4; 5]]);
        println!("{} original cuts, {cursed} with drawbacks", sets.len());
        assert!(cursed >= 15);
    }
    #[test]
    fn armoury_pairs_and_duplicate_stones_only_pay_once_while_drawn() {
        let mut b = Bag::empty();
        for (idx, item) in [Sword, Bow, Mail, Boots].into_iter().enumerate() {
            let mut p = Piece::example(item, 1 + idx as u64, Rain);
            p.slots = 2;
            p.stones[1] = Some(Ford);
            b.pieces.0.push(p);
            b.add(item, 1);
        }
        b.wear_piece(1);
        let k = b.kit(0, false);
        assert_eq!(k.pips(Edge::Stride), 10);
        assert_eq!(k.pips(Edge::Dodge), 5);
        assert_eq!(b.kit(0, true).pips(Edge::Stride), 0);
        b.wear_piece(2);
        b.wear_piece(3);
        b.wear_piece(4);
        let mut other = b.clone();
        for p in &mut other.pieces.0 {
            p.stones = [None; 4];
        }
        for t in [false, true] {
            let a = b.kit(0, t);
            let z = other.kit(0, t);
            assert_eq!(a.pips(Edge::Dodge) - z.pips(Edge::Dodge), 5);
            assert_eq!(a.pips(Edge::Stride) - z.pips(Edge::Stride), 10);
        }
        assert!(b.valid());
    }
}
