//! Which finds carry a bargain. What each of them does is tested beside them.
use super::*;
use crate::gate::inventory::{Item, Slot, forge::Quality, pieces::EDITION};
use District::*;

const REGIONS: [District; 6] = [Mines, Prague, Vienna, Castle, London, NewYork];
/// So many finds of one region, as chests and foes deal them. One in five is a
/// named find, the only necklaces and rings there are.
fn finds(region: District, n: u64) -> impl Iterator<Item = Piece> {
    (1..=n).map(move |k| {
        let roll = inventory::forge::mix(k ^ 0x51_7e);
        let item = match k % 5 {
            0 => inventory::finds::draw(roll, (k / 5 % 24) as usize),
            _ => region.equipment(roll),
        };
        Piece::roll(item, region, roll)
    })
}

#[test]
fn a_bargain_lies_only_where_it_belongs() {
    let home = |b: Bargain| -> (&[Slot], &[District]) {
        match b {
            Bargain::Moneylender => (&[Slot::Body, Slot::Neck, Slot::Ring], &[Vienna, London]),
            Bargain::Candle => (&[Slot::Head, Slot::Body, Slot::Neck], &[London, NewYork]),
            Bargain::Muzzle => (&[Slot::Head, Slot::Neck], &[Vienna, Castle]),
            Bargain::Judas => (&[Slot::Hands, Slot::Feet], &[Prague, London, NewYork]),
            Bargain::Sworn => (
                &[Slot::Main, Slot::Body, Slot::Neck, Slot::Ring],
                &[Prague, Castle],
            ),
        }
    };
    let mut seen = vec![];
    for region in REGIONS {
        let n = 20_000;
        let mut found = 0;
        for p in finds(region, n) {
            assert_eq!(p.edition, EDITION);
            let Some(b) = p.bargain() else {
                continue;
            };
            let (slots, regions) = home(b);
            let slot = p.item.slot().unwrap();
            assert!(slots.contains(&slot) && regions.contains(&region), "{p:?}");
            assert!(p.curse.is_none(), "{p:?}");
            assert!(!p.item.woken() && !p.item.relic(), "{p:?}");
            assert!(!matches!(p.quality, Quality::Common | Quality::Fine));
            assert!(!matches!(
                p.item,
                Item::Blessed | Item::Ainkurn | Item::Bracelet
            ));
            found += 1;
            if !seen.contains(&(b, slot, region)) {
                seen.push((b, slot, region));
            }
        }
        let share = 100. * found as f32 / n as f32;
        println!("{region:?}: {share:.2} of 100 finds are a bargain");
        assert!(share < 8., "{region:?} {share}");
        assert_eq!(found == 0, region == Mines);
    }
    for b in Bargain::ALL {
        let (slots, regions) = home(b);
        for &slot in slots {
            for &region in regions {
                assert!(
                    seen.contains(&(b, slot, region)),
                    "{b:?} {slot:?} {region:?}"
                );
            }
        }
    }
}

#[test]
fn what_somebody_owned_before_never_turns_into_a_bargain() {
    let (new, old) = REGIONS
        .iter()
        .flat_map(|&r| finds(r, 4_000))
        .filter(|p| p.bargain().is_some())
        .fold((0, 0), |(new, old), p| {
            let before = Piece { edition: 0, ..p };
            (new + 1, old + usize::from(before.bargain().is_some()))
        });
    assert!(new > 100, "{new}");
    assert_eq!(old, 0);
}

#[test]
fn a_save_without_an_edition_is_an_old_find() {
    let p = finds(Vienna, 1).next().unwrap();
    let text = serde_json::to_string(&p).unwrap();
    assert!(text.contains(&format!("\"edition\":{EDITION}")), "{text}");
    assert_eq!(serde_json::from_str::<Piece>(&text).unwrap(), p);
    let old = Piece { edition: 0, ..p };
    let text = serde_json::to_string(&old).unwrap();
    assert!(!text.contains("edition"), "{text}");
    assert_eq!(serde_json::from_str::<Piece>(&text).unwrap(), old);
    // Nothing from a later version of the game is guessed at.
    let mut c = Campaign::with_wilhem();
    c.bag.add(p.item, 1);
    let mut stock = c.bag.clone();
    stock.pieces.0.retain(|q| q.item != p.item);
    for (edition, fine) in [(0, true), (1, true), (EDITION, true), (EDITION + 1, false)] {
        let mut bag = stock.clone();
        bag.pieces.0.push(Piece { edition, ..p });
        assert_eq!(bag.valid(), fine, "{edition}");
    }
}

#[test]
fn a_bargain_counts_while_it_is_worn_and_only_drawn_as_a_blade() {
    let (mut g, h) = fight(&[Kind::Rat]);
    assert_eq!(g.bargains_on(0).count(), 0);
    for b in Bargain::ALL {
        let p = REGIONS
            .iter()
            .flat_map(|&r| finds(r, 60_000))
            .find(|p| p.bargain() == Some(b) && p.item.slot() != Some(Slot::Main))
            .unwrap();
        g.campaign.bag.add(p.item, 1);
        g.campaign.bag.pieces.0.retain(|q| q.item != p.item);
        g.campaign.bag.pieces.0.push(p);
        assert!(g.campaign.bag.wear_piece(p.mark));
        g.refresh(&h);
        assert!(g.bargains_on(0).any(|x| x == b), "{b:?}");
        assert_eq!(g.bargains_on(1).count(), 0);
        g.units[0].f.wounds = g.units[0].f.health();
        assert_eq!(g.bargains_on(0).count(), 0, "nobody is left to pay");
        g.units[0].f.wounds = 0;
    }
}
