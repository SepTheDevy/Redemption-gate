//! The rules the text entity tables share: lines, white space and tokens, numbers,
//! names, scanned tables, and the summary shapes of `loaded data` §4.8 (keyword and named tables,
//! line hashes).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::archive::{MemberStream, ResStream};

// ---------------------------------------------------------------------------------------------------------------
// §2 Lines

/// The two line-buffer behaviours of §2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRule {
    /// A line read delivers at most 510 bytes; a longer physical line gives several lines (pieces).
    L510,
    /// A line read delivers at most 1023 bytes; the rest of a longer physical line (up to its LF) is discarded.
    L1023,
}

impl LineRule {
    fn buffer(self) -> usize {
        match self {
            LineRule::L510 => 511,
            LineRule::L1023 => 1024,
        }
    }
}

/// Reads every line of an open resource by the line reads of archive_lookup §7 (a line keeps its CR and LF) until no
/// line is delivered.
pub fn read_lines(stream: &mut ResStream, rule: LineRule) -> Vec<Vec<u8>> {
    let mut buf = vec![0u8; rule.buffer()];
    let mut out = Vec::new();
    while let Some(k) = stream.read_line(&mut buf) {
        if k == 0 {
            break;
        }
        let line = buf[..k].to_vec();
        if rule == LineRule::L1023 && line.last() != Some(&b'\n') {
            // Discard the rest of the physical line, up to and including its LF.
            while let Some(m) = stream.read_line(&mut buf) {
                if m == 0 || buf[m - 1] == b'\n' {
                    break;
                }
            }
        }
        out.push(line);
    }
    out
}

/// The lines of a member's bytes, read through the member view of archive_lookup §7.
pub fn member_lines(bytes: &[u8], rule: LineRule) -> Vec<Vec<u8>> {
    let mut s = ResStream::Member(MemberStream::new(bytes.to_vec()));
    read_lines(&mut s, rule)
}

// ---------------------------------------------------------------------------------------------------------------
// §3 White space and tokens

/// The two white-space sets of §3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ws {
    /// Space, TAB, LF, VT, FF, CR.
    Ws6,
    /// Space, CR, TAB, LF.
    Ws4,
}

/// Whether `b` is white space of the set.
pub fn is_ws(b: u8, ws: Ws) -> bool {
    match ws {
        Ws::Ws6 => matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r'),
        Ws::Ws4 => matches!(b, b' ' | b'\r' | b'\t' | b'\n'),
    }
}

/// The tokens of a line: maximal runs of bytes outside the white-space set, in order.
pub fn tokens(line: &[u8], ws: Ws) -> Vec<&[u8]> {
    line.split(|&b| is_ws(b, ws))
        .filter(|t| !t.is_empty())
        .collect()
}

/// The line without its leading white space (WS6).
pub fn trim_start(line: &[u8]) -> &[u8] {
    let i = line
        .iter()
        .position(|&b| !is_ws(b, Ws::Ws6))
        .unwrap_or(line.len());
    &line[i..]
}

/// The data-line rule of the keyword-line formats (`npc`, `ntt`, `nex`): after its leading white space the line is
/// not empty, does not begin with CR, LF or `#`, and does not begin with `//`.
pub fn is_keyword_data_line(line: &[u8]) -> bool {
    let t = trim_start(line);
    !(t.is_empty() || matches!(t[0], b'\r' | b'\n' | b'#') || t.starts_with(b"//"))
}

// ---------------------------------------------------------------------------------------------------------------
// §4 Numbers

fn skip_ws6(s: &[u8]) -> usize {
    s.iter()
        .position(|&b| !is_ws(b, Ws::Ws6))
        .unwrap_or(s.len())
}

fn sign_at(s: &[u8], i: usize) -> (bool, usize) {
    match s.get(i) {
        Some(b'-') => (true, i + 1),
        Some(b'+') => (false, i + 1),
        _ => (false, i),
    }
}

