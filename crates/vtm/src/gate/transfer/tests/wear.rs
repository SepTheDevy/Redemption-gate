use super::*;
use crate::gate::transfer::wear::fits;

#[test]
fn wear_from_a_companion_is_one_move_and_one_save() {
    let (mut g, h) = gate();
    let piece = Piece::example(Item::Mail, 905, Item::Rain);
    let b = g.campaign.bag_of_mut(Person::Wilhem).unwrap();
    b.add(Item::Mail, 1);
    b.pieces.0.push(piece);
    let before = totals(&g.campaign);
    let pick = Pick::Exact(905);
    g.wear(&h, WILHEM, pick, Person::Christof, Slot::Body)
        .unwrap();
    assert_eq!(g.shelf.saves, 1);
    assert!(g.campaign.exact(CHRISTOF, 905).unwrap().worn);
    assert!(g.campaign.valid() && totals(&g.campaign) == before);
    // The rules see it at once.
    assert!(same(
        &g.units[HERO].f,
        &Gate::equipped_fighter(&g.campaign, 0)
    ));
    g.undo(&h).unwrap();
    assert!(!g.campaign.exact(WILHEM, 905).unwrap().worn);
    // Any member, and off again. The leader keeps the own coat.
    let old = g.campaign.bag.clone();
    g.wear(&h, WILHEM, pick, Person::Wilhem, Slot::Body)
        .unwrap();
    assert!(g.campaign.exact(WILHEM, 905).unwrap().worn);
    g.take_off(&h, Person::Wilhem, Slot::Body).unwrap();
    assert!(!g.campaign.exact(WILHEM, 905).unwrap().worn && g.campaign.bag == old);
    assert!(g.take_off(&h, Person::Wilhem, Slot::Body).is_err());
}

#[test]
fn wear_of_an_ordinary_copy_does_not_put_on_the_rolled_one() {
    let mut c = company();
    let p = Person::Christof;
    c.equip_for(p, Pick::Kind(Item::Mail, 1), Slot::Body)
        .unwrap();
    assert!(c.bag.worn(Item::Mail) && !c.exact(CHRISTOF, 901).unwrap().worn);
    c.equip_for(p, Pick::Exact(901), Slot::Body).unwrap();
    assert!(c.exact(CHRISTOF, 901).unwrap().worn && c.bags_valid());
    // Twice the same is not a way to take it off.
    c.equip_for(p, Pick::Exact(901), Slot::Body).unwrap();
    assert!(c.exact(CHRISTOF, 901).unwrap().worn);
}

#[test]
fn wear_a_second_dagger_only_beside_a_broadsword() {
    let mut c = company();
    let p = Person::Christof;
    let dagger = Pick::Kind(Item::Dagger, 1);
    c.bag.add(Item::Dagger, 1);
    c.bag.add(Item::Shield, 1);
    holder::take_off(&mut c.bag, Slot::Main);
    assert!(c.equip_for(p, dagger, Slot::Off).is_err());
    c.equip_for(p, Pick::Kind(Item::Sword, 1), Slot::Main)
        .unwrap();
    c.equip_for(p, Pick::Kind(Item::Shield, 1), Slot::Off)
        .unwrap();
    c.equip_for(p, dagger, Slot::Off).unwrap();
    assert!(c.bag.dual && !c.bag.worn(Item::Shield) && c.bags_valid());
    c.take_off_for(p, Slot::Off).unwrap();
    assert!(!c.bag.dual);
    assert!(c.equip_for(p, dagger, Slot::Body).is_err());
}

#[test]
fn wear_choices_name_owner_and_change_from_the_rules() {
    let mut c = company();
    c.journey.room = prague::Room::Place(17);
    if !c.bag.worn(Item::Mail) {
        c.bag.equip(Item::Mail);
    }
    let p = Person::Christof;
    c.stash[Item::Plate as usize] = 1;
    let mine = c.choices_for(p, Slot::Body, 0);
    assert!(mine[0].on && mine[0].change().next().is_none());
    let i = mine
        .iter()
        .position(|x| x.cell.item == Item::Plate)
        .unwrap();
    let plate = &mine[i];
    assert_eq!((plate.owner, plate.reason.clone()), (Holder::Storage, None));
    // The shown soak is the one the fight uses afterwards.
    let shown = plate.then;
    c.fetch(p, Item::Plate);
    let f = Gate::equipped_fighter(&c, 0);
    let real = f.soak(vtm_game::rpg::dark_ages::Damage::Lethal, 0, false);
    assert_eq!(shown[5], f32::from(real));
    assert!(plate.change().any(|x| x.0 == "Soak"));
    // Away from the haven the chest is shown with its reason.
    let mut c = company();
    c.journey.room = prague::Room::Place(9);
    let all = c.choices_for(p, Slot::Feet, 0);
    let boots = all.iter().filter(|x| x.owner == Holder::Storage);
    assert!(boots.clone().count() == 2);
    assert!(boots.clone().all(|x| x.reason.as_deref() == Some(AWAY)));
    // Both hands of the company: everything that fits is listed.
    for s in Slot::ALL {
        let list = c.choices_for(Person::Wilhem, s, 0);
        assert!(list.iter().all(|x| fits(x.cell.item, s)));
    }
}

#[test]
fn wear_in_a_fight_is_for_the_leader_and_the_own_bag() {
    let (mut g, h) = gate();
    g.phase = Phase::Player;
    let sword = Pick::Kind(Item::Sword, 1);
    let b = g.campaign.bag_of_mut(Person::Wilhem).unwrap();
    b.add(Item::Shield, 1);
    let shield = Pick::Kind(Item::Shield, 1);
    for p in [Person::Christof, Person::Wilhem] {
        let r = g.wear(&h, WILHEM, shield, p, Slot::Off);
        assert_eq!(r, Err("Not during a fight.".into()));
    }
    holder::take_off(&mut g.campaign.bag, Slot::Main);
    g.wear(&h, CHRISTOF, sword, Person::Christof, Slot::Main)
        .unwrap();
    assert!(g.units[HERO].acted && g.campaign.bag.worn(Item::Sword));
    let r = g.take_off(&h, Person::Christof, Slot::Main);
    assert_eq!(r, Err("Wait for a free action.".into()));
}

impl Campaign {
    fn fetch(&mut self, p: Person, i: Item) {
        let to = Holder::Person(p);
        self.move_items(&[Pick::Kind(i, 1)], Holder::Storage, to)
            .unwrap();
        self.equip_for(p, Pick::Kind(i, 1), i.slot().unwrap())
            .unwrap();
    }
}
