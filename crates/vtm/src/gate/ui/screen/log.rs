//! The record of what happened, at the right edge.
use super::{
    super::{
        look::{Ink, Paint, hue::*, plain, sign::Sign, strong},
        spot::Traits,
        view::log::{Entry, Shade, View, view},
    },
    place::{LogSize, Place},
};
use crate::gate::Gate;

const SIDE: f32 = 16.;
/// The chips and the small buttons above the lines.
const HEAD: f32 = 44.;
const KNOB: f32 = 28.;
/// The column at the right: where the lines are, and below it the button of
/// the log, in the corner where it also is while the log is shut.
const COLUMN: f32 = KNOB + 14.;
const FOOT: f32 = 10.;
const SIZE: f32 = 16.;
/// Between two entries.
const BETWEEN: f32 = 5.;
/// More rows of one entry are not shown here, the tooltip has them.
const ROWS: usize = 3;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    let [wide, high] = at.units();
    let row = p.lead(plain(SIZE, LABEL)).ceil();
    let room = ((high - HEAD - FOOT + BETWEEN) / (row + BETWEEN)).max(1.) as usize;
    let v = view(g, &p.ui.screen, room);
    if v.size == LogSize::Shut {
        p.square(
            [wide - high, 0., high, high],
            v.button.id,
            Sign::Scroll,
            false,
            None,
        );
        return;
    }
    let all = [0., 0., wide, high];
    p.put(all, v.ground(), Traits::MENU);
    p.panel(all);
    let end = head(p, &v, wide);
    let corner = [wide - 8. - KNOB, high - 8. - KNOB, KNOB, KNOB];
    p.square(corner, v.button.id, Sign::Scroll, true, None);
    p.rule(SIDE, HEAD - 5., wide - 2. * SIDE);
    debug_assert!(end <= wide);
    if v.entries.is_empty() {
        p.nothing([SIDE, HEAD, wide - 2. * SIDE, high - HEAD - FOOT], v.empty);
        return;
    }
    let space = [0., HEAD - 2., wide, high - HEAD - FOOT + 4.];
    p.cut(space, |p| lines(p, &v, [wide, high], row));
    if v.older + v.newer > 0 {
        // Where these lines are in the whole.
        let len = high - HEAD - KNOB - 16.;
        let shown = v.entries.len() as f32;
        let sum = v.older as f32 + shown + v.newer as f32;
        let thumb = (len * shown / sum).max(18.);
        let top = (len - thumb) * v.older as f32 / (v.older + v.newer) as f32;
        p.fill([wide - 9. - KNOB / 2., HEAD + top, 3., thumb], 0xff8a8897);
    }
    if let Some(k) = &v.latest {
        let w = p.wide(&k.text, strong(15., IVORY)) + 26.;
        p.choice(
            [wide - w - COLUMN, high - FOOT - 28., w, 28.],
            k.id,
            &k.text,
            true,
            None,
        );
    }
}

fn head(p: &mut Paint<'_, '_>, v: &View, wide: f32) -> f32 {
    let mut x = 10.;
    for k in &v.chips {
        let w = (p.wide(&k.text, strong(15., IVORY)) + 24.).max(40.);
        p.choice([x, 7., w, KNOB], k.id, &k.text, k.on, None);
        x += w + 5.;
    }
    let up = if v.size == LogSize::Tall {
        Sign::Down
    } else {
        Sign::Up
    };
    let all = [(&v.height, up), (&v.book, Sign::Book)];
    let mut right = wide - 9. - KNOB;
    for (k, sign) in all.into_iter().rev() {
        p.square([right, 7., KNOB, KNOB], k.id, sign, false, None);
        right -= KNOB + 4.;
    }
    x
}

/// A piece of a line: its place, how wide it is, which word it is of.
struct Piece<'a> {
    text: &'a str,
    word: usize,
    x: f32,
    wide: f32,
    row: usize,
}