fn digits_at(s: &[u8], i: usize) -> usize {
    s[i.min(s.len())..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count()
}

/// The **int** rule: optional white space, optional sign, decimal digits. The value and the number of bytes read, or
/// `None` when no digit follows. Values outside the signed 32-bit range are implementation-defined; they saturate.
pub fn int_prefix(s: &[u8]) -> Option<(i32, usize)> {
    let (neg, i) = sign_at(s, skip_ws6(s));
    let n = digits_at(s, i);
    if n == 0 {
        return None;
    }
    let mut v: i64 = 0;
    for &b in &s[i..i + n] {
        v = (v * 10 + i64::from(b - b'0')).min(1 << 40);
    }
    if neg {
        v = -v;
    }
    Some((
        v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        i + n,
    ))
}

/// The int rule's value of a text: 0 when it has no leading number.
pub fn int_value(s: &[u8]) -> i32 {
    int_prefix(s).map_or(0, |(v, _)| v)
}

/// The **real** rule: optional white space, optional sign, digits with an optional `.` and fraction (or `.` and at
/// least one digit), optional exponent; the longest such prefix, converted with correct rounding to the nearest
/// double. `None` when there is no such prefix (hexadecimal floats, `inf` and `nan` are not numbers).
pub fn real_prefix(s: &[u8]) -> Option<(f64, usize)> {
    let start = skip_ws6(s);
    let (_, i) = sign_at(s, start);
    let int_digits = digits_at(s, i);
    let mut j = i + int_digits;
    let mut frac_digits = 0;
    if s.get(j) == Some(&b'.') {
        let f = digits_at(s, j + 1);
        if int_digits > 0 || f > 0 {
            j += 1 + f;
            frac_digits = f;
        }
    }
    if int_digits == 0 && frac_digits == 0 {
        return None;
    }
    if matches!(s.get(j), Some(b'e' | b'E')) {
        let (_, k) = sign_at(s, j + 1);
        let e = digits_at(s, k);
        if e > 0 {
            j = k + e;
        }
    }
    let text = std::str::from_utf8(&s[start..j]).ok()?;
    let v: f64 = text.parse().ok()?;
    Some((v, j))
}

/// The real rule's value as a double: 0 when there is no number prefix.
pub fn real_value(s: &[u8]) -> f64 {
    real_prefix(s).map_or(0.0, |(v, _)| v)
}

/// The real rule's value for a 32-bit real field: the nearest `f32` of the correctly rounded double.
pub fn real32(s: &[u8]) -> f32 {
    real_value(s) as f32
}

/// The **hex** rule: optional sign, optional `0x`/`0X`, hexadecimal digits; the value modulo 2^32 (a `-` negates
/// modulo 2^32). `None` when no hexadecimal digit is read.
pub fn hex_prefix(s: &[u8]) -> Option<(u32, usize)> {
    let (neg, mut i) = sign_at(s, skip_ws6(s));
    if s.get(i) == Some(&b'0')
        && matches!(s.get(i + 1), Some(b'x' | b'X'))
        && s.get(i + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        i += 2;
    }
    let n = s[i.min(s.len())..]
        .iter()
        .take_while(|b| b.is_ascii_hexdigit())
        .count();
    if n == 0 {
        return None;
    }
    let mut v: u32 = 0;
    for &b in &s[i..i + n] {
        let d = (b as char).to_digit(16).unwrap_or(0);
        v = v.wrapping_mul(16).wrapping_add(d);
    }
    Some((if neg { v.wrapping_neg() } else { v }, i + n))
}

/// The hex rule's value of a text: 0 when it has no leading number.
pub fn hex_value(s: &[u8]) -> u32 {
    hex_prefix(s).map_or(0, |(v, _)| v)
}

/// The **unsigned** rule: optional sign, decimal digits; the value modulo 2^32 (`-5` gives 4294967291).
pub fn unsigned_prefix(s: &[u8]) -> Option<(u32, usize)> {
    let (neg, i) = sign_at(s, skip_ws6(s));
    let n = digits_at(s, i);
    if n == 0 {
        return None;
    }
    let mut v: u32 = 0;
    for &b in &s[i..i + n] {
        v = v.wrapping_mul(10).wrapping_add(u32::from(b - b'0'));
    }
    Some((if neg { v.wrapping_neg() } else { v }, i + n))
}

/// The unsigned rule's value of a text: 0 when it has no leading number.
pub fn unsigned_value(s: &[u8]) -> u32 {
    unsigned_prefix(s).map_or(0, |(v, _)| v)
}

/// The **seconds-to-milliseconds** rule: the real value (double) times 1000, truncated toward zero.
pub fn secs_to_ms(s: &[u8]) -> i32 {
    let v = real_value(s) * 1000.0;
    if v.is_nan() { 0 } else { v as i32 }
}

/// The **fraction** rule: the real value, 0 when below 0 (or not a number), 1 when above 1.
pub fn fraction(v: f32) -> f32 {
    if v.is_nan() || v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

/// A 32-bit real as the vectors write it: the shortest decimal text that reads back to the same `f32`.
pub fn real_text(v: f32) -> String {
    format!("{v}")
}

// ---------------------------------------------------------------------------------------------------------------
// §5 Names

/// The bytes a name is compared on: its first 31 bytes, ASCII case folded.
pub fn name_key(name: &[u8]) -> Vec<u8> {
    name[..name.len().min(31)].to_ascii_lowercase()
}

/// Whether two names are the same name.
pub fn same_name(a: &[u8], b: &[u8]) -> bool {
    name_key(a) == name_key(b)
}

/// A table of names compared by §5: the first record of a name stays.
#[derive(Clone, Debug, Default)]
pub struct NameIndex {
    map: HashMap<Vec<u8>, usize>,
}

impl NameIndex {
    pub fn new() -> NameIndex {
        NameIndex::default()
    }

    /// Adds `name` for record `index` unless the name is already present; returns whether it was added.
    pub fn insert(&mut self, name: &[u8], index: usize) -> bool {
        let k = name_key(name);
        if self.map.contains_key(&k) {
            return false;
        }
        self.map.insert(k, index);
        true
    }

    /// The record of a name.
    pub fn get(&self, name: &[u8]) -> Option<usize> {
        self.map.get(&name_key(name)).copied()
    }

    pub fn contains(&self, name: &[u8]) -> bool {
        self.get(name).is_some()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// §6 Scanned tables

/// Whether a line of a scanned table is a data line: not starting with `;`, `#`, `//`, space, CR, TAB or LF.
pub fn is_scanned_data_line(line: &[u8]) -> bool {
    match line.first() {
        None | Some(b';' | b'#' | b' ' | b'\r' | b'\t' | b'\n') => false,
        Some(_) => !line.starts_with(b"//"),
    }
}

/// A field type of a scanned table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    Str,
    Int,
    Unsigned,
    Hex,
    /// A 32-bit real.
    Real,
}

/// A field value read from a scanned-table line.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Str(Vec<u8>),
    Int(i32),
    Unsigned(u32),
    Hex(u32),
    Real(f32),
}

impl FieldValue {
    pub fn str(&self) -> &[u8] {
        match self {
            FieldValue::Str(s) => s,
            _ => b"",
        }
    }

    pub fn u32(&self) -> u32 {
        match *self {
            FieldValue::Unsigned(v) | FieldValue::Hex(v) => v,
            FieldValue::Int(v) => v as u32,
            _ => 0,
        }
    }

    pub fn i32(&self) -> i32 {
        match *self {
            FieldValue::Int(v) => v,
            FieldValue::Unsigned(v) | FieldValue::Hex(v) => v as i32,
            _ => 0,
        }
    }

    pub fn f32(&self) -> f32 {
        match *self {
            FieldValue::Real(v) => v,
            _ => 0.0,
        }
    }
}

/// Reads the fields of a scanned-table data line in order. A string field is the next token; a number field must
/// start with an accepted number text after the white space and the next field starts right after that text (the
/// fields are read from the remaining line). `None` when a field fails or the line ends before the last field.
/// Tokens after the last field are ignored.
pub fn scan_fields(line: &[u8], fields: &[FieldType]) -> Option<Vec<FieldValue>> {
    let mut pos = 0usize;
    let mut out = Vec::with_capacity(fields.len());
    for f in fields {
        let rest = &line[pos..];
        let (v, used) = match f {
            FieldType::Str => {
                let a = skip_ws6(rest);
                let n = rest[a..]
                    .iter()
                    .take_while(|&&b| !is_ws(b, Ws::Ws6))
                    .count();
                if n == 0 {
                    return None;
                }
                (FieldValue::Str(rest[a..a + n].to_vec()), a + n)
            }
            FieldType::Int => int_prefix(rest).map(|(v, n)| (FieldValue::Int(v), n))?,
            FieldType::Unsigned => {
                unsigned_prefix(rest).map(|(v, n)| (FieldValue::Unsigned(v), n))?
            }
            FieldType::Hex => hex_prefix(rest).map(|(v, n)| (FieldValue::Hex(v), n))?,
            FieldType::Real => real_prefix(rest).map(|(v, n)| (FieldValue::Real(v as f32), n))?,
        };
        out.push(v);
        pos += used;
    }
    Some(out)
}

// ---------------------------------------------------------------------------------------------------------------
// Summaries

/// A summary value: the JSON scalars and scalar arrays the `loaded` summaries consist of.
#[derive(Clone, Debug, PartialEq)]
pub enum SumValue {
    Null,
    Int(i64),
    Str(String),
    Strs(Vec<String>),
    Ints(Vec<i64>),
}

/// A `loaded` summary: field name to value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub fields: BTreeMap<String, SumValue>,
}

impl Summary {
    /// A summary with `status` `ok`.
    pub fn ok() -> Summary {
        let mut s = Summary::default();
        s.put("status", SumValue::Str("ok".into()));
        s
    }

    /// A rejected summary (only `status`, loaded data §4.1).
    pub fn rejected() -> Summary {
        let mut s = Summary::default();
        s.put("status", SumValue::Str("rejected".into()));
        s
    }

    pub fn put(&mut self, key: &str, v: SumValue) {
        self.fields.insert(key.to_string(), v);
    }

    pub fn int(&mut self, key: &str, v: impl TryInto<i64>) {
        self.put(key, SumValue::Int(v.try_into().unwrap_or(i64::MAX)));
    }

    pub fn get(&self, key: &str) -> Option<&SumValue> {
        self.fields.get(key)
    }
}

fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

impl SumValue {
    fn write_json(&self, out: &mut String) {
        match self {
            SumValue::Null => out.push_str("null"),
            SumValue::Int(n) => {
                let _ = write!(out, "{n}");
            }
            SumValue::Str(s) => json_str(s, out),
            SumValue::Strs(v) => {
                out.push('[');
                for (i, s) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_str(s, out);
                }
                out.push(']');
            }
            SumValue::Ints(v) => {
                out.push('[');
                for (i, n) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{n}");
                }
                out.push(']');
            }
        }
    }
}

