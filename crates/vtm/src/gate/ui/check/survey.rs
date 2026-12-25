//! Runs the control and word checks over every window, filling and shape.
use super::{Finding, ink, known, regions, stage, words};
use crate::gate::*;
use stage::{Fill, SHAPES, Stage, WINDOWS};
use std::collections::BTreeMap;

/// Fault, by window and filling, with the shapes that show it.
pub(super) type Found = BTreeMap<(String, String), Vec<&'static str>>;

fn shape(stage: &mut Stage, shape: (&'static str, (u32, u32))) -> Found {
    let mut found = Found::new();
    for fill in [Fill::Plain, Fill::Full] {
        for &(name, window) in WINDOWS {
            let (mut g, _) = stage::open(window, shape.1, fill);
            let ink = stage.draw(&mut g, stage::AWAY);
            let mut all = regions::audit(&g.hud.regions().collect::<Vec<_>>(), &ink);
            all.extend(words::audit(name, &ink));
            for Finding(what) in all {
                let shapes = found.entry((name.into(), what)).or_default();
                if shapes.last() != Some(&shape.0) {
                    shapes.push(shape.0);
                }
            }
        }
    }
    found
}

/// All shapes side by side; each thread has its own fonts and record.
pub(super) fn run(stage: fn() -> Stage) -> Found {
    let mut all = Found::new();
    std::thread::scope(|s| {
        let work: Vec<_> = SHAPES
            .iter()
            .map(|&one| s.spawn(move || shape(&mut stage(), one)))
            .collect();
        for one in work {
            for (key, shapes) in one.join().expect("Every window draws") {
                all.entry(key).or_default().extend(shapes);
            }
        }
    });
    all
}

/// The cards that a window shows when the cursor rests on a control. The
/// ordinary run looks at two controls of each kind and at full windows only.
fn cards(stage: &mut Stage, part: usize, parts: usize, every: bool) -> Found {
    let mut found = Found::new();
    let all = [Fill::Plain, Fill::Full]
        .into_iter()
        .filter(|fill| every || *fill == Fill::Full)
        .flat_map(|fill| WINDOWS.iter().map(move |w| (fill, w)));
    for (fill, &(name, window)) in all.skip(part).step_by(parts) {
        let (mut g, _) = stage::open(window, SHAPES[0].1, fill);
        let ink = stage.draw(&mut g, stage::AWAY);
        let rest = words::audit(name, &ink);
        let below = |f: &str| {
            let mut words = ink.words.iter();
            f.ends_with(" is partly painted over")
                && words.any(|w| f.starts_with(&format!("\"{}\" ", w.text)))
        };
        let mut kinds = BTreeMap::new();
        let mut spots = Vec::new();
        for (r, a) in g.hud.regions().rev() {
            let n = kinds.entry(regions::kind(a)).or_insert(0);
            *n += 1;
            if every || *n <= 2 {
                spots.push(ink::middle(r));
            }
        }
        spots.sort_unstable();
        spots.dedup();
        for at in spots {
            g.hud.hover = None;
            let card = stage.draw(&mut g, at);
            // A card may cover what stood there before.
            for f in words::each(name, &card) {
                if !rest.contains(&f) && !below(&f.0) {
                    let key = (format!("card on {name}"), f.0);
                    found.entry(key).or_default().push(SHAPES[0].0);
                }
            }
        }
    }
    found
}

/// Every item in the details of the bag, and every piece on the bench.
fn goods(stage: &mut Stage, part: usize, parts: usize) -> Found {
    let mut found = Found::new();
    let (mut g, h) = stage::open(|_, _| {}, SHAPES[0].1, Fill::Full);
    g.phase = Phase::Explore;
    let mut look = |g: &mut Gate, name: String| {
        let ink = stage.draw(g, stage::AWAY);
        let mut all = regions::audit(&g.hud.regions().collect::<Vec<_>>(), &ink);
        all.extend(words::audit(&name, &ink));
        for Finding(what) in all {
            found
                .entry((name.clone(), what))
                .or_default()
                .push(SHAPES[0].0);
        }
    };
    g.panel = Panel::Inventory;
    for &i in Item::ALL.iter().skip(part).step_by(parts) {
        g.hud.details = Some(i);
        look(&mut g, format!("details {i:?}"));
    }
    g.panel = Panel::Jewels;
    g.hud.details = None;
    let marks: Vec<_> = g
        .campaign
        .bag
        .pieces
        .0
        .iter()
        .map(|p| (p.item, p.mark))
        .collect();
    for (i, mark) in marks.into_iter().skip(part).step_by(parts) {
        use bench::Edit::*;
        for step in [Select(mark), Compare, Trial, Triggers] {
            g.act(&h, Action::Bench(step));
            look(&mut g, format!("bench {i:?}"));
        }
    }
    found
}

/// All cards and goods, shared out over a few threads.
pub(super) fn cover(stage: fn() -> Stage, every: bool) -> Found {
    const PARTS: usize = 6;
    let mut all = Found::new();
    std::thread::scope(|s| {
        let work: Vec<_> = (0..PARTS)
            .map(|n| {
                s.spawn(move || {
                    let mut stage = stage();
                    let mut found = cards(&mut stage, n, PARTS, every);
                    found.extend(goods(&mut stage, n, PARTS));
                    found
                })
            })
            .collect();
        for one in work {
            for (key, shapes) in one.join().expect("Every card draws") {
                all.entry(key).or_insert(shapes);
            }
        }
    });
    all
}

#[test]
fn windows_keep_their_controls_and_words_in_order() {
    known::check(&run(Stage::bare), false, "");
}
#[test]
fn cards_and_goods_keep_their_words_in_order() {
    known::check(&cover(Stage::bare, false), false, "card");
}
#[test]
#[ignore = "Draws with the fonts and pictures in VTM_DATA"]
fn installed_windows_keep_their_controls_and_words_in_order() {
    known::check(&run(Stage::installed), true, "");
}
#[test]
#[ignore = "Draws with the fonts and pictures in VTM_DATA"]
fn installed_cards_and_goods_keep_their_words_in_order() {
    known::check(&cover(Stage::installed, true), true, "card");
}
