use super::super::{canvas::*, *};
use super::Level;
use Level::*;
use choice::tests::{play, read, scene};
use choice::{Ask, Why};
use nerve::tests::{broken, kill, next};
use nerve::{Mood, Way};
use pack::tests::{NEAR, field, hunts, logged, planned, turn};

const ALL: [Level; 3] = [Story, Standard, Ruthless];

#[test]
fn a_lone_mortal_gets_one_opening_at_a_time_in_the_revenant_patrol() {
    let (mut g, _) = menu(false);
    for level in ALL {
        g.campaign.level = level;
        g.campaign.journey.room = prague::Room::Patrol;
        assert_eq!(g.crowd(), 1);
        g.campaign.journey.room = prague::Room::Assault;
        assert_eq!(g.crowd(), level.crowd(true));
    }
}

/// So many of one kind around Christof, within reach.
fn hall(level: Level, kind: Resident, n: usize) -> (Gate, Handle) {
    let places = [
        [50., 0., 0.],
        [-50., 0., 0.],
        [0., -50., 0.],
        [35., 35., 0.],
        [-35., 35., 0.],
    ];
    let foes: Vec<_> = places[..n].iter().map(|&at| (kind, at)).collect();
    let (mut g, h) = field(NEAR, &foes);
    g.campaign.level = level;
    (g, h)
}

fn menu(startup: bool) -> (Gate, Handle) {
    let mut g = Gate::new(1, Campaign::default(), None);
    let mut hero = Unit::new(11, 32, Kind::Christof, [0.; 3], 7);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    g.units.push(hero);
    (g.startup, g.panel) = (startup, Panel::Options);
    (g, Handle(crate::live::Live::new(Default::default())))
}

