//! All rewards use immutable scene keys and the run's loot seed. Never
//! consume a combat roll, or change the next chest by opening this one.
use super::super::Campaign;
use super::forge::{mix, source};
use super::gems::Family;
use super::{District, Item, Piece};
use Item::*;
mod offers;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Ledger {
    // Older saves only record items taken. Remember a *new* half-looted
    // chest so taking its last original stack first cannot erase its gems.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partial: Vec<String>,
    /// Later chests first opened since they share one deal. Any other chest in
    /// the book keeps the find it had when it was opened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dealt: Vec<String>,
    #[serde(default)]
    sales: Vec<(String, Item, u32)>,
    /// What the merchants have sold since they last got new goods.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) shelves: Vec<super::shelves::Shelf>,
}
impl Ledger {
    pub(in crate::gate) fn valid(&self, book: &super::super::salvage::Record) -> bool {
        let known = |ids: &[String]| {
            ids.len() <= book.len()
                && ids
                    .iter()
                    .enumerate()
                    .all(|(i, id)| book.contains_key(id) && !ids[..i].contains(id))
        };
        known(&self.partial)
            && known(&self.dealt)
            && super::shelves::valid(&self.shelves)
            && self.sales.len() <= 512
            && self.sales.iter().enumerate().all(|(j, (name, item, n))| {
                name.len() <= 32
                    && item.slot().is_some()
                    && *n > 0
                    && !self.sales[..j]
                        .iter()
                        .any(|(s, i, _)| i == item && s == name)
            })
    }
}
const FIRST: &str = "p1_sim1#126";
/// The broadsword beside the bed. The scene puts it into the hand.
const BEDSIDE: &str = "p1_cnvt@heirloom/60";

/// Scene objects often use an NSD stem like `dock_33_1`, with no city code.
/// Keep that exact key in the save ledger. Only the loot draw needs the
/// location from the parent NIL, including when previewing a loose item.
pub(in crate::gate) fn placed(level: &str, id: &str) -> String {
    let level = level.to_ascii_lowercase();
    format!("{}@{id}", level.trim_end_matches(".nil"))
}
fn apprentice(item: Item) -> bool {
    matches!(item, Boots | Slippers | Quilted | Jerkin | Cloth)
}
pub(in crate::gate) fn preview(seed: u64, id: &str, item: Item) -> Option<Piece> {
    item.slot()?;
    let region = District::from_scene(id);
    let mut p = Piece::roll(item, region, source(seed, id));
    // A single teaching pair. Even here the base, workmanship and number
    // of slots vary. No other reward has a floor on socket count.
    if id == FIRST && apprentice(item) {
        p.slots = p.slots.max(1);
    }
    // The only weapon automatically equipped by a story scene cannot
    // saddle an unsuspecting mortal with a curse.
    if id.contains("@heirloom/") {
        p.curse = None;
    }
    // Nor with a bargain. All writing follows from the mark, so the sword gets
    // the next mark without one.
    while id.starts_with(BEDSIDE) && p.bargain().is_some() {
        p.mark = mix(p.mark).max(1);
    }
    Some(p)
}
fn stone(
    seed: u64,
    roll: u64,
    region: District,
    family: Option<Family>,
    host: Option<Item>,
) -> Item {
    let highest = region.tier();
    let tier = if highest > 1 && mix(roll ^ 44) % 100 < 37 {
        (mix(roll ^ 20) % u64::from(highest - 1)) as u8 + 1
    } else {
        highest
    };
    let family = family.unwrap_or_else(|| Family::ALL[(mix(roll ^ 99) % 5) as usize]);
    let mut pool = family_pool(region.modern(), tier, family);
    if let Some(item) = host {
        pool.retain(|i| i.cut().is_some_and(|c| c.fits(item)));
    }
    // Every family has two cuts in I–III and four in IV–V. One half is
    // favoured by this playthrough. One in five draws still uses the entire
    // eligible pool, including rare play styles from the other half.
    let pool_size = pool.len();
    if pool_size == 0 {
        return Matins;
    }
    let pivot = mix(seed ^ 0xc88b ^ (family as u64) << 8 ^ u64::from(tier)) % pool_size as u64;
    let width = if mix(roll ^ 293).is_multiple_of(5) {
        pool_size
    } else {
        pool_size.div_ceil(2)
    };
    pool[(pivot as usize + (mix(roll ^ 55) % width as u64) as usize) % pool_size]
}

fn family_pool(firearms: bool, tier: u8, family: Family) -> Vec<Item> {
    Item::STONES
        .iter()
        .copied()
        .filter(|s| {
            s.cut()
                .is_some_and(|c| c.tier == tier && c.family == family && (firearms || !c.firearm()))
        })
        .collect()
}

