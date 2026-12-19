//! Default-extension rules. The file-name part of a name is the text after its last `\`
//! (a `/` is an ordinary byte here); its extension is the text after the last `.` of the file-name part.

/// The position of the last `.` of the file-name part, if any.
fn ext_dot(name: &[u8]) -> Option<usize> {
    let start = name.iter().rposition(|&b| b == b'\\').map_or(0, |i| i + 1);
    name[start..]
        .iter()
        .rposition(|&b| b == b'.')
        .map(|i| start + i)
}

/// The extension of a name (the text after the last `.` of its file-name part), `None` when it has no `.`.
pub fn extension(name: &[u8]) -> Option<&[u8]> {
    ext_dot(name).map(|i| &name[i + 1..])
}

/// **append X**: when the name has no extension, append `.` and X; otherwise the name unchanged.
pub fn append(name: &[u8], x: &[u8]) -> Vec<u8> {
    let mut out = name.to_vec();
    if ext_dot(name).is_none() {
        out.push(b'.');
        out.extend_from_slice(x);
    }
    out
}

/// **replace X**: remove the last `.` of the file-name part and what follows (if there is one), then append `.` and
/// X.
pub fn replace(name: &[u8], x: &[u8]) -> Vec<u8> {
    let mut out = strip(name);
    out.push(b'.');
    out.extend_from_slice(x);
    out
}

/// **strip**: remove the last `.` of the file-name part and what follows, if there is one.
pub fn strip(name: &[u8]) -> Vec<u8> {
    name[..ext_dot(name).unwrap_or(name.len())].to_vec()
}

/// The first `n` bytes of a name (the game's fixed-size name buffers: 31 bytes for names, 127 for `-user`).
pub fn cut(name: &[u8], n: usize) -> &[u8] {
    &name[..name.len().min(n)]
}
