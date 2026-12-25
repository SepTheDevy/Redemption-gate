//! When a relic works, what it costs, how often it may take or give an action,
//! and which foes count as named.
use super::*;
use Item::*;
use discipline::Art;

const WALL: &str = "is driven into the wall";

#[test]
fn a_relic_works_only_for_its_wearer_and_only_while_it_is_drawn() {
    let (mut g, h) = fight(&[Kind::Rat]);
    wear(&mut g, &h, 0, Femur);
    wear(&mut g, &h, 0, LongCount);
    wear(&mut g, &h, 1, HeartShield);
    assert!(g.relic(0, Femur) && g.relic(0, LongCount) && g.relic(1, HeartShield));
    // Not somebody else's, not a foe's and not that of a slot nobody has.
    assert!(!g.relic(1, Femur) && !g.relic(0, HeartShield));
    for i in [2, 9] {
        assert!(!g.relic(i, LongCount) && !g.burdened(i, LongCount));
        g.owe(i);
    }
    // It stays with the person when somebody else takes control.
    g.take_control(1);
    assert!(g.relic(1, Femur) && g.relic(0, HeartShield) && !g.relic(0, LongCount));
    g.take_control(1);
    // A weapon and a shield have to be in hand, a ring does not.
    for away in [
        |b: &mut inventory::Bag| b.sheathed = true,
        |b: &mut inventory::Bag| b.ranged = true,
    ] {
        let bag = g.campaign.bag.clone();
        away(&mut g.campaign.bag);
        assert!(!g.relic(0, Femur) && g.relic(0, LongCount));
        g.campaign.bag = bag;
    }
    // Not for a beast, not for mist, not in the earth and not for the dead.
    let changes: [fn(&mut Unit); 4] = [
        |u| u.wild_mut().wolf = true,
        |u| u.wild_mut().shelter = Some(Art::Mist),
        |u| u.wild_mut().shelter = Some(Art::Meld),
        |u| u.f.wounds = u.f.health(),
    ];
    for (n, change) in changes.into_iter().enumerate() {
        let (mut g, h) = fight(&[Kind::Rat]);
        wear(&mut g, &h, 0, Femur);
        change(&mut g.units[0]);
        assert!(!g.relic(0, Femur), "{n}");
        // What it cost him stays.
        assert!(g.burdened(0, Femur), "{n}");
    }
}

#[test]
fn a_relic_taken_off_costs_its_price_until_the_fight_ends() {
    for i in [0, 1] {
        let (mut g, h) = fight(&[Kind::Rat]);
        wear(&mut g, &h, i, Femur);
        g.take_control(i);
        g.turn = i;
        let forbidden = |g: &Gate| {
            let f = g.profile(HERO);
            f.defense_pool(Defense::Parry(0)) == 0 && f.defense_pool(Defense::Dodge(0)) > 0
        };
        assert!(forbidden(&g));
        // Every way out of the hand: another weapon, none at all, the floor.
        g.act(&h, Action::Item(Femur));
        assert!(!g.relic(HERO, Femur) && g.burdened(HERO, Femur) && forbidden(&g));
        g.kit_bag_mut(HERO).add(Sword, 1);
        g.units[HERO].acted = false;
        g.act(&h, Action::Item(Sword));
        assert_eq!(g.units[HERO].f.weapon, Weapon::Sword);
        assert!(g.burdened(HERO, Femur) && forbidden(&g));
        g.units[HERO].acted = false;
        g.panel = Panel::Inventory;
        g.drop_stack(&h, Femur, 1);
        g.panel = Panel::World;
        assert_eq!(g.campaign.bag.count(Femur), 0);
        assert!(g.campaign.owns_relic(Femur));
        assert!(g.burdened(HERO, Femur) && forbidden(&g));
        // Into the next round and to somebody else's turn.
        g.round_start();
        assert!(g.burdened(HERO, Femur) && !g.burdened(1, Femur));
        // A beast has its own way to defend itself.
        g.units[HERO].wild_mut().wolf = true;
        assert!(g.burdened(HERO, Femur));
        g.units[HERO].wild_mut().wolf = false;
        // The last foe falls, and the sword parries again.
        g.units[2].f.wounds = g.units[2].f.health();
        g.finish(&h);
        assert_eq!(g.phase, Phase::Explore);
        assert!(!g.burdened(HERO, Femur) && !forbidden(&g));
        assert!(g.units.iter().all(|u| u.condition.relics.empty()));
    }
}

