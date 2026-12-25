use super::*;

const FIVE: [Pick; 5] = [
    Pick::Kind(Item::Sword, 1),
    Pick::Kind(Item::Arrow, 10),
    Pick::Kind(Item::Minor, 2),
    Pick::Kind(Item::Holy, 1),
    Pick::Kind(Item::Stake, 1),
];

fn stocked() -> (Gate, Handle) {
    let (mut g, h) = gate();
    let b = &mut g.campaign.bag;
    [
        Item::Holy,
        Item::Stake,
        Item::Torch,
        Item::Spear,
        Item::Shield,
    ]
    .into_iter()
    .chain([Item::Boots, Item::Kettle, Item::Dagger])
    .for_each(|i| b.add(i, 2));
    (g, h)
}

#[test]
fn transfer_five_items_to_a_companion_is_one_save() {
    let (mut g, h) = stocked();
    let old = FIVE.map(|p| {
        g.campaign
            .count_in(WILHEM, g.campaign.item_of(CHRISTOF, p).unwrap())
    });
    let m = g
        .transfer_batch(&h, &FIVE, CHRISTOF, WILHEM, false)
        .unwrap();
    assert_eq!((m.done.len(), m.refused.len()), (5, 0));
    assert_eq!(g.shelf.saves, 1);
    for (p, old) in FIVE.iter().zip(old) {
        let Pick::Kind(i, n) = *p else { continue };
        assert_eq!(g.campaign.count_in(WILHEM, i), old + n);
    }
    // The save and the figures hold the new state.
    assert!(g.checkpoint.bag_of(Person::Wilhem) == g.campaign.bag_of(Person::Wilhem));
    let i = g.campaign.party.index(Person::Wilhem).unwrap();
    let c = g.campaign.sheet(i);
    assert!(same(&g.units[i].f, &Gate::equipped_fighter(&c, 0)));
}

#[test]
fn transfer_ten_items_to_storage_is_one_save_everywhere() {
    let (mut g, h) = stocked();
    // Storing works on the road, taking out does not.
    g.campaign.journey.room = prague::Room::Place(9);
    let b = &g.campaign.bag;
    let list: Vec<Pick> = b
        .order
        .iter()
        .filter(|&&i| b.spare(i) > 0 && !matches!(i, Item::Silver | Item::Gold))
        .map(|&i| Pick::Kind(i, 1))
        .take(10)
        .collect();
    assert_eq!(list.len(), 10);
    let m = g
        .transfer_batch(&h, &list, CHRISTOF, Holder::Storage, false)
        .unwrap();
    assert_eq!((m.done.len(), g.shelf.saves), (10, 1));
    let back = g.transfer_batch(&h, &list, Holder::Storage, CHRISTOF, false);
    assert_eq!(back, Err(Halt::No(AWAY.into())));
    assert_eq!(g.note, AWAY);
    g.campaign.journey.room = prague::Room::Place(17);
    let back = g.transfer_batch(&h, &list, Holder::Storage, CHRISTOF, false);
    assert_eq!((back.unwrap().done.len(), g.shelf.saves), (10, 2));
}

#[test]
fn transfer_that_moves_nothing_saves_nothing() {
    let (mut g, h) = gate();
    let none = [Pick::Exact(1)];
    let m = g
        .transfer_batch(&h, &none, CHRISTOF, WILHEM, false)
        .unwrap();
    assert!(m.done.is_empty() && !g.note.is_empty());
    assert_eq!(g.shelf.saves, 0);
    assert!(!g.can_undo());
}

