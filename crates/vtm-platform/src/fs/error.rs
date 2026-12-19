//! Error numbers of the file layer (spec platform/fs §11, §11.1).

use std::io;

/// Why a file-system request failed. [`FsError::code`] gives the public Win32 error number the spec assigns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FsError {
    /// 2: the last component is missing; an enumeration matched nothing.
    #[error("file not found")]
    FileNotFound,
    /// 3: a parent is missing or not a directory; empty path; missing drive below its root.
    #[error("path not found")]
    PathNotFound,
    /// 5: a directory used as a file; a read-only target of delete, copy or create.
    #[error("access denied")]
    AccessDenied,
    /// 18: the end of an enumeration.
    #[error("no more files")]
    NoMoreFiles,
    /// 32: a copy of a file onto itself.
    #[error("sharing violation")]
    SharingViolation,
    /// 80: a copy with "fail if exists" onto an existing file.
    #[error("file exists")]
    FileExists,
    /// 123: a wildcard outside an enumeration, a literal `..` left by normalisation, some trailing-separator cases.
    #[error("invalid name")]
    InvalidName,
    /// 145: remove directory on a directory with contents.
    #[error("directory not empty")]
    DirNotEmpty,
    /// 183: create directory on an existing entry.
    #[error("already exists")]
    AlreadyExists,
    /// 267: remove directory on a file; an enumeration whose directory part names a file.
    #[error("not a directory")]
    NotADirectory,
    /// A C runtime open mode outside the six of §6.2. Implementation-defined: no stream. Number 87 (invalid
    /// parameter); the C runtime has no error number visible to the game.
    #[error("unsupported open mode")]
    BadMode,
    /// 206: a host name or path too long (host error outside §11, recommended mapping of §11.1).
    #[error("file name too long")]
    NameTooLong,
    /// 112: the host disk is full.
    #[error("disk full")]
    DiskFull,
    /// 4: the host has too many open files.
    #[error("too many open files")]
    TooManyOpenFiles,
    /// 19: the host file system is read-only.
    #[error("read-only file system")]
    ReadOnlyFs,
    /// 1117: any other host I/O error.
    #[error("host I/O error: {0:?}")]
    Io(io::ErrorKind),
}

impl FsError {
    /// The Win32 error number of this failure.
    pub fn code(self) -> u32 {
        match self {
            FsError::FileNotFound => 2,
            FsError::PathNotFound => 3,
            FsError::AccessDenied => 5,
            FsError::NoMoreFiles => 18,
            FsError::SharingViolation => 32,
            FsError::FileExists => 80,
            FsError::InvalidName => 123,
            FsError::DirNotEmpty => 145,
            FsError::AlreadyExists => 183,
            FsError::NotADirectory => 267,
            FsError::BadMode => 87,
            FsError::NameTooLong => 206,
            FsError::DiskFull => 112,
            FsError::TooManyOpenFiles => 4,
            FsError::ReadOnlyFs => 19,
            FsError::Io(_) => 1117,
        }
    }

    /// A host error met while enumerating: "not a directory" is 267 there, otherwise as [`From`].
    pub(crate) fn from_enum_io(e: io::Error) -> FsError {
        match e.kind() {
            io::ErrorKind::NotADirectory => FsError::NotADirectory,
            _ => e.into(),
        }
    }
}

/// Whether a raw host error number means "too many open files".
fn too_many_files(raw: Option<i32>) -> bool {
    // EMFILE / ENFILE on Linux and macOS; ERROR_TOO_MANY_OPEN_FILES on Windows.
    if cfg!(windows) {
        raw == Some(4)
    } else {
        matches!(raw, Some(23 | 24))
    }
}

/// Host errors outside §11, mapped as recommended by §11.1: no such entry 2 (a missing parent is decided by the
/// lookup before the host is asked), permission denied 5, entry exists 183, directory not empty 145, not a directory
/// 3, name too long 206, disk full 112, too many open files 4, read-only file system 19, anything else 1117.
impl From<io::Error> for FsError {
    fn from(e: io::Error) -> Self {
        if too_many_files(e.raw_os_error()) {
            return FsError::TooManyOpenFiles;
        }
        match e.kind() {
            io::ErrorKind::NotFound => FsError::FileNotFound,
            io::ErrorKind::PermissionDenied | io::ErrorKind::IsADirectory => FsError::AccessDenied,
            io::ErrorKind::AlreadyExists => FsError::AlreadyExists,
            io::ErrorKind::DirectoryNotEmpty => FsError::DirNotEmpty,
            io::ErrorKind::NotADirectory => FsError::PathNotFound,
            io::ErrorKind::InvalidFilename => FsError::NameTooLong,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => FsError::DiskFull,
            io::ErrorKind::ReadOnlyFilesystem => FsError::ReadOnlyFs,
            kind => FsError::Io(kind),
        }
    }
}