#[test]
fn a_relic_that_never_worked_in_a_fight_has_no_price() {
    // A wolf all along. Then he stands up with the bone in his hand.
    let (mut g, h) = fight(&[Kind::Rat]);
    g.units[0].wild_mut().wolf = true;
    wear(&mut g, &h, 0, Femur);
    g.round_start();
    assert!(!g.relic(0, Femur) && !g.burdened(0, Femur));
    g.cast_shape(Art::WolfForm);
    assert!(g.relic(0, Femur) && g.burdened(0, Femur));
    // The earth gives somebody back when his own turn comes.
    let (mut g, h) = fight(&[Kind::Rat]);
    g.units[1].wild_mut().shelter = Some(Art::Meld);
    wear(&mut g, &h, 1, Femur);
    assert!(!g.burdened(1, Femur));
    g.end_turn();
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    assert!(g.burdened(HERO, Femur));
    // A round that begins counts whatever is worn then.
    let (mut g, _) = fight(&[Kind::Rat]);
    for i in [0, 1] {
        g.kit_bag_mut(i).add(Manipulation, 1);
        assert!(g.kit_bag_mut(i).equip(Manipulation));
    }
    g.round_start();
    assert!((0..2).all(|i| g.units[i].condition.relics.price == [Manipulation]));
    // Outside a fight nothing is noted.
    let (mut g, h) = fight(&[Kind::Rat]);
    g.round = 0;
    wear(&mut g, &h, 0, Femur);
    assert!(g.relic(0, Femur) && g.units[0].condition.relics.empty());
}

#[test]
fn an_ordinary_foe_never_loses_two_turns_running() {
    let (mut g, _) = fight(&[Kind::Rat, Kind::Rat]);
    // It has not acted yet, so the turn of this round is gone.
    assert!(g.may_rob(2) && g.rob(2, WALL));
    assert!(logged(
        &g,
        "is driven into the wall and loses its next turn."
    ));
    assert!(g.units[2].acted && !g.units[3].acted);
    let lines = g.history.len();
    assert!(!g.may_rob(2) && !g.rob(2, WALL));
    assert_eq!(g.history.len(), lines, "a refusal tells nothing");
    // Its neighbour has its own record, whoever is in control.
    g.take_control(1);
    assert!(!g.may_rob(2) && g.may_rob(3));
    g.round_start();
    assert!(!g.units[2].acted && !g.may_rob(2));
    g.take_control(1);
    g.round_start();
    assert!(g.may_rob(2));
    // It has acted, so the turn of the next round is gone.
    g.units[2].acted = true;
    assert!(g.rob(2, WALL) && !g.rob(2, WALL));
    g.round_start();
    assert!(g.units[2].acted && !g.may_rob(2));
    g.round_start();
    assert!(!g.units[2].acted && !g.may_rob(2));
    g.round_start();
    assert!(g.may_rob(2));
    // In the middle of its own turn it is the next one as well.
    g.turn = g.order.iter().position(|&i| i == 2).unwrap();
    assert!(g.rob(2, WALL) && !g.units[2].acted && !g.may_rob(2));
    g.round_start();
    assert!(g.units[2].acted);
}

#[test]
fn a_turn_the_game_itself_took_is_not_taken_twice() {
    let (mut g, _) = fight(&[Kind::Rat]);
    // Dazed by a blow after its turn: the next one is gone already.
    g.units[2].acted = true;
    g.units[2].condition.dazed = 3;
    assert!(!g.rob(2, WALL));
    // Before its turn there is still one to take.
    g.units[2].acted = false;
    assert!(g.rob(2, WALL));
}

#[test]
fn a_named_foe_loses_one_turn_in_a_fight() {
    let (mut g, _) = fight(&[Kind::Captain, Kind::Rat]);
    assert!(g.named(2) && !g.named(3) && !g.named(0) && !g.named(9));
    assert!(g.rob(2, WALL));
    for _ in 0..6 {
        g.round_start();
        assert!(!g.may_rob(2) && !g.rob(2, WALL));
    }
    assert!(g.may_rob(3));
    // The next fight begins with a clean record.
    g.relics_over();
    assert!(g.may_rob(2));
}

#[test]
fn a_robbed_boss_loses_what_it_announced() {
    let (mut g, _) = pack::tests::field(pack::tests::NEAR, &[(Resident::Cobra, [80., 0., 0.])]);
    g.portend();
    assert_eq!(g.omens().count(), 1);
    // After its turn the announcement stands no more, and nothing is said.
    let said = |g: &Gate| logged(g, "loses it.");
    assert!(!said(&g) && g.rob(2, WALL) && said(&g));
    assert_eq!(g.omens().count(), 0);
}

