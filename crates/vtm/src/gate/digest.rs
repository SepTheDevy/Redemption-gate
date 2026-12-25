//! What the world gives, written down before and after a change.
//!
//! Loot never draws from the dice of a fight, so all of it can be listed. A
//! line holds one place, what one run finds there in plain words, and a
//! checksum of what many runs find. Write one file per version and compare:
//!
//!     VTM_PROOF_OUT=<folder>/before.txt <old tests> loot_digests --ignored
//!     VTM_PROOF_OUT=<folder>/after.txt  <new tests> loot_digests --ignored
//!     diff <folder>/before.txt <folder>/after.txt
//!
//! `turns/arena/proof.rs` does the same for whole fights and shares [`Sum`]
//! and [`plain`].
use super::*;
use inventory::{forge::mix, rewards};
use prague::{Room, Visit};
use serde_json::Value;
use std::fmt::{Debug, Write};
use std::path::{Path, PathBuf};

/// The items of the version that wrote the first of these files. Items that
/// come later must not move any of them.
const FIRST_ITEMS: usize = 175;

/// A copy as it looked before it had an edition. The rules it reads from the
/// newer tables are none of what this file compares.
#[allow(dead_code)]
#[derive(Debug)]
pub(super) struct Piece {
    item: Item,
    district: inventory::District,
    mark: u64,
    quality: inventory::forge::Quality,
    stats: [Option<inventory::affix::Line>; 5],
    curse: Option<inventory::affix::Curse>,
    slots: u8,
    stones: [Option<Item>; 4],
    worn: bool,
}
pub(super) fn bare(p: inventory::Piece) -> Piece {
    Piece {
        item: p.item,
        district: p.district,
        mark: p.mark,
        quality: p.quality,
        stats: p.stats,
        curse: p.curse,
        slots: p.slots,
        stones: p.stones,
        worn: p.worn,
    }
}

/// Spelled out, because the standard hasher may change with the compiler.
pub(super) struct Sum(pub u64);
impl Sum {
    pub(super) fn add(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    pub(super) fn say(&mut self, v: impl Debug) {
        write!(self, "{v:?};").unwrap();
    }
}
impl Write for Sum {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for part in s.as_bytes().chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.add(u64::from_le_bytes(word));
        }
        Ok(())
    }
}

/// The path in an environment variable. `cargo test` starts in the folder of
/// the crate, so a relative one counts from the project folder instead.
pub(super) fn place(name: &str) -> Option<PathBuf> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    std::env::var_os(name).map(|path| project.join(path))
}

/// A state as a save holds it, without the empty places of later items and
/// without the edition of the gear. A list of counts is only longer in a newer
/// version, not different.
pub(super) fn plain(state: impl serde::Serialize) -> String {
    fn trim(v: &mut Value) {
        match v {
            Value::Array(list) => {
                if list.len() > FIRST_ITEMS && list.iter().all(Value::is_u64) {
                    let used = list.iter().rposition(|n| n.as_u64() != Some(0));
                    list.truncate(used.map_or(0, |i| i + 1).max(FIRST_ITEMS));
                }
                list.iter_mut().for_each(trim);
            }
            Value::Object(map) => {
                map.remove("edition");
                map.values_mut().for_each(trim);
            }
            _ => (),
        }
    }
    let mut v = serde_json::to_value(state).unwrap();
    trim(&mut v);
    v.to_string()
}

/// A fighter as it looked before there were named relics. Their entry is left
/// out while it is empty. `Sum` counts every single write, so it goes over the
/// writes and not over the finished text.
fn fighter(sum: &mut Sum, f: Fighter) {
    #[derive(Default)]
    struct Writes(Vec<String>);
    impl Write for Writes {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.push(s.to_owned());
            Ok(())
        }
    }
    let writes = |v: &dyn Debug| {
        let mut w = Writes::default();
        write!(w, "{v:?}").unwrap();
        w.0
    };
    let mut none = [", ", "relic", ": "].map(str::to_owned).to_vec();
    none.extend(writes(&vtm_game::rpg::dark_ages::Relic::NONE));
    let mut all = writes(&f);
    if let Some(at) = all.windows(none.len()).position(|w| w == none) {
        all.drain(at..at + none.len());
    }
    for s in all.iter().map(String::as_str).chain([";"]) {
        sum.write_str(s).unwrap();
    }
}

fn first_items() -> impl Iterator<Item = Item> {
    Item::ALL.iter().copied().take(FIRST_ITEMS)
}

