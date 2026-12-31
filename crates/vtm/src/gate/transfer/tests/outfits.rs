use super::*;
use crate::gate::transfer::outfits::*;
use Item::*;
use prague::Visit;
use serde_json::json;

const ME: Person = Person::Christof;
const FRIEND: Person = Person::Wilhem;
const NOWHERE: prague::Room = prague::Room::Place(9);
const HOME: prague::Room = prague::Room::Place(17);

fn kind(i: Item) -> Pick {
    Pick::Kind(i, 1)
}
/// Only these things are on, put on one after the other.
fn wear(c: &mut Campaign, p: Person, list: &[(Pick, Slot)]) {
    let b = c.bag_of_mut(p).unwrap();
    for s in Slot::ALL {
        holder::take_off(b, s);
    }
    for &(pick, s) in list {
        c.equip_for(p, pick, s).unwrap();
    }
}
fn worn(c: &Campaign, p: Person) -> Outfit {
    Outfit::of(c.bag_of(p).unwrap())
}
fn plain(lacks: &[Lack]) -> Vec<(Item, &str)> {
    let each = lacks.iter();
    each.map(|l| (l.part.item, l.reason.as_str())).collect()
}

#[test]
fn outfit_is_one_move_one_save_and_one_step_back() {
    let (mut g, h) = gate();
    let b = &mut g.campaign.bag;
    for (i, n) in [(Mail, 2), (Cloth, 1), (Helm, 1), (Boots, 1), (Dagger, 1)] {
        b.add(i, n);
    }
    b.pieces.0.push(Piece::example(Mail, 905, Rain));
    let light = [(kind(Cloth), Slot::Body), (kind(Bow), Slot::Ranged)];
    wear(&mut g.campaign, ME, &light);
    g.keep_outfit(ME, 0).unwrap();
    let heavy = [
        (Pick::Exact(905), Slot::Body),
        (kind(Helm), Slot::Head),
        (kind(Boots), Slot::Feet),
        (kind(Sword), Slot::Main),
        (kind(Dagger), Slot::Off),
    ];
    wear(&mut g.campaign, ME, &heavy);
    g.keep_outfit(ME, 2).unwrap();
    let before = totals(&g.campaign);
    let rich = g.campaign.bag.clone();
    g.shelf.saves = 0;

    g.wear_outfit(&h, ME, 0).unwrap();
    assert_eq!(g.shelf.saves, 1);
    assert!(g.campaign.valid() && totals(&g.campaign) == before);
    let b = &g.campaign.bag;
    assert!(g.campaign.wardrobe.get(ME, 0).unwrap().same(b));
    // What this outfit leaves empty is empty.
    assert!(b.get(Slot::Head).is_none() && b.get(Slot::Feet).is_none());
    assert!(b.worn(Cloth) && b.get(Slot::Main).is_none() && !b.dual && b.ranged);
    // The rules see it at once.
    let now = Gate::equipped_fighter(&g.campaign, 0);
    assert!(same(&g.units[HERO].f, &now));
    g.undo(&h).unwrap();
    assert!(g.campaign.bag == rich);

    g.wear_outfit(&h, ME, 0).unwrap();
    g.wear_outfit(&h, ME, 2).unwrap();
    let b = &g.campaign.bag;
    assert!(g.campaign.exact(CHRISTOF, 905).unwrap().worn);
    assert!(b.worn(Helm) && b.worn(Boots) && b.worn(Sword) && b.dual && !b.ranged);
    assert!(totals(&g.campaign) == before);
}

#[test]
fn outfit_that_is_worn_already_changes_nothing() {
    let (mut g, h) = gate();
    g.campaign.bag.add(Helm, 1);
    g.keep_outfit(ME, 0).unwrap();
    g.wear(&h, CHRISTOF, kind(Helm), ME, Slot::Head).unwrap();
    g.wear_outfit(&h, ME, 0).unwrap();
    let (was, saves) = (g.campaign.clone(), g.shelf.saves);
    g.wear_outfit(&h, ME, 0).unwrap();
    assert!(g.campaign == was && g.shelf.saves == saves);
    assert_eq!(g.note, "Christof is wearing it already.");
    // The step back is still the one of the real change.
    g.undo(&h).unwrap();
    assert!(g.campaign.bag.worn(Helm));
}

