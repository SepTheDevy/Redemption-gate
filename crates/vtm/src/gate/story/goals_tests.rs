use super::*;
use chronicle::{Commission, Ending, Fragment, Shem, Story};
use ui::check::stage::Stage;

type Turn = (&'static str, fn(&mut Story));
/// The story from the Embrace to its end, one goal after the other.
const ROAD: &[Turn] = &[
    ("The Embrace", |_| {}),
    ("The fragment of Nod", |s| {
        (s.joined, s.coffin, s.fed) = (true, true, true)
    }),
    ("Anezka", |s| {
        let a = &mut s.abbey;
        (a.hill, a.mission, a.catacombs, a.key, a.skull) = (true, true, true, true, true);
        (a.challenged, a.read, a.returned) = (true, true, true);
        a.fragment = Fragment::Delivered;
    }),
    ("The golem", |s| {
        s.city.visited = true;
        s.city.warning = serde_json::from_value("AtOnce".into()).unwrap();
    }),
    ("Ecaterina’s vitae", |s| {
        (s.north.met, s.north.blessing, s.north.shem) = (true, true, Shem::Garinol);
    }),
    ("Josef’s tunnels", |s| {
        (s.court.met_josef, s.court.progress) = (true, Commission::Delivered);
    }),
    ("The Tremere chantry", |s| {
        let t = &mut s.tunnels;
        (t.met, t.mercy, t.arm, t.reported) = (true, true, true, true);
    }),
    ("The road to Vienna", |s| {
        let a = &mut s.chantry;
        (a.entered, a.prisoners, a.erik, a.challenged, a.done) = (true, true, true, true, true);
    }),
    ("The Ringstrasse", |s| {
        let d = &mut s.departure;
        (d.ready, d.abandoned, d.farewell, d.crossed) = (true, true, true, true);
    }),
    ("Orsi’s reception", |s| s.vienna.invited = true),
    ("The clock tower", |s| {
        let v = &mut s.vienna;
        (v.arrived, v.met, v.mission) = (true, true, true);
    }),
    ("Luther Black", |s| {
        (s.tower.sunrise, s.tower.met) = (true, true)
    }),
    ("The betrayal", |s| {
        (s.tower.glass, s.tower.dead) = (true, true)
    }),
    ("Escape the Teutonic base", |s| s.tower.captured = true),
    ("The Order of Hermes", |s| {
        (s.prison.orsi, s.prison.amulet, s.prison.escaped) = (true, true, true);
    }),
    ("The Arcanulum", |s| {
        (s.hex.met, s.hex.accepted) = (true, true)
    }),
    ("Etrius’s journal", |s| {
        (s.hex.arrived, s.hex.found, s.hex.virstania) = (true, 7, true);
        (s.hex.inlaid, s.hex.chamber) = (7, true);
    }),
    ("Bring the journal to Orvus", |s| {
        (s.hex.duel, s.hex.fled, s.hex.journal) = (true, true, true);
    }),
    ("Return to Prague", |s| s.hex.reported = true),
    ("Find Ecaterina", |s| s.vienna.home = true),
    ("Vyšehrad Castle", |s| s.council = true),
    ("Escape the Society", |s| {
        s.castle.fallen = true;
        let old = serde_json::json!({"version": 1, "companions": [], "pack": inventory::Bag::default(),
            "stash": vec![0; Item::ALL.len()], "first": false});
        s.legacy = serde_json::from_value(old).unwrap();
    }),
    ("Trace the shipments", |s| {
        let a = &mut s.society;
        (a.basement, a.father, a.spilled, a.exposed) = (true, true, true, true);
    }),
    ("Find Lucretia’s heart", |s| {
        (s.london.pink, s.london.otto) = (true, true);
        s.london.curio = serde_json::from_str("\"Alone\"").unwrap();
        (s.temple.meeting, s.temple.met, s.temple.heart) = (Some(1), true, true);
    }),
    ("Return the heart", |s| s.heart.found = true),
    ("Lucretia’s last form", |s| s.heart.barter = true),
    ("Board the St. Magdelena", |s| s.heart.free = true),
    ("The St. Magdelena", |s| s.voyage.boarded = true),
    ("Find the shipment", |s| s.voyage.arrived = true),
    ("Warehouse access codes", |s| s.ny.george = true),
    ("The transponder", |s| {
        (s.ny.samuel, s.ny.hank, s.ny.emelia, s.sewer.device) = (true, true, true, true);
    }),
    ("Return to Dev Null", |s| s.sewer.attached = true),
    ("The Giovanni shipment", |s| s.sewer.codes = true),
    ("Orsi’s shipment", |s| {
        let w = &mut s.warehouse;
        (w.entered, w.thorne, w.answer, w.exposed, w.ledger) = (true, true, 1, true, true);
    }),
    ("Alexandra", |s| {
        (s.factory.fred, s.factory.palette) = (true, true)
    }),
    ("Orsi’s factory", |s| {
        (s.factory.met, s.factory.easel) = (true, true)
    }),
    ("Find Orsi", |s| {
        (s.factory.permit, s.factory.inside) = (true, true)
    }),
    ("The Cathedral", |s| {
        (s.factory.tossed, s.factory.answer) = (true, 1)
    }),
    ("Wall of Memory", |s| {
        (s.cathedral.libussa, s.cathedral.duel, s.cathedral.fell) = (true, true, true);
    }),
    ("The Cathedral", |s| {
        (s.cathedral.help, s.cathedral.memories) = (true, u8::MAX)
    }),
    ("Chronicle complete", |s| {
        s.cathedral.ending = Some(Ending::Redemption)
    }),
];
/// Every state of the story after the Embrace.
fn walk(mut each: impl FnMut(&str, &mut Campaign)) {
    let mut c = Campaign::starting(false, false, Level::Standard);
    c.journey.night.defeated.extend([62, 63]);
    c.journey.oath = Some(true);
    c.journey.saint_jude = true;
    c.floors[2].defeated.push(43);
    c.journey.reported = true;
    c.journey.watch.locket = true;
    c.journey.room = Room::Refuge;
    assert!(c.embrace());
    c.journey.room = Room::Place(12);
    for (name, turn) in ROAD {
        turn(&mut c.journey.story);
        assert_eq!(c.journey.story.quest_name(), *name);
        each(name, &mut c);
    }
}
fn words(e: &Entry) -> String {
    let words: Vec<_> = e
        .text
        .iter()
        .map(|b| match b {
            Block::Head(h) => *h,
            Block::Line(l) => l.as_str(),
        })
        .collect();
    words.join("\n")
}
fn of(c: &Campaign, section: Section) -> Vec<Entry> {
    entries(c)
        .into_iter()
        .filter(|e| e.section == section)
        .collect()
}

#[test]
fn every_name_of_a_goal_has_its_chapter() {
    let mut names: Vec<_> = ROAD.iter().map(|r| r.0).collect();
    names.dedup();
    // The Cathedral goes on after the Wall of Memory.
    names.remove(names.iter().rposition(|n| *n == "The Cathedral").unwrap());
    let known: Vec<_> = QUESTS.iter().map(|q| q.name).collect();
    assert_eq!(names, known);
    // A new name in the rules has to come here too.
    for (file, start) in [
        (include_str!("../chronicle.rs"), "fn quest_name"),
        (include_str!("../chronicle/vienna.rs"), "fn vienna_quest"),
        (include_str!("../chronicle/tower.rs"), "fn title"),
        (include_str!("../chronicle/hex.rs"), "fn title"),
    ] {
        let body = file.split_once(start).unwrap().1;
        let body = body.split_once("\n    }").unwrap().0;
        let quoted: Vec<_> = body.split('"').skip(1).step_by(2).collect();
        assert!(!quoted.is_empty());
        for name in quoted {
            assert!(known.contains(&name), "{name}");
        }
    }
}
/// The merchants get new goods whenever the number changes.
#[test]
fn the_number_of_the_finished_goals_changes_with_each_of_them_alone() {
    let mut before: Option<(Vec<&str>, u16)> = None;
    let mut deliveries = 0;
    walk(|name, c| {
        let goals = of(c, Section::Goals).into_iter().filter(|e| e.done);
        let done: Vec<_> = goals.map(|e| e.title).collect();
        let n = finished(c);
        if let Some((old, m)) = &before {
            assert_eq!(*old == done, *m == n, "{name}");
            deliveries += usize::from(*m != n);
        }
        // Neither a walk nor the bags have to do with it.
        let mut other = c.clone();
        other.journey.room = Room::Place(16);
        other.bag.add(Item::Arrow, 8);
        assert_eq!(finished(&other), n, "{name}");
        before = Some((done, n));
    });
    assert!(deliveries >= 30, "{deliveries}");
}
#[test]
fn every_chapter_has_its_open_goal_and_keeps_the_past() {
    let mut before: Vec<&str> = vec![];
    walk(|name, c| {
        let goals = of(c, Section::Goals);
        let over = c.journey.story.cathedral.ending.is_some();
        let open: Vec<_> = goals.iter().filter(|e| !e.done).map(|e| e.title).collect();
        let expected: &[&str] = match name {
            // The night in the Cathedral goes on below it.
            "Wall of Memory" => &["Wall of Memory", "The Cathedral"],
            _ if over => &[],
            _ => &[name],
        };
        assert_eq!(open, expected);
        if !over {
            let e = &goals[0];
            assert_eq!(e.title, name, "the open goal comes first");
            assert!(words(e).contains(c.objective()), "{name}");
            assert_eq!(e.place, Some(Place::Objective));
        }
        let lost = before
            .iter()
            .find(|t| !goals.iter().any(|e| e.title == **t));
        assert_eq!(lost, None, "{name}");
        before = goals.iter().map(|e| e.title).collect();
        assert!(
            goals
                .iter()
                .all(|e| !e.text.is_empty() && (!e.done || e.place.is_none()))
        );
        let mut ids: Vec<_> = entries(c).into_iter().map(|e| e.id).collect();
        ids.sort();
        let all = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), all, "{name}");
        // What the old window called the object of the chapter.
        if let Some((_, thing, note)) = c.journey.story.quest_object() {
            let clue = of(c, Section::Clues).into_iter().find(|e| e.title == thing);
            assert!(words(&clue.expect(thing)).contains(note), "{thing}");
        }
    });
}
/// The old window goes on asking for what is done.
const RETOLD: &[(&str, &str)] = &[
    (
        "Take up the sword and save Anezka",
        "You took up the sword and saved Anezka.",
    ),
    ("Speak to Anezka", "You spoke to Anezka."),
    (
        "Old Town / East Gate",
        "You left through the East Gate of Old Town.",
    ),
    ("Old Town", "You left through the East Gate of Old Town."),
    (
        "Return to Unorna for remedies",
        "Unorna sells remedies in Golden Lane.",
    ),
    (
        "Find Jiri at the smithy and trade for armor",
        "Jiri trades in armour.",
    ),
    (
        "Find Jiri at the smithy and trade for armor",
        "Find Jiri at the smithy and trade for armour.",
    ),
    (
        "Come back to Anezka if you are hurt",
        "Anezka heals you at the convent.",
    ),
    (
        "Visit Anezka after speaking with Geza",
        "The Embrace came before you could return.",
    ),
    (
        "Take the road to St. Thomas from Old Town",
        "The Embrace came before your report.",
    ),
    (
        "0 / 12 teal finds",
        "0 of 12 for hands, neck and ring found.",
    ),
    ("Hands, neck and ring", "for hands, neck and ring found."),
    ("0 / 31 defeated", "0 of 31 foes defeated"),
    ("0 / 27 defeated", "0 of 27 foes defeated"),
    ("0 / 1 defeated", "0 of 1 foe defeated"),
    ("0 caches and finds", "0 finds opened."),
];
/// The journal window of today is drawn, and every piece of its text has to
/// be in the new entries. `more` are the headings and buttons around it.
/// Returns what is missing.
fn lost(name: &str, c: &Campaign, stage: &mut Stage, more: &[&str]) -> Vec<String> {
    let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
    g.campaign = serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap();
    g.panel = Panel::Journal;
    let plain = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let all = g.journal_entries();
    let new: Vec<_> = all
        .iter()
        .map(|e| plain(&format!("{}\n{}\n{}", e.chapter, e.title, words(e))))
        .collect();
    let new = new.join("\n");
    let ink = stage.draw(&mut g, ui::check::stage::AWAY);
    let page = |w: &ui::check::ink::Word| {
        let [x, y, right, bottom] = w.span;
        x >= 112 && right <= 1168 && y >= 126 && bottom <= 626
    };
    let old: Vec<_> = ink.words.iter().filter(|w| page(w)).collect();
    assert!(old.len() > 8, "{name}: the old window is empty");
    // The button to the training says how much there is to spend.
    let purse = format!("{} XP", c.available_xp());
    let told = |piece: &str| {
        let piece = piece.trim_end_matches(['.', '…']);
        // What is done is told as done.
        if (RETOLD.iter()).any(|(old, now)| *old == piece && new.contains(now)) {
            return true;
        }
        new.contains(piece) || piece == "/" || piece == purse || more.contains(&piece)
    };
    old.iter()
        .flat_map(|w| w.text.split("  ").map(plain))
        .filter(|piece| !told(piece))
        .map(|piece| format!("{name}: {piece}"))
        .collect()
}
#[test]
fn every_word_of_the_old_window_is_in_the_new_journal() {
    let mut stage = Stage::bare();
    let mut gone = vec![];
    walk(|name, c| {
        // The old window goes on asking for the last fight after the end.
        let over = c.journey.story.cathedral.ending.is_some();
        let goal = c.objective().trim_end_matches('.');
        let more = if over { goal } else { "" };
        gone.extend(lost(name, c, &mut stage, &[more]));
    });
    let more = [
        "Before the descent",
        "The return to Prague",
        "The convent",
        "Open map",
        "Follow objective",
        // Only a heading. The three levels are told one by one.
        "Silver Mines III",
        // Only a heading too. Its line stands with the smithy.
        "Convent",
        "Training",
        "Dark Ages",
        "View and change all keybindings",
        // The new journal calls them by today's words: fight, moves and bag.
        "Combat",
        "Maneuvers",
        "Inventory",
    ];
    // Nobody can go on an errand before the talk with Anezka.
    let mut early = more.to_vec();
    early.extend([
        "Find Jiri at the smithy and trade for armor",
        "Four Stags Inn",
        "Speak to the innkeeper",
        "Golden Lane",
        "Cross Judith Bridge to reach the apothecary",
        "Come back to Anezka if you are hurt",
    ]);
    let mut c = Campaign::starting(false, false, Level::Standard).opening();
    gone.extend(lost("night", &c, &mut stage, &early));
    c.journey.night.defeated.extend([62, 63]);
    gone.extend(lost("saved", &c, &mut stage, &early));
    c.journey.oath = Some(false);
    let mut look = |name, c: &Campaign| gone.extend(lost(name, c, &mut stage, &more));
    look("oath", &c);
    (c.journey.inn, c.journey.golden) = (true, true);
    look("inn", &c);
    c.journey.unorna = true;
    look("remedies", &c);
    c.journey.guards = true;
    look("gate", &c);
    let mut mines = Campaign::default().with_finds(3);
    look("expedition", &mines);
    mines.lever = true;
    look("lever", &mines);
    c.floors[2].defeated.push(43);
    c.journey.saint_jude = true;
    c.journey.room = Room::OldTown;
    look("home", &c);
    c.journey.reported = true;
    look("report", &c);
    c.journey.watch.reunion = true;
    c.journey.watch.sworn = true;
    c.journey.watch.street.defeated.push(1);
    look("watch", &c);
    (c.journey.watch.heard, c.journey.watch.locket) = (true, true);
    look("sisters", &c);
    assert!(gone.is_empty(), "{gone:#?}");
}
#[test]
fn everybody_and_everything_is_found_on_the_way() {
    let mut people: Vec<&str> = vec![];
    let mut clues: Vec<&str> = vec![];
    walk(|name, c| {
        for e in entries(c) {
            let list = match e.section {
                Section::People => &mut people,
                Section::Clues => &mut clues,
                _ => continue,
            };
            if !list.contains(&e.title) {
                list.push(e.title);
            }
            assert!(!words(&e).is_empty() && !e.chapter.is_empty(), "{name}");
        }
    });
    // Two people belong to the errands before the mines and need no meeting.
    let missing: Vec<_> = PEOPLE
        .iter()
        .filter(|p| !people.contains(&p.0))
        .map(|p| p.0)
        .collect();
    assert_eq!(missing, ["Jiri", "Unorna"]);
    let missing: Vec<_> = CLUES
        .iter()
        .filter(|p| !clues.contains(&p.0))
        .map(|p| p.0)
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}
#[test]
fn nobody_is_named_before_the_meeting() {
    let c = Campaign::starting(false, false, Level::Standard);
    assert!(of(&c, Section::People).is_empty() && of(&c, Section::Clues).is_empty());
    walk(|name, c| {
        if name == "The Embrace" {
            let known: Vec<_> = of(c, Section::People).iter().map(|e| e.title).collect();
            assert_eq!(
                known,
                ["Wilhem", "Ecaterina", "Ahzra", "Archbishop Geza", "Anezka"]
            );
        }
    });
}
#[test]
fn an_entry_is_new_until_it_is_read_and_after_it_changed() {
    let mut c = Campaign::with_wilhem();
    c.notes = Notes::started();
    let id = entries(&c)[0].id.clone();
    assert!(entries(&c)[0].new && unread(&c) > 0);
    read(&mut c, &id);
    assert!(!entries(&c)[0].new);
    c = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert!(!entries(&c)[0].new, "the save remembers");
    read_all(&mut c);
    assert_eq!(unread(&c), 0);
    c.journey.story.north.met = true;
    let news: Vec<_> = entries(&c)
        .into_iter()
        .filter(|e| e.new)
        .map(|e| e.title)
        .collect();
    assert_eq!(news, ["Mendel"]);
}
#[test]
fn an_old_save_begins_its_notes_with_the_first_level() {
    let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
    g.campaign = Campaign::with_wilhem();
    assert!(!g.campaign.notes.begun());
    let _ = g.begin_scene(std::path::Path::new(""), false);
    assert!(g.campaign.notes.begun());
    assert_eq!(unread(&g.campaign), 0);
}
#[test]
fn what_an_old_save_knows_is_not_news() {
    let mut c = Campaign::with_wilhem();
    assert_eq!(unread(&c), 0);
    begin(&mut c);
    assert_eq!(unread(&c), 0);
    c.journey.story.north.met = true;
    assert!(unread(&c) > 0);
}
#[test]
fn finished_goals_can_be_hidden() {
    walk(|name, c| {
        let all = entries(c);
        assert_eq!(shown(&all, false).count(), all.len());
        assert!(shown(&all, true).all(|e| !e.done), "{name}");
    });
}
/// The old window of the mortal nights, line by line.
#[test]
fn the_first_nights_keep_every_line() {
    let mut c = Campaign::starting(false, false, Level::Standard).opening();
    let titles = |c: &Campaign| {
        let open = of(c, Section::Goals).into_iter().filter(|e| !e.done);
        open.map(|e| e.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(&c), ["The night attack"]);
    c.journey.night.defeated.extend([62, 63]);
    assert_eq!(titles(&c), ["At the convent"]);
    c.journey.oath = Some(false);
    assert_eq!(
        titles(&c),
        [
            "Cross Prague",
            "The smithy",
            "Four Stags Inn",
            "Golden Lane"
        ]
    );
    let text: String = of(&c, Section::Goals).iter().map(words).collect();
    for line in [
        "Humanity -1, 5 XP",
        "Speak to the innkeeper.",
        "Cross Judith Bridge to reach the apothecary.",
        "Find Jiri at the smithy and trade for armour.",
        "You took up the sword and saved Anezka.",
    ] {
        assert!(text.contains(line), "{line}");
    }
    c.journey.guards = true;
    assert!(titles(&c).contains(&"The Silver Mines"));
}
#[test]
fn an_expedition_shows_only_the_mines() {
    let mut c = Campaign::default().with_finds(3);
    c.floors[0].defeated.extend([1, 2]);
    let goals = of(&c, Section::Goals);
    assert_eq!(goals.len(), 1);
    let text = words(&goals[0]);
    for line in [
        "2 of 31 foes defeated in 0 fights. 0 finds opened.",
        "of 12 for hands, neck and ring found.",
        "Find the lever near the waterwheel on level II.",
        "Search the chest by the crypt entrance for a blessed blade.",
        "Use holy water or stake Ahzra through the heart.",
        c.objective(),
    ] {
        assert!(text.contains(line), "{line}");
    }
}
#[test]
fn the_notes_tell_all_that_the_old_window_told() {
    let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Full);
    g.campaign.journey.story.joined = true;
    let all = g.journal_entries();
    let text: String = all
        .iter()
        .filter(|e| e.section == Section::Notes)
        .map(words)
        .collect();
    for line in [
        "Humanity ",
        "Willpower ",
        " per turn",
        "Only blood can heal you now.",
        "Learn at the sarcophagus in the haven.",
        "Each further defense in a round rolls one less die.",
        ": Camera",
    ] {
        assert!(text.contains(line), "{line}");
    }
    assert!(
        all.iter()
            .filter(|e| e.section == Section::Notes)
            .all(|e| !e.new)
    );
}
/// A badge may ask for the number of new entries with every picture.
#[test]
fn the_journal_costs_little_at_the_end_of_the_road() {
    let mut last = Campaign::default();
    walk(|_, c| last = c.clone());
    read_all(&mut last);
    let (mut g, _) = ui::check::stage::scene(ui::check::stage::Fill::Plain);
    g.campaign = last;
    let count = quickest(|| assert_eq!(unread(std::hint::black_box(&g.campaign)), 0));
    let all = quickest(|| assert!(g.journal_entries().len() > 40));
    println!("journal: {count:?} for the number of new entries, {all:?} for all");
    assert!(all < std::time::Duration::from_millis(2), "{all:?}");
}
#[test]
fn the_words_are_plain() {
    walk(|_, c| {
        for e in entries(c) {
            let text = words(&e);
            assert!(!text.contains(['!', '—', '–']), "{}: {text}", e.title);
        }
    });
}
