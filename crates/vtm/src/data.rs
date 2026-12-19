//! Read access to the game data for the engine's subsystems: the data roots with their archives,
//! whole resources with their resource locators, the string
//! tables and the credits list.

use std::path::Path;

use vtm_formats::archive::{ResStream, Resource, Resources};
use vtm_formats::strings::{StringTables, parse_credits};
use vtm_formats::text::read_lines_max;
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::DataRoots;

/// The longest string-table line piece.
const STRING_LINE_MAX: usize = 1023;

/// The string tables loaded at the engine start.
pub const START_TABLES: [&str; 4] = ["chronicles", "effects", "game", "system"];

/// The game data of a run (read-only).
pub struct GameData {
    pub fs: GameFs,
    pub res: Resources,
}

/// Every byte of a stream.
pub fn read_all(s: &mut ResStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = s.read(&mut buf, 1, 8192);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    out
}

impl GameData {
    /// The data of the install at `dir` with the data roots of the run (`-user DIR` first, fs §10.2).
    pub fn open(dir: &Path, user_dir: Option<&[u8]>) -> Option<GameData> {
        let fs = GameFs::new(dir).ok()?;
        let res = Resources::mount(&fs, DataRoots::configure(&fs, user_dir, None));
        Some(GameData { fs, res })
    }

    /// A resource's bytes and its resource locator.
    pub fn read(&self, r: &Resource<'_>) -> Option<(Vec<u8>, Option<String>)> {
        let mut o = self.res.open_resource(&self.fs, r)?;
        let loc = self.res.locator(&o.found);
        Some((read_all(&mut o.stream), loc))
    }

    /// A resource a player opens by its resolved path (MP3 and streamed sounds, videos; archive_lookup §5.2 item 1):
    /// found only as an archive member it cannot be played (`None`).
    pub fn read_media(&self, r: &Resource<'_>) -> Option<(Vec<u8>, Option<String>)> {
        for request in r.requests() {
            let Some(found) = self.res.lookup(&self.fs, request.kind, &request.name).found else {
                continue;
            };
            if r.needs_loose_file(&request) && !found.is_loose() {
                return None;
            }
            let mut o = self.res.open(&self.fs, &request)?;
            let loc = self.res.locator(&o.found);
            return Some((read_all(&mut o.stream), loc));
        }
        None
    }

    /// The line pieces of a text resource.
    fn lines(&self, r: &Resource<'_>) -> Option<Vec<Vec<u8>>> {
        let mut o = self.res.open_resource(&self.fs, r)?;
        Some(read_lines_max(&mut o.stream, STRING_LINE_MAX))
    }

    /// The string tables of the engine start.
    pub fn start_tables(&self) -> StringTables {
        let mut t = StringTables::new();
        for name in START_TABLES {
            t.request(name.as_bytes(), |id| self.lines(&Resource::StringTable(id)));
        }
        t
    }

    /// The credits list, read anew at each call: (LABEL, TEXT) records in file order.
    pub fn credits(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.lines(&Resource::Credits)
            .map(|lines| {
                parse_credits(&lines)
                    .into_iter()
                    .map(|e| (e.key, e.text))
                    .collect()
            })
            .unwrap_or_default()
    }
}
