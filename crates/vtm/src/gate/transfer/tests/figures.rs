//! Every figure beside a choice is the number the fight uses once the thing
//! is on. The rules themselves are asked, for everything there is to wear.
use super::*;
use inventory::District;

const HOME: [District; 6] = [
    District::Mines,
    District::Prague,
    District::Vienna,
    District::Castle,
    District::London,
    District::NewYork,
];

/// The company and one unhurt mortal. Nobody stands in the way.
fn arena() -> (Gate, Handle) {
    let (mut g, h) = gate();
    let mut foe = Unit::new(90, 90, Kind::Resident(Resident::Adept), [0.; 3], 0);
    foe.assign(Role::Resident(Resident::Adept), &g.campaign);
    foe.f = Fighter {
        vampire: false,
        // The unopposed comparison assumes no parrying weapon or cover.
        weapon: dark_ages::Weapon::Unarmed,
        ..dark_ages::KNIGHT
    };
    foe.engaged = true;
    g.units.push(foe);
    for u in &mut g.units {
        u.engaged = true;
    }
    (g, h)
}
/// What the fight asks when member `i` and the foe trade blows now.
fn fought(g: &mut Gate, i: usize) -> Figures {
    let foe = g.units.len() - 1;
    let b = g.kit_bag(i).clone();
    let a = match b.gun() {
        _ if !b.ranged || b.sheathed || g.units[i].wild().in_form() => Attack::Strike,
        Some(gun) => gun.shot(FireMode::Single),
        None => Attack::Shot,
    };
    let [x, y, z] = g.units[i].at;
    let away = if a.ranged() { 5. * METRE } else { 30. };
    g.units[foe].at = [x, y + away, z];
    let f = g.offense(i, a, foe);
    let own = g.profile(i);
    let guard = |d| g.defending(foe, i, d).defense_pool(d) as f32;
    [
        f.attack_pool(a) as f32,
        a.damage_pool(f, 1) as f32,
        guard(Defense::Parry(0)),
        guard(Defense::Block(0)),
        guard(Defense::Dodge(0)),
        own.soak(dark_ages::Damage::Lethal, 0, false) as f32,
        own.soak(dark_ages::Damage::Bashing, 0, false) as f32,
        own.initiative(0).0 as f32,
        g.geared(i).movement(),
        own.soak(dark_ages::Damage::Aggravated, 0, false).into(),
        a.automatic_damage(f, 1).min(a.damage_pool(f, 1)).into(),
        Attack::Strike.sure_soak(own).into(),
        a.difficulty(f, g.units[foe].f).into(),
        Attack::Strike.soak_difficulty(own).into(),
        own.strength.into(),
        own.dex.into(),
        own.stamina.into(),
        own.armor.into(),
        b.weight(),
    ]
}
/// Between two fights the next one counts, and it starts on the next step of
/// the equipment clock. In a fight it is the round that runs.
const TIMES: [(u32, u32); 3] = [(0, 4), (1, 7), (3, 8)];
fn at_time(g: &mut Gate, (round, rounds): (u32, u32)) {
    g.phase = if round == 0 {
        Phase::Explore
    } else {
        Phase::Player
    };
    (g.round, g.campaign.rounds) = (round, rounds);
}
fn into_fight(g: &mut Gate) {
    if g.phase == Phase::Explore {
        let next = g.campaign.rounds + 1;
        at_time(g, (1, next));
    }
}
/// Put it on for real and compare. Says whether it could be put on.
fn prove(g: &mut Gate, i: usize, pick: Pick, s: Slot, time: (u32, u32)) -> bool {
    at_time(g, time);
    let p = g.campaign.people()[i];
    let list = g.wearable(p, s);
    let mine = |x: &&Choice| x.owner == Holder::Person(p) && x.cell.pick == pick;
    let Some(c) = list.iter().find(mine).cloned() else {
        panic!("{pick:?} is not among the choices for {s:?}");
    };
    if c.reason.is_some() {
        return false;
    }
    let before = g.kit_bag(i).clone();
    g.campaign.equip_for(p, pick, s).unwrap();
    // What was on already may still have to be drawn.
    if c.on && matches!(s, Slot::Main | Slot::Off | Slot::Ranged) {
        let b = g.kit_bag_mut(i);
        (b.ranged, b.sheathed) = (s == Slot::Ranged, false);
    }
    let sheet = g.campaign.sheet(i);
    let old = g.units[i].f;
    g.units[i].f = Gate::equipped_fighter(&sheet, old.wounds);
    g.units[i].f.bashing = old.bashing;
    into_fight(g);
    let real = fought(g, i);
    assert_eq!(c.then, real, "{pick:?} {s:?} member {i} at {time:?}");
    *g.kit_bag_mut(i) = before;
    g.units[i].f = old;
    true
}
fn places(i: Item) -> impl Iterator<Item = Slot> {
    i.slot()
        .into_iter()
        .chain((i == Item::Dagger).then_some(Slot::Off))
}
/// A bare pack with the thing in it and a broadsword in hand.
fn pack(g: &mut Gate, bare: &Bag, item: Item, piece: Option<Piece>) -> Pick {
    let b = &mut g.campaign.bag;
    b.clone_from(bare);
    b.add(item, 1);
    b.pieces.0.extend(piece);
    piece.map_or(Pick::Kind(item, b.count(item)), |p| Pick::Exact(p.mark))
}
fn bare() -> Bag {
    let mut b = Bag::default();
    if !b.worn(Item::Sword) {
        b.add(Item::Sword, 1);
        b.equip(Item::Sword);
    }
    b
}

