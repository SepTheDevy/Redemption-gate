use super::*;
use crate::gate::{
    Action, Gate, Handle, Kind, Unit,
    inventory::Bag,
    party::Person,
    prague::Room::Place,
    transfer::{Moved, Pick},
    vitae::Vitae,
};

const WHY: &str = "Sold out. New goods arrive when you finish a quest.";
const LEAD: Person = Person::Christof;

/// Every merchant where the story has them, before or after the Embrace.
const MERCHANTS: [(Room, Visit, Keeper, bool); 11] = [
    (Place(13), Visit::Smith, Keeper::Jiri, false),
    (Place(13), Visit::Smith, Keeper::Jiri, true),
    (Room::Shop, Visit::Unorna, Keeper::Unorna, false),
    (Place(16), Visit::Unorna, Keeper::Unorna, true),
    (Place(47), Visit::Unorna, Keeper::Orvus, true),
    (Place(56), Visit::Smith, Keeper::Friedrich, true),
    (Place(79), Visit::Event(65), Keeper::Otto, true),
    (Place(90), Visit::Event(53), Keeper::Sumner, true),
    (Place(91), Visit::Event(45), Keeper::Club, true),
    (Place(109), Visit::Event(55), Keeper::Hank, true),
    (Place(111), Visit::Event(33), Keeper::Emelia, true),
];

/// Christof at the counter with four hundred silver.
fn customer(room: Room, v: Visit, vampire: bool) -> (Gate, Handle) {
    let mut c = Campaign::default().with_finds(1234);
    c.journey.room = room;
    c.journey.story.hex.met = vampire;
    c.journey.vitae = vampire.then(|| Vitae::christof(true));
    c.bag.add(Item::Gold, 20);
    let mut g = Gate::new(1, c, None);
    g.units.push(Unit::new(1, 1, Kind::Christof, [0.; 3], 0));
    g.story.shop = Some(v);
    (g, Handle(crate::live::Live::new(Default::default())))
}
fn left(g: &Gate, item: Item) -> u8 {
    g.left(&g.campaign, g.story.shop.unwrap(), item)
}
fn buy(g: &mut Gate, h: &Handle, item: Item, n: u16) -> Result<Moved, String> {
    g.buy(h, &[(item, n)], LEAD)
}
/// Buys one lot after the other until there is no more, and says why. The
/// goods go home at once and the purse is full, so neither ends it.
fn clear(g: &mut Gate, h: &Handle, item: Item) -> (u8, String) {
    for n in 0..=u8::MAX {
        if g.restocks(g.story.shop.unwrap(), item) {
            g.campaign.bag = Bag::empty();
        }
        g.campaign.bag.add(Item::Gold, 20);
        if let Err(why) = buy(g, h, item, 1) {
            return (n, why);
        }
    }
    panic!("{} never runs out", item.name());
}
fn json(c: &Campaign) -> serde_json::Value {
    serde_json::to_value(c).unwrap()
}

#[test]
fn every_merchant_runs_out_and_says_when_there_is_more() {
    for (room, v, keeper, vampire) in MERCHANTS {
        assert_eq!(Keeper::at(room, v), keeper);
        let (mut g, h) = customer(room, v, vampire);
        let full = g.goods();
        assert!(!full.is_empty(), "{keeper:?}");
        for cell in &full {
            let at = format!("{} at {keeper:?}", cell.item.name());
            let again = g.restocks(v, cell.item);
            assert_eq!(cell.left, again.then(|| lots(cell.item)), "{at}");
            let (n, why) = clear(&mut g, &h, cell.item);
            match again {
                true => assert_eq!((n, &why[..]), (lots(cell.item), WHY), "{at}"),
                false => assert_eq!((n, &why[..]), (1, "It is already sold."), "{at}"),
            }
        }
        // What comes again keeps its place and its price.
        let shown = |c: &crate::gate::transfer::Cell| (c.item, c.n, c.price);
        let rest = full.iter().filter(|c| g.restocks(v, c.item));
        let now = g.goods();
        assert!(now.iter().map(shown).eq(rest.map(shown)), "{keeper:?}");
        assert!(now.iter().all(|c| c.left == Some(0) && c.held() == 0));
        assert_eq!(g.campaign.armoury.shelves.len(), 1);
        assert!(valid(&g.campaign.armoury.shelves));
    }
}

