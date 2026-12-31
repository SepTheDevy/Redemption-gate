use super::*;
use crate::gate::transfer::wear::put_on;
use ballistics::Equipment;
use inventory::{Bag, Piece, forge::mix};
use vtm_game::rpg::dark_ages;

mod align;
mod batch;
mod estate;
mod figures;
mod goods;
pub(in crate::gate) mod loot;
mod outfits;
mod wear;

pub(super) const HERE: Holder = Holder::Ground([12., 8., 0.]);
const THERE: Holder = Holder::Ground([400., 8., 0.]);
pub(super) const CHRISTOF: Holder = Holder::Person(Person::Christof);
pub(super) const WILHEM: Holder = Holder::Person(Person::Wilhem);
const ALL: [Holder; 6] = [
    CHRISTOF,
    WILHEM,
    Holder::Person(Person::Serena),
    Holder::Storage,
    HERE,
    THERE,
];

/// Three people, goods of every sort, rolled copies and a loaded pistol.
pub(in crate::gate) fn company() -> Campaign {
    use Item::*;
    let mut c = Campaign::default();
    c.recruit_wilhem();
    c.journey.story.north.shem = chronicle::Shem::Garinol;
    c.recruit_serena();
    let b = &mut c.bag;
    for (i, n) in [(Sword, 2), (Mail, 2), (Pistol, 2), (Nine, 40), (Rain, 3)] {
        b.add(i, n);
    }
    b.pieces.0.push(Piece::example(Mail, 901, Thorn));
    b.pieces.0.push(Piece::example(Sword, 902, Quill));
    assert!(b.reload(Gun::Pistol) > 0);
    b.add(Nine, 40 - b.count(Nine));
    c.stash[Arrow as usize] = 60;
    c.stash[Boots as usize] = 2;
    c.stored.0.push(Piece::example(Boots, 903, Rain));
    assert!(c.bags_valid());
    c
}

fn bags(c: &Campaign) -> Vec<&Bag> {
    c.people().iter().filter_map(|&p| c.bag_of(p)).collect()
}
/// Everything there is, rounds in magazines and marks of rolled copies.
pub(in crate::gate) fn totals(c: &Campaign) -> (Vec<u32>, Vec<u64>) {
    let mut n = vec![0_u32; Item::ALL.len()];
    let mut marks: Vec<u64> = c.stored.0.iter().map(|p| p.mark).collect();
    for b in bags(c) {
        for &i in Item::ALL {
            n[i as usize] += u32::from(b.count(i));
        }
        for g in Gun::ALL {
            n[g.ammo() as usize] += u32::from(b.load(g).total());
        }
        marks.extend(b.pieces.0.iter().map(|p| p.mark));
    }
    for (k, s) in c.stash.iter().enumerate() {
        n[k] += u32::from(*s);
    }
    for p in &c.ground {
        for &(i, s) in &p.stacks {
            n[i as usize] += u32::from(s);
        }
        marks.extend(p.pieces.0.iter().map(|p| p.mark));
    }
    marks.sort_unstable();
    (n, marks)
}
fn goods(c: &Campaign, h: Holder) -> Vec<Pick> {
    let own = c.pieces_in(h);
    let kinds = Item::ALL.iter().filter(|&&i| c.count_in(h, i) > 0);
    kinds
        .map(|&i| Pick::Kind(i, c.count_in(h, i)))
        .chain(own.iter().map(|p| Pick::Exact(p.mark)))
        .collect()
}

#[test]
fn transfer_works_between_every_pair_of_holders() {
    for from in ALL {
        for to in ALL {
            let mut c = company();
            let before = totals(&c);
            if from != CHRISTOF {
                let list = [Pick::Kind(Item::Rain, 2), Pick::Exact(901)];
                let m = c.move_items(&list, CHRISTOF, from).unwrap();
                assert_eq!((m.done.len(), m.refused.len()), (2, 0));
            }
            let there = c.count_in(to, Item::Rain);
            let m = c.move_items(&[Pick::Exact(901), Pick::Kind(Item::Rain, 2)], from, to);
            if from == to {
                assert!(m.is_err());
                continue;
            }
            assert_eq!(m.unwrap().done.len(), 2, "{from:?} {to:?}");
            assert!(c.exact(to, 901).is_some() && c.exact(from, 901).is_none());
            assert_eq!(c.count_in(to, Item::Rain), there + 2);
            assert_eq!(totals(&c), before);
            assert!(c.bags_valid());
        }
    }
}

