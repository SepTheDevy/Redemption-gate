//! Bind the installed scene's containers and collectibles to the conversion's
//! existing inventory. Story markers keep their authored actions and rewards.
use super::*;
use std::collections::BTreeMap;
use vtm_game::{
    ai::sight::SightLevel,
    world::{Thing, thing::Key},
};

mod deal;

pub(super) type Record = BTreeMap<String, Vec<Item>>;
pub(super) fn valid(book: &Record) -> bool {
    book.len() <= 4096
        && book.iter().all(|(name, items)| {
            name.len() <= 80
                && name.split_once('#').is_some_and(|(stem, id)| {
                    !stem.is_empty()
                        && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && id.parse::<u32>().is_ok_and(|i| i < 16_384)
                })
                && items.len() <= Item::ALL.len()
                && items
                    .iter()
                    .enumerate()
                    .all(|(i, k)| !items[..i].contains(k))
        })
}

// Do not key by the process GUID or scene instance. The same level can be
// visited with several different story overlays.
pub(super) fn identity(t: &Thing) -> Option<String> {
    let Key::Scene { stem, index, .. } = t.scene_key() else {
        return None;
    };
    Some(format!("{}#{index}", stem.to_ascii_lowercase()))
}

fn container(
    t: &Thing,
    modern: bool,
    relic: Item,
    roll: u64,
) -> Option<(&'static str, Vec<(Item, u16)>)> {
    use Item::*;
    let [ammo, cure, supply] = provisions(modern);
    let spare = [(Silver, 3), ammo, cure, (Silver, 5), supply][(roll % 5) as usize];
    Some(match t.tmpl.as_str() {
        "container_barrel1" | "container_barrel2" => ("Barrel", vec![spare]),
        "cardboardbox" => ("Supply box", vec![spare]),
        "container_smallchest" => ("Small chest", vec![(Silver, 5), supply]),
        "container_fancychest" => ("Ornate chest", vec![(Gold, 1), (Flask, 1), (relic, 1)]),
        "container_chest1" | "container_chest2" => {
            ("Treasure chest", vec![(Silver, 6), ammo, (relic, 1)])
        }
        "coffincontainer" => ("Coffin", vec![(Flask, 1), (Silver, 4)]),
        "treasurecrate1" | "treasurecrate2" => ("Supply crate", vec![ammo, (Silver, 4)]),
        "chestfootlocker1" | "chestfootlocker2" => {
            ("Footlocker", vec![(RifleAmmo, 6), (Shells, 2)])
        }
        "chestsuitcase1" | "chestsuitcase2" => ("Suitcase", vec![(Silver, 8), (relic, 1)]),
        "fleshchest_md" => ("Flesh chest", vec![(Flask, 1), (relic, 1)]),
        // Explosive barrels and drums have the container type but no loot.
        _ => return None,
    })
}

/// Ammunition, a cure and a larger supply.
fn provisions(modern: bool) -> [(Item, u16); 3] {
    use Item::*;
    if modern {
        // Nobody in the party has caught a fever for eight centuries, and no
        // shop takes an antidote any more.
        [(Nine, 6), (Flask, 1), (Nine, 8)]
    } else {
        [(Arrow, 4), (Remedy, 1), (Flask, 1)]
    }
}

