//! Chronicle manifests `.nmf`: the companion files of a chronicle and a few names.
//!
//! [`Manifest::parse`] reads the line pieces (510-byte pieces, split) into the records in file order; the consumer
//! applies them in that order: string, voice and template files already loaded are not read again, episode texts
//! are discarded when a manifest load begins.

use crate::story_text::{DataLines, NAME_MAX, chronicle_tokens, cut};

/// Names per `CASH` record.
pub const CASH_MAX: usize = 3;

/// One manifest record, values as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// String table to load.
    Nls(Vec<u8>),
    /// Voice table to load.
    Nvo(Vec<u8>),
    /// Episode text file to load, as given.
    Ntx(Vec<u8>),
    /// Thing-template file to load.
    Not(Vec<u8>),
    /// Multiplayer storyteller scene list (out of scope).
    Nss(Vec<u8>),
    /// Multiplayer storyteller thing list (out of scope).
    Nst(Vec<u8>),
    /// Default player name (stored, 31 bytes).
    Player(Vec<u8>),
    /// Default speaker name (stored, 31 bytes).
    Speaker(Vec<u8>),
    /// Money-template names, up to three; each is appended when it names a known thing template.
    Cash(Vec<Vec<u8>>),
}

/// A manifest: its records in file order and its data lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub records: Vec<Record>,
    pub data: DataLines,
}

impl Manifest {
    /// Reads the line pieces of a manifest. Unknown tags and tags without value are ignored.
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> Manifest {
        let mut m = Manifest::default();
        for line in lines {
            let line = line.as_ref();
            if matches!(line.first(), Some(b'#' | b';')) || line.starts_with(b"//") {
                continue;
            }
            let t = chronicle_tokens(line);
            if t.is_empty() {
                continue;
            }
            m.data.push(&t);
            let Some(&v) = t.get(1) else { continue };
            let v = v.to_vec();
            let rec = match t[0].to_ascii_lowercase().as_slice() {
                b"nls" => Record::Nls(v),
                b"nvo" => Record::Nvo(v),
                b"ntx" => Record::Ntx(v),
                b"not" => Record::Not(v),
                b"nss" => Record::Nss(v),
                b"nst" => Record::Nst(v),
                b"player" => Record::Player(cut(&v, NAME_MAX).to_vec()),
                b"speaker" => Record::Speaker(cut(&v, NAME_MAX).to_vec()),
                b"cash" => Record::Cash(t[1..].iter().take(CASH_MAX).map(|n| n.to_vec()).collect()),
                _ => continue,
            };
            m.records.push(rec);
        }
        m
    }

    /// The default player name: the last `PLAYER` record.
    pub fn player(&self) -> Option<&[u8]> {
        self.records.iter().rev().find_map(|r| match r {
            Record::Player(n) => Some(n.as_slice()),
            _ => None,
        })
    }

    /// The default speaker name: the last `SPEAKER` record.
    pub fn speaker(&self) -> Option<&[u8]> {
        self.records.iter().rev().find_map(|r| match r {
            Record::Speaker(n) => Some(n.as_slice()),
            _ => None,
        })
    }

    /// The values of the records selected by `f`, in file order.
    pub fn values(&self, f: impl Fn(&Record) -> Option<&Vec<u8>>) -> Vec<&[u8]> {
        self.records
            .iter()
            .filter_map(|r| f(r).map(Vec::as_slice))
            .collect()
    }

    /// Every `CASH` name, in file order (at most three per record), whether or not the template exists.
    pub fn cash_names(&self) -> Vec<&[u8]> {
        self.records
            .iter()
            .filter_map(|r| match r {
                Record::Cash(v) => Some(v.iter().map(Vec::as_slice)),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// The money-template list: every `CASH` name that `known` accepts, in order.
    pub fn money_templates(&self, known: impl Fn(&[u8]) -> bool) -> Vec<&[u8]> {
        self.cash_names().into_iter().filter(|n| known(n)).collect()
    }
}
