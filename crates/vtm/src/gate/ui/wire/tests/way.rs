//! One evening with the real hand and no fresh start in between: bodies, the
//! company, the storage, a save read back, the merchant, the next fight.
use super::{crew::*, *};
use crate::gate::{
    Campaign, bar::Tile, inventory::Item, prague::Visit, transfer::Key as Thing,
    transfer::tests::totals, ui::spot,
};

/// Everything there is, coins as one sum: paying breaks gold.
fn all(t: &Table) -> (Vec<u32>, i64) {
    let (mut kinds, _) = totals(&t.g.campaign);
    let sites = t.g.sites.iter().flat_map(|s| &s.loot);
    for &(i, n) in sites {
        kinds[i as usize] += u32::from(n);
    }
    let mut coins = 0;
    for (i, worth) in [(Item::Silver, 1), (Item::Gold, 20)] {
        coins += worth * i64::from(std::mem::take(&mut kinds[i as usize]));
    }
    (kinds, coins)
}
fn cell_of(t: &Table, grid: Grid, item: Item) -> Id {
    let order = t.g.items_order(grid);
    let n = order.iter().position(|k| *k == spot::Key::Kind(item));
    let n = n.unwrap_or_else(|| panic!("{} is not in {grid:?}", item.name()));
    Id::Cell(grid, n as u16)
}
/// The save of this moment is loaded. The table has companions the story has
/// not met, which a real save may not: only the things are looked at.
fn load(t: &mut Table) {
    let bytes = serde_json::to_vec(&t.g.campaign).expect("a save");
    let back: Campaign = serde_json::from_slice(&bytes).expect("the same save");
    assert!(back.bags_valid());
    t.g.campaign = back;
    t.wait(200);
}

#[test]
fn from_the_dead_foe_to_the_next_fight_nothing_is_lost() {
    let mut t = at_haven(Fill::Plain);
    let (me, she) = (lead(&t.g), friend(&t.g));
    for n in 0..5 {
        let from = usize::from(n);
        sack(&mut t.g, n, &TEN[from..from + 5]);
    }
    let have = all(&t);

    // Five bodies: the first click opens one, the second takes everything.
    let near = t.g.sites.len() - 1;
    open_site(&mut t, near);
    t.click(TAKE_ALL);
    t.wait(300);
    let left: Vec<_> = t.g.sites[near - 4..].iter().map(|s| s.loot.len()).collect();
    assert_eq!(left, [0; 5], "{}", t.g.note);
    assert!(!is_open(&t, LOOT));
    assert_eq!(all(&t), have, "taken");

    // Three things go to the companion, and one comes back by the key.
    open_party(&mut t);
    let mine = Grid::Bag(me);
    t.click(cell_of(&t, mine, Item::Torch));
    for i in [Item::Stake, Item::Flask] {
        let cell = cell_of(&t, mine, i);
        click_with(&mut t, Dik::LCONTROL, cell);
    }
    assert_eq!(t.g.ui.picked.keys.len(), 3);
    let aim = t.middle(Id::Button(Button::Other(5901)));
    let from = cell_of(&t, mine, Item::Stake);
    t.carry(from, aim);
    t.release();
    t.wait(400);
    let given = [Item::Torch, Item::Stake, Item::Flask];
    assert!(given.iter().all(|&i| carried(&t.g, she, i) > 0));
    assert_eq!(all(&t), have, "given");
    t.chord(Dik::LCONTROL, Dik::Z);
    t.wait(300);
    assert!(given.iter().all(|&i| carried(&t.g, me, i) > 0), "undone");
    assert_eq!(all(&t), have, "undone");

    // The game is saved and loaded with the window open.
    load(&mut t);
    assert_eq!(all(&t), have, "loaded");
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!is_open(&t, PARTY));

    // All loose things to the storage, five of them back.
    open_storage(&mut t);
    let bag = bag_of(&t, me);
    t.click(bag[0]);
    click_with(&mut t, Dik::LSHIFT, bag[bag.len() - 1]);
    let before = stored(&t).len();
    t.click(PUT_IN);
    t.wait(300);
    let put = stored(&t);
    assert!(put.len() > before + 4, "{}", t.g.note);
    assert_eq!(all(&t), have, "put in");
    t.click(put[0]);
    click_with(&mut t, Dik::LSHIFT, put[4]);
    let had = bag_of(&t, me).len();
    let aim = t.middle(Id::Cell(mine, 0));
    t.carry(put[2], aim);
    t.release();
    t.wait(300);
    assert_eq!(bag_of(&t, me).len(), had + 5, "{}", t.g.note);
    assert_eq!(all(&t), have, "taken out");
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!is_open(&t, STORAGE));

    // Two sorts of junk are sold with one click, and the coins are the price.
    let bag = &mut t.g.campaign.bag;
    for (i, n) in [(Item::Helm, 1), (Item::Torch, 3), (Item::Minor, 2)] {
        bag.add(i, n);
    }
    for i in [Item::Helm, Item::Torch] {
        t.g.campaign.tags.set_ware(Thing::Kind(i), true);
    }
    let have = all(&t);
    let sold: Vec<(Item, u16)> = [Item::Helm, Item::Torch]
        .map(|i| (i, carried(&t.g, me, i) + carried(&t.g, she, i)))
        .into();
    t.g.story.shop = Some(Visit::Smith);
    t.wait(400);
    assert!(is_open(&t, Win::Trade));
    t.click(Id::Button(Button::Sell));
    t.wait(300);
    let now = all(&t);
    assert!(now.1 > have.1, "{}", t.g.note);
    for (i, n) in &sold {
        assert_eq!(carried(&t.g, me, *i), 0, "{i:?}");
        assert_eq!(now.0[*i as usize] + u32::from(*n), have.0[*i as usize]);
    }
    let kept = |(k, n): (usize, &u32)| sold.iter().any(|s| s.0 as usize == k) || *n == have.0[k];
    assert!(now.0.iter().enumerate().all(kept), "nothing else is gone");
    // Bought back at the same price, then left.
    t.chord(Dik::LCONTROL, Dik::Z);
    t.wait(300);
    assert_eq!(all(&t), have, "{}", t.g.note);
    t.key(Dik::ESCAPE);
    t.wait(600);
    assert!(t.g.story.shop.is_none());
    load(&mut t);
    assert_eq!(all(&t), have, "loaded again");
}

/// The next fight: from the bag and from the bar a draught of blood costs one
/// flask and the action, and gives the same.
#[test]
fn a_draught_from_the_bag_and_from_the_bar_do_the_same() {
    let drink = |bar: bool| {
        let mut t = Table::with("world fight", Fill::Plain, |g| g.ui.wire.probe = None);
        let me = lead(&t.g);
        t.g.campaign.bag.add(Item::Flask, 3);
        t.wait(200);
        let had = carried(&t.g, me, Item::Flask);
        let pool = |t: &Table| t.g.campaign.vitae().expect("a vampire").pool;
        let blood = pool(&t);
        if bar {
            let tiles = t.g.bar_picture();
            let n = tiles.iter().position(|b| *b == Tile::Use(Item::Flask));
            t.click(Id::Bar(n.expect("in the bar") as u8));
        } else {
            t.key(Dik::I);
            t.wait(400);
            let cell = cell_of(&t, Grid::Bag(me), Item::Flask);
            twice(&mut t, cell);
        }
        t.wait(300);
        assert_eq!(carried(&t.g, me, Item::Flask), had - 1, "{}", t.g.note);
        assert!(pool(&t) > blood);
        (pool(&t) - blood, t.g.units[0].acted)
    };
    assert_eq!(drink(true), drink(false));
}
