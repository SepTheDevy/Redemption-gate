//! Tests of the whole path from bytes to placed letters, with a font made
//! here and a tiny picture font in the format of the game.
use super::*;
use testfont::EM;

const WHITE: u32 = 0xffffffff;

/// A picture font: every letter is a stem of two pixels, `wide` to the next.
fn picture(wide: i32) -> Rc<nfd::Font> {
    let glyph = |code: i32| {
        let there = (32..256).contains(&code);
        let ink = there && code != 32;
        let size = |v: i32| if ink { v } else { 0 };
        nfd::Glyph {
            x_offset: i32::from(ink),
            y_offset: 0,
            width: size(2),
            height: size(if code == i32::from(b'x') { 5 } else { 7 }),
            advance: if there { wide } else { 0 },
            atlas_column: if there { 0 } else { nfd::NO_GLYPH },
        }
    };
    Rc::new(nfd::Font {
        nominal_size: 10,
        atlas_width: 2,
        atlas_height: 7,
        glyphs: (0..256).map(glyph).collect(),
        atlas: vec![255; 14],
    })
}

pub(super) fn installed(bytes: Vec<u8>) -> Option<system::Found> {
    let face = ttf::Face::parse(bytes).expect("the test font is whole");
    Some(system::Found {
        face,
        same: true,
        plain: None,
    })
}
pub(super) fn letters() -> Letters {
    let fonts = [6, 9, 12, 12, 9].map(|w| Some(picture(w)));
    Letters::build(&fonts, installed(testfont::font()))
}
/// Without picture fonts nothing limits the lengths.
pub(super) fn free() -> Letters {
    Letters::build(&[None, None, None, None, None], installed(testfont::font()))
}

#[test]
fn the_new_text_has_its_size_in_units_and_can_lean() {
    let l = free();
    let long = |face: usize, by: f32| l.width("Three rings", Style::from(face).zoom(by));
    assert_eq!(long(PLAIN, 2.), 2. * long(PLAIN, 1.));
    assert_eq!(long(LEAN, 1.), long(PLAIN, 1.));
    let ink = |face: usize| {
        let mut l = free();
        let quad = l.lay("I", face, 0xffffffff, (40., 40.), Align::Left).next();
        quad.map(|q| q.dst[2]).expect("a letter")
    };
    assert!(ink(LEAN) > ink(PLAIN), "a slanted stroke is wider");
}

#[test]
fn the_test_font_reads_as_written() {
    for bytes in [testfont::font(), testfont::new_font()] {
        let f = ttf::Face::parse(bytes).expect("whole");
        let (h, o) = (f.glyph('H'), f.glyph('o'));
        assert_eq!((h, o, f.glyph('ω')), (Some(1), Some(2), None));
        assert_eq!(f.advance(1), 0.7);
        let boxed = f.outline(1).expect("box");
        assert_eq!(boxed.bounds(), Some([0.1, 0., 0.6, 0.7]));
        assert!(boxed.area() > 0.);
        let ring = f.outline(2).expect("ring");
        assert_eq!(ring.contours.len(), 2);
        let both = f.outline(3).expect("two parts");
        assert_eq!(both.contours.len(), 3);
        let top = both.bounds().expect("ink");
        assert!((top[3] - (550. + 700. / 4.) / EM).abs() < 1e-6, "{top:?}");
        assert!(f.outline(4).expect("a space").contours.is_empty());
        assert!(f.outline(99).is_err());
    }
}

#[test]
fn distances_come_from_the_new_table_first() {
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} {b}");
    let old = ttf::Face::parse(testfont::font()).expect("whole");
    near(old.kern('H', 'o'), -0.1);
    near(old.kern('o', 'H'), 0.);
    near(old.kern('H', 'é'), 0.);
    let new = ttf::Face::parse(testfont::new_font()).expect("whole");
    near(new.kern('H', 'o'), -0.08);
    near(new.kern('o', 'H'), -0.06);
    near(new.kern('H', 'H'), 0.);
    assert_eq!(new.glyph('\u{1f601}'), Some(3), "a sign beyond 16 bits");
    assert_eq!(new.glyph('\u{1f602}'), None);
}