/// A fight needs more than one lot, so the shelf has them at once.
#[test]
fn supplies_come_in_plenty_and_made_pieces_do_not() {
    use Item::*;
    for i in Item::ALL.iter().copied() {
        let most = if i.slot().is_some() { 3 } else { 12 };
        assert!((1..=most).contains(&lots(i)), "{}", i.name());
    }
    let (mut g, h) = customer(Place(79), Visit::Event(65), true);
    for ammo in [Nine, Cartridges, RifleAmmo, Shells] {
        let lot = g.goods().into_iter().find(|c| c.item == ammo).unwrap();
        assert!(lot.held() >= 72, "{} {}", ammo.name(), lot.held());
    }
    // The purse is empty before the shelf is.
    let n = g.lots(Shells);
    assert_eq!((n, left(&g, Shells)), (8, 12));
    let got = buy(&mut g, &h, Shells, 12).unwrap();
    assert_eq!((got.done[0].n, got.refused[0].n), (8 * 20, 4));
    assert_eq!(got.refused[0].reason, "Not enough cash.");
}

#[test]
fn asking_for_more_than_there_is_buys_the_rest() {
    let (mut g, h) = customer(Place(13), Visit::Smith, true);
    let rich = g.campaign.bag.wealth();
    let had = g.campaign.bag.count(Item::Arrow);
    buy(&mut g, &h, Item::Arrow, 10).unwrap();
    assert_eq!((left(&g, Item::Arrow), g.lots(Item::Arrow)), (2, 2));
    let got = buy(&mut g, &h, Item::Arrow, 5).unwrap();
    assert_eq!((got.done[0].n, got.refused[0].n), (16, 3));
    assert_eq!(got.refused[0].reason, WHY);
    assert_eq!(g.campaign.bag.count(Item::Arrow), had + 96);
    assert_eq!(g.campaign.bag.wealth(), rich - 48);
    assert_eq!((left(&g, Item::Arrow), g.lots(Item::Arrow)), (0, 0));
    // The other goods are not touched by it.
    assert_eq!(left(&g, Item::Spear), lots(Item::Spear));
}

#[test]
fn a_finished_quest_brings_new_goods() {
    let v = Visit::Unorna;
    let (mut g, h) = customer(Room::Shop, v, false);
    // Before the Embrace: the night attack, then the visit to Anezka.
    let quests: [fn(&mut Campaign); 2] = [
        |c| c.journey.night.defeated.extend([62, 63]),
        |c| c.journey.oath = Some(true),
    ];
    for finish in quests {
        assert_eq!(clear(&mut g, &h, Item::Minor).0, 8);
        // Time alone brings nothing, nor does a walk to another room.
        g.campaign.journey.room = Place(16);
        assert_eq!(left(&g, Item::Minor), 0);
        g.campaign.journey.room = Room::Shop;
        finish(&mut g.campaign);
        assert_eq!(left(&g, Item::Minor), 8);
        // The old gaps are forgotten with the first new purchase.
        buy(&mut g, &h, Item::Holy, 1).unwrap();
        assert_eq!((left(&g, Item::Minor), left(&g, Item::Holy)), (8, 5));
        assert_eq!(g.campaign.armoury.shelves.len(), 1);
    }
    // After it: every chapter counts.
    let (mut g, h) = customer(Place(16), v, true);
    assert_eq!(clear(&mut g, &h, Item::Flask).0, 8);
    let before = goals::finished(&g.campaign);
    let abbey = &mut g.campaign.journey.story;
    (abbey.joined, abbey.coffin, abbey.fed) = (true, true, true);
    assert_ne!(goals::finished(&g.campaign), before);
    assert_eq!(left(&g, Item::Flask), 8);
}

#[test]
fn undoing_a_purchase_puts_it_back_on_the_shelf() {
    let (mut g, h) = customer(Place(13), Visit::Smith, true);
    buy(&mut g, &h, Item::Arrow, 2).unwrap();
    let before = json(&g.campaign);
    for item in [Item::Arrow, Item::Helm] {
        let had = left(&g, item);
        buy(&mut g, &h, item, 2).unwrap();
        assert_eq!(left(&g, item), had - 2);
        g.undo(&h).unwrap();
        assert_eq!(left(&g, item), had);
        assert_eq!(json(&g.campaign)["armoury"], before["armoury"]);
    }
}

