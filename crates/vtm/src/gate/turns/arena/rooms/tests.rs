use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

mod prague_hunts;

/// Replay a particular row from fights.csv and keep the order of the rolls.
#[test]
#[ignore = "VTM_ROOMS, VTM_DATA and VTM_AI_SEED select an encounter and a row"]
fn trace_a_fight() {
    let rows = std::env::var("VTM_AI_SEED").unwrap();
    assert!(!std::env::var("VTM_ROOMS").unwrap().is_empty());
    each(|e| {
        let mut stage = Stage::open(e);
        stage.level = level(std::env::var("VTM_AI_LEVEL").ok().as_deref());
        for row in rows.split(',') {
            let (skill, n) = row.split_once('-').unwrap();
            let skill = match skill {
                "new" => Skill::New,
                "average" => Skill::Average,
                "expert" => Skill::Expert,
                _ => panic!("skill {skill}"),
            };
            let mut first = true;
            let mut log = Vec::new();
            let mut out = String::new();
            observed(&mut stage, skill, n.parse().unwrap(), None, |g| {
                use std::fmt::Write;
                if first {
                    for &i in &g.order {
                        let u = &g.units[i];
                        writeln!(
                            out,
                            "{} {} {:?} range {:.1}m facing {:?} cover {} score {} pressure {}",
                            u.key,
                            u.name(),
                            u.at,
                            distance(u.at, g.hero().at) / METRE,
                            u.condition.facing,
                            u.condition.cover,
                            u.score,
                            i >= g.team() && g.under_pressure(i)
                        )
                        .unwrap();
                    }
                    first = false;
                }
                if g.history != log {
                    let new = (0..=g.history.len())
                        .find(|&n| log.starts_with(&g.history[n..]))
                        .unwrap();
                    for line in g.history[..new].iter().rev() {
                        writeln!(out, "{} {} {:?}: {}", g.round, g.turn, g.phase, line).unwrap();
                    }
                    log.clone_from(&g.history);
                }
            });
            println!("--- {} {row}\n{out}", e.id);
        }
    });
}

#[test]
#[ignore = "Checks the original rooms with VTM_DATA"]
fn saving_a_warning_keeps_the_same_ally_or_ward() {
    each(|e| {
        if !matches!(
            e.id,
            "ardan" | "regent" | "lasombra" | "vysehrad" | "vozhd-temple" | "virstania"
        ) {
            return;
        }
        let name = format!("gate-call-{}-{}.json", std::process::id(), e.id);
        let file = std::env::temp_dir().join(name);
        let mut stage = Stage::open(e);
        stage.level = Level::Ruthless;
        let warnings = |g: &Gate| {
            let calls = g
                .units
                .iter()
                .filter_map(|u| Some((u.key, g.units[u.condition.calling?].key)))
                .collect::<Vec<_>>();
            let wards = g
                .omens()
                .filter(|(_, p)| p.omen == boss::Omen::Sentinel)
                .map(|(i, p)| (g.units[i].key, p.at, p.to))
                .collect::<Vec<_>>();
            (calls, wards)
        };
        let mut saved = None;
        for n in 0..=6 {
            watch(&mut stage, n, &mut |g| {
                if saved.is_none() && g.can_save_turn() {
                    let found = warnings(g);
                    if !found.0.is_empty() || !found.1.is_empty() {
                        g.write_turn(&file).unwrap();
                        saved = Some(found);
                    }
                }
            });
            if saved.is_some() {
                break;
            }
        }
        let expected = saved.unwrap_or_else(|| panic!("{} had no warning on a hero turn", e.id));
        // Keep the playable turn for a HUD or manual counterplay check.
        // Use the same opt-in directory as a_loaded_turn_is_the_saved_one.
        if let Some(keep) = place("VTM_AI_KEEP") {
            std::fs::create_dir_all(&keep).unwrap();
            std::fs::copy(&file, keep.join(format!("{}-warning.json", e.id))).unwrap();
        }
        let (c, turn) = resume::read_slot(&file).unwrap();
        let (mut g, h) = stage.load_turn(c, turn, seed(77));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(warnings(&g), expected, "{}", e.id);
        if e.id == "virstania" {
            let i = g.units.iter().position(|u| u.key == 162).unwrap();
            let j = g.units[i].condition.calling.unwrap();
            let at = g.units[j].at;
            assert_eq!(g.units[j].kind, Kind::Resident(Resident::Gargoyle));
            let key = g.units[j].key;
            let n = g.units.len();
            let before = g.units[i].blood;
            g.round = 2;
            g.answer_call(&h, i);
            assert_ne!(g.units[j].at, at);
            assert!(g.units[j].engaged);
            assert_eq!(g.units[i].blood, before - 2);
            // The new position must survive a second load with the very
            // same actor and a single place in initiative.
            let arrived = g.units[j].at;
            g.write_turn(&file).unwrap();
            let (c, turn) = resume::read_slot(&file).unwrap();
            let (again, _) = stage.load_turn(c, turn, seed(79));
            std::fs::remove_file(&file).unwrap();
            let j = again.units.iter().position(|u| u.key == key).unwrap();
            assert_eq!(again.units.len(), n);
            assert_eq!(again.units[j].at, arrived);
            assert_eq!(again.order.iter().filter(|&&k| k == j).count(), 1);
        }
        for (key, _, _) in expected.1 {
            let i = g.units.iter().position(|u| u.key == key).unwrap();
            let before = g.units[i].blood;
            g.boss_turn(&h, i);
            assert_eq!(
                g.units[i].blood,
                before - 1,
                "{} could not reach its marked ground",
                e.id
            );
        }
    });
}

