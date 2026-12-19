//! The `nad` loaded-data summary.

use serde_json::Value;
use vtm_trace::loaded::{LhField, LineHash};

use super::{Nad, parse};
use crate::summary::{Summary, ok, qf, real, rejected};

/// The summary of a `.nad` file: `rejected` when the clip does not load.
pub fn summary(bytes: &[u8]) -> Summary {
    match parse(bytes) {
        Ok(p) => summary_of(&p.nad),
        Err(_) => rejected(),
    }
}

/// The summary of a loaded clip.
pub fn summary_of(n: &Nad) -> Summary {
    let mut s = ok();
    let mut put = |k: &str, v: Value| {
        s.insert(k.into(), v);
    };
    put("version", n.version.into());
    put("tracks", n.tracks.len().into());
    put(
        "keys",
        n.tracks.iter().map(|t| t.keys.len()).sum::<usize>().into(),
    );
    put("flags", n.flags.into());
    put("duration", real(n.duration));
    put("tags", n.tag_list().len().into());
    put("tags_present", n.tags.is_some().into());
    let count = |k: u32| n.tracks.iter().filter(|t| t.kind == k).count();
    put(
        "track_types",
        Value::from(vec![count(0), count(1), count(2)]),
    );
    put(
        "track_types_other",
        n.tracks.iter().filter(|t| t.kind > 2).count().into(),
    );
    put(
        "bones_max",
        n.tracks
            .iter()
            .map(|t| t.bone)
            .max()
            .map_or(Value::Null, Value::from),
    );
    let mut lh = LineHash::new();
    for (ti, t) in n.tracks.iter().enumerate() {
        for (ki, k) in t.keys.iter().enumerate() {
            let mut f = vec![
                LhField::Int(ti as i64),
                LhField::Int(ki as i64),
                LhField::Int(i64::from(t.bone)),
                LhField::Int(i64::from(t.kind)),
            ];
            f.extend(k.reals().map(qf));
            lh.item(&f);
        }
    }
    put("keys_sha256", lh.finish().into());
    let mut lh = LineHash::new();
    for t in n.tag_list() {
        lh.item(&[qf(t.frame), LhField::Int(i64::from(t.kind))]);
    }
    put("tags_sha256", lh.finish().into());
    s
}
