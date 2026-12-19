//! The emulated registry (spec platform/cfg §7) and its file `vtmreg.ini`.
//!
//! [`Registry`] is the in-memory store with the call semantics the game relies on and the reader and
//! canonical writer of the file format. [`RegistryStore`] binds it to `vtmreg.ini` in a directory: it loads the file
//! (or the seed of §8.5) once and rewrites it atomically after every call that changes the stored registry.

use std::io::{Read, Write};

use crate::fs::{FsError, GameFs};

/// The file of the emulated registry, in the same directory as `masquerade.ini`.
pub const VTMREG_INI: &[u8] = b"vtmreg.ini";
/// The temporary file a rewrite goes through before it is renamed over [`VTMREG_INI`].
const VTMREG_TMP: &[u8] = b"vtmreg.ini.tmp";

/// Value type: string.
pub const TYPE_SZ: u32 = 1;
/// Value type: string with environment references.
pub const TYPE_EXPAND_SZ: u32 = 2;
/// Value type: raw bytes.
pub const TYPE_BINARY: u32 = 3;
/// Value type: 32-bit little-endian number.
pub const TYPE_DWORD: u32 = 4;
/// Value type: list of strings.
pub const TYPE_MULTI_SZ: u32 = 7;

/// First line of every file the writer produces.
const FIRST_LINE: &[u8] =
    b"; vtmreg.ini - emulated registry of the game; rewritten by the engine, comments are not kept";

/// The seed content used when no vtmreg.ini exists.
const SEED: &[u8] = b"; vtmreg.ini - emulated registry of the game; rewritten by the engine, comments are not kept\r\n\
[HKEY_LOCAL_MACHINE\\Software\\Activision\\Vampire: The Masquerade - Redemption\\v1.0]\r\n\
CDDRIVE=sz:D:\\\r\n\
INSTALLTYPE=dword:00000002\r\n\
Version=sz:0.1\r\n";

/// The game's key below [`RegRoot::LocalMachine`].
pub const GAME_KEY: &[u8] = b"Software\\Activision\\Vampire: The Masquerade - Redemption\\v1.0";

/// A root of the emulated registry. Other roots are not supported (calls on them fail with status 2, §8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RegRoot {
    LocalMachine,
    CurrentUser,
}

impl RegRoot {
    /// The root's name as the writer spells it.
    pub const fn name(self) -> &'static str {
        match self {
            RegRoot::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegRoot::CurrentUser => "HKEY_CURRENT_USER",
        }
    }

    /// The root of a predefined Win32 key handle value, if it is one of the two supported roots.
    pub const fn from_handle(handle: u32) -> Option<RegRoot> {
        match handle {
            0x8000_0001 => Some(RegRoot::CurrentUser),
            0x8000_0002 => Some(RegRoot::LocalMachine),
            _ => None,
        }
    }

    /// The root named in a header: full or short name, ASCII case-insensitive.
    fn parse(name: &[u8]) -> Option<RegRoot> {
        let is = |s: &str| name.eq_ignore_ascii_case(s.as_bytes());
        if is("HKEY_LOCAL_MACHINE") || is("HKLM") {
            Some(RegRoot::LocalMachine)
        } else if is("HKEY_CURRENT_USER") || is("HKCU") {
            Some(RegRoot::CurrentUser)
        } else {
            None
        }
    }
}

/// How a create call found its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// The key did not exist and was created (Win32 disposition 1).
    Created,
    /// The key existed and was opened (Win32 disposition 2).
    Opened,
}

impl Disposition {
    /// The Win32 disposition number.
    pub const fn code(self) -> u32 {
        match self {
            Disposition::Created => 1,
            Disposition::Opened => 2,
        }
    }
}

/// Why a registry call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RegError {
    /// 2: the key or value does not exist, or the path is not usable.
    #[error("not found")]
    NotFound,
    /// 5: delete of a key that has sub keys, or of a root key itself.
    #[error("access denied")]
    AccessDenied,
    /// 161: a key path that starts with `\\`.
    #[error("bad path name")]
    BadPath,
    /// 234: the buffer is smaller than the data; nothing was stored. Carries the value's type and size.
    #[error("more data: {size} bytes needed")]
    MoreData { kind: u32, size: usize },
}