impl Summary {
    /// The summary as canonical JSON: keys sorted, no white space.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        for (i, (k, v)) in self.fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            json_str(k, &mut out);
            out.push(':');
            v.write_json(&mut out);
        }
        out.push('}');
        out
    }
}

/// Text of type `name`: CP1252 to UTF-8, ASCII case folded, `\` replaced by `/`.
pub fn name_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            b'\\' => '/',
            b => vtm_platform::cp1252::byte_to_char(b.to_ascii_lowercase()),
        })
        .collect()
}

/// Text of type `exact`: CP1252 to UTF-8, as written.
pub fn exact_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| vtm_platform::cp1252::byte_to_char(b))
        .collect()
}

/// A field of a line-hash item.
#[derive(Clone, Debug)]
pub enum LhField<'a> {
    Int(i64),
    /// A string after its type rule.
    Str(&'a str),
}

/// The line hash `lh(items)` of loaded data §4.5.
#[derive(Clone, Default)]
pub struct LineHash {
    h: Sha256,
}

impl LineHash {
    pub fn new() -> LineHash {
        LineHash::default()
    }

    pub fn item(&mut self, fields: &[LhField<'_>]) {
        let mut line = String::new();
        for (i, f) in fields.iter().enumerate() {
            if i > 0 {
                line.push('\t');
            }
            match f {
                LhField::Int(n) => {
                    let _ = write!(line, "{n}");
                }
                LhField::Str(s) => {
                    for c in s.chars() {
                        match c {
                            '\\' => line.push_str("\\\\"),
                            '\t' => line.push_str("\\t"),
                            '\n' => line.push_str("\\n"),
                            '\r' => line.push_str("\\r"),
                            c => line.push(c),
                        }
                    }
                }
            }
        }
        line.push('\n');
        self.h.update(line.as_bytes());
    }

    /// An item of type-`name` strings.
    pub fn names(&mut self, items: &[&[u8]]) {
        let texts: Vec<String> = items.iter().map(|t| name_text(t)).collect();
        let fields: Vec<LhField<'_>> = texts.iter().map(|t| LhField::Str(t)).collect();
        self.item(&fields);
    }

    pub fn finish(self) -> String {
        let mut s = String::with_capacity(64);
        for b in self.h.finalize() {
            let _ = write!(s, "{b:02x}");
        }
        s
    }
}

/// The keyword-table shape: `records`, `keywords`, `keyword_counts`, `lines_sha256`.
#[derive(Clone, Default)]
pub struct KeywordShape {
    records: u64,
    counts: BTreeMap<String, u64>,
    lines: LineHash,
}

impl KeywordShape {
    pub fn new() -> KeywordShape {
        KeywordShape::default()
    }

