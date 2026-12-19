//! Shared reading rules of the story text formats (chronicle, manifest, conversation, quest, strings,
//! voice): line pieces, the number rules, name storage and key comparison.
//!
//! Every story loader reads its file line by line: a line ends after LF and is read in pieces of a fixed maximum
//! length. Two rules exist for a longer line: the rest becomes the next line ([`Overflow::Split`]: chronicle,
//! manifest, quest, episode texts) or the rest up to the LF is discarded ([`Overflow::Discard`]: conversation, string
//! and voice tables). [`split_pieces`] applies the rule to bytes, [`stream_pieces`] to an open resource (the member
//! read view of archive lookup §7 or a loose file).

use crate::archive::ResStream;

/// What happens to the rest of a line longer than the piece length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// The rest is read as the next line.
    Split,
    /// The rest up to and including its LF is discarded.
    Discard,
}

/// The line pieces of `bytes`: each ends after an LF, after `max` bytes, or at the end of the data.
pub fn split_pieces(bytes: &[u8], max: usize, overflow: Overflow) -> Vec<&[u8]> {
    let max = max.max(1);
    let mut out = Vec::new();
    let mut p = 0;
    while p < bytes.len() {
        let window = &bytes[p..bytes.len().min(p + max)];
        let n = window
            .iter()
            .position(|&b| b == b'\n')
            .map_or(window.len(), |i| i + 1);
        out.push(&window[..n]);
        p += n;
        if overflow == Overflow::Discard && n == max && window[n - 1] != b'\n' {
            p = bytes[p..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |i| p + i + 1);
        }
    }
    out
}

/// The line pieces of an open resource, read with a line buffer of `max + 1` bytes until no line is delivered.
pub fn stream_pieces(stream: &mut ResStream, max: usize, overflow: Overflow) -> Vec<Vec<u8>> {
    let max = max.max(1);
    let mut buf = vec![0u8; max + 1];
    let mut out = Vec::new();
    while let Some(n) = stream.read_line(&mut buf) {
        if n == 0 {
            break;
        }
        out.push(buf[..n].to_vec());
        if overflow == Overflow::Discard && n == max && buf[n - 1] != b'\n' {
            // Discard the rest of the line, up to and including its LF.
            loop {
                match stream.read_line(&mut buf) {
                    Some(k) if k > 0 && buf[k - 1] != b'\n' && k == max => continue,
                    _ => break,
                }
            }
        }
    }
    out
}

/// Piece lengths of the formats.
pub const PIECE_510: usize = 510;
pub const PIECE_1023: usize = 1023;
pub const PIECE_2046: usize = 2046;

/// Bytes of a stored name (the game's 32-byte name buffers).
pub const NAME_MAX: usize = 31;

/// The first `n` bytes of a value.
pub fn cut(b: &[u8], n: usize) -> &[u8] {
    &b[..b.len().min(n)]
}

/// ASCII case folding (`A`-`Z` to `a`-`z`).
pub fn fold(b: &[u8]) -> Vec<u8> {
    b.to_ascii_lowercase()
}

/// The comparison key of names and keys compared ASCII case-insensitively on their first 31 bytes.
pub fn key31(b: &[u8]) -> Vec<u8> {
    fold(cut(b, NAME_MAX))
}

/// ASCII case-insensitive equality on the first 31 bytes.
pub fn eq31(a: &[u8], b: &[u8]) -> bool {
    cut(a, NAME_MAX).eq_ignore_ascii_case(cut(b, NAME_MAX))
}

/// The line without its line end (trailing CR and LF bytes).
pub fn strip_line_end(line: &[u8]) -> &[u8] {
    let mut n = line.len();
    while n > 0 && matches!(line[n - 1], b'\r' | b'\n') {
        n -= 1;
    }
    &line[..n]
}

