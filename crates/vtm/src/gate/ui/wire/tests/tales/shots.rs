//! Pictures of the journal, the log, the map and talks, and their shapes.
use super::super::album::{Shot, album, fits};
use super::super::sheet::road;
use super::talk::*;
use super::*;
use crate::gate::{story::notes::MarkKind, ui::look::words};

/// Answers and a line as long as the chronicle ever writes them.
fn long_talk(t: &mut Table) {
    asking(t);
    if let Some(talk) = t.g.story.talk.as_mut() {
        talk.text = "Christof, you have come far, and the night is not over yet. \
                     If you go down into the mines again, nobody will follow you. \
                     What will you tell the others when they ask where you were?"
            .into();
        talk.choices = [
            "I stay with her until the sun has passed, whatever it costs me.",
            "I leave. There is work to be done in the old town tonight.",
            "Tell me first what you know about the Archbishop and his knights.",
        ]
        .map(String::from)
        .to_vec();
    }
    t.frame();
    t.frame();
}
fn speaking(t: &mut Table) {
    asking(t);
    t.wait(450);
    t.key(Dik(2));
    t.wait(450);
}
fn set_up(t: &mut Table) {
    units_hand(t);
    t.g.ui.wire.probe = None;
    t.g.hud.zones.clear();
    see_all(t);
}
fn page(t: &mut Table, n: u8) {
    set_up(t);
    far(t);
    t.click(Id::Page(Win::Journal, n));
    t.wait(450);
}
fn a_map(t: &mut Table) {
    set_up(t);
    t.key(Dik::M);
    t.wait(400);
}

const SHOTS: &[Shot] = &[
    ("goals", "world", Fill::Full, |t| page(t, GOALS)),
    ("people", "world", Fill::Full, |t| page(t, PEOPLE)),
    ("clues", "world", Fill::Full, |t| page(t, CLUES)),
    ("clues-road", "world", Fill::Full, |t| {
        road(&mut t.g);
        page(t, CLUES);
        let own = journal(t).listed().find(|e| e.title == "Humanity");
        let id = own.expect("Humanity has an entry").id.clone();
        t.click(row_of(t, &id));
        t.wait(450);
    }),
    ("clues-empty", "world", Fill::Plain, |t| {
        units_hand(t);
        t.g.ui.wire.probe = None;
        t.key(Dik::J);
        t.wait(450);
        t.click(Id::Page(Win::Journal, CLUES));
    }),
    ("log", "world", Fill::Full, |t| {
        set_up(t);
        fill_log(t, 40);
        page(t, LOG);
        let first = *lines(t).first().expect("the log has a line");
        t.click(Id::Row(List::Lines, first));
    }),
    ("log-empty", "world", Fill::Plain, |t| {
        units_hand(t);
        t.g.ui.wire.probe = None;
        t.key(Dik::J);
        t.wait(450);
        t.click(Id::Page(Win::Journal, LOG));
    }),
    ("map", "world", Fill::Full, a_map),
    ("map-marks", "world", Fill::Full, |t| {
        a_map(t);
        let level = t.g.campaign.scene().0.to_ascii_lowercase();
        let level = level.trim_end_matches(".nil").to_owned();
        for (i, name) in ["Mark 1", "The chest behind the old waterwheel"]
            .iter()
            .enumerate()
        {
            let [x, y, z] = t.g.units[0].at;
            let at = [x + 300. * i as f32 - 150., y + 150., z];
            let kind = if i == 0 {
                MarkKind::Note
            } else {
                MarkKind::Loot
            };
            let _ = t.g.campaign.notes.mark(&level, name, at, kind);
        }
        t.wait(450);
    }),
    ("talk", "world", Fill::Full, |t| {
        set_up(t);
        asking(t);
        t.wait(450);
        t.over(answer(1));
        t.wait(700);
    }),
    ("talk-long", "world", Fill::Full, |t| {
        set_up(t);
        long_talk(t);
        t.wait(450);
    }),
    ("talk-heart", "world", Fill::Full, |t| {
        set_up(t);
        tempted(t);
        t.wait(450);
        t.over(answer(0));
        t.wait(700);
    }),
    ("talk-line", "world", Fill::Full, |t| {
        set_up(t);
        speaking(t);
    }),
    ("talk-back", "world", Fill::Full, |t| {
        set_up(t);
        speaking(t);
        t.key(Dik::SPACE);
        t.wait(100);
        t.click(BACK);
    }),
    ("talk-pause", "world", Fill::Full, |t| {
        set_up(t);
        asking(t);
        if let Some(talk) = t.g.story.talk.as_mut() {
            (talk.delay, talk.waiting) = (true, false);
            talk.choices.clear();
            talk.timer = 60_000;
        }
        t.wait(100);
    }),
];

