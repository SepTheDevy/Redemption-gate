//! What is written on gear since edition 2. Whether it also comes true is
//! played in `trials`.
use super::super::tests::REGIONS;
use super::*;
use District::{London, Mines, Prague};
use inventory::forge::Quality;
use inventory::rewards::{mines, preview};
use std::collections::{HashMap, HashSet};
mod trials;

/// What chests and foes of this region hand out, and now and then a named find.
fn finds(region: District, n: u64) -> impl Iterator<Item = Piece> {
    (1..=n).map(move |k| {
        let roll = mix(k ^ 0x51_7e00);
        let item = match k % 5 {
            0 => inventory::finds::draw(roll, (k / 5 % 24) as usize),
            _ => region.equipment(roll),
        };
        Piece::roll(item, region, roll)
    })
}
/// Every kind of gear among them, and the two plain charms of the mines.
fn gear(region: District) -> Vec<Item> {
    let mut all = match region {
        Mines => vec![Item::Amulet, Item::Ring],
        _ => vec![],
    };
    for p in finds(region, 4000) {
        if !all.contains(&p.item) {
            all.push(p.item);
        }
    }
    all
}
/// One kind of gear for every list of triggers and gifts in this region.
fn hosts(region: District) -> Vec<Piece> {
    let mut all: Vec<Piece> = Vec::new();
    for item in gear(region) {
        let p = copies(item, region, Quality::Fine).next().unwrap();
        let same = |q: &Piece| {
            q.item.triggers() == item.triggers() && Gift::Brand.fits(*q) == Gift::Brand.fits(p)
        };
        if !all.iter().any(same) {
            all.push(p);
        }
    }
    all
}
/// Copies of this quality with neither curse nor bargain.
fn copies(item: Item, region: District, quality: Quality) -> impl Iterator<Item = Piece> {
    (1..)
        .map(move |n| Piece {
            quality,
            curse: None,
            ..Piece::roll(item, region, n)
        })
        .filter(|p| p.bargain().is_none())
}
fn lines(p: Piece) -> Vec<Rule> {
    p.inscriptions().collect()
}
fn stones(item: Item) -> impl Iterator<Item = Item> {
    let stones = Item::STONES.iter().copied();
    stones.filter(move |s| s.cut().is_some_and(|c| c.fits(item)))
}
/// Whether this trigger and this gift may stand on the piece at all.
fn legal(p: Piece, r: Rule) -> bool {
    p.cues().any(|c| c == r.cue) && p.gifts(r.gift.rare(), r.cue).any(|g| g == r.gift)
}

#[test]
fn every_trigger_of_every_slot_has_gifts_in_every_region() {
    for region in REGIONS {
        for item in gear(region) {
            let p = Piece::roll(item, region, 1);
            let cues: Vec<_> = p.cues().collect();
            let unlike: HashSet<_> = cues.iter().collect();
            assert!(
                cues.len() >= 8 && unlike.len() == cues.len(),
                "{region:?} {item:?} {cues:?}"
            );
            for cue in cues {
                for wonder in [false, true] {
                    let gift = p.gifts(wonder, cue).next();
                    assert!(gift.is_some(), "{region:?} {item:?} {cue:?} {wonder}");
                }
            }
        }
    }
}

#[test]
fn every_slot_in_every_region_can_carry_a_pair() {
    for region in REGIONS {
        for p in hosts(region) {
            // Two skills, a wonder that sets up, a wonder that pays.
            for (wonder, prize) in [(false, false), (true, false), (false, true)] {
                let gift = p.openers(wonder, prize).next();
                assert!(gift.is_some(), "{region:?} {:?} {wonder} {prize}", p.item);
            }
        }
    }
}

