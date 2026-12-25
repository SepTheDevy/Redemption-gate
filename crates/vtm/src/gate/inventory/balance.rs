//! Matched combat trials and distribution checks for the campaign armoury.
//! No save in the user's game directory is read or changed by these tests.
use super::{Bag, District, Item, Piece, forge::mix};
use crate::gate::*;
use Item::*;
use vtm_game::rpg::dark_ages::{Damage, Edge, strike};

fn measure(mut f: Fighter, attack: Attack, g: &mut Gate) -> [u32; 3] {
    let mut total = [0; 3];
    for j in 0..1_000 {
        g.rng = mix(j + 91);
        f.mods.kit.beat = (j % 5) as u8;
        f.mods.kit.first = j % 5 == 0;
        let mut a = f;
        let mut d = KNIGHT;
        d.double_health = f.double_health;
        d.armor = 2;
        let hit = strike(&mut a, &mut d, Defense::Dodge(0), attack, || g.die());
        total[0] += u32::from(hit.connected);
        total[1] += u32::from(hit.lost);
        g.rng = mix(j + 8_412);
        let mut opponent = KNIGHT;
        let mut defend = f;
        let defense = if f.can_parry() {
            Defense::Parry(0)
        } else {
            Defense::Dodge(0)
        };
        let counter = strike(&mut opponent, &mut defend, defense, Attack::Strike, || {
            g.die()
        });
        total[2] += u32::from(counter.lost);
    }
    total
}

fn build(c: &mut Campaign, g: &mut Gate) {
    use Person::*;
    let (main, body, gems, attack) = match c.party.lead {
        Christof => (Sword, Quilted, [Thorn, Fencer], Attack::Strike),
        Wilhem => (Halberd, Plate, [Cinder, Executioner], Attack::Great),
        Serena => (Bow, Pilgrim, [Fletching, Hawk], Attack::Shot),
        Erik => (Axe, Splint, [Harvest, Vine], Attack::Punch),
        Pink => (
            Compact,
            Flak,
            [Rush, BlackIce],
            Gun::Compact.shot(FireMode::Burst),
        ),
        Lily => (
            Pistol,
            Oilskin,
            [Glasswing, Prism],
            Gun::Pistol.shot(FireMode::Single),
        ),
        Samuel => (Sword, Tactical, [Quill, Razor], Attack::Bypass),
    };
    let district = if matches!(c.party.lead, Christof | Wilhem | Serena | Erik) {
        District::Vienna
    } else {
        District::NewYork
    };
    let mut plain = Bag::empty();
    for i in [Boots, Helm, main, body] {
        plain.add(i, 1);
        assert!(plain.equip(i));
    }
    if c.party.lead == Christof {
        plain.add(Shield, 1);
        assert!(plain.equip(Shield));
    }
    if c.party.lead == Erik {
        plain.sheathed = true;
    }
    let mut full = plain.clone();
    for i in [Boots, Helm, main, body] {
        let p = (1..=10_000)
            .map(|n| Piece::roll(i, district, n))
            .find(|p| p.curse.is_none() && (i != body || p.slots >= 2))
            .unwrap();
        full.pieces.0.push(Piece { worn: true, ..p });
        if i == body {
            for gem in gems {
                full.add(gem, 1);
                assert!(full.socket(p.mark, gem));
            }
        }
    }
    assert!(full.valid());
    for double in [false, true] {
        c.double_health = double;
        let base = Gate::fighter_with_gear(c, &plain, 0);
        let dressed = Gate::fighter_with_gear(c, &full, 0);
        let mut better = false;
        for beat in 0..5 {
            let mut a = base;
            let mut b = dressed;
            a.mods.kit.beat = beat;
            b.mods.kit.beat = beat;
            assert!(b.attack_gear(attack).abs() <= 2);
            let d = if a.can_parry() {
                Defense::Parry(0)
            } else {
                Defense::Dodge(0)
            };
            assert!(b.defense_gear(d).abs() <= 2);
            assert!(b.movement() - a.movement() <= 2.);
            assert!(attack.base_damage(b).abs_diff(attack.base_damage(a)) <= 1);
            assert!(
                a.soak(Damage::Lethal, 0, false)
                    .abs_diff(b.soak(Damage::Lethal, 0, false))
                    <= 1
            );
            better |= b.attack_pool(attack) > a.attack_pool(attack)
                || b.defense_pool(d) > a.defense_pool(d)
                || attack.base_damage(b) > attack.base_damage(a)
                || attack.piercing(b) > attack.piercing(a);
        }
        let a = measure(base, attack, g);
        let b = measure(dressed, attack, g);
        println!("Matched {:?} double={double} {a:?} -> {b:?}", c.party.lead);
        assert!(
            better && a != b && (b[0] > a[0] || b[1] > a[1] || b[2] < a[2]),
            "{:?} {attack:?}",
            c.party.lead
        );
    }
}

#[test]
fn armoury_matched_fights_for_all_seven_characters() {
    let mut seen = std::collections::BTreeSet::new();
    let mut g = Gate::new(1, Campaign::default(), None);
    for last in [Person::Erik, Person::Samuel] {
        let c = turns::story(|c| c.party.has(last));
        for j in 0..=c.party.others.len() {
            let mut hero = c.sheet(j);
            if seen.insert(hero.party.lead) {
                build(&mut hero, &mut g);
            }
        }
    }
    assert_eq!(seen.len(), 7);
}

