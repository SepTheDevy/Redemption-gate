//! Giant's Blood: how far a foe is driven back, what stops it and what that
//! costs it.
use super::*;

/// What the tooltip of the Kick says about the way of the foe.
fn way(g: &Gate) -> String {
    let lines = g.hint(Action::Plan(KICK));
    let mut said = lines.into_iter().filter(|l| l.ends_with("No damage."));
    let line = said.next().expect("Giant's Blood says nothing");
    assert!(said.next().is_none());
    line
}
/// The words of the forecast for what stands in the log.
fn foretold(log: &str, robbed: bool) -> String {
    let log = log
        .replace("Driven back", "Drives it back")
        .replace("No room", "It has no room");
    let turn = if robbed {
        " It loses its next turn."
    } else {
        ""
    };
    format!("{}.{turn} No damage.", log.trim_end_matches('.'))
}
/// Kicks the foe that is aimed at. What the tooltip promised has to stand in
/// the log and to have happened. Gives the words back, or nothing if the Kick
/// never came to it.
fn attempt(g: &mut Gate, h: &Handle) -> Option<String> {
    let foe = g.target.unwrap();
    g.scout_flights(h);
    let said = way(g);
    let hurt = |g: &Gate| (g.units[foe].f.wounds, g.units[foe].f.bashing);
    let lost = |g: &Gate| g.units[foe].condition.denied;
    let (start, wounds, denied) = (g.units[foe].at, hurt(g), lost(g));
    g.history.clear();
    g.attack(h, Attack::Kick);
    settle(g, h);
    let far = distance(start, g.units[foe].at);
    let Some(log) = line(g, GiantsBlood) else {
        assert_eq!((far, hurt(g), lost(g)), (0., wounds, denied));
        return None;
    };
    let robbed = logged(g, "and loses its next turn.");
    assert_eq!(hurt(g), wounds, "it does no damage");
    assert_eq!(robbed, lost(g) != denied);
    assert_eq!(far > 0., log.starts_with("Driven back"), "{log}, {far}");
    // It is rounded to a tenth, and the floor gives way by a unit at most.
    let told = log.split(' ').find_map(|w| w.parse::<f32>().ok());
    assert!(
        (told.unwrap_or(0.) - far / METRE).abs() < 0.07,
        "{log}, {far}"
    );
    if !said.contains("up to") {
        assert_eq!(said, foretold(&log, robbed));
    }
    Some(said)
}
fn kick(g: &mut Gate, h: &Handle) -> String {
    attempt(g, h).unwrap_or_else(|| panic!("no Kick. {} {:#?}", g.note, g.history))
}
/// Christof wears Giant's Blood and has the first foe before him.
fn giant_blooded(foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = facing(foes);
    wear(&mut g, &h, 0, GiantsBlood);
    (g, h)
}
/// A pillar, or a door that is shut.
fn block(n: usize, lo: [f32; 2], hi: [f32; 2]) -> doors::Leaf {
    doors::Leaf {
        key: 500 + n,
        handle: 500 + n,
        lo: [lo[0], lo[1], -60.],
        hi: [hi[0], hi[1], 110.],
        ..wall(0.)
    }
}
/// The first foe has struck since the last look.
fn struck(watch: &Watch) -> bool {
    watch.calls().iter().any(|c| c.starts_with("strike 2 "))
}
/// A turn of the first foe has begun since the last look, whatever it did then.
fn had_turn(watch: &Watch) -> bool {
    watch.calls().iter().any(|c| c.starts_with("turn 2 "))
}

const FREE: &str = "Drives it back 3 m. No damage.";
const GENERAL: &str =
    "Drives it back up to 3 m. If stopped short, it loses its next turn. No damage.";
const AT_THE_WALL: &str = "Drives it back 1 m and no further. It loses its next turn. No damage.";
const FOR_NOTHING: &str = "Drives it back 1 m and no further. That costs it no turn. No damage.";

