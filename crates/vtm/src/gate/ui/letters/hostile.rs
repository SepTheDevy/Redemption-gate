//! Fonts that lie about themselves, and callers with impossible numbers.
//! Nothing here may panic, hang or ask for a lot of memory.
use super::{
    tests::{free, letters},
    *,
};
use std::time::{Duration, Instant};

/// The same numbers in every run.
struct Dice(u32);
impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % below.max(1)
    }
}

/// Everything the letters ask a font for.
fn use_up(bytes: Vec<u8>) {
    let Ok(f) = ttf::Face::parse(bytes) else {
        return;
    };
    for c in ['H', 'o', 'é', '\u{1f600}', '\u{ffff}'] {
        if let Some(g) = f.glyph(c) {
            let _ = (f.advance(g), f.outline(g));
        }
        f.kern('o', c);
    }
}

/// The limit is wide: other programs may use the whole machine meanwhile.
fn soon(what: &str, work: impl FnOnce()) {
    let start = Instant::now();
    work();
    let took = start.elapsed();
    assert!(took < Duration::from_secs(40), "{what} took {took:?}");
}

#[test]
fn fonts_with_random_bytes_are_harmless() {
    let mut dice = Dice(77);
    for turn in 0..6000 {
        let mut bytes = if turn % 2 == 0 {
            testfont::font()
        } else {
            testfont::new_font()
        };
        for _ in 0..1 + turn % 8 {
            let at = dice.next(bytes.len());
            bytes[at] = dice.next(256) as u8;
        }
        if turn % 5 == 0 {
            bytes.truncate(dice.next(bytes.len()));
        }
        use_up(bytes);
    }
}

/// Lists that point at each other and claim the most entries they can.
#[test]
fn endless_lists_of_distances_end_soon() {
    let glyphs: Vec<u16> = (1..=96).collect();
    let put = |b: &mut [u8], at: usize, words: &[usize]| {
        for (i, w) in words.iter().enumerate() {
            b[at + i * 2..at + i * 2 + 2].copy_from_slice(&(*w as u16).to_be_bytes());
        }
    };
    soon("many features", || {
        let mut b: Vec<u8> = (0..400_000u32)
            .flat_map(|i| (i as u16).to_be_bytes())
            .collect();
        put(&mut b, 0, &[1, 0, 10, 60_000, 200]);
        put(&mut b, 10, &[1]);
        b[12..16].copy_from_slice(b"latn");
        put(&mut b, 16, &[20, 4, 0, 0, 0, 65_535]);
        for f in 0..65_536 {
            let at = 60_002 + f * 6;
            b[at..at + 4].copy_from_slice(b"kern");
            put(&mut b, at + 4, &[f]);
        }
        gpos::pairs(&b, &glyphs, &mut [0; 96 * 96]);
    });
    soon("many classes", || {
        let mut b = vec![0; 600_000];
        put(&mut b, 0, &[1, 0, 10, 30, 44]);
        put(&mut b, 10, &[1]);
        b[12..16].copy_from_slice(b"latn");
        put(&mut b, 16, &[8, 4, 0, 0, 0xffff, 1, 0]);
        put(&mut b, 30, &[1]);
        b[32..36].copy_from_slice(b"kern");
        put(&mut b, 36, &[8, 0, 1, 0]);
        // One lookup with as many parts as a list can hold, all the same.
        put(&mut b, 44, &[1, 4, 2, 0, 65_535]);
        for i in 0..65_535 {
            put(&mut b, 54 + i * 2, &[40_000]);
        }
        // Every glyph is covered, none is found in the endless classes.
        put(&mut b, 40_048, &[2, 20, 4, 0, 40, 40, 1, 1, 0]);
        put(&mut b, 40_068, &[2, 1, 0, 0xffff, 0]);
        put(&mut b, 40_088, &[2, 0xffff]);
        for i in 0..80_000 {
            put(&mut b, 40_092 + i * 6, &[0xfffe, 0xffff, 1]);
        }
        gpos::pairs(&b, &glyphs, &mut [0; 96 * 96]);
    });
    soon("many old tables", || {
        let mut font = testfont::font();
        let kern = font
            .windows(12)
            .position(|w| w == [0, 0, 0, 1, 0, 0, 0, 20, 0, 1, 0, 1])
            .expect("the old table");
        let at = font.len();
        let mut b = vec![0; 700_000];
        put(&mut b, 0, &[0, 65_535]);
        for i in 0..65_535 {
            // Six bytes each, and each claims to hold all that follows.
            put(&mut b, 4 + i * 6, &[6, 6, 1]);
        }
        let entry = font[..kern]
            .windows(4)
            .position(|w| w == b"kern")
            .expect("its entry");
        font[entry + 8..entry + 12].copy_from_slice(&(at as u32).to_be_bytes());
        font[entry + 12..entry + 16].copy_from_slice(&(b.len() as u32).to_be_bytes());
        font.extend(b);
        assert!(ttf::Face::parse(font).is_ok(), "only distances are missing");
    });
}