/// Shield, second dagger, great weapon and bow: from any of them to any other.
#[test]
fn outfit_changes_the_hands_from_anything_to_anything() {
    use Slot::{Main, Off, Ranged};
    let mut c = company();
    for i in [Shield, Halberd, Dagger] {
        c.bag.add(i, 1);
    }
    let sets: [&[(Item, Slot)]; 11] = [
        &[],
        &[(Sword, Main)],
        &[(Sword, Main), (Shield, Off)],
        &[(Sword, Main), (Dagger, Off)],
        &[(Dagger, Main)],
        &[(Dagger, Main), (Shield, Off)],
        &[(Halberd, Main)],
        &[(Shield, Off)],
        &[(Bow, Ranged)],
        &[(Halberd, Main), (Bow, Ranged)],
        &[(Bow, Ranged), (Sword, Main), (Shield, Off)],
    ];
    let hold = |c: &mut Campaign, set: &[(Item, Slot)]| {
        let set: Vec<_> = set.iter().map(|&(i, s)| (kind(i), s)).collect();
        wear(c, ME, &set);
    };
    for (n, from) in sets.into_iter().enumerate() {
        for (m, to) in sets.into_iter().enumerate().skip(1) {
            hold(&mut c, to);
            let o = worn(&c, ME);
            hold(&mut c, from);
            assert_eq!(c.dress(ME, &o), Ok(vec![]), "{n} to {m}");
            // The same things, and the same of them drawn.
            assert!(worn(&c, ME) == o && c.bags_valid(), "{n} to {m}");
        }
    }
}

#[test]
fn outfit_names_what_is_missing_and_leaves_its_place_alone() {
    let mut c = company();
    for i in [Helm, Boots, Shield] {
        c.bag.add(i, 1);
    }
    let all = [
        (kind(Helm), Slot::Head),
        (Pick::Exact(901), Slot::Body),
        (kind(Boots), Slot::Feet),
        (Pick::Exact(902), Slot::Main),
        (kind(Shield), Slot::Off),
    ];
    wear(&mut c, ME, &all);
    let o = worn(&c, ME);
    // One lies far away, one in the storage, one in a bag and one in a hand.
    c.journey.room = HOME;
    let mut give = |pick, to| c.move_items(&[pick], CHRISTOF, to).unwrap();
    give(kind(Helm), THERE);
    give(Pick::Exact(901), Holder::Storage);
    give(kind(Boots), WILHEM);
    give(Pick::Exact(902), WILHEM);
    c.equip_for(FRIEND, Pick::Exact(902), Slot::Main).unwrap();
    wear(
        &mut c,
        ME,
        &[(kind(Cloth), Slot::Body), (kind(Sword), Slot::Main)],
    );
    c.journey.room = NOWHERE;
    let before = totals(&c);
    let friend = worn(&c, FRIEND);
    let missing = [
        (Helm, "It is no longer there."),
        (Mail, "It is in the storage."),
        (Sword, "Wilhem is using it."),
    ];
    assert_eq!(plain(&c.lacks(ME, &o)), missing);
    // Asking changes nothing. Dressing says the same.
    assert_eq!(plain(&c.dress(ME, &o).unwrap()), missing);
    let b = &c.bag;
    assert!(b.worn(Cloth) && b.worn(Sword) && b.worn(Shield) && b.worn(Boots));
    assert_eq!(b.displayed(Sword).map(|p| p.mark), None);
    // The spare boots came over, the sword in use did not.
    assert_eq!(c.bag_of(FRIEND).unwrap().count(Boots), 0);
    assert!(worn(&c, FRIEND) == friend);
    assert!(totals(&c) == before && c.bags_valid());
    // In a haven the storage is open.
    c.journey.room = HOME;
    assert_eq!(plain(&c.dress(ME, &o).unwrap()), [missing[0], missing[2]]);
    assert!(c.exact(CHRISTOF, 901).unwrap().worn);
    assert!(totals(&c) == before && c.bags_valid());
}

#[test]
fn outfit_knows_a_rolled_copy_from_an_ordinary_one() {
    let mut c = company();
    c.journey.room = HOME;
    let suit = |pick| [(pick, Slot::Body), (kind(Sword), Slot::Main)];
    wear(&mut c, ME, &suit(kind(Mail)));
    let ordinary = worn(&c, ME);
    wear(&mut c, ME, &suit(Pick::Exact(901)));
    let rolled = worn(&c, ME);
    assert!(rolled != ordinary && !ordinary.same(&c.bag));
    c.dress(ME, &ordinary).unwrap();
    assert!(!c.exact(CHRISTOF, 901).unwrap().worn && ordinary.same(&c.bag));
    c.dress(ME, &rolled).unwrap();
    assert!(c.exact(CHRISTOF, 901).unwrap().worn && rolled.same(&c.bag));
    // With one of them gone the other does not take its place.
    let mut other = c.clone();
    other.move_items(&[kind(Mail)], CHRISTOF, THERE).unwrap();
    wear(&mut other, ME, &[(kind(Cloth), Slot::Body)]);
    let gone = (Mail, "It is no longer there.");
    assert_eq!(plain(&other.dress(ME, &ordinary).unwrap()), [gone]);
    assert!(other.bag.worn(Cloth));
    c.move_items(&[Pick::Exact(901)], CHRISTOF, THERE).unwrap();
    wear(&mut c, ME, &[(kind(Cloth), Slot::Body)]);
    assert_eq!(plain(&c.dress(ME, &rolled).unwrap()), [gone]);
    assert!(c.bag.worn(Cloth));
}

