//! Stand-in lettering for runs without the game files. Every letter is a plain
//! block of roughly the width that the installed faces give its kind, so
//! windows lay out much as they do in play. No game data is copied here.
use crate::present::UiImages;
use vtm_formats::nfd::{Font, Glyph};

/// File name, line height, capital height and the widths of narrow, ordinary
/// and wide letters.
const FACES: [(&[u8], i32, i32, [i32; 3]); 5] = [
    (b"defaultFont10", 10, 7, [3, 6, 8]),
    (b"defaultFont15", 15, 9, [4, 7, 11]),
    (b"morpheus20", 20, 14, [5, 10, 14]),
    (b"defaultFont20", 20, 12, [5, 9, 14]),
    (b"morpheus15", 15, 10, [4, 8, 11]),
];

fn kind(c: u8) -> usize {
    match c {
        b' ' | b'.' | b',' | b':' | b';' | b'\'' | b'|' | b'!' | b'i' | b'j' | b'l' | b'I'
        | b'(' | b')' | b'[' | b']' | b'/' | b'f' | b't' | b'r' | b'-' => 0,
        b'm' | b'w' | b'M' | b'W' | b'%' | b'@' | b'Q' | b'O' | b'G' => 2,
        _ => 1,
    }
}

fn face(line: i32, tall: i32, widths: [i32; 3]) -> Font {
    let width = widths[2] as u32;
    let glyphs = (0..=255u8)
        .map(|c| {
            let advance = widths[kind(c)];
            let visible = c > b' ' && c != 127;
            let height = match c {
                b'.' | b',' => 2,
                b'a'..=b'z' if !b"bdfhklt".contains(&c) => tall * 3 / 4,
                _ => tall,
            };
            Glyph {
                x_offset: 0,
                y_offset: if b"gjpqy,".contains(&c) { -2 } else { 0 },
                width: if visible { advance - 1 } else { 0 },
                height: if visible { height } else { 0 },
                advance,
                atlas_column: if c >= b' ' { 0 } else { -1 },
            }
        })
        .collect();
    Font {
        nominal_size: line,
        atlas_width: width,
        atlas_height: tall as u32,
        glyphs,
        atlas: vec![255; (width * tall as u32) as usize],
    }
}

/// The five faces of the canvas without any game file.
pub(in crate::gate) fn stand_ins() -> UiImages {
    let mut images = UiImages::new(None);
    for (name, line, tall, widths) in FACES {
        images.lend(name, face(line, tall, widths));
    }
    images
}

#[test]
fn stand_ins_measure_letters_by_their_kind() {
    let mut images = stand_ins();
    let body = images.font(b"defaultFont15").unwrap();
    assert_eq!(body.text_width(b"iam"), 4 + 7 + 11);
    assert_eq!(FACES.len(), 5);
}