/// Every object of the mines that can hold something.
const PROPS: [&str; 17] = [
    "potionminorhealth",
    "potionhealth",
    "potionmajorhealth",
    "potiondisease",
    "silvercoins",
    "silvercoinsstack",
    "goldbag",
    "holywater",
    "stake",
    "torchu",
    "shield",
    "container_fancychest",
    "container_smallchest",
    "fleshchest_md",
    "container_barrel1",
    "container_barrel2",
    "crate",
];

/// Any object of any name in any place of the mines.
fn mines(runs: u64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut c = Campaign::default();
    for floor in 1..=3 {
        c.floor = floor;
        for name in PROPS {
            let mut sum = Sum(0);
            let mut first = Vec::new();
            for key in 0..420 {
                let source = c.pickup_source(None, key);
                for seed in 1..=runs {
                    let mut loot = inventory::contents(floor, key, name, seed);
                    if loot.len() > 1 {
                        rewards::mines(seed, floor, key, name, &mut loot);
                    }
                    for &(i, n) in &loot {
                        sum.say((i, n, rewards::preview(seed, &source, i).map(bare)));
                    }
                    if key == 126 && seed == 3 {
                        first = loot;
                    }
                }
            }
            lines.push(format!("mines {floor} {name} {first:?} {:016x}", sum.0));
        }
    }
    lines
}

/// What falls from the defeated and what the story puts into its chests, with
/// everything found so far still in the bag.
fn trophies(runs: u64) -> Vec<String> {
    let rooms = prague::campaign_scenes().map(|(room, ..)| (0, room));
    (1..=3)
        .map(|floor| (floor, Room::Mines))
        .chain(rooms)
        .map(|(floor, room)| {
            let mut sum = Sum(0);
            let mut first = Vec::new();
            for seed in 1..=runs {
                let mut c = Campaign::default().with_finds(seed);
                c.journey.room = room;
                if floor > 0 {
                    c.floor = floor;
                }
                let mut names = Vec::new();
                for key in 0..40 {
                    names.push(c.spoils(key, key % 5 == 0));
                    names.push(c.cache_bonus(key));
                }
                c.take_heirloom(1);
                sum.say(&names);
                write!(sum, "{}", plain(&c.bag)).unwrap();
                if seed == 3 {
                    first = names.into_iter().flatten().take(6).collect();
                }
            }
            format!("trophies {floor} {room:?} {first:?} {:016x}", sum.0)
        })
        .collect()
}

const SHOPS: [Room; 10] = [
    Room::Shop,
    Room::Smithy,
    Room::Place(13),
    Room::Place(16),
    Room::Place(47),
    Room::Place(56),
    Room::Place(79),
    Room::Place(90),
    Room::Place(91),
    Room::Place(109),
];
const SELLERS: [Visit; 7] = [
    Visit::Smith,
    Visit::Unorna,
    Visit::Event(33),
    Visit::Event(45),
    Visit::Event(53),
    Visit::Event(55),
    Visit::Event(65),
];

/// Every seller in every shop. A rich customer who owns one of everything
/// buys each row twice and sells each row twice.
fn shops(runs: u64) -> Vec<String> {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut lines = Vec::new();
    let mut moved = 0;
    for room in SHOPS.into_iter().chain([Room::Place(111)]) {
        for v in SELLERS {
            let mut sum = Sum(0);
            let mut first = Vec::new();
            for (seed, kind) in (1..=runs).flat_map(|s| (0..16).map(move |k| (s, k))) {
                let mut c = Campaign::default().with_finds(seed);
                c.journey.room = room;
                c.bag.add(Item::Gold, 200);
                if kind & 1 > 0 {
                    c.journey.story.hex.met = true;
                    c.journey.vitae = Some(vitae::Vitae::christof(true));
                }
                if kind & 2 > 0 {
                    c.floors[2].defeated.push(43);
                }
                if kind & 4 > 0 {
                    for i in first_items() {
                        c.bag.add(i, 1);
                    }
                }
                let mut g = Gate::new(seed, c, None);
                g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
                g.story.market_ammo = kind & 8 > 0;
                let show = |sum: &mut Sum, g: &Gate| {
                    sum.say((g.stock(v), g.unique(v)));
                    for (i, n, price) in g.rows(v) {
                        let copy = g.campaign.shop_piece(i).map(bare);
                        sum.say((i, n, price, g.in_stock(v, i), copy));
                    }
                };
                show(&mut sum, &g);
                if seed == 3 && kind == 0 {
                    first = g.stock(v);
                }
                for turn in 0..32 {
                    let before = g.campaign.bag.clone();
                    g.story.shop = Some(v);
                    let deal = Action::Trade(turn / 4, turn % 4 > 1);
                    g.scene_tick(&h, 0, Some(deal));
                    moved += u32::from(g.campaign.bag != before);
                    sum.say(&g.note);
                }
                show(&mut sum, &g);
                write!(sum, "{}", plain(&g.campaign)).unwrap();
            }
            lines.push(format!("shop {room:?} {v:?} {first:?} {:016x}", sum.0));
        }
    }
    assert!(moved > 10_000, "only {moved} trades went through");
    lines
}

