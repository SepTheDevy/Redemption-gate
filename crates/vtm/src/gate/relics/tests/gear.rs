//! The relics as gear: their place in the list, the one fixed record and the
//! ordinary values of the weapons and the shield.
use super::*;
use Item::*;
use inventory::{Bag, District, Piece, affix::Curse, forge::Quality};
use std::collections::BTreeSet;
use vtm_game::rpg::dark_ages::Damage;

/// One copy in the pack, as a chest would leave it there.
fn owner(p: Piece) -> Campaign {
    let mut c = Campaign::default();
    c.bag.add(p.item, 1);
    c.bag.pieces.0.push(p);
    c
}

/// A hero with nothing but this gear, put on in this order.
fn armed(gear: &[Item]) -> (Bag, Fighter) {
    let mut b = Bag::empty();
    for &i in gear {
        b.add(i, 1);
        assert!(b.equip(i), "{i:?}");
    }
    assert!(b.valid(), "{gear:?}");
    let f = b.fighter(0, false);
    (b, f)
}

fn values(f: Fighter) -> String {
    format!("{f:?}")
}

#[test]
fn the_relics_stand_behind_every_older_item() {
    let relics = [
        HeartShield,
        Manipulation,
        Femur,
        Wraps,
        LongCount,
        GiantsBlood,
        EvilAxe,
        SisterBlades,
        Knot,
        Conrad,
        Finger,
        Pelt,
        Jacket,
        Hood,
        Nail,
        IvoryBow,
        ThiefHand,
        BerserkerHammer,
        SixthBullet,
        Soles,
        BloodPearl,
        Charisma,
        Gauntlets,
    ];
    assert_eq!(Item::ALL[175..], relics);
    let mut names = BTreeSet::new();
    for &i in Item::ALL {
        let relic = relics.contains(&i);
        assert_eq!(
            (i.relic(), i.card().is_some()),
            (relic, relic || i == Bracelet),
            "{i:?}"
        );
        assert!(names.insert(i.name()) || !relic, "{}", i.name());
        assert!(!relic || i.slot().is_some() && i.weight() > 0, "{i:?}");
        // They bring no technique of their own and no ordinary trade-off.
        assert!(!relic || i.trade().is_none(), "{i:?}");
    }
}

#[test]
fn every_copy_of_a_relic_is_the_same_but_for_its_mark() {
    let sockets = [2, 0, 2, 2, 0, 0, 3, 1];
    let mut marks = BTreeSet::new();
    for (&item, slots) in Item::RELICS.iter().zip(sockets) {
        for roll in 0..60 {
            for district in [District::Mines, District::Vienna, District::NewYork] {
                let p = Piece::roll(item, district, roll);
                let fixed = Piece {
                    item,
                    district,
                    mark: p.mark,
                    quality: Quality::Relic,
                    stats: [None; 5],
                    curse: None,
                    slots,
                    stones: [None; 4],
                    worn: false,
                    edition: 0,
                };
                assert_eq!(p, fixed);
                assert_eq!(p.rules().count(), 0, "a hidden technique");
                marks.insert(p.mark);
            }
        }
    }
    assert_eq!(marks.len(), 8 * 60);
}

#[test]
fn a_relic_with_stats_a_curse_or_lesser_work_is_refused() {
    let coat = Piece::roll(Mail, District::Vienna, 7);
    let line = coat.stats[0];
    assert!(line.is_some() && owner(coat).valid());
    // Only a relic may come without a single bonus.
    let bare = Piece {
        stats: [None; 5],
        curse: None,
        ..coat
    };
    for quality in [Quality::Common, Quality::Relic] {
        assert!(!owner(Piece { quality, ..bare }).valid());
    }
    for &item in Item::RELICS {
        let p = Piece::roll(item, District::Vienna, 7);
        assert!(owner(p).valid(), "{item:?}");
        let blessed = Piece {
            stats: [line, None, None, None, None],
            ..p
        };
        let cursed = Piece {
            curse: Some(Curse::Glass),
            ..p
        };
        let plain = Piece {
            quality: Quality::Epic,
            ..p
        };
        let bored = Piece {
            slots: p.slots + 1,
            ..p
        };
        for wrong in [blessed, cursed, plain, bored] {
            assert!(!owner(wrong).valid(), "{wrong:?}");
        }
    }
}

#[test]
fn the_heart_shield_covers_like_the_norman_shield() {
    for main in [Sword, Spear, Mace, Dagger] {
        let [old, mut new] = [Shield, HeartShield].map(|off| armed(&[main, off]).1);
        assert!(new.shield && new.can_parry());
        // Its price is the one thing the two do not share.
        assert!(std::mem::take(&mut new.mods.relic.no_dodge));
        assert_eq!(values(new), values(old), "{main:?}");
    }
    // Two hands have no arm left for it, and the off-hand dagger none beside it.
    for heavy in [EvilAxe, Axe, Halberd] {
        let (b, f) = armed(&[HeartShield, heavy]);
        assert!(!b.worn(HeartShield) && !f.shield);
        let (b, f) = armed(&[heavy, HeartShield]);
        assert!(!b.worn(heavy) && f.shield);
    }
    let (mut b, _) = armed(&[Sword]);
    b.add(Dagger, 1);
    b.add(HeartShield, 1);
    b.hold_dagger(true);
    assert!(b.dual && b.valid());
    assert!(b.equip(HeartShield));
    assert!(!b.dual && !b.dagger_fits() && b.valid());
}

#[test]
fn the_relic_weapons_hit_like_the_weapons_they_resemble() {
    let (axe, mut old) = (armed(&[EvilAxe]).1, armed(&[Axe]).1);
    assert_eq!(axe.damage, KNIGHT.strength + 3);
    assert_eq!(Attack::Strike.damage_type(axe), Damage::Lethal);
    old.damage -= 1;
    assert_eq!(values(axe), values(old));

    let blade = armed(&[SisterBlades]).1;
    assert_eq!(values(blade), values(armed(&[Dagger]).1));
    assert_eq!(blade.damage, KNIGHT.strength + 1);
    assert_eq!(Attack::Strike.piercing(blade), 2);

    let bone = armed(&[Femur]).1;
    assert_eq!(bone.damage, KNIGHT.strength + 2);
    assert_eq!(Attack::Strike.damage_type(bone), Damage::Bashing);
    assert!(armed(&[Femur, Shield]).1.shield, "one hand is enough");
}

#[test]
fn the_femur_never_parries_and_leaves_the_other_defences_alone() {
    let pools = |f: Fighter| {
        [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)].map(|d| f.defense_pool(d))
    };
    let (alone, mace) = (armed(&[Femur]).1, armed(&[Mace]).1);
    let [parry, dodge, block] = pools(mace);
    assert!(parry > 0 && dodge > 0 && block > 0);
    assert_eq!(pools(alone), [0, dodge, block]);
    // Not even the shield beside it makes a parry.
    for off in [Shield, HeartShield] {
        let (mut b, f) = armed(&[Femur, off]);
        assert_eq!(pools(f), [0, pools(armed(&[Mace, off]).1)[1], block]);
        assert!(!f.can_defend(Defense::Parry(0), Attack::Strike, RAT));
        // The rule goes with the bone.
        b.add(Mace, 1);
        b.equip(Mace);
        assert!(b.fighter(0, false).can_parry());
    }
}
