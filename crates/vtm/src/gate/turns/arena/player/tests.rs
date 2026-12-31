use super::{drill::*, *};
use tactics::Grip;

/// Christof alone, his turn, with `foes` war ghouls in front of him.
fn alone(foes: usize, metres: f32) -> (Gate, Handle) {
    let (mut g, h) = floor(1, vec![], &vec![Role::WarGhoul; foes]);
    g.units[HERO].at = [0.; 3];
    for i in 1..=foes {
        g.units[i].at = [metres * METRE, 40. * (i - 1) as f32, 0.];
    }
    g.order = (0..=foes).collect();
    g.turn = 0;
    g.timer = 0;
    g.activate();
    redraw(&mut g, &h);
    assert_eq!(g.phase, Phase::Player);
    (g, h)
}

/// The first choice of a turn, for twenty people of one level.
fn choices(g: &Gate, h: &Handle, skill: Skill) -> Vec<Input> {
    people(g, h, skill, false)
}

/// The same for people who may know the rules of old finds and plain weapons.
pub(super) fn people(g: &Gate, h: &Handle, skill: Skill, finds: bool) -> Vec<Input> {
    (0..20)
        .map(|n| {
            let mut me = Habits::new(seed(n), skill);
            me.finds = finds;
            me.look(g);
            Mind::new(g, h, &me).choose()
        })
        .collect()
}

pub(super) fn count(all: &[Input], f: impl Fn(Input) -> bool) -> usize {
    all.iter().filter(|&&i| f(i)).count()
}

/// A closed door across the way at `x`.
fn door(x: f32, access: doors::Access) -> doors::Leaf {
    doors::Leaf {
        key: 500,
        handle: 500,
        access,
        pivot: false,
        lo: [x - 1., -40., -60.],
        hi: [x + 1., 40., 110.],
        moving: 0,
    }
}

#[test]
fn each_level_heals_at_its_own_wounds() {
    let heals = |i| i == Input::Act(Action::Heal);
    for (skill, t) in measure::SKILLS.into_iter().zip([&NEW, &AVERAGE, &EXPERT]) {
        let (mut g, h) = alone(1, 1.);
        let box_ = g.units[HERO].f.boxes(1);
        assert_eq!(count(&choices(&g, &h, skill), heals), 0);
        g.units[HERO].f.wounds = (t.mend - 1) * box_;
        assert_eq!(count(&choices(&g, &h, skill), heals), 0);
        g.units[HERO].f.wounds = t.mend * box_;
        assert_eq!(count(&choices(&g, &h, skill), heals), 20);
        // Without a flask there is nothing to drink.
        g.campaign.bag = inventory::Bag::empty();
        assert_eq!(count(&choices(&g, &h, skill), heals), 0);
    }
}

#[test]
fn a_clinch_is_broken_before_anything_else() {
    let (mut g, h) = alone(2, 0.6);
    g.rules.grip = Some(Grip {
        foe: 1,
        holder: 1,
        clinch: true,
    });
    g.units[HERO].f.wounds = 5 * g.units[HERO].f.boxes(1);
    let will = |i| i == Input::Declare(None, Plan::Will);
    let escape = |i| i == Input::Declare(None, Plan::Escape);
    let crush = |i| i == Input::Attack(1, Attack::Crush);
    // Even the last point of Willpower goes into it.
    g.campaign.willpower = 1;
    let [new, average, expert] = measure::SKILLS.map(|s| count(&choices(&g, &h, s), will));
    assert!(new < 8 && (9..20).contains(&average) && expert == 20);
    decide(&mut g, &h, &mut Habits::new(1, Skill::Expert));
    assert_eq!(g.campaign.willpower, 0);
    assert_eq!(count(&choices(&g, &h, Skill::Average), escape), 20);
    assert_eq!(count(&choices(&g, &h, Skill::Expert), escape), 20);
    // Beginners also press the attack button that is still lit.
    let new = choices(&g, &h, Skill::New);
    assert!(count(&new, escape) > 3 && count(&new, crush) > 3, "{new:?}");
    let mut me = Habits::new(1, Skill::Average);
    decide(&mut g, &h, &mut me);
    assert!(g.hero().acted && me.rescues.is_empty());
}