#[test]
fn old_files_load_as_standard_and_standard_is_not_written() {
    let s: Settings = serde_json::from_str(r#"{"double_health":true}"#).unwrap();
    assert_eq!((s.level, s.double_health), (Standard, true));
    let mut c = Campaign::default();
    let old = serde_json::to_vec(&c).unwrap();
    assert!(!String::from_utf8_lossy(&old).contains("\"level\""));
    let read = Campaign::decode(&old).unwrap();
    assert_eq!(read.level, Standard);
    assert_eq!(serde_json::to_vec(&read).unwrap(), old);
    for level in [Story, Ruthless] {
        c.level = level;
        let read = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(read.level, level);
        let s = Settings {
            level,
            ..Default::default()
        };
        let s: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(s.level, level);
    }
}

#[test]
fn the_row_cycles_in_both_panels() {
    for startup in [true, false] {
        let (mut g, h) = menu(startup);
        // Down to the row with the keys, as a player does.
        g.menu.selection = if startup { 5 } else { 3 };
        for level in [Ruthless, Story, Standard] {
            let sheet = format!("{:?}", g.hero().f);
            assert!(g.menu_key(&h, Dik::RETURN));
            assert_eq!(g.settings.level, level);
            let running = if startup { Standard } else { level };
            assert_eq!((g.level(), g.checkpoint.level), (running, running));
            assert_eq!(format!("{:?}", g.hero().f), sheet);
            assert_eq!(g.panel, Panel::Options);
        }
    }
    // Nowhere else.
    let (mut g, h) = menu(false);
    g.panel = Panel::World;
    g.act(&h, Action::ToggleLevel);
    assert_eq!((g.level(), g.settings.level), (Standard, Standard));
}

#[test]
fn a_new_game_takes_the_preference() {
    assert_eq!(Campaign::starting(true, false, Story).level, Story);
    // The empty front door goes on with its own campaign.
    let (mut g, h) = menu(true);
    g.settings.level = Ruthless;
    g.panel = Panel::Start;
    g.act(&h, Action::New);
    assert_eq!(g.level(), Ruthless);
    // The others load a new one, here after the question about the old save.
    for cmd in [Action::Story, Action::New] {
        let (mut g, h) = menu(true);
        g.settings.level = Story;
        g.has_save = true;
        g.panel = Panel::Start;
        g.act(&h, cmd);
        assert_eq!(g.panel, Panel::Confirm);
        g.act(&h, cmd);
        assert_eq!(g.reload.unwrap().level, Story);
    }
}

#[test]
fn the_gate_reads_the_running_campaign() {
    let (mut g, _) = menu(false);
    g.campaign = Campaign::starting(true, false, Ruthless);
    assert_eq!((g.level(), g.settings.level), (Ruthless, Standard));
    assert_eq!(g.snapshot().level, Ruthless);
    g.campaign.level = Story;
    assert_eq!(g.level(), Story);
}

#[test]
#[ignore = "Draws with the fonts of the player's installation in VTM_DATA"]
fn the_settings_fit_with_the_line_below_the_row() {
    use crate::{data::GameData, present::UiImages};
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut images = UiImages::new(GameData::open(std::path::Path::new(&root), None));
    for startup in [true, false] {
        for level in [Story, Standard, Ruthless] {
            let (mut g, _) = menu(startup);
            (g.settings.level, g.campaign.level) = (level, level);
            let wide = Canvas::new(&mut images, g.screen((0., 0.))).width(SMALL, level.hint());
            assert!(wide <= 490, "{level:?} {wide}");
            assert!(g.draw(&mut images, (0., 0.)));
            let zones: Vec<_> = g.hud.regions().filter(|r| r.0[2] == 370).collect();
            let rows: Vec<_> = zones.iter().map(|r| r.0).collect();
            assert_eq!(rows.len(), if startup { 7 } else { 5 });
            assert!(rows.windows(2).all(|w| w[0][1] + w[0][3] < w[1][1]));
            let row = zones.iter().position(|r| r.1 == Action::ToggleLevel);
            let row = row.unwrap();
            // The line has its own room between this row and the next.
            assert!(rows[row + 1][1] - rows[row][1] - rows[row][3] >= 26);
            assert!(rows[0][1] > 0 && rows.last().unwrap()[1] < 680);
        }
    }
}

#[test]
fn a_higher_level_stays_closer_to_the_best_move() {
    // The best move, a good one, an average one and a poor one.
    let open = |level: Level| {
        let w = scorer::weights(&[1., 0.8, 0.5, 0.2], level.temper(0.7));
        w.iter().filter(|&&x| x > 0).count()
    };
    assert_eq!(ALL.map(open), [3, 2, 1]);
    for usual in [0.5, 0.7, 0.85] {
        assert_eq!(Standard.temper(usual), usual);
        assert!(Story.temper(usual) < usual);
        assert!((usual..1.).contains(&Ruthless.temper(usual)));
    }
}

#[test]
fn story_enemies_know_only_simple_plans() {
    let pins = ALL.map(|level| {
        let holds = |seed: &u64| {
            let (mut g, _) = hall(level, Resident::WatchBlade, 3);
            g.wits = wits::Wits::from_dice(*seed);
            g.plan_pack();
            (2..5).any(|i| {
                let d = g.duty(i);
                d.is_some_and(|d| d.planned && d.job == pack::Job::Pin)
            })
        };
        (1..100).filter(holds).count()
    });
    assert_eq!(pins[0], 0);
    assert!(pins[1] > 0 && pins[1] < pins[2], "{pins:?}");
}

#[test]
fn more_of_them_press_at_once_on_a_higher_level() {
    let pressing = |level, first: bool| {
        let (mut g, _) = hall(level, Resident::Corpse, 5);
        if first {
            g.campaign.floor = 1;
            assert!(g.first_steps());
        }
        next(&mut g);
        let press = |u: &&Unit| u.condition.intent == Intent::Press;
        g.units[2..].iter().filter(press).count()
    };
    assert_eq!(ALL.map(|l| pressing(l, false)), [1, 2, 3]);
    // The first night and the first mine floor stay as they are.
    let [_, usual, hard] = ALL.map(|l| pressing(l, true));
    assert_eq!(usual, hard);
}

#[test]
fn a_hero_without_friends_faces_fewer_at_once() {
    for (level, most) in [(Story, 1), (Standard, 1), (Ruthless, 2)] {
        let (mut g, _) = scene(&[Kind::Szlachta; 3]);
        g.campaign.level = level;
        g.campaign.journey.room = prague::Room::Assault;
        assert!(g.alone() && !g.first_steps());
        for i in 1..4 {
            let c = g.campaign.clone();
            g.units[i].assign(Role::Revenant, &c);
        }
        let (mut top, mut held) = (0, false);
        for _ in 0..40 {
            next(&mut g);
            let press = |u: &&Unit| u.condition.intent == Intent::Press;
            top = top.max(g.units[1..].iter().filter(press).count());
            held |= (1..4).any(|i| g.job(i) == Some(pack::Job::Pin));
        }
        // Nobody holds a lone hero for the next one either.
        assert_eq!((top, held), (most, level == Ruthless), "{level:?}");
    }
}

#[test]
fn on_story_a_wound_buys_a_lone_hero_a_round_from_all() {
    for level in ALL {
        let (mut g, _) = scene(&[Kind::Resident(Resident::WatchBlade); 3]);
        g.campaign.level = level;
        g.lands(2);
        for quiet in [level == Story, false] {
            next(&mut g);
            assert!((1..4).all(|i| g.rests(i) == quiet), "{level:?}");
            let waits = |u: &Unit| u.condition.intent == Intent::Circle;
            assert_eq!(g.units[1..].iter().all(waits), quiet, "{level:?}");
        }
    }
    // Among friends only the one that struck holds back.
    let (mut g, _) = hall(Story, Resident::WatchBlade, 3);
    g.lands(2);
    next(&mut g);
    assert_eq!([2, 3, 4].map(|i| g.rests(i)), [true, false, false]);
}

#[test]
fn the_same_loss_breaks_one_and_leaves_another_standing() {
    let after = |level| {
        let (mut g, h) = hall(level, Resident::WatchBlade, 3);
        next(&mut g);
        kill(&mut g, &h, &[2]);
        let f = &mut g.units[3].f;
        f.wounds = 3 * f.boxes(1);
        assert_eq!(f.wound_level(), 3);
        next(&mut g);
        g.units[3].condition.nerve.mood
    };
    assert_eq!(ALL.map(after), [Mood::Broken, Mood::Shaken, Mood::Steady]);
}

#[test]
fn a_ruthless_runner_comes_back_once() {
    let far = |level| {
        let foes = [[440., 0., 0.], [-150., 0., 0.]].map(|at| (Resident::WatchBlade, at));
        let (mut g, h) = field(NEAR, &foes);
        g.campaign.level = level;
        broken(&mut g, 2, Way::Run);
        (g, h)
    };
    for level in ALL {
        let (mut g, h) = far(level);
        assert!(turn(&mut g, &h, 2));
        let back = level == Ruthless;
        assert_eq!(g.units[2].alive(), back, "{level:?}");
        assert_eq!(logged(&g, "turns back."), back, "{:#?}", g.history);
        assert_eq!(g.campaign.level().defeated.is_empty(), back, "not over yet");
        if back {
            next(&mut g);
            assert_eq!(g.giving_way(2), None);
            assert_eq!(g.units[2].condition.nerve.mood, Mood::Confident);
            broken(&mut g, 2, Way::Run);
            assert!(turn(&mut g, &h, 2));
            assert!(!g.units[2].alive(), "the second time it stays away");
            assert!(!g.campaign.level().defeated.is_empty());
        }
    }
    // Nobody returns with an arm hanging loose.
    let (mut g, h) = far(Ruthless);
    let f = &mut g.units[2].f;
    f.wounds = 5 * f.boxes(1);
    for _ in 0..2 {
        turn(&mut g, &h, 2);
    }
    assert!(!g.units[2].alive() && !logged(&g, "turns back."));
}

#[test]
fn no_level_touches_the_sheets() {
    let [story, usual, hard] = ALL.map(|level| {
        let (mut g, _) = hall(level, Resident::WatchBlade, 3);
        next(&mut g);
        let sheet = |i: usize| {
            let dice = g.offense(i, Attack::Strike, HERO);
            let dice = dice.attack_pool(Attack::Strike);
            (dice, format!("{:?}", g.units[i].f))
        };
        (0..5).map(sheet).collect::<Vec<_>>()
    });
    assert_eq!(story, usual);
    assert_eq!(usual, hard);
}

#[test]
fn a_story_enemy_that_hurt_somebody_waits_a_round() {
    for level in ALL {
        let (mut g, _) = hall(level, Resident::WatchBlade, 1);
        g.lands(2);
        for rests in [level == Story, false] {
            next(&mut g);
            assert_eq!(g.rests(2), rests, "{level:?}");
            let stance = read(&mut g, Ask::Stance).pop().unwrap();
            assert_eq!(stance[0].why == Why::Breather, rests);
            let intent = if rests { Intent::Circle } else { Intent::Press };
            assert_eq!(g.units[2].condition.intent, intent, "{level:?}");
        }
    }
    // A blow that wounds counts, and no other.
    let (mut g, h) = scene(&[Kind::Resident(Resident::WatchBlade)]);
    g.campaign.level = Story;
    let (mut hits, mut misses) = (0, 0);
    for _ in 0..40 {
        let round = g.round;
        g.units[HERO].f.wounds = 0;
        play(&mut g, &h);
        let hurt = g.hero().f.wounds > 0;
        assert_eq!(g.units[1].condition.landed == round, hurt, "{round}");
        *if hurt { &mut hits } else { &mut misses } += 1;
    }
    assert!(hits > 0 && misses > 20, "{hits} {misses}");
    // What a boss has announced still comes.
    let (mut g, _) = hall(Story, Resident::Cobra, 1);
    let mut told = 0;
    for _ in 0..6 {
        g.lands(2);
        g.round += 1;
        g.portend();
        let omen = g.units[2].condition.boss.portent.is_some();
        assert_eq!(g.rests(2), !omen);
        told += usize::from(omen);
    }
    assert!((1..6).contains(&told), "{told}");
}

#[test]
fn a_badly_hurt_hero_is_spared_on_story_and_hunted_on_ruthless() {
    let [story, usual, hard] = ALL.map(|l| hunts(l, Resident::WatchBlade));
    assert_eq!((story.0, usual.0), (0, 0));
    assert!(story.1 < usual.1, "{story:?} {usual:?}");
    // Never without the warning.
    assert!(hard.0 == hard.1 && hard.0 >= 35, "{hard:?}");
}

#[test]
fn ruthless_enemies_turn_on_one_hero_together() {
    let together = |level| {
        let foes = [[150., 50., 0.], [150., -50., 0.], [-150., 50., 0.]];
        let make = || {
            let (mut g, h) = field(NEAR, &foes.map(|at| (Resident::WatchBlade, at)));
            g.campaign.level = level;
            (g, h)
        };
        let mut same = 0;
        planned(make, |g, _| {
            let on = [2, 3, 4].map(|n| {
                g.turn = n;
                g.focus_next_actor();
                g.hero().person
            });
            same += usize::from(on.iter().all(|x| *x == on[0]));
        });
        same
    };
    let [story, usual, hard] = ALL.map(together);
    assert!(story < usual && usual + 20 < hard, "{story} {usual} {hard}");
    // Not even a boss lets go of the one it struck last.
    let lets_go = |level| {
        let (mut g, _) = hall(level, Resident::Mercurio, 1);
        g.units[2].condition.quarry = Some((g.round, g.hero().person.unwrap_or_default()));
        g.round += 1;
        g.rate_heroes(2).iter().any(|x| x.3 == Why::Spared)
    };
    assert_eq!(ALL.map(lets_go), [true, true, false]);
}

#[test]
fn powers_come_sooner_on_a_higher_level() {
    let begins = |g: &mut Gate, first: bool| {
        g.campaign.floor = if first { 1 } else { 2 };
        assert_eq!(g.first_steps(), first);
    };
    let due = |level, first| {
        let (mut g, _) = hall(level, Resident::Corpse, 1);
        begins(&mut g, first);
        let settled = |n: &u32| {
            g.round = *n;
            g.settled()
        };
        (1..9).find(settled).unwrap()
    };
    assert_eq!(ALL.map(|l| due(l, false)), [3, 2, 1]);
    // The first night and the first mine floor stay as they are.
    assert_eq!(ALL.map(|l| due(l, true)), [3, 2, 2]);
    // Blood for speed and hard skin before the first wound.
    let pays = |level, first, soak| {
        let (mut g, h) = scene(&[Kind::Resident(Resident::TzimElder)]);
        g.campaign.level = level;
        begins(&mut g, first);
        (g.round, g.turn, g.phase) = (1, 1, Phase::Enemy);
        let f = &mut g.units[1].f;
        (f.potence, f.celerity, f.fortitude) = (0, 1, 1);
        if soak {
            g.enemy_soak(1, Attack::Strike);
        } else {
            g.enemy_physical(&h, 1, Attack::Strike);
        }
        read(&mut g, Ask::Power).pop().map(|row| row[0].why)
    };
    for soak in [false, true] {
        let early = [None, None, Some(Why::Lavish)];
        assert_eq!(ALL.map(|l| pays(l, false, soak)), early);
        assert_eq!(ALL.map(|l| pays(l, true, soak)), [None; 3]);
    }
}

#[test]
fn a_story_enemy_that_rests_fills_no_place_in_a_plan() {
    let foes = [
        (Resident::VenPistol, [600., 0., 0.]),
        (Resident::VenPistol, [600., 80., 0.]),
        (Resident::WatchBlade, [450., 100., 0.]),
        (Resident::WatchBlade, [450., -100., 0.]),
    ];
    let shooters = |level, tired| {
        let make = || {
            let (mut g, h) = field(NEAR, &foes);
            g.campaign.level = level;
            if tired {
                g.lands(2);
                g.round += 1;
            }
            (g, h)
        };
        let (mut most, mut held) = (0, 0);
        planned(make, |g, _| {
            let d = g.duty(2).unwrap();
            assert!(!(g.rests(2) && d.planned), "{d:?}");
            if d.scheme == pack::Scheme::Hold {
                held += 1;
                let told = |i: &usize| {
                    let d = g.duty(*i).unwrap();
                    d.planned && d.job == pack::Job::Strike
                };
                most = most.max((2..6).filter(told).count());
            }
        });
        assert!(held > 0, "{level:?} never held the line");
        most
    };
    assert_eq!(ALL.map(|l| shooters(l, false)), [1, 2, 2]);
    assert_eq!(shooters(Story, true), 1);
}

#[test]
fn a_story_caster_rests_after_its_fire() {
    let fire = |level| {
        let (mut g, h) = field(NEAR, &[(Resident::Sorcerer, [50., 0., 0.])]);
        g.campaign.level = level;
        g.round = 3;
        g.plan_pack();
        let c = &mut g.units[2].condition;
        (c.intent, c.invoked) = (Intent::Circle, true);
        assert!(turn(&mut g, &h, 2));
        assert!(logged(&g, "steps back to cast."), "{:#?}", g.history);
        assert_eq!(g.units[2].hostile().burnt, 3);
        g.round += 1;
        g.rests(2)
    };
    assert_eq!(ALL.map(fire), [true, false, false]);
    // Resting, it does not step back for the next one either.
    let (mut g, h) = field(NEAR, &[(Resident::Sorcerer, [50., 0., 0.])]);
    g.campaign.level = Story;
    g.round = 3;
    g.lands(2);
    g.round = 4;
    g.plan_pack();
    g.units[2].condition.invoked = true;
    turn(&mut g, &h, 2);
    assert!(!logged(&g, "steps back to cast."), "{:#?}", g.history);
}

#[test]
fn a_spared_hero_does_not_shield_the_others() {
    // Several attacks on the healthy hero never make the badly hurt one
    // fair game on Story.
    let foes = [[150., 50., 0.], [150., -50., 0.], [-150., 50., 0.]];
    let (mut g, _) = field(NEAR, &foes.map(|at| (Resident::WatchBlade, at)));
    g.campaign.level = Story;
    g.round = 2;
    g.units[1].f.wounds = 4 * g.units[1].f.boxes(1);
    assert!(g.units[1].alive() && g.spared(1) && !g.spared(HERO));
    for attacks in 0..5 {
        g.units[HERO].condition.pressed = attacks;
        for n in 2..5 {
            let rated = g.rate_heroes(n);
            let row = |t| rated.iter().find(|x| x.0 == t).unwrap();
            assert!(row(1).1 < 0.1 * row(HERO).1, "{attacks} {rated:?}");
            assert_eq!(row(1).3, Why::Merciful);
        }
    }
}

#[test]
fn leaving_in_the_middle_of_a_fight_keeps_the_new_level() {
    let dir = std::env::temp_dir().join(format!("gate-level-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("autosave.json");
    let (mut g, _) = menu(false);
    g.saves = Some(dir.clone());
    g.checkpoint.save(&file).unwrap();
    g.phase = Phase::Enemy;
    g.toggle_level();
    assert_eq!(Campaign::read(&file).unwrap().level, Ruthless);
    assert!(Campaign::read(&file).unwrap() == g.checkpoint);
    // The file of another game stays as it is.
    let mut other = Campaign::default();
    other.double_health = !g.checkpoint.double_health;
    other.save(&file).unwrap();
    g.toggle_level();
    assert_eq!((g.level(), g.checkpoint.level), (Story, Story));
    assert!(Campaign::read(&file).unwrap() == other);
    std::fs::remove_dir_all(dir).unwrap();
}