#[test]
fn outfit_without_its_blade_leaves_the_other_hand_alone() {
    let mut c = company();
    for i in [Helm, Shield, Claymore] {
        c.bag.add(i, 1);
    }
    let helm = (kind(Helm), Slot::Head);
    let shield = (kind(Shield), Slot::Off);
    let sword = (kind(Sword), Slot::Main);
    wear(&mut c, ME, &[helm, (kind(Claymore), Slot::Main)]);
    let great = worn(&c, ME);
    wear(&mut c, ME, &[helm, (Pick::Exact(902), Slot::Main), shield]);
    let guard = worn(&c, ME);
    c.move_items(&[Pick::Exact(902)], CHRISTOF, THERE).unwrap();
    // A shield does not push the great weapon out of the hands.
    wear(&mut c, ME, &[(kind(Claymore), Slot::Main)]);
    let lacks = c.dress(ME, &guard).unwrap();
    assert_eq!(
        plain(&lacks),
        [
            (Sword, "It is no longer there."),
            (Shield, "There is no free hand for it.")
        ]
    );
    assert!(c.bag.worn(Claymore) && c.bag.worn(Helm) && !c.bag.worn(Shield));
    // The great weapon is gone, so sword and shield stay as they are.
    c.move_items(&[kind(Claymore)], CHRISTOF, THERE).unwrap();
    wear(&mut c, ME, &[sword, shield]);
    let lacks = c.dress(ME, &great).unwrap();
    assert_eq!(plain(&lacks), [(Claymore, "It is no longer there.")]);
    assert!(c.bag.worn(Sword) && c.bag.worn(Shield) && c.bag.worn(Helm));
    // With nothing of it left nothing changes at all.
    c.move_items(&[kind(Helm)], CHRISTOF, THERE).unwrap();
    let was = c.clone();
    let why = "Iron cap: It is no longer there. One more is missing.";
    assert_eq!(c.dress(ME, &great), Err(why.into()));
    assert!(c == was);
}

#[test]
fn outfit_says_what_is_drawn_and_leaves_a_sheathed_blade_alone() {
    let mut c = company();
    let hands = [(kind(Pistol), Slot::Ranged), (kind(Sword), Slot::Main)];
    let coat = |i| [(kind(i), Slot::Body)];
    wear(&mut c, ME, &[&coat(Mail)[..], &hands].concat());
    let blade = worn(&c, ME);
    c.bag.ranged = true;
    let gun = worn(&c, ME);
    assert!(blade != gun && blade.same(&c.bag) && gun.same(&c.bag));
    c.dress(ME, &blade).unwrap();
    assert!(!c.bag.ranged && !c.bag.sheathed);
    // Another coat leaves the hands as they are.
    wear(&mut c, ME, &[&coat(Cloth)[..], &hands].concat());
    c.bag.sheathed = true;
    c.dress(ME, &blade).unwrap();
    assert!(c.bag.worn(Mail) && c.bag.sheathed && !c.bag.ranged);
    // To draw the gun is a change of the hands.
    c.dress(ME, &gun).unwrap();
    assert!(c.bag.ranged && !c.bag.sheathed);
    // With the gun gone the drawn weapon stays the drawn one.
    c.move_items(&[Pick::Kind(Pistol, 2)], CHRISTOF, THERE)
        .unwrap();
    assert!(!c.bag.ranged);
    let lacks = c.dress(ME, &gun).unwrap();
    assert_eq!(plain(&lacks), [(Pistol, "It is no longer there.")]);
    assert!(!c.bag.ranged && c.bags_valid());
}