#[test]
fn nobody_robs_a_hero_the_dead_or_somebody_who_stands_aside() {
    let (mut g, _) = fight(&[Kind::Rat]);
    assert!(!g.rob(0, WALL) && !g.rob(1, WALL) && !g.rob(3, WALL));
    g.units[2].engaged = false;
    assert!(!g.rob(2, WALL));
    g.units[2].engaged = true;
    g.units[2].f.wounds = g.units[2].f.health();
    assert!(!g.rob(2, WALL));
    g.units[2].f.wounds = 0;
    g.round = 0;
    assert!(!g.rob(2, WALL));
    g.round = 2;
    assert!(g.rob(2, WALL));
}

#[test]
fn a_person_earns_one_strike_a_round_from_all_relics_together() {
    let (mut g, _) = fight(&[Kind::Rat]);
    assert!(g.may_earn(0) && g.earn(0, Femur, 2, false));
    let a = g.rules.queue[0];
    assert_eq!(
        (a.attack, a.step, a.target, a.fixed),
        (Attack::Strike, 2, 2, false)
    );
    assert_eq!((a.relic, a.forecast), (Some(Femur), None));
    assert!(!g.may_earn(0) && !g.earn(0, HeartShield, 2, false));
    // The record goes with the person, the companion has his own.
    g.take_control(1);
    assert!(!g.earn(1, EvilAxe, 2, true) && g.rules.queue.is_empty());
    assert!(g.earn(0, EvilAxe, 2, true));
    assert_eq!(g.rules.queue[0].relic, Some(EvilAxe));
    assert_eq!(g.rules_of(1).queue[0].relic, Some(Femur));
    assert!(!g.may_earn(0) && !g.may_earn(1));
    g.round_start();
    assert!(g.may_earn(0) && g.may_earn(1));
    // Not a foe, not the dead, not outside a fight.
    assert!(!g.may_earn(2) && !g.may_earn(9));
    g.units[1].f.wounds = g.units[1].f.health();
    assert!(!g.earn(1, Femur, 2, false));
    g.round = 0;
    assert!(!g.earn(0, Femur, 2, false));
}

/// Everybody the game knows by name, and everybody it does not. A new foe has
/// to be put on one side.
fn has_a_name(r: Resident) -> bool {
    use Resident::*;
    match r {
        Vukodlak | Zulo | ModernOrsi | Underprince | StowawayElder | Cobra | Lucretia
        | Allatius | Vozhd | Virstania | Etrius | RedKnight | BlackKnight | Regent | Ardan
        | Vaclav | Mercurio | Maqqabah => true,
        Hellhound | BoneWarden | VenPistol | VenShot | VenPipe | VenBat | VenSaw | VenFire
        | WarBeast | Sculpted | GioRevolver | GioRifle | GioAuto | GioPipe | GioBat | GioFist
        | GioSaw | GioStake | GioRocket | OldWraith | SewerGun | SewerLauncher | SewerSpider
        | Alligator | DockSabbat | Stowaway | Wraith | Entombed | Viper | Cultist
        | SerpentBlade | SerpentFire | SerpentGun | Grenadier | Harpoon | ShockAide
        | Incinerator | LeopoldGuard | StakeAide | StakeHunter | HolyAide | LeopoldAide | Wolf
        | RevenantGuard | TzimFledgling | TzimNeonate | TzimElder | VileHopper | BroodHopper
        | TeutonSword | TeutonHammer | TeutonMace | Spider | SwordGhoul | GreatGhoul | BowGhoul
        | AxeGhoul | DarkHunter | WatchBlade | WatchPole | WatchBow | Hopper | Apprentice
        | Magus | Sorcerer | Gargoyle | Whisper | Stalker | Cutpurse | Ravager | Hewer | Warden
        | Thrall | Archivist | Curator | Cantor | Buried | Adept | Corpse | BoneSword
        | BoneGreat | BoneBow => false,
    }
}

#[test]
fn every_foe_with_a_name_of_its_own_is_on_the_one_list() {
    let (mut g, _) = fight(&[Kind::Rat]);
    let mut met = std::collections::BTreeSet::new();
    for room in 0..=255 {
        for kind in (0..600).filter_map(|key| chronicle::occupant(room, key)) {
            g.units[2].kind = kind;
            let named = match kind {
                Kind::Resident(r) => has_a_name(r),
                Kind::Ahzra | Kind::Captain => true,
                _ => false,
            };
            assert_eq!(g.named(2), named, "{room} {}", g.units[2].name());
            if named {
                met.insert(g.units[2].name());
            }
        }
    }
    // She takes the place of Lucretia in the middle of her scene.
    g.units[2].kind = Kind::Resident(Resident::Cobra);
    assert!(g.named(2) && met.insert(g.units[2].name()));
    assert_eq!(met.len(), 18, "{met:?}");
    // The one at the end of the mines has the place to itself.
    g.units[2].kind = Kind::WarGhoul;
    assert!(!g.named(2));
    g.campaign.journey.room = prague::Room::Mines;
    assert!(g.named(2));
}