/// Cut files and files with any single byte changed must not stop the game.
#[test]
fn broken_fonts_are_errors_and_never_panics() {
    let look = |bytes: Vec<u8>| {
        let Ok(f) = ttf::Face::parse(bytes) else {
            return false;
        };
        for c in [' ', 'H', 'o', 'é', '\u{1f600}'] {
            if let Some(g) = f.glyph(c) {
                let shape = f.outline(g).unwrap_or_default();
                let paint = raster::Paint {
                    width: 12.,
                    height: 12.,
                    step: 1,
                    bold: 0.1,
                };
                raster::paint(&shape, paint);
                f.kern(c, 'o');
            }
        }
        true
    };
    for whole in [testfont::font(), testfont::new_font()] {
        for n in 0..whole.len() {
            look(whole[..n].to_vec());
        }
        assert!(!look(whole[..200].to_vec()));
        for i in 0..whole.len() {
            for v in [0, 0x80, 0xff, whole[i] ^ 4] {
                let mut b = whole.clone();
                b[i] = v;
                look(b);
            }
        }
        assert!(look(whole));
    }
    assert!(!look(b"OTTO".repeat(9)));
    assert!(!look(vec![]));
}

#[test]
fn ink_covers_exactly_the_area_of_the_shape() {
    let f = ttf::Face::parse(testfont::font()).expect("whole");
    let ink = |glyph: u16, px: f32, step: u8, bold: f32| {
        let paint = raster::Paint {
            width: px,
            height: px,
            step,
            bold,
        };
        let s = raster::paint(&f.outline(glyph).expect("shape"), paint).expect("ink");
        let sum: f32 = s.alpha.iter().map(|a| f32::from(*a) / 255.).sum();
        (s, sum)
    };
    // The box is half an em wide and 0.7 high: 5 by 7 pixels at size 10.
    let (s, sum) = ink(1, 10., 0, 0.);
    assert_eq!((s.left, s.top, s.w, s.h), (1, -7, 5, 7));
    assert_eq!(sum, 35.);
    let (s, sum) = ink(1, 10., 2, 0.);
    assert_eq!((s.left, s.w), (1, 6), "half a pixel further right");
    assert!((sum - 35.).abs() < 0.1);
    assert!((i32::from(s.alpha[0]) - 128).abs() <= 1, "{}", s.alpha[0]);
    let (_, sum) = ink(1, 10., 0, 0.5);
    assert!((sum - 5.5 * 7.).abs() < 0.1, "wider, but not higher: {sum}");
    for px in [9., 17.3, 64., 200.] {
        let (_, sum) = ink(2, px, 1, 0.);
        // Eight quadratic arcs close to circles: outside minus inside.
        let share = sum / px / px;
        let arcs = (0.5 * 0.5 - 0.2 * 0.2) * (1. - 1. / 6.);
        assert!((share - arcs).abs() < 0.004, "{px}: {share} {arcs}");
    }
}

#[test]
fn no_text_gets_longer_than_the_pictures_of_the_game() {
    let l = letters();
    for (text, letters) in [("Hooo", 4.), ("xxxxxxxxxx", 10.), ("---", 3.), ("−→…", 6.)] {
        assert!(l.width(text, SMALL) <= letters * 6., "{text}");
        assert!(l.width(text, BODY) <= letters * 9., "{text}");
    }
    let hs = l.width("HHHHHHHH", BODY);
    assert_eq!(hs, 72., "the box is wide, so it runs into the limit");
    let mut wide = letters();
    let last = wide
        .lay("HHHHHHHH", BODY, WHITE, (0., 20.), Align::Left)
        .last();
    let last = last.expect("eight letters").dst;
    assert!(last[0] >= 60 && last[0] + last[2] <= 72, "{last:?}");
}