impl RegError {
    /// The Win32 status number.
    pub const fn code(self) -> u32 {
        match self {
            RegError::NotFound => 2,
            RegError::AccessDenied => 5,
            RegError::BadPath => 161,
            RegError::MoreData { .. } => 234,
        }
    }
}

/// The type and size of a queried value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueInfo {
    pub kind: u32,
    pub size: usize,
}

/// A stored value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegValue {
    /// The name in its first spelling; empty for the unnamed value.
    pub name: Vec<u8>,
    pub kind: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    root: RegRoot,
    /// The components below the root, in their stored spelling; empty for a root key.
    path: Vec<Vec<u8>>,
    /// Values in the order in which they were first set.
    values: Vec<RegValue>,
}

fn same_path(a: &[Vec<u8>], b: &[Vec<u8>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// Split a key path given to a call into its components. The empty path is the root itself. Empty components
/// (adjacent `\\`, a trailing `\\`) are ignored; a path that starts with `\\` is a bad path name (161). Blanks belong
/// to the component names.
fn split_path(path: &[u8]) -> Result<Vec<Vec<u8>>, RegError> {
    if path.first() == Some(&b'\\') {
        return Err(RegError::BadPath);
    }
    Ok(path
        .split(|&b| b == b'\\')
        .filter(|c| !c.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}

/// The in-memory emulated registry: HKEY_LOCAL_MACHINE and HKEY_CURRENT_USER with their keys in canonical order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registry {
    /// The two root keys first, then every other key in the order it came into existence.
    keys: Vec<Key>,
    /// Incremented by every call that changes the stored registry.
    revision: u64,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::empty()
    }
}

impl Registry {
    /// A registry holding only the two (empty) root keys.
    pub fn empty() -> Registry {
        let root = |root| Key {
            root,
            path: Vec::new(),
            values: Vec::new(),
        };
        Registry {
            keys: vec![root(RegRoot::LocalMachine), root(RegRoot::CurrentUser)],
            revision: 0,
        }
    }

    /// The seed content: the state a GOG installation leaves.
    pub fn seed() -> Registry {
        Registry::parse(SEED)
    }

    /// A counter that changes whenever a call changes the stored registry.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn find(&self, root: RegRoot, path: &[Vec<u8>]) -> Option<usize> {
        self.keys
            .iter()
            .position(|k| k.root == root && same_path(&k.path, path))
    }

    fn has_subkeys(&self, i: usize) -> bool {
        let key = &self.keys[i];
        self.keys.iter().any(|k| {
            k.root == key.root
                && k.path.len() > key.path.len()
                && same_path(&k.path[..key.path.len()], &key.path)
        })
    }

    /// The index of a key, creating it and its missing parents (top down, at the end of the order) if needed.
    fn ensure(&mut self, root: RegRoot, path: &[Vec<u8>]) -> (usize, Disposition) {
        if let Some(i) = self.find(root, path) {
            return (i, Disposition::Opened);
        }
        let mut stored: Vec<Vec<u8>> = Vec::new();
        let mut index = 0;
        for depth in 0..=path.len() {
            match self.find(root, &path[..depth]) {
                Some(i) => {
                    stored = self.keys[i].path.clone();
                    index = i;
                }
                None => {
                    stored.push(path[depth - 1].clone());
                    self.keys.push(Key {
                        root,
                        path: stored.clone(),
                        values: Vec::new(),
                    });
                    index = self.keys.len() - 1;
                }
            }
        }
        self.revision += 1;
        (index, Disposition::Created)
    }

    /// Store a value in key `i`: a string-typed value with non-empty data not ending in NUL gets a
    /// NUL appended; an existing name (ASCII case-insensitive) keeps its position and first spelling.
    fn put(&mut self, i: usize, name: &[u8], kind: u32, data: &[u8]) {
        let mut data = data.to_vec();
        if matches!(kind, TYPE_SZ | TYPE_EXPAND_SZ | TYPE_MULTI_SZ)
            && data.last().is_some_and(|&b| b != 0)
        {
            data.push(0);
        }
        self.put_raw(i, name, kind, data);
    }

    fn put_raw(&mut self, i: usize, name: &[u8], kind: u32, data: Vec<u8>) {
        let values = &mut self.keys[i].values;
        match values
            .iter_mut()
            .find(|v| v.name.eq_ignore_ascii_case(name))
        {
            Some(v) if v.kind == kind && v.data == data => return,
            Some(v) => {
                v.kind = kind;
                v.data = data;
            }
            None => values.push(RegValue {
                name: name.to_vec(),
                kind,
                data,
            }),
        }
        self.revision += 1;
    }

    /// Create a key, creating every missing level. The root key itself (empty path) always exists, yet its
    /// create reports [`Disposition::Created`] on every call and changes nothing.
    pub fn create_key(&mut self, root: RegRoot, path: &[u8]) -> Result<Disposition, RegError> {
        let comps = split_path(path)?;
        if comps.is_empty() {
            return Ok(Disposition::Created);
        }
        Ok(self.ensure(root, &comps).1)
    }

    /// Open an existing key: [`RegError::NotFound`] when it does not exist.
    pub fn open_key(&self, root: RegRoot, path: &[u8]) -> Result<(), RegError> {
        let comps = split_path(path)?;
        self.find(root, &comps)
            .map(|_| ())
            .ok_or(RegError::NotFound)
    }

    /// Query a value. With a buffer at least as large as the data, the data is stored at its start; a smaller
    /// buffer gets nothing and the call fails with [`RegError::MoreData`]; without a buffer only the type and size
    /// are returned. No type conversion takes place.
    pub fn query_value(
        &self,
        root: RegRoot,
        path: &[u8],
        name: &[u8],
        buf: Option<&mut [u8]>,
    ) -> Result<ValueInfo, RegError> {
        let comps = split_path(path)?;
        let key = self.find(root, &comps).ok_or(RegError::NotFound)?;
        let v = self.keys[key]
            .values
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(name))
            .ok_or(RegError::NotFound)?;
        let info = ValueInfo {
            kind: v.kind,
            size: v.data.len(),
        };
        if let Some(buf) = buf {
            if buf.len() < v.data.len() {
                return Err(RegError::MoreData {
                    kind: info.kind,
                    size: info.size,
                });
            }
            buf[..v.data.len()].copy_from_slice(&v.data);
        }
        Ok(info)
    }

    /// Set a value of an existing key. The empty name is the unnamed value.
    pub fn set_value(
        &mut self,
        root: RegRoot,
        path: &[u8],
        name: &[u8],
        kind: u32,
        data: &[u8],
    ) -> Result<(), RegError> {
        let comps = split_path(path)?;
        let key = self.find(root, &comps).ok_or(RegError::NotFound)?;
        self.put(key, name, kind, data);
        Ok(())
    }

    /// Delete a key and its values: [`RegError::AccessDenied`] when it has sub keys or is the root key itself
    /// (empty path), [`RegError::NotFound`] when it does not exist. The parent stays.
    pub fn delete_key(&mut self, root: RegRoot, path: &[u8]) -> Result<(), RegError> {
        let comps = split_path(path)?;
        let key = self.find(root, &comps).ok_or(RegError::NotFound)?;
        if comps.is_empty() || self.has_subkeys(key) {
            return Err(RegError::AccessDenied);
        }
        self.keys.remove(key);
        self.revision += 1;
        Ok(())
    }

    /// Every key in canonical order with its root, stored path components and values.
    pub fn keys(&self) -> impl Iterator<Item = (RegRoot, &[Vec<u8>], &[RegValue])> {
        self.keys
            .iter()
            .map(|k| (k.root, k.path.as_slice(), k.values.as_slice()))
    }

    /// Parse the content of a vtmreg.ini file. Ignored lines are logged as warnings.
    pub fn parse(bytes: &[u8]) -> Registry {
        let mut reg = Registry::empty();
        let mut current: Option<usize> = None;
        for (n, line) in split_lines(bytes).into_iter().enumerate() {
            let line = trim_blanks(line);
            if line.is_empty() || line[0] == b';' || line[0] == b'#' {
                continue;
            }
            if line[0] == b'[' {
                current = parse_header(line).map(|(root, path)| reg.ensure(root, &path).0);
                if current.is_none() {
                    log::warn!("vtmreg.ini line {}: invalid header, section ignored", n + 1);
                }
                continue;
            }
            match (current, parse_entry(line)) {
                // String types get a terminating NUL as for a set.
                (Some(key), Some((name, kind, data))) => reg.put(key, &name, kind, &data),
                (None, _) => log::warn!(
                    "vtmreg.ini line {}: entry outside a valid section ignored",
                    n + 1
                ),
                (_, None) => log::warn!("vtmreg.ini line {}: malformed entry ignored", n + 1),
            }
        }
        reg.revision = 0;
        reg
    }

    /// The canonical file form.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = FIRST_LINE.to_vec();
        out.extend_from_slice(b"\r\n");
        for (i, key) in self.keys.iter().enumerate() {
            let is_root = key.path.is_empty();
            if key.values.is_empty() && (is_root || self.has_subkeys(i)) {
                continue;
            }
            out.push(b'[');
            out.extend_from_slice(key.root.name().as_bytes());
            for comp in &key.path {
                out.push(b'\\');
                out.extend(escape(comp, b"\\[]"));
            }
            out.extend_from_slice(b"]\r\n");
            for v in &key.values {
                if v.name.is_empty() {
                    out.push(b'@');
                } else {
                    out.extend(escape(&v.name, b"=[];#@"));
                }
                out.push(b'=');
                write_data(&mut out, v);
                out.extend_from_slice(b"\r\n");
            }
        }
        out
    }
}