#[test]
fn transfer_never_changes_the_totals_in_random_batches() {
    let mut seed = 0x5eed_u64;
    let mut roll = |n: usize| {
        seed = mix(seed);
        (seed % n.max(1) as u64) as usize
    };
    let mut c = company();
    let before = totals(&c);
    let (mut moved, mut refused) = (0, 0);
    for round in 0..20_000 {
        let (from, to) = (ALL[roll(ALL.len())], ALL[roll(ALL.len())]);
        let have = goods(&c, from);
        let mut list = Vec::new();
        for _ in 0..=roll(4) {
            list.push(match have.get(roll(have.len() + 1)) {
                Some(&Pick::Kind(i, n)) => Pick::Kind(i, roll(usize::from(n) + 2) as u16),
                Some(&p) => p,
                None => Pick::Exact(roll(99) as u64),
            });
        }
        if roll(5) == 0
            && let Holder::Person(p) = from
            && let Some(&Pick::Kind(i, _)) = have.get(roll(have.len()))
        {
            c.bag_of_mut(p).unwrap().equip(i);
        }
        if let Ok(m) = c.move_items(&list, from, to) {
            moved += m.done.len();
            refused += m.refused.len();
        }
        assert!(c.bags_valid(), "round {round}");
        assert_eq!(totals(&c), before, "round {round} {from:?} {to:?} {list:?}");
    }
    assert!(c.bags_valid());
    assert!(moved > 10_000 && refused > 1_000, "{moved} {refused}");
}

#[test]
fn transfer_stops_at_twice_the_load_and_names_the_person() {
    let mut c = company();
    c.stash[Item::Plate as usize] = 40;
    let limit = 2 * c.capacity_of(Person::Wilhem).unwrap();
    let list = [Pick::Kind(Item::Plate, 40), Pick::Kind(Item::Arrow, 10)];
    let m = c.move_items(&list, Holder::Storage, WILHEM).unwrap();
    let b = c.bag_of(Person::Wilhem).unwrap();
    let plate = u32::from(Item::Plate.weight());
    assert!(b.weight_tenths() < limit);
    assert!(b.count(Item::Plate) > 0);
    assert!(b.weight_tenths() + plate >= limit);
    // The heavy rest stays in storage and the light goods still go through.
    let left = 40 - b.count(Item::Plate);
    assert_eq!(c.stash[Item::Plate as usize], left);
    assert_eq!(m.refused[0].n, left);
    assert_eq!(m.refused[0].reason, "Wilhem cannot carry more.");
    assert!(m.count(Item::Arrow) > 0);
    // Storage itself never says no for weight, and nothing went there alone.
    let list = [Pick::Kind(Item::Plate, 99)];
    assert!(
        c.move_items(&list, WILHEM, Holder::Storage)
            .unwrap()
            .refused
            .is_empty()
    );
    assert_eq!(c.stash[Item::Plate as usize], 40);
}

#[test]
fn transfer_takes_ordinary_copies_first_and_an_exact_copy_alone() {
    let mut c = company();
    // One worn, one ordinary and one rolled sword.

    assert_eq!(c.bag.count(Item::Sword), 3);
    let m = c
        .move_items(&[Pick::Kind(Item::Sword, 1)], CHRISTOF, WILHEM)
        .unwrap();
    assert_eq!(m.picks(), [Pick::Kind(Item::Sword, 1)]);
    assert!(c.bag.worn(Item::Sword));
    let m = c.move_items(&[Pick::Exact(902)], CHRISTOF, WILHEM).unwrap();
    assert_eq!(m.picks(), [Pick::Exact(902)]);
    assert_eq!(c.exact(WILHEM, 902).unwrap().stones[0], Some(Item::Quill));
    // The last one is worn and comes off by itself.
    let m = c
        .move_items(&[Pick::Kind(Item::Sword, 9)], CHRISTOF, WILHEM)
        .unwrap();
    assert_eq!(m.count(Item::Sword), 1);
    assert_eq!(c.bag.get(Slot::Main), None);
    let m = c.move_items(&[Pick::Exact(902)], CHRISTOF, WILHEM).unwrap();
    assert!(m.done.is_empty() && m.refused.len() == 1);
    assert!(c.bags_valid());
}

