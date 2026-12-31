use super::expect::{Condition, Seen};
use super::parse::{Chord, Command, Probe, Start, read};
use super::run::{Desk, Op, Run, chord_ops, click_ops, drag_ops, regions};
use super::target::{Target, named, reach, region};
use super::*;

fn one(text: &str) -> Command {
    let mut lines = read(text).unwrap();
    assert_eq!(lines.len(), 1, "{text}");
    lines.remove(0).cmd
}
fn wrong(text: &str) -> String {
    read(text).err().unwrap_or_else(|| panic!("{text}"))
}
/// The leader and one foe three metres away, with nothing painted.
fn scene() -> Gate {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.map = nav::Map::practice_floor();
    for (i, x) in [(0, 0.), (1, 3. * METRE)] {
        let mut u = Unit::new(15 + i, 100 + i as usize, Kind::Christof, [x, 0., 0.], 0);
        if i == 0 {
            u.person = Some(Person::Christof);
        }
        g.units.push(u);
    }
    g.panel = Panel::World;
    g
}
fn point(name: &str) -> Target {
    Target::read(name).unwrap()
}

#[test]
fn lines_keep_their_numbers_and_lose_their_remarks() {
    let all = read("// a remark\n\nwait 20 // the end\n  type \"a // b\"\r\n").unwrap();
    let seen: Vec<_> = all.iter().map(|l| (l.no, l.cmd.clone())).collect();
    assert_eq!(
        seen,
        [(3, Command::Wait(20)), (4, Command::Type("a // b".into()))]
    );
}
#[test]
fn mistakes_name_the_line_and_the_word() {
    let e = wrong("wait 5\n\ndance 3");
    assert!(e.contains("line 3") && e.contains("dance"), "{e}");
    for bad in [
        "",
        "// only a remark",
        "wait",
        "wait long",
        "click",
        "click #2",
        "click Item(Arrow)#0",
        "click foe 0",
        "click hero Dracula",
        "drag at 1,2 at 3,4",
        "key ctrl+NOKEY",
        "key super+A",
        "size 10x10",
        "size 1280",
        "shapes 5",
        "company Dracula",
        "expect",
        "expect weather good",
        "expect bag Nonsense 3",
        "expect fight maybe",
        "expect not phase Nonsense",
        "until panel World",
        "shot a/b",
        "film",
        "film a/b",
        "scene",
        "scene Nobody",
        "cost",
        "random 5",
        "step 0",
    ] {
        assert!(!wrong(bad).is_empty(), "{bad}");
    }
}
#[test]
fn starting_points_open_a_run_and_gestures_do_not() {
    let all = read("chapter 3\ncompany Wilhem, Serena\nseed 7\nxp 200\ncamp\nsave a b.json\ntitle")
        .unwrap();
    assert!(all.iter().all(|l| l.cmd.opens()));
    let town = |room: &str, later| Command::Start(Start::Prague(room.into(), later));
    assert_eq!(one("prague OldTown"), town("OldTown", false));
    assert_eq!(one("prague OldTown later"), town("OldTown", true));
    assert_eq!(all[0].cmd, Command::Start(Start::Chapter(3)));
    assert_eq!(
        all[1].cmd,
        Command::Company(vec![Person::Wilhem, Person::Serena])
    );
    assert_eq!(all[3].cmd, Command::Learned(200));
    assert_eq!(all[5].cmd, Command::Start(Start::Save("a b.json".into())));
    for later in ["size 1280x800", "shapes", "wait 1", "key I", "skip scene"] {
        assert!(!one(later).opens(), "{later}");
    }
}
#[test]
fn gestures_take_targets_buttons_and_modifiers() {
    assert_eq!(
        one("click Item(Arrow) ctrl shift"),
        Command::Click {
            target: Target::Region("item(arrow)".into(), None),
            button: MouseButton::Left,
            times: 1,
            mods: vec![Dik::LCONTROL, Dik::LSHIFT],
        }
    );
    let Command::Click { times, target, .. } = one("double Item(Arrow)#2") else {
        panic!()
    };
    assert_eq!(
        (times, target),
        (2, Target::Region("item(arrow)".into(), Some(2)))
    );
    assert_eq!(
        one("drag at 1,2 -> ground 3.5,-2 alt"),
        Command::Drag {
            from: Target::At(1, 2),
            to: Target::Ground(3.5, -2.),
            slow: false,
            mods: vec![Dik::LMENU],
        }
    );
    assert_eq!(
        one("press right foe 1"),
        Command::Button(MouseButton::Right, true, Some(Target::Foe(1)))
    );
    assert_eq!(
        one("release"),
        Command::Button(MouseButton::Left, false, None)
    );
    assert_eq!(
        one("wheel -2 at 5,6"),
        Command::Wheel(-2, Some(Target::At(5, 6)))
    );
    let tab = Chord {
        mods: vec![Dik::LSHIFT],
        key: Dik::TAB,
    };
    assert_eq!(one("hold shift+Tab 300"), Command::Hold(tab, 300));
    let alt = Chord {
        mods: vec![],
        key: Dik::LMENU,
    };
    assert_eq!(one("down alt"), Command::Stay(alt.clone(), true));
    assert_eq!(one("up alt"), Command::Stay(alt, false));
}
#[test]
fn a_film_and_a_scene_are_read_by_name() {
    use crate::gate::prague::dialogue::Cue;
    assert_eq!(
        one("film meet-luther"),
        Command::Film(Some("meet-luther".into()))
    );
    assert_eq!(one("film end"), Command::Film(None));
    assert_eq!(one("scene MeetLuther"), Command::Scene(Cue::MeetLuther));
    assert_eq!(
        one("before EtriusFirst"),
        Command::Start(Start::Before(Cue::EtriusFirst))
    );
    assert!(wrong("before Nobody").contains("Nobody"));
    for cue in Cue::ALL {
        assert_eq!(Cue::named(&format!("{cue:?}")), Some(*cue));
    }
}
#[test]
fn a_response_tells_keys_from_actions() {
    let key = |k| {
        Command::Response(Probe::Key(Chord {
            mods: vec![],
            key: k,
        }))
    };
    assert_eq!(one("response SPACE"), key(Dik::SPACE));
    assert_eq!(one("response key i"), key(Dik::I));
    assert_eq!(
        one("response End"),
        Command::Response(Probe::Click(Target::Region("end".into(), None)))
    );
}
#[test]
fn a_name_matches_the_whole_action_or_its_start() {
    assert!(named(Action::Item(Item::Arrow), "item(arrow)"));
    assert!(!named(Action::Item(Item::Arrow), "item"));
    assert!(named(Action::Item(Item::Arrow), "item(*"));
    assert!(!named(Action::End, "item(*"));
}
#[test]
fn a_target_is_the_visible_copy_and_never_a_covered_one() {
    let mut g = scene();
    let a = Action::Item(Item::Arrow);
    assert!(
        region(&g, "item(arrow)", None)
            .unwrap_err()
            .contains("no region")
    );
    g.hud.lay(&[
        ([100, 100, 40, 40], a),
        ([300, 100, 40, 40], a),
        ([290, 90, 60, 60], Action::End),
    ]);
    // The second copy lies under a button, so the first one is meant.
    assert_eq!(region(&g, "item(arrow)", None), Ok((120, 120)));
    assert_eq!(region(&g, "item(arrow)", Some(1)), Ok((120, 120)));
    assert!(
        region(&g, "item(arrow)", Some(2))
            .unwrap_err()
            .contains("covered")
    );
    assert!(
        region(&g, "item(arrow)", Some(3))
            .unwrap_err()
            .contains("only 2")
    );
}
#[test]
fn a_half_covered_box_is_pressed_where_it_shows() {
    let mut g = scene();
    let r = [100, 100, 80, 40];
    g.hud
        .lay(&[(r, Action::Heal), ([120, 90, 80, 60], Action::End)]);
    let p = reach(&g, r, Action::Heal, (1280, 720)).unwrap();
    assert_eq!(g.hud.hit(p), Some(Action::Heal));
    // Outside the picture nobody can press.
    let r = [2000, 10, 40, 40];
    g.hud.lay(&[(r, Action::Heal)]);
    assert_eq!(reach(&g, r, Action::Heal, (1280, 720)), None);
}
#[test]
fn people_are_counted_without_the_dead() {
    let mut g = scene();
    assert_eq!(point("hero").unit(&g), Ok(0));
    assert_eq!(point("hero Christof").unit(&g), Ok(0));
    assert_eq!(point("foe 1").unit(&g), Ok(1));
    assert_eq!(point("foe near").unit(&g), Ok(1));
    assert!(point("foe 2").unit(&g).unwrap_err().contains("only 1"));
    assert!(point("hero Wilhem").unit(&g).is_err());
    g.units[1].f.wounds = 99;
    assert!(point("foe 1").unit(&g).unwrap_err().contains("down"));
    assert!(point("foe near").unit(&g).is_err());
}
#[test]
fn a_point_outside_the_picture_is_refused() {
    let g = scene();
    let (w, h) = g.layout().size;
    assert_eq!(point("at 0,0").find(&g, None), Ok((0, 0)));
    assert!(Target::At(w as i32, 0).find(&g, None).is_err());
    assert!(Target::At(0, h as i32).find(&g, None).is_err());
}
#[test]
fn conditions_answer_from_the_game() {
    let mut g = scene();
    g.note = "The Arrow is lost.".into();
    g.campaign.bag.add(Item::Arrow, 3);
    let have = g.campaign.bag.count(Item::Arrow);
    let mut seen = Seen {
        places: g.units.iter().map(|u| u.at).collect(),
        pointer: (110, 110),
    };
    g.hud.lay(&[([100, 100, 20, 20], Action::End)]);
    g.units[0].at[0] += METRE;
    let check = |s: &str, seen: &Seen| Condition::read(s).unwrap().check(&g, seen);
    for yes in [
        "panel World".into(),
        "not panel Inventory".into(),
        "note contains \"arrow is\"".into(),
        format!("bag Arrow {have}"),
        format!("bag Arrow >= {have} Christof"),
        "hit End".into(),
        "hit count End 1".into(),
        "count Heal 0".into(),
        "fight off".into(),
        "phase Explore".into(),
        "worn Sword".into(),
        "not worn Arrow".into(),
        "region End exists".into(),
        "region Heal not exists".into(),
        "position hero moved".into(),
        "position foe 1 still".into(),
        "hp foe 1 > 0".into(),
        "text \"arrow is lost\" visible".into(),
    ] {
        assert_eq!(check(&yes, &seen), Ok(()), "{yes}");
    }
    for no in [
        "panel Inventory",
        "note contains sword",
        "bag Arrow 0",
        "hit Heal",
        "fight on",
        "phase Player",
        "turn of player",
        "region Heal exists",
        "position hero still",
        "text \"nothing of the kind\"",
        "bag Arrow >= 0 Wilhem",
        // A wrong name must not pass as a "no".
        "not hp Dracula > 3",
        "position Dracula still",
        "action Dance blocked",
    ] {
        assert!(check(no, &seen).is_err(), "{no}");
    }
    seen.places.clear();
    assert!(check("position hero still", &seen).is_err());
}
#[test]
fn every_gesture_ends_with_nothing_held() {
    let at = |x| Target::At(x, 1);
    let ctrl = [Dik::LCONTROL];
    let chord = Chord {
        mods: ctrl.to_vec(),
        key: Dik::A,
    };
    for ops in [
        click_ops(at(1), MouseButton::Right, 2, &ctrl),
        drag_ops(at(1), at(9), 4, &ctrl),
        chord_ops(&chord, 200),
    ] {
        let mut held = 0;
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Button(_, down) | Op::Key(_, down) => held += if *down { 1 } else { -1 },
                Op::Point(_) => assert_eq!(ops[i + 1], Op::Frame),
                _ => {}
            }
        }
        assert_eq!((held, ops.last()), (0, Some(&Op::Frame)));
    }
}
/// Plays one line without a level and counts its frames.
fn play(run: &mut Run, g: &mut Gate, input: &mut Input, text: &str) -> (u32, usize) {
    let mut report = report::Report::bare();
    let mut d = Desk {
        g,
        h: None,
        input,
        now: 0,
        step: 20,
    };
    run.begin(&one(text), &mut d, &mut report);
    let mut frames = 0;
    while run.play(&mut d, &mut report) {
        frames += 1;
        assert!(frames < 1000, "{text} never ends");
    }
    (frames, report.failures())
}
#[test]
fn events_travel_through_the_device_queue() {
    let mut g = scene();
    let mut input = Input::new(InputConfig {
        real_input: true,
        game_size: SIZE,
        ..Default::default()
    });
    let mut run = Run::default();
    assert_eq!(play(&mut run, &mut g, &mut input, "move at 700,650").1, 0);
    // Beyond the old grid of 640 by 480.
    assert_eq!(input.cursor(), (700, 650));
    play(&mut run, &mut g, &mut input, "press");
    assert!(input.button_down(MouseButton::Left));
    // A target that is not there fails once and lets go of everything.
    let (_, failed) = play(&mut run, &mut g, &mut input, "click Heal");
    assert_eq!(failed, 1);
    assert!(!input.button_down(MouseButton::Left));
    assert_eq!(play(&mut run, &mut g, &mut input, "wait 100").0, 5);
    assert_eq!(
        play(&mut run, &mut g, &mut input, "until fight on 100"),
        (6, 1)
    );
}
#[test]
fn the_list_of_regions_names_every_action_once() {
    let all = [
        ([0, 0, 9, 1], Action::Heal),
        ([5, 5, 40, 20], Action::End),
        ([0, 1, 12, 1], Action::Heal),
    ];
    assert_eq!(
        regions(&all),
        ["Heal at 0,1 size 12x1 (2 boxes)", "End at 5,5 size 40x20"]
    );
}
/// The scripts beside the program have to stay readable.
#[test]
fn the_example_scripts_can_be_read() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui-scripts");
    let mut found = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "ui") {
            let text = std::fs::read_to_string(e.path()).unwrap();
            let lines = read(&text).unwrap_or_else(|m| panic!("{:?}, {m}", e.path()));
            assert!(lines[0].cmd.opens(), "{:?} needs a start", e.path());
            assert!(
                lines
                    .iter()
                    .all(|l| !matches!(l.cmd, Command::Start(Start::Save(_)))),
                "examples bring no save"
            );
            found += 1;
        }
    }
    assert!(found >= 5);
}

