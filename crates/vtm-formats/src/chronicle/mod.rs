//! Chronicles (`.nsc`, spec `chronicle`), their manifests (`.nmf`, [`manifest`], manifest) and the
//! multiplayer storyteller lists (`.nss`, `.nst`, [`storyteller`], manifest §8, out of scope for single-player).
//!
//! A chronicle is a numbered list of locations, the exits between them, script classes, the portal and revive
//! places, a flag word and the name of its manifest. [`Chronicle::parse`] reads the line pieces of a file
//! (510-byte pieces, [`Overflow::Split`]) into the state after loading.

pub mod manifest;
pub mod storyteller;

use crate::story_text::{DataLines, NAME_MAX, chronicle_tokens, cut, parse_dec, parse_hex};

pub use crate::story_text::{Overflow, PIECE_510 as PIECE};

/// At most this many locations are accepted.
pub const MAX_LOCATIONS: usize = 128;
/// Exit numbers (and entry numbers) are 0 ... 31.
pub const MAX_EXITS: usize = 32;
/// At most this many script classes.
pub const MAX_SCRIPTS: usize = 8;
/// Stored bytes of a location name.
pub const LOCATION_NAME_MAX: usize = 127;

/// Exit flag bit: closed.
pub const EXIT_CLOSED: u32 = 0x1;
/// Exit flag bit: one-way.
pub const EXIT_ONE_WAY: u32 = 0x100;

/// An accepted `location` record, stored values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// Up to 127 bytes, as written.
    pub name: Vec<u8>,
    pub level: Vec<u8>,
    /// As written; the literal `null` (any case) means "no scene", see [`Location::scene_name`].
    pub scene: Vec<u8>,
    pub map_pane: Vec<u8>,
    pub map_marker: Vec<u8>,
    /// Location flag bits; 0 when absent or unparsed.
    pub flags: u32,
}

impl Location {
    /// The scene to request, `None` for the literal `null`.
    pub fn scene_name(&self) -> Option<&[u8]> {
        (!self.scene.eq_ignore_ascii_case(b"null")).then_some(self.scene.as_slice())
    }
}

/// An accepted `exit` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExitLine {
    /// SOURCE and TARGET as written in the line.
    pub source_name: Vec<u8>,
    pub target_name: Vec<u8>,
    /// The location indices they name (the first location of that name).
    pub source: usize,
    pub target: usize,
    pub exit: u32,
    pub entry: u32,
    /// FLAGS as resolved (0 when absent or unparsed).
    pub flags: u32,
}

/// One exit of a location after loading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exit {
    /// Destination location index and arrival entry; `None` = leads nowhere.
    pub to: Option<(usize, u32)>,
    pub closed: bool,
}

/// A place (location index and entry) of the `portal` and `reviveloc` settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub location: usize,
    pub entry: i32,
}

/// A chronicle after loading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chronicle {
    /// Accepted locations in file order: the location index is the position.
    pub locations: Vec<Location>,
    /// Accepted exit lines in file order.
    pub exit_lines: Vec<ExitLine>,
    /// Per location, its exit table: exit count entries.
    pub exits: Vec<Vec<Exit>>,
    /// Script classes in file order (stored names, at most 8). Whether a class exists is checked by the consumer.
    pub scripts: Vec<Vec<u8>>,
    /// The last accepted `portal` record; `None` = the default (location 0, entry 0).
    pub portal: Option<Place>,
    /// The last accepted `reviveloc` record; `None` = the default.
    pub revive: Option<Place>,
    /// The manifest name (stored), `None` when no `metafile` record.
    pub metafile: Option<Vec<u8>>,
    /// The flag word of the last `flags` record with a parsed value; `None` = 0.
    pub flags: Option<u32>,
    /// The data lines (summary shape, §10).
    pub data: DataLines,
}

/// A chronicle without any accepted location fails to load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("chronicle has no accepted location")]
pub struct NoLocation;

