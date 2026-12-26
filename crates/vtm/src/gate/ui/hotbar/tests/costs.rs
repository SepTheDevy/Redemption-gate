//! What a tile costs, why it is refused and how many there are, held against
//! what a press really does.
use super::*;

/// What a press really takes, against what the filter says it does.
fn spend(g: &mut Gate, h: &Handle, tile: Tile, note: &str) {
    let pool = |g: &Gate| g.campaign.vitae().map_or(0, |v| v.pool);
    // Everything that can be shot: arrows, rounds in the bag and loaded ones.
    let arrows = |g: &Gate| {
        let bag = &g.campaign.bag;
        let loose: u32 = (Item::ALL
            .iter()
            .filter(|&&i| i == Item::Arrow || i.rounds()))
        .map(|&i| u32::from(bag.count(i)))
        .sum();
        let loaded: u32 = (crate::gate::Gun::ALL.into_iter())
            .map(|k| u32::from(bag.load(k).total()))
            .sum();
        loose + loaded
    };
    let (blood, shot, turn) = (pool(g), arrows(g), g.turn);
    let will = g.campaign.willpower;
    let costs = g.costs(tile);
    let action = g.face(tile).3;
    g.act(h, action);
    // An attack is only chosen now. The click on the foe follows.
    if let Action::Select(k) = action {
        g.attack(h, k);
    }
    let is = |c, spent: bool, what: &str| {
        assert_eq!(
            costs.contains(&c),
            spent,
            "{tile:?} {what} {note} {}",
            g.note
        );
    };
    // Whoever delays lets somebody else go first and still has the action.
    let passed = tile != Tile::Skill(Plan::Delay) && (g.turn != turn || g.phase != Phase::Player);
    let over = g.hero().acted || passed;
    is(Cost::Action, over || g.sprint, "action");
    is(Cost::Willpower, g.campaign.willpower < will, "will");
    if tile != Tile::Use(Item::Flask) {
        is(Cost::Blood, pool(g) < blood, "blood");
    }
    // A shot after a guard waits for its turn.
    if g.rules.queue.is_empty() {
        is(Cost::Arrows, arrows(g) < shot, "arrows");
    }
}
/// Every tile there is.
fn every_tile() -> Vec<Tile> {
    let lanes = bar::defaults();
    let powers = [
        Power::Mend,
        Power::Strength,
        Power::Potence,
        Power::Celerity,
        Power::Feral,
        Power::Senses,
        Power::Soul,
        Power::Silence,
        Power::Unseen,
        Power::Hordes,
        Power::Feed,
        Power::Fortitude,
    ];
    let powers = (powers.into_iter())
        .chain(discipline::Art::ALL.iter().map(|&a| Power::Art(a)))
        .map(Tile::Blood);
    let pack = Item::ALL.iter().map(|&i| Tile::Use(i));
    let all = lanes.into_iter().flatten().chain(powers).chain(pack);
    all.filter(|&t| t != Tile::Gap).collect()
}
const HANDS: [Item; 3] = [Item::Sword, Item::Bow, Item::Pistol];
/// The first turn with everything a tile may need.
fn supplied(tile: Tile, hand: Item) -> (Gate, Handle) {
    let (mut g, h) = battle();
    let bag = &mut g.campaign.bag;
    for i in [
        Item::Bow,
        Item::Pistol,
        Item::Holy,
        Item::Stake,
        Item::Flask,
        Item::Dagger,
    ] {
        bag.add(i, 1);
    }
    bag.add(Item::Arrow, 12);
    bag.add(Item::Nine, 40);
    if let Tile::Use(i) = tile {
        bag.add(i, 1);
    }
    if !bag.worn(hand) {
        bag.equip(hand);
    }
    bag.ranged = hand != Item::Sword;
    bag.reload(crate::gate::Gun::Pistol);
    g.campaign.willpower = 5;
    g.refresh(&h);
    g.units[0].f.archery = 4;
    g.units[0].f.mods.firearms = 3;
    (g, h)
}
#[test]
fn the_costs_are_the_ones_the_rules_take() {
    let (mut first, mut again) = (0, 0);
    for tile in every_tile() {
        for hand in HANDS {
            let (mut g, h) = supplied(tile, hand);
            if g.tile_reason(tile).is_some() {
                continue;
            }
            spend(&mut g, &h, tile, "first");
            first += 1;
            // Pressed once more in a later turn, some of them end instead.
            if g.phase != Phase::Player || !matches!(tile, Tile::Blood(_) | Tile::Use(_)) {
                continue;
            }
            (g.units[0].acted, g.panel) = (false, Panel::World);
            if g.tile_reason(tile).is_none() {
                spend(&mut g, &h, tile, "again");
                again += 1;
            }
        }
    }
    assert!(first > 300 && again > 100, "{first} {again}");
}