#[test]
fn a_game_that_closes_early_fails_and_leaves_no_profile() {
    let dir = std::env::temp_dir().join(format!("mines-check-ui-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("Playtest")).unwrap();
    for f in ["interface.json", "lighting.json", "autosave.json"] {
        std::fs::write(dir.join(f), "{}").unwrap();
    }
    let mut s = Script {
        lines: read("mine\nwait 1\nexpect fight off").unwrap(),
        at: 0,
        shape: None,
        setup: Default::default(),
        open: None,
        size: SIZE,
        step: STEP,
        run: Default::default(),
        report: report::Report::bare(),
        film: None,
        played: 0,
        profile: Profile::default(),
    };
    let (mut c, mut quick, mut title, mut seed) = (Campaign::default(), None, true, 1);
    s.first(Some(&dir), &mut c, &mut quick, &mut title, &mut seed)
        .unwrap();
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "a fresh profile"
    );
    assert_eq!(s.unplayed().unwrap(), "the game closed before line 2");
    // All lines are read, but the last question has no answer yet.
    s.at = 3;
    let mut g = scene();
    let mut input = Input::new(Default::default());
    let mut desk = Desk {
        g: &mut g,
        h: None,
        input: &mut input,
        now: 0,
        step: STEP,
    };
    s.run.begin(&s.lines[2].cmd, &mut desk, &mut s.report);
    assert!(s.unplayed().is_some());
    while s.run.play(&mut desk, &mut s.report) {}
    assert_eq!(s.unplayed(), None);
    s.shape = Some((1, 0));
    assert!(s.unplayed().is_some());
    drop(s);
    assert!(!dir.exists());
}
/// A folder with another name could hold somebody's saves.
#[test]
fn a_folder_with_another_name_is_never_emptied() {
    let dir = std::env::temp_dir().join(format!("SilverMinesSaves-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("autosave.json"), "{}").unwrap();
    let p = Profile(Some(dir.clone()));
    p.empty().unwrap();
    drop(p);
    assert!(dir.join("autosave.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn careless_hands_know_the_buttons_of_the_new_windows() {
    use crate::gate::ui::{
        flow::Order,
        window::{BAG, Win},
        windows::parts::{Deed, menus, saves},
    };
    let deed = |d| Action::Ui(Order::Deed(d));
    assert!(random::harmful(deed(Deed::Saves(saves::Deed::Load(0)))));
    assert!(random::harmful(deed(Deed::Menus(menus::Deed::Load(0)))));
    assert!(!random::harmful(deed(Deed::Saves(saves::Deed::Cancel))));
    // What is still open at the end of a storm has a name.
    let mut g = scene();
    g.hud.new_screen = true;
    assert_eq!(random::left_open(&g), None);
    g.ui.windows.area = [1920., 1080.];
    g.ui.windows.show(Win::Character, BAG, 0);
    assert_eq!(
        random::left_open(&g).as_deref(),
        Some("the window Character")
    );
    assert_eq!(random::tidy(&g), Ok(()));
}
#[test]
fn the_new_screen_holds_for_the_whole_file() {
    let mut s = Script {
        lines: read("new-screen\nmine\nseed 5\nwait 1\ncamp\nwait 1").unwrap(),
        at: 0,
        shape: None,
        setup: Default::default(),
        open: None,
        size: SIZE,
        step: STEP,
        run: Default::default(),
        report: report::Report::bare(),
        film: None,
        played: 0,
        profile: Profile::default(),
    };
    let first = |s: &mut Script| {
        let (mut c, mut q, mut t, mut n) = (Campaign::default(), None, false, 0);
        s.first(None, &mut c, &mut q, &mut t, &mut n).unwrap();
        n
    };
    assert_eq!(first(&mut s), 5);
    assert!(s.new_screen());
    s.at += 1;
    // The seed is a wish for one part, the screen is not.
    assert_ne!(first(&mut s), 5);
    assert!(s.new_screen());
}
