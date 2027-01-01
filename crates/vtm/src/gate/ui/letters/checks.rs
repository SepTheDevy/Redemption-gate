//! Checks with the installed game and the fonts of this computer. They print
//! numbers and, with a folder in `VTM_PICTURES`, write sample pictures.
use super::*;
use crate::{data::GameData, present::UiImages};
use std::{path::Path, time::Instant};

const NAMES: [&str; 5] = ["small", "body", "title", "display", "capitals"];

fn game() -> [Option<Rc<nfd::Font>>; 5] {
    let root = std::env::var_os("VTM_DATA").expect("VTM_DATA names the game data");
    let mut images = UiImages::new(GameData::open(Path::new(&root), None));
    TODAY.map(|(name, _)| images.font(name))
}

fn literals(text: &str, out: &mut Vec<String>) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut line = String::new();
        let mut depth = 0;
        while let Some(c) = chars.next().filter(|c| *c != '"') {
            match (c, depth) {
                ('{', _) => depth += 1,
                // Numbers are what most texts are filled with.
                ('}', 1) => {
                    line.push_str("12");
                    depth = 0;
                }
                ('}', _) => depth = 0,
                ('\\', _) => match chars.next() {
                    Some('n') => out.push(std::mem::take(&mut line)),
                    Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    Some(c) => line.push(c),
                    None => return,
                },
                ('\n', _) => break,
                (c, 0) => line.push(c),
                _ => {}
            }
        }
        out.push(line);
    }
}

/// All texts in the source of the campaign, with numbers in the gaps.
fn texts() -> Vec<String> {
    let mut open = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gate")];
    let mut out = vec![];
    while let Some(folder) = open.pop() {
        for e in std::fs::read_dir(folder).expect("the source").flatten() {
            let path = e.path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                literals(&std::fs::read_to_string(path).expect("text"), &mut out);
            }
        }
    }
    out.retain(|t| t.trim().chars().count() > 1 && !t.contains(['_', '/', '\\', '`']));
    out.sort();
    out.dedup();
    out
}

fn old_bytes(text: &str) -> Vec<u8> {
    let codes = text.chars().map(source::bytes);
    codes.flat_map(|(b, n)| b[..n].to_vec()).collect()
}

/// Where the ink of today's pictures ends.
fn reach(font: &nfd::Font, text: &str) -> f32 {
    let mut pen = 0;
    let ends = old_bytes(text).into_iter().map(|b| {
        let g = font.glyph(b);
        pen += g.advance;
        pen - g.advance + g.x_offset + g.width
    });
    ends.max().unwrap_or(0) as f32
}

#[test]
#[ignore = "Reads the picture fonts in VTM_DATA and the fonts of this computer"]
fn every_text_of_the_windows_keeps_its_length() {
    let fonts = game();
    let texts = texts();
    assert!(texts.len() > 3000, "{} texts", texts.len());
    let mut l = Letters::load(|name| {
        let i = TODAY.iter().position(|t| t.0 == name)?;
        fonts[i].clone()
    });
    for scale in [1., 1.5] {
        l.set_scale(scale);
        for (face, font) in fonts.iter().enumerate() {
            let font = font.as_ref().expect("the game has this font");
            let mut rows = vec![];
            for t in &texts {
                let today = font.text_width(&old_bytes(t)) as f32;
                let style = Style::from(face);
                let (now, free) = (l.width(t, style), l.natural(t, style));
                assert!(now <= today + 0.01, "{t}: {now} instead of {today}");
                let edge = |q: Quad| (q.dst[0] + q.dst[2]) as f32 / scale;
                let ends = l.lay(t, style, 0, (0., 40.), Align::Left).map(edge);
                let end = ends.fold(0., f32::max);
                // Ink may pass the pen at the end, as it does today.
                assert!(
                    end <= today.max(reach(font, t)) + 3.,
                    "{t}: ends at {end} of {today}"
                );
                rows.push((free / today.max(1.) - 1., now / today.max(1.) - 1., t));
            }
            rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            let share = |f: &dyn Fn(&&(f32, f32, &String)) -> bool| {
                rows.iter().filter(f).count() as f32 / rows.len() as f32 * 100.
            };
            let mean = rows.iter().map(|r| r.1).sum::<f32>() / rows.len() as f32 * 100.;
            println!(
                "{:8} size {:.2} | {} texts, mean {mean:+.1}%, squeezed {:.0}%, by over 2% {:.1}%, over 5% {:.2}%",
                NAMES[face],
                l.faces[face].size,
                rows.len(),
                share(&|r| r.0 > 0.0005),
                share(&|r| r.0 > 0.02),
                share(&|r| r.0 > 0.05),
            );
            let worst = rows
                .iter()
                .take(3)
                .chain(rows.iter().filter(|r| r.2.len() > 11).take(2));
            for (free, _, t) in worst {
                println!("    {:+.1}% before the squeeze: {t:?}", free * 100.);
            }
            let short = rows.iter().map(|r| r.1).fold(0., f32::min);
            println!("    shortest against today {:+.1}%", short * 100.);
        }
    }
}

