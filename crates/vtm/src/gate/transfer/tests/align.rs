//! The new way and the older windows follow one rule. Each test names what
//! went differently before.
use super::*;
use crate::gate::prague::Visit;
use crate::gate::transfer::wear::put_on;
use Item::*;

const ME: Person = Person::Christof;

/// A sword in hand and two daggers beside the ordinary one.
fn daggers() -> Campaign {
    let mut c = company();
    let b = &mut c.bag;
    b.add(Dagger, 3 - b.count(Dagger));
    b.pieces.0.push(Piece::example(Dagger, 71, Quill));
    b.pieces.0.push(Piece::example(Dagger, 72, Quill));
    if !b.worn(Sword) {
        b.equip(Sword);
    }
    assert!(c.bags_valid());
    c
}
fn held(c: &Campaign) -> Option<u64> {
    let b = &c.bag;
    let mut own = b.pieces.0.iter().filter(|p| p.item == Dagger);
    own.find(|p| p.in_use(b)).map(|p| p.mark)
}

#[test]
fn align_the_picked_dagger_is_the_one_in_the_other_hand() {
    let mut c = daggers();
    for (pick, mark) in [
        (Pick::Exact(72), Some(72)),
        (Pick::Kind(Dagger, 1), None),
        (Pick::Exact(71), Some(71)),
    ] {
        c.equip_for(ME, pick, Slot::Off).unwrap();
        assert!(c.bag.dual && c.bags_valid());
        assert_eq!(held(&c), mark, "{pick:?}");
        let on = c.choices_for(ME, Slot::Off, 0);
        let on: Vec<Pick> = on.iter().filter(|x| x.on).map(|x| x.cell.pick).collect();
        assert_eq!(on, [pick]);
    }
}

#[test]
fn align_a_dagger_in_the_other_hand_is_neither_sold_nor_refused() {
    let mut c = daggers();
    c.equip_for(ME, Pick::Exact(72), Slot::Off).unwrap();
    // The ordinary one lies in the pack and only that one is ware.
    let cells = c.cells(CHRISTOF);
    let worn = |p| cells.iter().find(|x| x.pick == p).unwrap().worn;
    assert!(worn(Pick::Exact(72)) && !worn(Pick::Exact(71)));
    assert!(!worn(Pick::Kind(Dagger, 1)));
    for k in [Key::Kind(Dagger), Key::Exact(71), Key::Exact(72)] {
        c.tags.set_ware(k, true);
    }
    let goods = [(ME, Pick::Kind(Dagger, 1)), (ME, Pick::Exact(71))];
    assert_eq!(c.wares(), goods);
    let mut shop = c.clone();
    let sale = shop.sell_items(&[(ME, Pick::Exact(72)), (ME, Pick::Kind(Dagger, 3))]);
    assert_eq!(sale.sold.len(), 2);
    assert!(sale.refused.iter().all(|r| r.reason.contains("Equipped")));
    assert_eq!(held(&shop), Some(72));
    // Handing it over puts it away, as with everything else that is worn.
    let m = c.move_items(&[Pick::Exact(72)], CHRISTOF, WILHEM).unwrap();
    assert_eq!((m.done.len(), m.refused.len()), (1, 0));
    assert!(!c.bag.dual && c.exact(WILHEM, 72).is_some() && c.bags_valid());
}

/// Taking off ends in the very bag that the older button leaves: the same
/// copy is remembered, and the hands are drawn in the same way.
#[test]
fn align_taking_off_is_what_the_old_button_does() {
    let mut start = daggers();
    start.bag.add(Shield, 1);
    for (off, sheathed, ranged) in [
        (Some(Pick::Exact(72)), false, false),
        (Some(Pick::Exact(71)), true, false),
        (Some(Pick::Kind(Shield, 1)), true, false),
        (None, false, true),
        (None, true, true),
    ] {
        let mut c = start.clone();
        for (i, s) in [(Mail, Slot::Body), (Bow, Slot::Ranged)] {
            if c.bag.count(i) > 0 {
                c.equip_for(ME, Pick::Kind(i, 1), s).unwrap();
            }
        }
        if let Some(p) = off {
            c.equip_for(ME, p, Slot::Off).unwrap();
        }
        c.bag.sheathed = sheathed;
        c.bag.ranged = ranged && c.bag.get(Slot::Ranged).is_some();
        for s in Slot::ALL {
            let mut old = c.bag.clone();
            match old.get(s) {
                Some(i) => _ = old.equip(i),
                None if s == Slot::Off && old.dual => old.hold_dagger(false),
                None => continue,
            }
            let mut new = c.clone();
            new.take_off_for(ME, s).unwrap();
            assert!(new.bag == old, "{s:?} {off:?} {sheathed} {ranged}");
        }
    }
}