#[test]
fn texts_stand_left_right_and_centred_on_whole_pixels() {
    let mut l = free();
    l.set_scale(2.);
    let wide = l.width("HoH", BODY) * 2.;
    let mut ends = |align, x: f32| -> (f32, f32, i32) {
        let q: Vec<_> = l.lay("HoH", BODY, WHITE, (x, 40.4), align).collect();
        assert_eq!(q.len(), 3);
        let r = q[2].dst;
        assert!(
            q.iter()
                .all(|q| q.color == WHITE && q.dst[2..] == [q.src[2] as i32, q.src[3] as i32])
        );
        (q[0].dst[0] as f32, (r[0] + r[2]) as f32, r[1] + r[3])
    };
    // The box leaves a tenth of an em free on both sides.
    let free = 1.52 * 2.;
    let (a, b, line) = ends(Align::Left, 100.);
    assert_eq!(line, 40, "letters stand on the line");
    assert!((a - 100. - free).abs() < 1.5 && (b - 100. - wide + free).abs() < 1.5);
    let (a, b, _) = ends(Align::Right, 100.);
    assert!((a - 100. + wide - free).abs() < 1.5 && (b - 100. + free).abs() < 1.5);
    let (a, b, _) = ends(Align::Center, 100.);
    assert!(((a + b) / 2. - 100.).abs() < 1., "{a} {b}");
}

#[test]
fn letters_start_at_quarters_of_a_pixel_and_are_painted_once() {
    let mut l = free();
    let one = |l: &mut Letters, x: f32| {
        l.lay("H", BODY, WHITE, (x, 20.), Align::Left)
            .next()
            .expect("ink")
    };
    let (a, b) = (one(&mut l, 10.), one(&mut l, 10.25));
    assert_ne!(a.src, b.src);
    assert_eq!(a.src, one(&mut l, 13.05).src);
    assert_eq!(one(&mut l, 13.05).dst[0], a.dst[0] + 3);
    assert_eq!(one(&mut l, -3.).dst[0], a.dst[0] - 13, "left of the screen");
    l.sheet_mut().take_changes();
    one(&mut l, 11.25);
    assert_eq!(l.sheet_mut().take_changes(), Changes::default());
    let turn = l.sheet().turn();
    l.set_scale(1.);
    assert_eq!(l.sheet().turn(), turn, "the same size keeps the letters");
    l.set_scale(1.5);
    assert_ne!(l.sheet().turn(), turn);
    l.set_scale(f32::NAN);
    assert_eq!(l.scale(), 1.5);
}

#[test]
fn prepared_texts_need_nothing_new() {
    let mut l = letters();
    l.set_scale(1.5);
    l.prepare([
        ("Hello − 12", BODY.into()),
        ("Name", Style::from(TITLE).zoom(2.)),
    ]);
    l.sheet_mut().take_changes();
    for x in 0..9 {
        let at = (x as f32 * 7.3, 30.);
        l.lay("ole H21−", BODY, WHITE, at, Align::Left)
            .for_each(drop);
        let title = Style::from(TITLE).zoom(2.);
        l.lay("mae", title, WHITE, at, Align::Center).for_each(drop);
    }
    assert_eq!(l.sheet_mut().take_changes(), Changes::default());
}

#[test]
fn a_full_sheet_starts_again_with_the_next_frame() {
    let mut l = free();
    l.set_scale(4.);
    let text: String = (' '..='~').collect();
    let mut frames = 0;
    for z in 0..200 {
        frames += u32::from(l.begin());
        let style = Style::from(DISPLAY).zoom(1.5 + z as f32 / 50.);
        for x in 0..4 {
            let at = (x as f32 / 4., 300.);
            l.lay(&text, style, WHITE, at, Align::Left).for_each(drop);
        }
    }
    assert!(frames > 0, "the sheet filled up");
    assert!(!l.sheet().full() || l.begin());
    let n = l.lay("HoH", BODY, WHITE, (0., 50.), Align::Left).count();
    assert_eq!(n, 3);
    assert_eq!(l.sheet().size().0, 2048);
    assert!(l.sheet().size().1 <= 4096);
}

/// Titles of many sizes fill the sheet in the course of an evening.
#[test]
fn no_letter_is_ever_missing_while_the_sheet_fills_slowly() {
    let mut l = free();
    l.set_scale(4.);
    let mut again = 0;
    for frame in 0..4000 {
        again += u32::from(l.begin());
        let style = Style::from(DISPLAY).zoom(3. + (frame / 40) as f32 / 64.);
        let n = l.lay("HoxHo", style, WHITE, (0., 300.), Align::Left);
        assert_eq!(n.count(), 5, "in frame {frame}");
    }
    assert!((1..7).contains(&again), "{again}");
}

