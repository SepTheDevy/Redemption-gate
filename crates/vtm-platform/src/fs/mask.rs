//! Enumeration masks, the short-name extension effect and the enumeration order (spec platform/fs §4.3-§4.4, §5).

use std::cmp::Ordering;

/// The enumeration order of §4.3 (without the leading `.`/`..`): bytes compared after mapping `a`-`z` to `A`-`Z`,
/// a prefix first, ties broken by the unmapped bytes. Bytes 0x80-0xFF compare by value.
pub fn collate(a: &[u8], b: &[u8]) -> Ordering {
    let upper = |s: &[u8]| s.iter().map(u8::to_ascii_uppercase).collect::<Vec<u8>>();
    upper(a).cmp(&upper(b)).then_with(|| a.cmp(b))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    /// `*`: any run of bytes, dots included.
    Star,
    /// `?`: one byte, or nothing where the name has a `.` or ends.
    One,
    /// A `.` followed by a wildcard: a `.`, or nothing at the end of the name.
    Dot,
    /// Any other byte, ASCII case-insensitive.
    Lit(u8),
}

/// A compiled enumeration mask (the part after the last separator; it holds a wildcard).
#[derive(Clone, Debug)]
pub(crate) struct Mask {
    toks: Vec<Tok>,
    /// For `*.EXT` with a three-byte EXT: EXT upper-cased, also matched against short-name extensions.
    short_ext: Option<[u8; 3]>,
    /// The mask `*.` (outside the spec): names without an extension.
    no_ext: bool,
}

impl Mask {
    pub fn new(mask: &[u8]) -> Mask {
        if mask == b"*." {
            return Mask {
                toks: Vec::new(),
                short_ext: None,
                no_ext: true,
            };
        }
        // A mask ending in `.` matches as without it.
        let mut m = mask;
        while m.len() > 1 && m.ends_with(b".") {
            m = &m[..m.len() - 1];
        }
        let toks = m
            .iter()
            .enumerate()
            .map(|(i, &b)| match b {
                b'*' => Tok::Star,
                b'?' => Tok::One,
                b'.' if matches!(m.get(i + 1), Some(b'*' | b'?')) => Tok::Dot,
                _ => Tok::Lit(b),
            })
            .collect();
        let short_ext = match m {
            [b'*', b'.', e @ ..]
                if e.len() == 3 && !e.iter().any(|b| matches!(b, b'*' | b'?' | b'.')) =>
            {
                Some([
                    e[0].to_ascii_uppercase(),
                    e[1].to_ascii_uppercase(),
                    e[2].to_ascii_uppercase(),
                ])
            }
            _ => None,
        };
        Mask {
            toks,
            short_ext,
            no_ext: false,
        }
    }

    /// Whether an entry with this stored name is listed.
    pub fn matches(&self, name: &[u8]) -> bool {
        let dots = name == b"." || name == b"..";
        if self.no_ext {
            return dots || !name.iter().skip(1).any(|&b| b == b'.');
        }
        if glob(&self.toks, name) {
            return true;
        }
        match self.short_ext {
            Some(ext) => !dots && !is_valid_short(name) && short_ext(name).as_slice() == ext,
            None => false,
        }
    }
}

/// Mask matching by dynamic programming over (mask position, name position).
fn glob(toks: &[Tok], name: &[u8]) -> bool {
    let w = name.len();
    let mut next = vec![false; w + 1];
    next[w] = true;
    for &tok in toks.iter().rev() {
        let mut cur = vec![false; w + 1];
        for j in (0..=w).rev() {
            let at_dot_or_end = j == w || name[j] == b'.';
            cur[j] = match tok {
                Tok::Star => next[j] || (j < w && cur[j + 1]),
                Tok::One => (j < w && next[j + 1]) || (at_dot_or_end && next[j]),
                Tok::Dot => (j < w && name[j] == b'.' && next[j + 1]) || (j == w && next[j]),
                Tok::Lit(c) => j < w && name[j].eq_ignore_ascii_case(&c) && next[j + 1],
            };
        }
        next = cur;
    }
    next[0]
}

/// A byte allowed in an 8.3 name (the dot aside).
fn short_byte_ok(b: u8) -> bool {
    b > b' ' && b < 0x7f && !b"+,;=[]<>:\"/\\|?*.".contains(&b)
}

/// Whether `name` is a valid 8.3 name, i.e. has no separate short name.
pub(crate) fn is_valid_short(name: &[u8]) -> bool {
    if name.first().is_none_or(|&b| b == b'.') {
        return false;
    }
    let mut parts = name.splitn(2, |&b| b == b'.');
    let base = parts.next().unwrap_or_default();
    let ext = parts.next();
    let base_ok = (1..=8).contains(&base.len()) && base.iter().all(|&b| short_byte_ok(b));
    let ext_ok =
        ext.is_none_or(|e| (1..=3).contains(&e.len()) && e.iter().all(|&b| short_byte_ok(b)));
    base_ok && ext_ok
}

/// The extension of the short name: the first three bytes after the last dot, upper-cased, bytes not valid in 8.3
/// names replaced by `_`; empty without a dot after the first byte.
pub(crate) fn short_ext(name: &[u8]) -> Vec<u8> {
    match name.iter().rposition(|&b| b == b'.') {
        Some(p) if p >= 1 => name[p + 1..]
            .iter()
            .take(3)
            .map(|&b| {
                if short_byte_ok(b) {
                    b.to_ascii_uppercase()
                } else {
                    b'_'
                }
            })
            .collect(),
        _ => Vec::new(),
    }
}
