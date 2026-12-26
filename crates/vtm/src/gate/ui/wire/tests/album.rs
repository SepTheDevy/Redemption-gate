//! Windows under the real hand, for every part that has one: painted into files
//! to look at them, and checked at every shape and size.
use super::*;
use crate::gate::ui::{
    look::words::{self, Said},
    spot::Rect,
};

/// The picture in pixels and the size of the interface in percent.
pub(super) type Shape = ((u32, u32), u32);
/// Where a window is painted.
const PAINTED: [Shape; 4] = [
    ((1920, 1080), 100),
    ((2560, 1600), 100),
    ((1280, 720), 100),
    ((1920, 1080), 200),
];
/// Where a window must fit.
const FITS: [Shape; 9] = [
    ((1920, 1080), 100),
    ((1280, 720), 100),
    ((1280, 800), 100),
    ((1280, 960), 100),
    ((1680, 720), 100),
    ((2560, 720), 100),
    ((1920, 1080), 80),
    ((1920, 1080), 150),
    ((2560, 1440), 200),
];
/// A name, where the game stands at the start (a name in `board::WINDOWS`), and
/// what the hand does until the window looks as it should.
pub(super) type Shot = (&'static str, &'static str, Fill, fn(&mut Table));

fn play(shot: &Shot, shape: Shape) -> Table {
    let (_, start, fill, hand) = shot;
    let mut t = Table::shaped(start, *fill, shape, |_| {});
    crate::gate::ui::screen::shots::heads(&mut t.board.images, &t.g);
    hand(&mut t);
    // Everything has come to rest.
    t.wait(500);
    t
}

/// Paints every shot into the folder VTM_SHOTS, with the fonts and pictures of
/// the game in VTM_DATA. VTM_PAGES is a part of a name such as `bag-1920`.
pub(super) fn album(shots: &[Shot]) {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_SHOTS").expect("VTM_SHOTS"));
    let only = std::env::var("VTM_PAGES").unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    for shot in shots {
        for (pixels, size) in PAINTED {
            let name = format!("{}-{}x{}-{size}", shot.0, pixels.0, pixels.1);
            if !name.contains(&only) {
                continue;
            }
            let mut t = play(shot, (pixels, size));
            let picture = t.board.picture();
            let rgb: Vec<u8> = picture
                .rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let png = vtm_trace::writer::encode_png_rgb(pixels.0, pixels.1, &rgb).unwrap();
            std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        }
    }
}

/// Every shot at every shape: nothing sticks out of its window or the picture,
/// no place stands twice, everything can be hit, and no word is cut off without
/// dots. `lets` names what may be: a part of a fault as it is reported.
pub(super) fn fits(shots: &[Shot], lets: &[&str]) {
    let mut faults = Vec::new();
    for shot in shots {
        for shape in FITS {
            let mut t = play(shot, shape);
            let said = words::listen(|| t.frame());
            let all = faults_of(&t, &said, shape.0);
            let at = format!("{} {}x{} {}", shot.0, shape.0.0, shape.0.1, shape.1);
            let bad = all.into_iter().map(|f| format!("{at}: {f}"));
            faults.extend(bad.filter(|f| !lets.iter().any(|l| f.contains(l))));
        }
    }
    let count = faults.len();
    faults.truncate(30);
    assert!(count == 0, "{count} faults, the first: {faults:#?}");
}

fn within([x, y, w, h]: Rect, [a, b, c, d]: Rect, by: f32) -> bool {
    x >= a - by && y >= b - by && x + w <= a + c + by && y + h <= b + d + by
}
/// One thing has one name. These are the second names of foes and fights.
/// "Enemy turns" is the name of a setting.
fn second_name(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase().replace("enemy turns", "");
    let mut words = text.split(|c: char| !c.is_alphabetic());
    let all = ["enemy", "enemies", "encounter", "encounters", "combatant"];
    words.find_map(|w| all.into_iter().find(|a| *a == w))
}
fn faults_of(t: &Table, said: &[Said], pixels: (u32, u32)) -> Vec<String> {
    let spots = &t.g.ui.spots;
    let scale = t.g.ui.unit.scale;
    let screen = [0., 0., pixels.0 as f32, pixels.1 as f32];
    let mut faults = Vec::new();
    let windows = || {
        spots.iter().filter_map(|s| match (s.id, s.on) {
            (Id::Block(Surface::Win(w)), Surface::Win(on)) if w == on => Some((w, s.rect)),
            _ => None,
        })
    };
    let frame = |win: Win| windows().find(|w| w.0 == win).map(|w| w.1);
    let mut ids = Vec::new();
    for s in spots.iter() {
        let Surface::Win(win) = s.on else { continue };
        let ([_, _, w, h], id) = (s.rect, s.id);
        if !within(s.rect, screen, 1.) {
            faults.push(format!("{id:?} {:?} stands outside of the picture", s.rect));
        }
        let Some(frame) = frame(win) else {
            faults.push(format!("{win:?} has no floor"));
            break;
        };
        if !within(s.rect, frame, 2.) {
            faults.push(format!("{id:?} {:?} sticks out of {frame:?}", s.rect));
        }
        if matches!(id, Id::Block(_)) {
            continue;
        }
        if ids.contains(&id) {
            faults.push(format!("{id:?} stands twice"));
        }
        ids.push(id);
        // The edge of a scroll area may cut a row, and a grip is thin.
        let thin = matches!(
            id,
            Id::Grip(_) | Id::Thumb(_) | Id::Rail(_) | Id::Divider(_)
        );
        if !thin && s.wheel.is_none() && w.min(h) < 23.5 * scale.min(1.) {
            faults.push(format!("{id:?} {w:.0} x {h:.0} is too small"));
        }
    }
    for s in said.iter().filter(|s| !s.dark) {
        let Surface::Win(win) = s.on else { continue };
        let Some(frame) = frame(win) else { continue };
        let what = format!("\"{}\" {:?} in {win:?}", s.shown, s.rect);
        if let Some(word) = second_name(&s.whole) {
            faults.push(format!("{what} says {word}"));
        }
        let dots = s.shown.ends_with('…') || s.shown.ends_with("...");
        if s.shown != s.whole && !dots {
            faults.push(format!("{what} is cut"));
        }
        if !within(s.rect, frame, 2.) {
            faults.push(format!("{what} {frame:?} runs out"));
        }
    }
    faults
}

/// The tools themselves, on the window these tests always had.
const SHOTS: &[Shot] = &[("probe", "world", Fill::Full, |t| t.open())];
#[test]
fn a_window_that_fits_has_no_faults() {
    fits(SHOTS, &["Field(Search"]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