#[test]
#[ignore = "Checks the original rooms with VTM_DATA"]
fn guards_in_earshot() {
    each(|e| {
        if !matches!(
            e.id,
            "teutonic" | "lasombra" | "crossbow" | "vysehrad" | "vozhd-temple" | "virstania"
        ) {
            return;
        }
        let mut stage = Stage::open(e);
        stage.level = Level::Ruthless;
        let (g, _) = stage.begin(seed(1));
        let mut calls = g.units.iter().filter_map(|u| {
            let guard = &g.units[u.condition.calling?];
            assert!(u.engaged && !guard.engaged);
            if u.kind == Kind::Resident(Resident::Vozhd) {
                assert_eq!(guard.kind, Kind::Resident(Resident::Hellhound));
            } else {
                assert_eq!(u.faction(), guard.faction());
            }
            Some((u.key, guard.key))
        });
        let expected = match e.id {
            "lasombra" => Some((99, 77)),
            "vysehrad" => Some((231, 185)),
            "vozhd-temple" => Some((82, 107)),
            "virstania" => Some((162, 166)),
            _ => None,
        };
        assert_eq!(calls.next(), expected, "{}", e.id);
        assert_eq!(calls.next(), None);
        if expected.is_some() {
            stage.level = Level::Standard;
            let (g, _) = stage.begin(seed(1));
            assert!(g.units.iter().all(|u| u.condition.calling.is_none()));
        }
    });
}

/// Every listed fight, or only those named in `VTM_ROOMS`, on three threads.
fn each(f: impl Fn(&'static Encounter) + Sync) {
    let only = std::env::var("VTM_ROOMS").unwrap_or_default();
    let list: Vec<_> = ENCOUNTERS
        .iter()
        .filter(|e| only.is_empty() || only.split(',').any(|id| id == e.id))
        .collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                while let Some(&e) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    f(e);
                }
            });
        }
    });
}
fn clock<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let v = f();
    (v, t.elapsed())
}

#[test]
fn every_chapter_has_an_ordinary_group() {
    // Later fights stand at the end of the list, so count each chapter once.
    let mut chapters = Vec::new();
    for e in ENCOUNTERS.iter().filter(|e| !e.boss) {
        if !chapters.contains(&e.chapter) {
            chapters.push(e.chapter);
        }
    }
    assert_eq!(
        chapters,
        [
            Chapter::Convent,
            Chapter::Mines,
            Chapter::Prague,
            Chapter::Vienna,
            Chapter::Castle,
            Chapter::London,
            Chapter::NewYork,
            Chapter::Cathedral
        ],
        "in story order"
    );
}

#[test]
fn encounters_are_told_apart() {
    for (i, e) in ENCOUNTERS.iter().enumerate() {
        assert!(!e.foes.is_empty(), "{}", e.id);
        for other in &ENCOUNTERS[..i] {
            assert_ne!(e.id, other.id);
            assert!(
                e.room != other.room
                    || e.floor != other.floor
                    || e.foes.iter().all(|k| !other.foes.contains(k)),
                "{} and {} share a group",
                e.id,
                other.id
            );
        }
    }
}

