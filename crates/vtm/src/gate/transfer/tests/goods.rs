use super::*;
use prague::{Room, Visit};

#[test]
fn tags_load_from_every_save_and_old_builds_skip_them() {
    let mut c = turns::arena::company::at_home();
    c.tags = Tags::default();
    // A save from before has no such field.
    let mut v = serde_json::to_value(&c).unwrap();
    assert!(v.get("tags").is_none());
    let old: Campaign = serde_json::from_value(v.clone()).unwrap();
    assert!(old == c && old.valid());
    // What it held is not news. What comes in later is.
    c.number_goods();
    assert!(c.cells(CHRISTOF).iter().all(|x| !x.new));
    c.bag.add(Item::Kettle, 1);
    c.number_goods();
    let key = Key::Kind(Item::Kettle);
    assert!(c.tags.unseen(key));
    c.tags.set_favourite(key, true);
    c.tags.sort = Sort::Newest;
    let saved = serde_json::to_value(&c).unwrap();
    let back: Campaign = serde_json::from_value(saved.clone()).unwrap();
    assert!(back == c && back.valid());
    // Without the new field it is the save an older build writes and reads.
    let mut rest = saved.clone();
    rest.as_object_mut().unwrap().remove("tags").unwrap();
    v = serde_json::to_value(serde_json::from_value::<Campaign>(rest.clone()).unwrap()).unwrap();
    assert_eq!(v, rest);
    // Rubbish in the marks never costs the save.
    for bad in [
        "7",
        "[1]",
        r#"{"sort":"Smell","marks":[{"key":9},{"key":{"Kind":"Helm"},"ware":true}]}"#,
    ] {
        let mut v = saved.clone();
        v["tags"] = serde_json::from_str(bad).unwrap();
        let c: Campaign = serde_json::from_value(v).unwrap();
        assert!(c.valid() && c.tags.sort == Sort::Kind);
        assert_eq!(c.tags.ware(Key::Kind(Item::Helm)), bad.contains("Helm"));
    }
}

#[test]
fn tags_follow_things_and_exclude_each_other() {
    let mut c = company();
    let key = Key::Exact(901);
    c.tags.set_ware(key, true);
    c.tags.set_favourite(key, true);
    assert!(c.tags.favourite(key) && !c.tags.ware(key));
    c.move_items(&[Pick::Exact(901)], CHRISTOF, WILHEM).unwrap();
    c.move_items(&[Pick::Exact(901)], WILHEM, Holder::Storage)
        .unwrap();
    c.number_goods();
    let cells = c.cells(Holder::Storage);
    let mail = cells.iter().find(|x| x.pick == Pick::Exact(901)).unwrap();
    assert!(mail.favourite);
    c.tags.set_ware(key, true);
    assert!(!c.tags.favourite(key));
}

#[test]
fn tags_stay_new_until_seen_and_a_move_is_no_news() {
    let mut c = company();
    c.number_goods();
    c.bag.add(Item::Boots, 1);
    c.bag
        .pieces
        .0
        .push(Piece::example(Item::Boots, 77, Item::Rain));
    c.number_goods();
    let key = Key::Exact(77);
    let n = c.tags.number(key);
    assert!(c.tags.unseen(key) && !c.tags.unseen(Key::Kind(Item::Boots)));
    c.move_items(&[Pick::Exact(77)], CHRISTOF, WILHEM).unwrap();
    c.number_goods();
    assert!(c.tags.unseen(key) && c.tags.number(key) == n);
    c.tags.see(key);
    c.number_goods();
    assert!(!c.tags.unseen(key));
    // More of a known kind moves to the front, but is nothing new.
    c.bag.add(Item::Nine, 5);
    c.number_goods();
    let nine = Key::Kind(Item::Nine);
    assert!(c.tags.number(nine) > n && !c.tags.unseen(nine));
}

