//! Runtime libraries and per-user settings.
//!
//! - the native media libraries (OpenAL Soft, FFmpeg): `$VTM_MEDIA_LIBS`, else `<exe dir>/lib` (Linux and Windows
//!   packages), else `Contents/Frameworks` when the executable is in a macOS bundle's `Contents/MacOS`, else
//!   (non-release builds only) the developer cache `~/.cache/vtm/deps/media/lib`, else the system's library search by
//!   name;
//! - the script runtime image (jvm_host §4.3): `$VTM_JRE21`, else `<exe dir>/jre`, else a bundle's
//!   `Contents/runtime/Contents/Home`, else (non-release builds only) `~/.cache/vtm/deps/jre21`; its java.base patch:
//!   `$VTM_JRE21_PATCH`, else `jvm-patch/java.base` next to the image, else a `jre21-patch` directory beside it
//!   (the older developer layout);
//! - the per-user settings of `vtm play`: `$XDG_CONFIG_HOME/vtm`, else `~/.config/vtm` (`%APPDATA%\vtm` on Windows,
//!   `~/Library/Application Support/vtm` on macOS).
//!
//! The environment variables stay overrides in every build; the developer cache is never looked at by a release
//! build. Every lookup is a pure function of its inputs ([`Lookup`]) so that the order can be tested.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use vtm_script::host::RuntimeImage;

/// Override of the media library directory.
pub const MEDIA_LIBS_ENV: &str = "VTM_MEDIA_LIBS";
/// Override of the runtime image directory.
pub const JRE_ENV: &str = "VTM_JRE21";
/// Override of the java.base patch directory.
pub const JRE_PATCH_ENV: &str = "VTM_JRE21_PATCH";
/// The bundled media libraries, relative to the executable's directory.
pub const LIB_DIR: &str = "lib";
/// The bundled runtime image, relative to the executable's directory.
pub const JRE_DIR: &str = "jre";
/// The bundled media libraries of a macOS application bundle, relative to its `Contents` directory.
pub const BUNDLE_LIB_DIR: &str = "Frameworks";
/// The bundled runtime image of a macOS application bundle (a nested runtime bundle), relative to `Contents`.
pub const BUNDLE_JRE_DIR: &str = "runtime/Contents/Home";
/// The developer cache below the home directory (non-release builds only).
pub const DEV_DEPS: &str = ".cache/vtm/deps";

/// The inputs of a lookup: environment values, the executable's directory, the home directory and whether the
/// developer cache may be used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lookup {
    pub media_libs_env: Option<OsString>,
    pub jre_env: Option<OsString>,
    pub jre_patch_env: Option<OsString>,
    pub exe_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub dev_fallback: bool,
}

/// A non-empty environment value.
fn env(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// The directory of the running executable: symbolic links resolved; on Windows as the system reports it (no `\\?\`
/// prefix, which `canonicalize` would add: the runtime image below it must not be loaded through a verbatim path, see
/// [`vtm_script::host::without_verbatim_prefix`]).
pub fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = if cfg!(windows) {
        exe
    } else {
        exe.canonicalize().unwrap_or(exe)
    };
    exe.parent().map(Path::to_path_buf)
}

/// The home directory (`$HOME`; `%USERPROFILE%` on Windows).
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env(var).map(PathBuf::from)
}

impl Lookup {
    /// The lookup of this process.
    pub fn current() -> Lookup {
        Lookup {
            media_libs_env: env(MEDIA_LIBS_ENV),
            jre_env: env(JRE_ENV),
            jre_patch_env: env(JRE_PATCH_ENV),
            exe_dir: exe_dir(),
            home: home_dir(),
            dev_fallback: cfg!(debug_assertions),
        }
    }

    /// A path in the developer cache; never in a release build, whatever `dev_fallback` says.
    fn dev(&self, rel: &str) -> Option<PathBuf> {
        if !self.dev_fallback || !cfg!(debug_assertions) {
            return None;
        }
        self.home.as_ref().map(|h| h.join(DEV_DEPS).join(rel))
    }

    /// The `Contents` directory of the macOS application bundle the executable is in (`<app>/Contents/MacOS/vtm`),
    /// or `None` outside a bundle.
    fn bundle_contents(&self) -> Option<PathBuf> {
        let exe = self.exe_dir.as_deref()?;
        let contents = exe.parent()?;
        (exe.file_name()? == "MacOS" && contents.file_name()? == "Contents")
            .then(|| contents.to_path_buf())
    }