#[test]
fn a_far_foe_is_approached_and_an_empty_gun_reloaded() {
    let (mut g, h) = alone(1, 5.);
    g.remaining = 2. * METRE;
    g.campaign.bag = inventory::Bag::empty();
    g.campaign.bag.add(Item::Halberd, 1);
    g.campaign.bag.equip(Item::Halberd);
    for skill in measure::SKILLS {
        let all = choices(&g, &h, skill);
        assert_eq!(count(&all, |i| matches!(i, Input::Attack(..))), 0);
        assert!(count(&all, |i| i == Input::Close(1)) > 14, "{all:?}");
    }
    // Setting out rolls nothing, and the player has no part in the dice.
    let (dice, mut me) = (g.rng, Habits::new(1, Skill::Expert));
    decide(&mut g, &h, &mut me);
    assert_eq!((me.last, g.rng), (Some(Input::Close(1)), dice));
    (g.walk, g.remaining) = (None, 2. * METRE);
    let b = &mut g.campaign.bag;
    b.add(Item::Revolver, 1);
    b.add(Item::Cartridges, 12);
    b.equip(Item::Revolver);
    b.ranged = true;
    let reload = |i| i == Input::Declare(None, Plan::Reload(false));
    for skill in measure::SKILLS {
        assert!(count(&choices(&g, &h, skill), reload) > 14);
    }
}

#[test]
fn a_foe_one_step_away_behind_a_door_still_takes_a_walk() {
    let (mut g, h) = alone(1, 1.);
    g.map.doors.push(door(20., doors::Access::Approach));
    // An expert enters the attack instead, which starts with the same walk.
    for skill in [Skill::New, Skill::Average] {
        let all = choices(&g, &h, skill);
        assert!(count(&all, |i| i == Input::Close(1)) > 14, "{all:?}");
    }
}

#[test]
fn spare_willpower_goes_into_a_blow() {
    let will = |i| i == Input::Declare(None, Plan::Will);
    let (mut g, h) = alone(1, 1.);
    let count_all = |g: &Gate| measure::SKILLS.map(|s| count(&choices(g, &h, s), will));
    g.campaign.willpower = 5;
    let [new, average, expert] = count_all(&g);
    assert!(new < 6 && (5..16).contains(&average) && expert > 17);
    // Not for a walk, not from the last points, and only once a round.
    g.units[1].at[0] = 5. * METRE;
    assert_eq!(count_all(&g), [0; 3]);
    g.units[1].at[0] = METRE;
    g.campaign.willpower = 4;
    assert_eq!(count_all(&g), [0; 3]);
    g.campaign.willpower = 6;
    let mut me = Habits::new(1, Skill::Expert);
    decide(&mut g, &h, &mut me);
    assert_eq!(
        (me.last, g.campaign.willpower),
        (Some(Input::Declare(None, Plan::Will)), 5)
    );
    assert_eq!(count_all(&g), [0; 3]);
}

#[test]
fn holy_water_is_thrown_at_ahzra() {
    let water = |i| i == Input::Attack(1, Attack::Water);
    let (mut g, h) = alone(1, 2.);
    g.campaign.bag.add(Item::Holy, 1);
    let count_all = |g: &Gate| measure::SKILLS.map(|s| count(&choices(g, &h, s), water));
    assert_eq!(count_all(&g), [0; 3]);
    g.units[1].kind = Kind::Ahzra;
    let [new, average, expert] = count_all(&g);
    assert!(new < 6 && (6..18).contains(&average) && expert == 20);
}

#[test]
fn a_lost_foe_is_searched_for_only_when_the_fight_stalls() {
    // Less than four metres from the old spot it is found at once, five
    // metres away a round later.
    for (side, wait) in [(2., 3), (4., 4)] {
        let (mut g, h) = alone(1, 3.);
        let (old, new) = (g.units[1].at, [0., side * METRE, 0.]);
        let walk = |g: &Gate, me: &mut Habits| {
            me.look(g);
            match Mind::new(g, &h, me).choose() {
                Input::Walk(at) => Some(at),
                _ => None,
            }
        };
        let mut me = Habits::new(1, Skill::Expert);
        let mut blind = Habits::new(1, Skill::Expert);
        me.look(&g);
        g.hud.views.visible[1] = false;
        g.units[1].at = new;
        assert_eq!(walk(&g, &mut me), Some(old));
        g.units[HERO].at = old;
        for n in 1..=wait {
            g.round += 1;
            let found = (n == wait).then_some(new);
            assert_eq!(walk(&g, &mut me), found, "{side} m aside, round {n}");
        }
        // Nobody searches for a foe that was never on the screen.
        assert_eq!(walk(&g, &mut blind), None);
    }
}