#[test]
fn price_table_covers_every_item_and_matches_the_shops() {
    for modern in [false, true] {
        for &i in Item::ALL {
            let none = plain(i, modern).is_none();
            let kept = i.relic() || values::NOT_FOR_SALE.contains(&i);
            assert_eq!(none, kept, "{}", i.name());
        }
    }
    let (mut g, _) = gate();
    let mut seen = 0;
    for (v, room) in [
        (Visit::Smith, Room::Place(17)),
        (Visit::Smith, Room::Place(56)),
        (Visit::Unorna, Room::Place(17)),
        (Visit::Event(33), Room::Place(84)),
        (Visit::Event(45), Room::Place(84)),
        (Visit::Event(65), Room::Place(84)),
        (Visit::Event(55), Room::Place(84)),
    ] {
        g.campaign.journey.room = room;
        for page in [false, true] {
            g.story.market_ammo = page;
            for (i, lot, price) in g.stock(v) {
                // One can be bought, but nobody takes it back.
                if i.relic() {
                    continue;
                }
                let p = plain(i, g.campaign.modern_prices()).unwrap();
                assert_eq!(
                    p.coins * u32::from(lot),
                    u32::from(price) * p.lot,
                    "{}",
                    i.name()
                );
                assert_eq!(p.paid(lot), price / 2, "{}", i.name());
                seen += 1;
            }
        }
    }
    assert!(seen > 40);
    // Quality only adds, and never more than a bought copy cost.
    let mut p = Piece::example(Item::Sword, 5, Item::Rain);
    use inventory::forge::Quality::*;
    for q in [Common, Fine, Rare, Epic, Relic] {
        p.quality = q;
        let sword = of_piece(&p, false).unwrap();
        assert!(sword.coins >= 18 && sword.paid(1) <= 18);
    }
}

fn shop() -> (Gate, Handle) {
    let (mut g, h) = gate();
    g.story.shop = Some(Visit::Smith);
    (g, h)
}

#[test]
fn price_sale_skips_favourites_and_worn_things() {
    let (mut g, h) = shop();
    let b = &mut g.campaign.bag;
    b.add(Item::Kettle, 3);
    b.pieces
        .0
        .push(Piece::example(Item::Kettle, 31, Item::Rain));
    b.pieces
        .0
        .push(Piece::example(Item::Kettle, 32, Item::Rain));
    b.equip(Item::Kettle);
    assert!(b.by_mark(31).unwrap().worn);
    g.campaign.tags.set_favourite(Key::Exact(32), true);
    let p = Person::Christof;
    let silver = g.campaign.bag.count(Item::Silver);
    let sale = g.sell(&h, &[(p, Pick::Kind(Item::Kettle, 9))]).unwrap();
    // Only the plain one goes, for half of sixteen.
    assert_eq!((sale.sold.len(), sale.coins, g.shelf.saves), (1, 8, 1));
    assert_eq!(g.campaign.bag.count(Item::Silver), silver + 8);
    for m in [31, 32] {
        let s = g.sell(&h, &[(p, Pick::Exact(m))]).unwrap();
        assert!(s.sold.is_empty() && !g.note.is_empty());
    }
    assert_eq!(g.shelf.saves, 1);
    assert!(g.campaign.valid());
}

#[test]
fn price_wares_of_all_members_go_at_once_and_come_back() {
    let (mut g, h) = shop();
    for p in [Person::Christof, Person::Wilhem] {
        g.campaign.bag_of_mut(p).unwrap().add(Item::Kettle, 1);
    }
    let own = g.campaign.bag_of_mut(Person::Wilhem).unwrap();
    own.add(Item::Mail, 1);
    own.pieces
        .0
        .push(Piece::example(Item::Mail, 41, Item::Rain));
    g.campaign.tags.set_ware(Key::Kind(Item::Kettle), true);
    g.campaign.tags.set_ware(Key::Exact(41), true);
    let wealth = g.campaign.bag.wealth();
    let stones = g.campaign.count_in(WILHEM, Item::Rain);
    let sale = g.sell_wares(&h).unwrap();
    assert_eq!((sale.sold.len(), g.shelf.saves), (3, 1));
    assert_eq!(g.campaign.bag.wealth(), wealth + u32::from(sale.coins));
    assert!(g.campaign.exact(WILHEM, 41).is_none() && g.campaign.valid());
    assert_eq!(g.campaign.count_in(WILHEM, Item::Rain), stones + 1);
    // Back to the old owners for the same money.
    while !g.sold_here().is_empty() {
        let owner = g.sold_here()[0].owner;
        assert_eq!(g.buy_back(&h, 0), Ok(owner));
    }
    assert_eq!(g.campaign.bag.wealth(), wealth);
    let mail = g.campaign.exact(WILHEM, 41).unwrap();
    assert!(mail.stones.iter().all(Option::is_none) && g.campaign.valid());
    // Leaving the shop ends it.
    g.sell_wares(&h).unwrap();
    assert!(!g.sold_here().is_empty());
    g.scene_tick(&h, 16, Some(Action::Close));
    assert!(g.sold_here().is_empty() && g.sell_wares(&h).is_err());
}

