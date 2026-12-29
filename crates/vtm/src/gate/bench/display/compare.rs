//! Forecast a swap with the real five-round equipment clock. No dice are
//! rolled, no preview is saved, and a loose stone is used only on the copy.
use super::*;
use inventory::Bag;

const ROW_NAMES: [&str; 9] = [
    "Attack",
    "Hit damage",
    "Parry",
    "Block",
    "Dodge",
    "Lethal soak",
    "Bashing soak",
    "Initiative",
    "Move (m)",
];
type Forecast = [[f32; ROW_NAMES.len()]; 5];

pub(super) fn wearing(bag: &Bag, p: Piece, trial: Option<Item>) -> Option<Bag> {
    let mut next = bag.clone();
    if next.by_mark(p.mark).is_none() {
        if next.count(p.item) == u16::MAX {
            return None;
        }
        next.add(p.item, 1);
        next.pieces.0.push(p);
    }
    if let Some(i) = trial
        && !next.socket(p.mark, i)
    {
        return None;
    }
    if (!p.in_use(bag) || trial.is_none()) && !next.wear_piece(p.mark) {
        return None;
    }
    Some(next)
}

/// The five rounds of a comparison: the heading, the number of the first round
/// and its place on the equipment clock.
type Span = (&'static str, u32, u32);

fn forecast(
    c: &Campaign,
    b: &Bag,
    wounds: u8,
    (_, round, clock): Span,
) -> (Forecast, &'static str) {
    let a = transfer::plain_attack(b);
    let label = match a {
        Attack::Strike => "Strike",
        Attack::Shot => "Bow",
        _ => "Gun",
    };
    let mut f = Gate::fighter_with_gear(c, b, wounds);
    let series = std::array::from_fn(|i| {
        f.mods.kit.beat = ((clock % 5 + i as u32) % 5) as u8;
        f.mods.kit.first = round + i as u32 == 1;
        let totals = transfer::numbers(f, a);
        std::array::from_fn(|n| totals[n])
    });
    (series, label)
}

fn figure(v: f32) -> String {
    if v.fract() == 0. {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

impl Gate {
    /// Between encounters the next fight, during one the rounds from now on.
    fn span(&self) -> Span {
        let clock = self.campaign.rounds;
        if self.phase == Phase::Explore {
            ("Next fight", 1, clock.wrapping_add(1))
        } else {
            ("This fight", self.round.max(1), clock)
        }
    }
    pub(super) fn preview_gear(&self, c: &mut Canvas, p: Piece) {
        let b = &self.hud.bench;
        let bag = &self.campaign.bag;
        let gem = b.gem.filter(|i| p.accepts(*i) && bag.count(*i) > 0);
        let trial = gem.filter(|_| b.trial);
        let Some(next) = wearing(bag, p, trial) else {
            c.center(633, 375, "Cannot preview this change", RED, BODY);
            return;
        };
        let wounds = self.hero().f.wounds;
        let span @ (heading, round, _) = self.span();
        let (old, from) = forecast(&self.campaign, bag, wounds, span);
        let (new, to) = forecast(&self.campaign, &next, wounds, span);
        let title = if trial.is_some() {
            "With gem"
        } else if p.worn {
            "On removal"
        } else {
            "On equip"
        };
        c.txt(421, 285, title, GOLD, TITLE);
        if let Some(i) = gem {
            let s = if trial.is_some() {
                "Without gem".into()
            } else {
                format!("Try {}", i.name())
            };
            c.button(
                [607, 265, 238, 30],
                &c.fit(&s, BODY, 222),
                Action::Bench(E::Trial),
                trial.is_some(),
            );
        }
        let x = |d: usize| 608 + 52 * d as i32;
        c.txt(422, 318, heading, SILVER, CAPS);
        for d in 0..5 {
            c.center(x(d), 318, &format!("R{}", round + d as u32), GOLD, BODY);
        }
        for (i, &label) in ROW_NAMES.iter().enumerate() {
            let y = 340 + 22 * i as i32;
            let r = [418, y - 16, 430, 22];
            if i % 2 == 0 {
                c.rect(r, SUB)
            }
            c.txt(424, y, if i == 0 { to } else { label }, IVORY, BODY);
            for d in 0..5 {
                let (a, b) = (old[d][i], new[d][i]);
                let color = if a < b {
                    MINT
                } else if a > b {
                    RED
                } else {
                    DIM
                };
                c.center(x(d), y, &figure(b), color, BODY);
            }
            if inside(r, c.cursor) {
                let line = |v: &Forecast| {
                    v.iter()
                        .map(|row| figure(row[i]))
                        .collect::<Vec<_>>()
                        .join("    ")
                };
                let hint = match i {
                    0 => "First body attack against an unhurt target.",
                    1 => "Damage with one success left after defense, including wounds.",
                    2..=4 => "First defense, without earlier defense penalties.",
                    5 | 6 => "Body hit without piercing or armour bypass.",
                    7 => "Add a d10 to this rating.",
                    _ => "Includes load and wound penalties.",
                };
                c.tooltip(
                    r,
                    label,
                    vec![
                        format!("Now  /  {}    {}", from, line(&old)),
                        format!("Try  /  {}    {}", to, line(&new)),
                        hint.into(),
                    ],
                );
            }
        }
        c.txt(
            422,
            546,
            "Base form   /   Current wounds   /   No triggers",
            DIM,
            BODY,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::District;
    use vtm_game::rpg::dark_ages::Edge;

    /// The next fight, seen from the clock of this campaign.
    fn next(c: &Campaign) -> Span {
        ("", 1, c.rounds + 1)
    }
    #[test]
    fn compare_counts_gear_that_helps_within_3_m_for_every_blow() {
        let mut c = Campaign::default();
        let attack = |c: &Campaign| forecast(c, &c.bag, 0, next(c)).0.map(|round| round[0]);
        let blade = attack(&c);
        c.bag.ranged = true;
        let bow = attack(&c);
        c.bag.add(Item::Courier, 1);
        assert!(c.bag.equip(Item::Courier));
        assert_eq!(attack(&c), bow, "a shot may go anywhere");
        c.bag.ranged = false;
        assert_eq!(attack(&c), blade.map(|dice| dice + 1.));
    }
    #[test]
    fn a_comparison_during_a_fight_starts_with_the_current_round() {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Explore;
        // The gem adds a die in the first round of a fight. The blade itself
        // adds one that comes and goes with the equipment clock.
        let p = (1..)
            .map(|k| Piece::example(Item::Sword, k, Item::Flint))
            .find(|p| {
                let mut stats = p.stats.iter().flatten();
                p.curse.is_none()
                    && stats
                        .next()
                        .is_some_and(|l| l.stat == Edge::Blade && l.rank < 5)
                    && stats.next().is_none()
            })
            .unwrap();
        g.campaign.bag.add(p.item, 1);
        g.campaign.bag.pieces.0.push(p);
        assert!(g.campaign.bag.wear_piece(p.mark));
        let attack = |g: &Gate| {
            forecast(&g.campaign, &g.campaign.bag, 0, g.span())
                .0
                .map(|r| r[0])
        };
        let mut seen = std::collections::BTreeSet::new();
        for rounds in 5..10 {
            g.campaign.rounds = rounds;
            let now = |first| {
                let f = Gate::equipped_fighter(&g.campaign, 0);
                let mut f = Gate::untargeted(f, Attack::Strike);
                f.mods.kit.first = first;
                f32::from(f.attack_pool(Attack::Strike))
            };
            let (opening, later) = (now(true), now(false));
            assert_eq!(opening, later + 1.);
            seen.insert(later as i32);
            g.phase = Phase::Player;
            for (round, dice) in [(1, opening), (2, later), (6, later)] {
                g.round = round;
                assert_eq!(attack(&g)[0], dice, "round {round} at {rounds}");
                assert_eq!(g.span(), ("This fight", round, rounds));
            }
            g.phase = Phase::Explore;
            assert_eq!(g.span().0, "Next fight");
            g.campaign.rounds = rounds - 1;
            assert_eq!(attack(&g)[0], opening, "the fight after round {rounds}");
        }
        assert_eq!(seen.len(), 2, "the blade changes with the clock");
    }
    #[test]
    fn armoury_compare_swaps_blades_armour_and_stones_without_touching_the_bag() {
        use Item::*;
        let mut c = Campaign::default().with_finds(51);
        c.rounds = 4;
        let mut p = Piece::roll(Mail, District::Prague, 55);
        p.slots = 1;
        p.curse = None;
        c.bag.add(Mail, 1);
        c.bag.pieces.0.push(p);
        c.bag.add(Ford, 1);
        let old = c.clone();
        let spare = wearing(&c.bag, p, None).unwrap();
        let with = wearing(&c.bag, p, Some(Ford)).unwrap();
        assert_eq!(with.count(Ford), 0);
        let (before, _) = forecast(&c, &spare, 0, next(&c));
        let (after, _) = forecast(&c, &with, 0, next(&c));
        for j in 0..5 {
            assert!(after[j][8] >= before[j][8]);
            let mut f = Gate::fighter_with_gear(&c, &with, 0);
            f.mods.kit = with.kit(c.rounds + 1 + j as u32, false);
            f.mods.kit.first = j == 0;
            assert_eq!(after[j][4], f.defense_pool(Defense::Dodge(0)) as f32);
            assert_eq!(after[j][8], f.movement());
        }
        assert!(after[0][8] > before[0][8]);
        let actual = with.by_mark(p.mark).unwrap();
        assert!(
            wearing(&with, actual, None)
                .unwrap()
                .get(Slot::Body)
                .is_none()
        );
        let pole = Piece::roll(Halberd, District::Vienna, 83);
        let armed = wearing(&with, pole, None).unwrap();
        assert_eq!(armed.get(Slot::Main), Some(Halberd));
        assert_eq!(armed.get(Slot::Off), None);
        assert_eq!(c.bag, old.bag);
    }

    #[test]
    fn armoury_the_off_hand_dagger_is_in_use_and_says_how_to_free_it() {
        let mut c = Campaign::default();
        c.recruit_wilhem();
        c.bag
            .pieces
            .0
            .push(Piece::example(Item::Dagger, 11, Item::Thorn));
        c.bag.dual = true;
        let mut g = Gate::new(1, c, None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.phase = Phase::Explore;
        let h = Handle(crate::live::Live::new(Default::default()));
        g.open_bench(None);
        g.edit_bench(&h, E::Shelf(Shelf::Worn));
        let shown = g.campaign.by_shelf(&g.hud.bench);
        assert_eq!(shown.iter().map(|p| p.mark).collect::<Vec<_>>(), [11]);
        assert_eq!(place(shown[0], &g.campaign.bag), "Off hand");
        for e in [E::Store(11), E::Hand(11, Person::Wilhem)] {
            g.edit_bench(&h, e);
            assert_eq!(g.hud.bench.message, "Put away the off-hand dagger first.");
            assert!(g.campaign.bag.by_mark(11).is_some());
        }
        // Once it is back in the pack it can go, and it is an ordinary row again.
        g.field_action(&h, Plan::Dual);
        assert_eq!(place(shown[0], &g.campaign.bag), "Melee");
        g.edit_bench(&h, E::Store(11));
        assert_eq!(g.campaign.stored.0, shown);
    }

    #[test]
    fn armoury_opens_on_the_copy_the_inventory_shows() {
        let mut c = Campaign::default();
        c.bag.add(Item::Sword, 2);
        for (mark, gem) in [(41, Item::Quill), (42, Item::Rain)] {
            c.bag.pieces.0.push(Piece::example(Item::Sword, mark, gem));
        }
        assert!(c.bag.wear_piece(42) && c.bag.equip(Item::Sword));
        let mut g = Gate::new(1, c, None);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.open_bench(Some(Item::Sword));
        assert_eq!(g.hud.bench.mark, Some(42));

        // An ordinary copy has no entry. The first rolled one is chosen then.
        assert!(g.campaign.bag.put_on(Item::Sword, 0));
        g.open_bench(Some(Item::Sword));
        assert_eq!(g.hud.bench.mark, Some(41));
    }

    #[test]
    fn armoury_a_gem_is_tried_with_the_dagger_in_the_off_hand() {
        let mut b = Bag::default();
        let mut p = Piece::example(Item::Dagger, 11, Item::Thorn);
        p.stones = [None; 4];
        b.pieces.0.push(p);
        b.add(Item::Thorn, 1);
        b.dual = true;
        let next = wearing(&b, p, Some(Item::Thorn)).unwrap();
        assert!(next.dual && next.worn(Item::Sword));
        assert!(next.has_stone(Item::Thorn, false));
    }
}
