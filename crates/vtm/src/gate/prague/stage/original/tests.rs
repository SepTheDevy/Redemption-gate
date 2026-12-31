use super::*;
use crate::gate::{prague::campaign_scenes, turns};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
use vtm_formats::world::nsd::ParamValue;
use vtm_game::world::{
    Install, World as Level,
    thing::{Key, Origin},
};
use vtm_script::playback::{Call, World};

/// Writes down what the scripts ask for, without a running game.
#[derive(Default)]
struct Page {
    marks: HashMap<i32, i32>,
    asked: Vec<String>,
    spawned: i32,
}

impl World for Page {
    fn call(&mut self, c: &Call<'_>) -> Value {
        match (c.class, c.name) {
            ("CodexSequence", "GetChronicleFlag") => {
                return Value::Int(self.marks.get(&c.int(0)).copied().unwrap_or(0));
            }
            ("CodexSequence", "SetChronicleFlag") => {
                self.marks.insert(c.int(0), c.int(1));
            }
            ("CodexThing", "SpawnThing") => {
                self.spawned += 1;
                return Value::Int(100_000 + self.spawned);
            }
            _ => {}
        }
        let given: Vec<_> = c.args.iter().map(told).collect();
        self.asked
            .push(format!("{}.{}({})", c.class, c.name, given.join(",")));
        match c.kind.rsplit(')').next() {
            Some("F") => Value::Float(1.),
            Some("[F") => Value::floats(&[0., 0., 0.]),
            // Nobody carries anything here.
            Some("I") if c.name.ends_with("InventoryItem") => Value::Int(0),
            Some("I" | "Z") => Value::Int(1),
            Some("Ljava/lang/String;") => Value::text(""),
            _ => Value::Null,
        }
    }
}

fn told(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Int(v) => v.to_string(),
        Value::Float(v) => v.to_string(),
        Value::Text(t) => format!("\"{t}\""),
        Value::Object(o) => format!("{}#{}", o.class, o.guid()),
        v => v
            .triple()
            .map_or("?".into(), |t| format!("[{},{},{}]", t[0], t[1], t[2])),
    }
}

/// The scripts of a room, each with the things its scene names. A thing's number is its key + 1.
fn troupe(level: &Level, machine: &mut Machine, page: &mut Page) -> Vec<Script> {
    let index = |t: &vtm_game::world::Thing| match t.scene_key() {
        Key::Scene { index, .. } => Some(*index),
        _ => None,
    };
    let mut all = Vec::new();
    for (key, t) in level.things.iter().enumerate() {
        let Some(class) = t.class.as_ref().filter(|c| !c.is_empty()) else {
            continue;
        };
        let class = String::from_utf8_lossy(class).into_owned();
        let Some(wants) = machine.wants(&class) else {
            println!("NOCLASS\t{class}\t{key}");
            continue;
        };
        let slot = usize::from(t.origin == Origin::LocationScene);
        let given = index(t)
            .and_then(|i| level.scenes[slot].as_ref()?.things.get(i as usize))
            .map(|r| &r.params[..])
            .unwrap_or_default();
        let args = given
            .iter()
            .zip(&wants)
            .map(|(p, kind)| match (&p.value, p.ty) {
                (ParamValue::Word(w), 3 | 4 | 5 | 8 | 9 | 10 | 11) => level
                    .things
                    .iter()
                    .position(|o| o.origin == t.origin && index(o) == Some(*w))
                    .and_then(|k| {
                        machine
                            .make(page, &cast::spelled(kind), vec![Value::Int(k as i32 + 1)])
                            .ok()
                    })
                    .map_or(Value::Null, Value::Object),
                (ParamValue::Word(w), 2) => Value::Float(f32::from_bits(*w)),
                (ParamValue::Word(w), _) => Value::Int(*w as i32),
                (ParamValue::Str(s), _) => {
                    Value::text(String::from_utf8_lossy(s).trim_end_matches('\0'))
                }
                (ParamValue::None, _) => Value::Null,
            })
            .collect();
        match machine.make(page, &class, args) {
            Ok(object) => {
                object.set("guid", Value::Int(SCRIPT + all.len() as i32));
                all.push(Script {
                    key,
                    class: class.into(),
                    object,
                });
            }
            Err(fault) => println!("FAULT\t{class}\tnew\t{fault:?}"),
        }
    }
    all
}