#[test]
fn outfit_stops_at_the_weight_somebody_can_carry() {
    let mut c = company();
    c.journey.room = HOME;
    wear(&mut c, ME, &[(kind(Mail), Slot::Body)]);
    let o = worn(&c, ME);
    c.move_items(&[kind(Mail)], CHRISTOF, WILHEM).unwrap();
    c.stash[Plate as usize] = 40;
    c.stash[Arrow as usize] = 900;
    for i in [Plate, Arrow] {
        c.move_items(&[Pick::Kind(i, 900)], Holder::Storage, CHRISTOF)
            .unwrap();
    }
    let was = c.clone();
    let why = "Chain mail: Christof cannot carry more.";
    assert_eq!(c.dress(ME, &o), Err(why.into()));
    assert!(c == was);
}

/// Three people who take from each other, keep outfits and change into them.
#[test]
fn outfit_never_costs_anybody_anything_in_random_company() {
    let mut seed = 0x0f17_u64;
    let mut roll = move |n: usize| {
        seed = mix(seed);
        (seed % n.max(1) as u64) as usize
    };
    let mut c = company();
    let people = c.people();
    let gear = Item::ALL.iter().filter(|i| i.slot().is_some());
    for (n, &i) in gear.enumerate() {
        c.bag_of_mut(people[n % people.len()]).unwrap().add(i, 1);
    }
    for (n, i) in [Helm, Shield, Dagger, Mail, Sword].into_iter().enumerate() {
        let b = c.bag_of_mut(people[n % people.len()]).unwrap();
        b.add(i, 1);
        b.pieces.0.push(Piece::example(i, 950 + n as u64, Rain));
    }
    assert!(c.bags_valid());
    let before = totals(&c);
    let mut kept = vec![(ME, worn(&c, ME))];
    let (mut whole, mut partly, mut refused) = (0, 0, 0);
    for round in 0..12_000 {
        let p = people[roll(people.len())];
        // Things go back and forth, or the bags would soon be empty.
        let what = roll(8);
        let from = match what {
            4 => ALL[roll(ALL.len())],
            _ => Holder::Person(p),
        };
        let there = goods(&c, from);
        let Some(&pick) = there.get(roll(there.len())) else {
            continue;
        };
        match what {
            0..=2 => {
                let item = match pick {
                    Pick::Kind(i, _) => i,
                    Pick::Exact(m) => c.exact(Holder::Person(p), m).unwrap().item,
                };
                let _ = item.slot().map(|s| c.equip_for(p, pick, s));
            }
            3 => drop(c.take_off_for(p, Slot::ALL[roll(9)])),
            4 => {
                let to = ALL[roll(ALL.len())];
                c.journey.room = [HOME, NOWHERE][roll(2)];
                let _ = c.move_items(&[pick], from, to);
            }
            5 if !worn(&c, p).is_empty() => {
                kept.push((p, worn(&c, p)));
                if kept.len() > 12 {
                    kept.swap_remove(roll(12));
                }
            }
            _ => {
                let (p, o) = kept[roll(kept.len())].clone();
                let was = c.clone();
                match c.dress(p, &o) {
                    Err(_) => {
                        refused += 1;
                        assert!(c == was, "round {round}");
                    }
                    Ok(lacks) => {
                        *(if lacks.is_empty() {
                            &mut whole
                        } else {
                            &mut partly
                        }) += 1;
                        let now = worn(&c, p);
                        assert!(!lacks.is_empty() || o.same(c.bag_of(p).unwrap()));
                        for x in o.parts().filter(|x| lacks.iter().all(|l| l.part != *x)) {
                            assert!(now.parts().any(|y| y == x), "round {round}: {x:?}");
                        }
                    }
                }
                // Nobody else loses what they wear.
                for &q in people.iter().filter(|&&q| q != p) {
                    assert!(worn(&c, q) == worn(&was, q), "round {round}: {q:?}");
                }
            }
        }
        assert!(c.bags_valid(), "round {round}");
        assert_eq!(totals(&c), before, "round {round}");
    }
    assert!(
        whole > 400 && partly > 200 && refused > 20,
        "{whole} {partly} {refused}"
    );
}

