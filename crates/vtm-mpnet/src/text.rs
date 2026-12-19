//! Text fields of the lobby datagrams and the session messages: a field
//! of 32 bytes holds at most 31 bytes of text (Windows-1252, as typed) followed by zero bytes; a receiver keeps the
//! bytes before the first zero byte, at most 31.

/// The size of a text field.
pub const FIELD: usize = 32;
/// The longest text a field holds.
pub const MAX_TEXT: usize = 31;

/// The 32 bytes of a text field: the text cut to 31 bytes, then zero bytes (a zero byte inside the text ends it).
pub fn field(text: &[u8]) -> [u8; FIELD] {
    let mut out = [0u8; FIELD];
    for (o, b) in out.iter_mut().zip(text.iter().take(MAX_TEXT)) {
        if *b == 0 {
            break;
        }
        *o = *b;
    }
    out
}

/// Appends a text field to `out`.
pub fn put(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&field(text));
}

/// The text a receiver keeps from a field (or from any byte run): the bytes before the first zero byte, at most 31.
pub fn take(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .take(MAX_TEXT)
        .take_while(|b| **b != 0)
        .copied()
        .collect()
}

/// Cuts a text to 31 bytes (and at a zero byte), as every text the game keeps (game name, player name, password).
pub fn cut(text: &[u8]) -> Vec<u8> {
    take(text)
}

/// The text of an 8-bit (Windows-1252) byte string as a Rust string, for the DirectPlay calls that take one (session
/// name, password: `vtm-dplay` README, Q2218 "converting the game's Windows-1252 text is the caller's").
pub fn cp1252_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|b| cp1252_char(*b)).collect()
}

/// The inverse of [`cp1252_to_string`]: characters outside Windows-1252 become `?`.
pub fn string_to_cp1252(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| {
            (0u16..=255)
                .find(|b| cp1252_char(*b as u8) == c)
                .map_or(b'?', |b| b as u8)
        })
        .collect()
}

const HIGH: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

fn cp1252_char(b: u8) -> char {
    if (0x80..0xA0).contains(&b) {
        char::from_u32(u32::from(HIGH[usize::from(b - 0x80)])).unwrap_or('?')
    } else {
        char::from(b)
    }
}
