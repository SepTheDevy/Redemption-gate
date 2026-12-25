//! Can every text be read on the surface it stands on, and how tall is it.
use super::{
    Finding,
    ink::Ink,
    ink::Word,
    known,
    stage::{self, Fill, Stage, WINDOWS},
    survey::Found,
};
use crate::gate::canvas::{DISPLAY, EDGE, RIM, RUBY, SEA, TITLE};

/// The lightest marble that covers more than a hundredth of a panel.
const MARBLE: [f32; 3] = [42., 41., 53.];
/// Colours for lines, bars and grounds. No text may carry them.
const NEVER: [(&str, u32); 3] = [("SEA", SEA), ("RUBY", RUBY), ("EDGE", EDGE)];
const BODY_NEEDS: f32 = 4.5;
const TITLE_NEEDS: f32 = 3.;

fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|bit| (c >> bit & 255) as f32)
}
fn light(c: [f32; 3]) -> f32 {
    let [r, g, b] = c.map(|v| {
        let v = v / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// The contrast of WCAG 2, from 1 to 21.
pub(super) fn ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// A text over the world or a see-through ground counts as if on marble.
fn reached(w: &Word) -> f32 {
    ratio(channels(w.color), w.ground.unwrap_or(MARBLE))
}
fn audit(ink: &Ink) -> Vec<Finding> {
    let mut out = Vec::new();
    for (n, w) in ink.words.iter().enumerate().filter(|w| w.1.inked > 0) {
        // The dark copy that is written just before a title, as its shadow.
        if ink.words.get(n + 1).is_some_and(|next| next.text == w.text) {
            continue;
        }
        if let Some((name, _)) = NEVER.iter().find(|n| n.1 == w.color) {
            out.push(Finding(format!("text in {name}")));
            continue;
        }
        let (kind, needs) = match w.font {
            TITLE | DISPLAY => ("title", TITLE_NEEDS),
            _ => ("body", BODY_NEEDS),
        };
        let got = reached(w);
        if got < needs {
            println!("{got:.1} {:08x} on {:?} \"{}\"", w.color, w.ground, w.text);
            let line = Finding(format!("{kind} text {:06x} is faint", w.color & 0xffffff));
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}
/// Paints every full window once at 1280x720 and looks at each text.
fn run(stage: fn() -> Stage) -> Found {
    const PARTS: usize = 6;
    let part = |n: usize| {
        let mut stage = stage();
        let mut found = Found::new();
        for (name, window) in WINDOWS.iter().skip(n).step_by(PARTS) {
            let (mut g, _) = stage::open(*window, (1280, 720), Fill::Full);
            let ink = stage.draw(&mut g, stage::AWAY);
            for Finding(what) in audit(&ink) {
                found
                    .entry((format!("colours of {name}"), what))
                    .or_insert(vec!["1280x720"]);
            }
        }
        found
    };
    std::thread::scope(|s| {
        let work: Vec<_> = (0..PARTS).map(|n| s.spawn(move || part(n))).collect();
        work.into_iter()
            .flat_map(|w| w.join().expect("Every window paints"))
            .collect()
    })
}

#[test]
fn faint_text_and_line_colours_are_found() {
    let told = |color, ground: Option<u32>| {
        super::ink::sheet(40, 20);
        super::ink::stone([0, 0, 40, 20]);
        if let Some(ground) = ground {
            super::ink::fill([0, 0, 40, 20], ground);
        }
        super::ink::write("word", color, 1);
        super::ink::letter([9., 9., 5., 5.]);
        super::ink::wrote();
        audit(&Ink::take())
            .into_iter()
            .map(|f| f.0)
            .collect::<Vec<_>>()
    };
    assert!(told(!0, None).is_empty());
    assert_eq!(told(!0, Some(0xffc8_c8c8)), ["body text ffffff is faint"]);
    assert_eq!(told(RIM, Some(0xff2a_2935)), ["body text 8e8d9d is faint"]);
    assert_eq!(told(EDGE, None), ["text in EDGE"]);
}
#[test]
fn texts_stand_out_from_their_ground() {
    known::check(&run(Stage::bare), false, "colours");
}
#[test]
#[ignore = "Draws with the fonts and pictures in VTM_DATA"]
fn installed_texts_stand_out_from_their_ground() {
    known::check(&run(Stage::installed), true, "colours");
}
#[test]
fn line_colours_are_too_dark_for_text_and_the_rim_is_not_for_small_print() {
    for (name, c) in NEVER {
        assert!(ratio(channels(c), MARBLE) < TITLE_NEEDS, "{name}");
    }
    let rim = ratio(channels(RIM), MARBLE);
    assert!((TITLE_NEEDS..BODY_NEEDS).contains(&rim), "{rim}");
    assert!((ratio([0.; 3], [255.; 3]) - 21.).abs() < 0.01);
}
