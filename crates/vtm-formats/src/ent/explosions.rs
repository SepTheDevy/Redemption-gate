//! Explosion scripts `.nex`: command lines, operations and the summary.

use std::collections::BTreeMap;

use super::common::{
    KeywordShape, LineRule, SumValue, Summary, Unknown, Ws, int_value, is_keyword_data_line,
    member_lines, name_text, real32, tokens,
};
use super::templates::TemplateTable;

/// A ramp mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Instant,
    Ramp,
    Gauss,
}

fn mode_of(t: &[u8], gauss: bool) -> Option<Mode> {
    let w = t.to_ascii_lowercase();
    match w.as_slice() {
        b"instant" => Some(Mode::Instant),
        b"ramp" => Some(Mode::Ramp),
        b"gauss" if gauss => Some(Mode::Gauss),
        _ => None,
    }
}

/// A value of `CREATE` that may be random (`r` prefix).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaybeRandom {
    pub value: f32,
    pub random: bool,
}

fn maybe_random(t: &[u8]) -> MaybeRandom {
    match t.first() {
        Some(b'r' | b'R') => MaybeRandom {
            value: real32(&t[1..]),
            random: true,
        },
        _ => MaybeRandom {
            value: real32(t),
            random: false,
        },
    }
}

/// An operation with its arguments.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Nop,
    Create {
        repeat: i32,
        chance: f32,
        timer: i32,
        template: Vec<u8>,
        distance: MaybeRandom,
        offset: [MaybeRandom; 3],
    },
    DynaOn,
    DynaOff,
    DynaIntensity {
        mode: Mode,
        value: f32,
        time: i32,
        peak_value: Option<f32>,
        peak_time: i32,
    },
    DynaColor {
        mode: Mode,
        rgb: [f32; 3],
        time: i32,
    },
    SetDamage {
        min: i32,
        max: i32,
        pulse: i32,
        damage_type: i32,
        radius: f32,
    },
    ApplyDamage,
    ModelAlpha {
        mode: Mode,
        value: f32,
        time: i32,
    },
    ModelScale {
        mode: Mode,
        value: f32,
        time: i32,
    },
    WallMark {
        size: f32,
        lifetime: i32,
    },
}

/// One accepted command.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// Milliseconds after the explosion starts.
    pub time: i32,
    pub op: Op,
    /// The operation token as written, the token count of the line, and the argument tokens as written.
    pub op_word: Vec<u8>,
    pub token_count: usize,
    pub args: Vec<Vec<u8>>,
}

/// Why a data line is rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    TooFewTokens,
    UnknownOperation,
    TokenCount,
    Mode,
    UnknownTemplate,
}

/// An explosion script with its line census.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub commands: Vec<Command>,
    pub data_lines: usize,
    /// Line counts per folded operation token (accepted or not).
    pub op_lines: BTreeMap<String, usize>,
    pub unknown: Vec<Unknown>,
}

impl Script {
    /// Whether the script is kept.
    pub fn is_kept(&self) -> bool {
        !self.commands.is_empty()
    }

    pub fn parse(bytes: &[u8], templates: &TemplateTable) -> Script {
        let mut s = Script::default();
        for line in member_lines(bytes, LineRule::L1023) {
            if !is_keyword_data_line(&line) {
                continue;
            }
            s.data_lines += 1;
            let t = tokens(&line, Ws::Ws6);
            if t.len() >= 2 {
                *s.op_lines.entry(name_text(t[1])).or_default() += 1;
            }
            match parse_command(&t, templates) {
                Ok(c) => s.commands.push(c),
                Err(r) => {
                    let word = t.get(1).map_or_else(|| name_text(t[0]), |w| name_text(w));
                    let why = match r {
                        Reject::TooFewTokens => "line rejected (fewer than 2 tokens)",
                        Reject::UnknownOperation => "line rejected (unknown operation)",
                        Reject::TokenCount => "line rejected (token count)",
                        Reject::Mode => "line rejected (mode not allowed)",
                        Reject::UnknownTemplate => "line rejected (unknown template)",
                    };
                    s.unknown.push(Unknown::new(word, "line", why));
                }
            }
        }
        s
    }
}