#[test]
fn a_kick_that_lands_drives_the_foe_back_and_does_no_damage() {
    let (mut landed, mut hurt) = (0, 0);
    for seed in 1..=60 {
        for blooded in [true, false] {
            let (mut g, h) = facing(&[SWORD]);
            if blooded {
                wear(&mut g, &h, 0, GiantsBlood);
            }
            g.rng = seed;
            g.scout_flights(&h);
            assert_eq!(told(&g, KICK).contains(FREE), blooded);
            let f = g.units[2].f;
            g.attack(&h, Attack::Kick);
            settle(&mut g, &h);
            let far = distance([40., 0., 0.], g.units[2].at);
            let u = &g.units[2];
            let wounded = (u.f.wounds, u.f.bashing) != (f.wounds, f.bashing);
            if blooded {
                assert!(far == 0. || (far - 3. * METRE).abs() < 0.1, "{far}");
                assert_eq!(
                    far > 0.,
                    logged(&g, "Christof / Giant's Blood > Driven back 3 m")
                );
                assert!(!wounded && !logged(&g, "loses its next turn"));
                landed += usize::from(far > 0.);
            } else {
                assert!(far == 0. && line(&g, GiantsBlood).is_none());
                hurt += usize::from(wounded);
            }
        }
    }
    assert!((10..60).contains(&landed) && hurt > 5, "{landed} {hurt}");
}

#[test]
fn whatever_stops_the_foe_is_told_beforehand_and_costs_it_a_turn() {
    let cases: [(Change, &str); 13] = [
        (|_| (), "Drives it back 3 m."),
        (
            |g| g.map.doors.push(wall(100.)),
            "Drives it back 1 m and no further. It loses its next turn.",
        ),
        (
            |g| g.map.doors.push(wall(45.)),
            "It has no room to fall back. It loses its next turn.",
        ),
        // A pillar in the way and one beside it.
        (
            |g| g.map.doors.push(block(0, [90., -20.], [110., 20.])),
            "Drives it back 0.8 m and no further. It loses its next turn.",
        ),
        (
            |g| g.map.doors.push(block(0, [90., 60.], [110., 100.])),
            "Drives it back 3 m.",
        ),
        // The floor ends.
        (
            |g| {
                put(g, 0, [160., 0., 0.]);
                put(g, 2, [200., 0., 0.]);
            },
            "Drives it back 1.8 m and no further. It loses its next turn.",
        ),
        // A foe, a friend and somebody dead.
        (
            |g| put(g, 3, [150., 0., 0.]),
            "Drives it back 1 m into Bone guard 2. It loses its next turn.",
        ),
        (
            |g| put(g, 1, [150., 0., 0.]),
            "Drives it back 1 m into Wilhem. It loses its next turn.",
        ),
        (
            |g| {
                put(g, 3, [150., 0., 0.]);
                g.units[3].f.injure(Damage::Lethal, 99);
            },
            "Drives it back 3 m.",
        ),
        // An open door, a shut one and the wall beside them.
        (
            |g| {
                g.map = nav::Map::twin_rooms();
                put(g, 0, [-80., 0., 0.]);
                put(g, 2, [-40., 0., 0.]);
            },
            "Drives it back 3 m.",
        ),
        (
            |g| {
                g.map = nav::Map::twin_rooms();
                put(g, 0, [-80., 0., 0.]);
                put(g, 2, [-40., 0., 0.]);
                g.map.doors.push(block(0, [29., -60.], [31., 60.]));
            },
            "Drives it back 1.3 m and no further. It loses its next turn.",
        ),
        (
            |g| {
                g.map = nav::Map::twin_rooms();
                put(g, 0, [-80., 100., 0.]);
                put(g, 2, [-40., 100., 0.]);
            },
            "Drives it back 0.5 m and no further. It loses its next turn.",
        ),
        // Aslant, into a corner.
        (
            |g| {
                put(g, 0, [230., 230., 0.]);
                put(g, 2, [260., 260., 0.]);
            },
            "Drives it back 1 m and no further. It loses its next turn.",
        ),
    ];
    for (set, words) in cases {
        let (mut g, h) = giant_blooded(&[SWORD, SWORD]);
        // Out of the way of the smaller rooms.
        put(&mut g, 1, [-200., 150., 0.]);
        put(&mut g, 3, [-200., -150., 0.]);
        set(&mut g);
        let watch = lands();
        assert_eq!(kick(&mut g, &h), format!("{words} No damage."));
        let robbed = words.contains("loses its next turn");
        assert_eq!(
            g.units[2].condition.relics.tricks.shoved,
            if robbed { 2 } else { 0 }
        );
        // It has no turn in this round, and in the next it has one.
        watch.calls();
        rest(&mut g, &h);
        assert_eq!(had_turn(&watch), !robbed, "{words} {:#?}", g.history);
        assert_eq!(g.units[2].condition.dazed, 0);
        rest(&mut g, &h);
        assert!(had_turn(&watch), "{words}");
    }
}