fn loose(name: &str, modern: bool, relic: Item) -> Option<(&'static str, Item, u16)> {
    use Item::*;
    Some(match name {
        "rubies" => ("Rubies", Silver, 12),
        "diamonds" => ("Diamonds", Gold, 1),
        "sapphires" => ("Sapphires", Silver, 10),
        "emeralds" => ("Emeralds", Silver, 12),
        "diamondbracelet" | "diamondnecklace" => ("Diamond jewellery", Gold, 1),
        "silverbracelet" | "_jewelrybracelets" => ("Bracelets", Silver, 6),
        "silvernecklace" => ("Silver necklace", Silver, 7),
        "goldbracelet" | "goldnecklace" => ("Gold jewellery", Silver, 15),
        "goldwatch" | "silverwatch" => ("Pocket watch", Silver, 8),
        "goldcoins" | "goldbag" | "goldcoinsstack" => ("Gold coins", Gold, 1),
        "goldbullion" => ("Gold bullion", Gold, 2),
        "silvercoins" => ("Silver coins", Silver, 3),
        "silvercoinsstack" => ("Silver coins", Silver, 9),
        "cashus" | "cashuk" => ("Cash", Silver, 6),
        "ringsilver" | "ringgold" | "ringonyx" | "ringdiamond" => ("Ring", Ring, 1),
        "bloodstone" | "bloodpearl" => ("Blood jewel", relic, 1),
        "vitae" | "vitaered" | "vitaered2" | "plasmabag" | "bloodpouch" | "vitaekindred" => {
            ("Vitae", Flask, 1)
        }
        "vitaeelder" | "vitaefae" | "vitaewerewolf" | "vitaeantedeluvian" | "giantblood" => {
            ("Potent vitae", Flask, 2)
        }
        "potionminorhealth" => ("Small elixir", Minor, 1),
        "potionhealth" => ("Healing elixir", Elixir, 1),
        "potionmajorhealth" => ("Greater elixir", Major, 1),
        "potiondisease" | "potionpoison" if modern => ("Vitae", Flask, 1),
        "potiondisease" | "potionpoison" => ("Remedy", Remedy, 1),
        "torchu" | "flashlight" => ("Light source", Torch, 1),
        "stake" => ("Stake", Stake, 1),
        "holywater" => ("Holy water", Holy, 1),
        "greekfire" => ("Incendiary vial", Silver, 7),
        "incinerator" => ("Incinerator parts", Gold, 2),
        "satchelcharge" => ("Satchel supplies", Silver, 8),
        "broadsword" | "claymore" | "bastardsword" | "flamberge" | "greatsword" => {
            ("Sword", Sword, 1)
        }
        "warhammer" | "mace" | "pointymace" | "femur" | "leadpipe" | "argentbaton" => {
            ("Blunt weapon", Hammer, 1)
        }
        "battleaxe" | "chainsaw" => ("Heavy weapon", Halberd, 1),
        "longbow" | "ivorybow" => ("Bow", Bow, 1),
        "ainkurnsword" => ("Ainkurn", Ainkurn, 1),
        "shield" | "buckler" | "heartshield" => ("Shield", Shield, 1),
        "blackgloves" | "leathergloves" => ("Gloves", Gloves, 1),
        "leatherclothing" | "armortshirt" => ("Light armour", Cloth, 1),
        "leathervest" => ("Armour", Mail, 1),
        "lighthelm" | "skullcap" => ("Helmet", Helm, 1),
        "pistol" => ("Pistol", Pistol, 1),
        "submachinegun" => ("Submachine gun", Smg, 1),
        "assaultrifle" => ("Assault rifle", Assault, 1),
        "pistol_clip" | "submachinegun_clip_16" => ("9 mm rounds", Nine, 12),
        "revolver_rounds" => ("Revolver rounds", Cartridges, 6),
        "beserkerfang" | "gangreleye" | "handconrad" | "sirefinger" | "monacleclarity"
        | "goggles" => ("Relic", relic, 1),
        s if s.starts_with("discscroll_") => ("Discipline scroll", Silver, 8),
        s if s.starts_with("tome") => ("Tome", relic, 1),
        "scroll" | "book" => ("Manuscript", Silver, 4),
        _ => return None,
    })
}

// The first eleven document rows belong to the Society. Extra papers
// are readable without completing a conversation or an unrelated quest.
fn document(t: &Thing) -> Option<(&'static str, u8)> {
    Some(match t.tmpl.as_str() {
        "anezkaletter" => ("Anezka’s letter", 11),
        "ardanmanifest" => ("Shipping manifest", 12),
        "invitationorsi" => ("Orsi’s invitation", 13),
        "councilproc1" => ("Council record I", 14),
        "councilproc2" => ("Council record II", 15),
        "councilproc3" => ("Council record III", 16),
        "councilproc4" => ("Council record IV", 17),
        "libussareport1" => ("Libussa’s report I", 18),
        "libussareport2" => ("Libussa’s report II", 19),
        "libussareport3" => ("Libussa’s report III", 20),
        "libussareport4" => ("Libussa’s report IV", 21),
        _ => return None,
    })
}