#[test]
fn transfer_in_a_fight_only_lets_one_stack_fall() {
    let (mut g, h) = gate();
    g.phase = Phase::Player;
    let one = [Pick::Kind(Item::Arrow, 10)];
    let feet = Holder::Ground(g.units[HERO].at);
    for (from, to) in [
        (CHRISTOF, WILHEM),
        (WILHEM, CHRISTOF),
        (CHRISTOF, Holder::Storage),
        (Holder::Storage, CHRISTOF),
        (WILHEM, feet),
        (feet, CHRISTOF),
        (CHRISTOF, Holder::Ground([200., 8., 0.])),
    ] {
        let r = g.transfer_batch(&h, &one, from, to, false);
        assert_eq!(r, Err(Halt::No("Not during a fight.".into())));
    }
    assert!(g.transfer_batch(&h, &FIVE, CHRISTOF, feet, false).is_err());
    let dice = g.rng;
    g.transfer_batch(&h, &one, CHRISTOF, feet, false).unwrap();
    assert!(g.units[HERO].acted && g.shelf.saves == 0 && !g.can_undo());
    assert!(format!("{dice:?}") == format!("{:?}", g.rng));
    // The action is spent now.
    let r = g.transfer_batch(&h, &one, CHRISTOF, feet, false);
    assert_eq!(r, Err(Halt::No("Wait for a free action.".into())));
}

/// What a round adds to the figures of the others stays until it ends.
#[test]
fn transfer_in_a_fight_leaves_the_figures_of_the_others_alone() {
    let (mut g, h) = gate();
    g.phase = Phase::Player;
    g.units[1].f.mods.kit.first = !g.units[1].f.mods.kit.first;
    let live = g.units[1].f;
    let feet = Holder::Ground(g.units[HERO].at);
    let one = [Pick::Kind(Item::Arrow, 10)];
    g.transfer_batch(&h, &one, CHRISTOF, feet, false).unwrap();
    assert!(same(&g.units[1].f, &live));
    // The coat of the leader changes nothing for them either.
    let (mut g, h) = gate();
    g.phase = Phase::Player;
    g.units[1].f.mods.kit.first = !g.units[1].f.mods.kit.first;
    let p = Person::Christof;
    let sword = Pick::Kind(Item::Sword, 1);
    holder::take_off(&mut g.campaign.bag, Slot::Main);
    g.wear(&h, CHRISTOF, sword, p, Slot::Main).unwrap();
    assert!(same(&g.units[1].f, &live));
}

/// Hands that hold a foe or lie in wait do not reach for things.
#[test]
fn transfer_asks_the_same_as_the_old_drop() {
    let (mut g, h) = gate();
    let feet = Holder::Ground(g.units[HERO].at);
    let one = [Pick::Kind(Item::Arrow, 1)];
    g.rules.surprise = Some((1, true));
    assert!(!g.can_drop());
    for (from, to) in [(CHRISTOF, feet), (CHRISTOF, Holder::Storage)] {
        assert!(g.may_move(from, to).is_err());
        assert!(g.transfer_batch(&h, &one, from, to, false).is_err());
    }
    assert!(g.take_all(&h, Person::Wilhem).is_err());
    g.rules.surprise = None;
    assert!(g.may_move(CHRISTOF, feet).is_ok());
}

#[test]
fn transfer_keeps_the_heaps_on_the_floor_in_step() {
    let (mut g, h) = gate();
    let feet = Holder::Ground(g.units[HERO].at);
    let arrows = [Pick::Kind(Item::Arrow, 30)];
    g.transfer_batch(&h, &arrows, CHRISTOF, feet, false)
        .unwrap();
    let heap = |g: &Gate| {
        let mut s = g.sites.iter();
        let s = s.find(|s| s.kind == SiteKind::Dropped && !s.used);
        s.map(|s| s.loot.clone())
    };
    assert_eq!(heap(&g), Some(vec![(Item::Arrow, 30)]));
    let some = [Pick::Kind(Item::Arrow, 12)];
    g.transfer_batch(&h, &some, feet, WILHEM, false).unwrap();
    assert_eq!(heap(&g), Some(vec![(Item::Arrow, 18)]));
    g.transfer_batch(&h, &arrows, feet, WILHEM, false).unwrap();
    assert_eq!(heap(&g), None);
    // Too far to reach down.
    let far = Holder::Ground([12. + REACH + 5., 8., 0.]);
    let r = g.transfer_batch(&h, &[Pick::Kind(Item::Minor, 1)], CHRISTOF, far, false);
    assert_eq!(r, Err(Halt::No("That is too far away.".into())));
}