#[test]
fn view_cells_add_up_and_every_filter_finds_its_kinds() {
    let mut c = company();
    c.bag.equip(Item::Mail);
    for h in ALL {
        let cells = c.cells(h);
        for &i in Item::ALL {
            let n: u16 = cells.iter().filter(|x| x.item == i).map(|x| x.n).sum();
            assert_eq!(n, c.count_in(h, i));
        }
        let kinds = cells.iter().filter(|x| x.piece.is_none());
        let mut kinds: Vec<Item> = kinds.map(|x| x.item).collect();
        kinds.dedup();
        assert_eq!(
            kinds.len(),
            cells.iter().filter(|x| x.piece.is_none()).count()
        );
        // The groups split the grid without losing a thing.
        let split = Filter::ALL[1..].iter();
        let n: usize = split
            .map(|&f| cells.iter().filter(|x| Filter::of(x.item) == f).count())
            .sum();
        assert_eq!(n, cells.len());
        assert_eq!(c.grid(h, Filter::All, "").len(), cells.len());
    }
    let mail = c.cells(CHRISTOF);
    let mut mail = mail.iter().filter(|x| x.item == Item::Mail);
    assert!(mail.clone().count() == 2 && mail.any(|x| x.worn));
    use Filter::*;
    for (i, f) in [
        (Item::Sword, Weapons),
        (Item::Pistol, Weapons),
        (Item::Shield, Armour),
        (Item::Ring, Armour),
        (Item::Nine, Supplies),
        (Item::Holy, Supplies),
        (Item::ScrollRite, Writings),
        (Item::Ainkurn, Writings),
        (Item::Rain, Other),
        (Item::Silver, Other),
    ] {
        assert_eq!(Filter::of(i), f, "{}", i.name());
    }
    assert!(Weapons.shows(Item::Ainkurn));
}

#[test]
fn view_sorts_and_keeps_the_choice() {
    let mut c = company();
    c.number_goods();
    c.bag.add(Item::Torch, 1);
    c.number_goods();
    let order = |c: &Campaign| -> Vec<(Item, u32, u32)> {
        let v = c.grid(CHRISTOF, Filter::All, "");
        v.iter().map(|x| (x.item, x.weight(), x.number)).collect()
    };
    c.tags.sort = Sort::Weight;
    assert!(order(&c).is_sorted_by_key(|x| std::cmp::Reverse(x.1)));
    c.tags.sort = Sort::Newest;
    assert_eq!(order(&c)[0].0, Item::Torch);
    c.tags.sort = Sort::Value;
    let v = c.grid(CHRISTOF, Filter::Supplies, "");
    let each = |x: &Cell| x.price.map_or(0., Price::each);
    assert!(v.windows(2).all(|w| each(&w[0]) >= each(&w[1])));
    c.tags.sort = Sort::Kind;
    assert_eq!(Filter::of(order(&c)[0].0), Filter::Weapons);
    // The same bag gives the same picture whatever order it was filled in.
    let shown = order(&c);
    c.bag.order.reverse();
    assert_eq!(order(&c), shown);
}