struct Page {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}
impl Page {
    fn new(w: usize, h: usize) -> Self {
        // Dark stone with a little grain, like the windows.
        let grain = |i: usize| (i.wrapping_mul(2654435761) >> 13) % 7;
        let rgb = (0..w * h).flat_map(|i| [21, 19, 26].map(|c| c + grain(i) as u8));
        Self {
            w,
            h,
            rgb: rgb.collect(),
        }
    }
    fn blend(&mut self, x: i32, y: i32, color: u32, alpha: f32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x < self.w && y < self.h {
            for k in 0..3 {
                let p = &mut self.rgb[(y * self.w + x) * 3 + k];
                let c = (color >> (16 - k * 8) & 255) as f32;
                *p = (f32::from(*p) * (1. - alpha) + c * alpha).round() as u8;
            }
        }
    }
    /// Today's letters, enlarged smoothly from the size of the windows.
    fn old(&mut self, f: &nfd::Font, text: &str, color: u32, at: (f32, f32), scale: f32) {
        let bytes = old_bytes(text);
        let (w, h) = (f.text_width(&bytes) as usize + 8, 40);
        let mut ink = vec![0f32; w * h];
        let mut pen = 2;
        for code in bytes {
            let g = f.glyph(code);
            for r in 0..g.height {
                for x in 0..g.width {
                    let v = f.coverage(code, x, r).unwrap_or(0);
                    let (px, py) = (pen + g.x_offset + x, 27 - g.y_offset - r);
                    if v > 0 && px >= 0 {
                        ink[py as usize * w + px as usize] = f32::from(v) / 255.;
                    }
                }
            }
            pen += g.advance;
        }
        let look = |x: i32, y: i32| {
            let inside = (0..w as i32).contains(&x) && (0..h as i32).contains(&y);
            if inside {
                ink[y as usize * w + x as usize]
            } else {
                0.
            }
        };
        for j in 0..(h as f32 * scale) as i32 {
            for i in 0..(w as f32 * scale) as i32 {
                let (u, v) = (
                    (i as f32 + 0.5) / scale - 0.5,
                    (j as f32 + 0.5) / scale - 0.5,
                );
                let (x, y) = (u.floor() as i32, v.floor() as i32);
                let (fx, fy) = (u - u.floor(), v - v.floor());
                let row = |y| look(x, y) * (1. - fx) + look(x + 1, y) * fx;
                let a = row(y) * (1. - fy) + row(y + 1) * fy;
                let (left, top) = (at.0 - 2. * scale, at.1 - 28. * scale);
                self.blend(left.round() as i32 + i, top.round() as i32 + j, color, a);
            }
        }
    }
    fn new_text(&mut self, l: &mut Letters, text: &str, style: Style, color: u32, at: (f32, f32)) {
        let quads: Vec<Quad> = l.lay(text, style, color, at, Align::Left).collect();
        for q in quads {
            let bytes = l.sheet().cut(q.src);
            for (i, p) in bytes.chunks_exact(4).enumerate() {
                let (x, y) = (i as i32 % q.dst[2], i as i32 / q.dst[2]);
                self.blend(q.dst[0] + x, q.dst[1] + y, color, f32::from(p[3]) / 255.);
            }
        }
    }
    fn save(&self, path: &Path) {
        let file = std::fs::File::create(path).expect("a picture");
        let mut e = png::Encoder::new(file, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.write_header()
            .and_then(|mut w| w.write_image_data(&self.rgb))
            .expect("written");
    }
}

const SAMPLES: [(usize, &str, u32); 11] = [
    (TITLE, "Christof of Prague", 0xfffffcff),
    (CAPS, "Inventory and Equipment", 0xffffc274),
    (BODY, "Longsword of Prague, damage 3 to 12", 0xfffffcff),
    (
        BODY,
        "−1 blood   /   +2 dice, Václav’s armour 13",
        0xffdbdae4,
    ),
    (BODY, "Moves 24 m → strikes the guard at once", 0xffb7b4c3),
    (
        SMALL,
        "Range 24 m, 30.5 kg, 105 of 160 Blood, Wits 4",
        0xffdbdae4,
    ),
    (
        SMALL,
        "Wilhelm hears every step you take at night.",
        0xffb7b4c3,
    ),
    (
        SMALL,
        "ALT  SHIFT  CTRL  Esc  (x3)  50% & more: Größe",
        0xffffc274,
    ),
    (DISPLAY, "Turn 12  Initiative", 0xfffffcff),
    (TITLE, "äöüÄÖÜß é 0123456789", 0xfffffcff),
    (CAPS, "Dominate Presence Vitae X", 0xffdbdae4),
];

#[test]
#[ignore = "Writes pictures to VTM_PICTURES, reads VTM_DATA"]
fn sample_pictures() {
    let fonts = game();
    let folder = std::env::var_os("VTM_PICTURES").expect("VTM_PICTURES names a folder");
    draw_samples(&fonts, system::body(), Path::new(&folder), "letters");
    draw_samples(&fonts, None, Path::new(&folder), "traced");
}

fn draw_samples(
    fonts: &[Option<Rc<nfd::Font>>; 5],
    body: Option<system::Found>,
    folder: &Path,
    name: &str,
) {
    let mut l = Letters::build(fonts, body);
    for percent in [100, 150, 200, 300] {
        let s = percent as f32 / 100.;
        l.set_scale(s);
        let mut page = Page::new(
            (740. * s) as usize,
            (SAMPLES.len() as f32 * 28. * s) as usize,
        );
        for (i, (face, text, color)) in SAMPLES.iter().enumerate() {
            let y = ((i as f32 * 28. + 20.) * s).round();
            let font = fonts[*face].as_ref().expect("the game has this font");
            page.old(font, text, *color, ((8. * s).round(), y), s);
            page.new_text(&mut l, text, (*face).into(), *color, (378. * s, y));
        }
        page.save(&folder.join(format!("{name}-{percent}.png")));
        let sheet = l.sheet();
        println!(
            "{percent}%: sheet {:?}, used to row {}",
            sheet.size(),
            sheet.used()
        );
    }
}

/// How much ink today's pictures and the new letters put on the screen.
#[test]
#[ignore = "Reads the picture fonts in VTM_DATA and the fonts of this computer"]
fn ink_and_time() {
    let fonts = game();
    let mut l = Letters::build(&fonts, system::body());
    let text = "Christof of Prague hears every step at night and strikes 12 times";
    for (face, font) in fonts.iter().enumerate() {
        let font = font.as_ref().expect("the game has this font");
        let ink = |code: u8| {
            let g = font.glyph(code);
            let all = (0..g.width).flat_map(|x| (0..g.height).map(move |r| (x, r)));
            all.map(|(x, r)| f64::from(font.coverage(code, x, r).unwrap_or(0)) / 255.)
                .sum::<f64>()
        };
        let old: f64 = text.bytes().map(ink).sum();
        let quads: Vec<Quad> = l.lay(text, face, 0, (0., 40.), Align::Left).collect();
        let sum = |q: &Quad| {
            l.sheet()
                .cut(q.src)
                .iter()
                .step_by(4)
                .map(|a| f64::from(*a) / 255.)
                .sum::<f64>()
        };
        let new: f64 = quads.iter().map(sum).sum();
        println!(
            "{:8} ink {old:.0} today, {new:.0} now: {:+.1}%",
            NAMES[face],
            (new / old - 1.) * 100.
        );
    }
    let printable: String = (' '..='~')
        .chain('À'..='ÿ')
        .chain("’–−→•…“”".chars())
        .collect();
    for scale in [1., 1.5, 3.] {
        l.set_scale(scale);
        l.prepare([("H", BODY.into())]);
        let start = Instant::now();
        l.prepare([(printable.as_str(), BODY.into())]);
        let n = printable.chars().count() * 4;
        println!(
            "scale {scale}: {n} letter pictures {:.2} ms",
            start.elapsed().as_secs_f64() * 1e3
        );
    }
    let lines: Vec<&str> = (0..16).map(|_| text).collect();
    let n: usize = lines.iter().map(|t| t.len()).sum();
    let mut lay = || {
        let start = Instant::now();
        let mut quads = 0;
        for (i, t) in lines.iter().enumerate() {
            quads += l.lay(t, BODY, 0, (0., i as f32 * 20.), Align::Left).count();
        }
        (quads, start.elapsed().as_secs_f64() * 1e6)
    };
    lay();
    let best = (0..50).map(|_| lay().1).fold(f64::MAX, f64::min);
    println!("{n} letters laid in {best:.0} microseconds");
    let start = Instant::now();
    let fresh = Letters::build(&fonts, system::body());
    println!("opened in {:.2} ms", start.elapsed().as_secs_f64() * 1e3);
    let start = Instant::now();
    // The optional light system face can follow the heading source.
    // Check and warm the face that actually paints the title.
    let (_, heading) = fresh.face(TITLE.into());
    let Source::Traced(t) = heading else {
        panic!("headings come from the game")
    };
    t.hurry();
    let all: String = (' '..='~').chain('\u{a0}'..='ÿ').collect();
    all.chars().for_each(|c| drop(heading.letter(c)));
    println!(
        "all headings traced after {:.0} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
}
