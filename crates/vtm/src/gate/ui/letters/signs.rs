//! The few signs that fonts lack or draw badly: arrows, a minus as wide as a
//! hyphen but at the height of the digits, a bullet, dots and carons.
use super::{shape::Node, shape::Outline, source::Source, ttf::plain_letter};

const CARONS: &str = "čďěňřšťžČĎĚŇŘŠŤŽ";

/// Whether this sign is drawn here for the given source.
pub(super) fn drawn(c: char, from: &Source) -> bool {
    match c {
        '→' | '←' => true,
        '−' => matches!(from, Source::Installed(_)),
        '•' | '…' => !from.holds(c),
        _ => CARONS.contains(c) && !from.holds(c),
    }
}

pub(super) fn advance(c: char, from: &Source) -> f32 {
    let of = |c| from.cell(c).advance;
    match c {
        '→' => of('-') + of('>'),
        '←' => of('-') + of('<'),
        '…' => of('.') * 3.,
        '•' => of('*'),
        '−' => of('-'),
        _ => of(plain_letter(c)),
    }
}

pub(super) fn shape(c: char, from: &Source) -> Outline {
    let wide = advance(c, from);
    // The hyphen tells how thick a level stroke is in this face.
    let hyphen = from.letter('-').bounds();
    let stroke = hyphen.map_or(wide * 0.2, |b| b[3] - b[1]);
    let middle = from.height('0') / 2.;
    let mut out = Outline::default();
    match c {
        '−' => {
            let (l, r) = hyphen.map_or((0., wide), |b| (b[0], b[2]));
            bar(&mut out, [l, middle - stroke / 2., r, middle + stroke / 2.]);
        }
        '→' | '←' => {
            arrow(&mut out, wide, middle, stroke);
            if c == '←' {
                out.map(|x, y| (wide - x, y));
                // A mirrored shape runs the wrong way round.
                out.contours.iter_mut().for_each(|c| c.reverse());
            }
        }
        '…' => {
            let dot = from.letter('.');
            for i in 0..3 {
                let mut next = dot.clone();
                next.map(|x, y| (x + wide / 3. * i as f32, y));
                out.contours.extend(next.contours);
            }
        }
        '•' => disc(&mut out, (wide / 2., middle), stroke * 1.1),
        _ => {
            let base = plain_letter(c);
            out = from.letter(base);
            let Some([l, _, r, top]) = out.bounds() else {
                return out;
            };
            caron(&mut out, (l + r) / 2., top + stroke * 0.6, stroke);
        }
    }
    out
}

fn bar(out: &mut Outline, [l, b, r, t]: [f32; 4]) {
    out.polygon(&[(l, b), (l, t), (r, t), (r, b)]);
}

fn arrow(out: &mut Outline, wide: f32, middle: f32, stroke: f32) {
    let (l, r) = (wide * 0.08, wide * 0.94);
    let half = stroke * 0.46;
    // The head stays a head in faces with a very wide or narrow hyphen.
    let tall = (stroke * 2.1).min(wide * 0.36);
    let neck = r - tall * 1.25;
    out.polygon(&[
        (l, middle - half),
        (l, middle + half),
        (neck, middle + half),
        (neck, middle + tall),
        (r, middle),
        (neck, middle - tall),
        (neck, middle - half),
    ]);
}

fn caron(out: &mut Outline, x: f32, y: f32, stroke: f32) {
    let (w, h) = (stroke * 1.7, stroke * 1.35);
    out.polygon(&[
        (x - w, y + h),
        (x - w * 0.45, y + h),
        (x, y + h * 0.5),
        (x + w * 0.45, y + h),
        (x + w, y + h),
        (x + w * 0.3, y),
        (x - w * 0.3, y),
    ]);
}

/// A circle of eight pulls. The points between them lie on the line.
fn disc(out: &mut Outline, (x, y): (f32, f32), radius: f32) {
    let eighth = std::f32::consts::TAU / 8.;
    let far = radius / (eighth / 2.).cos();
    let pull = |i: i32| {
        let (s, c) = (eighth * -(i as f32)).sin_cos();
        Node {
            x: x + c * far,
            y: y + s * far,
            on: false,
        }
    };
    out.contours.push((0..8).map(pull).collect());
}