/// The ordinary copy goes on as with the older button, and both remember it.
#[test]
fn align_an_ordinary_copy_goes_on_as_with_the_old_button() {
    for first in [0, 901] {
        let mut c = company();
        assert!(c.bag.put_on(Mail, first));
        let mut old = c.bag.clone();
        let mut new = c.bag.clone();
        if first != 0 {
            assert!(old.put_on(Mail, 0));
        }
        put_on(&mut new, Pick::Kind(Mail, 1), Slot::Body).unwrap();
        assert!(new == old, "{first}");
    }
}

/// The accessory a shop has only once goes back to its shelf when it is sold
/// there, and nobody can have it twice.
#[test]
fn align_the_one_accessory_of_a_shop_goes_back_to_its_shelf() {
    let (mut g, h) = gate();
    let v = Visit::Smith;
    g.story.shop = Some(v);
    let i = g.unique(v).unwrap();
    let row = g.rows(v).iter().position(|r| r.0 == i).unwrap();
    g.campaign.bag.add(Item::Gold, 9);
    let start = g.campaign.bag.wealth();
    g.trade(&h, v, Action::Trade(row, false));
    let sold = |g: &Gate| !g.in_stock(v, i);
    assert!(g.campaign.bag.count(i) == 1 && sold(&g));
    let goods = [(ME, Pick::Kind(i, 1))];
    let sale = g.sell(&h, &goods).unwrap();
    assert_eq!((sale.sold.len(), sale.coins), (1, 20));
    assert!(!sold(&g), "the shelf is still empty");
    // Taken back at once, everything is as it was.
    g.buy_back(&h, 0).unwrap();
    assert!(g.campaign.bag.count(i) == 1 && sold(&g));
    // Bought over the counter, it cannot be bought back a second time.
    g.sell(&h, &goods).unwrap();
    g.trade(&h, v, Action::Trade(row, false));
    assert!(g.buy_back(&h, 0).is_err());
    assert_eq!(g.campaign.bag.count(i), 1);
    assert_eq!(start - g.campaign.bag.wealth(), 60);
    assert!(g.campaign.valid());
}

/// What waits for a later chapter was looked at before it was left behind.
#[test]
fn align_a_piece_that_comes_back_is_no_news() {
    let mut c = turns::arena::company::story(|c| c.journey.room == prague::Room::Place(74));
    c.journey.story.castle.fallen = true;
    c.stash[Boots as usize] += 1;
    c.stored.0.push(Piece::example(Boots, 903, Rain));
    c.number_goods();
    let key = Key::Exact(903);
    c.tags.see(key);
    assert!(!c.tags.unseen(key));
    let mut c = c.to_london().unwrap();
    assert!(c.stored.is_empty());
    c.number_goods();
    let old = c.journey.story.legacy.take().unwrap();
    c.stored.0.extend(old.stored.0);
    c.number_goods();
    assert!(!c.tags.unseen(key));
}

/// The armoury is shut while the company walks in turns. The leader changes
/// gear for the action of the turn, from every bag.
#[test]
fn align_gear_in_turns_waits_for_the_armoury_or_an_action() {
    let (mut g, h) = gate();
    g.campaign.bag_of_mut(Person::Wilhem).unwrap().add(Helm, 1);
    g.campaign.bag.add(Helm, 1);
    g.rules.stepping = true;
    let helm = Pick::Kind(Helm, 1);
    let wilhem = Person::Wilhem;
    assert!(g.wear(&h, WILHEM, helm, wilhem, Slot::Head).is_err());
    assert!(!g.campaign.bag_of(wilhem).unwrap().worn(Helm));
    g.units[HERO].acted = true;
    for owner in [CHRISTOF, WILHEM] {
        let went = g.wear(&h, owner, helm, ME, Slot::Head);
        assert_eq!(went.unwrap_err(), "Wait for a free action.", "{owner:?}");
    }
    g.units[HERO].acted = false;
    g.wear(&h, WILHEM, helm, ME, Slot::Head).unwrap();
    assert!(g.units[HERO].acted && g.campaign.bag.worn(Helm));
    g.rules.stepping = false;
    g.wear(&h, CHRISTOF, helm, wilhem, Slot::Head).unwrap();
}

#[test]
fn align_a_companion_tries_things_on_in_a_shop_as_the_leader_does() {
    let (mut g, h) = gate();
    let wilhem = Person::Wilhem;
    for p in [ME, wilhem] {
        g.campaign.bag_of_mut(p).unwrap().add(Helm, 1);
    }
    g.story.shop = Some(Visit::Smith);
    let helm = Pick::Kind(Helm, 1);
    for p in [ME, wilhem] {
        g.wear(&h, Holder::Person(p), helm, p, Slot::Head).unwrap();
        assert!(g.campaign.bag_of(p).unwrap().worn(Helm));
        g.take_off(&h, p, Slot::Head).unwrap();
    }
    g.rules.stepping = true;
    assert!(g.wear(&h, WILHEM, helm, wilhem, Slot::Head).is_err());
}