#[test]
fn the_forecast_is_right_wherever_everybody_stands() {
    let mut dice = 5_u64;
    let mut any = move |span: f32| {
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (dice >> 40) as f32 / (1_u64 << 24) as f32 * span
    };
    let (mut free, mut ground, mut body, mut stuck, mut walked) = (0, 0, 0, 0, 0);
    for n in 0..500 {
        let (mut g, h) = fight(&[SWORD, SWORD, SWORD]);
        let pillars = any(4.) as usize;
        for i in 0..pillars {
            let at = [any(500.) - 250., any(500.) - 250.];
            let size = [10. + any(50.), 10. + any(50.)];
            let hi = [at[0] + size[0], at[1] + size[1]];
            g.map.doors.push(block(i, at, hi));
        }
        // Nobody stands in a pillar or in somebody else.
        for i in 0..g.units.len() {
            let taken = |g: &Gate, p: Pos| {
                let blocked =
                    |l: &doors::Leaf| (0..2).all(|k| p[k] > l.lo[k] - 20. && p[k] < l.hi[k] + 20.);
                g.units[..i].iter().any(|u| distance(u.at, p) < 48.)
                    || g.map.doors.iter().any(blocked)
            };
            let mut at = [0.; 3];
            for _ in 0..200 {
                // The first foe comes close to Christof now and then.
                at = if i == 2 && n % 3 > 0 {
                    let near = g.units[0].at;
                    let turn = any(std::f32::consts::TAU);
                    [near[0] + 49. * turn.cos(), near[1] + 49. * turn.sin(), 0.]
                } else {
                    [any(560.) - 280., any(560.) - 280., 0.]
                };
                if at[0].abs().max(at[1].abs()) < 290. && !taken(&g, at) {
                    break;
                }
            }
            if at[0].abs().max(at[1].abs()) >= 290. {
                at = [0.; 3];
            }
            put(&mut g, i, at);
        }
        // Christof or Wilhem, and any foe.
        let wearer = usize::from(n % 4 == 0);
        wear(&mut g, &h, wearer, GiantsBlood);
        if wearer == 1 {
            g.units[HERO].acted = true;
            g.end_turn();
        }
        g.remaining = any(500.);
        if n % 5 == 0 {
            g.target = Some(3);
        }
        let from = g.hero().at;
        let _watch = lands();
        let Some(said) = attempt(&mut g, &h) else {
            continue;
        };
        assert!(!said.contains("up to"), "{n} {said}");
        walked += usize::from(distance(from, g.hero().at) > 1.);
        match () {
            _ if said == FREE => free += 1,
            _ if said.contains("no room") => stuck += 1,
            _ if said.contains(" into ") => body += 1,
            _ => ground += 1,
        }
    }
    let seen = [free, ground, body, stuck, walked];
    assert!(seen.iter().all(|&n| n > 5), "{seen:?}");
}

#[test]
fn giants_do_not_budge() {
    use Resident::*;
    let bosses = [
        Vukodlak,
        Zulo,
        Vozhd,
        Lucretia,
        Cobra,
        Underprince,
        Vaclav,
        StowawayElder,
        Etrius,
        Regent,
        Ardan,
        Virstania,
        Mercurio,
        Allatius,
        ModernOrsi,
        Maqqabah,
    ];
    let walls = [WarBeast, Gargoyle].map(Kind::Resident);
    let giants = [Kind::Ahzra, Kind::Captain, Kind::WarGhoul];
    let all = bosses.into_iter().map(Kind::Resident).chain(walls);
    for kind in all.chain(giants) {
        let (mut g, h) = giant_blooded(&[kind]);
        g.map.doors.push(wall(100.));
        let _watch = lands();
        let said = kick(&mut g, &h);
        assert_eq!(said, "It does not budge. No damage.", "{kind:?}");
        assert_eq!(g.units[2].at, [40., 0., 0.]);
        assert_eq!(g.units[2].condition.denied, 0);
    }
    // The two knights have a name as well, but they are men.
    let knights = [RedKnight, BlackKnight].map(Kind::Resident);
    for kind in knights.into_iter().chain([Kind::Szlachta, Kind::Rat]) {
        let (mut g, h) = giant_blooded(&[kind]);
        g.map.doors.push(wall(100.));
        let _watch = lands();
        assert_eq!(kick(&mut g, &h), AT_THE_WALL, "{kind:?}");
    }
}