#[test]
fn lines_break_at_spaces_and_long_words_are_cut() {
    let l = letters();
    let text = "Hoox Hx  oxo HHHHHHHHHHHHHHHHHHHHH\n\nox Hé";
    let lines = l.wrap(text, SMALL, 60.);
    assert!(lines.iter().all(|t| l.width(t, SMALL) <= 60.), "{lines:?}");
    assert_eq!(&lines[..2], ["Hoox Hx  oxo", "HHHHHHHHHH"]);
    assert_eq!(&lines[lines.len() - 2..], ["", "ox Hé"]);
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    assert_eq!(squeeze(text), squeeze(&lines.concat()));
    assert_eq!(l.wrap("", SMALL, 60.), [""]);
    assert_eq!(
        l.wrap("HoH", SMALL, 0.),
        ["H", "o", "H"],
        "one letter at least"
    );
}

#[test]
fn long_texts_end_in_dots() {
    let l = letters();
    assert!(matches!(
        l.shorten("Hoo", BODY, 60.),
        std::borrow::Cow::Borrowed("Hoo")
    ));
    let short = l.shorten("Hoo Hoo Hoo Hoo", BODY, 80.);
    assert!(
        short.starts_with("Hoo") && short.ends_with("..."),
        "{short}"
    );
    assert!(l.width(&short, BODY) <= 80. && l.width(&short, BODY) > 60.);
    assert_eq!(l.shorten("Hoo", BODY, 5.), "");
}

#[test]
fn digits_keep_their_columns() {
    // The stem of the picture font is the same for all digits, so make the
    // columns with a font whose digits differ: x is narrow, H is wide.
    let l = letters();
    let table = Style::from(BODY).table();
    assert_eq!(l.width("111", table), l.width("808", table));
    let mut l = free();
    let mut at = |t: &str| -> Vec<i32> {
        let quads = l.lay(t, table, WHITE, (200., 20.), Align::Right);
        quads.map(|q| q.dst[0]).collect()
    };
    let (a, b) = (at("8 17"), at("36"));
    assert_eq!(
        a[a.len() - 2..],
        b[..],
        "tens and ones stand below each other"
    );
}

#[test]
fn mixed_lines_hold_colours_pictures_and_keys() {
    let mut l = letters();
    l.set_scale(2.);
    let line = [
        Bit::Text("Hx ", 1),
        Bit::Picture(7, 12., 10.),
        Bit::Gap(5.),
        Bit::Text("oo", 2),
        Bit::Key("H", 3),
    ];
    let mut out = vec![];
    l.lay_line(&line, BODY, (10., 50.), Align::Left, &mut out);
    let before = l.width("Hx ", BODY) * 2. + 10.;
    let Piece::Picture(7, [x, y, w, h]) = out[2] else {
        panic!("{out:?}")
    };
    assert_eq!((x, w, h), (before.round(), 24., 20.));
    let middle = 50. - l.heights(BODY).capital;
    assert!((y + h / 2. - middle).abs() <= 1., "level with the capitals");
    let colors: Vec<u32> = out
        .iter()
        .filter_map(|p| match p {
            Piece::Letter(q) => Some(q.color),
            _ => None,
        })
        .collect();
    assert_eq!(colors, [1, 1, 2, 2, 3], "space has no ink");
    let Piece::Key([x, y, w, h]) = out[5] else {
        panic!("{out:?}")
    };
    let Piece::Letter(q) = &out[6] else {
        panic!("{out:?}")
    };
    assert!(q.dst[0] as f32 > x && ((q.dst[0] + q.dst[2]) as f32) < x + w);
    assert!(q.dst[1] as f32 > y && ((q.dst[1] + q.dst[3]) as f32) < y + h);
    let whole = l.width_of(&line, BODY) * 2.;
    assert!((x + w - 10. - whole).abs() <= 1., "the plate ends the line");
    let mut right = vec![];
    l.lay_line(&line, BODY, (10. + whole, 50.), Align::Right, &mut right);
    assert_eq!(right.len(), out.len());
}