pub(super) struct Hoard {
    pub label: &'static str,
    pub original: usize,
    pub loot: Vec<(Item, u16)>,
}
impl Hoard {
    fn remaining(mut self, taken: &[Item], partial: bool) -> Vec<(Item, u16)> {
        if !partial
            && self.loot[..self.original]
                .iter()
                .all(|(item, _)| taken.contains(item))
        {
            return Vec::new();
        }
        self.loot.retain(|(item, _)| !taken.contains(item));
        self.loot
    }
}
/// `relic` is what lies here if this is a place for a keepsake.
fn contents(t: &Thing, id: &str, level: &str, seed: u64, relic: Item) -> Option<Hoard> {
    let source = inventory::rewards::placed(level, id);
    let modern = inventory::District::from_scene(&source).modern();
    if t.tmpl.ends_with("_nh") {
        return None;
    }
    if let Some((name, _)) = document(t) {
        return Some(Hoard {
            label: name,
            original: 0,
            loot: Vec::new(),
        });
    }
    let (label, mut loot) = match t.thing_type {
        8 => container(
            t,
            modern,
            relic,
            id.bytes()
                .fold(seed, |s, b| s.wrapping_mul(31).wrapping_add(u64::from(b))),
        ),
        1 | 5 | 6 => loose(&t.tmpl, modern, relic).map(|(label, k, n)| (label, vec![(k, n)])),
        _ => None,
    }?;
    let original = loot.len();
    inventory::rewards::offer(seed, &source, &t.tmpl, t.thing_type == 8, &mut loot);
    Some(Hoard {
        label,
        original,
        loot,
    })
}

// Stand on floor next to a bench, altar or other low object. Test the original
// vertical level and a short, clear reach to the item. Never move a reward
// through the floor of a different story.
pub(super) struct Pickup {
    pub id: String,
    pub target: Pos,
    pub document: Option<u8>,
    pub height: f32,
}
impl Pickup {
    pub fn from(&self, mut at: Pos) -> Pos {
        at[2] += self.height;
        at
    }
}
pub(super) fn approach(
    map: &nav::Map,
    sight: &SightLevel,
    at: Pos,
) -> Option<(usize, Pos, f32, Pos)> {
    let score = |p: Pos| {
        let dz = at[2] - p[2];
        if !(-28.0..=178.).contains(&dz) || (at[0] - p[0]).hypot(at[1] - p[1]) > world::USE {
            return None;
        }
        // Aim under a bench or over a display case, always on the same side of solid geometry.
        for up in [12., 3., 24., 0.] {
            let mut touch = at;
            touch[2] += up;
            for height in [74., 104., 45., 24., 120.] {
                let mut hand = p;
                hand[2] += height;
                let reach = distance(hand, touch);
                if reach <= world::USE && sight.clear(hand, touch) {
                    return Some(((reach + 0.38 * distance(p, at)) as i32, height, touch));
                }
            }
        }
        None
    };
    let (cell, spot) = map.locate(at);
    if !map.faces[cell].detached
        && let Some((_, height, touch)) = score(spot)
    {
        return Some((cell, spot, height, touch));
    }
    map.faces
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.corners.is_empty() && !f.detached)
        .flat_map(|(i, f)| {
            let p = f.project(at);
            [p, nav::mix(p, f.centre, 0.12), f.centre]
                .into_iter()
                .map(move |q| (i, q))
        })
        .filter_map(|(i, p)| {
            let (k, h, t) = score(p)?;
            Some((k, i, p, h, t))
        })
        .min_by_key(|e| e.0)
        .map(|(_, i, p, h, t)| (i, p, h, t))
}

// The original chest sets use the non-looping deathquick clip and hold
// its final pose. Keep their cover in place, including after a reload.
pub(super) fn empty_container(h: &Handle, id: i32, restore: bool) -> bool {
    if !h
        .on(id, |r, k, i| {
            if r.world.things[k].thing_type != 8 {
                return false;
            }
            r.world.things[k].flags |= i.codex.flag("NOHIGHLIGHT");
            true
        })
        .unwrap_or(false)
    {
        return false;
    }
    let ms = vtm_game::services::thing::Animation::play_motion(h, id, 121, false, 30.);
    if restore && ms >= 0 {
        h.on(id, |r, k, _| {
            if let Some(a) = r.anims[k].as_mut() {
                a.player
                    .update(ms as f32 * 0.001 + 0.1, &mut vtm_game::anim::player::Ignore);
            }
        });
    }
    true
}