#[test]
fn transfer_takes_a_worn_exact_copy_off_and_leaves_its_twin() {
    let mut c = company();
    assert!(c.bag.wear_piece(901));
    let m = c.move_items(&[Pick::Exact(901)], CHRISTOF, WILHEM).unwrap();
    assert_eq!(m.done.len(), 1);
    assert_eq!(
        (c.bag.count(Item::Mail), c.bag.worn(Item::Mail)),
        (1, false)
    );
    assert!(!c.exact(WILHEM, 901).unwrap().worn && c.bags_valid());
}

#[test]
fn transfer_sends_guns_before_their_rounds() {
    let mut c = company();
    let loaded = u16::from(c.bag.load(Gun::Pistol).total());
    assert!(loaded > 0);
    let list = [Pick::Kind(Item::Nine, 40), Pick::Kind(Item::Pistol, 2)];
    c.move_items(&list, CHRISTOF, WILHEM).unwrap();
    // The unloaded rounds go along, because the whole stack was asked for.
    assert_eq!(c.count_in(WILHEM, Item::Nine), 40 + loaded);
    assert_eq!(c.bag.count(Item::Nine), 0);
    // A part of the stack stays a part, and the gun is then empty.
    let mut c = company();
    let list = [Pick::Kind(Item::Nine, 10), Pick::Kind(Item::Pistol, 2)];
    c.move_items(&list, CHRISTOF, WILHEM).unwrap();
    assert_eq!(c.count_in(WILHEM, Item::Nine), 10);
    assert_eq!(c.bag.count(Item::Nine), 30 + loaded);
    // With one pistol left behind, its magazine stays loaded.
    let mut c = company();
    c.move_items(&[Pick::Kind(Item::Pistol, 1)], CHRISTOF, WILHEM)
        .unwrap();
    assert_eq!(u16::from(c.bag.load(Gun::Pistol).total()), loaded);
    // No room for the rounds: the gun stays, nothing is lost.
    let mut c = company();
    c.bag.add(Item::Nine, u16::MAX);
    let before = totals(&c);
    let m = c
        .move_items(&[Pick::Kind(Item::Pistol, 2)], CHRISTOF, WILHEM)
        .unwrap();
    assert_eq!(m.refused[0].reason, "Make room for the ammunition first.");
    assert_eq!(totals(&c), before);
}

#[test]
fn transfer_leaves_a_campaign_that_saves_and_loads() {
    let mut c = turns::arena::company::at_home();
    assert!(c.valid() && c.people().len() == 3);
    let list = goods(&c, CHRISTOF);
    c.move_items(&list, CHRISTOF, WILHEM).unwrap();
    c.move_items(&list, WILHEM, HERE).unwrap();
    assert!(c.valid());
    let saved = serde_json::to_vec(&c).unwrap();
    assert!(serde_json::from_slice::<Campaign>(&saved).unwrap() == c);
}

/// The same three people standing in their haven, with a floor to drop on.
pub(in crate::gate) fn gate() -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let c = turns::arena::company::at_home();
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    g.startup = false;
    g.phase = Phase::Explore;
    for (i, p) in g.campaign.people().into_iter().enumerate() {
        let at = [12. + 60. * i as f32, 8., 0.];
        let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
        let c = g.campaign.sheet(i);
        u.f = Gate::equipped_fighter(&c, 0);
        u.person = Some(p);
        g.units.push(u);
    }
    g.turns = vec![Default::default(); g.units.len() - 1];
    let b = &mut g.campaign.bag;
    for (i, n) in [(Item::Sword, 2), (Item::Arrow, 30), (Item::Minor, 9)] {
        b.add(i, n);
    }
    assert!(g.campaign.valid());
    g.campaign.number_goods();
    (g, h)
}