#[test]
fn the_first_line_of_a_pair_helps_the_second() {
    for region in REGIONS {
        for host in hosts(region) {
            let mut early = [0; 2];
            for quality in [Quality::Epic, Quality::Relic] {
                for p in copies(host.item, region, quality).take(40) {
                    let [a, b] = lines(p)[..] else {
                        panic!("{p:?} {:?}", lines(p))
                    };
                    assert!(p.paired() && p.inscription() == Some(a));
                    assert!(a.cue != b.cue && a.gift != b.gift, "{p:?} {a:?} {b:?}");
                    assert!(p.links(a.gift).contains(&b.cue), "{p:?} {a:?} {b:?}");
                    assert!(legal(p, a) && legal(p, b), "{p:?} {a:?} {b:?}");
                    // These two would need something to clear just then.
                    assert!(!matches!(b.gift, Gift::Set | Gift::Courage));
                    match [a, b].map(|r| r.gift.rare()) {
                        [false, false] => assert_eq!(quality, Quality::Epic),
                        [true, true] => panic!("{p:?} {a:?} {b:?}"),
                        [first, _] => {
                            assert_eq!(quality, Quality::Relic);
                            early[usize::from(first)] += 1;
                        }
                    }
                }
            }
            assert!(early.iter().all(|&n| n > 8), "{:?} {early:?}", host.item);
        }
    }
}

#[test]
fn quality_decides_how_much_is_written() {
    // Nothing, a skill, a wonder, a pair.
    let count = |item, quality, socket: bool| {
        let mut n = [0; 4];
        let all = copies(item, Prague, quality).filter(|p| (p.slots > 0) == socket);
        for p in all.take(2000) {
            n[match lines(p)[..] {
                [] => 0,
                [r] => 1 + usize::from(r.gift.rare()),
                _ => 3,
            }] += 1;
        }
        n
    };
    for item in [Item::Sword, Item::Mail] {
        let [nothing, skill, ..] = count(item, Quality::Common, true);
        assert!((700..820).contains(&skill), "{item:?} {skill}");
        assert_eq!(nothing + skill, 2000);
        assert_eq!(count(item, Quality::Common, false), [0, 2000, 0, 0]);
        for socket in [false, true] {
            assert_eq!(count(item, Quality::Fine, socket), [0, 2000, 0, 0]);
            let [nothing, skill, wonder, pair] = count(item, Quality::Rare, socket);
            assert_eq!((nothing, skill + wonder, pair), (0, 2000, 0));
            assert!((610..725).contains(&wonder), "{item:?} {wonder}");
        }
    }
    // A pair is slow to write, so fewer of them have to do.
    for quality in [Quality::Epic, Quality::Relic] {
        assert!(
            copies(Item::Sword, Prague, quality)
                .take(100)
                .all(Piece::paired)
        );
    }
}

#[test]
fn no_find_is_blank() {
    for region in REGIONS {
        let mut bargains = 0;
        for p in finds(region, 4000) {
            let own = lines(p).len();
            if p.bargain().is_some() {
                // The price stands where the line would be. All else stays.
                assert_eq!(own, 0, "{p:?}");
                bargains += 1;
            } else {
                assert!(own > 0 || p.slots > 0, "{p:?}");
            }
        }
        assert_eq!(bargains > 0, region != Mines, "{region:?} {bargains}");
    }
    // Where it is cramped already nothing else can make up for a missing line.
    for item in [Item::Amulet, Item::Ring] {
        for n in 1..400 {
            let p = Piece::roll(item, Mines, n);
            assert!(p.slots == 0 && p.inscription().is_some(), "{p:?}");
        }
    }
}

#[test]
fn every_trigger_in_the_list_is_as_likely_as_the_next() {
    for (item, region) in [(Item::Boots, Prague), (Item::Sword, Mines)] {
        let p = Piece::roll(item, region, 1);
        let kinds = p.cues().count();
        let mut seen = HashMap::new();
        for seed in 1..=1000 * kinds as u64 {
            *seen.entry(p.line(false, seed).unwrap().cue).or_insert(0) += 1;
        }
        assert_eq!(seen.len(), kinds);
        assert!(seen.values().all(|n| (880..1120).contains(n)), "{seen:?}");
    }
}