#[test]
fn transfer_asks_before_a_favourite_is_dropped() {
    let (mut g, h) = gate();
    g.mark_favourite(Key::Kind(Item::Arrow), true);
    let feet = Holder::Ground(g.units[HERO].at);
    let list = [Pick::Kind(Item::Arrow, 5), Pick::Kind(Item::Minor, 1)];
    let r = g.transfer_batch(&h, &list, CHRISTOF, feet, false);
    let Err(Halt::Ask(text)) = r else {
        panic!("{r:?}")
    };
    assert!(text.contains(Item::Arrow.name()));
    assert_eq!(g.campaign.count_in(feet, Item::Arrow), 0);
    // A companion and the storage are no loss.
    assert!(g.transfer_batch(&h, &list, CHRISTOF, WILHEM, false).is_ok());
    assert!(g.transfer_batch(&h, &list, WILHEM, feet, true).is_ok());
    assert_eq!(g.campaign.count_in(feet, Item::Arrow), 5);
    let on_floor = g.campaign.cells(feet);
    assert!(
        on_floor
            .iter()
            .any(|c| c.item == Item::Arrow && c.favourite)
    );
}

#[test]
fn transfer_undo_restores_the_batch_once() {
    let (mut g, h) = stocked();
    let before = (totals(&g.campaign), g.campaign.bag.clone());
    // The worn blade goes along and comes back worn.
    let b = &mut g.campaign.bag;
    if !b.worn(Item::Sword) {
        b.equip(Item::Sword);
    }
    let worn = g.campaign.bag.clone();
    let all = [Pick::Kind(Item::Sword, 9), Pick::Kind(Item::Minor, 3)];
    g.transfer_batch(&h, &all, CHRISTOF, WILHEM, false).unwrap();
    assert!(!g.campaign.bag.worn(Item::Sword) && g.can_undo());
    g.undo(&h).unwrap();
    assert!(g.campaign.bag == worn && totals(&g.campaign) == before.0);
    assert_eq!(g.shelf.saves, 2);
    assert_eq!(g.undo(&h), Err("Nothing to undo.".into()));
}

#[test]
fn transfer_undo_works_while_the_things_are_untouched() {
    let (mut g, h) = stocked();
    let start = g.campaign.count_in(CHRISTOF, Item::Minor);
    let stakes = g.campaign.bag.count(Item::Stake);
    let list = [Pick::Kind(Item::Minor, 3), Pick::Kind(Item::Stake, 2)];
    g.transfer_batch(&h, &list, CHRISTOF, Holder::Storage, false)
        .unwrap();
    // Something else changed in the meantime. The batch still goes back.
    g.campaign.bag.add(Item::Gold, 1);
    assert!(g.can_undo());
    g.undo(&h).unwrap();
    assert_eq!(g.campaign.count_in(CHRISTOF, Item::Minor), start);
    assert_eq!(g.campaign.bag.count(Item::Stake), stakes);
    // Part of it is gone: nothing at all goes back.
    g.transfer_batch(&h, &list, CHRISTOF, Holder::Storage, false)
        .unwrap();
    g.campaign.stash[Item::Stake as usize] -= 1;
    assert!(!g.can_undo());
    let held = g.campaign.bag.clone();
    assert!(g.undo(&h).is_err() && g.campaign.bag == held);
}

#[test]
fn transfer_undo_does_not_follow_into_another_room() {
    let (mut g, h) = gate();
    let feet = Holder::Ground(g.units[HERO].at);
    g.transfer_batch(&h, &[Pick::Kind(Item::Minor, 3)], CHRISTOF, feet, false)
        .unwrap();
    g.units[HERO].at = [12. - REACH - 50., 8., 0.];
    assert!(!g.can_undo());
    g.units[HERO].at = [12., 8., 0.];
    assert!(g.can_undo());
    g.campaign.journey.room = prague::Room::Place(9);
    assert!(!g.can_undo());
}