#[test]
fn figures_are_the_numbers_of_the_fight_for_everything_there_is() {
    let (mut g, _h) = arena();
    let bare = bare();
    let (mut plain, mut stones, mut rolled) = (0, 0, 0);
    let mut seed = 0x51de_u64;
    for &item in Item::ALL {
        for s in places(item) {
            for time in TIMES {
                let pick = pack(&mut g, &bare, item, None);
                plain += u32::from(prove(&mut g, HERO, pick, s, time));
            }
            let fitting = |j: &&Item| j.cut().is_some_and(|c| c.fits(item));
            for (k, &stone) in Item::ALL.iter().filter(fitting).enumerate() {
                let p = Piece::example(item, 70_000 + k as u64, stone);
                let pick = pack(&mut g, &bare, item, Some(p));
                let time = TIMES[k % TIMES.len()];
                stones += u32::from(prove(&mut g, HERO, pick, s, time));
            }
            for k in 0..48 {
                seed = mix(seed);
                let p = Piece::roll(item, HOME[k % HOME.len()], seed);
                let pick = pack(&mut g, &bare, item, Some(p));
                rolled += u32::from(prove(&mut g, HERO, pick, s, TIMES[k / 6 % 3]));
            }
        }
    }
    println!("figures: {plain} ordinary, {stones} with a stone, {rolled} rolled");
    assert!(plain > 90 && stones > 500 && rolled > 1500);
}

/// Wounds, blood and the beast count in the figures as they do in the fight.
#[test]
fn figures_follow_the_condition_of_whoever_wears_it() {
    let bare = bare();
    let conditions: [fn(&mut Unit); 6] = [
        |u| u.f.wounds = 3,
        |u| (u.f.wounds, u.f.bashing) = (2, 2),
        |u| u.condition.powers.potence = true,
        |u| u.condition.stumble = true,
        |u| u.condition.disarmed = true,
        |u| u.wild_mut().wolf = true,
    ];
    for hurt in conditions {
        let (mut g, _h) = arena();
        hurt(&mut g.units[HERO]);
        for (k, &item) in Item::ALL.iter().enumerate() {
            for s in places(item) {
                let p = Piece::roll(item, District::Prague, 900 + k as u64);
                for (piece, time) in [(None, TIMES[2]), (Some(p), TIMES[1])] {
                    let pick = pack(&mut g, &bare, item, piece);
                    prove(&mut g, HERO, pick, s, time);
                }
            }
        }
    }
}

#[test]
fn figures_of_a_companion_are_those_of_the_companion() {
    let (mut g, _h) = arena();
    let mut tried = 0;
    for i in 0..g.campaign.people().len() {
        let start = g.kit_bag(i).clone();
        for &item in Item::ALL {
            for s in places(item) {
                g.kit_bag_mut(i).add(item, 1);
                let n = g.kit_bag(i).count(item);
                if holder::ordinary(g.kit_bag(i), item).0 == n {
                    tried += u32::from(prove(&mut g, i, Pick::Kind(item, n), s, TIMES[1]));
                }
                g.kit_bag_mut(i).clone_from(&start);
            }
        }
    }
    assert!(tried > 100, "{tried}");
}

/// Trying on a coat leaves a sheathed blade where it is.
#[test]
fn figures_for_a_coat_do_not_draw_the_blade() {
    let (mut g, _h) = arena();
    let mut b = bare();
    b.sheathed = true;
    let pick = pack(&mut g, &b, Item::Plate, None);
    assert!(prove(&mut g, HERO, pick, Slot::Body, TIMES[2]));
}