/// The figures of the sheet, field by field.
fn same(a: &dark_ages::Fighter, b: &dark_ages::Fighter) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

/// The field of the worn plain copy stands for that copy, never for the
/// rolled one that lies idle beside it.
#[test]
fn transfer_by_kind_takes_the_worn_plain_copy_before_a_rolled_one() {
    for from in [Person::Christof, Person::Wilhem] {
        let mut c = Campaign::default();
        c.recruit_wilhem();
        let b = c.bag_of_mut(from).unwrap();
        let n = 2 - b.count(Item::Sword);
        b.add(Item::Sword, n);
        b.pieces.0 = vec![Piece::example(Item::Sword, 77, Item::Quill)];
        if b.worn(Item::Sword) {
            holder::take_off(b, Slot::Main);
        }
        put_on(b, Pick::Kind(Item::Sword, 1), Slot::Main).unwrap();
        assert!(!b.by_mark(77).unwrap().worn && c.bags_valid());
        let h = Holder::Person(from);
        let cell = c.cells(h).into_iter().find(|x| x.item == Item::Sword);
        let cell = cell.unwrap();
        assert_eq!((cell.pick, cell.worn), (Pick::Kind(Item::Sword, 1), true));
        let m = c.move_items(&[cell.pick], h, Holder::Storage).unwrap();
        assert_eq!(m.picks(), [cell.pick]);
        assert!(c.exact(h, 77).is_some() && c.stored.is_empty());
        assert!(!c.bag_of(from).unwrap().worn(Item::Sword));
        // Only the next one is the rolled copy.
        let m = c.move_items(&[cell.pick], h, Holder::Storage).unwrap();
        assert_eq!(m.picks(), [Pick::Exact(77)]);
        assert!(c.bags_valid());
    }
}

#[test]
fn transfer_knows_which_dagger_is_in_the_other_hand() {
    let mut c = company();
    let p = Person::Christof;
    let b = &mut c.bag;
    let n = 2 - b.count(Item::Dagger);
    b.add(Item::Dagger, n);
    b.pieces
        .0
        .push(Piece::example(Item::Dagger, 78, Item::Quill));
    let dagger = Pick::Kind(Item::Dagger, 1);
    c.equip_for(p, Pick::Kind(Item::Sword, 1), Slot::Main)
        .unwrap();
    c.equip_for(p, dagger, Slot::Off).unwrap();
    // The plain one is held. It goes, and the rolled one stays.
    let m = c.move_items(&[dagger], CHRISTOF, WILHEM).unwrap();
    assert_eq!(m.picks(), [dagger]);
    assert!(!c.bag.dual && c.bag.by_mark(78).is_some());
    // The last dagger is rolled. Its field says that it is held.
    c.equip_for(p, Pick::Exact(78), Slot::Off).unwrap();
    let held = |c: &Campaign| {
        let cells = c.cells(CHRISTOF);
        let mut held = cells.iter().filter(|x| x.item == Item::Dagger);
        held.all(|x| x.worn)
    };
    assert!(c.bag.dual && held(&c));
    let on = |c: &Campaign, s: Slot| -> Vec<Item> {
        let list = c.choices_for(p, s, 0);
        list.iter().filter(|x| x.on).map(|x| x.cell.item).collect()
    };
    assert_eq!(on(&c, Slot::Off), [Item::Dagger]);
    assert_eq!(on(&c, Slot::Main), [Item::Sword]);
    let m = c.move_items(&[Pick::Exact(78)], CHRISTOF, WILHEM).unwrap();
    assert!(m.done.len() == 1 && !c.bag.dual && c.bags_valid());
}

#[test]
fn transfer_limit_is_the_one_of_the_sheet() {
    let c = company();
    for (i, p) in c.people().into_iter().enumerate() {
        assert_eq!(c.capacity_of(p), Some(c.sheet(i).capacity()));
    }
}