/// The party builder and the room's own setup agree with the story.
#[test]
fn every_arrival_could_be_a_save() {
    for e in ENCOUNTERS {
        let c = arrival(e);
        assert!(c.journey.room == e.room && c.floor == e.floor, "{}", e.id);
        let save = serde_json::to_vec(&c).unwrap();
        assert!(Campaign::decode(&save).is_ok(), "{}", e.id);
    }
}

#[test]
fn a_seed_always_picks_the_same_way_in() {
    let mut seen = [0; 9];
    for n in 0..900 {
        let mut a = Whim(seed(n));
        let mut b = Whim(seed(n));
        let k = a.below(9);
        assert_eq!((k, a.below(5)), (b.below(9), b.below(5)));
        seen[k] += 1;
    }
    assert!(seen.iter().all(|n| (60..140).contains(n)), "{seen:?}");
}

/// Everybody stands on the floor, apart from each other, and can be reached.
fn sound(e: &Encounter, g: &Gate, h: &Handle) {
    assert_ne!(g.phase, Phase::Explore, "{}", e.id);
    assert_ne!(g.phase, Phase::Defeat, "{}", e.id);
    let (team, foes) = g.units.split_at(g.team());
    let foes: Vec<_> = foes.iter().filter(|u| u.engaged).collect();
    let mut keys: Vec<_> = foes.iter().map(|u| u.key).collect();
    let mut listed = e.foes.to_vec();
    keys.sort();
    listed.sort();
    assert_eq!(keys, listed, "{}", e.id);
    for u in &foes {
        assert!(u.alive() && !u.kind.neutral(), "{} {}", e.id, u.key);
    }
    // Whoever cannot be charmed, and the great ones who can. Regents also lead
    // ordinary groups.
    use chronicle::Resident::*;
    let great = |u: &Unit| {
        u.unyielding() || matches!(u.kind, Kind::Resident(Vozhd | Cobra | Maqqabah | Harpoon))
    };
    let boss = foes
        .iter()
        .any(|u| great(u) && (e.boss || u.kind != Kind::Resident(Regent)));
    assert_eq!(e.boss, boss, "{}", e.id);
    for (i, u) in team.iter().enumerate() {
        // The way over a step cuts its corner by a few units of height.
        let on = g.map.locate(u.at).1;
        assert!(
            (on[0] - u.at[0]).hypot(on[1] - u.at[1]) < 1. && (on[2] - u.at[2]).abs() < 12.,
            "{} {:?} {on:?}",
            e.id,
            u.at
        );
        for v in &team[..i] {
            assert!(distance(u.at, v.at) > 20., "{} {:?} {:?}", e.id, u.at, v.at);
        }
        // Walls stand between faces, so a friend must be in plain sight or
        // around a corner that can be walked.
        let tree = g.map.tree(u.at);
        let mate = &team[(i + 1) % team.len()];
        assert!(
            g.map.sight(h, u.at, mate.at) || g.map.route(&tree, u.at, mate.at).is_some(),
            "{} {:?} {:?}",
            e.id,
            u.at,
            mate.at
        );
    }
    for u in &foes {
        assert!(
            team.iter()
                .any(|a| g.map.route(&g.map.tree(a.at), a.at, u.at).is_some()),
            "{} no way to {}",
            e.id,
            u.key
        );
    }
}

#[test]
#[ignore = "uses the local game archives"]
fn every_group_is_met_on_foot() {
    each(|e| {
        let (mut stage, open) = clock(|| Stage::open(e));
        let mut spots = Vec::new();
        let mut firsts = Vec::new();
        let mut reset = Duration::ZERO;
        for n in 0..6 {
            let ((g, h), t) = clock(|| stage.begin(seed(n)));
            reset += t;
            sound(e, &g, &h);
            let lead = g.units[..g.team()]
                .iter()
                .find(|u| u.person == Some(Person::Christof))
                .unwrap()
                .at;
            if !spots.contains(&lead) {
                spots.push(lead);
            }
            let near = g.units[g.team()..]
                .iter()
                .filter(|u| u.engaged)
                .map(|u| distance(u.at, lead) as i32)
                .min();
            firsts.push((near.unwrap(), g.phase));
        }
        println!(
            "{:<16} open {open:.0?}, reset {:.0?}, {} starts, {} spots, {firsts:?}",
            e.id,
            reset / 6,
            stage.starts.len(),
            spots.len()
        );
        assert!(spots.len() > 1, "{} always starts on {spots:?}", e.id);
    });
}