/// The data part of a value line.
fn write_data(out: &mut Vec<u8>, v: &RegValue) {
    if v.kind == TYPE_DWORD
        && let Ok(b) = <[u8; 4]>::try_from(v.data.as_slice())
    {
        out.extend_from_slice(format!("dword:{:08x}", u32::from_le_bytes(b)).as_bytes());
    } else if v.kind == TYPE_SZ
        && let Some((&0, text)) = v.data.split_last()
        && !text.contains(&0)
    {
        out.extend_from_slice(b"sz:");
        out.extend(escape(text, b""));
    } else {
        out.extend_from_slice(format!("hex({}):", v.kind).as_bytes());
        let bytes: Vec<String> = v.data.iter().map(|b| format!("{b:02x}")).collect();
        out.extend_from_slice(bytes.join(",").as_bytes());
    }
}

/// Escape a field: bytes 00-1F and 7F-FF, `%`, a space at either end, and the `extra` bytes.
fn escape(field: &[u8], extra: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let last = field.len().saturating_sub(1);
    let mut out = Vec::with_capacity(field.len());
    for (i, &b) in field.iter().enumerate() {
        let edge_space = b == b' ' && (i == 0 || i == last);
        if !(0x20..0x7F).contains(&b) || b == b'%' || edge_space || extra.contains(&b) {
            out.extend_from_slice(&[b'%', HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]]);
        } else {
            out.push(b);
        }
    }
    out
}