#[test]
fn the_spheres_of_the_region_come_up_three_times_as_often() {
    for region in REGIONS {
        let item = if region.modern() {
            Item::Pistol
        } else {
            Item::Bow
        };
        let p = Piece::roll(item, region, 1);
        let home = |g: Gift| region.spheres().contains(&g.sphere());
        for wonder in [false, true] {
            let (mut due, mut seen) = (0., 0.);
            for seed in 1..=3000 {
                let r = p.line(wonder, seed).unwrap();
                let (near, far): (Vec<_>, Vec<_>) = p.gifts(wonder, r.cue).partition(|&g| home(g));
                let near = 3. * near.len() as f32;
                due += near / (near + far.len() as f32);
                seen += f32::from(home(r.gift));
            }
            assert!(
                due > 900. && (seen - due).abs() < 90.,
                "{region:?} {seen} {due}"
            );
        }
    }
}

#[test]
fn a_stone_never_repeats_a_line_and_always_brings_one() {
    for region in REGIONS {
        for host in hosts(region) {
            // Whatever two lines take away, one gift of the colour is left.
            for stone in stones(host.item) {
                let left = style(stone.cut().unwrap().family)
                    .into_iter()
                    .filter(|g| {
                        g.fits(host) && g.serves(region) && host.cues().any(|c| host.joins(c, *g))
                    })
                    .count();
                assert!(left > 2, "{region:?} {:?} {stone:?}", host.item);
            }
            for quality in [Quality::Fine, Quality::Epic, Quality::Relic] {
                for (n, p) in copies(host.item, region, quality).take(10).enumerate() {
                    let own = lines(p);
                    for stone in stones(host.item).skip(n % 7).step_by(7) {
                        let r = p.setting(stone).unwrap();
                        assert!(own.iter().all(|x| x.gift != r.gift), "{p:?} {stone:?}");
                        assert!(legal(p, r), "{p:?} {stone:?} {r:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_fitted_stone_brings_the_line_it_promised() {
    let pair = copies(Item::Mail, Prague, Quality::Epic).find(|p| p.slots > 1);
    let bound = (1..)
        .map(|n| Piece::roll(Item::Mail, Prague, n))
        .find(|p| p.bargain().is_some() && p.slots > 1);
    for p in [pair, bound].map(Option::unwrap) {
        let mut b = inventory::Bag::empty();
        b.add(p.item, 1);
        b.pieces.0.push(p);
        let mut due: Vec<_> = lines(p).into_iter().map(|r| (None, r)).collect();
        for stone in [Item::Sacrament, Item::Thorn] {
            let promised = p.setting(stone).unwrap();
            assert_eq!(b.pieces.0[0].setting(stone), Some(promised));
            b.add(stone, 1);
            assert!(b.socket(p.mark, stone));
            due.push((Some(stone), promised));
            let now: Vec<_> = b.pieces.0[0].rules().collect();
            let bond = b.pieces.0[0].bond().map(|r| (None, r));
            assert!(due.iter().chain(&bond).all(|r| now.contains(r)), "{now:?}");
            assert_eq!(now.len(), due.len() + usize::from(bond.is_some()));
            assert_eq!(b.pieces.0[0].bargain(), p.bargain());
        }
    }
}

#[test]
fn a_find_with_a_name_can_carry_a_bargain() {
    let p = REGIONS
        .into_iter()
        .flat_map(|r| finds(r, 4000))
        .find(|p| p.item.trade().is_some() && p.bargain().is_some())
        .unwrap();
    assert!(p.inscription().is_none() && !p.item.woken());
    // The bonus in its name is the item's own and stays.
    assert_eq!(p.rules().count(), 0);
}

#[test]
fn gear_with_a_rule_of_its_own_still_carries_a_line() {
    for region in REGIONS {
        for item in gear(region).into_iter().filter(|i| i.woken()) {
            for n in 1..200 {
                let p = Piece::roll(item, region, n);
                assert!(p.bargain().is_none(), "{p:?}");
                assert!(p.slots > 0 || p.inscription().is_some(), "{p:?}");
            }
        }
    }
}

#[test]
fn a_named_relic_and_loose_things_carry_no_line() {
    for edition in [0, 1, inventory::pieces::EDITION] {
        for &item in Item::RELICS.iter().chain(&[Item::Arrow, Item::Thorn]) {
            for region in REGIONS {
                let p = Piece {
                    edition,
                    ..Piece::roll(item, region, 5)
                };
                assert_eq!(p.written(), [None; 2], "{item:?}");
            }
        }
    }
}

#[test]
fn old_and_new_copies_of_one_mark_keep_to_their_own_rules() {
    let mut changed = 0;
    for p in finds(London, 600) {
        let old = Piece { edition: 0, ..p };
        assert_eq!(old.written(), [old.old_line(), None]);
        assert!(old.bargain().is_none());
        changed += usize::from(old.written() != p.written());
        // Only the writing differs. The rest was rolled before either.
        assert_eq!(
            (old.stats, old.slots, old.curse),
            (p.stats, p.slots, p.curse)
        );
    }
    assert!(changed > 500, "{changed}");
}

#[test]
fn the_very_first_chest_shows_the_line_it_hands_out() {
    const FIRST: &str = "p1_sim1#126";
    let (mut bare, mut lined) = (0, 0);
    for seed in 1..=300 {
        let mut c = Campaign::default().with_finds(seed);
        assert_eq!(c.pickup_source(None, 126), FIRST);
        let mut loot = Vec::new();
        mines(c.loot_seed, 1, 126, "container_barrel1", &mut loot);
        let gear = loot.iter().find(|(i, _)| i.slot().is_some()).unwrap().0;
        let stone = loot.iter().find(|(i, _)| i.is_stone()).unwrap().0;
        let shown = c.fresh_piece(FIRST, gear).unwrap();
        c.receive(FIRST, gear, 1);
        c.bag.add(stone, 1);
        let got = c.bag.by_mark(shown.mark).unwrap();
        assert_eq!(got, shown);
        // The piece has a socket for the stone beside it, and the stone a line.
        let promised = got.setting(stone).unwrap();
        assert!(c.bag.socket(got.mark, stone), "{got:?} {stone:?}");
        let now = c.bag.by_mark(got.mark).unwrap();
        assert!(now.rules().any(|r| r == (Some(stone), promised)));
        assert_eq!(lines(now), lines(got));
        // The socket every first find gets decides whether it needs a line.
        if got.inscription().is_some() {
            lined += 1;
        } else {
            assert_eq!(got.quality, Quality::Common);
            bare += 1;
        }
    }
    assert!(bare > 60 && lined > 60, "{bare} {lined}");
}

#[test]
fn the_sword_beside_the_bed_never_holds_a_bargain() {
    let id = "p1_cnvt@heirloom/60";
    let mut spared = 0;
    for seed in 1..=1500 {
        let p = preview(seed, id, Item::Sword).unwrap();
        assert_eq!(preview(seed, id, Item::Sword), Some(p));
        assert!(p.curse.is_none() && p.bargain().is_none());
        assert!(p.slots > 0 || p.inscription().is_some());
        let rolled = Piece::roll(Item::Sword, Prague, inventory::forge::source(seed, id));
        assert_eq!(
            (p.quality, p.slots, p.stats),
            (rolled.quality, rolled.slots, rolled.stats)
        );
        spared += usize::from(p.mark != rolled.mark);
    }
    assert!((10..200).contains(&spared), "{spared}");
}

#[test]
fn a_shop_sells_the_lines_it_shows() {
    let mut c = Campaign::default().with_finds(5);
    let mut marks = HashSet::new();
    let mut pairs = 0;
    for _ in 0..60 {
        let shown = c.shop_piece(Item::Mail).unwrap();
        assert!(marks.insert(shown.mark));
        pairs += usize::from(shown.paired());
        c.bag.add(Item::Mail, 1);
        c.bought(Item::Mail);
        assert_eq!(c.bag.pieces.0.last(), Some(&shown));
    }
    assert!(pairs > 0 && c.bag.valid() && c.unique_pieces());
}

#[test]
fn a_chest_left_half_full_in_an_old_save_gives_what_it_shows() {
    let mut c = Campaign::default().with_finds(8);
    let (site, item) = ("p1_sim2#40", Item::Helm);
    c.receive(site, item, 1);
    let old = c.bag.pieces.0.last_mut().unwrap();
    old.edition = 0;
    let old = *old;
    // An old save knows nothing of editions.
    let saved = serde_json::to_string(&c).unwrap();
    assert!(!saved.contains("edition"));
    let mut c: Campaign = serde_json::from_str(&saved).unwrap();
    let shown = c.fresh_piece(site, item).unwrap();
    assert!(shown.mark != old.mark && shown.edition > 0);
    assert!(shown.slots > 0 || shown.inscription().is_some());
    c.receive(site, item, 1);
    assert_eq!(c.bag.by_mark(shown.mark), Some(shown));
    let kept = c.bag.by_mark(old.mark).unwrap();
    assert_eq!((kept, kept.written()), (old, [old.old_line(), None]));
    // Both editions side by side survive the next save.
    let saved = serde_json::to_string(&c).unwrap();
    let again: Campaign = serde_json::from_str(&saved).unwrap();
    assert_eq!(again.bag.pieces, c.bag.pieces);
    assert!(again.bag.valid());
}

/// Prints how much is written on gear, region by region.
#[test]
#[ignore = "prints a table"]
fn measure_a_hundred_thousand_finds_in_every_region() {
    let share = |n: u32| f64::from(n) / 1000.;
    println!("region  nothing  socket-only  one-line  pair  bargain  wonder");
    for region in REGIONS {
        // blank, only a socket, one line, two lines, a bargain, a wonder
        let mut n = [0_u32; 6];
        let mut cues: HashMap<u8, HashMap<Cue, u32>> = HashMap::new();
        let mut gifts: HashMap<Gift, u32> = HashMap::new();
        let mut tally = |p: Piece| {
            for r in p.inscriptions() {
                let slot = p.item.slot().unwrap() as u8;
                *cues.entry(slot).or_default().entry(r.cue).or_default() += 1;
                *gifts.entry(r.gift).or_default() += 1;
            }
        };
        for k in 1..=100_000 {
            let roll = mix(k ^ 0x9ab1e);
            let p = Piece::roll(region.equipment(roll), region, roll);
            let own = lines(p);
            n[match own.len() {
                _ if p.bargain().is_some() => 4,
                0 if p.slots == 0 => 0,
                0 => 1,
                1 => 2,
                _ => 3,
            }] += 1;
            n[5] += u32::from(own.iter().any(|r| r.gift.rare()));
            tally(p);
        }
        // Nobody drops a ring or an amulet. They are the named finds.
        for k in 1..=60_000 {
            let roll = mix(k ^ 0x5ab1e);
            let item = inventory::finds::draw(roll, (k % 24) as usize);
            if matches!(item.slot(), Some(Slot::Neck | Slot::Ring)) {
                tally(Piece::roll(item, region, roll));
            }
        }
        println!("{region:?} {:?}", n.map(share));
        for slot in inventory::Slot::ALL {
            let Some(seen) = cues.get(&(slot as u8)) else {
                continue;
            };
            let all: u32 = seen.values().sum();
            let mut seen: Vec<_> = seen.iter().collect();
            seen.sort_by_key(|&(c, n)| (std::cmp::Reverse(*n), *c as u8));
            let top: Vec<_> = seen
                .iter()
                .take(10)
                .map(|(c, n)| format!("{c:?} {:.1}", 100. * f64::from(**n) / f64::from(all)))
                .collect();
            println!("  {slot:?} ({}): {}", seen.len(), top.join(", "));
        }
        let mut gifts: Vec<_> = gifts.into_iter().collect();
        gifts.sort_by_key(|&(g, n)| (std::cmp::Reverse(n), g as u8));
        println!("  gifts: {gifts:?}");
    }
}