/// Between fights nobody counts actions. Blood and will cost the same, and a
/// tile that gives a reason does nothing, as in a turn.
#[test]
fn between_fights_a_tile_costs_and_refuses_the_same() {
    let (mut open, mut shut) = (0, 0);
    for tile in every_tile() {
        for (hand, foe) in HANDS.into_iter().flat_map(|i| [(i, true), (i, false)]) {
            let (mut g, h) = supplied(tile, hand);
            g.phase = Phase::Explore;
            (g.round, g.turn) = (0, 0);
            g.order.clear();
            g.units.iter_mut().for_each(|u| u.engaged = false);
            if !foe {
                g.units.truncate(1);
                g.target = None;
            }
            let (why, costs) = (g.tile_reason(tile), g.costs(tile));
            let before = g.campaign.clone();
            g.act(&h, g.face(tile).3);
            let c = &g.campaign;
            let note = format!("{tile:?} {hand:?} foe {foe}: {why:?} {}", g.note);
            if why.is_some() {
                shut += 1;
                assert!(*c == before, "{note}");
                assert!(g.phase == Phase::Explore && g.armed.is_none(), "{note}");
                continue;
            }
            open += 1;
            let blood = |c: &Campaign| c.vitae().map_or(0, |v| v.pool);
            if tile != Tile::Use(Item::Flask) {
                let spent = blood(c) < blood(&before);
                assert_eq!(costs.contains(&Cost::Blood), spent, "blood {note}");
            }
            let spent = c.willpower < before.willpower;
            assert_eq!(costs.contains(&Cost::Willpower), spent, "will {note}");
        }
    }
    assert!(open > 150 && shut > 150, "{open} {shut}");
}

/// The place of a thing says before the press what the press will do, for
/// everything in the game, in a turn, in a foe's turn and between fights.
#[test]
fn every_thing_says_what_a_press_will_do() {
    for &i in Item::ALL {
        for phase in [Phase::Player, Phase::Enemy, Phase::Explore] {
            let (mut g, h) = battle();
            g.phase = phase;
            let tile = Tile::Use(i);
            g.campaign.bag.empty_of(i);
            let why = g.tile_reason(tile);
            assert!(why.is_some(), "{i:?} is used up in {phase:?}");
            g.campaign.bag.add(i, 1);
            if phase == Phase::Player {
                assert_eq!(g.costs(tile).contains(&Cost::Action), g.spends_action(i));
            }
            let why = g.tile_reason(tile);
            let state = |g: &Gate| {
                let b = &g.campaign.bag;
                let hero = g.hero();
                (b.clone(), g.panel, hero.f.wounds, hero.acted)
            };
            let before = state(&g);
            g.act(&h, g.face(tile).3);
            let done = state(&g) != before || i == Item::Holy || i == Item::Stake;
            if why.is_none() {
                assert!(done, "{i:?} did nothing in {phase:?}: {}", g.note);
            } else if g.phase == phase {
                assert!(state(&g) == before, "{i:?} {why:?} in {phase:?}");
            }
        }
    }
}
impl inventory::Bag {
    fn empty_of(&mut self, i: Item) {
        while self.count(i) > 0 {
            if self.worn(i) {
                self.equip(i);
            }
            self.take(i);
        }
    }
}

/// What is marked in a window goes to the mover as it is.
#[test]
fn a_marked_thing_and_an_order_to_move_it_mean_the_same() {
    use crate::gate::transfer::{self, Holder, Pick};
    use crate::gate::ui::spot;
    let mut c = crate::gate::campaign::Campaign::default();
    c.bag.add(Item::Rain, 3);
    let marked = [spot::Key::Exact(901), spot::Key::Kind(Item::Rain)];
    let list = marked.map(|k| k.pick(2));
    assert_eq!(list, [Pick::Exact(901), Pick::Kind(Item::Rain, 2)]);
    assert_eq!(list.map(transfer::Key::from), marked);
    let lead = Holder::Person(c.party.lead);
    let m = c.move_items(&list[1..], lead, Holder::Storage).unwrap();
    assert_eq!(m.picks(), list[1..]);
}