#[test]
fn nobody_is_driven_out_of_a_hold() {
    // Christof holds it, Wilhem holds it, it holds Wilhem.
    let holds: [Change; 3] = [
        |g| g.rules.grip = hold(2, false, HERO),
        |g| g.rules_mut(1).grip = hold(2, false, 1),
        |g| g.rules_mut(1).grip = hold(2, false, 2),
    ];
    for (n, set) in holds.into_iter().enumerate() {
        let (mut g, h) = giant_blooded(&[SWORD]);
        g.map.doors.push(wall(100.));
        set(&mut g);
        let _watch = lands();
        let said = kick(&mut g, &h);
        assert_eq!(said, "Nobody budges in a hold. No damage.", "{n}");
        assert_eq!(g.units[2].at, [40., 0., 0.]);
        assert_eq!(g.units[2].condition.denied, 0);
    }
    // One hand on somebody else changes nothing.
    let (mut g, h) = giant_blooded(&[SWORD, SWORD]);
    g.map.doors.push(wall(100.));
    put(&mut g, 3, [0., -40., 0.]);
    g.rules.grip = hold(3, false, HERO);
    let _watch = lands();
    assert_eq!(kick(&mut g, &h), AT_THE_WALL);
    assert_eq!(g.rules.grip, hold(3, false, HERO));
}

#[test]
fn a_foe_that_lies_is_driven_back_like_any_other() {
    for prone in [false, true] {
        let (mut g, h) = giant_blooded(&[SWORD]);
        g.map.doors.push(wall(100.));
        let u = &mut g.units[2];
        (u.condition.prone, u.condition.floored) = (prone, 2);
        // The fall has cost it this round.
        u.acted = true;
        let _watch = lands();
        assert_eq!(kick(&mut g, &h), AT_THE_WALL);
        let c = &g.units[2].condition;
        assert_eq!((c.denied, c.dazed), (3, 3));
    }
}

#[test]
fn it_never_costs_a_foe_two_turns_running() {
    let hit = |kind, round, (acted, denied, dazed)| {
        let (mut g, h) = giant_blooded(&[kind]);
        g.map.doors.push(wall(100.));
        g.round = round;
        let u = &mut g.units[2];
        (u.acted, u.condition.denied, u.condition.dazed) = (acted, denied, dazed);
        let _watch = lands();
        let said = kick(&mut g, &h);
        (said, g.units[2].condition.denied)
    };
    let knight = Kind::Resident(Resident::RedKnight);
    let cases = [
        (SWORD, 2, (false, 0, 0), AT_THE_WALL, 2),
        // Its turn of this round is over, so the next one goes.
        (SWORD, 2, (true, 0, 0), AT_THE_WALL, 3),
        // A relic took one in the last round, in this one, or long ago.
        (SWORD, 2, (false, 1, 0), FOR_NOTHING, 1),
        (SWORD, 2, (true, 2, 0), FOR_NOTHING, 2),
        (SWORD, 5, (false, 1, 0), AT_THE_WALL, 5),
        // The next one is gone already.
        (SWORD, 2, (true, 0, 3), FOR_NOTHING, 0),
        // Somebody with a name loses one in the whole fight.
        (knight, 5, (false, 0, 0), AT_THE_WALL, 5),
        (knight, 5, (false, 1, 0), FOR_NOTHING, 1),
    ];
    for (n, (kind, round, was, words, lost)) in cases.into_iter().enumerate() {
        assert_eq!(hit(kind, round, was), (words.into(), lost), "case {n}");
    }
}

