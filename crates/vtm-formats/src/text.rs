//! Line reading, word splitting and number words shared by the text formats of the model family (nms §3,
//! nam §3).
//!
//! * A line is at most [`LINE_MAX`] bytes; a longer line is read as several lines.
//! * The lines are read with the read view of the source: an archive member delivers its last line even without a
//!   line end (its end flag stays clear after a read that consumes the last bytes, archive lookup §7); a loose file
//!   drops a last line without a line end (the read that meets the end of the file sets its end flag).
//! * Words are separated by space, tab, CR and LF; runs of separators count as one.

use crate::archive::{MemberStream, ResStream};

/// The longest line, in bytes; the line buffer holds one more byte for the terminator.
pub const LINE_MAX: usize = 511;

/// Reads every line of a stream: a line is delivered when the read gave one and the end flag is still clear.
pub fn read_lines(stream: &mut ResStream) -> Vec<Vec<u8>> {
    read_lines_max(stream, LINE_MAX)
}

/// [`read_lines`] with reads of at most `max` bytes per line (a longer line continues as the next line).
pub fn read_lines_max(stream: &mut ResStream, max: usize) -> Vec<Vec<u8>> {
    let mut buf = vec![0u8; max + 1];
    let mut out = Vec::new();
    while let Some(n) = stream.read_line(&mut buf) {
        if stream.eof() {
            break;
        }
        out.push(c_string(&buf[..n]).to_vec());
    }
    out
}

/// The lines of an archive member's bytes (the member read view).
pub fn member_lines(bytes: &[u8]) -> Vec<Vec<u8>> {
    read_lines(&mut ResStream::Member(MemberStream::new(bytes.to_vec())))
}

/// The lines of an archive member's bytes with reads of at most `max` bytes.
pub fn member_lines_max(bytes: &[u8], max: usize) -> Vec<Vec<u8>> {
    read_lines_max(
        &mut ResStream::Member(MemberStream::new(bytes.to_vec())),
        max,
    )
}

/// A delivered line as the text reader sees it: up to its first NUL byte.
fn c_string(line: &[u8]) -> &[u8] {
    line.iter()
        .position(|&b| b == 0)
        .map_or(line, |i| &line[..i])
}

/// True for the word separators: space, tab, CR, LF.
pub fn is_separator(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// The words of a line, in order.
pub fn words(line: &[u8]) -> Vec<&[u8]> {
    line.split(|&b| is_separator(b))
        .filter(|w| !w.is_empty())
        .collect()
}

/// An integer word: an optional sign and the decimal digits that follow; the rest of the word is ignored, a word
/// without leading digits reads as 0. Values beyond 32 bits wrap.
pub fn int_word(w: &[u8]) -> i32 {
    let (neg, digits) = match w.first() {
        Some(b'-') => (true, &w[1..]),
        Some(b'+') => (false, &w[1..]),
        _ => (false, w),
    };
    let mut v: i32 = 0;
    for &b in digits.iter().take_while(|b| b.is_ascii_digit()) {
        v = v.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    if neg { v.wrapping_neg() } else { v }
}

/// The length of the longest prefix of `w` that forms a decimal real number: optional sign, digits, optional `.`
/// and digits (at least one digit in all), optional exponent (`e` or `E`, optional sign, at least one digit).
/// `None` when no prefix is a number.
pub fn real_prefix_len(w: &[u8]) -> Option<usize> {
    let mut i = 0;
    if matches!(w.first(), Some(b'-' | b'+')) {
        i = 1;
    }
    let int_digits = w[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    i += int_digits;
    let mut frac_digits = 0;
    if w.get(i) == Some(&b'.') {
        frac_digits = w[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
        if int_digits + frac_digits > 0 {
            i += 1 + frac_digits;
        }
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if matches!(w.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(w.get(j), Some(b'-' | b'+')) {
            j += 1;
        }
        let exp_digits = w[j.min(w.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if exp_digits > 0 {
            i = j + exp_digits;
        }
    }
    Some(i)
}

/// The value of a real prefix as a double (the decimal text read to the nearest double).
fn prefix_value(w: &[u8], n: usize) -> f64 {
    std::str::from_utf8(&w[..n])
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// A real word read to the nearest double, then stored as a 32-bit float; a word without a number reads as 0.
pub fn real_word(w: &[u8]) -> f32 {
    real_prefix_len(w).map_or(0.0, |n| prefix_value(w, n) as f32)
}

/// Reads a real at the start of `w`: the value (stored as a 32-bit float) and the bytes consumed, or `None`.
pub fn real_at(w: &[u8]) -> Option<(f32, usize)> {
    real_prefix_len(w).map(|n| (prefix_value(w, n) as f32, n))
}