#[test]
fn corpse_powers_wait_for_a_body_in_sight() {
    let (mut g, h) = alone(1, 1.);
    let mut v = vitae::Vitae::christof(true);
    v.instructed = true;
    v.pool = 9;
    g.campaign.journey.vitae = Some(v);
    g.campaign.party.lead = Person::Serena;
    g.units[HERO].person = Some(Person::Serena);
    g.campaign.journey.room = prague::Room::Place(23);
    g.campaign.journey.record_corpse(101, [-48., 0., 0.]);
    let power = |g: &Gate, tried: &[Power]| {
        let mut me = Habits::new(1, Skill::Expert);
        me.look(g);
        me.tried = tried.to_vec();
        Mind::new(g, &h, &me).power()
    };
    let hordes = Power::Hordes;
    let seal = Power::Art(discipline::Art::Seal);
    assert_eq!(power(&g, &[]), Some(Input::Blood(None, hordes)));
    assert_eq!(power(&g, &[hordes]), Some(Input::Blood(None, seal)));
    // Near enough for the button, but behind a door.
    g.map.doors.push(door(-24., doors::Access::Switch));
    assert!(g.usable(Action::Blood(hordes)) && g.usable(Action::Blood(seal)));
    assert_eq!(power(&g, &[]), None);
}

/// A whole fight with every decision made twice: looking must change nothing.
/// Returns the inputs.
pub(super) fn watched(g: &mut Gate, h: &Handle, me: &mut Habits) -> Vec<Input> {
    let mut all = vec![];
    for _ in 0..STEPS {
        redraw(g, h);
        match g.phase {
            Phase::Explore | Phase::Defeat => break,
            Phase::Player if g.beast_rides() => decide(g, h, me),
            Phase::Player | Phase::React if g.walk.is_none() => {
                me.look(g);
                let before = (shot(g), g.rng);
                let i = Mind::new(g, h, me).choose();
                assert!(before == (shot(g), g.rng));
                if let Input::Attack(to, k) = i {
                    let m = Mind::new(g, h, me);
                    let stride =
                        || !k.ranged() && m.path(to).unwrap() <= g.remaining + g.reach(HERO);
                    assert!(g.possible(k, to) && (m.in_reach(to, k) || stride()));
                }
                decide(g, h, me);
                assert_eq!(me.last, Some(i));
                all.push(i);
            }
            _ => g.advance(h, 10_000),
        }
        g.choices.drain();
    }
    assert!(matches!(g.phase, Phase::Explore | Phase::Defeat));
    assert_eq!(me.rescues, Vec::<String>::new());
    all
}

#[test]
fn every_input_is_legal_and_moves_the_fight_on() {
    let foes = [Resident::GioRevolver, Resident::GioBat, Resident::GioSaw].map(Role::Resident);
    for (n, skill) in measure::SKILLS.into_iter().enumerate() {
        let (mut g, h) = floor(seed(n as u32), party::Partner::cast(true), &foes);
        watched(&mut g, &h, &mut Habits::new(7, skill));
    }
}

/// The estimate leaves out exploding tens, so it may sit a little low.
fn agrees(g: &mut Gate, who: usize, k: Attack, d: Defense) -> (f32, f32) {
    let to = 1 - who;
    let (a, v) = (g.offense(who, k, to), g.defending(who, to, d));
    let guard = v
        .can_defend(d, k, a)
        .then(|| (v.defense_pool(d), v.defense_difficulty(d, k)));
    assert_eq!(guard.is_some(), d != Defense::None);
    let guess = odds::blow(a, v, k, guard);
    let left = (v.health() - v.wounds).max(1);
    let mut real = [0; 3];
    for _ in 0..20_000 {
        let mut after = v;
        let s = strike(&mut a.clone(), &mut after, d, k, || g.die());
        if s.counter {
            continue;
        }
        let dead = !after.conscious();
        real[0] += u32::from(s.lost.min(left));
        real[1] += u32::from(dead);
        real[2] += u32::from(s.dazed && !dead);
    }
    let real = real.map(|n| n as f32 / 20_000.);
    println!("{who} {k:?} {d:?} -{}: {guess:?} {real:?}", v.wounds);
    assert!((guess.harm - real[0]).abs() < 0.25);
    assert!((guess.kill - real[1]).abs() < 0.05);
    assert!((guess.daze - real[2]).abs() < 0.05);
    (guess.harm, guess.kill)
}

