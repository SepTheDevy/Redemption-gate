//! AI class files `.nai`: keyword lines, the keys and their rules, and the summary.

use super::common::{
    KeywordShape, LineRule, Summary, Unknown, Ws, fraction, hex_value, int_value, member_lines,
    name_text, real_value, real32, secs_to_ms, tokens,
};
use super::disciplines::Disciplines;

/// How a key's value is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Int,
    Hex,
    Real,
    /// Seconds to milliseconds.
    Ms,
    /// Fraction (0..1).
    Frac,
    /// Real truncated toward zero.
    Trunc,
}

/// The keys of §3 (spelling of the shipped files), with their rule; `discipline` is handled apart.
pub const KEYS: [(&str, Rule); 27] = [
    ("attackType", Rule::Int),
    ("attackFlags", Rule::Hex),
    ("attackRate", Rule::Ms),
    ("attackAlt", Rule::Real),
    ("moveType", Rule::Int),
    ("moveFlags", Rule::Hex),
    ("moveDist", Rule::Real),
    ("moveRate", Rule::Ms),
    ("chaseDist", Rule::Real),
    ("chaseRate", Rule::Ms),
    ("searchDist", Rule::Real),
    ("searchRate", Rule::Ms),
    ("discDamageRate", Rule::Ms),
    ("discDamagePercent", Rule::Frac),
    ("behaviorClass", Rule::Int),
    ("interestNum", Rule::Trunc),
    ("wanderRadius", Rule::Real),
    ("wakeupDelay", Rule::Ms),
    ("searchStyle", Rule::Int),
    ("mindFlags", Rule::Hex),
    ("verylowhealth", Rule::Frac),
    ("lowhealth", Rule::Frac),
    ("lowblood", Rule::Frac),
    ("highdamage", Rule::Frac),
    ("discHealRate", Rule::Ms),
    ("discBuffRate", Rule::Ms),
    ("discBuffPercent", Rule::Frac),
];

/// A parameter value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Param {
    Int(i32),
    Hex(u32),
    Real(f32),
}

/// The default of a key.
pub fn default_of(key: &str) -> Param {
    match key {
        "attackRate" | "moveRate" | "chaseRate" | "discHealRate" => Param::Int(2000),
        "searchRate" => Param::Int(1000),
        "discDamageRate" => Param::Int(4000),
        "discBuffRate" => Param::Int(20000),
        "interestNum" => Param::Int(-1),
        "attackAlt" => Param::Real(0.5),
        "moveDist" => Param::Real(100.0),
        "chaseDist" => Param::Real(200.0),
        "searchDist" => Param::Real(1000.0),
        "wanderRadius" => Param::Real(0.0),
        "verylowhealth" | "lowblood" => Param::Real(0.3),
        "lowhealth" => Param::Real(0.15),
        "highdamage" => Param::Real(0.2),
        "discBuffPercent" => Param::Real(0.75),
        "discDamagePercent" => Param::Real(0.5),
        "attackFlags" | "moveFlags" | "mindFlags" => Param::Hex(0),
        _ => Param::Int(0),
    }
}

fn key_index(word: &[u8]) -> Option<usize> {
    KEYS.iter()
        .position(|(k, _)| k.as_bytes().eq_ignore_ascii_case(word))
}

fn read(rule: Rule, t: &[u8]) -> Param {
    match rule {
        Rule::Int => Param::Int(int_value(t)),
        Rule::Hex => Param::Hex(hex_value(t)),
        Rule::Real => Param::Real(real32(t)),
        Rule::Ms => Param::Int(secs_to_ms(t)),
        Rule::Frac => Param::Real(fraction(real32(t))),
        Rule::Trunc => {
            let v = real_value(t);
            Param::Int(if v.is_nan() { 0 } else { v as i32 })
        }
    }
}

/// A discipline the class knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiDiscipline {
    /// The name as written.
    pub name: Vec<u8>,
    /// 0..4.
    pub level: i32,
}

/// An AI class.
#[derive(Clone, Debug, PartialEq)]
pub struct AiClass {
    /// The parameter values, index-aligned with [`KEYS`] (defaults filled in).
    pub params: Vec<Param>,
    pub disciplines: Vec<AiDiscipline>,
    pub data_lines: usize,
    /// Data lines with a known key and a value.
    pub lines_applied: usize,
    pub discipline_lines: usize,
    pub unknown: Vec<Unknown>,
}

impl AiClass {
    /// The value of a key (case-insensitive), defaults filled in.
    pub fn param(&self, key: &str) -> Option<Param> {
        key_index(key.as_bytes()).map(|i| self.params[i])
    }

    pub fn parse(bytes: &[u8], disciplines: &Disciplines) -> AiClass {
        let mut c = AiClass {
            params: KEYS.iter().map(|(k, _)| default_of(k)).collect(),
            disciplines: Vec::new(),
            data_lines: 0,
            lines_applied: 0,
            discipline_lines: 0,
            unknown: Vec::new(),
        };
        for line in member_lines(bytes, LineRule::L510) {
            if !is_data_line(&line) {
                continue;
            }
            let toks = tokens(&line, Ws::Ws4);
            c.data_lines += 1;
            let key = toks[0];
            let is_disc = key.eq_ignore_ascii_case(b"discipline");
            if is_disc {
                c.discipline_lines += 1;
            }
            let Some(value) = toks.get(1) else {
                continue;
            };
            if is_disc {
                c.lines_applied += 1;
                if disciplines.contains(value) {
                    let level = toks.get(2).map_or(0, |l| int_value(l).clamp(0, 4));
                    c.disciplines.push(AiDiscipline {
                        name: value.to_vec(),
                        level,
                    });
                } else {
                    c.unknown.push(Unknown::new(
                        format!("discipline {}", name_text(value)),
                        "line",
                        "line has no effect (unknown discipline)",
                    ));
                }
            } else if let Some(i) = key_index(key) {
                c.lines_applied += 1;
                c.params[i] = read(KEYS[i].1, value);
            } else {
                c.unknown.push(Unknown::new(
                    name_text(key),
                    "key",
                    "line has no effect (unknown key)",
                ));
            }
        }
        c
    }

    /// Whether a word is a key of §3 (`discipline` included).
    pub fn is_key(word: &[u8]) -> bool {
        word.eq_ignore_ascii_case(b"discipline") || key_index(word).is_some()
    }
}

/// The data-line rule of §2: not a comment (`;`, `#`, `//` at the start) and at least one token (WS4).
pub fn is_data_line(line: &[u8]) -> bool {
    !(line.first().is_some_and(|&b| b == b';' || b == b'#') || line.starts_with(b"//"))
        && !tokens(line, Ws::Ws4).is_empty()
}

/// The summary of §6: keyword shape over the data lines.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if is_data_line(&line) {
            shape.line(&tokens(&line, Ws::Ws4));
        }
    }
    shape.finish()
}