/// The entries from the newest at the bottom up to the edge.
fn lines(p: &mut Paint<'_, '_>, v: &View, [wide, high]: [f32; 2], row: f32) {
    let room = wide - SIDE - COLUMN;
    let mut foot = high - FOOT;
    for e in v.entries.iter().rev() {
        let (pieces, cut) = fold(p, e, room);
        let rows = pieces.last().map_or(1, |k| k.row + 1);
        let top = foot - rows as f32 * row;
        // Of the uppermost only the rows that have room are shown.
        let first = ((HEAD - 2. - top) / row).ceil().max(0.) as usize;
        if first >= rows {
            break;
        }
        let top_seen = top + first as f32 * row;
        let hot = p.feel(e.id).hot;
        let all = [SIDE - 6., top_seen - 3., room + 12., foot - top_seen + 6.];
        p.put(all, e.id, Traits::TIP | Traits::MENU);
        if hot > 0. {
            p.fill(all, ((hot * 26.) as u32) << 24 | 0x00ff_ffff);
        }
        for k in pieces.iter().filter(|k| k.row >= first) {
            let y = top + k.row as f32 * row;
            let mut ink = ink(e, k.word);
            if let Some(id) = e.name(k.word) {
                p.put(
                    [SIDE + k.x - 2., y - 3., k.wide + 4., row + 6.],
                    id,
                    Traits::TIP,
                );
                if p.feel(id).hot > 0.5 {
                    ink = strong(SIZE, IVORY);
                    p.fill([SIDE + k.x, y + row - 2., k.wide, 1.], IVORY);
                }
            }
            p.say([SIDE + k.x, y, k.wide + 2., row], k.text, ink);
        }
        if cut && let Some(k) = pieces.last() {
            let y = top + k.row as f32 * row;
            p.say([SIDE + k.x + k.wide, y, 24., row], " ...", plain(SIZE, DIM));
        }
        foot = top - BETWEEN;
    }
}

fn ink(e: &Entry, word: usize) -> Ink {
    if e.round {
        return strong(SIZE, AMBER);
    }
    match e.words[word].ink {
        Shade::Plain => plain(SIZE, LABEL),
        Shade::Strong | Shade::Friend => strong(SIZE, IVORY),
        Shade::Foe => strong(SIZE, 0xffff8993),
        Shade::Good => strong(SIZE, MINT),
        Shade::Bad => strong(SIZE, RED),
        Shade::Gold => strong(SIZE, AMBER),
        Shade::Dim => plain(SIZE, DIM),
    }
}

/// Breaks an entry into rows. A name stays in one piece, so that it is one spot.
fn fold<'a>(p: &Paint<'_, '_>, e: &'a Entry, room: f32) -> (Vec<Piece<'a>>, bool) {
    let mut out: Vec<Piece<'a>> = Vec::with_capacity(12);
    let (mut x, mut row) = (0., 0);
    for (n, w) in e.words.iter().enumerate() {
        let style = ink(e, n);
        let whole = w.who.is_some();
        let parts = w.text.split_inclusive(if whole { '\u{0}' } else { ' ' });
        for text in parts {
            let bare = text.trim_end();
            // Where the piece is glued to the one before, both move together.
            let wide = p.wide(text, style);
            if x + p.wide(bare, style) > room && x > 0. && !glued(bare) {
                if row + 1 == ROWS {
                    let last = p.wide(" ...", plain(SIZE, DIM));
                    while let Some(k) = out.last_mut()
                        && k.row == row
                        && k.x + k.wide + last > room
                    {
                        // Plain text on this row was merged for kerning.
                        // Make room for the ellipsis one word at a time,
                        // keeping clickable names intact.
                        if e.words[k.word].who.is_none()
                            && let Some((head, _)) = k.text.trim_end().rsplit_once(' ')
                            && !head.trim_end().is_empty()
                        {
                            k.text = head.trim_end();
                            k.wide = p.wide(k.text, ink(e, k.word));
                        } else {
                            out.pop();
                        }
                    }
                    return (out, true);
                }
                row += 1;
                x = 0.;
            }
            let join = out
                .last_mut()
                .filter(|k| k.word == n && k.row == row && !whole);
            if let Some(k) = join {
                // The same word goes on: one piece, so the letters keep their distance.
                let from = k.text.as_ptr() as usize - w.text.as_ptr() as usize;
                let to = text.as_ptr() as usize - w.text.as_ptr() as usize + text.len();
                k.text = &w.text[from..to];
                k.wide = p.wide(k.text, style);
                x = k.x + k.wide;
            } else {
                out.push(Piece {
                    text,
                    word: n,
                    x,
                    wide,
                    row,
                });
                x += wide;
            }
        }
    }
    (out, false)
}
/// A full stop or a comma never starts a row.
fn glued(s: &str) -> bool {
    s.len() == 1 && s.starts_with(['.', ',', ':', ')'])
}