#[test]
fn mixed_texts_break_between_words_of_any_colour() {
    let l = letters();
    let text = [
        Bit::Text("Hoo x", 1),
        Bit::Text("x oxo ", 2),
        Bit::Picture(4, 9., 9.),
        Bit::Text("12\nend HHHHHHHHHHHHHH", 1),
    ];
    let lines = l.wrap_line(&text, SMALL, 40.);
    assert!(
        lines.iter().all(|x| l.width_of(x, SMALL) <= 40.),
        "{lines:?}"
    );
    assert_eq!(lines[0], [Bit::Text("Hoo x", 1), Bit::Text("x", 2)]);
    assert_eq!(
        lines[1],
        [Bit::Text("oxo", 2)],
        "the picture belongs to the number"
    );
    assert_eq!(lines[2], [Bit::Picture(4, 9., 9.), Bit::Text("12", 1)]);
    assert_eq!(lines[3], [Bit::Text("end", 1)]);
    let rest: String = lines[4..]
        .iter()
        .flatten()
        .map(|b| match b {
            Bit::Text(t, _) => *t,
            _ => "",
        })
        .collect();
    assert_eq!(rest, "H".repeat(14));
    assert!(l.wrap_line(&[], SMALL, 40.) == [vec![]]);
}

#[test]
fn faces_fall_back_to_the_pictures_of_the_game_and_to_nothing() {
    let fonts = [6, 9, 12, 12, 9].map(|w| Some(picture(w)));
    let mut l = Letters::build(&fonts, None);
    for face in [SMALL, BODY, TITLE, DISPLAY, CAPS] {
        let wide = l.width("Hallo", face);
        assert!(
            (wide - [30., 45., 60., 60., 45.][face]).abs() < 0.01,
            "{wide}"
        );
        assert_eq!(
            l.lay("Hallo", face, WHITE, (0., 40.), Align::Left).count(),
            5
        );
    }
    // The stem in the picture is two pixels wide and seven high.
    let q = l.lay("H", TITLE, WHITE, (0., 40.), Align::Left).next();
    let [x, y, w, h] = q.expect("ink").dst;
    assert!(
        x <= 1 && x + w >= 3 && w <= 4 && y <= 33 && y + h >= 40,
        "{x} {y} {w} {h}"
    );
    let mut none = Letters::build(&[None, None, None, None, None], None);
    assert_eq!(
        none.lay("Hallo", BODY, WHITE, (0., 40.), Align::Left)
            .count(),
        0
    );
    assert_eq!(none.wrap("Hallo du", BODY, 10.), ["Hallo du"]);
}

#[test]
fn missing_signs_are_drawn() {
    let mut l = letters();
    let mut boxes = |t: &str| -> Vec<[i32; 4]> {
        let quads = l.lay(t, DISPLAY, WHITE, (10., 40.), Align::Left);
        quads.map(|q| q.dst).collect()
    };
    let (hyphen, minus) = (boxes("-")[0], boxes("−")[0]);
    assert_eq!(hyphen[2], minus[2], "as wide as a hyphen");
    assert!(minus[1] < hyphen[1], "at the height of the digits");
    assert_eq!(boxes("→←…•š").len(), 5);
    let (plain, caron) = (boxes("r")[0], boxes("ř")[0]);
    assert!(caron[1] < plain[1] && caron[1] + caron[3] == plain[1] + plain[3]);
    assert_eq!(boxes("\n\t").len(), 0);
}

#[test]
fn small_text_gets_the_most_ink_and_never_more_than_a_pixel() {
    assert!(bold(5., 1.) > bold(8., 1.) && bold(8., 1.) > bold(11., 1.));
    assert_eq!(bold(0., 1.), 0.);
    for scale in [0.5, 1., 1.5, 2., 3.] {
        let more = bold(5., scale);
        // Strokes grow slower than the letters, so big text keeps its shape.
        assert!(more > 0. && more <= 0.42 * scale.max(1.), "{scale} {more}");
    }
    assert!(bold(5., 3.) / 3. < bold(5., 1.));
}