#[test]
fn outfit_waits_for_a_quiet_moment() {
    let (mut g, h) = gate();
    g.campaign.bag.add(Helm, 1);
    wear(&mut g.campaign, ME, &[(kind(Sword), Slot::Main)]);
    g.keep_outfit(ME, 0).unwrap();
    g.campaign.equip_for(ME, kind(Helm), Slot::Head).unwrap();
    let was = g.campaign.clone();
    let refused = |g: &mut Gate, why: &str| {
        let saves = g.shelf.saves;
        assert_eq!(g.wear_outfit(&h, ME, 0), Err(why.into()));
        assert_eq!(g.note, why);
        assert!(g.campaign == was && g.shelf.saves == saves);
    };
    g.phase = Phase::Player;
    refused(&mut g, "Not during a fight.");
    let fight = Err("Not during a fight.".into());
    assert_eq!(g.keep_outfit(ME, 1), fight);
    assert_eq!(g.forget_outfit(ME, 0), fight);
    g.phase = Phase::Explore;
    g.rules.stepping = true;
    refused(
        &mut g,
        "Leave turns to change equipment, fit gems and read scrolls.",
    );
    g.rules.stepping = false;
    // An empty medal, and one of somebody who is not there.
    let none = Err("Nothing is kept there.".into());
    assert_eq!(g.wear_outfit(&h, ME, 1), none);
    assert_eq!(g.forget_outfit(ME, 1), none);
    assert!(g.wear_outfit(&h, Person::Pink, 0).is_err());
    assert!(g.keep_outfit(Person::Pink, 0).is_err());
    assert!(g.campaign == was);
    // Trying things on belongs to a shop.
    g.story.shop = Some(Visit::Smith);
    g.wear_outfit(&h, ME, 0).unwrap();
    assert!(!g.campaign.bag.worn(Helm));
}

#[test]
fn outfit_is_kept_and_cleared_without_touching_the_last_move() {
    let (mut g, h) = gate();
    g.campaign.bag.add(Helm, 1);
    wear(&mut g.campaign, ME, &[(kind(Sword), Slot::Main)]);
    g.wear(&h, CHRISTOF, kind(Helm), ME, Slot::Head).unwrap();
    g.keep_outfit(ME, 1).unwrap();
    g.keep_outfit(FRIEND, 1).unwrap();
    assert!(g.campaign.wardrobe.get(ME, 0).is_none());
    assert!(g.campaign.wardrobe.get(ME, 1) == Some(&worn(&g.campaign, ME)));
    let theirs = Some(worn(&g.campaign, FRIEND));
    assert!(g.campaign.wardrobe.get(FRIEND, 1) == theirs.as_ref());
    g.undo(&h).unwrap();
    assert!(!g.campaign.bag.worn(Helm));
    // A newer one takes the place of the old one.
    g.keep_outfit(ME, 1).unwrap();
    assert!(g.campaign.wardrobe.get(ME, 1) == Some(&worn(&g.campaign, ME)));
    g.forget_outfit(ME, 1).unwrap();
    assert!(g.campaign.wardrobe.get(ME, 1).is_none());
    assert!(g.campaign.wardrobe.get(FRIEND, 1) == theirs.as_ref());
    // Nobody keeps an empty outfit by mistake.
    wear(&mut g.campaign, ME, &[]);
    let r = g.keep_outfit(ME, 0);
    assert_eq!(r, Err("Christof is not wearing anything.".into()));
}

#[test]
fn outfits_are_saved_and_what_nobody_knows_is_left_out() {
    let (mut g, _) = gate();
    let load = |v: serde_json::Value| serde_json::from_value::<Campaign>(v).unwrap();
    // Without an outfit a save looks as it did before.
    let bare = serde_json::to_value(&g.campaign).unwrap();
    assert!(bare.get("wardrobe").is_none());
    assert!(load(bare).wardrobe.is_empty());
    g.campaign.bag.add(Dagger, 1);
    let sword = (kind(Sword), Slot::Main);
    wear(&mut g.campaign, ME, &[sword, (kind(Dagger), Slot::Off)]);
    g.keep_outfit(ME, 1).unwrap();
    g.keep_outfit(FRIEND, 0).unwrap();
    let mut v = serde_json::to_value(&g.campaign).unwrap();
    assert!(load(v.clone()) == g.campaign);
    let all = v["wardrobe"].as_array_mut().unwrap();
    // A thing of a later build, one without a place and a second blade.
    let worn = all[0]["outfit"]["worn"].as_array_mut().unwrap();
    worn.push(json!({"item": "Moonblade", "mark": 4}));
    worn.push(json!({"item": "Torch"}));
    worn.push(json!({"item": "Dagger"}));
    // The same medal again, a fourth one, somebody unknown, nothing, nonsense.
    let mut again = all[1].clone();
    again["outfit"]["worn"] = json!([{"item": "Helm"}]);
    let mut fourth = again.clone();
    fourth["at"] = json!(3);
    let mut unknown = again.clone();
    unknown["who"] = json!("Nobody");
    let mut empty = all[0].clone();
    (empty["at"], empty["outfit"]) = (json!(2), json!({}));
    all.extend([again, fourth, unknown, empty, json!("outfit"), json!(null)]);
    assert!(load(v.clone()) == g.campaign);
    v["wardrobe"] = json!(5);
    assert!(load(v).wardrobe.is_empty());
}