/// The fight as one line for each step.
fn play(stage: &mut Stage, n: u32) -> (End, Vec<String>) {
    watch(stage, n, &mut |_| ())
}
fn watch(stage: &mut Stage, n: u32, look: &mut dyn FnMut(&Gate)) -> (End, Vec<String>) {
    go_on(stage.begin(seed(n)), n, look)
}
/// Play a fight from where it stands.
fn go_on((mut g, h): (Gate, Handle), n: u32, look: &mut dyn FnMut(&Gate)) -> (End, Vec<String>) {
    let fights = g.campaign.level().fights;
    let mut habits = player::Habits::new(seed(n), Skill::Average);
    let mut seen = Vec::new();
    for _ in 0..STEPS {
        redraw(&mut g, &h);
        let units: Vec<_> = g
            .units
            .iter()
            .map(|u| (u.key, u.at, u.f.wounds, u.blood, u.engaged))
            .collect();
        seen.push(format!("{:?} {} {} {units:?}", g.phase, g.round, g.rng));
        look(&g);
        if let Some(end) = over(&g, fights) {
            return (end, seen);
        }
        match g.phase {
            Phase::Player | Phase::React if g.walk.is_none() => {
                player::decide(&mut g, &h, &mut habits)
            }
            _ => g.advance(&h, 10_000),
        }
    }
    (End::Unfinished, seen)
}

#[test]
#[ignore = "uses the local game archives"]
fn a_used_stage_repeats_the_fight() {
    each(|e| {
        let mut used = Stage::open(e);
        let first = play(&mut used, 1).1;
        let other = play(&mut used, 2).1;
        let again = play(&mut used, 1).1;
        let fresh = play(&mut Stage::open(e), 1).1;
        assert_ne!(first, other, "{}", e.id);
        for (name, seen) in [("again", again), ("fresh", fresh)] {
            let i = (0..first.len().max(seen.len())).find(|&i| first.get(i) != seen.get(i));
            if let Some(i) = i {
                let (a, b) = (first.get(i), seen.get(i));
                panic!("{} {name}, step {i}:\n{a:?}\n{b:?}", e.id);
            }
        }
        println!("{:<16} {} and {} steps", e.id, first.len(), other.len());
    });
}

#[test]
#[ignore = "uses the local game archives"]
fn every_fight_ends() {
    each(|e| {
        let mut stage = Stage::open(e);
        for n in 0..4 {
            let ((end, seen), t) = clock(|| play(&mut stage, n));
            let last = seen.last().unwrap();
            println!("{:<16} {n} {end:?} {} steps, {t:.0?}", e.id, seen.len());
            assert_ne!(end, End::Unfinished, "{} {n}: {last}", e.id);
        }
    });
}

/// Without the level's own sight lines every wall is glass.
#[test]
#[ignore = "uses the local game archives"]
fn walls_stop_the_eye() {
    each(|e| {
        let (g, h) = Stage::open(e).begin(seed(0));
        let mut whim = Whim(1);
        let (mut near, mut hidden) = (0, 0);
        let at = g.hero().at;
        for _ in 0..400 {
            let mut side = || whim.below(2 * 20 * METRE as usize) as f32 - 20. * METRE;
            let p = g.map.locate([at[0] + side(), at[1] + side(), at[2]]).1;
            if distance(at, p) > METRE {
                near += 1;
                hidden += u32::from(!g.map.sight(&h, at, p));
            }
        }
        println!("{:<16} {hidden} of {near} spots are out of sight", e.id);
        assert!(hidden * 10 > near, "{} is all glass", e.id);
    });
}