fn hex_value(c: u8) -> Option<u8> {
    char::from(c)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// Undo the escapes of §8.3: `%` and two hex digits (either case) is that byte; any other `%` is literal.
fn unescape(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                s.get(i + 1).and_then(|&c| hex_value(c)),
                s.get(i + 2).and_then(|&c| hex_value(c)),
            )
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

fn is_blank(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn trim_blanks(s: &[u8]) -> &[u8] {
    let i = s.iter().position(|&b| !is_blank(b)).unwrap_or(s.len());
    let s = &s[i..];
    let j = s.iter().rposition(|&b| !is_blank(b)).map_or(0, |j| j + 1);
    &s[..j]
}

/// Lines end at CR LF, LF or CR.
fn split_lines(text: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            b'\r' | b'\n' => {
                lines.push(&text[start..i]);
                i += if text[i] == b'\r' && text.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// A header line: `[ROOT]` or `[ROOT\component\...]`; `None` when invalid. Unescaped blanks directly inside
/// the brackets and around each `\\` are ignored before the components are unescaped.
fn parse_header(line: &[u8]) -> Option<(RegRoot, Vec<Vec<u8>>)> {
    let inner = line.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let mut parts = inner.split(|&b| b == b'\\').map(trim_blanks);
    let root = RegRoot::parse(parts.next()?)?;
    let mut path = Vec::new();
    for part in parts {
        if part.is_empty() {
            return None;
        }
        path.push(unescape(part));
    }
    Some((root, path))
}

/// `s` without a leading `tag`, the tag matched ignoring ASCII case.
fn strip_tag<'a>(s: &'a [u8], tag: &[u8]) -> Option<&'a [u8]> {
    (s.len() >= tag.len() && s[..tag.len()].eq_ignore_ascii_case(tag)).then(|| &s[tag.len()..])
}

/// An entry line: (name, type, stored bytes); `None` when malformed.
fn parse_entry(line: &[u8]) -> Option<(Vec<u8>, u32, Vec<u8>)> {
    let eq = line.iter().position(|&b| b == b'=')?;
    let raw_name = trim_blanks(&line[..eq]);
    let name = if raw_name == b"@" {
        Vec::new()
    } else {
        unescape(raw_name)
    };
    let skip = line[eq + 1..].iter().take_while(|&&b| is_blank(b)).count();
    let data = &line[eq + 1 + skip..];
    if let Some(text) = strip_tag(data, b"sz:") {
        let mut bytes = unescape(text);
        bytes.push(0);
        Some((name, TYPE_SZ, bytes))
    } else if let Some(digits) = strip_tag(data, b"dword:") {
        if digits.len() != 8 || !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let n = u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
        Some((name, TYPE_DWORD, n.to_le_bytes().to_vec()))
    } else if let Some(bytes) = strip_tag(data, b"hex:") {
        Some((name, TYPE_BINARY, parse_hex_bytes(bytes)?))
    } else if let Some(rest) = strip_tag(data, b"hex(") {
        let close = rest.iter().position(|&b| b == b')')?;
        let digits = &rest[..close];
        let bytes = rest[close + 1..].strip_prefix(b":")?;
        if digits.is_empty() || digits.len() > 10 || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let kind = std::str::from_utf8(digits).ok()?.parse::<u64>().ok()?;
        Some((name, u32::try_from(kind).ok()?, parse_hex_bytes(bytes)?))
    } else {
        None
    }
}

/// `b1,b2,...` with exactly two hex digits per byte; empty text = no bytes.
fn parse_hex_bytes(s: &[u8]) -> Option<Vec<u8>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(|&b| b == b',')
        .map(|p| match p {
            [hi, lo] => Some((hex_value(*hi)? << 4) | hex_value(*lo)?),
            _ => None,
        })
        .collect()
}

/// The emulated registry backed by `vtmreg.ini` in a directory.
#[derive(Clone, Debug)]
pub struct RegistryStore {
    reg: Registry,
    dir: Vec<u8>,
    /// False when vtmreg.ini exists but could not be read: it is then never rewritten in this run.
    writable: bool,
}

impl RegistryStore {
    /// Load `vtmreg.ini` from the game directory `dir` (the directory of masquerade.ini); without the file the
    /// registry starts with the seed content. Nothing is written until a call changes the registry. A file that
    /// exists but cannot be read (no permission, not a regular file, an I/O error) is treated as missing, and is then
    /// never overwritten during this run: changes stay in memory. A leftover `vtmreg.ini.tmp` is ignored.
    pub fn load(fs: &GameFs, dir: &[u8]) -> RegistryStore {
        let path = super::join(dir, VTMREG_INI);
        let read = fs.open_read(&path).and_then(|mut f| {
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes)?;
            Ok(bytes)
        });
        let (reg, writable) = match read {
            Ok(bytes) => (Registry::parse(&bytes), true),
            Err(FsError::FileNotFound | FsError::PathNotFound) => (Registry::seed(), true),
            Err(e) => {
                log::warn!(
                    "vtmreg.ini: cannot be read ({e}); starting from the seed, and the file is not rewritten"
                );
                (Registry::seed(), false)
            }
        };
        RegistryStore {
            reg,
            dir: dir.to_vec(),
            writable,
        }
    }

    /// Whether changes are written to vtmreg.ini (false after the file could not be read at load).
    pub fn writable(&self) -> bool {
        self.writable
    }

    /// The registry in memory.
    pub fn registry(&self) -> &Registry {
        &self.reg
    }

    /// The game path of the backing file.
    pub fn path(&self) -> Vec<u8> {
        super::join(&self.dir, VTMREG_INI)
    }

    /// Run a mutating call and rewrite the file if it changed the registry. A failed write is logged; the call's
    /// own result is returned regardless.
    fn mutate<T>(&mut self, fs: &GameFs, call: impl FnOnce(&mut Registry) -> T) -> T {
        let before = self.reg.revision();
        let result = call(&mut self.reg);
        if self.reg.revision() != before
            && self.writable
            && let Err(e) = self.save(fs)
        {
            log::warn!("vtmreg.ini: rewrite failed: {e}");
        }
        result
    }

    /// Write the canonical form to the temporary file `vtmreg.ini.tmp` in the same directory (created or truncated),
    /// flush it and rename it over vtmreg.ini (a host-level atomic replace, fs §1). A temporary file left behind by a
    /// failed write or rename is removed when possible. Refused when the store is not [`writable`](Self::writable).
    pub fn save(&self, fs: &GameFs) -> Result<(), FsError> {
        if !self.writable {
            return Err(FsError::AccessDenied);
        }
        let tmp = super::join(&self.dir, VTMREG_TMP);
        let mut file = fs.create(&tmp)?.file;
        let written = file
            .write_all(&self.reg.to_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let tmp_host = fs.host_path(&tmp)?;
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp_host);
            return Err(e.into());
        }
        let dst_host = fs.host_path(self.path()).unwrap_or_else(|_| {
            tmp_host.with_file_name(String::from_utf8_lossy(VTMREG_INI).as_ref())
        });
        std::fs::rename(&tmp_host, &dst_host).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_host);
            FsError::from(e)
        })
    }

    /// See [`Registry::create_key`].
    pub fn create_key(
        &mut self,
        fs: &GameFs,
        root: RegRoot,
        path: &[u8],
    ) -> Result<Disposition, RegError> {
        self.mutate(fs, |r| r.create_key(root, path))
    }

    /// See [`Registry::open_key`].
    pub fn open_key(&self, root: RegRoot, path: &[u8]) -> Result<(), RegError> {
        self.reg.open_key(root, path)
    }

    /// See [`Registry::query_value`].
    pub fn query_value(
        &self,
        root: RegRoot,
        path: &[u8],
        name: &[u8],
        buf: Option<&mut [u8]>,
    ) -> Result<ValueInfo, RegError> {
        self.reg.query_value(root, path, name, buf)
    }

    /// See [`Registry::set_value`].
    pub fn set_value(
        &mut self,
        fs: &GameFs,
        root: RegRoot,
        path: &[u8],
        name: &[u8],
        kind: u32,
        data: &[u8],
    ) -> Result<(), RegError> {
        self.mutate(fs, |r| r.set_value(root, path, name, kind, data))
    }

    /// See [`Registry::delete_key`].
    pub fn delete_key(&mut self, fs: &GameFs, root: RegRoot, path: &[u8]) -> Result<(), RegError> {
        self.mutate(fs, |r| r.delete_key(root, path))
    }
}