/// **dec**: an optional `+` or `-`, then decimal digits, read up to the first other byte; 0 without leading digits.
/// Values beyond 32 bits wrap (implementation-defined, none shipped).
pub fn parse_dec(tok: &[u8]) -> i32 {
    let (neg, rest) = sign(tok);
    let mut v: i32 = 0;
    for &b in rest.iter().take_while(|b| b.is_ascii_digit()) {
        v = v.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    if neg { v.wrapping_neg() } else { v }
}

fn sign(tok: &[u8]) -> (bool, &[u8]) {
    match tok.first() {
        Some(b'-') => (true, &tok[1..]),
        Some(b'+') => (false, &tok[1..]),
        _ => (false, tok),
    }
}

/// **hex**: an optional `+` or `-`, an optional `0x`/`0X`, then hexadecimal digits of either case, read up to the
/// first other byte, modulo 2^32 (a `-` negates). `None` (unparsed) when there is no hexadecimal digit.
///
/// A token `0x` followed by no hexadecimal digit is read as the digit `0` (value 0) — chronicle does not settle
/// this case (no shipped token has it).
pub fn parse_hex(tok: &[u8]) -> Option<u32> {
    let (neg, rest) = sign(tok);
    let digits = |s: &[u8]| -> Option<u32> {
        let mut v: u32 = 0;
        let mut any = false;
        for &b in s {
            let d = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => break,
            };
            v = v.wrapping_mul(16).wrapping_add(u32::from(d));
            any = true;
        }
        any.then_some(v)
    };
    let v = match rest {
        [b'0', b'x' | b'X', tail @ ..] => digits(tail).or(Some(0)),
        _ => digits(rest),
    }?;
    Some(if neg { v.wrapping_neg() } else { v })
}

/// **real**: a decimal number with optional sign, fraction and exponent, read up to the first byte that does not fit;
/// 0 when nothing fits.
pub fn parse_real(tok: &[u8]) -> f64 {
    let mut i = 0;
    if matches!(tok.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let int_start = i;
    while i < tok.len() && tok[i].is_ascii_digit() {
        i += 1;
    }
    let mut mant_digits = i - int_start;
    if i < tok.len() && tok[i] == b'.' {
        let f = i + 1;
        let mut j = f;
        while j < tok.len() && tok[j].is_ascii_digit() {
            j += 1;
        }
        if mant_digits > 0 || j > f {
            mant_digits += j - f;
            i = j;
        }
    }
    if mant_digits == 0 {
        return 0.0;
    }
    if i < tok.len() && matches!(tok[i], b'e' | b'E') {
        let mut j = i + 1;
        if j < tok.len() && matches!(tok[j], b'+' | b'-') {
            j += 1;
        }
        let d = j;
        while j < tok.len() && tok[j].is_ascii_digit() {
            j += 1;
        }
        if j > d {
            i = j;
        }
    }
    std::str::from_utf8(&tok[..i])
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// The chronicle tokenizer: the first token ends at
/// SPACE, TAB, CR or LF; every later token also at a comma; runs of delimiters are one separator.
pub fn chronicle_tokens(line: &[u8]) -> Vec<&[u8]> {
    let first_delim = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let later_delim = |b: u8| first_delim(b) || b == b',';
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() && first_delim(line[i]) {
        i += 1;
    }
    if i >= line.len() {
        return out;
    }
    let s = i;
    while i < line.len() && !first_delim(line[i]) {
        i += 1;
    }
    out.push(&line[s..i]);
    loop {
        while i < line.len() && later_delim(line[i]) {
            i += 1;
        }
        if i >= line.len() {
            return out;
        }
        let s = i;
        while i < line.len() && !later_delim(line[i]) {
            i += 1;
        }
        out.push(&line[s..i]);
    }
}

/// White space of the conversation and quest readers: SPACE, TAB, LF, VT, FF, CR.
pub fn is_c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Maximal runs of non-white-space bytes ([`is_c_space`]).
pub fn space_tokens(line: &[u8]) -> Vec<&[u8]> {
    line.split(|&b| is_c_space(b))
        .filter(|t| !t.is_empty())
        .collect()
}

/// The data lines of a text file with their tokens (as written), for the keyword-table and line-hash summaries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataLines {
    pub lines: Vec<Vec<Vec<u8>>>,
}

impl DataLines {
    pub fn push(&mut self, tokens: &[&[u8]]) {
        self.lines.push(tokens.iter().map(|t| t.to_vec()).collect());
    }
}