    /// Adds one data line by its tokens (at least one).
    pub fn line(&mut self, toks: &[&[u8]]) {
        self.records += 1;
        if let Some(first) = toks.first() {
            *self.counts.entry(name_text(first)).or_default() += 1;
        }
        self.lines.names(toks);
    }

    /// The summary (`status` `ok` and the shape's fields).
    pub fn finish(self) -> Summary {
        let mut s = Summary::ok();
        s.int("records", self.records);
        s.put(
            "keywords",
            SumValue::Strs(self.counts.keys().cloned().collect()),
        );
        s.put(
            "keyword_counts",
            SumValue::Ints(self.counts.values().map(|&c| c as i64).collect()),
        );
        s.put("lines_sha256", SumValue::Str(self.lines.finish()));
        s
    }
}

/// The named-table shape: `records`, `names_sha256`, `duplicates`, `lines_sha256`; `names`
/// (the folded names in file order) for the kinds that have it.
#[derive(Clone, Default)]
pub struct NamedShape {
    names: Vec<String>,
    names_lh: LineHash,
    seen: NameIndex,
    duplicates: u64,
    lines: LineHash,
}

impl NamedShape {
    pub fn new() -> NamedShape {
        NamedShape::default()
    }

    /// Adds a data line by its tokens (to `lines_sha256`).
    pub fn line(&mut self, toks: &[&[u8]]) {
        self.lines.names(toks);
    }

