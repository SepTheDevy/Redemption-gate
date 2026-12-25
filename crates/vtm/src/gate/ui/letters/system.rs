//! Finds the font for running text among the fonts of this computer. It is
//! read where it lies and never copied: the game shipped pictures of the same
//! typeface, but the font itself belongs to the operating system.
use super::ttf;
use std::path::{Path, PathBuf};

/// Bold faces with the same open, upright look, the nearest first. Several
/// spellings name the same font on different systems. Candara and Corbel would
/// be near, but their digits hang below the line and make numbers restless.
const FACES: [&[&str]; 14] = [
    &[
        "trebucbd.ttf",
        "trebuchet ms bold.ttf",
        "trebuchet_ms_bold.ttf",
    ],
    &["firasans-bold.ttf"],
    &["calibrib.ttf", "calibri bold.ttf", "carlito-bold.ttf"],
    &["segoeuib.ttf"],
    &["opensans-bold.ttf"],
    &["notosans-bold.ttf"],
    &["lato-bold.ttf"],
    &["ubuntu-b.ttf", "ubuntu-bold.ttf"],
    &["tahomabd.ttf", "tahoma bold.ttf"],
    &["verdanab.ttf", "verdana bold.ttf"],
    &["dejavusans-bold.ttf"],
    &["liberationsans-bold.ttf"],
    &["arialbd.ttf", "arial bold.ttf"],
    &["freesansbold.ttf"],
];
/// Limits of the search, so that a strange folder cannot hold up the start.
const DEPTH: usize = 5;
const ENTRIES: usize = 6000;
/// No Latin text font comes near this size.
const LARGEST: u64 = 16 << 20;

pub(super) fn folders() -> Vec<PathBuf> {
    let from = |name: &str, rest: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(|v| Path::new(&v).join(rest))
    };
    let mut out = vec![];
    if cfg!(windows) {
        out.extend(from("SystemRoot", "Fonts").or_else(|| from("WINDIR", "Fonts")));
        out.extend(from("LOCALAPPDATA", r"Microsoft\Windows\Fonts"));
    } else if cfg!(target_os = "macos") {
        out.push("/System/Library/Fonts/Supplemental".into());
        out.push("/Library/Fonts".into());
        out.extend(from("HOME", "Library/Fonts"));
    } else {
        out.extend(from("XDG_DATA_HOME", "fonts"));
        out.extend(from("HOME", ".local/share/fonts"));
        out.extend(from("HOME", ".fonts"));
        out.push("/usr/share/fonts".into());
        out.push("/usr/local/share/fonts".into());
        out.push("/run/current-system/sw/share/X11/fonts".into());
    }
    out
}

/// Rank of a file name in the list, best first.
fn rank(path: &Path) -> Option<usize> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    FACES.iter().position(|all| all.contains(&name.as_str()))
}

/// All known fonts below these folders, the best first.
pub(super) fn known(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut open: Vec<_> = folders.iter().map(|f| (f.clone(), 0)).collect();
    let mut left = ENTRIES;
    while let Some((folder, depth)) = open.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for e in entries.flatten() {
            if left == 0 {
                break;
            }
            left -= 1;
            let path = e.path();
            if let Some(r) = rank(&path) {
                found.push((r, path));
            } else if depth < DEPTH && e.file_type().is_ok_and(|t| t.is_dir()) {
                open.push((path, depth + 1));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

pub(super) struct Found {
    pub face: ttf::Face,
    /// It is the typeface of the pictures in the game.
    pub same: bool,
    /// The same typeface in its plain weight, if it lies beside the bold one.
    pub plain: Option<ttf::Face>,
}

/// Names the plain weight can have next to a bold file.
fn plain_names(bold: &str) -> Vec<String> {
    let mut names = vec![];
    for (heavy, light) in [("-Bold", "-Regular"), ("-bold", "-regular"), ("-B.", "-R.")] {
        names.push(bold.replace(heavy, light));
    }
    for heavy in [
        "-Bold", "-bold", " Bold", " bold", "_Bold", "_bold", "Bold", "bold",
    ] {
        names.push(bold.replace(heavy, ""));
    }
    for heavy in ["bd.", "b.", "BD.", "B."] {
        names.push(bold.replace(heavy, "."));
    }
    names.retain(|n| n != bold);
    names
}

fn plain(bold: &Path) -> Option<ttf::Face> {
    let name = bold.file_name()?.to_str()?;
    let mut paths = plain_names(name)
        .into_iter()
        .map(|n| bold.with_file_name(n));
    paths.find_map(|p| usable(&p))
}

fn read(path: &Path) -> Option<Found> {
    Some(Found {
        face: usable(path)?,
        same: rank(path) == Some(0),
        plain: plain(path),
    })
}

fn usable(path: &Path) -> Option<ttf::Face> {
    if std::fs::metadata(path).ok()?.len() > LARGEST {
        return None;
    }
    let face = ttf::Face::parse(std::fs::read(path).ok()?).ok()?;
    // A font without plain letters would show boxes.
    let whole = (' '..='~').all(|c| face.glyph(c).is_some());
    whole.then_some(face)
}

/// The best usable font below these folders.
fn best(folders: &[PathBuf]) -> Option<Found> {
    // The usual place first, without looking through a whole folder.
    let usual = FACES[0].iter();
    let usual = usual.flat_map(|name| folders.iter().map(move |f| f.join(name)));
    let usual = usual.filter(|p| p.is_file()).find_map(|p| read(&p));
    usual.or_else(|| known(folders).iter().find_map(|p| read(p)))
}

/// The bold text face of this computer. None if it has none of the known.
pub(super) fn body() -> Option<Found> {
    best(&folders())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_font_wins_and_broken_files_are_passed_over() {
        let dir = std::env::temp_dir().join(format!("letters-{}", std::process::id()));
        let deep = dir.join("truetype").join("some");
        std::fs::create_dir_all(&deep).expect("folder");
        let font = super::super::testfont::font();
        std::fs::write(deep.join("DejaVuSans-Bold.ttf"), &font).expect("file");
        std::fs::write(dir.join("other.ttf"), &font).expect("file");
        let folders = [dir.clone()];
        let names = |v: Vec<PathBuf>| -> Vec<String> {
            let name = |p: &PathBuf| p.file_name()?.to_str().map(str::to_owned);
            v.iter().filter_map(name).collect()
        };
        assert_eq!(names(known(&folders)), ["DejaVuSans-Bold.ttf"]);
        assert!(best(&folders).is_some());
        std::fs::write(dir.join("Trebuchet MS Bold.ttf"), &font[..60]).expect("file");
        assert_eq!(
            names(known(&folders)),
            ["Trebuchet MS Bold.ttf", "DejaVuSans-Bold.ttf"]
        );
        assert!(best(&folders).is_some(), "the broken one is passed over");
        std::fs::remove_file(deep.join("DejaVuSans-Bold.ttf")).expect("own file");
        assert!(best(&folders).is_none());
        assert!(best(&[dir.join("nowhere")]).is_none());
        std::fs::remove_dir_all(&dir).expect("own folder");
    }
}