#[test]
fn the_estimate_agrees_with_the_dice() {
    let pistol = Role::Resident(Resident::GioRevolver);
    let shot = Gun::Revolver.shot(FireMode::Single);
    for (foe, who, k, d, wounds) in [
        (pistol, HERO, Attack::Strike, Defense::None, 0),
        // Unhurt victims hardly ever die of one blow. This one often does.
        (pistol, HERO, Attack::Strike, Defense::None, 4),
        (Role::WarGhoul, HERO, Attack::Strike, Defense::Dodge(0), 0),
        (Role::WarGhoul, 1, Attack::Strike, Defense::Parry(0), 0),
        (pistol, 1, shot, Defense::None, 0),
    ] {
        let (mut g, _) = floor(1, vec![], &[foe]);
        // Only a vampire halves the harm of bullets.
        g.units[HERO].f.vampire = true;
        g.units[1 - who].f.wounds = wounds;
        agrees(&mut g, who, k, d);
    }
}

#[test]
fn the_estimate_knows_the_flamethrower() {
    let (mut g, _) = floor(1, vec![], &[Role::Resident(Resident::Incinerator)]);
    g.units[1].at = [-60., -67.5, 0.];
    let [bare, tough] = [0, 4].map(|fortitude| {
        g.units[HERO].f.fortitude = fortitude;
        agrees(&mut g, 1, Attack::Jet, Defense::None).0
    });
    assert!(tough < bare / 2., "{bare} {tough}");
}

/// A vampire stays up while bruises alone fill the track.
#[test]
fn the_estimate_knows_that_bruises_do_not_fell_a_vampire() {
    let (mut g, _) = floor(1, vec![], &[Role::WarGhoul]);
    g.units[1].at = [-180., -67.5, 0.];
    let f = &mut g.units[HERO].f;
    f.vampire = true;
    let full = f.health();
    let kill = [full - 1, full].map(|bruises| {
        let f = &mut g.units[HERO].f;
        (f.wounds, f.bashing) = (bruises, bruises);
        agrees(&mut g, 1, Attack::Kick, Defense::None).1
    });
    assert!(kill[0] < kill[1], "{kill:?}");
}

#[test]
fn the_same_seed_gives_the_same_fight() {
    let run = |n| {
        let (mut g, h) = floor(n, party::Partner::cast(false), &[Role::WarGhoul; 3]);
        let p = play(&mut g, &h, Skill::Expert, n);
        (p.log, p.rng, p.me.inputs)
    };
    assert!(run(5) == run(5));
    assert!(run(5) != run(6));
}

/// Later phases tune enemies against these levels, so they must stay apart.
#[test]
#[ignore = "uses the local game archives"]
fn the_levels_keep_their_order() {
    // Fewer than about fifty fights a level only measure luck.
    let few = (48 / rooms::ENCOUNTERS.len() as u32).max(4);
    let fights = var("N").map_or(few, |n| n.parse().unwrap());
    let mut wins = [0; 3];
    let mut wounds = [0; 3];
    for e in rooms::ENCOUNTERS {
        let one = |skill| {
            let mut stage = rooms::Stage::open(e);
            let all = (0..fights).map(|n| {
                let (mut g, h) = stage.begin(seed(n));
                let p = play(&mut g, &h, skill, seed(n));
                assert_ne!(p.end, End::Unfinished, "{} {skill:?} {n}", e.id);
                (u32::from(p.end == End::Won), p.wounds)
            });
            all.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        };
        std::thread::scope(|s| {
            for (n, t) in measure::SKILLS
                .map(|k| s.spawn(move || one(k)))
                .into_iter()
                .enumerate()
            {
                let (won, lost) = t.join().unwrap();
                wins[n] += won;
                wounds[n] += lost;
            }
        });
        println!("{}: wins {wins:?} wounds {wounds:?}", e.id);
    }
    // Easy rooms hardly tell the levels apart by wins, so allow for luck there.
    let luck = ((fights * rooms::ENCOUNTERS.len() as u32) as f32).sqrt() as u32 / 2;
    assert!(wins.is_sorted_by(|a, b| *a <= b + luck), "{wins:?}");
    assert!(wounds.is_sorted_by(|a, b| a >= b), "{wounds:?}");
}