#[test]
fn impossible_numbers_do_no_harm() {
    let mut l = letters();
    for scale in [f32::NAN, f32::INFINITY, -3., 0., 1e30, 2.] {
        l.set_scale(scale);
        assert!((0.25..=16.).contains(&l.scale()));
    }
    let wild = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 0.];
    for w in wild {
        let style = Style::from(BODY).zoom(w);
        assert!(
            l.width("Hoxo", style) > 0.,
            "a text of any zoom has a length"
        );
        for align in [Align::Left, Align::Center, Align::Right] {
            let _ = l.lay("Hoxo", style, 0, (w, w), align).count();
            let _ = l.lay("Hoxo", BODY, 0, (w, w), align).count();
            let mut out = vec![];
            let line = [Bit::Key("H", 0), Bit::Gap(w), Bit::Picture(1, w, w)];
            l.lay_line(&line, BODY, (w, w), align, &mut out);
        }
        for text in ["", " ", "Hox o\n\n x"] {
            let _ = (l.wrap(text, BODY, w), l.shorten(text, BODY, w));
            let _ = l.wrap_line(&[Bit::Text(text, 0), Bit::Gap(w)], BODY, w);
            let _ = l.filling(text, BODY, w, w);
        }
    }
}

/// With and without lengths of today, at widths between nothing and enough.
#[test]
fn a_shortened_text_always_fits() {
    let mut dice = Dice(5);
    for l in [letters(), free()] {
        for _ in 0..3000 {
            let text: String = (0..dice.next(14))
                .map(|_| ['H', 'o', 'x', ' ', '-', '1', 'é'][dice.next(7)])
                .collect();
            let width = dice.next(1200) as f32 / 10.;
            let cut = l.shorten(&text, BODY, width);
            assert!(l.width(&cut, BODY) <= width, "{text:?} at {width}: {cut:?}");
        }
    }
}

/// The fonts of this computer whole, and with cut and changed bytes.
#[test]
#[ignore = "Reads the fonts of this computer"]
fn broken_copies_of_real_fonts_are_harmless() {
    let mut dice = Dice(99);
    for path in system::known(&system::folders()) {
        let whole = std::fs::read(&path).expect("a font of this computer");
        let start = Instant::now();
        let face = ttf::Face::parse(whole.clone()).expect("a whole font");
        let opened = start.elapsed();
        for c in '0'..='9' {
            let digit = face.glyph(c).and_then(|g| face.outline(g).ok()?.bounds());
            let [_, low, _, _] = digit.expect("a digit");
            assert!(low > -0.05, "{c} hangs below the line");
        }
        let pairs = ["AV", "To", "Wa", "P.", "Ty"];
        let closer = pairs.iter().filter(|p| {
            let [a, b] = [0, 1].map(|i| char::from(p.as_bytes()[i]));
            face.kern(a, b) < 0.
        });
        let closer = closer.count();
        let (mut read, mut longest) = (0, Duration::ZERO);
        for turn in 0..500 {
            let mut bytes = whole.clone();
            // Half of the changes hit the list of the tables at the start.
            let part = if turn % 2 == 0 { 400 } else { bytes.len() };
            for _ in 0..1 + turn % 30 {
                let at = dice.next(part);
                bytes[at] = dice.next(256) as u8;
            }
            if turn % 5 == 0 {
                bytes.truncate(dice.next(bytes.len()));
            }
            let start = Instant::now();
            if let Ok(f) = ttf::Face::parse(bytes) {
                read += 1;
                for c in (' '..='~').chain('À'..='ÿ') {
                    let g = f.glyph(c).unwrap_or(0);
                    let _ = (f.advance(g), f.outline(g).map(|o| o.bounds()));
                }
            }
            longest = longest.max(start.elapsed());
        }
        let name = path.file_name().unwrap_or_default().display();
        println!(
            "{name}: opened in {opened:?}, {closer} of 5 pairs closer, {read} of 500 broken ones read, longest {longest:?}"
        );
        assert!(longest < Duration::from_secs(1));
    }
}
