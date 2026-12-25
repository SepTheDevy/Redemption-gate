//! Aids of the pointer. The keys themselves are in `keys/book.rs`.
use super::{super::tip::DELAYS, Choice, Item, Kind, Source, free};

const TIPS: &[Choice] = &[("At once", ""), ("0.2 seconds", ""), ("0.5 seconds", "")];
pub(super) const ITEMS: &[Item] = &[
    Item {
        id: "names",
        group: "Pointer",
        name: "Names always on",
        hint: "Names over everything you can use, without holding a key.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.names.into()),
        write: |g, v| g.tune(|s| s.names = v == 1),
        blocked: free,
    },
    Item {
        id: "tips",
        group: "Pointer",
        name: "Tooltips",
        hint: "How long the pointer rests before an explanation shows.",
        kind: Kind::Choice(TIPS),
        source: Source::Settings(|s| {
            (DELAYS.iter().position(|&t| t == s.screen.tip_delay)).unwrap_or(1) as i32
        }),
        write: |g, v| g.tune(|s| s.screen.tip_delay = DELAYS[v as usize]),
        blocked: free,
    },
];