/// Runs every script of every room through its conversations. Every conversation of the Gate
/// must have a script that starts it, apart from the few that the Gate has written itself.
#[test]
#[ignore = "requires local Prague data in VTM_DATA"]
fn every_conversation_finds_its_script() {
    let dir = PathBuf::from(std::env::var_os("VTM_DATA").unwrap());
    let mut install = Install::open(&dir).unwrap();
    let classes = cast::classes(&install);
    let mut left: BTreeSet<&str> = Cue::ALL.iter().map(|c| c.file()).collect();
    let mut faults = Vec::new();
    let mut seen = BTreeSet::new();
    let later = [
        (Convent, "CTDY_6_1"),
        (OldTown, "OTDY_6_1"),
        (Thomas, "STHM_6_1"),
    ];
    let later = later.map(|(room, scene)| (room, room.scene(1).0, format!("{scene}.nsd")));
    let mines = (1..=4).map(|floor| {
        let (level, scene) = Mines.scene(floor);
        (Mines, level, scene)
    });
    for (room, level, scene) in campaign_scenes().chain(later).chain(mines) {
        if !seen.insert((level.clone(), scene.clone())) {
            continue;
        }
        let scene_name = (!scene.is_empty()).then_some(scene.as_bytes());
        let Ok(world) = install.chronicle_location(level.as_bytes(), scene_name, 0, b"christof")
        else {
            println!("NOROOM\t{room:?}\t{level}\t{scene}");
            continue;
        };
        println!("ROOM\t{room:?}\t{level}\t{scene}");
        let known = classes.clone();
        let mut machine = Machine::new(
            Box::new(move |name| known.get(&name.to_ascii_lowercase()).cloned()),
            7,
        );
        let mut page = Page::default();
        let mut own = Originals {
            cast: troupe(&world, &mut machine, &mut page),
            ..Originals::default()
        };
        let mut tell = |machine: &mut Machine,
                        page: &mut Page,
                        s: &Script,
                        name: &str,
                        kind: &str,
                        args: &[Value]| {
            page.asked.clear();
            if let Err(fault) = machine.tell(page, &s.object, name, kind, args) {
                faults.push(format!("{}.{name}: {fault:?}", s.class));
            }
        };
        for s in &own.cast {
            let args = [Value::Int(1), Value::Int(0)];
            tell(&mut machine, &mut page, s, "beginscene", "(II)V", &args);
        }
        own.machine = Some(machine);
        let mut told_here = BTreeSet::new();
        for cue in Cue::ALL {
            let file = cue.file();
            if !told_here.insert(file) {
                continue;
            }
            let Some((i, name, kind)) = own.starter(file) else {
                continue;
            };
            left.remove(file);
            let machine = own.machine.as_mut().unwrap();
            let s = &own.cast[i];
            println!("CUE\t{cue:?}\t{file}\t{}.{name}", s.class);
            let args: Vec<_> = vtm_script::playback::arguments(&kind)
                .iter()
                .map(|_| Value::Int(1))
                .collect();
            tell(machine, &mut page, s, &name, &kind, &args);
            for a in &page.asked {
                println!("  start\t{a}");
            }
            for event in 0..6 {
                for node in 0..40 {
                    let args = [1, event, node, 3000, 1].map(Value::Int);
                    tell(machine, &mut page, s, "convreached", "(IIIII)V", &args);
                    for a in &page.asked {
                        println!("  {event}.{node}\t{a}");
                    }
                }
            }
            let args = [1, 0, 0].map(Value::Int);
            tell(machine, &mut page, s, "convended", "(IZI)V", &args);
            for a in &page.asked {
                println!("  end\t{a}");
            }
        }
    }
    faults.sort();
    faults.dedup();
    for f in &faults {
        println!("FAULT\t{f}");
    }
    println!("LEFT\t{left:?}");
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_new_order_replaces_the_old_walk() {
    let mut own = Originals::default();
    for frame in [1, 2, 0] {
        for thing in [7, 8] {
            own.sets_off(Walk::rail(thing, frame, Mode::Life));
        }
    }
    let left: Vec<_> = own.walks.iter().map(|w| (w.thing, w.frame)).collect();
    assert_eq!(left, [(7, 0), (8, 0)]);
}

#[test]
fn an_ending_without_a_script_is_left_to_the_gate() {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(1, Default::default(), None);
    // The scene before had shown its own ending.
    g.story.originals.staged = true;
    g.script_starts(&h, Cue::OrsiToss);
    assert!(!g.story.originals.staged);
}

#[test]
fn a_closing_is_as_long_as_its_longest_timer() {
    let mut own = Originals::default();
    assert_eq!(own.tail(), 0);
    let timer = |left, mode| Timer {
        script: 0,
        id: 0,
        left,
        args: [0.; 4],
        mode,
    };
    own.timers = vec![
        timer(2_000, Mode::Scene),
        timer(1_200, Mode::Scene),
        timer(9_000, Mode::Life),
        // This one belongs to something that happens much later.
        timer(TAIL + 1, Mode::Scene),
    ];
    assert_eq!(own.tail(), 2_000);
}

/// Goes from line to line until the talk asks something.
fn goes_on(g: &mut Gate, h: &Handle) -> Option<(usize, Range<usize>)> {
    for _ in 0..900 {
        match &g.story.talk {
            Some(talk) if talk.waiting => return talk.offered(),
            None => return None,
            _ => g.scene_tick(h, 33, Some(Action::Advance)),
        }
    }
    panic!("this talk never ends");
}

fn before_the_heart() -> Campaign {
    turns::story(|c| {
        c.journey.room == Place(89) && c.journey.story.heart_entry(89) == Some(Cue::HeartChoice)
    })
}

/// While the hero thinks, everybody does what the original had them do at this question.
#[test]
#[ignore = "Rooms of the separate VTM_DATA copy"]
fn people_keep_to_the_original_while_a_question_waits() {
    use crate::gate::performance_check::{current, rehearsal};
    use vtm_game::anim::player::LayerId;
    // Where, which talk, whom the script means and the clip that belongs to the answers.
    let questions = [
        (Place(54), Cue::MeetOrsi, "_Orsi", "orsida_stand.nad"),
        (
            Place(45),
            Cue::MeetLuther,
            "_Luther",
            "luther_armsextended_idle.nad",
        ),
        (Place(91), Cue::MeetPink, "_Pink", "pink_barstand.nad"),
        (Place(105), Cue::BigAl, "_BigAl", "allesandro_desksit.nad"),
        (Recovery, Cue::Recovery, "_Anezka", ""),
        (
            Place(89),
            Cue::HeartChoice,
            "_Christof",
            "christof_hearthold.nad",
        ),
    ];
    let mut wrong = vec![];
    for (room, cue, who, clip) in questions {
        let start = match room {
            Place(89) => before_the_heart(),
            Place(n) => turns::chapter(n).unwrap(),
            _ => Campaign::default().enter(room, 0),
        };
        let (mut g, h) = rehearsal(start);
        g.start_talk(&h, cue);
        let mut asked = 0;
        while let Some((event, nodes)) = goes_on(&mut g, &h) {
            let mut cast = g.story.originals.cast.iter();
            let id = cast.find_map(|s| match s.object.field(who)? {
                Value::Object(person) => Some(person.guid()),
                _ => None,
            });
            let shown = current(&h, id.unwrap(), LayerId::Action);
            println!("{cue:?}\t{event}.{nodes:?}\t{who}\t{shown}");
            if asked == 0 && shown != clip {
                wrong.push(format!("{cue:?}: \"{shown}\" and not \"{clip}\""));
            }
            asked += 1;
            g.scene_tick(&h, 33, Some(Action::Answer(0)));
        }
        assert!(asked > 0, "{cue:?} asks nothing");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Christof has the heart in his hand while he decides about it, and stays as he stands.
#[test]
#[ignore = "A room of the separate VTM_DATA copy"]
fn the_heart_lies_in_his_hand_until_he_has_decided() {
    use crate::gate::performance_check::{current, rehearsal};
    use vtm_game::anim::player::LayerId;
    let start = before_the_heart();
    for (answer, deed) in ["christof_heartfeed.nad", "christof_heartrip.nad"]
        .into_iter()
        .enumerate()
    {
        let (mut g, h) = rehearsal(start.clone());
        // Lucretia's serpent lives as long as the heart does.
        let serpent = |h: &Handle| {
            let id = h.run(|r, _| r.guid(161)).unwrap();
            [LayerId::Action, LayerId::Base].map(|l| current(h, id, l))
        };
        let writhes = ["", "giantcobra_idlehurt.nad"].map(str::to_owned);
        assert_eq!(serpent(&h), writhes);
        g.start_talk(&h, Cue::HeartChoice);
        assert_eq!(goes_on(&mut g, &h), Some((0, 0..2)));
        let hero = g.chooser();
        let seen = |g: &Gate| {
            let (id, ahead) = h
                .run(|r, _| (r.guid(hero), r.world.things[hero].rotation[1]))
                .unwrap();
            assert!(g.story.players.holds(hero));
            (current(&h, id, LayerId::Action), ahead)
        };
        let before = seen(&g);
        assert_eq!(before.0, "christof_hearthold.nad");
        // The player takes their time.
        for _ in 0..150 {
            g.scene_tick(&h, 33, None);
        }
        assert_eq!(seen(&g), before);
        // He still holds it while he says what he will do, and then he does it.
        g.scene_tick(&h, 33, Some(Action::Answer(answer)));
        assert!(!g.story.talk.as_ref().unwrap().waiting);
        assert_eq!(seen(&g), before);
        g.scene_tick(&h, 33, Some(Action::Advance));
        assert_eq!(seen(&g).0, deed);
        // The serpent dies in the silence after it, and stays dead.
        let node = |g: &Gate| g.story.talk.as_ref().and_then(|t| t.delivered_node());
        assert_eq!(node(&g), Some((answer + 1, 0)));
        let mut alive = 0;
        while node(&g) == Some((answer + 1, 0)) {
            assert_eq!(serpent(&h), writhes);
            alive += 33;
            g.scene_tick(&h, 33, None);
        }
        assert!(alive > 4500, "{alive} ms");
        assert_eq!(node(&g), Some((answer + 1, 1)));
        assert_eq!(serpent(&h)[0], "giantcobra_death.nad");
        let tells = |g: &Gate| (g.story.talk.as_ref()).is_some_and(|t| t.cue == Cue::HeartChoice);
        while tells(&g) {
            assert_eq!(serpent(&h)[0], "giantcobra_death.nad");
            g.scene_tick(&h, 33, None);
        }
        assert_eq!(serpent(&h)[0], "giantcobra_death.nad");
        assert!(g.campaign.journey.story.heart.decided());
        let (_, later) = rehearsal(g.campaign);
        assert_eq!(serpent(&later)[0], "giantcobra_death.nad");
    }
}

const STEP: u32 = 33;

/// One frame of a talk, with its camera.
fn frame(g: &mut Gate, h: &Handle, command: Option<Action>) {
    use vtm_game::camera::FrameDelta;
    g.roll_camera(h, STEP);
    g.scene_tick(h, STEP, command);
    h.run(|r, i| {
        let mut camera = std::mem::take(&mut r.camera);
        let (real_ms, game_ms) = (STEP, STEP);
        let step = FrameDelta { real_ms, game_ms };
        camera.update(&crate::game::View::of(r, i), step);
        r.camera = camera;
    });
}

/// One frame of somebody's own clips. The frame of a talk leaves them alone.
fn stir(h: &Handle, key: usize) {
    h.run(|r, _| {
        let player = &mut r.anims[key].as_mut().unwrap().player;
        player.update(STEP as f32 / 1000., &mut vtm_game::anim::player::Ignore);
        player.evaluate();
    });
}

/// Where somebody's jaw is in the picture, right and up, with the edges at 1. Its own mark in the
/// model says so, not the rule that finds a face.
fn jaw(h: &Handle, key: usize) -> Option<[f32; 2]> {
    use vtm_game::anim::pose::{attachment_point, bone_world};
    h.run(|r, _| {
        let a = r.anims[key].as_ref()?;
        let bones = bone_world(&a.model, &a.player.pose);
        let mark = vtm_formats::nms::attach_id(b"Jaw")?;
        let own = crate::scene3d::object_of(&r.world.things[key]);
        let at = attachment_point(a.set.as_ref()?, mark, &bones, &own)?;
        let (eye, sight) = (r.camera.eye(), r.camera.basis());
        let along = |axis: [f32; 3]| -> f32 {
            let way = |n: usize| at[n] as f32 - eye[n];
            (0..3).map(|n| way(n) * axis[n]).sum()
        };
        // A new camera has a picture of 16 to 9.
        let side = along(sight.forward) * (r.camera.fov() / 2.).to_radians().tan();
        let top = side * 9. / 16.;
        (side > 0.).then(|| [along(sight.right) / side, along(sight.up) / top])
    })
    .flatten()
}

/// One silence of a talk: who had something to do, and how long each person was seen.
#[derive(Default)]
struct Silence {
    at: (usize, usize),
    ms: u32,
    doers: BTreeSet<usize>,
    views: Vec<(usize, u32)>,
    seen: BTreeMap<usize, u32>,
}

/// Plays a talk with the first or second answer to every question and writes down its silences.
fn silences(room: Room, cue: Cue, answer: usize) -> Vec<Silence> {
    use crate::gate::performance_check::rehearsal;
    use vtm_game::camera::{ThingId, director::Kind};
    let start = turns::before(cue).unwrap_or_else(|| match room {
        Place(n) => turns::chapter(n).unwrap(),
        _ => Campaign::default().enter(room, if room == Mines { 4 } else { 0 }),
    });
    let (mut g, h) = rehearsal(start);
    g.start_talk(&h, cue);
    let (mut out, mut all, mut line) = (vec![], 0, 0);
    let mut now: Option<Silence> = None;
    while let Some(talk) = g.story.talk.as_ref().filter(|_| all < 400_000) {
        let before = (talk.delivered_node(), talk.delay);
        let command = match (talk.waiting, talk.delay) {
            (true, _) => Some(Action::Answer(answer)),
            (_, false) if line > 2200 => Some(Action::Advance),
            _ => None,
        };
        frame(&mut g, &h, command);
        (all, line) = (all + STEP, line + STEP);
        let next = (g.story.talk.as_ref()).map_or((None, false), |t| (t.delivered_node(), t.delay));
        if next != before || all == STEP {
            out.extend(now.take());
            line = 0;
            now = next.0.filter(|_| next.1).map(|at| Silence {
                at,
                ..Silence::default()
            });
        }
        let Some(silence) = &mut now else {
            continue;
        };
        silence.ms += STEP;
        let doers = g.story.originals.acts.clone();
        let keys = h.run(|r, _| {
            let of = |id: i32| (0..r.world.things.len()).find(|&k| r.guid(k) == id);
            doers.into_iter().filter_map(of).collect::<Vec<_>>()
        });
        silence.doers.extend(keys.unwrap());
        let Some((take, _)) = h.camera_do(|cam| cam.take()).flatten() else {
            continue;
        };
        let on = take.subject.0 as usize;
        match silence.views.last_mut() {
            Some(v) if v.0 == on => v.1 += STEP,
            _ => silence.views.push((on, STEP)),
        }
        // A view of two shows both of them.
        let crowd: Vec<ThingId> = (silence.doers.iter())
            .filter(|_| take.kind == Kind::Two)
            .map(|&k| ThingId(k as u32))
            .collect();
        let both = h.camera(|cam, world| cam.in_picture(world, &crowd));
        let mut shown: BTreeSet<usize> = (both.iter().flatten())
            .map(|(id, _)| id.0 as usize)
            .collect();
        shown.insert(on);
        for k in shown {
            *silence.seen.entry(k).or_default() += STEP;
        }
    }
    out.extend(now);
    out
}

/// Whoever is given something to do in a node without words is seen doing it.
#[test]
#[ignore = "Rooms of the separate VTM_DATA copy"]
fn the_camera_looks_at_whoever_acts_without_a_word() {
    // Where, which talk, which answer is given, and who has to be seen in which silence. Silences that are missing
    // here have a camera path of the original, or nobody does anything in them.
    type Row = (Room, Cue, usize, &'static [((usize, usize), usize)]);
    let talks: [Row; 25] = [
        (Place(23), Cue::ReturnArm, 0, &[((1, 2), 33)]),
        (
            Place(54),
            Cue::OrsiMission,
            0,
            &[((0, 8), 40), ((0, 8), 35), ((0, 9), 40)],
        ),
        (Place(52), Cue::SerenaCorpse, 0, &[]),
        (Place(47), Cue::OrvusAmulet, 0, &[((0, 10), 37)]),
        (Place(59), Cue::EtriusEnd, 0, &[]),
        (Place(74), Cue::CastleFall, 0, &[]),
        (
            Place(75),
            Cue::FirstMember,
            0,
            &[
                ((0, 10), 223),
                ((0, 11), 223),
                ((0, 12), 278),
                ((0, 13), 223),
            ],
        ),
        (Place(78), Cue::Mugger, 0, &[]),
        (Place(89), Cue::BarterHeart, 0, &[((0, 12), 161)]),
        (
            Place(89),
            Cue::HeartChoice,
            0,
            &[((1, 0), 165), ((1, 1), 161)],
        ),
        (
            Place(89),
            Cue::HeartChoice,
            1,
            &[((2, 0), 165), ((2, 1), 161)],
        ),
        (Place(93), Cue::MeetGeorge, 0, &[]),
        (Place(103), Cue::Thorne, 0, &[((0, 14), 252)]),
        (Place(114), Cue::Alexandra, 0, &[]),
        (Place(98), Cue::SistersNY, 0, &[]),
        (Place(98), Cue::OrsiToss, 0, &[]),
        (Night, Cue::Collapse, 0, &[((0, 3), 67)]),
        (Recovery, Cue::Recovery, 0, &[]),
        (Thomas, Cue::Geza, 0, &[]),
        (Mines, Cue::SaintJude, 0, &[]),
        (Assault, Cue::Witness, 0, &[]),
        (
            Refuge,
            Cue::Awaken,
            0,
            &[((0, 6), 31), ((0, 7), 31), ((0, 8), 31), ((0, 15), 31)],
        ),
        (Place(6), Cue::Fealty, 0, &[]),
        (Place(6), Cue::Pledge, 0, &[]),
        (Place(20), Cue::VisitAnezka, 0, &[]),
    ];
    let only = std::env::var("VTM_CUE").ok();
    let mut wrong = vec![];
    for (room, cue, answer, expected) in talks {
        if only.as_ref().is_some_and(|o| *o != format!("{cue:?}")) {
            continue;
        }
        let all = silences(room, cue, answer);
        for s in &all {
            let (at, ms) = (s.at, s.ms);
            println!(
                "{cue:?}\t{at:?}\t{ms} ms\tacts {:?}\tviews {:?}",
                s.doers, s.views
            );
            // Without a take of ours the original has a path for the lens here.
            if s.doers.is_empty() || s.views.is_empty() {
                continue;
            }
            let longest = s.doers.iter().filter_map(|k| s.seen.get(k)).max();
            if longest.is_none_or(|&seen| seen * 3 < ms) {
                wrong.push(format!("{cue:?} {at:?}: nobody of {:?} is seen", s.doers));
            }
        }
        for &(at, who) in expected {
            let found = all.iter().find(|s| s.at == at);
            let Some(s) = found else {
                wrong.push(format!("{cue:?} {at:?} never came"));
                continue;
            };
            let seen = s.seen.get(&who).copied().unwrap_or(0);
            if seen * 3 < s.ms {
                wrong.push(format!("{cue:?} {at:?}: {who} is seen for {seen} ms"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The faces in the wall of memories, in the order of the original's pictures.
const FACES: [usize; 8] = [50, 51, 52, 53, 49, 48, 47, 27];

/// Everybody before the wall, which has awoken.
fn wall() -> (Gate, Handle) {
    let mut c = turns::story(|c| c.journey.room == Place(108));
    c.journey.story.cathedral.wall = true;
    crate::gate::performance_check::rehearsal(c)
}

/// The same as a click on a face, for somebody who stands near enough.
fn touch(g: &mut Gate, h: &Handle, face: usize) -> Cue {
    use crate::gate::{SiteKind, prague::Visit};
    let to = Visit::Event(face);
    let at = |s: &crate::gate::Site| matches!(s.kind, SiteKind::Prague(v) if v == to);
    let site = g.sites.iter().position(at).unwrap();
    g.visit(h, site, to);
    g.story.talk.as_ref().unwrap().cue
}

/// A touch on a face shows it at once, in the original's own picture. From its first word on the
/// talk is filmed like every other.
#[test]
#[ignore = "A room of the separate VTM_DATA copy"]
fn a_touched_face_is_seen_at_once() {
    let (mut g, h) = wall();
    for (i, k) in FACES.into_iter().enumerate() {
        let cue = touch(&mut g, &h, k);
        let (id, face) = h
            .run(|r, _| (r.guid(k), r.world.things[k].position))
            .unwrap();
        let own = &g.story.originals;
        let script = own.script_of("FLS3_WallOfMemory").unwrap();
        assert_eq!(own.value_of(script, id), i as i32 + 1, "face {k}");
        let picture = format!("wall{}.ncp", i + 1);

        let (mut silent, mut now, mut ms, mut words) = (0, 0, 0, 0);
        while g.cinematic() && silent + words < 200_000 {
            let Some(t) = &g.story.talk else {
                frame(&mut g, &h, None);
                continue;
            };
            let line = t.line;
            (now, ms) = if line == now {
                (now, ms + STEP)
            } else {
                (line, 0)
            };
            let command = match t.waiting {
                true => Some(Action::Answer(0)),
                _ if line > 0 && ms > 900 => Some(Action::Advance),
                _ => None,
            };
            frame(&mut g, &h, command);
            let Some(t) = g.story.talk.as_ref().filter(|t| t.line == line) else {
                continue;
            };
            let track = g.story.track.as_deref();
            if line == 0 {
                silent += STEP;
                assert_eq!(track, Some(&*picture), "{cue:?} after {silent} ms");
                let (eye, to) = h
                    .run(|r, _| (r.camera.eye(), r.camera.basis().forward))
                    .unwrap();
                let way: [f32; 3] = std::array::from_fn(|n| face[n] - eye[n]);
                let far = way.iter().map(|d| d * d).sum::<f32>().sqrt();
                let ahead = (0..3).map(|n| way[n] * to[n]).sum::<f32>() / far;
                assert!(
                    far < 200. && ahead > 0.95,
                    "{cue:?} looks past the face, {far:.0} away, {ahead:.2} ahead"
                );
            } else {
                words += STEP;
                assert_eq!(track, None, "{cue:?} line {line}");
                let take = h.camera_do(|cam| cam.take()).flatten();
                assert!(
                    take.is_some(),
                    "{cue:?} line {line} {:?}",
                    t.delivered_node()
                );
            }
        }
        assert!(silent > 5_000 && words > 0, "{cue:?} {silent} {words}");
    }
    assert_eq!(g.campaign.journey.story.cathedral.memories, u8::MAX);
}

/// A face that has awoken hangs far out from its place in the wall. Every take of it shows the mouth
/// that speaks, and the near ones show it from the front.
#[test]
#[ignore = "A room of the separate VTM_DATA copy"]
fn a_face_from_the_wall_is_in_every_picture_of_it() {
    use vtm_game::camera::{ThingId, director::Kind};
    let (mut g, h) = wall();
    let (mut near, mut wrong) = (BTreeSet::new(), BTreeMap::new());
    for k in FACES {
        let cue = touch(&mut g, &h, k);
        let (mut all, mut now, mut ms) = (0, 0, 0);
        while g.cinematic() && all < 200_000 {
            all += STEP;
            // The whole first speech, and only the beginning of what the others say to it.
            let command = g.story.talk.as_ref().and_then(|t| {
                (now, ms) = if t.line == now {
                    (now, ms + STEP)
                } else {
                    (t.line, 0)
                };
                let goes_on = t.line > 1 && ms > 900;
                match t.waiting {
                    true => Some(Action::Answer(0)),
                    _ => goes_on.then_some(Action::Advance),
                }
            });
            stir(&h, k);
            frame(&mut g, &h, command);
            let take = h.camera_do(|cam| cam.take()).flatten();
            let Some((take, _)) = take.filter(|t| t.0.subject == ThingId(k as u32)) else {
                continue;
            };
            // How far beside the front of the face the lens stands, in degrees.
            let beside = h
                .run(|r, _| {
                    let (head, eye) = (r.bare_face(k).unwrap(), r.camera.eye());
                    let front = r.world.things[k].rotation[1];
                    let way = [eye[0] - head[0], eye[1] - head[1]];
                    let ahead = way[0] * front[0] + way[1] * front[1];
                    (ahead / way[0].hypot(way[1])).acos().to_degrees()
                })
                .unwrap();
            let single = matches!(
                take.kind,
                Kind::Medium | Kind::Close | Kind::Face | Kind::Eyes
            );
            if single {
                near.insert(k);
            }
            let at = jaw(&h, k);
            let seen = at.is_some_and(|[x, y]| x.abs() < 0.8 && (-0.6..0.9).contains(&y));
            if !seen || single && beside > 75. {
                let what = (format!("{cue:?}"), format!("{:?}", take.kind));
                wrong.entry(what).or_insert((at, beside));
            }
        }
    }
    assert!(near.len() >= 4, "only {near:?} are ever seen from near");
    assert!(wrong.is_empty(), "{wrong:#.2?}");
}

/// The original's own track opens each of the three meetings below the cathedral.
#[test]
#[ignore = "A room of the separate VTM_DATA copy"]
fn a_track_opens_the_meeting_with_vukodlak() {
    use crate::gate::performance_check::rehearsal;
    for cue in [Cue::FightVuk, Cue::OfferVuk, Cue::DrainVuk] {
        let (mut g, h) = rehearsal(turns::chapter(107).unwrap());
        g.start_talk(&h, cue);
        for _ in 0..90 {
            let line = g.story.talk.as_ref().map(|t| t.line);
            assert_eq!(line, Some(1), "{cue:?}");
            assert_eq!(g.story.track.as_deref(), Some("MeetVuk.ncp"), "{cue:?}");
            frame(&mut g, &h, None);
        }
    }
}