#[test]
fn a_foe_loses_one_turn_to_it_in_a_fight() {
    let (mut g, h) = giant_blooded(&[SWORD, SWORD]);
    g.map.doors.push(wall(100.));
    let _watch = lands();
    // The second foe gets the last two Kicks.
    let mut said = Vec::new();
    for foe in [2, 2, 2, 2, 3, 3] {
        turn_of(&mut g, &h, Person::Christof);
        put(&mut g, 0, [0.; 3]);
        put(&mut g, 1, [-200., 250., 0.]);
        put(&mut g, 5 - foe, [0., -250., 0.]);
        put(&mut g, foe, [40., 0., 0.]);
        g.target = Some(foe);
        said.push(kick(&mut g, &h));
        g.end_turn();
    }
    let again = FOR_NOTHING;
    assert_eq!(said, [AT_THE_WALL, again, again, again, AT_THE_WALL, again]);
    // The next fight is a new one.
    g.relics_over();
    turn_of(&mut g, &h, Person::Christof);
    put(&mut g, 0, [0.; 3]);
    put(&mut g, 2, [40., 0., 0.]);
    put(&mut g, 3, [0., -250., 0.]);
    g.target = Some(2);
    assert_eq!(kick(&mut g, &h), AT_THE_WALL);
}

#[test]
fn in_a_series_only_a_kick_that_opens_it_knows_the_way() {
    let blow = Step::Attack(Attack::Kick, None);
    let guard = Step::Guard(Defense::Dodge(0));
    let plan = |a, b| Plan::Series(Series([Some(a), Some(b), None, None]));
    let (mut g, h) = giant_blooded(&[Kind::Rat]);
    g.map.doors.push(wall(100.));
    g.scout_flights(&h);
    let said = |g: &Gate, p| g.relic_words(p, Some(2)).concat();
    let first = format!("Kick   /   {AT_THE_WALL}");
    assert_eq!(said(&g, plan(blow, guard)), first);
    // Everybody else has his turn before the other one.
    let last = format!("Kick   /   {GENERAL}");
    assert_eq!(said(&g, plan(guard, blow)), last);
    let _watch = lands();
    g.units[2].acted = true;
    g.declare(&h, plan(guard, blow));
    assert!(to_the_strike(&mut g, &h), "{}", g.note);
    assert_eq!(kick(&mut g, &h), AT_THE_WALL);
    assert_eq!(g.units[2].condition.denied, 3);
}

#[test]
fn a_companion_a_mortal_and_an_empty_vampire_drive_it_as_far() {
    for wearer in [0, 1] {
        for blood in [None, Some(0), Some(9)] {
            let (mut g, h) = facing(&[SWORD]);
            bled(&mut g, wearer, blood);
            g.map.doors.push(wall(100.));
            hand_over(&mut g, &h, wearer, &[GiantsBlood]);
            assert_eq!(g.hero().f.vampire, blood.is_some());
            let _watch = lands();
            assert_eq!(kick(&mut g, &h), AT_THE_WALL);
            let name = ["Christof", "Wilhem"][wearer];
            assert!(logged(
                &g,
                &format!("{name} / Giant's Blood > Driven back 1 m")
            ));
            assert_eq!(g.units[2].condition.denied, 2);
        }
    }
}

#[test]
fn off_or_on_the_kick_does_no_damage_until_the_fight_ends() {
    const PRICE: &str = "The Kick does no damage until this fight ends.";
    let (mut g, h) = giant_blooded(&[SWORD]);
    let listed = |g: &Gate| g.plan_blurb(KICK).unwrap();
    assert_eq!(listed(&g), "Drives back, no damage");
    g.owe(HERO);
    g.act(&h, Action::Item(GiantsBlood));
    g.units[HERO].acted = false;
    g.scout_flights(&h);
    assert!(!g.relic(HERO, GiantsBlood) && g.burdened(HERO, GiantsBlood));
    assert!(told(&g, KICK).contains(PRICE) && !told(&g, KICK).contains("Drives"));
    assert_eq!(listed(&g), "No damage in this fight");
    let f = g.units[2].f;
    let _watch = lands();
    g.history.clear();
    g.attack(&h, Attack::Kick);
    settle(&mut g, &h);
    let u = &g.units[2];
    assert!(logged(&g, "Kick   6d10") && line(&g, GiantsBlood).is_none());
    assert_eq!(
        (u.f.wounds, u.f.bashing, u.at),
        (f.wounds, f.bashing, [40., 0., 0.])
    );
    // In the next fight it is a Kick like any other.
    g.relics_over();
    assert!(!told(&g, KICK).contains("damage until") && listed(&g) != "No damage in this fight");
}

