//! The console history.

use std::collections::VecDeque;

/// Lines kept.
pub const HISTORY_LINES: usize = 32;
/// Characters kept of each line.
pub const HISTORY_CHARS: usize = 79;

/// The newest n ≤ [`HISTORY_LINES`] entered lines, numbered 0 (newest) … n − 1, and the selection p that the next
/// `[` / `]` starts from. Empty at program start; it lives for the whole run (not saved).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    lines: VecDeque<Vec<u8>>,
    selection: usize,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    /// Number of lines n.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Line i (0 = newest).
    pub fn line(&self, i: usize) -> Option<&[u8]> {
        self.lines.get(i).map(Vec::as_slice)
    }

    /// The selection p.
    pub fn selection(&self) -> usize {
        self.selection
    }

    /// Enter a line (each Enter, each `Execute`, every line also an empty or unknown one): a line equal to line 0
    /// (compared in full, case-sensitive) leaves the lines unchanged and makes p = 0; any other becomes line 0 (its
    /// first [`HISTORY_CHARS`] characters), a 33rd line is dropped, and p = 1.
    pub fn enter(&mut self, line: &[u8]) {
        if self.lines.front().is_some_and(|l| l.as_slice() == line) {
            self.selection = 0;
            return;
        }
        self.lines
            .push_front(line[..line.len().min(HISTORY_CHARS)].to_vec());
        self.lines.truncate(HISTORY_LINES);
        self.selection = 1;
    }

    /// `[` (older): p = (p + 1) mod n; the line p. `None` with an empty history.
    pub fn older(&mut self) -> Option<&[u8]> {
        let n = self.lines.len();
        if n == 0 {
            return None;
        }
        self.selection = (self.selection + 1) % n;
        self.line(self.selection)
    }

    /// `]` (newer): p = (p − 1) mod n (−1 becomes n − 1); the line p. `None` with an empty history.
    pub fn newer(&mut self) -> Option<&[u8]> {
        let n = self.lines.len();
        if n == 0 {
            return None;
        }
        self.selection = (self.selection % n + n - 1) % n;
        self.line(self.selection)
    }
}