/// Selling a piece and buying again would roll it anew without end.
#[test]
fn what_is_sold_to_a_merchant_does_not_fill_his_shelf() {
    let (mut g, h) = customer(Place(13), Visit::Smith, true);
    let got = buy(&mut g, &h, Item::Helm, 2).unwrap();
    assert_eq!(left(&g, Item::Helm), 0);
    let picks: Vec<Pick> = got.picks();
    let list: Vec<_> = picks.into_iter().map(|p| (LEAD, p)).collect();
    let sale = g.sell(&h, &list).unwrap();
    assert!(!sale.sold.is_empty());
    assert_eq!(left(&g, Item::Helm), 0);
    assert_eq!(buy(&mut g, &h, Item::Helm, 1).unwrap_err(), WHY);
    // His own things can be bought back all the same.
    let had = g.campaign.bag.count(Item::Helm);
    g.buy_back(&h, 0).unwrap();
    assert!(g.campaign.bag.count(Item::Helm) > had);
    assert_eq!(left(&g, Item::Helm), 0);
}

#[test]
fn a_save_keeps_the_gaps_and_an_older_one_finds_full_shelves() {
    let (mut g, h) = customer(Place(13), Visit::Smith, true);
    assert!(json(&g.campaign)["armoury"].get("shelves").is_none());
    buy(&mut g, &h, Item::Arrow, 3).unwrap();
    buy(&mut g, &h, Item::Shield, 1).unwrap();
    let saved = json(&g.campaign);
    let read = |v: &serde_json::Value| serde_json::from_value::<Campaign>(v.clone()).unwrap();
    let shelf = |c: &Campaign, i| c.left(Keeper::Jiri, i);
    let same = read(&saved);
    assert_eq!(same.armoury, g.campaign.armoury);
    assert_eq!(
        (shelf(&same, Item::Arrow), shelf(&same, Item::Shield)),
        (9, 1)
    );
    // From before the rule.
    let mut old = saved.clone();
    old["armoury"].as_object_mut().unwrap().remove("shelves");
    let old = read(&old);
    assert!(old.armoury.shelves.is_empty());
    assert_eq!(shelf(&old, Item::Arrow), 12);

    let sound = |all: &serde_json::Value| {
        let all: Vec<Shelf> = serde_json::from_value(all.clone()).unwrap();
        valid(&all)
    };
    let all = saved["armoury"]["shelves"].clone();
    assert!(sound(&all));
    let mut twice = all.clone();
    twice.as_array_mut().unwrap().push(all[0].clone());
    assert!(!sound(&twice), "one merchant twice");
    let mut kind = all.clone();
    let first = kind[0]["gone"][0].clone();
    kind[0]["gone"].as_array_mut().unwrap().push(first);
    assert!(!sound(&kind), "one kind twice");
    let mut none = all.clone();
    none[0]["gone"][0][1] = 0.into();
    assert!(!sound(&none), "nothing bought");
    // A later version may bring fewer lots than were bought.
    let mut many = all.clone();
    many[0]["gone"][0][1] = 200.into();
    assert!(sound(&many));
    let mut c = same;
    c.armoury.shelves = serde_json::from_value(many).unwrap();
    assert_eq!(shelf(&c, Item::Arrow), 0);
}

#[test]
fn two_rooms_of_one_merchant_share_a_shelf_and_two_merchants_do_not() {
    let (mut g, h) = customer(Room::Shop, Visit::Unorna, false);
    buy(&mut g, &h, Item::Holy, 2).unwrap();
    for (room, there) in [(Place(16), 4), (Place(47), 6), (Room::Shop, 4)] {
        g.campaign.journey.room = room;
        assert_eq!(left(&g, Item::Holy), there, "{room:?}");
    }
    // Hank and Otto sell the same arms.
    let (mut g, h) = customer(Place(79), Visit::Event(65), true);
    buy(&mut g, &h, Item::Pistol, 2).unwrap();
    assert_eq!(left(&g, Item::Pistol), 0);
    g.campaign.journey.room = Place(109);
    g.story.shop = Some(Visit::Event(55));
    assert_eq!(left(&g, Item::Pistol), 2);
}

/// The archived window counts from the same shelf.
#[test]
fn the_old_window_stops_at_the_last_lot_too() {
    let v = Visit::Unorna;
    let (mut g, h) = customer(Place(16), v, true);
    let i = g.rows(v).iter().position(|r| r.0 == Item::Flask).unwrap();
    for n in 1..=10_u32 {
        g.trade(&h, v, Action::Trade(i, false));
        let got = n.min(8);
        assert_eq!(u32::from(g.campaign.bag.count(Item::Flask)), got);
        assert_eq!(g.campaign.bag.wealth(), 400 - 6 * got);
    }
    // He still takes them.
    g.trade(&h, v, Action::Trade(i, true));
    assert_eq!((g.campaign.bag.wealth(), left(&g, Item::Flask)), (355, 0));
}
