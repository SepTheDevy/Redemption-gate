//! Canonical JSON text, number rounding and the value order of the neutral dump spec.

use std::cmp::Ordering;

use serde_json::{Map, Number, Value};

/// How a non-integer JSON number is spelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumStyle {
    /// Shortest decimal that reads back as the same double, never with an exponent (§3: rounded values are written
    /// with at most d decimals, trailing zeros dropped, `-0` as `0`).
    Plain,
    /// The shortest general form of §6.2 (the first `%.<p>g` spelling, p = 1, 2, ..., that reads back as the same
    /// double, e.g. `8e+01`); used for Codex native values (a Java `float` is stored by [`f32_shortest`]).
    General,
}

/// Rounds `x` to the nearest multiple of 10^-`decimals` (ties to even on the exact binary value) and maps `-0` to `0`.
/// Non-finite values are returned unchanged.
pub fn round_dec(x: f64, decimals: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let text = format!("{x:.decimals$}");
    let r: f64 = text.parse().unwrap_or(x);
    if r == 0.0 { 0.0 } else { r }
}

/// Plain shortest spelling of a finite double (no exponent, `-0` written as `0`).
pub fn fmt_plain(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    format!("{x}")
}

/// One `%.<p>g` conversion as the C library defines it (no `#` flag: trailing zeros and a trailing point removed;
/// exponent with sign and at least two digits).
pub fn fmt_g(x: f64, precision: usize) -> String {
    let p = precision.max(1);
    if x == 0.0 {
        return if x.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    // Exponent of x after rounding to p significant digits.
    let sci = format!("{:.*e}", p - 1, x);
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if exp < -4 || exp >= p as i32 {
        let mant = strip_zeros(mant);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mant}e{sign}{:02}", exp.unsigned_abs())
    } else {
        let decimals = (p as i32 - 1 - exp).max(0) as usize;
        strip_zeros(&format!("{x:.decimals$}")).to_string()
    }
}

fn strip_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// Shortest general form of a `double`: the first `%.<p>g` spelling, p = 1 ..= 17, that reads back as the
/// same double. Zero and −0 are `0`.
pub fn fmt_g_shortest(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    for p in 1..=17 {
        let s = fmt_g(x, p);
        if s.parse::<f64>().ok() == Some(x) {
            return s;
        }
    }
    fmt_g(x, 17)
}

/// Shortest general form of a Java `float`: the exact value of `x` rounded to p = 1 ..= 9 significant digits
/// (ties to even); the first spelling that reads back as the same `float`. Zero and −0 are `0`.
pub fn fmt_g_shortest_f32(x: f32) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let wide = x as f64; // exact
    for p in 1..=9 {
        let s = fmt_g(wide, p);
        if s.parse::<f32>().ok() == Some(x) {
            return s;
        }
    }
    fmt_g(wide, 9)
}

/// A Java `float` native value as the double its shortest general form reads back as; written again with
/// [`fmt_g_shortest`], it gives the same text.
pub fn f32_shortest(x: f32) -> f64 {
    fmt_g_shortest_f32(x).parse().unwrap_or(x as f64)
}

fn write_number(n: &Number, style: NumStyle, out: &mut String) {
    if n.is_i64() || n.is_u64() {
        out.push_str(&n.to_string());
        return;
    }
    let x = n.as_f64().unwrap_or(0.0);
    match style {
        NumStyle::Plain => out.push_str(&fmt_plain(x)),
        NumStyle::General => out.push_str(&fmt_g_shortest(x)),
    }
}

/// Writes a JSON string literal as the canonical text of §4 defines it: `"` and `\\` preceded by `\\`, U+0000 to
/// U+001F as `\\u00` plus two lowercase hex digits, every other character as its UTF-8 bytes (no other escapes).
pub fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn sorted_entries(m: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    v
}

/// Canonical JSON text: keys in byte-wise order, no insignificant whitespace.
pub fn write_compact(v: &Value, style: NumStyle, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_number(n, style, out),
        Value::String(s) => write_str(s, out),
        Value::Array(a) => {
            out.push('[');
            for (i, e) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(e, style, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, e)) in sorted_entries(m).into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(k, out);
                out.push(':');
                write_compact(e, style, out);
            }
            out.push('}');
        }
    }
}

/// Canonical JSON text of a value as a string.
pub fn canonical(v: &Value, style: NumStyle) -> String {
    let mut s = String::new();
    write_compact(v, style, &mut s);
    s
}

/// Pretty JSON text for `meta.json`: keys sorted, one space of indent per level, `": "` after keys, a final LF.
pub fn pretty(v: &Value) -> String {
    let mut s = String::new();
    write_pretty(v, 0, &mut s);
    s.push('\n');
    s
}

fn indent(level: usize, out: &mut String) {
    out.push('\n');
    for _ in 0..level {
        out.push(' ');
    }
}

fn write_pretty(v: &Value, level: usize, out: &mut String) {
    match v {
        Value::Array(a) if !a.is_empty() => {
            out.push('[');
            for (i, e) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(level + 1, out);
                write_pretty(e, level + 1, out);
            }
            indent(level, out);
            out.push(']');
        }
        Value::Object(m) if !m.is_empty() => {
            out.push('{');
            for (i, (k, e)) in sorted_entries(m).into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(level + 1, out);
                write_str(k, out);
                out.push_str(": ");
                write_pretty(e, level + 1, out);
            }
            indent(level, out);
            out.push('}');
        }
        other => write_compact(other, NumStyle::Plain, out),
    }
}

fn type_rank(v: &Value) -> u8 {
    match v {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Number(_) => 2,
        Value::String(_) => 3,
        Value::Array(_) => 4,
        Value::Object(_) => 5,
    }
}

/// The value order of §4: `null` first, `false` < `true`, numbers numerically, strings by UTF-8 bytes, arrays element
/// by element (a prefix first), objects by canonical JSON text. Values of different JSON types (which the spec never
/// compares) are ordered null < boolean < number < string < array < object.
pub fn cmp_value(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            x.partial_cmp(&y).unwrap_or(Ordering::Equal)
        }
        (Value::String(x), Value::String(y)) => x.as_bytes().cmp(y.as_bytes()),
        (Value::Array(x), Value::Array(y)) => {
            for (p, q) in x.iter().zip(y) {
                let o = cmp_value(p, q);
                if o != Ordering::Equal {
                    return o;
                }
            }
            x.len().cmp(&y.len())
        }
        (Value::Object(_), Value::Object(_)) => canonical(a, NumStyle::Plain)
            .as_bytes()
            .cmp(canonical(b, NumStyle::Plain).as_bytes()),
        _ => type_rank(a).cmp(&type_rank(b)),
    }
}

/// Order of optional strings: `None` first, then bytes.
pub fn cmp_opt_str(a: &Option<String>, b: &Option<String>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x.as_bytes().cmp(y.as_bytes()),
    }
}

/// Numeric order for doubles (NaN, which never occurs in valid state, compares equal).
pub fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}
