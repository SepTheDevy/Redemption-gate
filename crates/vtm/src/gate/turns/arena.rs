//! The party of the story against real groups in the installed rooms, without a window.
//! It judges enemy decisions, so the player side and the enemy side each use
//! their own random numbers. Combat dice come only from [`Gate::die`].
//! Results and how to use it: `ENEMY-AI.md`.
use super::choice::Choice;
use super::*;
use digest::place;

pub(in crate::gate) mod company;
pub(in crate::gate) use company::{retell, story};
mod aimed;
mod measure;
mod player;
mod proof;
mod report;
mod rooms;

/// Where in the story a fight belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
enum Chapter {
    Convent,
    Mines,
    Prague,
    Vienna,
    Castle,
    London,
    NewYork,
    Cathedral,
}

/// One fight a player really meets.
#[derive(Clone, Copy, Debug)]
struct Encounter {
    id: &'static str,
    chapter: Chapter,
    title: &'static str,
    room: prague::Room,
    /// Silver Mines floor, 1 to 3. Ignored elsewhere.
    floor: u8,
    /// Scene keys of the group that starts the fight.
    foes: &'static [usize],
    boss: bool,
    /// Story progress this room needs before it is staged.
    setup: fn(&mut Campaign),
}

/// How well the simulated person plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
enum Skill {
    /// Attacks what is near and forgets most tools.
    New,
    Average,
    /// Focuses targets, defends, heals and spends blood well.
    Expert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
enum End {
    Won,
    Lost,
    /// Neither side finished within the limits. Never count it as a win.
    Unfinished,
}

/// Enough for the longest boss fight, low enough to expose a stuck loop.
const STEPS: usize = 4000;
const ROUNDS: u32 = 60;

fn seed(n: u32) -> u64 {
    u64::from(n + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// How the fight stands, or nothing while it goes on.
fn over(g: &Gate, fights: u32) -> Option<End> {
    // Winning may open the next fight at once, so watch the counter.
    if g.campaign.level().fights != fights {
        return Some(End::Won);
    }
    // Peace without a counted victory is a broken setup, never a win.
    assert_ne!(g.phase, Phase::Explore, "{:?}", g.campaign.journey.room);
    if g.phase == Phase::Defeat {
        return Some(End::Lost);
    }
    (g.round > ROUNDS).then_some(End::Unfinished)
}

/// Play one fight to its end. Nobody watches, so every pause takes one step.
fn fight(stage: &mut rooms::Stage, skill: Skill, n: u32) -> measure::Fight {
    paced(stage, skill, n, None)
}

/// With `frame`, the milliseconds of one drawn frame, the fight runs at the
/// pace of the real game and through all it does in a frame.
fn paced(stage: &mut rooms::Stage, skill: Skill, n: u32, frame: Option<u32>) -> measure::Fight {
    observed(stage, skill, n, frame, |_| {})
}

fn observed(
    stage: &mut rooms::Stage,
    skill: Skill,
    n: u32,
    frame: Option<u32>,
    mut see: impl FnMut(&Gate),
) -> measure::Fight {
    let (mut g, h) = stage.begin(seed(n));
    let fights = g.campaign.level().fights;
    let mut habits = player::Habits::new(seed(n), skill);
    habits.finds = stage.finds.is_some();
    let mut watch = measure::Watch::new(&g);
    let mut end = End::Unfinished;
    // A drawn frame counts as the hundredth part of a long step.
    let mut left = 100 * STEPS;
    while left > 0 {
        redraw(&mut g, &h);
        see(&g);
        if let Some(e) = over(&g, fights) {
            end = e;
            break;
        }
        // An unseen enemy can be noticed halfway along a walk, which one long
        // step would pass over, and so can a ward be trodden on.
        let lurking = g
            .units
            .iter()
            .any(|u| u.alive() && (u.unseen() || !u.condition.boss.wards.is_empty()));
        let walk = if lurking { 16 } else { 10_000 };
        let small = frame.is_some() || lurking && g.walk.is_some();
        left = left.saturating_sub(if small { 1 } else { 100 });
        match g.phase {
            _ if frame.is_some() && !g.ready() => rooms::frame(&mut g, &h, frame.unwrap()),
            _ if g.walk.is_some() => g.advance(&h, walk),
            Phase::Enemy | Phase::Ally | Phase::Resolve => g.advance(&h, 10_000),
            Phase::Player | Phase::React => player::decide(&mut g, &h, &mut habits),
            Phase::Explore | Phase::Defeat => unreachable!(),
        }
        let choices: Vec<Choice> = g.choices.drain();
        watch.look(&g, &h, choices);
    }
    let mut f = watch.close(&g, stage.encounter(), skill, n, end);
    f.worn = stage.worn;
    for r in &habits.rescues {
        let worn = if f.worn { " worn" } else { "" };
        println!("{} {skill:?} {n}{worn} stuck: {r}", f.encounter);
    }
    f.stuck = habits.rescues.len() as u32;
    f
}

/// The window does this before each frame it draws. Enemies and the player
/// both go by it.
fn redraw(g: &mut Gate, h: &Handle) {
    g.hud.views.visible = g.units.iter().map(|u| g.party_sees(h, u)).collect();
}

/// The level named in `VTM_AI_LEVEL`.
fn level(name: Option<&str>) -> Level {
    name.map_or(Level::Standard, |x| {
        Level::named(x)
            .unwrap_or_else(|| panic!("VTM_AI_LEVEL: {x:?} is not story, standard or ruthless"))
    })
}

/// The gear named in `VTM_AI_FINDS`, one list for each member of the party.
fn finds(text: Option<&str>) -> Option<Vec<Vec<Item>>> {
    let named = |name: &str| {
        let is = |i: &&Item| {
            let code = format!("{i:?}");
            i.slot().is_some()
                && [i.name(), &code]
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(name))
        };
        *Item::ALL
            .iter()
            .find(is)
            .unwrap_or_else(|| panic!("VTM_AI_FINDS: {name:?} is no gear"))
    };
    let set = |s: &str| {
        let names = s.split('+').map(str::trim);
        let names = names.filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("own"));
        names.map(named).collect()
    };
    Some(text?.split(',').map(set).collect())
}

/// Whether `VTM_AI_GEAR` asks for gear by the rules from before edition 1.
fn old_gear(name: Option<&str>) -> bool {
    name.is_some_and(|x| {
        assert!(x == "old", "VTM_AI_GEAR: {x:?} is not old");
        true
    })
}

/// Loading a room costs as much as several fights, so this many stay together.
const BATCH: u32 = 10;

/// Party worn, skill and seed of the fights one visit to a room plays. Hard
/// fights also meet a worn party, once with the average player.
fn plan(e: &Encounter, from: u32, fights: u32) -> Vec<(bool, Skill, u32)> {
    let worn = e.boss || ["vysehrad", "teutonic"].contains(&e.id);
    let rested = measure::SKILLS.map(|k| (false, k));
    let all = rested
        .into_iter()
        .chain(worn.then_some((true, Skill::Average)));
    let seeds = from..fights.min(from + BATCH);
    all.flat_map(|(w, k)| seeds.clone().map(move |n| (w, k, n)))
        .collect()
}

/// `VTM_AI_FIGHTS` fights for each encounter and skill, 4 by default, on the
/// same seeds every time. `VTM_AI_ONLY` takes encounter ids separated by commas,
/// `VTM_AI_OUT` a folder for the report and `VTM_AI_OLD` the folder of an
/// earlier one to compare with. Bosses and two other hard fights are played
/// again with a worn party, which the report counts apart. With `VTM_AI_TORCH`
/// the heroes fight by torchlight. `VTM_AI_LEVEL` is how well the enemies play:
/// story, standard or ruthless. With `VTM_AI_GEAR=old` everything the heroes
/// own keeps the techniques of gear from before edition 1. `VTM_DATA` is the
/// folder with the game files.
///
/// `VTM_AI_FINDS` gives the party old finds and plain weapons, and its players
/// then use their rules. Commas part the members in party order and `+` joins
/// the pieces of one, as in `Bow+Yew,Boar`. The weapon named last is in hand,
/// and nobody gets a gun who cannot shoot. `own` leaves somebody the gear of
/// the story.
#[test]
#[ignore = "uses the local game archives"]
fn baseline() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let var = |name| std::env::var(name).ok();
    // A wrong name or folder stops here, before it costs any time.
    let level = level(var("VTM_AI_LEVEL").as_deref());
    let finds = finds(var("VTM_AI_FINDS").as_deref());
    let old_gear = old_gear(var("VTM_AI_GEAR").as_deref());
    let (out, before) = (place("VTM_AI_OUT"), place("VTM_AI_OLD"));
    let old = before.as_ref().map(|dir| {
        report::load(&dir.join("fights.json")).unwrap_or_else(|e| panic!("VTM_AI_OLD: {e}"))
    });
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir)
            .unwrap_or_else(|e| panic!("VTM_AI_OUT: {}: {e}", dir.display()));
        let same = before.is_some_and(|b| b.canonicalize().ok() == dir.canonicalize().ok());
        assert!(!same, "VTM_AI_OUT would replace the report in VTM_AI_OLD");
    }
    let fights: u32 = var("VTM_AI_FIGHTS").map_or(4, |n| {
        n.parse().expect("VTM_AI_FIGHTS is a number of fights")
    });
    let only = var("VTM_AI_ONLY");
    let torch = var("VTM_AI_TORCH").is_some();
    let wanted: Vec<&str> = only
        .iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .collect();
    let known: Vec<&str> = rooms::ENCOUNTERS.iter().map(|e| e.id).collect();
    for id in &wanted {
        assert!(
            known.contains(id),
            "VTM_AI_ONLY: no encounter {id:?}. There are {}.",
            known.join(", ")
        );
    }
    rooms::files();
    let jobs: Vec<(usize, u32)> = (0..fights)
        .step_by(BATCH as usize)
        .flat_map(|from| (0..rooms::ENCOUNTERS.len()).map(move |e| (e, from)))
        .filter(|&(e, _)| wanted.is_empty() || wanted.contains(&rooms::ENCOUNTERS[e].id))
        .collect();
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 2)
        .max(1);
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let broken = Mutex::new(Vec::new());
    let clock = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(jobs.len()) {
            scope.spawn(|| {
                while let Some(&(e, from)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let stage = &rooms::ENCOUNTERS[e];
                    let play = || {
                        let fights = plan(stage, from, fights);
                        let mut stage = rooms::Stage::open(stage);
                        stage.torch = torch;
                        stage.level = level;
                        stage.finds = finds.clone();
                        stage.old_gear = old_gear;
                        for (worn, skill, n) in fights {
                            stage.worn = worn;
                            let f = fight(&mut stage, skill, n);
                            done.lock().unwrap().push(((e, worn, skill, n), f));
                        }
                    };
                    // One broken room must not cost the others their fights.
                    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(play)).is_err() {
                        broken
                            .lock()
                            .unwrap()
                            .push(format!("{} from {from}", stage.id));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(place, _)| *place);
    let done: Vec<_> = done.into_iter().map(|(_, f)| f).collect();
    println!("{} fights in {:.0?}", done.len(), clock.elapsed());
    let broken = broken.into_inner().unwrap();
    let mut s = measure::Summary::new(&done);
    if !broken.is_empty() {
        let of = |j: &(usize, u32)| plan(&rooms::ENCOUNTERS[j.0], j.1, fights).len();
        let all: usize = jobs.iter().map(of).sum();
        let lost = all - done.len();
        let what = broken.join(", ");
        s.warnings
            .insert(0, format!("{lost} of {all} fights broke off: {what}"));
    }
    if let Some(sets) = &finds {
        s.warnings.insert(0, format!("The party carries {sets:?}"));
    }
    println!("{}{}", report::head(level), report::table(&s));
    if let Some(dir) = out {
        report::write(&dir, &done, &s, level).expect("a folder for the report");
    }
    if let Some(old) = old {
        println!("{}", report::changes(&report::compare(&old, &done)));
    }
    assert!(broken.is_empty(), "fights that broke off: {broken:?}");
}

#[test]
fn only_a_beaten_group_counts_as_a_win() {
    let mut g = Gate::new(1, Campaign::starting(true, false, Level::Standard), None);
    let fights = g.campaign.level().fights;
    (g.phase, g.round) = (Phase::Player, ROUNDS);
    assert_eq!(over(&g, fights), None);
    g.round += 1;
    assert_eq!(over(&g, fights), Some(End::Unfinished));
    g.phase = Phase::Defeat;
    assert_eq!(over(&g, fights), Some(End::Lost));
    g.campaign.level_mut().fights += 1;
    assert_eq!(over(&g, fights), Some(End::Won));
}

#[test]
fn the_level_is_read_by_name() {
    assert_eq!(level(None), Level::Standard);
    for l in [Level::Story, Level::Standard, Level::Ruthless] {
        assert_eq!(level(Some(&l.name().to_lowercase())), l);
    }
    assert!(std::panic::catch_unwind(|| level(Some("hard"))).is_err());
}

#[test]
fn only_the_word_old_brings_back_old_gear() {
    assert!(!old_gear(None));
    assert!(old_gear(Some("old")));
    assert!(std::panic::catch_unwind(|| old_gear(Some("new"))).is_err());
}

#[test]
fn the_gear_is_read_by_name() {
    assert_eq!(finds(None), None);
    let sets = finds(Some("own, Yew seal+bow ,BOAR + Warhammer")).unwrap();
    let hunter = vec![Item::Yew, Item::Bow];
    assert_eq!(sets, [vec![], hunter, vec![Item::Boar, Item::Hammer]]);
    for &i in Item::ALL.iter().filter(|i| i.woken()) {
        for name in [i.name().to_string(), format!("{i:?}")] {
            assert_eq!(finds(Some(&name)), Some(vec![vec![i]]), "{name}");
        }
    }
    for wrong in ["Arrow", "Bore", "Bow+Yew,Boar signet of doom"] {
        assert!(std::panic::catch_unwind(|| finds(Some(wrong))).is_err());
    }
}

#[test]
fn hard_fights_also_meet_a_worn_party() {
    let hard: Vec<&str> = rooms::ENCOUNTERS
        .iter()
        .filter(|e| plan(e, 0, 4).len() == 16)
        .map(|e| e.id)
        .collect();
    assert_eq!(hard.len(), 22);
    for e in rooms::ENCOUNTERS {
        let all = plan(e, 10, 13);
        assert_eq!(
            e.boss,
            hard.contains(&e.id) && !["vysehrad", "teutonic"].contains(&e.id)
        );
        // A short last batch, and the worn party on the seeds of the others.
        let worn: Vec<_> = all.iter().filter(|p| p.0).collect();
        assert_eq!(all.len() - worn.len(), 9);
        for (_, skill, n) in worn {
            assert_eq!(*skill, Skill::Average);
            assert!(all.contains(&(false, *skill, *n)));
        }
    }
}

#[test]
#[ignore = "uses the local game archives"]
fn the_party_stops_at_a_guarded_door_before_going_for_a_ward() {
    let e = rooms::ENCOUNTERS.iter().find(|e| e.id == "hexe").unwrap();
    let mut stage = rooms::Stage::open(e);
    stage.level = Level::Standard;
    let result = fight(&mut stage, Skill::Average, 82);
    assert!(matches!(result.end, End::Won | End::Lost));
    assert_eq!(result.stuck, 0);
}

#[test]
#[ignore = "uses the local game archives"]
fn the_stowaway_fight_reaches_a_decision() {
    let e = rooms::ENCOUNTERS
        .iter()
        .find(|e| e.id == "stowaways")
        .unwrap();
    let mut stage = rooms::Stage::open(e);
    stage.level = Level::Ruthless;
    let result = fight(&mut stage, Skill::Average, 8);
    assert_ne!(result.end, End::Unfinished);
    assert_eq!(result.stuck, 0);
}

/// Skipping the pauses must not change who does what.
#[test]
#[ignore = "uses the local game archives"]
fn long_steps_play_the_same_fight() {
    let play = |e| {
        let mut stage = rooms::Stage::open(e);
        for n in 0..4 {
            let mut quick = fight(&mut stage, Skill::Average, n);
            let real = paced(&mut stage, Skill::Average, n, Some(16));
            quick.steps = real.steps;
            assert_eq!(quick, real);
        }
    };
    std::thread::scope(|s| {
        for e in rooms::ENCOUNTERS {
            s.spawn(move || play(e));
        }
    });
}