/// The order by hand: two change places, several move in, what is new stands at
/// the end, and nothing else moves in any bag.
#[test]
fn view_keeps_the_order_by_hand() {
    let mut c = company();
    for i in [Item::Torch, Item::Kettle, Item::Minor, Item::Sword] {
        c.bag.add(i, 1);
        c.stash[i as usize] = 1;
    }
    let order = |c: &Campaign, h| -> Vec<Key> {
        c.grid(h, Filter::All, "").iter().map(Cell::key).collect()
    };
    c.tags.sort = Sort::Value;
    let (mut mine, stored) = (order(&c, CHRISTOF), order(&c, Holder::Storage));
    let last = mine.len() - 1;
    let first = mine[0];
    c.lay_out(CHRISTOF, &[first], Some(mine[last]));
    mine.swap(0, last);
    assert_eq!(c.tags.sort, Sort::Own);
    assert_eq!(order(&c, CHRISTOF), mine);
    let among = |all: &[Key], k| all.iter().position(|x| *x == k);
    let two = [mine[0], mine[last]];
    let still =
        |v: &[Key]| -> Vec<Key> { v.iter().copied().filter(|k| !two.contains(k)).collect() };
    assert_eq!(still(&order(&c, Holder::Storage)), still(&stored));
    // Two of them before a third, in the order they had.
    let (a, b, to) = (mine[last - 1], mine[last], mine[1]);
    c.lay_out(CHRISTOF, &[b, a], Some(to));
    mine.truncate(last - 1);
    mine.splice(1..1, [a, b]);
    assert_eq!(order(&c, CHRISTOF), mine);
    // Onto free ground.
    let gone = mine.remove(0);
    c.lay_out(CHRISTOF, &[gone], None);
    mine.push(gone);
    assert_eq!(order(&c, CHRISTOF), mine);
    // A thing that comes in later, and a save in between.
    let c2: Campaign = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert!(c2 == c);
    let news = Item::ALL
        .iter()
        .find(|&&i| c.count_in(CHRISTOF, i) == 0)
        .unwrap();
    c.bag.add(*news, 1);
    let now = order(&c, CHRISTOF);
    let at = among(&now, Key::Kind(*news));
    assert!(at.is_some());
    assert_eq!(
        now.iter()
            .copied()
            .filter(|&k| k != Key::Kind(*news))
            .collect::<Vec<_>>(),
        mine
    );
}

#[test]
fn view_search_knows_plain_words() {
    let mut c = Campaign::default();
    for &i in Item::ALL {
        c.stash[i as usize] = 1;
    }
    let find = |q: &str| -> Vec<Item> {
        let v = c.grid(Holder::Storage, Filter::All, q);
        v.iter().map(|x| x.item).collect()
    };
    for (q, i) in [
        ("potion", Item::Elixir),
        ("heal", Item::Minor),
        ("armor", Item::Mail),
        ("Armour", Item::Mail),
        ("gun", Item::Rifle),
        ("ammo", Item::Shells),
        ("ARROW", Item::Arrow),
        ("money", Item::Gold),
        ("helmet", Item::Kettle),
        ("blood", Item::Flask),
        ("gem", Item::Rain),
        ("miners", Item::Jerkin),
    ] {
        assert!(find(q).contains(&i), "{q}");
    }
    assert!(!find("gun").contains(&Item::Sword));
    assert!(find("no such thing").is_empty());
    let both = find("two hands sword");
    assert!(both.contains(&Item::Claymore) && !both.contains(&Item::Dagger));
}