/// What an item is and what its rolled copies promise.
fn table(runs: u64) -> Vec<String> {
    use inventory::District as D;
    first_items()
        .map(|i| {
            let mut sum = Sum(0);
            sum.say((i.name(), i.icon(), i.slot(), i.weight(), i.note()));
            sum.say((i.description(false), i.description(true), i.trade()));
            sum.say((i.cut().is_some(), i.is_scroll(), i.rounds(), i.tint()));
            sum.say((i.class(), i.template(), i.category()));
            sum.say((i.healing(), i.capacity(), i.slot().map(|s| s as usize)));
            for area in [
                D::Mines,
                D::Prague,
                D::Vienna,
                D::Castle,
                D::London,
                D::NewYork,
            ] {
                for n in (1..=runs).filter(|_| i.slot().is_some()) {
                    let mut p = inventory::Piece::roll(i, area, mix(n));
                    p.edition = 0;
                    sum.say((bare(p), p.summary(), p.lines()));
                    for (stone, rule) in p.rules() {
                        sum.say((stone, rule.kind(), rule.text()));
                    }
                }
            }
            format!("item {i:?} {:016x}", sum.0)
        })
        .collect()
}

/// Every pair of things to wear, put on one after the other.
fn outfits() -> Vec<String> {
    let gear = || first_items().filter(|i| i.slot().is_some());
    gear()
        .map(|a| {
            let mut sum = Sum(0);
            for b in gear() {
                let mut c = Campaign::default();
                for i in [a, b] {
                    if c.bag.count(i) == 0 {
                        c.bag.add(i, 1);
                    }
                    if !c.bag.worn(i) {
                        c.bag.equip(i);
                    }
                }
                for dual in [false, true] {
                    c.bag.dual = dual && c.bag.dagger_fits();
                    sum.say((c.bag.dual, c.bag.valid(), c.bag.weight_tenths()));
                    fighter(&mut sum, Gate::equipped_fighter(&c, 0));
                }
                write!(sum, "{}", plain(&c.bag)).unwrap();
            }
            format!("outfit {a:?} {:016x}", sum.0)
        })
        .collect()
}

#[test]
#[ignore = "uses the local game archives"]
fn loot_digests() {
    // A wrong path stops here, before it costs any time.
    let out = place("VTM_PROOF_OUT").map(|path| {
        std::fs::File::create(&path)
            .unwrap_or_else(|e| panic!("VTM_PROOF_OUT: {}: {e}", path.display()))
    });
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut game = Install::open(Path::new(&root)).unwrap();
    let mut lines = salvage::survey::ledger(&mut game, 128);
    assert!(lines.len() >= 748, "{}", lines.len());
    lines.extend(mines(32));
    lines.extend(trophies(16));
    lines.extend(shops(6));
    lines.extend(table(40));
    lines.extend(outfits());
    let text = lines.join("\n") + "\n";
    match out {
        Some(mut file) => std::io::Write::write_all(&mut file, text.as_bytes()).unwrap(),
        None => print!("{text}"),
    }
}

/// The comparison is worth nothing if a list of counts that only got longer
/// changes the sum, or if one that holds something new does not.
#[test]
fn a_plain_state_ignores_only_empty_places_at_the_end() {
    let state = |n: usize, at: usize| {
        let mut counts = vec![0; n];
        counts[at] = 1;
        plain((counts, [0, 0, 1, 0]))
    };
    let old = state(FIRST_ITEMS, 4);
    assert_eq!(state(FIRST_ITEMS + 8, 4), old);
    assert_ne!(state(FIRST_ITEMS + 8, 5), old);
    assert_ne!(state(FIRST_ITEMS + 8, FIRST_ITEMS + 2), old);
    assert!(old.ends_with("[0,0,1,0]]"));
}