/// Parses one data line's tokens into a command.
pub fn parse_command(t: &[&[u8]], templates: &TemplateTable) -> Result<Command, Reject> {
    if t.len() < 2 {
        return Err(Reject::TooFewTokens);
    }
    let n = t.len();
    let time = int_value(t[0]).wrapping_abs();
    // A required argument beyond the last token reads as empty text.
    let arg = |i: usize| -> &[u8] { t.get(i + 2).copied().unwrap_or(b"") };
    let has = |i: usize| i + 2 < n;
    let int = |i: usize| int_value(arg(i));
    let real = |i: usize| real32(arg(i));
    let op_word = t[1].to_ascii_lowercase();
    let need = |min: usize| {
        if n < min {
            Err(Reject::TokenCount)
        } else {
            Ok(())
        }
    };
    let exact = |k: usize| {
        if n != k {
            Err(Reject::TokenCount)
        } else {
            Ok(())
        }
    };
    let op = match op_word.as_slice() {
        b"nop" => {
            exact(2)?;
            Op::Nop
        }
        b"create" => {
            need(6)?;
            let template = arg(3);
            if !templates.contains(template) {
                return Err(Reject::UnknownTemplate);
            }
            let repeat = int(0);
            let chance = real(1);
            Op::Create {
                repeat: if repeat == 0 { 1 } else { repeat },
                chance: if chance > 0.0 { chance } else { 1.0 },
                timer: int(2).wrapping_abs(),
                template: template.to_vec(),
                distance: maybe_random(arg(4)),
                offset: [
                    maybe_random(arg(5)),
                    maybe_random(arg(6)),
                    maybe_random(arg(7)),
                ],
            }
        }
        b"dynaon" => {
            exact(2)?;
            Op::DynaOn
        }
        b"dynaoff" => {
            exact(2)?;
            Op::DynaOff
        }
        b"dynaintensity" => {
            need(4)?;
            let mode = mode_of(arg(0), true).ok_or(Reject::Mode)?;
            let peak_value = has(3).then(|| real(3));
            let mut peak_time = if has(4) { int(4) } else { 0 };
            if peak_value.is_some() && peak_time == 0 {
                peak_time = 1;
            }
            Op::DynaIntensity {
                mode,
                value: real(1),
                time: if has(2) { int(2) } else { 0 },
                peak_value,
                peak_time,
            }
        }
        b"dynacolor" => {
            need(6)?;
            let mode = mode_of(arg(0), false).ok_or(Reject::Mode)?;
            Op::DynaColor {
                mode,
                rgb: [real(1), real(2), real(3)],
                time: if has(4) { int(4) } else { 0 },
            }
        }
        b"setdamage" => {
            need(4)?;
            let min = int(0).wrapping_abs();
            let mut max = int(1);
            if (max as u32) < (min as u32) {
                max = min.wrapping_add(1);
            }
            let radius = if has(4) { real(4).abs() } else { 0.0 };
            Op::SetDamage {
                min,
                max,
                pulse: if has(2) { int(2) } else { 0 },
                damage_type: if has(3) { int(3) } else { 0 },
                radius: if radius == 0.0 { 64.0 } else { radius },
            }
        }
        b"applydamage" => Op::ApplyDamage,
        b"modelalpha" | b"modelscale" => {
            need(3)?;
            let mode = mode_of(arg(0), true).ok_or(Reject::Mode)?;
            let (value, time) = (real(1), if has(2) { int(2) } else { 0 });
            if op_word == b"modelalpha" {
                Op::ModelAlpha { mode, value, time }
            } else {
                Op::ModelScale { mode, value, time }
            }
        }
        b"wallmark" => Op::WallMark {
            size: if has(0) { real(0) } else { 64.0 },
            lifetime: if has(1) { int(1).wrapping_abs() } else { 20000 },
        },
        _ => return Err(Reject::UnknownOperation),
    };
    Ok(Command {
        time,
        op,
        op_word: t[1].to_vec(),
        token_count: n,
        args: t[2..].iter().map(|a| a.to_vec()).collect(),
    })
}

/// The summary of §6: keyword shape (first tokens: the times) plus `ops` / `op_counts`.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    let mut ops: BTreeMap<String, i64> = BTreeMap::new();
    for line in member_lines(bytes, LineRule::L1023) {
        if !is_keyword_data_line(&line) {
            continue;
        }
        let t = tokens(&line, Ws::Ws6);
        if let Some(op) = t.get(1) {
            *ops.entry(name_text(op)).or_default() += 1;
        }
        shape.line(&t);
    }
    let mut s = shape.finish();
    s.put("ops", SumValue::Strs(ops.keys().cloned().collect()));
    s.put("op_counts", SumValue::Ints(ops.values().copied().collect()));
    s
}
