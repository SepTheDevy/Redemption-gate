//! Store stock files `.nbs`: a scanned table of 3 fields read from case-folded lines and its
//! summary.

use super::common::{
    FieldType as F, KeywordShape, LineRule, Summary, Ws, int_value, is_scanned_data_line,
    member_lines, scan_fields, tokens,
};
use super::templates::TemplateTable;

const FIELDS: [F; 3] = [F::Str, F::Str, F::Unsigned];

/// What a stock entry offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// An item of a fixed template (the folded name).
    Direct(Vec<u8>),
    /// A random item of a treasure class.
    Random(u32),
}

/// A kept stock entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockEntry {
    pub offer: Offer,
    /// Number of copies; 0 means an unlimited supply.
    pub copies: u32,
}

/// A store file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    /// The kept entries in file order.
    pub entries: Vec<StockEntry>,
    pub data_lines: usize,
    /// Records (all 3 fields read) that are direct / random, kept or not.
    pub direct_records: usize,
    pub random_records: usize,
}

impl Store {
    pub fn parse(bytes: &[u8], templates: &TemplateTable) -> Store {
        let mut s = Store::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_scanned_data_line(&line) {
                continue;
            }
            s.data_lines += 1;
            let line = line.to_ascii_lowercase();
            let Some(v) = scan_fields(&line, &FIELDS) else {
                continue;
            };
            let copies = v[2].u32();
            let what = v[1].str();
            if v[0].str().first() == Some(&b'd') {
                s.direct_records += 1;
                if templates.contains(what) {
                    s.entries.push(StockEntry {
                        offer: Offer::Direct(what.to_vec()),
                        copies,
                    });
                }
            } else {
                s.random_records += 1;
                let class = int_value(what) as u32;
                if class <= 256 {
                    s.entries.push(StockEntry {
                        offer: Offer::Random(class),
                        copies,
                    });
                }
            }
        }
        s
    }
}

/// The summary of §5: keyword shape over the data lines.
pub fn summary(bytes: &[u8]) -> Summary {
    let mut shape = KeywordShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if is_scanned_data_line(&line) {
            shape.line(&tokens(&line, Ws::Ws6));
        }
    }
    shape.finish()
}