#[test]
fn a_foe_kicks_and_sweeps_as_ever() {
    let (mut g, h) = fight(&[SWORD]);
    for item in [Femur, Wraps, GiantsBlood] {
        wear(&mut g, &h, 0, item);
    }
    let at = |g: &Gate| g.units.iter().map(|u| u.at).collect::<Vec<_>>();
    let before = at(&g);
    for kind in [Attack::Kick, Attack::Sweep] {
        let s = Strike {
            connected: true,
            ..Default::default()
        };
        let blow = Blow {
            who: 2,
            to: 0,
            kind,
            s,
            follow: false,
            by: None,
            fell: true,
            killed: false,
            meant: None,
            spare: 0,
            away: 1.,
            stays: false,
        };
        Tricks.settled(&mut g, &h, &blow);
    }
    assert!(at(&g) == before && g.rules.queue.is_empty() && g.history.is_empty());
}

#[test]
fn a_save_keeps_the_lost_turn_and_that_it_was_the_only_one() {
    // It loses the turn of this round or the one of the next.
    for acted in [false, true] {
        let (mut g, h) = giant_blooded(&[SWORD]);
        g.map.doors.push(wall(100.));
        g.units[2].acted = acted;
        let watch = lands();
        assert_eq!(kick(&mut g, &h), AT_THE_WALL);
        reloaded(&mut g);
        let c = &g.units[2].condition;
        let lost = 2 + u32::from(acted);
        assert_eq!((c.relics.tricks.shoved, c.denied), (2, lost));
        while g.round <= lost {
            rest(&mut g, &h);
        }
        assert!(!had_turn(&watch));
        turn_of(&mut g, &h, Person::Christof);
        put(&mut g, 0, [0.; 3]);
        put(&mut g, 2, [40., 0., 0.]);
        reloaded(&mut g);
        assert_eq!(kick(&mut g, &h), FOR_NOTHING);
    }
}

#[test]
fn in_a_tie_it_flies_when_all_wounds_fall() {
    let (mut g, h) = giant_blooded(&[SWORD]);
    g.map.doors.push(wall(100.));
    for u in &mut g.units {
        (u.score, u.rating) = (10, 5);
    }
    let watch = lands();
    g.scout_flights(&h);
    assert_eq!(way(&g), GENERAL);
    // Wilhem and the foe act at the same moment, so nothing has happened yet.
    assert_eq!(attempt(&mut g, &h), None);
    assert!(g.pending_wounds() && g.hero().person == Some(Person::Wilhem));
    reloaded(&mut g);
    rest(&mut g, &h);
    let said = line(&g, GiantsBlood).expect("it never flew");
    assert!(said.starts_with("Driven back"), "{said}");
    assert!(struck(&watch), "it struck at the same moment");
    let robbed = logged(&g, "and loses its next turn.");
    assert_eq!(g.units[2].condition.denied, if robbed { 3 } else { 0 });
    // It has gone after somebody since, so anything can be behind it.
    let stopped = said.contains("no further") || said.contains(" into ");
    assert_eq!(stopped, robbed, "{said}");
}

#[test]
fn a_hold_of_the_same_moment_comes_first() {
    let (mut g, h) = giant_blooded(&[SWORD]);
    for i in [0, 1] {
        (g.units[i].score, g.units[i].rating) = (20, 5);
    }
    put(&mut g, 1, [40., 40., 0.]);
    let _watch = lands();
    assert_eq!(attempt(&mut g, &h), None);
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    g.attack(&h, Attack::Hold);
    settle(&mut g, &h);
    assert_eq!(
        line(&g, GiantsBlood).as_deref(),
        Some("Nobody budges in a hold")
    );
    assert_eq!(g.units[2].at, [40., 0., 0.]);
}

