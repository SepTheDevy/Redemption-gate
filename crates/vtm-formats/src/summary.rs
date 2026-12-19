//! Helpers for the loaded-data summaries of the format modules: the summary
//! map, names, quantised reals and the keyword-table shape of the text kinds.

use std::collections::BTreeMap;

use serde_json::Value;
use vtm_trace::loaded::{LhField, LineHash, Quant, cp1252_to_string, fold_name, q};

/// A summary: field name to JSON value. Real fields are written unrounded; the record's canonicalisation rounds
/// them.
pub type Summary = BTreeMap<String, Value>;

/// A summary with `status` `ok`.
pub fn ok() -> Summary {
    let mut s = Summary::new();
    s.insert("status".into(), "ok".into());
    s
}

/// The summary of a file the format spec refuses: `status` `rejected` and nothing else.
pub fn rejected() -> Summary {
    let mut s = Summary::new();
    s.insert("status".into(), "rejected".into());
    s
}

/// Type `name`: CP1252 text, case-folded, `\` replaced by `/`.
pub fn name(bytes: &[u8]) -> String {
    fold_name(&cp1252_to_string(bytes))
}

/// A list of `name` values.
pub fn names<'a>(list: impl IntoIterator<Item = &'a [u8]>) -> Value {
    Value::Array(list.into_iter().map(|n| name(n).into()).collect())
}

/// A 32-bit float of the file as a JSON number (non-finite values as `null`).
pub fn real(v: f32) -> Value {
    serde_json::Number::from_f64(f64::from(v)).map_or(Value::Null, Value::Number)
}

/// A list of reals.
pub fn reals(v: &[f32]) -> Value {
    Value::Array(v.iter().map(|&x| real(x)).collect())
}

/// q(v) of a 32-bit float.
pub fn qf(v: f32) -> LhField<'static> {
    LhField::Q(q(f64::from(v)))
}

/// q(v) as its text.
pub fn q_text(v: f32) -> String {
    let x: Quant = q(f64::from(v));
    x.text()
}

/// The keyword-table shape of a text kind over its data lines, each given as its tokens: `records` (number of
/// data lines), `keywords` (sorted distinct first tokens, folded), `keyword_counts`, `lines_sha256` (one field per
/// token, folded).
pub fn keyword_table(s: &mut Summary, lines: &[Vec<Vec<u8>>]) {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut lh = LineHash::new();
    for tokens in lines {
        if let Some(first) = tokens.first() {
            *counts.entry(name(first)).or_default() += 1;
        }
        let folded: Vec<String> = tokens.iter().map(|t| name(t)).collect();
        let fields: Vec<LhField<'_>> = folded.iter().map(|t| LhField::Str(t)).collect();
        lh.item(&fields);
    }
    s.insert("records".into(), lines.len().into());
    s.insert(
        "keywords".into(),
        Value::Array(counts.keys().map(|k| k.clone().into()).collect()),
    );
    s.insert(
        "keyword_counts".into(),
        Value::Array(counts.values().map(|&c| c.into()).collect()),
    );
    s.insert("lines_sha256".into(), lh.finish().into());
}
