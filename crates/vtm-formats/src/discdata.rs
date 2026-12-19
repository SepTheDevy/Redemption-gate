//! Disc check data and the copy-protection outcomes: a documented no-op.
//!
//! * No disc check: the game reaches the main menu without a game CD or CD-ROM drive. The engine never
//!   reads `texture.dat`, never looks for the CD marker file and never asks a drive for its track table.
//! * No CD-key prompt: the main menu never shows the CD-key input box. The engine has no online library; it opens
//!   [`KVER_PUB`] for reading once, at the first opening of the main menu, without using its content, so that its
//!   `files` stream matches the goldens (SHOULD, §4 and §5.1). A missing file changes nothing.
//! * The registry-driven CD root (cfg §7.2, fs §10.2) is a data root, not a check ([`crate::config::RegistryValues`]).

use vtm_platform::fs::GameFs;

/// The verifier key file of the CD-key check, in the install root.
pub const KVER_PUB: &[u8] = b"kver.pub";

/// The outcome of the start-up disc check: always passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscCheck {
    Passed,
}

/// The outcome of the CD-key check at the main menu: nothing is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdKeyCheck {
    NothingShown,
}

/// The start-up disc check: passes without touching any file or drive.
pub fn disc_check() -> DiscCheck {
    DiscCheck::Passed
}

/// The CD-key check when the main menu opens. On the first opening (`first_menu_open`) it opens `kver.pub` for
/// reading and closes it again without reading; the result never depends on the file.
pub fn cd_key_check(fs: &GameFs, first_menu_open: bool) -> CdKeyCheck {
    if first_menu_open {
        drop(fs.open_read(KVER_PUB));
    }
    CdKeyCheck::NothingShown
}
