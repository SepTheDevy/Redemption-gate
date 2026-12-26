//! All windows beside each other: what stands in the frame of one stands in the
//! frame of every other at the same place.
use super::*;
use crate::gate::ui::look::words;

const WINDOWS: [(Win, u8); 13] = [
    (Win::Character, 0),
    (Win::Character, 1),
    (Win::Character, 2),
    (Win::Character, 3),
    (Win::Character, 4),
    (Win::Journal, 0),
    (Win::Journal, 3),
    (Win::Map, 0),
    (Win::Party, 0),
    (Win::Storage, 0),
    (Win::Settings, 0),
    (Win::Saves, 0),
    (Win::Help, 0),
];

/// The cross from the upper right corner, the middle of the words in the title
/// bar from the upper edge and of those in the foot from the lower one.
#[derive(Debug, Default)]
struct Seen {
    cross: [f32; 2],
    head: Vec<f32>,
    foot: Vec<f32>,
}

fn seen(win: Win, page: u8) -> Seen {
    let shape = ((1920, 1080), 100);
    let mut t = Table::shaped("world", Fill::Full, shape, |g| g.ui.wire.probe = None);
    let now = t.g.ui.wire.now;
    t.g.ui.windows.show(win, page, now);
    t.wait(500);
    let said = words::listen(|| t.frame());
    let ([x, y, w, h], _) = t.g.ui.windows.frames(win);
    let [a, b, c, _] = t.spot(Id::Close(win)).rect;
    let mut all = Seen {
        cross: [x + w - a - c, b - y],
        ..Seen::default()
    };
    // The frame alone: a wing beside it has its own.
    let own = |s: &&words::Said| s.on == Surface::Win(win) && s.rect[0] < x + w;
    for s in said.iter().filter(own) {
        let middle = s.rect[1] + s.rect[3] / 2. - y;
        if middle > 0. && middle < 55. {
            all.head.push(middle);
        }
        if middle > h - 36. && middle < h {
            all.foot.push(h - middle);
        }
    }
    all
}

#[test]
fn every_window_has_cross_and_words_of_the_frame_at_the_same_places() {
    let near = |a: f32, b: f32| (a - b).abs() < 1.6;
    let all: Vec<_> = WINDOWS
        .iter()
        .map(|&(win, page)| ((win, page), seen(win, page)))
        .collect();
    let ([right, top], line) = (all[0].1.cross, all[0].1.foot[0]);
    for (win, s) in &all {
        assert!(
            near(s.cross[0], right) && near(s.cross[1], top),
            "{win:?}: {s:?}"
        );
        assert!(
            s.head.iter().all(|&v| near(v, all[0].1.head[0])),
            "{win:?}: {s:?}"
        );
        assert!(
            s.foot.iter().all(|&v| near(v, line)),
            "{win:?}: {s:?}, not {line}"
        );
    }
}