impl Chronicle {
    /// Reads the line pieces of a chronicle file. Fails when no location is accepted.
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> Result<Chronicle, NoLocation> {
        let mut c = Chronicle::default();
        let mut table = Vec::<[(Option<(usize, u32)>, bool); MAX_EXITS]>::new();
        let mut count = Vec::<usize>::new();
        for line in lines {
            let line = line.as_ref();
            if matches!(line.first(), Some(b'#' | b';')) {
                continue;
            }
            let t = chronicle_tokens(line);
            if t.is_empty() {
                continue;
            }
            c.data.push(&t);
            let kw = t[0].to_ascii_lowercase();
            match kw.as_slice() {
                b"location" if t.len() >= 6 => {
                    if c.locations.len() >= MAX_LOCATIONS {
                        continue;
                    }
                    c.locations.push(Location {
                        name: cut(t[1], LOCATION_NAME_MAX).to_vec(),
                        level: cut(t[2], NAME_MAX).to_vec(),
                        scene: cut(t[3], NAME_MAX).to_vec(),
                        map_pane: cut(t[4], NAME_MAX).to_vec(),
                        map_marker: cut(t[5], NAME_MAX).to_vec(),
                        flags: t.get(6).and_then(|f| parse_hex(f)).unwrap_or(0),
                    });
                    table.push([(None, false); MAX_EXITS]);
                    count.push(0);
                }
                b"exit" if t.len() >= 5 => {
                    let (Some(src), Some(dst)) = (c.find(t[1]), c.find(t[3])) else {
                        continue;
                    };
                    let (exit, entry) = (parse_dec(t[2]), parse_dec(t[4]));
                    // ENTRY outside 0 ... 31 is implementation-defined; the line is ignored.
                    let range = 0..MAX_EXITS as i32;
                    if !range.contains(&exit) || !range.contains(&entry) {
                        continue;
                    }
                    let (exit, entry) = (exit as u32, entry as u32);
                    let flags = t.get(5).and_then(|f| parse_hex(f)).unwrap_or(0);
                    let closed = flags & EXIT_CLOSED != 0;
                    let set = |slot: &mut (Option<(usize, u32)>, bool), to| {
                        slot.0 = Some(to);
                        slot.1 |= closed;
                    };
                    set(&mut table[src][exit as usize], (dst, entry));
                    if flags & EXIT_ONE_WAY == 0 {
                        set(&mut table[dst][entry as usize], (src, exit));
                    }
                    count[src] = count[src].max(exit as usize + 1);
                    count[dst] = count[dst].max(entry as usize + 1);
                    c.exit_lines.push(ExitLine {
                        source_name: t[1].to_vec(),
                        target_name: t[3].to_vec(),
                        source: src,
                        target: dst,
                        exit,
                        entry,
                        flags,
                    });
                }
                b"script" if t.len() >= 2 => {
                    if c.scripts.len() < MAX_SCRIPTS {
                        c.scripts.push(cut(t[1], NAME_MAX).to_vec());
                    }
                }
                b"portal" | b"reviveloc" if t.len() >= 2 => {
                    let Some(location) = c.find(t[1]) else {
                        continue;
                    };
                    let place = Place {
                        location,
                        entry: t.get(2).map_or(0, |e| parse_dec(e)),
                    };
                    if kw == b"portal" {
                        c.portal = Some(place);
                    } else {
                        c.revive = Some(place);
                    }
                }
                b"metafile" if t.len() >= 2 => c.metafile = Some(cut(t[1], NAME_MAX).to_vec()),
                b"flags" if t.len() >= 2 => {
                    if let Some(v) = parse_hex(t[1]) {
                        c.flags = Some(v);
                    }
                }
                _ => {}
            }
        }
        if c.locations.is_empty() {
            return Err(NoLocation);
        }
        c.exits = table
            .iter()
            .zip(&count)
            .map(|(row, &n)| {
                row[..n]
                    .iter()
                    .map(|&(to, closed)| Exit { to, closed })
                    .collect()
            })
            .collect();
        Ok(c)
    }

    /// The index of the first location whose name equals `name` ASCII case-insensitively (a reference is compared
    /// on the bytes a location name stores, 127).
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        let name = cut(name, LOCATION_NAME_MAX);
        self.locations
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(name))
    }

    /// The portal place after loading (default location 0, entry 0).
    pub fn portal_place(&self) -> Place {
        self.portal.unwrap_or(Place {
            location: 0,
            entry: 0,
        })
    }

    /// The revive place after loading (default location 0, entry 0).
    pub fn revive_place(&self) -> Place {
        self.revive.unwrap_or(Place {
            location: 0,
            entry: 0,
        })
    }

    /// The chronicle flag word after loading (default 0).
    pub fn flag_word(&self) -> u32 {
        self.flags.unwrap_or(0)
    }

    /// The display title key: the requested chronicle name without its extension, cut to 31 bytes.
    pub fn title_key(requested: &[u8]) -> Vec<u8> {
        cut(&crate::archive::ext::strip(requested), NAME_MAX).to_vec()
    }
}
