//! The release version of this build: the one source of every version the
//! program shows or reports (`vtm --version`, the main menu's version line, NGX's engine version, the run and bench
//! headers) and of the package file names. It is the build-time environment `VTM_RELEASE_VERSION`, checked by the
//! build script (`x.y.z`, at least 0.0.1), or `0.0.1` for a build without it.

use std::ffi::CStr;

/// The release version, `x.y.z`.
pub const VERSION: &str = env!("VTM_RELEASE_VERSION_CHECKED");

/// [`VERSION`] as a C string (for NGX's engine version).
pub const VERSION_C: &CStr = match CStr::from_bytes_with_nul(
    concat!(env!("VTM_RELEASE_VERSION_CHECKED"), "\0").as_bytes(),
) {
    Ok(c) => c,
    Err(_) => panic!("the release version holds a NUL byte"),
};

/// The program version of the main menu's version line: the release version
/// and the version of the original game the engine follows, `<x.y.z> (Based on 1.1)`.
pub fn menu_version() -> String {
    format!("{VERSION} (Based on 1.1)")
}
