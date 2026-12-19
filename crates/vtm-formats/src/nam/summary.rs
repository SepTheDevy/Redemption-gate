//! The `nam` loaded-data summary: the keyword table over the data lines plus the texture
//! arguments, the `pass` count, the flag-only directives present and the `sound` token.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{FLAG_KEYWORDS, KEYWORDS, Script};
use crate::summary::{Summary, keyword_table, name, names, ok};

/// The summary of an examined script.
pub fn summary(s: &Script) -> Summary {
    let mut out = ok();
    keyword_table(&mut out, &s.data_lines);
    out.insert(
        "textures".into(),
        names(s.textures.iter().map(Vec::as_slice)),
    );
    out.insert("passes".into(), s.passes.into());
    let flags: BTreeSet<&str> = FLAG_KEYWORDS
        .iter()
        .copied()
        .filter(|f| {
            KEYWORDS
                .iter()
                .position(|k| k == f)
                .is_some_and(|i| s.keyword_counts[i] > 0)
        })
        .collect();
    out.insert(
        "flags".into(),
        Value::Array(flags.into_iter().map(Value::from).collect()),
    );
    out.insert(
        "sound".into(),
        s.sound.as_deref().map_or(Value::Null, |x| name(x).into()),
    );
    out
}