    /// Adds a record by its name; duplicates are names equal to an earlier record's name.
    pub fn record(&mut self, name: &[u8]) {
        let i = self.names.len();
        if !self.seen.insert(name, i) {
            self.duplicates += 1;
        }
        self.names_lh.names(&[name]);
        self.names.push(name_text(name));
    }

    /// The summary; `with_names` adds the `names` list.
    pub fn finish(self, with_names: bool) -> Summary {
        let mut s = Summary::ok();
        s.int("records", self.names.len());
        s.put("names_sha256", SumValue::Str(self.names_lh.finish()));
        s.int("duplicates", self.duplicates);
        s.put("lines_sha256", SumValue::Str(self.lines.finish()));
        if with_names {
            s.put("names", SumValue::Strs(self.names));
        }
        s
    }
}

/// A word or line of a file that has no effect, with its result (the rows of `unknown_words.tsv`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// The word (folded) or a short description of the line.
    pub word: String,
    /// Where it was found (a class of position, as the vectors write it).
    pub place: String,
    /// What the format does with it.
    pub result: String,
}

impl Unknown {
    pub fn new(word: impl Into<String>, place: &str, result: &str) -> Unknown {
        Unknown {
            word: word.into(),
            place: place.to_string(),
            result: result.to_string(),
        }
    }
}
