//! A line split into command word and argument and the ways commands read their
//! argument.

/// Bytes of a line that are interpreted.
pub const LINE_BYTES: usize = 255;

/// A line split into its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split<'a> {
    /// Empty, or only separators: nothing runs.
    Empty,
    /// The command word and the argument (`None` = no argument).
    Command {
        word: &'a [u8],
        argument: Option<&'a [u8]>,
    },
}

/// A separator of the command word: space, comma, tab, line feed, carriage return.
fn is_separator(b: u8) -> bool {
    matches!(b, b' ' | b',' | b'\t' | b'\n' | b'\r')
}

fn is_line_break(b: u8) -> bool {
    matches!(b, b'\n' | b'\r')
}

/// A blank as the integer and number readers skip it (C white space).
fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Split a line: only its first [`LINE_BYTES`] count; leading separators are skipped, the word runs to the
/// next separator; exactly one separator is dropped after it; the argument is the rest with leading line breaks
/// skipped, up to the next line break; leading spaces and commas are kept; nothing left = no argument.
pub fn split(line: &[u8]) -> Split<'_> {
    let line = &line[..line.len().min(LINE_BYTES)];
    let Some(start) = line.iter().position(|&b| !is_separator(b)) else {
        return Split::Empty;
    };
    let rest = &line[start..];
    let end = rest
        .iter()
        .position(|&b| is_separator(b))
        .unwrap_or(rest.len());
    let word = &rest[..end];
    let mut after = rest.get(end + 1..).unwrap_or(&[]);
    while let Some((&b, tail)) = after.split_first()
        && is_line_break(b)
    {
        after = tail;
    }
    let arg_end = after
        .iter()
        .position(|&b| is_line_break(b))
        .unwrap_or(after.len());
    let argument = &after[..arg_end];
    Split::Command {
        word,
        argument: (!argument.is_empty()).then_some(argument),
    }
}

/// **words**: split at spaces, tabs, line feeds and carriage returns, empty pieces skipped.
pub fn words(arg: Option<&[u8]>) -> Vec<&[u8]> {
    arg.unwrap_or_default()
        .split(|&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        .filter(|w| !w.is_empty())
        .collect()
}

/// **location words**: as [`words`], with the comma as a further separator.
pub fn location_words(arg: Option<&[u8]>) -> Vec<&[u8]> {
    arg.unwrap_or_default()
        .split(|&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b','))
        .filter(|w| !w.is_empty())
        .collect()
}

/// **switch**: the first word; `off` (any case) is off, any other word on, no argument (or no word) off.
pub fn switch(arg: Option<&[u8]>) -> bool {
    words(arg)
        .first()
        .is_some_and(|w| !w.eq_ignore_ascii_case(b"off"))
}

/// Read a signed integer at the start of `s` after blanks: `(value, bytes used)`, `None` without a digit. `radix_any`
/// also accepts `0x…` hexadecimal and leading-`0` octal (`advance`, §4.2). Values beyond the 32-bit range saturate (I).
fn scan_int(s: &[u8], radix_any: bool) -> Option<(i32, usize)> {
    let mut i = s.iter().position(|&b| !is_blank(b)).unwrap_or(s.len());
    let mut negative = false;
    if let Some(&c) = s.get(i)
        && (c == b'+' || c == b'-')
    {
        negative = c == b'-';
        i += 1;
    }
    let mut radix = 10;
    if radix_any && s.get(i) == Some(&b'0') {
        if matches!(s.get(i + 1), Some(b'x' | b'X'))
            && s.get(i + 2).is_some_and(u8::is_ascii_hexdigit)
        {
            radix = 16;
            i += 2;
        } else {
            radix = 8;
        }
    }
    let digits = s[i..]
        .iter()
        .take_while(|&&b| (b as char).is_digit(radix))
        .count();
    if digits == 0 {
        return None;
    }
    let mut v: i64 = 0;
    for &b in &s[i..i + digits] {
        let d = i64::from((b as char).to_digit(radix).unwrap_or(0));
        v = (v * i64::from(radix) + d).min(i64::from(u32::MAX) + 1);
    }
    let v = if negative { -v } else { v };
    let v = v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Some((v, i + digits))
}

/// Read a decimal number (sign, digits, optional fraction and exponent) at the start of `s` after blanks.
fn scan_float(s: &[u8]) -> Option<(f32, usize)> {
    let start = s.iter().position(|&b| !is_blank(b)).unwrap_or(s.len());
    let mut i = start;
    if matches!(s.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_digits = s[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    i += int_digits;
    let mut frac_digits = 0;
    if s.get(i) == Some(&b'.') {
        frac_digits = s[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
        if int_digits + frac_digits > 0 {
            i += 1 + frac_digits;
        }
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let exp_digits = s[j..].iter().take_while(|b| b.is_ascii_digit()).count();
        if exp_digits > 0 {
            i = j + exp_digits;
        }
    }
    let text = std::str::from_utf8(&s[start..i]).ok()?;
    Some((text.parse::<f32>().ok()?, i))
}

/// **integer**: the leading integer of the argument: blanks skipped, an optional sign, decimal digits up to the first
/// other character; no digits (or no argument) = 0.
pub fn integer(arg: Option<&[u8]>) -> i32 {
    arg.and_then(|a| scan_int(a, false)).map_or(0, |(v, _)| v)
}

/// The leading integer of the argument as [`integer`] reads it, `None` when it has no digit or there is no argument
///
pub fn leading_integer(arg: Option<&[u8]>) -> Option<i32> {
    arg.and_then(|a| scan_int(a, false)).map(|(v, _)| v)
}

/// **numbers** (integers): the integers read from the start of the argument, separated by blanks; reading stops at
/// the first item that is not a number. `radix_any`: also `0x…` and leading-`0` octal (`advance`).
pub fn integers(arg: Option<&[u8]>, radix_any: bool) -> Vec<i32> {
    let mut s = arg.unwrap_or_default();
    let mut out = Vec::new();
    while let Some((v, used)) = scan_int(s, radix_any) {
        out.push(v);
        s = &s[used..];
    }
    out
}

/// **numbers** (decimal numbers): as [`integers`], each item a decimal number.
pub fn numbers(arg: Option<&[u8]>) -> Vec<f32> {
    let mut s = arg.unwrap_or_default();
    let mut out = Vec::new();
    while let Some((v, used)) = scan_float(s) {
        out.push(v);
        s = &s[used..];
    }
    out
}

/// **word then numbers** (`stcmd`, `shadow`): the first word (`None` without one) and the rest of the argument after
/// it.
pub fn first_word_rest(arg: Option<&[u8]>) -> Option<(&[u8], &[u8])> {
    let s = arg?;
    let start = s
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'))?;
    let len = s[start..]
        .iter()
        .take_while(|&&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        .count();
    Some((&s[start..start + len], &s[start + len..]))
}

/// A leading integer then decimal numbers, each read as §4.2 reads numbers (reading stops at the first item that is
/// not a number): `None` when there is no leading integer (`shadow` rev 3, `stcmd`).
pub fn integer_then_numbers(arg: Option<&[u8]>) -> Option<(i32, Vec<f32>)> {
    let s = arg.unwrap_or_default();
    let (v, used) = scan_int(s, false)?;
    Some((v, numbers(Some(&s[used..]))))
}

/// Whether the argument is absent or blanks only.
pub fn blank(arg: Option<&[u8]>) -> bool {
    arg.is_none_or(|a| a.iter().all(|&b| is_blank(b)))
}