fn scroll(roll: u64) -> Item {
    Item::SCROLLS[(mix(roll ^ 41) % 5) as usize]
}
fn cache(loot: &mut Vec<(Item, u16)>, seed: u64, id: &str, rich: bool) {
    let region = District::from_scene(id);
    let r = source(seed, id);
    let mines = region == District::Mines;
    let mut extra = None;
    if id == FIRST {
        extra = Some([Boots, Slippers, Quilted, Jerkin, Cloth][(mix(r ^ 78) % 5) as usize]);
    } else if mix(r ^ 4) % 100
        < if rich {
            67
        } else if mines {
            24
        } else {
            15
        }
    {
        extra = Some(region.equipment(r));
    }
    if let Some(i) = extra
        && !loot.iter().any(|&(t, _)| t == i)
    {
        loot.push((i, 1));
    }
    if id == FIRST
        || mix(r ^ 5) % 100
            < if mines {
                if rich { 83 } else { 50 }
            } else if rich {
                48
            } else {
                12
            }
    {
        let host = if id == FIRST { extra } else { None };
        loot.push((stone(seed, r, region, None, host), 1));
    }
    if !mines && mix(r ^ 6) % 100 < if rich { 6 } else { 1 } {
        loot.push((scroll(r), 1));
    }
}
pub(in crate::gate) fn mines(
    seed: u64,
    floor: u8,
    key: usize,
    name: &str,
    loot: &mut Vec<(Item, u16)>,
) {
    cache(
        loot,
        seed,
        &format!("p1_sim{floor}#{key}"),
        name.contains("chest"),
    );
}
pub(in crate::gate) fn offer(
    seed: u64,
    id: &str,
    name: &str,
    container: bool,
    loot: &mut Vec<(Item, u16)>,
) {
    if container {
        cache(
            loot,
            seed,
            id,
            name.contains("chest") || name.contains("coffin"),
        );
        return;
    }
    let roll = source(seed, id);
    let family = match name {
        "emeralds" => Family::Emerald,
        "rubies" => Family::Ruby,
        "diamonds" => Family::Diamond,
        "sapphires" => Family::Sapphire,
        "bloodpearl" | "bloodstone" => Family::Bloodstone,
        s if s.starts_with("discscroll_") => {
            let school = match s.strip_prefix("discscroll_").unwrap_or(s) {
                "cloakofshadows_1" | "walktheabyss_1" => ScrollVeil,
                "mistform_1" | "drawingoutbeast_1" | "quellbeast_1" => ScrollWild,
                "potence_1" | "bloodhealing_1" => ScrollVigor,
                "command_1" | "mesmerize_1" => ScrollCourt,
                "fireball_1" | "awaken_1" => ScrollRite,
                _ => scroll(roll),
            };
            loot.push((school, 1));
            return;
        }
        _ => return,
    };
    loot.push((
        stone(seed, roll, District::from_scene(id), Some(family), None),
        1,
    ));
}
impl Campaign {
    // This recipe is rolled once per type and campaign. No fishing for
    // different previews by reloading, changing hero, or visiting a shop.
    pub(in crate::gate) fn recipe(&self, gem: Item) -> Result<Item, &'static str> {
        let cut = gem.cut().ok_or("Select a gem.")?;
        if self.bag.count(gem) < 5 {
            return Err("Requires five loose copies.");
        }
        let (level, _) = self.scene();
        let region = District::from_scene(&level.to_ascii_lowercase());
        let target = (cut.tier + 1).min(5);
        if target > region.tier() {
            return Err("Reach a later region to unlock this tier.");
        }
        // Medieval and modern regions share the fourth tier. One pool for all
        // of them keeps the preview. Only the last tier is modern alone.
        let mut pool = family_pool(target == 5, target, cut.family);
        pool.retain(|i| *i != gem);
        if pool.is_empty() {
            return Err("No other cut available here.");
        }
        let roll = mix(self.loot_seed ^ 0xa105 ^ gem as u64);
        let result = pool[(roll % pool.len() as u64) as usize];
        if self.bag.count(result) == u16::MAX {
            return Err("Pack full.");
        }
        Ok(result)
    }

    pub(in crate::gate) fn recut(&mut self, gem: Item, result: Item) -> Result<(), &'static str> {
        if self.recipe(gem)? != result {
            return Err("Review the new cut first.");
        }
        // Count and capacity are checked above. Fitted and stored stones
        // live outside the loose stack and are never touched here.
        for _ in 0..5 {
            self.bag.take(gem);
        }
        self.bag.add(result, 1);
        Ok(())
    }

    pub(in crate::gate) fn pickup_source(&self, id: Option<&str>, key: usize) -> String {
        match id {
            Some(id) => placed(&self.scene().0, id),
            None => format!("p1_sim{}#{key}", self.floor),
        }
    }

    pub(in crate::gate) fn loot_site(&self, kind: &str, key: usize) -> String {
        let scene = self.scene().0;
        format!(
            "{}@{kind}/{key}",
            scene.trim_end_matches(".nil").to_ascii_lowercase()
        )
    }
    /// The next rolled copy from a site. Previews show it and rewards hand it
    /// out. Every copy in play needs its own mark, or the save is refused, and
    /// some scenes pay out twice under one name. While a mark is in use, the
    /// draw moves on to the next name, as for the second copy in one pile.
    pub(in crate::gate) fn fresh_piece(&self, site: &str, i: Item) -> Option<Piece> {
        let mut piece = preview(self.loot_seed, site, i)?;
        let used = || self.live_pieces().chain(self.away_pieces());
        for copy in 1..=used().count() {
            if used().all(|p| p.mark != piece.mark) {
                break;
            }
            piece = preview(self.loot_seed, &format!("{site}/{copy}"), i)?;
        }
        Some(piece)
    }
    pub(in crate::gate) fn receive(&mut self, site: &str, i: Item, n: u16) {
        let gained = n.min(u16::MAX - self.bag.count(i));
        self.bag.add(i, gained);
        for _ in 0..gained {
            let Some(p) = self.fresh_piece(site, i) else {
                break;
            };
            self.bag.pieces.0.push(p);
        }
    }
    /// The sword beside the bed goes straight into the hand, even when another
    /// one is worn already.
    pub(in crate::gate) fn take_heirloom(&mut self, key: usize) {
        let site = self.loot_site("heirloom", key);
        let mark = self.fresh_piece(&site, Item::Sword).map_or(0, |p| p.mark);
        self.receive(&site, Item::Sword, 1);
        self.bag.put_on(Item::Sword, mark);
    }
    pub(in crate::gate) fn shop_piece(&self, i: Item) -> Option<Piece> {
        let shop = self.loot_site("shop", 0);
        let serial = self
            .armoury
            .sales
            .iter()
            .find(|(s, t, _)| s == &shop && i == *t)
            .map_or(0, |x| x.2);
        self.fresh_piece(&format!("{shop}/{serial}"), i)
    }
    pub(in crate::gate) fn bought(&mut self, i: Item) {
        let Some(p) = self.shop_piece(i) else { return };
        let shop = self.loot_site("shop", 0);
        if let Some(x) = self
            .armoury
            .sales
            .iter_mut()
            .find(|(s, t, _)| s == &shop && i == *t)
        {
            x.2 = x.2.wrapping_add(1).max(1);
        } else {
            self.armoury.sales.push((shop, i, 1));
        }
        self.bag.pieces.0.push(p);
    }
    pub(in crate::gate) fn cache_bonus(&mut self, key: usize) -> Vec<&'static str> {
        let id = self.loot_site("chest", key);
        let mut loot = Vec::new();
        cache(&mut loot, self.loot_seed, &id, true);
        if let Some(item) = self.cache_relic(key) {
            loot.push((item, 1));
        }
        loot.into_iter()
            .map(|(i, n)| {
                self.receive(&id, i, n);
                i.name()
            })
            .collect()
    }
    #[cfg(test)]
    pub(in crate::gate) fn spoils(&mut self, key: usize, boss: bool) -> Vec<&'static str> {
        self.pay_spoils(key, boss, false)
    }

    /// Keep a boss's gem and scroll on the old roll. Only the piece of
    /// equipment is held back when the player gets a choice.
    pub(in crate::gate) fn pay_spoils(
        &mut self,
        key: usize,
        boss: bool,
        choice: bool,
    ) -> Vec<&'static str> {
        let id = self.loot_site("trophy", key);
        let r = source(self.loot_seed, &id);
        let region = District::from_scene(&id);
        let mines = region == District::Mines;
        let mut prizes = Vec::new();
        let odds = mix(r ^ 21) % 1000;
        if !choice && (boss || odds < if mines { 14 } else { 45 }) {
            prizes.push(region.equipment(r));
        }
        if boss || (45..if mines { 67 } else { 111 }).contains(&odds) {
            prizes.push(stone(self.loot_seed, r, region, None, None));
        }
        if !mines && boss && mix(r ^ 22) % 5 < 2 {
            prizes.push(scroll(r));
        }
        prizes
            .into_iter()
            .map(|i| {
                self.receive(&id, i, 1);
                i.name()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn armoury_a_different_deal_per_campaign_same_cache_in_any_order() {
        let mut first = HashSet::new();
        let mut possible = HashSet::new();
        let mut schools = HashSet::new();
        for seed in 1..=512 {
            let mut loot = Vec::new();
            mines(seed, 1, 126, "container_barrel1", &mut loot);
            let host = loot[0].0;
            let gem = loot[1].0;
            let p = preview(seed, FIRST, host).unwrap();
            assert!(apprentice(host) && p.slots > 0 && gem.cut().unwrap().fits(host));
            first.insert((host, gem, p.quality as u8, p.slots));
            for (tier, id) in [
                (1, "p1_sim2#134"),
                (2, "p1_mon1#355"),
                (3, "v1_havn#212"),
                (4, "p2_lair#224"),
                (4, "l1_home#321"),
                (5, "n1_havn#313"),
            ] {
                let mut a = vec![(Silver, 6), (Arrow, 4), (Yew, 1)];
                cache(&mut a, seed, id, true);
                let mut b = vec![(Silver, 6), (Arrow, 4), (Yew, 1)];
                cache(&mut b, seed, id, true);
                assert_eq!(a, b);
                assert_eq!(a[..3], [(Silver, 6), (Arrow, 4), (Yew, 1)]);
                for &(i, _) in &a {
                    if let Some(c) = i.cut() {
                        assert!(c.tier <= tier);
                        assert!(District::from_scene(id).modern() || !c.firearm());
                        possible.insert(i);
                    }
                    if i.is_scroll() {
                        schools.insert(i);
                    }
                    if tier < 4 {
                        assert!(i.gun().is_none());
                    }
                }
            }
            assert_eq!(p, preview(seed, FIRST, host).unwrap());
        }
        println!(
            "{} early pairs with grade and slots. {} cuts and {} schools found",
            first.len(),
            possible.len(),
            schools.len()
        );
        assert!(first.len() > 100);
        assert_eq!(possible.len(), 70);
        assert_eq!(schools.len(), 5);
    }
    #[test]
    fn armoury_strong_common_and_bad_relic_are_both_reachable() {
        let mut draws = [[[0u32; 5]; 5]; 5];
        for seed in 1..=500_000 {
            let p = preview(seed, "p1_mon1#355", Mail).unwrap();
            draws[p.quality as usize][p.stats.iter().flatten().count() - 1][p.slots as usize] += 1;
        }
        println!(
            "500k crossed chests. Perfect capacity plus five lines by rarity {:?}",
            draws.map(|r| r[4][4])
        );
        assert!(draws.into_iter().flatten().flatten().all(|n| n > 0));
    }
    #[test]
    fn armoury_real_stones_match_glints_and_legacy_economy() {
        for (tmpl, f) in [
            ("rubies", Family::Ruby),
            ("emeralds", Family::Emerald),
            ("sapphires", Family::Sapphire),
            ("diamonds", Family::Diamond),
            ("bloodstone", Family::Bloodstone),
        ] {
            let mut loot = vec![(Silver, 12)];
            offer(56, "p1_mon1#350", tmpl, false, &mut loot);
            assert_eq!(loot[0], (Silver, 12));
            assert_eq!(loot[1].0.cut().unwrap().family, f);
        }
        let mut a = Campaign::default().with_finds(13);
        let b = a.clone();
        let shop = a.shop_piece(Helm).unwrap();
        a.bag.add(Helm, 1);
        a.bought(Helm);
        assert_eq!(shop, a.bag.pieces.0[0]);
        assert_ne!(a.shop_piece(Helm), b.shop_piece(Helm));
        assert_eq!(a.shop_piece(Mail), b.shop_piece(Mail));
        a.receive("p1_mon1#355", Mail, 1);
        let old = a.clone();
        let json = serde_json::to_string(&a).unwrap();
        let mut c: Campaign = serde_json::from_str(&json).unwrap();
        assert_eq!(c, old);
        assert!(c.valid());
        assert_eq!(c.shop_piece(Helm), a.shop_piece(Helm));
        assert_eq!(a.spoils(1, true), c.spoils(1, true));
        assert_eq!(c, a);
        assert!(c.valid());
    }

    #[test]
    fn the_sword_beside_the_bed_goes_into_the_hand_whatever_was_worn() {
        use crate::gate::inventory::Bag;
        let fresh = || Campaign::default().with_finds(13);
        let mut empty = fresh();
        empty.bag = Bag::empty();
        let mut found = fresh();
        found.receive("p1_mon1#355", Item::Sword, 1);
        let mark = found.bag.pieces.0[0].mark;
        assert!(found.bag.put_on(Item::Sword, mark));
        for mut c in [empty, fresh(), found] {
            let held = c.bag.count(Item::Sword);
            c.take_heirloom(60);
            assert_eq!(c.bag.count(Item::Sword), held + 1);
            let new = c.bag.pieces.0.last().unwrap().mark;
            assert!(c.bag.worn(Item::Sword));
            assert_eq!(c.bag.displayed(Item::Sword).map(|p| p.mark), Some(new));
            assert!(c.bag.valid());
        }
    }
}
