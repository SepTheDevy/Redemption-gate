//! What each member wears and carries. Pieces are rolled like any find.
use super::*;
use inventory::Bag;

/// A fresh find on this level, the first one without a curse.
fn find(c: &mut Campaign, item: Item) {
    let who = c.party.lead.name();
    for k in 0.. {
        let site = c.loot_site(&format!("arena-{who}"), k);
        let piece = inventory::rewards::preview(c.loot_seed, &site, item);
        let taken = piece.is_some_and(|p| owned(c, &p));
        if !taken && piece.is_none_or(|p| p.curse.is_none()) {
            return c.receive(&site, item, 1);
        }
    }
}
fn owned(c: &Campaign, p: &inventory::Piece) -> bool {
    c.bag.pieces.0.contains(p)
}

/// Put these on, finding what is missing. Whatever they replace stays behind.
/// The weapon named last is in hand.
pub(super) fn wear(c: &mut Campaign, who: Person, items: &[Item]) {
    with(c, who, |c| {
        for &i in items {
            if c.bag.count(i) == 0 {
                find(c, i);
            }
            let before = worn(&c.bag);
            if !c.bag.worn(i) {
                assert!(c.bag.equip(i), "{who:?} cannot wear {i:?}");
            }
            for old in before {
                if !c.bag.worn(old) {
                    c.bag.take(old);
                }
            }
        }
        if let Some(s) = items.last().and_then(|i| i.slot()) {
            use inventory::Slot::*;
            c.bag.ranged = s == Ranged || c.bag.ranged && !matches!(s, Main | Off);
        }
    });
}
/// Put these on with arrows or rounds for them. A gun is of use only to
/// somebody who can shoot.
#[cfg(test)]
pub(super) fn gear(c: &mut Campaign, who: Person, items: &[Item]) {
    let shoots = with(c, who, |c| Gate::equipped_fighter(c, 0).mods.firearms > 0);
    for &i in items {
        match i.gun() {
            Some(gun) if shoots => arm(c, who, gun, 3 * u16::from(gun.profile().capacity)),
            Some(_) => {}
            None => wear(c, who, &[i]),
        }
        if i == Item::Bow {
            stock(c, who, Item::Arrow, 24);
        }
    }
}
/// Leave it behind.
pub(super) fn drop(c: &mut Campaign, who: Person, item: Item) {
    with(c, who, |c| {
        if c.bag.worn(item) {
            c.bag.equip(item);
        }
        while c.bag.take(item) {}
    });
}
fn worn(b: &Bag) -> Vec<Item> {
    Item::ALL.iter().copied().filter(|&i| b.worn(i)).collect()
}

/// Hold exactly this many.
pub(super) fn stock(c: &mut Campaign, who: Person, item: Item, n: u16) {
    with(c, who, |c| {
        while c.bag.count(item) > n {
            assert!(c.bag.take(item));
        }
        c.bag.add(item, n - c.bag.count(item));
    });
}

/// A loaded gun in hand and some rounds in the pocket.
pub(super) fn arm(c: &mut Campaign, who: Person, gun: Gun, spare: u16) {
    wear(c, who, &[gun.item()]);
    with(c, who, |c| {
        c.bag.add(gun.ammo(), 64);
        while c.bag.reload(gun) > 0 {}
    });
    stock(c, who, gun.ammo(), spare);
}