    /// The media library directory: `None` means "by name from the system's library path".
    pub fn media_libs(&self) -> Option<PathBuf> {
        if let Some(v) = &self.media_libs_env {
            return Some(PathBuf::from(v));
        }
        let bundled = self.exe_dir.as_ref().map(|d| d.join(LIB_DIR));
        if let Some(d) = bundled.filter(|d| d.is_dir()) {
            return Some(d);
        }
        let app = self.bundle_contents().map(|c| c.join(BUNDLE_LIB_DIR));
        if let Some(d) = app.filter(|d| d.is_dir()) {
            return Some(d);
        }
        self.dev("media/lib").filter(|d| d.is_dir())
    }

    /// The runtime image directory to use, whether or not it holds a VM library; `None` when there is no candidate
    /// at all.
    pub fn jre_home(&self) -> Option<PathBuf> {
        if let Some(v) = &self.jre_env {
            return Some(PathBuf::from(v));
        }
        let bundled = self.exe_dir.as_ref().map(|d| d.join(JRE_DIR));
        if let Some(d) = &bundled
            && RuntimeImage::bundled(d).libjvm().is_file()
        {
            return bundled;
        }
        let app = self.bundle_contents().map(|c| c.join(BUNDLE_JRE_DIR));
        if let Some(d) = &app
            && RuntimeImage::bundled(d).libjvm().is_file()
        {
            return app;
        }
        self.dev("jre21")
            .filter(|d| RuntimeImage::bundled(d).libjvm().is_file())
            .or(bundled)
    }

    /// The runtime image with its patch directory (jvm_host §4.3, §7.3), or `None` when no candidate holds a VM
    /// library.
    pub fn runtime_image(&self) -> Option<RuntimeImage> {
        let mut image = RuntimeImage::bundled(self.jre_home()?);
        if let Some(p) = &self.jre_patch_env {
            image.patch_dir = Some(PathBuf::from(p));
        } else if image.check_patch().is_err() {
            let legacy = image.home.with_file_name("jre21-patch");
            if legacy.join(vtm_script::host::PATCH_CLASS).is_file() {
                image.patch_dir = Some(legacy);
            }
        }
        image.libjvm().is_file().then_some(image)
    }

    /// Where `vtm play` looked for the runtime, for an error message.
    pub fn jre_searched(&self) -> String {
        match (&self.jre_env, &self.exe_dir) {
            (Some(v), _) => format!("{} (from ${JRE_ENV})", Path::new(v).display()),
            (None, Some(d)) => match self.bundle_contents() {
                Some(c) => format!(
                    "{} and {}",
                    d.join(JRE_DIR).display(),
                    c.join(BUNDLE_JRE_DIR).display()
                ),
                None => d.join(JRE_DIR).display().to_string(),
            },
            (None, None) => format!("<executable directory>/{JRE_DIR}"),
        }
    }

    /// Where `vtm play` looked for the media libraries, for an error message.
    pub fn media_searched(&self) -> String {
        match self.media_libs() {
            Some(d) if self.media_libs_env.is_some() => {
                format!("{} (from ${MEDIA_LIBS_ENV})", d.display())
            }
            Some(d) => d.display().to_string(),
            None => match &self.exe_dir {
                Some(d) => match self.bundle_contents() {
                    Some(c) => format!(
                        "{}, {} and the system library path",
                        d.join(LIB_DIR).display(),
                        c.join(BUNDLE_LIB_DIR).display()
                    ),
                    None => format!("{} and the system library path", d.join(LIB_DIR).display()),
                },
                None => "the system library path".to_string(),
            },
        }
    }
}

/// The media library directory of this process (see the module documentation).
pub fn media_libs() -> Option<PathBuf> {
    Lookup::current().media_libs()
}

/// The script runtime of this process (see the module documentation).
pub fn runtime_image() -> Option<RuntimeImage> {
    Lookup::current().runtime_image()
}

/// The directory of the per-user settings of `vtm play`, or `None` when no home or configuration directory is known.
pub fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return env("APPDATA").map(|d| PathBuf::from(d).join("vtm"));
    }
    if cfg!(target_os = "macos") {
        return home_dir().map(|h| h.join("Library/Application Support/vtm"));
    }
    if let Some(x) = env("XDG_CONFIG_HOME").map(PathBuf::from)
        && x.is_absolute()
    {
        return Some(x.join("vtm"));
    }
    home_dir().map(|h| h.join(".config/vtm"))
}
