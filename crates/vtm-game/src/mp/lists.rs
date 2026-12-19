//! The lists of the create screens: the model list, the clan
//! list and the chronicle list of the create-game screen.

use vtm_formats::archive::{Request, ResStream, Resource};
use vtm_formats::chronicle::Chronicle;
use vtm_formats::save::model_lines;
use vtm_formats::text::read_lines_max;
use vtm_platform::fs::CMode;
use vtm_platform::fs::roots::AssetKind;

use crate::world::Install;

/// One row of the model list: the template and the row text (the string-table text of the line's ID).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRow {
    pub template: Vec<u8>,
    pub text: Vec<u8>,
}

/// One row of the clan list: the clan's (stored, lower-case) name and its display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClanRow {
    pub clan: Vec<u8>,
    pub text: Vec<u8>,
}

/// One row of the chronicle list: the chronicle's name without extension and its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChronicleRow {
    pub name: Vec<u8>,
    pub text: Vec<u8>,
}

/// The fixed name of the model list.
pub const MODEL_LIST: &[u8] = b"mpcharacters.txt";
/// The chronicle flag "multiplayer" (`CHRON_FLAG_MULTIPLAYER`, `mp files` §4).
pub const CHRON_FLAG_MULTIPLAYER: u32 = 0x2;
/// A clan flag: "not selectable in multiplayer".
pub const CLAN_NOT_IN_MULTIPLAYER: u32 = 0x1;
/// Chronicle lines are read 510 bytes at a time.
const CHRONICLE_LINE_MAX: usize = 510;

fn read_all(s: &mut ResStream) -> Vec<u8> {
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

/// The bytes of a model-list file: kind `Misc`, text mode.
fn misc_text(install: &Install, name: &[u8]) -> Option<Vec<u8>> {
    let req = Request {
        kind: Some(AssetKind::RulesData),
        name: name.to_vec(),
        mode: CMode {
            write: false,
            text: true,
        },
    };
    let mut o = install.res.open(&install.fs, &req)?;
    Some(read_all(&mut o.stream))
}

/// The model list: the rows of `mpcharacters.txt`, then of every `misc\*.npm` in listing order
/// (read only when `mpcharacters.txt` opened), each kept when its template exists; duplicates kept. `text` gives the
/// string-table text of a row's ID.
pub fn model_list(install: &Install, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Vec<ModelRow> {
    let Some(main) = misc_text(install, MODEL_LIST) else {
        return Vec::new();
    };
    let mut files = vec![main];
    for n in install.res.list(&install.fs, b"misc", b"npm") {
        if let Some(b) = misc_text(install, &n) {
            files.push(b);
        }
    }
    files
        .iter()
        .flat_map(|b| model_lines(b))
        .filter(|l| install.tables.templates.get(&l.template).is_some())
        .map(|l| ModelRow {
            text: text(&String::from_utf8_lossy(&l.string_id)),
            template: l.template,
        })
        .collect()
}

/// The clan list of the create screen: one row per clan of `game.ncd` whose flags lack `0x1`, in the reverse
/// of the file order, the row text the clan's display name (the string-table text whose key is the clan's name).
pub fn clan_list(install: &Install, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Vec<ClanRow> {
    install
        .tables
        .clans
        .clans
        .iter()
        .rev()
        .filter(|c| c.flags & CLAN_NOT_IN_MULTIPLAYER == 0)
        .map(|c| ClanRow {
            clan: c.name.clone(),
            text: super::character::clan_display(&c.name, text),
        })
        .collect()
}

/// The chronicle list of the create-game screen: the listing
/// "`chronicles`, extension `nsc`" in listing order, each read as a chronicle file (no script started) and kept when
/// it reads and its flag word has `CHRON_FLAG_MULTIPLAYER`. Row text: the title (`chronicle` §6, the string-table
/// text of the name without extension, `chronicles.nls`); row value: the name without extension.
pub fn chronicle_list(
    install: &Install,
    text: &mut dyn FnMut(&str) -> Vec<u8>,
) -> Vec<ChronicleRow> {
    install
        .res
        .list(&install.fs, b"chronicles", b"nsc")
        .into_iter()
        .filter_map(|name| {
            let mut o = install
                .res
                .open_resource(&install.fs, &Resource::Chronicle(&name))?;
            let lines = read_lines_max(&mut o.stream, CHRONICLE_LINE_MAX);
            let c = Chronicle::parse(&lines).ok()?;
            if c.flag_word() & CHRON_FLAG_MULTIPLAYER == 0 {
                return None;
            }
            let key = Chronicle::title_key(&name);
            Some(ChronicleRow {
                text: text(&String::from_utf8_lossy(&key)),
                name: key,
            })
        })
        .collect()
}