/// Whenever the player may save, the file holds the same turn.
#[test]
#[ignore = "uses the local game archives"]
fn every_decision_can_be_saved() {
    let refused = std::sync::Mutex::new(Vec::new());
    each(|e| {
        let name = format!("gate-turn-{}-{}.json", std::process::id(), e.id);
        let file = std::env::temp_dir().join(name);
        let mut stage = Stage::open(e);
        let (mut saves, mut lost) = (0, 0);
        for n in 0..6 {
            watch(&mut stage, n, &mut |g| {
                if !g.can_save_turn() {
                    return;
                }
                saves += 1;
                let turn = |path: &std::path::Path| resume::read_slot(path).map(|s| s.1.is_some());
                let result = g.write_turn(&file).and_then(|()| turn(&file));
                if result != Ok(true) {
                    lost += 1;
                    if lost == 1 {
                        let foes: Vec<_> = g.units[g.team()..]
                            .iter()
                            .map(|u| (u.key, u.kind, u.role, u.f.wounds, u.f.health()))
                            .collect();
                        let what = format!("{} {n}, round {}: {result:?} {foes:?}", e.id, g.round);
                        refused.lock().unwrap().push(what);
                    }
                }
            });
        }
        std::fs::remove_file(&file).unwrap();
        println!("{:<16} {saves} saves, {lost} refused", e.id);
    });
    let refused = refused.into_inner().unwrap();
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// A saved turn comes back whole, with the dice and the enemies' own stream.
#[test]
#[ignore = "uses the local game archives"]
fn a_loaded_turn_is_the_saved_one() {
    let broken = std::sync::Mutex::new(Vec::new());
    each(|e| {
        let name = format!("gate-again-{}-{}.json", std::process::id(), e.id);
        let file = std::env::temp_dir().join(name);
        let mut stage = Stage::open(e);
        let (mut asked, mut saved) = (0, Vec::new());
        watch(&mut stage, 0, &mut |g| {
            // Loading hands the scene keys out anew, in the order of the
            // heroes, so only turns in that order can be compared.
            if !g.units[..g.team()].is_sorted_by_key(|u| u.key) || !g.can_save_turn() {
                return;
            }
            if asked % 3 == 0 && saved.len() < 4 {
                g.write_turn(&file).unwrap();
                saved.push((std::fs::read(&file).unwrap(), g.rng, g.wits));
            }
            asked += 1;
        });
        assert!(!saved.is_empty(), "{}", e.id);
        if let Some(keep) = place("VTM_AI_KEEP") {
            std::fs::create_dir_all(&keep).unwrap();
            for (n, (turn, ..)) in saved.iter().enumerate() {
                std::fs::write(keep.join(format!("{}-{n}.json", e.id)), turn).unwrap();
            }
        }
        for (turn, dice, wits) in &saved {
            std::fs::write(&file, turn).unwrap();
            let (c, turn) = resume::read_slot(&file).unwrap();
            // Another seed, so that nothing is right by chance.
            let (g, _h) = stage.load_turn(c, turn, seed(77));
            assert_eq!((g.rng, g.wits), (*dice, *wits), "{}", e.id);
            if let Err(why) = g.verify_quick_restore(&file) {
                broken.lock().unwrap().push(format!("{}: {why}", e.id));
            }
        }
        std::fs::remove_file(&file).unwrap();
        println!("{:<16} {} turns loaded", e.id, saved.len());
    });
    let broken = broken.into_inner().unwrap();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Turns saved by an older build load whole, and their fights reach an end.
/// Let `a_loaded_turn_is_the_saved_one` of that build fill `VTM_AI_KEEP`, then
/// name the folder in `VTM_AI_TURNS`.
#[test]
#[ignore = "uses the local game archives and turns saved by an older build"]
fn turns_of_an_older_build_play_on() {
    let dir = place("VTM_AI_TURNS").expect("VTM_AI_TURNS names the folder");
    let (loaded, broken) = (AtomicUsize::new(0), std::sync::Mutex::new(Vec::new()));
    each(|e| {
        let mut stage = Stage::open(e);
        for n in 0..4 {
            let file = dir.join(format!("{}-{n}.json", e.id));
            if !file.exists() {
                continue;
            }
            let (c, turn) = resume::read_slot(&file).unwrap();
            assert!(turn.is_some(), "{} {n} lost its turn", e.id);
            let (g, h) = stage.load_turn(c, turn, seed(77));
            if let Err(why) = g.verify_quick_restore(&file) {
                broken.lock().unwrap().push(format!("{} {n}: {why}", e.id));
            }
            loaded.fetch_add(1, Ordering::Relaxed);
            // Saved on the step that won the fight.
            if g.phase == Phase::Explore {
                continue;
            }
            let from = g.round;
            let (end, seen) = go_on((g, h), n, &mut |_| ());
            if matches!(end, End::Unfinished) {
                broken.lock().unwrap().push(format!("{} {n}: no end", e.id));
            }
            println!(
                "{:<16} {n} from round {from}: {end:?} after {} steps",
                e.id,
                seen.len()
            );
        }
    });
    let broken = broken.into_inner().unwrap();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
    assert!(loaded.into_inner() > 0, "no turns in {}", dir.display());
}

/// No reward, quest or door hangs on whether a group was killed or let go.
#[test]
#[ignore = "uses the local game archives"]
fn mercy_changes_nothing_in_the_story() {
    let wrong = std::sync::Mutex::new(Vec::new());
    each(|e| {
        let mut stage = Stage::open(e);
        let mut end = |way: Option<nerve::Way>| {
            let (mut g, h) = stage.begin(seed(1));
            while let Some(foe) = (g.team()..g.units.len()).find(|&i| {
                let u = &g.units[i];
                u.engaged && u.alive()
            }) {
                g.rules.grip = None;
                if let Some(way) = way {
                    g.leave(&h, foe, way);
                } else {
                    let f = &mut g.units[foe].f;
                    (f.wounds, f.bashing) = (f.health(), 0);
                    g.finish(&h);
                }
            }
            (g.phase, g.campaign)
        };
        let (phase, killed) = end(None);
        assert!(killed.level().left.is_empty(), "{}", e.id);
        for way in [nerve::Way::Run, nerve::Way::Yield] {
            let (then, spared) = end(Some(way));
            let body = |c: &Campaign, k: &usize| c.level().fallen.iter().any(|d| d.key == *k);
            let mut apart = Vec::new();
            if then != phase {
                apart.push(format!("{then:?} and {phase:?}"));
            }
            if !spared.valid() {
                apart.push("not a save".into());
            }
            if e.foes.iter().any(|k| body(&spared, k)) {
                apart.push("a body".into());
            }
            let [a, b] = [&spared, &killed].map(|c| {
                let mut c = c.clone();
                c.level_mut().left.clear();
                c.level_mut().fallen.clear();
                serde_json::to_value(c).unwrap()
            });
            differ("", &a, &b, &mut apart);
            // Nobody can raise what is not there.
            apart.retain(|x| !x.starts_with("/journey/story/mortis/dead"));
            // An innocent death weighs on Humanity.
            if !killed.road.is_empty() {
                apart.retain(|x| {
                    !x.starts_with("/road") && !x.starts_with("/journey/vitae/humanity")
                });
            }
            if !apart.is_empty() {
                let what = format!("{} {way:?} {apart:#?}", e.id);
                wrong.lock().unwrap().push(what);
            }
        }
        println!("{:<16} {phase:?}   {} XP", e.id, killed.xp());
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The tower's story chests leave the list of sites once they are empty. A
/// reload must not take them for ordinary ones and fill them again.
#[test]
#[ignore = "uses the local game archives"]
fn emptied_story_chests_stay_empty() {
    let e = ENCOUNTERS.iter().find(|e| e.id == "tower").unwrap();
    let mut stage = Stage::open(e);
    let start = stage.starts[0].clone();
    let (mut g, h) = stage.load(start, 1);
    let story = |s: &Site| {
        s.container && matches!(s.kind, SiteKind::Prague(prague::Visit::Event(_))) && !s.used
    };
    let mut emptied = Vec::new();
    while let Some(i) = g.sites.iter().position(story) {
        let (key, at, cell) = (g.sites[i].key, g.sites[i].at, g.sites[i].cell);
        assert!(!emptied.contains(&key), "chest {key} is full twice");
        (g.units[HERO].at, g.units[HERO].cell) = (at, cell);
        g.panel = Panel::World;
        g.use_site(&h, i);
        if g.panel == Panel::Loot(i) {
            g.take_loot(&h, None);
        }
        g.panel = Panel::World;
        assert!(g.campaign.level().opened.contains(&key), "chest {key}");
        emptied.push(key);
    }
    assert!(emptied.len() > 3, "{emptied:?}");
    let save = serde_json::to_vec(&g.snapshot()).unwrap();
    drop((g, h));
    let (g, _) = stage.load(Campaign::decode(&save).unwrap(), 2);
    let again: Vec<_> = g
        .sites
        .iter()
        .filter(|s| !s.used && emptied.contains(&s.key))
        .map(|s| (s.key, s.name))
        .collect();
    assert!(again.is_empty(), "full again after a reload: {again:?}");
}

/// Where two saves differ.
fn differ(at: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value::*;
    match (a, b) {
        (Object(x), Object(y)) => {
            let keys: std::collections::BTreeSet<_> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let [m, n] = [x, y].map(|o| o.get(k).unwrap_or(&Null));
                differ(&format!("{at}/{k}"), m, n, out);
            }
        }
        (Array(x), Array(y)) if x.len() == y.len() => {
            for (i, (m, n)) in x.iter().zip(y).enumerate() {
                differ(&format!("{at}/{i}"), m, n, out);
            }
        }
        _ if a != b => out.push(format!("{at}: {a} and {b}")),
        _ => (),
    }
}

/// A foe that gets away while a blow of the same instant still has to land is
/// in the room until it does. A turn saved in between loads and plays on.
#[test]
#[ignore = "uses the local game archives"]
fn a_turn_saved_beside_a_runner_loads_and_ends() {
    let tried = AtomicUsize::new(0);
    each(|e| {
        let name = format!("gate-runner-{}-{}.json", std::process::id(), e.id);
        let file = std::env::temp_dir().join(name);
        let mut stage = Stage::open(e);
        let (mut g, h) = stage.begin(seed(0));
        let foes: Vec<_> = (g.team()..g.units.len())
            .filter(|&i| g.units[i].engaged)
            .collect();
        let [who, other, ..] = foes[..] else { return };
        if g.team() < 2 || e.boss {
            return;
        }
        let key = g.units[who].key;
        // The order is set by hand, so nobody is owed a first strike.
        (g.rules.surprise, g.rules.enemy_ambush) = (None, None);
        for (i, u) in g.units.iter_mut().enumerate() {
            u.acted = i == HERO;
            (u.score, u.rating) = if i < 2 || i == who { (25, 6) } else { (3, 3) };
        }
        let rest = (2..g.units.len()).filter(|&i| i != who && g.units[i].engaged);
        g.order = [HERO, who, 1].into_iter().chain(rest).collect();
        g.rules.effects.push(tactics::Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: other,
            kind: Attack::Strike,
            s: Default::default(),
        });
        g.turn = 1;
        g.leave(&h, who, nerve::Way::Run);
        assert!(g.phase == Phase::Player && g.turn == 2, "{}", e.id);
        for _ in 0..200 {
            if g.can_save_turn() {
                break;
            }
            redraw(&mut g, &h);
            g.advance(&h, 50);
        }
        g.write_turn(&file)
            .unwrap_or_else(|why| panic!("{}: {why}", e.id));
        // A companion is up, so the heroes may get other scene keys.
        let look = |g: &Gate| -> Vec<_> {
            let see = |u: &Unit| (u.person, u.kind, u.at, u.f.wounds, u.engaged);
            g.units.iter().map(see).collect()
        };
        let before = look(&g);
        let (c, turn) = resume::read_slot(&file).unwrap();
        let (g, h) = stage.load_turn(c, turn, seed(77));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(g.history[0], "Saved turn restored.", "{}", e.id);
        assert_eq!(look(&g), before, "{}", e.id);
        let xp = g.campaign.xp();
        let mut told = 0;
        let mut entered = (0, 0);
        let (end, _) = go_on((g, h), 1, &mut |g| {
            let level = g.campaign.level();
            let times = |l: &[usize]| l.iter().filter(|&&k| k == key).count();
            let now = (times(&level.defeated), times(&level.left));
            told += usize::from(now != entered);
            entered = now;
        });
        println!("{:<16} {end:?}, {xp} XP before, entered {entered:?}", e.id);
        assert_ne!(end, End::Unfinished, "{}", e.id);
        assert_eq!((entered, told), ((1, 1), 1), "{}", e.id);
        tried.fetch_add(1, Ordering::Relaxed);
    });
    assert!(tried.into_inner() > 0);
}
