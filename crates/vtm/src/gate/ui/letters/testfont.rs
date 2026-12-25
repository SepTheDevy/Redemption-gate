//! A tiny font made of a few boxes and a ring, written byte by byte. Tests
//! need no font of the computer and none of the game.

/// Every other printable character looks like `H`: a box from 100 to 600, 700
/// high, 700 wide. `o` is a ring of radius 250 around (300, 250), `é` the ring
/// with a small box on top, `x` a box 500 high, `-` a bar.
pub(super) const EM: f32 = 1000.;

/// One character table, distances in the old `kern` table.
pub(super) fn font() -> Vec<u8> {
    build(false)
}
/// Both character tables and distances in `GPOS`, which win over `kern`.
pub(super) fn new_font() -> Vec<u8> {
    build(true)
}

fn words(v: &[i32]) -> Vec<u8> {
    v.iter().flat_map(|w| (*w as u16).to_be_bytes()).collect()
}
fn long(v: usize) -> [u8; 4] {
    (v as u32).to_be_bytes()
}

/// Points are x, y and whether they lie on the line.
fn glyph(contours: &[&[(i32, i32, bool)]]) -> Vec<u8> {
    let mut out = words(&[contours.len() as i32, 0, 0, 0, 0]);
    let mut end = -1;
    for c in contours {
        end += c.len() as i32;
        out.extend(words(&[end]));
    }
    out.extend(words(&[0]));
    let points: Vec<_> = contours.iter().copied().flatten().collect();
    out.extend(points.iter().map(|p| u8::from(p.2)));
    let mut last = 0;
    for x in points.iter().map(|p| p.0) {
        out.extend(words(&[x - last]));
        last = x;
    }
    last = 0;
    for y in points.iter().map(|p| p.1) {
        out.extend(words(&[y - last]));
        last = y;
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

fn square([l, b, r, t]: [i32; 4]) -> Vec<u8> {
    glyph(&[&[(l, b, true), (l, t, true), (r, t, true), (r, b, true)]])
}

fn ring() -> Vec<u8> {
    let circle = |r: i32, turn: bool| {
        let mut c: Vec<_> = [
            (-1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
            (1, 0),
            (1, -1),
            (0, -1),
            (-1, -1),
        ]
        .iter()
        .enumerate()
        .map(|(i, (x, y))| (300 + x * r, 250 + y * r, i % 2 == 0))
        .collect();
        if turn {
            c.reverse();
        }
        c
    };
    glyph(&[&circle(250, false), &circle(100, true)])
}

/// The ring, and the box at a quarter of its size above it.
fn accented() -> Vec<u8> {
    let mut out = words(&[-1, 0, 0, 0, 0]);
    out.extend(words(&[0x0022, 2])); // more parts follow, small offsets
    out.extend([0, 0]);
    out.extend(words(&[0x000b, 1, 200, 550, 16384 / 4])); // words, scale
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

fn glyph_of(c: u8) -> usize {
    match c {
        b' ' => 4,
        b'o' => 2,
        b'-' => 5,
        b'x' => 6,
        0xe9 => 3,
        _ => 1,
    }
}

/// Character table 4: one part per character, and the closing part.
fn basic() -> Vec<u8> {
    let codes: Vec<i32> = (0x20..0x7f).chain([0xe9]).collect();
    let n = codes.len() as i32 + 1;
    let each = |f: &dyn Fn(i32) -> i32, last: i32| -> Vec<u8> {
        words(
            &codes
                .iter()
                .map(|c| f(*c))
                .chain([last])
                .collect::<Vec<_>>(),
        )
    };
    let mut out = words(&[4, 16 + n * 8, 0, n * 2, 0, 0, 0]);
    out.extend(each(&|c| c, 0xffff));
    out.extend(words(&[0]));
    out.extend(each(&|c| c, 0xffff));
    out.extend(each(&|c| glyph_of(c as u8) as i32 - c, 1));
    out.extend(each(&|_| 0, 0));
    out
}

/// Character table 12: capitals as one group, and a sign beyond 16 bits.
fn full() -> Vec<u8> {
    let mut out = words(&[12, 0]);
    out.extend([long(16 + 3 * 12), long(0), long(3)].concat());
    for (from, to, glyph) in [(0x48, 0x48, 1), (0x6f, 0x6f, 2), (0x1f600, 0x1f601, 2)] {
        out.extend([long(from), long(to), long(glyph)].concat());
    }
    out
}

/// Pair adjustment: H before o by a list, o before H by classes.
fn gpos() -> Vec<u8> {
    let mut out = words(&[1, 0, 10, 30, 44]);
    out.extend(words(&[1]));
    out.extend(b"latn");
    out.extend(words(&[8, 4, 0, 0, 0xffff, 1, 0]));
    out.extend(words(&[1]));
    out.extend(b"kern");
    out.extend(words(&[8, 0, 1, 0]));
    out.resize(44, 0);
    out.extend(words(&[1, 4, 2, 0, 2, 10, 34]));
    // A list: format, cover, values, one set with one pair.
    out.extend(words(&[1, 18, 4, 0, 1, 12, 1, 2, -80, 1, 1, 1]));
    // Classes: glyph 2 is class 1 on the left, glyph 1 is class 1 on the right.
    out.extend(words(&[2, 24, 4, 0, 30, 38, 2, 2, 0, 0, 0, -60]));
    out.extend(words(&[1, 1, 2]));
    out.extend(words(&[1, 2, 1, 1]));
    out.extend(words(&[1, 1, 1, 1]));
    out
}

fn build(new: bool) -> Vec<u8> {
    let shapes = [
        square([100, 0, 500, 700]),
        square([100, 0, 600, 700]),
        ring(),
        accented(),
        vec![],
        square([50, 200, 350, 300]),
        square([50, 0, 450, 500]),
    ];
    let mut loca = vec![];
    let mut glyf = vec![];
    for s in &shapes {
        loca.extend(long(glyf.len()));
        glyf.extend(s);
    }
    loca.extend(long(glyf.len()));
    let widths = [600, 700, 600, 600, 300, 400, 500];
    let mut head = vec![0; 54];
    head[18..20].copy_from_slice(&(EM as u16).to_be_bytes());
    head[51] = 1;
    let mut hhea = vec![0; 36];
    hhea[35] = widths.len() as u8;
    let maxp = words(&[1, 0, widths.len() as i32]);
    let mut cmap = words(&[0, if new { 2 } else { 1 }, 3, 1]);
    cmap.extend(long(if new { 20 } else { 12 }));
    if new {
        cmap.extend(words(&[3, 10]));
        cmap.extend(long(20 + basic().len()));
    }
    cmap.extend(basic());
    if new {
        cmap.extend(full());
    }
    let mut tables = vec![
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (
            b"hmtx",
            words(&widths.iter().flat_map(|w| [*w, 0]).collect::<Vec<_>>()),
        ),
        (b"kern", words(&[0, 1, 0, 20, 1, 1, 6, 0, 0, 1, 2, -100])),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    if new {
        tables.push((b"GPOS", gpos()));
    }
    let mut out = vec![0, 1, 0, 0];
    out.extend(words(&[tables.len() as i32, 0, 0, 0]));
    let mut at = out.len() + tables.len() * 16;
    for (tag, body) in &tables {
        out.extend(*tag);
        out.extend([long(0), long(at), long(body.len())].concat());
        at += body.len().next_multiple_of(4);
    }
    for (_, body) in &tables {
        out.extend(body);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}