impl Campaign {
    /// What this thing still holds, and what it is called.
    pub(super) fn left_in(&self, id: &str, hoard: Hoard) -> (&'static str, Vec<(Item, u16)>) {
        let label = hoard.label;
        let mut loot = match self.searched.get(id) {
            // A pre-armoury save with every old stack taken must stay empty.
            Some(taken) => hoard.remaining(taken, self.armoury.partial.iter().any(|p| p == id)),
            None => hoard.loot,
        };
        (self.relic_at(id, label, &mut loot), loot)
    }
}
impl Gate {
    pub(super) fn restore_chests(&self, h: &Handle) {
        let ids = h
            .run(|r, _| {
                r.world
                    .things
                    .iter()
                    .enumerate()
                    .filter(|(k, t)| {
                        !r.gone[*k]
                            && t.thing_type == 8
                            && (self.campaign.level().opened.contains(k)
                                || identity(t).is_some_and(|id| {
                                    self.campaign.searched.contains_key(&id)
                                        && !self.sites.iter().any(|s| s.key == *k && !s.used)
                                }))
                    })
                    .map(|(k, _)| r.guid(k))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for id in ids {
            empty_container(h, id, true);
        }
    }

    pub(super) fn bind_loot(&mut self, r: &mut Running) {
        if !self.campaign.city() {
            return;
        }
        let level = self.campaign.scene().0;
        let story: std::collections::BTreeSet<_> = self.sites.iter().map(|s| s.key).collect();
        let mut sight = None;
        for key in 0..r.world.things.len() {
            let t = &r.world.things[key];
            if r.gone[key] || !matches!(t.thing_type, 1 | 5 | 6 | 8) {
                continue;
            }
            let Some(id) = identity(t) else { continue };
            if story.contains(&key) {
                if t.thing_type == 8
                    && let Some(s) = self.sites.iter_mut().find(|s| {
                        s.key == key
                            && !s.used
                            && matches!(s.kind, SiteKind::Prague(prague::Visit::Event(_)))
                    })
                {
                    s.container = true;
                    let geo = sight.get_or_insert_with(|| SightLevel::new(&r.world.level));
                    if let Some((cell, at, height, target)) = approach(&self.map, geo, t.position) {
                        s.at = at;
                        s.cell = cell;
                        self.map.pickups.insert(
                            key,
                            Pickup {
                                id,
                                height,
                                target,
                                document: None,
                            },
                        );
                    }
                }
                continue;
            }
            // An emptied story chest has left the list of sites. It does not
            // come back as an ordinary one.
            if self.campaign.level().opened.contains(&key) {
                continue;
            }
            let progress = &self.campaign.journey.story;
            if t.tmpl == "anezkaletter" && !progress.city.visited {
                r.discard_thing(key);
                continue;
            }
            // The two offerings are inside the Monastery II altar until
            // the plate is pulled. Neither map nor mouse can take them early.
            let offerings = self.campaign.journey.room == prague::Room::Place(30)
                && matches!(key, 249 | 258)
                && !self.campaign.level().passages.contains(&0);
            let hidden = offerings || (t.tmpl == "invitationorsi" && !progress.vienna.invited);
            let relic = self.campaign.keepsake(&id);
            let Some(hoard) = contents(t, &id, &level, self.campaign.loot_seed, relic) else {
                continue;
            };
            let (name, loot) = self.campaign.left_in(&id, hoard);
            if loot.is_empty() && self.campaign.searched.contains_key(&id) {
                if t.thing_type != 8 {
                    r.discard_thing(key);
                }
                continue;
            }
            let geo = sight.get_or_insert_with(|| SightLevel::new(&r.world.level));
            let Some((cell, at, height, target)) = approach(&self.map, geo, t.position) else {
                continue;
            };
            self.map.pickups.insert(
                key,
                Pickup {
                    id,
                    height,
                    target,
                    document: document(t).map(|p| p.1),
                },
            );
            r.gone[key] = hidden;
            self.sites.push(Site {
                cell,
                at,
                stand: None,
                key,
                id: r.guid(key),
                container: t.thing_type == 8,
                kind: SiteKind::Loot,
                name,
                loot,
                used: hidden,
            });
        }
        self.relic_sites(r, &mut sight);
    }
}

#[cfg(test)]
pub(super) mod survey;

#[cfg(test)]
mod tests {
    use super::*;
    use prague::Room::*;
    #[test]
    fn armoury_partial_chests_survive_upgrade_and_reload() {
        use Item::*;
        let chest = || Hoard {
            label: "Chest",
            original: 2,
            loot: vec![(Silver, 6), (Arrow, 4), (Rain, 1)],
        };
        assert_eq!(chest().remaining(&[Silver], false), [(Arrow, 4), (Rain, 1)]);
        assert!(chest().remaining(&[Silver, Arrow], false).is_empty());
        assert_eq!(chest().remaining(&[Silver, Arrow], true), [(Rain, 1)]);
        assert_eq!(chest().remaining(&[Rain], true), [(Silver, 6), (Arrow, 4)]);
        assert!(chest().remaining(&[Rain, Silver, Arrow], false).is_empty());
    }
    #[test]
    #[ignore = "Scan the installed campaign in the separate VTM_DATA copy"]
    fn installed_loot() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&root)).unwrap();
        let mut supply = survey::Survey::default();
        let (mut n, mut misses, mut unique, mut nb) = (0, 0, Record::new(), 0);
        let mut keepsakes = std::collections::BTreeSet::new();
        for (room, level, scene) in prague::campaign_scenes() {
            let world = game
                .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
                .unwrap();
            let mut map = nav::Map::new(&world.level, 1, true);
            let sight = SightLevel::new(&world.level);
            let entrances = world.entrance_places();
            let mut origin = entrances
                .iter()
                .find(|e| e.order == 0)
                .or_else(|| entrances.first())
                .map(|e| e.position)
                .unwrap_or_else(|| panic!("No entry in {room:?}"));
            map.anchor(origin);
            origin = map.locate(origin).1;
            let mut tree = map.tree(origin);
            let markers = if let Place(i) = room {
                chronicle::visits(i)
            } else {
                &[]
            };
            let mut ids = std::collections::BTreeSet::new();
            for (key, t) in world.things.iter().enumerate() {
                if !matches!(t.thing_type, 1 | 5 | 6 | 8)
                    || t.thing_type != 8 && markers.iter().any(|m| m.0 == key)
                {
                    continue;
                }
                let Some(id) = identity(t) else { continue };
                // No extra piece is ever a ring.
                let ring = contents(t, &id, &level, 3, Item::Raven)
                    .is_some_and(|h| h.loot.contains(&(Item::Raven, 1)));
                if ring && !markers.iter().any(|m| m.0 == key) {
                    keepsakes.insert(id.clone());
                }
                let relic = deal::find(&id, 3);
                let Some(Hoard { loot, .. }) = contents(t, &id, &level, 3, relic) else {
                    assert!(
                        t.tmpl.ends_with("_nh") || t.tmpl.ends_with("_explode"),
                        "Unbound {room:?} {key} {}",
                        t.tmpl
                    );
                    continue;
                };
                assert_eq!(loot.is_empty(), document(t).is_some());
                if room == Shop && t.tmpl == "anezkaletter" {
                    continue;
                } // daytime, before the convent visit
                assert!(ids.insert(id.clone()), "Duplicate {id} in {room:?}");
                if t.thing_type == 8 {
                    nb += 1;
                }
                if !unique.contains_key(&id) {
                    supply.visit(t, &id, &level);
                }
                unique.insert(id, loot.iter().map(|l| l.0).collect());
                n += 1;
                let mut spot = approach(&map, &sight, t.position);
                if room == Place(38) && spot.is_none() {
                    for e in entrances
                        .iter()
                        .filter(|e| matches!(e.order, 0 | 2 | 10..=15))
                    {
                        map.anchor(e.position);
                        origin = map.locate(e.position).1;
                        tree = map.tree(origin);
                        spot = approach(&map, &sight, t.position);
                        if spot.is_some() {
                            break;
                        }
                    }
                }
                if let Some((cell, at, height, target)) = spot {
                    let hand = [at[0], at[1], at[2] + height];
                    assert!(sight.clear(hand, target) && distance(hand, target) <= world::USE);
                    if tree.cost[cell] == u32::MAX || map.route(&tree, origin, at).is_none() {
                        misses += 1;
                        eprintln!(
                            "ROUTE {room:?} {key} {} {cell} {at:?} from {origin:?}",
                            t.tmpl
                        );
                    }
                } else {
                    misses += 1;
                    let (idx, q) = map.locate(t.position);
                    eprintln!(
                        "MISS {room:?} {key} {} {:?} => {:?} det={}",
                        t.tmpl, t.position, q, map.faces[idx].detached
                    );
                }
            }
        }
        eprintln!(
            "LOOT {n} appearances inc {nb} containers, {} distinct ids, {misses} missing",
            unique.len()
        );
        assert!(
            valid(&unique),
            "{:?}",
            unique
                .iter()
                .find(|(k, v)| !valid(&Record::from([((*k).clone(), (*v).clone())])))
        );
        assert!(n >= 748 && nb >= 426 && unique.len() >= 734);
        assert_eq!(misses, 0);
        assert_eq!(keepsakes, deal::places().into_iter().collect());
        supply.report();
    }

    /// The fever died with the Middle Ages. Modern boxes and bottles hold blood
    /// instead.
    #[test]
    fn modern_nights_hold_no_antidote() {
        assert_eq!(provisions(false)[1], (Item::Remedy, 1));
        assert!(provisions(true).iter().all(|s| s.0 != Item::Remedy));
        for bottle in ["potiondisease", "potionpoison"] {
            let found = |modern| loose(bottle, modern, Item::Ring).unwrap();
            assert_eq!(found(false), ("Remedy", Item::Remedy, 1));
            assert_eq!(found(true), ("Vitae", Item::Flask, 1));
        }
    }
}
