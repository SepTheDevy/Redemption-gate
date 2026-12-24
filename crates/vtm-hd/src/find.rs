//! Finds Real-ESRGAN: beside the game's archives, in the folder its release unpacks to there, or on `PATH`.

use std::path::{Path, PathBuf};

use crate::DEFAULT_UPSCALER;

/// The program at its place and its models folder, when that is beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub program: PathBuf,
    pub models_dir: Option<PathBuf>,
}

/// The upscaler for a game folder, looking in the folder, its `realesrgan…` subfolders, then `path` (`PATH`).
pub fn upscaler(game: &Path, path: Option<&std::ffi::OsStr>) -> Option<Found> {
    let mut dirs = vec![game.to_path_buf()];
    let mut unpacked: Vec<PathBuf> = std::fs::read_dir(game)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("realesrgan")
        })
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    unpacked.sort();
    dirs.extend(unpacked);
    let local = dirs.len();
    dirs.extend(path.into_iter().flat_map(std::env::split_paths));
    let name = format!("{DEFAULT_UPSCALER}{}", std::env::consts::EXE_SUFFIX);
    let (i, program) = dirs
        .iter()
        .map(|d| d.join(&name))
        .enumerate()
        .find(|(_, p)| p.is_file())?;
    if i < local {
        make_executable(&program);
    }
    // A program on PATH may be a link to where its models are.
    let program = program.canonicalize().unwrap_or(program);
    let models_dir = program
        .parent()
        .map(|d| d.join("models"))
        .filter(|d| d.is_dir());
    Some(Found {
        program,
        models_dir,
    })
}

/// The Mac and Linux releases are ZIP files without the execute permission. A failure shows when the program runs.
#[cfg(unix)]
fn make_executable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(m) = std::fs::metadata(p)
        && m.permissions().mode() & 0o111 == 0
    {
        let mode = m.permissions().mode() | 0o755;
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(not(unix))]
fn make_executable(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_beside_the_game_then_on_path() {
        let root = std::env::temp_dir().join(format!("vtm-hd-find-{}", std::process::id()));
        let name = format!("{DEFAULT_UPSCALER}{}", std::env::consts::EXE_SUFFIX);
        let (game, bin) = (root.join("game"), root.join("bin"));
        let unpacked = game.join("realesrgan-ncnn-vulkan-20220424-macos");
        std::fs::create_dir_all(unpacked.join("models")).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        assert_eq!(upscaler(&game, None), None);

        std::fs::write(bin.join(&name), "").unwrap();
        let f = upscaler(&game, Some(bin.as_os_str())).unwrap();
        assert_eq!(f.program, bin.join(&name).canonicalize().unwrap());
        assert_eq!(f.models_dir, None);

        std::fs::write(unpacked.join(&name), "").unwrap();
        let f = upscaler(&game, Some(bin.as_os_str())).unwrap();
        let unpacked = unpacked.canonicalize().unwrap();
        assert_eq!(f.program, unpacked.join(&name));
        assert_eq!(f.models_dir, Some(unpacked.join("models")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&f.program).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