#[test]
fn armoury_gear_rolls_do_not_change_initiative_rng_or_combat_clock() {
    let mut g = Gate::new(1, Campaign::default().with_finds(98), None);
    g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
    let before = (g.campaign.rounds, g.rng);
    for n in 0..100 {
        let i = District::Prague.equipment(n);
        g.campaign.receive(&format!("p1_mon1#{n}"), i, 1);
        let p = *g.campaign.bag.pieces.0.last().unwrap();
        g.compare_copy(i, Some(p));
        g.campaign.bag.wear_piece(p.mark);
    }
    assert_eq!(before, (g.campaign.rounds, g.rng));
    assert!(g.campaign.bag.valid());
    let f = Gate::equipped_fighter(&g.campaign, 0);
    assert_eq!(f.movement(), 0.);
    assert!(f.mods.kit.value(Edge::Quick).abs() <= 2);
}

#[test]
fn armoury_combat_only_allows_inspection_and_does_not_spend() {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
    for phase in [
        Phase::Player,
        Phase::Ally,
        Phase::Enemy,
        Phase::React,
        Phase::Resolve,
        Phase::Defeat,
    ] {
        g.phase = phase;
        g.open_bench(None);
        assert!(!g.bench_ready());
    }
    g.phase = Phase::Explore;
    g.rules.stepping = true;
    assert!(!g.bench_ready());
}

#[test]
fn armoury_recut_takes_only_loose_copies_and_never_skips_an_era() {
    let mut c = Campaign::default().with_finds(139);
    c.bag.add(Boots, 1);
    c.bag.pieces.0.push(Piece::example(Boots, 18, Vine));
    c.bag.add(Vine, 5);
    c.stash[Vine as usize] = 3;
    assert!(c.recipe(Vine).is_err());
    c.journey.room = prague::Room::Place(29);
    let preview = c.recipe(Vine).unwrap();
    let snap = c.clone();
    assert!(c.recut(Vine, Hawk).is_err());
    assert_eq!(snap, c);
    c.recut(Vine, preview).unwrap();
    assert_eq!(c.bag.count(Vine), 0);
    assert_eq!(c.stash[Vine as usize], 3);
    assert_eq!(c.bag.by_mark(18).unwrap().stones[0], Some(Vine));
    assert_eq!(c.bag.count(preview), 1);
    assert!(c.recut(Vine, preview).is_err());
    for x in Item::STONES.iter().copied() {
        let a = x.cut().unwrap();
        let mut c = Campaign::default().with_finds(1);
        c.journey.room = prague::Room::Place(93);
        c.bag.add(x, 4);
        assert!(c.recipe(x).is_err());
        c.bag.add(x, 1);
        let y = c.recipe(x).unwrap();
        let b = y.cut().unwrap();
        assert_ne!(x, y);
        assert_eq!(a.family, b.family);
        assert_eq!(b.tier, (a.tier + 1).min(5));
        c.recut(x, y).unwrap();
        assert_eq!(c.bag.count(x), 0);
        assert_eq!(c.bag.count(y), 1);
    }
}

#[test]
fn armoury_recut_preview_is_the_same_in_every_region() {
    let mut guns = false;
    for seed in 1..=200 {
        for gem in Item::STONES.iter().copied() {
            let mut c = Campaign::default().with_finds(seed);
            c.bag.add(gem, 5);
            // One place in each region after the mines, from Prague to New York.
            let seen = [31, 44, 74, 79, 93]
                .into_iter()
                .filter_map(|n| {
                    c.journey.room = prague::Room::Place(n);
                    c.recipe(gem).ok()
                })
                .collect::<Vec<_>>();
            let tier = (gem.cut().unwrap().tier + 1).min(5);
            assert_eq!(seen.len(), [5, 5, 4, 3, 1][usize::from(tier) - 1]);
            for cut in &seen {
                assert_eq!(cut.name(), seen[0].name(), "from {}", gem.name());
            }
            let firearm = seen[0].cut().unwrap().firearm();
            assert!(tier == 5 || !firearm);
            guns |= firearm;
        }
    }
    assert!(guns, "the last tier still has cuts for firearms");
}

#[test]
fn armoury_map_location_beats_ambiguous_scene_names_and_preserves_receipts() {
    use super::rewards::preview;
    let mut c = Campaign::default().with_finds(99);
    for (n, id, area) in [
        (31, "mon3_8_3#10", District::Prague),
        (44, "ste2_21_1#8", District::Vienna),
        (74, "vyc4_25_1#5", District::Castle),
        (79, "east_28_1#17", District::London),
        (93, "dock_33_1#42", District::NewYork),
    ] {
        c.journey.room = prague::Room::Place(n);
        let key = c.pickup_source(Some(id), 77);
        let p = preview(c.loot_seed, &key, Shield).unwrap();
        assert_eq!(p.district, area);
        c.receive(&key, Shield, 1);
        assert_eq!(c.bag.by_mark(p.mark), Some(p));
        assert!(c.unique_pieces());
    }
}

#[test]
fn armoury_price_remains_real_even_with_a_full_kit_of_identical_curses() {
    use super::affix::Curse;
    for curse in [
        Curse::Anchor,
        Curse::Toll,
        Curse::Glass,
        Curse::Exposure,
        Curse::Dust,
    ] {
        let mut b = Bag::empty();
        for i in [Boots, Mail, Gloves, Helm, Shield, Ring, Amulet, Sword] {
            let p = (1..=1000)
                .map(|n| Piece::roll(i, District::NewYork, n))
                .find(|p| p.curse == Some(curse))
                .unwrap();
            b.add(i, 1);
            b.pieces.0.push(p);
            assert!(b.wear_piece(p.mark));
        }
        let (_, cost, _) = curse.price();
        assert!(b.valid());
        for t in 0..5 {
            let kit = b.kit(t, false);
            assert_eq!(kit.value(cost), -2);
            assert!(Edge::ALL.iter().all(|&s| kit.value(s).abs() <= 2));
        }
    }
}
