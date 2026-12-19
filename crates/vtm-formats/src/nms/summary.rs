//! The `nms` loaded-data summary: the keyword table over the data lines plus the stored
//! motion, attachment and mouth lines.

use serde_json::Value;
use vtm_trace::loaded::{LhField, LineHash};

use super::{LineKind, MotionSet};
use crate::summary::{Summary, keyword_table, name, ok, qf};
use crate::text::words;

/// The summary of a motion set from the lines of its file.
pub fn summary(lines: &[Vec<u8>]) -> Summary {
    let mut set = MotionSet::default();
    let mut data_lines: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut motions = LineHash::new();
    let mut tag_rows = 0usize;
    for line in lines {
        let kind = set.apply_line(line);
        if matches!(kind, LineKind::Comment | LineKind::Empty) {
            continue;
        }
        let tokens: Vec<Vec<u8>> = words(line).into_iter().map(<[u8]>::to_vec).collect();
        match kind {
            LineKind::Motion => {
                let folded: Vec<String> = tokens.iter().map(|t| name(t)).collect();
                let fields: Vec<LhField<'_>> = folded.iter().map(|t| LhField::Str(t)).collect();
                motions.item(&fields);
            }
            LineKind::Attach => tag_rows += 1,
            _ => {}
        }
        data_lines.push(tokens);
    }
    let mut s = ok();
    keyword_table(&mut s, &data_lines);
    s.insert("motions".into(), set.entries.len().into());
    s.insert("tag_rows".into(), tag_rows.into());
    s.insert("mouth_rows".into(), set.mouth_rows.into());
    s.insert("motions_sha256".into(), motions.finish().into());
    let mut lh = LineHash::new();
    for (i, m) in set.mouths.iter().enumerate() {
        if let Some(m) = m {
            let letter = ((b'a' + i as u8) as char).to_string();
            let mut f = vec![LhField::Str(&letter), LhField::Int(i64::from(m.value))];
            f.extend(m.vector.map(qf));
            lh.item(&f);
        }
    }
    s.insert("mouths_sha256".into(), Value::from(lh.finish()));
    s
}
