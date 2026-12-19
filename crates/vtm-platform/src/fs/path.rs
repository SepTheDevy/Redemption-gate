//! Path syntax and normalisation (spec platform/fs §2).

use super::FsError;

/// `\` and `/` both separate components.
pub(crate) fn is_sep(b: u8) -> bool {
    b == b'\\' || b == b'/'
}

/// Whether the text holds a `*` or `?`.
pub(crate) fn has_wildcard(p: &[u8]) -> bool {
    p.iter().any(|&b| b == b'*' || b == b'?')
}

/// Whether the path starts with a drive letter and a colon.
pub(crate) fn has_drive(p: &[u8]) -> bool {
    p.len() >= 2 && p[0].is_ascii_alphabetic() && p[1] == b':'
}

/// A normalised absolute path: a drive, its components and whether the text ended in a separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NormPath {
    /// The drive letter, in the case it was given (or the current directory's).
    pub letter: u8,
    /// Components below the drive root. A literal `..` here was left by the inner-dot rule and fails lookup.
    pub comps: Vec<Vec<u8>>,
    /// The path ends in a separator (or its last component was made only of dots and spaces).
    pub trailing_sep: bool,
}

impl NormPath {
    /// The text form: `<letter>:\` + components joined with `\` (+ `\` when a trailing separator was kept).
    pub fn text(&self) -> Vec<u8> {
        let mut out = vec![self.letter, b':', b'\\'];
        for (i, c) in self.comps.iter().enumerate() {
            if i > 0 {
                out.push(b'\\');
            }
            out.extend_from_slice(c);
        }
        if self.trailing_sep && !self.comps.is_empty() {
            out.push(b'\\');
        }
        out
    }
}

/// Make `path` absolute and normalise it. `cwd_letter`/`cwd` are the current directory; every other drive's
/// current directory is its root (the game never changes directory).
pub(crate) fn normalize(path: &[u8], cwd_letter: u8, cwd: &[Vec<u8>]) -> Result<NormPath, FsError> {
    if path.is_empty() {
        return Err(FsError::PathNotFound);
    }
    let (letter, mut comps, rest) = if has_drive(path) {
        let letter = path[0];
        let rest = &path[2..];
        let base = if !rest.first().is_some_and(|&b| is_sep(b))
            && letter.eq_ignore_ascii_case(&cwd_letter)
        {
            cwd.to_vec()
        } else {
            Vec::new()
        };
        (letter, base, rest)
    } else if is_sep(path[0]) {
        (cwd_letter, Vec::new(), path)
    } else {
        (cwd_letter, cwd.to_vec(), path)
    };

    let ends_in_sep = rest.last().is_some_and(|&b| is_sep(b));
    let parts: Vec<&[u8]> = rest
        .split(|&b| is_sep(b))
        .filter(|c| !c.is_empty())
        .collect();
    let mut trailing_sep = ends_in_sep;
    for (i, part) in parts.iter().enumerate() {
        let is_last = i + 1 == parts.len() && !ends_in_sep;
        match *part {
            b"." => {}
            b".." => {
                comps.pop();
            }
            _ if is_last => {
                // Trailing dots and spaces of the last component go, in any mix; nothing left names the directory.
                let keep = part
                    .iter()
                    .rposition(|&b| b != b'.' && b != b' ')
                    .map_or(0, |p| p + 1);
                if keep == 0 {
                    trailing_sep = true;
                } else {
                    comps.push(part[..keep].to_vec());
                }
            }
            _ => {
                // An inner component loses exactly one trailing dot; the result is not evaluated again.
                let mut c = part.to_vec();
                if c.last() == Some(&b'.') {
                    c.pop();
                }
                comps.push(c);
            }
        }
    }
    Ok(NormPath {
        letter,
        comps,
        trailing_sep,
    })
}