/// What a field shows is what is sold. A rolled copy never goes in place of
/// a plain one that is worn or a favourite.
#[test]
fn price_sale_never_takes_a_rolled_copy_for_a_plain_one() {
    let (mut g, h) = shop();
    let p = Person::Christof;
    let b = &mut g.campaign.bag;
    b.add(Item::Kettle, 2);
    let own = Piece::example(Item::Kettle, 51, Item::Rain);
    b.pieces.0.push(own);
    put_on(b, Pick::Kind(Item::Kettle, 1), Slot::Head).unwrap();
    let one = Pick::Kind(Item::Kettle, 1);
    let sale = g.sell(&h, &[(p, one)]).unwrap();
    assert!(sale.sold.is_empty() && g.campaign.exact(CHRISTOF, 51).is_some());
    assert_eq!(sale.refused[0].reason, "Equipped items are not for sale.");
    holder::take_off(&mut g.campaign.bag, Slot::Head);
    g.campaign.tags.set_favourite(one.into(), true);
    let sale = g.sell(&h, &[(p, one)]).unwrap();
    assert!(sale.sold.is_empty() && g.campaign.exact(CHRISTOF, 51).is_some());
    assert_eq!(sale.refused[0].reason, "Favourites are not for sale.");
    // Asked for both, the rolled one goes and the rest is named.
    let sale = g.sell(&h, &[(p, Pick::Kind(Item::Kettle, 2))]).unwrap();
    assert_eq!(sale.sold[0].piece.map(|p| p.mark), Some(51));
    assert_eq!((sale.sold.len(), sale.refused.len()), (1, 1));
    assert_eq!(sale.refused[0].n, 1);
    assert!(g.campaign.valid());
}

/// Whatever is bought, sold and bought back, the purse never grows.
#[test]
fn price_no_round_through_a_shop_makes_money() {
    let (mut g, h) = shop();
    let p = Person::Christof;
    for v in [Visit::Smith, Visit::Unorna] {
        g.story.shop = Some(v);
        for (k, &(item, n, price)) in g.stock(v).iter().enumerate() {
            let paid = price::plain(item, false).unwrap();
            for part in 1..=n {
                let lots = u32::from(paid.paid(part)) * u32::from(n.div_ceil(part));
                assert!(lots <= u32::from(price), "{} {k}", item.name());
            }
            // The best roll still brings no more than the shelf asks.
            assert!(
                paid.coins * values::quality(inventory::forge::Quality::Relic) / 200
                    <= u32::from(price) * paid.lot
            );
        }
    }
    g.campaign.bag.add(Item::Gold, 9);
    g.campaign.bag.add(Item::Arrow, 16);
    let mut wealth = g.campaign.bag.wealth();
    for _ in 0..20 {
        g.sell(&h, &[(p, Pick::Kind(Item::Arrow, 8))]).unwrap();
        g.buy_back(&h, 0).unwrap();
        assert!(g.campaign.bag.wealth() <= wealth);
        wealth = g.campaign.bag.wealth();
    }
}

#[test]
fn price_sale_of_a_loaded_gun_loses_no_round() {
    let (mut g, h) = shop();
    let b = &mut g.campaign.bag;
    b.add(Item::Pistol, 1);
    b.add(Item::Nine, 30);
    assert!(b.reload(Gun::Pistol) > 0);
    let p = Person::Christof;
    let list = [(p, Pick::Kind(Item::Pistol, 1))];
    // A purse of rounds that takes no more: the gun stays.
    let rounds = g.campaign.bag.count(Item::Nine);
    g.campaign.bag.add(Item::Nine, u16::MAX);
    let sale = g.sell(&h, &list).unwrap();
    assert!(sale.sold.is_empty() && g.campaign.bag.count(Item::Pistol) == 1);
    assert_eq!(
        sale.refused[0].reason,
        "Make room for the ammunition first."
    );
    for _ in 0..u16::MAX - rounds {
        g.campaign.bag.take(Item::Nine);
    }
    assert_eq!(g.sell(&h, &list).unwrap().sold.len(), 1);
    assert_eq!(g.campaign.bag.count(Item::Nine), 30);
}

#[test]
fn tags_survive_the_largest_number() {
    let mut c = company();
    c.number_goods();
    let mut v = serde_json::to_value(&c.tags).unwrap();
    v["marks"][0]["number"] = u32::MAX.into();
    c.tags = serde_json::from_value(v).unwrap();
    let mut all = Item::ALL.iter();
    let new = all.find(|&&i| c.tags.number(Key::Kind(i)) == 0).copied();
    let new = new.unwrap();
    c.bag.add(new, 1);
    c.number_goods();
    assert!(c.tags.unseen(Key::Kind(new)));
}
