//! The original game has no boot slot or boot icons. Draw the new slot
//! through the same alpha filter and outline cache as stock inventory art.
use crate::gate::ui::picture::Picture;

pub(super) fn key(name: &str) -> Option<&'static str> {
    match name {
        "roadBootIcon" => Some("roadBootIcon"),
        "vesperBootIcon" => Some("vesperBootIcon"),
        "steelBootIcon" => Some("steelBootIcon"),
        "hunterBootIcon" => Some("hunterBootIcon"),
        "wharfBootIcon" => Some("wharfBootIcon"),
        "runnerBootIcon" => Some("runnerBootIcon"),
        "assaultBootIcon" => Some("assaultBootIcon"),
        _ => None,
    }
}

/// One of the drawn boots, by the name its item has.
pub(in crate::gate) fn picture(name: &str) -> Option<Picture> {
    let key = key(name)?;
    let (dark, body, light, trim) = match key {
        "vesperBootIcon" => (0x291e27, 0x542a3c, 0xa25159, 0xdfa669),
        "steelBootIcon" => (0x20232b, 0x535f70, 0xb0becb, 0xffd18a),
        "hunterBootIcon" => (0x212417, 0x454631, 0x868352, 0xd19c60),
        "wharfBootIcon" => (0x1b201d, 0x34372a, 0x76715b, 0xa88257),
        "runnerBootIcon" => (0x3e2113, 0x7d4320, 0xda8043, 0xffc872),
        "assaultBootIcon" => (0x13161b, 0x2a2e36, 0x666d77, 0x97a4ad),
        _ => (0x321f18, 0x573627, 0xab7247, 0xf5c275),
    };
    // Top to bottom. Dots are clear, 1..6 shade sole, leather, stitching and clasp.
    let rows = [
        "...........11111111...",
        ".........14545543331..",
        "........165311112241..",
        "........145444444541..",
        "........123443322221..",
        ".........1124565421...",
        ".........1244321331...",
        "........12344322331...",
        "........12443212331...",
        "........13433322321...",
        ".......123443223321...",
        ".......124334333221...",
        "......1234543333221...",
        "......1422655455321...",
        ".....1344256632221....",
        "...123544321233321....",
        ".13455443433223321....",
        "134443332233222221....",
        "123332222211111111....",
        "1122211111..122221....",
        ".11111.......1111.....",
    ];
    let mut rgba = vec![0; 22 * rows.len() * 4];
    let palette = [0, 0x100d0e, dark, body, light, trim, 0xffe6af];
    for (y, row) in rows.iter().enumerate() {
        if key == "vesperBootIcon" && y < 10 || key == "assaultBootIcon" && y < 5 {
            continue;
        }
        for (x, &c) in row.as_bytes().iter().enumerate() {
            if c == b'.' {
                continue;
            }
            let shade = match key {
                "steelBootIcon" if c >= b'3' && matches!(y, 7 | 10 | 12 | 16) => 2,
                "assaultBootIcon" if y > 5 && y < 13 && (x + y) % 3 == 0 && c >= b'3' => 5,
                "vesperBootIcon" if y == 10 && c > b'1' => 5,
                _ => usize::from(c - b'0'),
            };
            let [b, g, r, _] = u32::to_le_bytes(palette[shade]);
            rgba[(y * 22 + x) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Some(Picture {
        width: 22,
        height: rows.len(),
        rgba,
    })
}
