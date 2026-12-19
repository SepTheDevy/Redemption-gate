use serde_json::Value;
use std::collections::BTreeMap;
use vtm_formats::archive::Mounted;
use vtm_trace::loaded::{LhField, LineHash, fold_name};

fn text(b: &[u8]) -> String {
    vtm_platform::cp1252::decode(b)
}

/// The `nob` summary of a mounted archive, from its directory.
pub fn nob_summary(m: &Mounted) -> BTreeMap<String, Value> {
    let entries = m.archive.entries();
    let files: Vec<_> = entries.iter().filter(|e| !e.is_dir()).collect();
    let mut names: Vec<(String, u32)> = files
        .iter()
        .map(|e| (fold_name(&text(&e.name)), e.uncompressed_size))
        .collect();
    let mut collisions = 0u64;
    let mut seen = std::collections::HashSet::new();
    for (n, _) in &names {
        if !seen.insert(n.clone()) {
            collisions += 1;
        }
    }
    names.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()).then(a.1.cmp(&b.1)));
    let mut lh = LineHash::new();
    for (n, size) in &names {
        lh.item(&[LhField::Str(n), LhField::Int(i64::from(*size))]);
    }
    let mut exts: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
    for (n, _) in &names {
        let last = n.rsplit('/').next().unwrap_or(n);
        let ext = last.rsplit_once('.').map_or("", |(_, e)| e);
        *exts.entry(ext.as_bytes().to_vec()).or_default() += 1;
    }
    let mut s = BTreeMap::new();
    let mut put = |k: &str, v: Value| {
        s.insert(k.to_string(), v);
    };
    put("status", "ok".into());
    put("entries", entries.len().into());
    put("files", files.len().into());
    put("dirs", (entries.len() - files.len()).into());
    put(
        "stored",
        files.iter().filter(|e| e.method == 0).count().into(),
    );
    put(
        "data_bytes",
        files
            .iter()
            .map(|e| u64::from(e.uncompressed_size))
            .sum::<u64>()
            .into(),
    );
    put("names_sha256", lh.finish().into());
    put(
        "exts",
        Value::Array(
            exts.keys()
                .map(|e| Value::String(String::from_utf8_lossy(e).into_owned()))
                .collect(),
        ),
    );
    put(
        "ext_counts",
        Value::Array(exts.values().map(|&c| c.into()).collect()),
    );
    put("collisions", collisions.into());
    s
}