#[test]
fn the_marked_ground_of_a_boss_does_not_stop_it() {
    use Resident::*;
    let mut marks = 0;
    for boss in [
        Vukodlak, Zulo, Vozhd, Cobra, Etrius, Regent, Ardan, Virstania,
    ] {
        for round in [2, 3] {
            let (mut g, h) = giant_blooded(&[SWORD, Kind::Resident(boss)]);
            put(&mut g, 3, [200., 200., 0.]);
            g.round = round;
            g.portend();
            let Some(mark) = g.units[3].condition.boss.portent else {
                continue;
            };
            marks += 1;
            let _watch = lands();
            assert_eq!(kick(&mut g, &h), FREE, "{boss:?}");
            assert_eq!(g.units[3].condition.boss.portent, Some(mark));
            // It is a danger for the party alone.
            let hurt = |g: &Gate| (g.units[2].f.wounds, g.units[2].f.bashing);
            let before = hurt(&g);
            g.boss_turn(&h, 3);
            assert_eq!(hurt(&g), before);
        }
    }
    assert!(marks > 3, "{marks}");
}

#[test]
fn a_body_that_nobody_sees_is_not_given_away() {
    let (mut g, h) = giant_blooded(&[SWORD, SWORD]);
    put(&mut g, 3, [150., 0., 0.]);
    g.units[3].condition.powers.veil = true;
    let _watch = lands();
    assert_eq!(kick(&mut g, &h), GENERAL);
    let said = line(&g, GiantsBlood);
    assert_eq!(
        said.as_deref(),
        Some("Driven back 1 m into something unseen")
    );
    let robbed = "Bone guard is driven into something unseen and loses its next turn.";
    assert!(logged(&g, robbed));
}

#[test]
fn an_ambush_drives_it_back_before_its_first_turn() {
    let mut seen = [0; 3];
    for seed in 1..=512 {
        if seen.iter().all(|&n| n > 0) {
            break;
        }
        let (mut g, h) = giant_blooded(&[SWORD]);
        g.map.doors.push(wall(100.));
        unaware(&mut g, seed);
        g.scout_flights(&h);
        assert_eq!(way(&g), GENERAL);
        let _watch = lands();
        g.open_attack(&h, 2, Attack::Kick);
        // A foe that may defend itself has spent its first turn on that.
        let lost = 1 + u32::from(g.units[2].acted);
        let how = match g.rules.surprise {
            Some((_, true)) => 0,
            Some(_) => 1,
            None => 2,
        };
        // Without surprise the foe can come first.
        if g.rules.opening.is_some() {
            continue;
        }
        seen[how] += 1;
        settle(&mut g, &h);
        let said = line(&g, GiantsBlood);
        assert_eq!(said.as_deref(), Some("Driven back 1 m and no further"));
        let c = &g.units[2].condition;
        assert_eq!((c.denied, c.relics.tricks.shoved), (lost, 1));
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

#[test]
fn without_it_a_kick_is_what_it_was() {
    let (mut g, h) = facing(&[SWORD]);
    let before = told(&g, KICK);
    for word in ["Drives", "budge", "o damage", "keep"] {
        assert!(!before.contains(word), "{before}");
    }
    // What a companion wears is nothing to him.
    for item in [GiantsBlood, Wraps] {
        wear(&mut g, &h, 1, item);
    }
    g.scout_flights(&h);
    let known = &g.hud.views.flights;
    assert!(known.field.is_none() && known.of.is_empty());
    assert_eq!(told(&g, KICK), before);
}

#[test]
fn it_only_promises_what_it_knows() {
    let (mut g, h) = giant_blooded(&[SWORD, SWORD]);
    g.scout_flights(&h);
    assert_eq!(way(&g), FREE);
    // Somebody has moved since.
    put(&mut g, 3, [150., 0., 0.]);
    assert_eq!(way(&g), GENERAL);
    g.scout_flights(&h);
    let into = "Drives it back 1 m into Bone guard 2. It loses its next turn. No damage.";
    assert_eq!(way(&g), into);
    // Too far away for this turn.
    put(&mut g, 2, [280., 280., 0.]);
    g.remaining = 0.;
    g.scout_flights(&h);
    assert_eq!(way(&g), GENERAL);
    g.units[2].condition.relics.tricks.shoved = 1;
    assert_eq!(way(&g), "Drives it back up to 3 m. No damage.");
    g.target = None;
    assert_eq!(way(&g), "Drives the foe back up to 3 m. No damage.");
}