#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
/// The talk stands in no window: what it can be hit at and what it says
/// stays inside the picture and is never cut without dots.
#[test]
fn a_talk_fits_every_picture() {
    let talks: [fn(&mut Table); 4] = [
        |t| {
            long_talk(t);
            t.wait(450);
        },
        |t| speaking(t),
        |t| {
            speaking(t);
            t.click(BACK);
        },
        |t| {
            long_talk(t);
            t.wait(450);
            t.over(answer(0));
            t.wheel(-20.);
            t.wait(600);
        },
    ];
    let mut faults = vec![];
    for (n, hand) in talks.into_iter().enumerate() {
        for (pixels, size) in [
            ((1920, 1080), 100),
            ((1280, 720), 100),
            ((1280, 960), 100),
            ((2560, 720), 100),
            ((1920, 1080), 80),
            ((1920, 1080), 200),
            ((2560, 1440), 200),
            ((1280, 720), 200),
        ] {
            let mut t = Table::shaped("world", Fill::Full, (pixels, size), |_| {});
            units_hand(&mut t);
            t.g.ui.wire.probe = None;
            t.frame();
            hand(&mut t);
            t.wait(450);
            if n == 2 && !there(&t, SHUT) {
                faults.push(format!("talk {n} at {pixels:?} {size}: no history"));
            }
            let said = words::listen(|| t.frame());
            let at = format!("talk {n} at {pixels:?} {size}");
            let [w, h] = [pixels.0 as f32, pixels.1 as f32];
            for s in t.g.ui.spots.iter().filter(|s| s.on == Surface::Screen) {
                let [x, y, a, b] = s.rect;
                if x < -1. || y < -1. || x + a > w + 1. || y + b > h + 1. {
                    faults.push(format!("{at}: {:?} {:?} outside", s.id, s.rect));
                }
            }
            for s in said.iter().filter(|s| s.on == Surface::Screen && !s.dark) {
                let dots = s.shown.ends_with('…') || s.shown.ends_with("...");
                if s.shown != s.whole && !dots {
                    faults.push(format!("{at}: \"{}\" is cut", s.shown));
                }
                let [x, y, a, b] = s.rect;
                if !s.clipped && (x < -1. || y < -1. || x + a > w + 1. || y + b > h + 1.) {
                    faults.push(format!("{at}: \"{}\" {:?} outside", s.shown, s.rect));
                }
            }
            // Every answer can be reached: by the pointer, or by turning to it.
            if n == 0 {
                let rows = t.g.ui.spots.iter();
                let rows = rows.filter(|s| matches!(s.id, Id::Row(List::Answers, _)));
                if rows.count() == 0 {
                    faults.push(format!("{at}: no answer can be hit"));
                }
            }
        }
    }
    let count = faults.len();
    faults.truncate(20);
    assert!(count == 0, "{count} faults, the first: {faults:#?}");
}

/// Time of one picture of the game, with and without each of the windows, at
/// 2560x1600: the game's part (the looking included) and the drawing.
#[test]
#[ignore = "Measures time; run it alone with VOPT=2"]
fn time_of_a_picture() {
    type Open = fn(&mut Table);
    let cases: [(&str, Open); 7] = [
        ("nothing open", |_| {}),
        ("goals", |t| page(t, GOALS)),
        ("log of 5000 lines", |t| {
            fill_log(t, 5000);
            page(t, LOG);
        }),
        ("map", |t| {
            a_map(t);
            t.wait(900);
        }),
        ("talk with answers", |t| {
            long_talk(t);
            t.wait(450);
        }),
        ("talk, one line", speaking),
        ("talk, what was said", |t| {
            speaking(t);
            t.click(BACK);
        }),
    ];
    for (name, open) in cases {
        let mut t = Table::shaped("world", Fill::Full, ((2560, 1600), 100), |_| {});
        set_up(&mut t);
        open(&mut t);
        t.wait(1000);
        let mut best = [f64::MAX; 2];
        for _ in 0..200 {
            t.now += FRAME;
            t.g.clock(t.now);
            let from = std::time::Instant::now();
            t.g.update(&t.h, &mut t.input, FRAME);
            let game = from.elapsed().as_secs_f64() * 1e3;
            t.see();
            let whole = from.elapsed().as_secs_f64() * 1e3;
            for (b, n) in best.iter_mut().zip([game, whole - game]) {
                *b = b.min(n);
            }
        }
        let [game, drawn] = best;
        println!("{name}: game {game:.3} ms, drawing {drawn:.3} ms");
    }
}
