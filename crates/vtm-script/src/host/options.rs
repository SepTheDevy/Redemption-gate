//! The runtime image, the java.base patch next to it and the VM option strings for Temurin 21 (spec §4.2, §4.3, §5,
//! §7.3).

use std::path::{Path, PathBuf};

use super::HostError;

/// The smallest `-Xmx` the spec allows, in MiB.
pub const MIN_MAX_HEAP_MIB: u32 = 64;

/// The patched class file inside the patch directory: its package path and class file name.
pub const PATCH_CLASS: &str = "java/lang/Math$RandomNumberGeneratorHolder.class";

/// The patch directory next to the runtime image: `<dist>/jvm-patch/java.base` for the image `<dist>/<rt>`.
pub const PATCH_DIR: [&str; 2] = ["jvm-patch", "java.base"];

/// The bundled runtime image: loaded by explicit path, never from `JAVA_HOME` or a system Java.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeImage {
    /// The image's root directory (the jlink `--output` directory).
    pub home: PathBuf,
    /// The directory holding the java.base patch of §7 ([`PATCH_CLASS`] at its package path), passed as
    /// `--patch-module=java.base=<absolute dir>`; normally [`RuntimeImage::bundled`]'s `jvm-patch/java.base` next to
    /// the image. `None`: run without the patch (`Math.random` then keeps Java 21's seeding).
    pub patch_dir: Option<PathBuf>,
}

impl RuntimeImage {
    /// The distribution layout of §7.3: the image at `home` and the patch directory `jvm-patch/java.base` next to it
    /// (in the same parent directory), made absolute.
    pub fn bundled(home: impl Into<PathBuf>) -> RuntimeImage {
        let home = home.into();
        let home = std::path::absolute(&home).unwrap_or(home);
        let home = if cfg!(windows) {
            without_verbatim_prefix(&home)
        } else {
            home
        };
        let patch = home
            .parent()
            .map(|p| p.join(PATCH_DIR[0]).join(PATCH_DIR[1]));
        RuntimeImage {
            home,
            patch_dir: patch,
        }
    }

    /// The patched class file, if a patch directory is configured.
    pub fn patch_class(&self) -> Option<PathBuf> {
        self.patch_dir.as_ref().map(|d| d.join(PATCH_CLASS))
    }

    /// Check that the patched class file is present and readable (§7.3: the VM itself starts without any message
    /// when the patch is missing). The error text says what is wrong.
    pub fn check_patch(&self) -> Result<(), String> {
        let class = self
            .patch_class()
            .ok_or_else(|| "no java.base patch directory configured".to_owned())?;
        match std::fs::read(&class) {
            Ok(bytes) if bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) => Ok(()),
            Ok(_) => Err(format!(
                "java.base patch {} is not a class file",
                class.display()
            )),
            Err(e) => Err(format!(
                "java.base patch {} cannot be read: {e}",
                class.display()
            )),
        }
    }

    /// The VM library inside the image.
    pub fn libjvm(&self) -> PathBuf {
        let (dir, file) = if cfg!(windows) {
            ("bin", "jvm.dll")
        } else if cfg!(target_os = "macos") {
            ("lib", "libjvm.dylib")
        } else {
            ("lib", "libjvm.so")
        };
        self.home.join(dir).join("server").join(file)
    }

    /// The libraries of the image to load, by full path, before the VM library. Windows only: `jvm.dll` imports the
    /// C++ runtime DLLs (`vcruntime140.dll`, `vcruntime140_1.dll`) that the image keeps in its `bin` directory, and the
    /// Windows loader looks for imports next to the executable and in the system directories, not next to `jvm.dll`
    /// (the image's own launchers live in that `bin` directory). Loaded first, they are found by module name. Empty
    /// elsewhere (the dynamic linker finds the image's libraries through their own run paths).
    pub fn preload_libraries(&self) -> Vec<PathBuf> {
        if cfg!(windows) {
            ["vcruntime140.dll", "vcruntime140_1.dll"]
                .iter()
                .map(|f| self.home.join("bin").join(f))
                .collect()
        } else {
            Vec::new()
        }
    }
}

/// `p` without a Win32 verbatim prefix: `\\?\C:\x` becomes `C:\x` and `\\?\UNC\srv\share\x` becomes
/// `\\srv\share\x`; any other path is returned unchanged.
///
/// The image must never be loaded through a verbatim path (what `std::fs::canonicalize` returns on Windows): HotSpot
/// takes `java.home` from the path `jvm.dll` was loaded from, and its boot class path setup canonicalises
/// `<java.home>\lib\modules` with `JDK_Canonicalize`, which rejects the `?` as a wildcard. VM creation then aborts
/// with `guarantee(name != nullptr) failed: jimage file name is null` (classLoader.cpp).
pub fn without_verbatim_prefix(p: &Path) -> PathBuf {
    let Some(s) = p.to_str() else {
        return p.to_path_buf();
    };
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\")
        && let [drive, b':', ..] = rest.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        return PathBuf::from(rest);
    }
    p.to_path_buf()
}

/// Everything that goes into the option list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmOptions {
    /// The `java.class.path` value.
    pub class_path: String,
    /// The `--patch-module` directory, if any.
    pub patch_dir: Option<PathBuf>,
    /// `-Xmx` in MiB; values below [`MIN_MAX_HEAP_MIB`] are raised to it.
    pub max_heap_mib: u32,
    /// Add `-Xcheck:jni` (diagnostics only).
    pub check_jni: bool,
}

fn utf8_path(p: &Path) -> Result<&str, HostError> {
    p.to_str()
        .ok_or_else(|| HostError::Options(format!("path is not valid Unicode: {}", p.display())))
}

impl VmOptions {
    /// The option strings, in this order: class path; unlock diagnostic options, then remote verification off; the
    /// interpreter only; no detailed NullPointerException messages; heap; the java.base patch; `-Xrs`;
    /// `-Xshare:off`; serial GC; no performance-data file; `jni+resolve` warnings off; optionally `-Xcheck:jni`.
    /// The security-manager property is left out (default `disallow`: no security manager, §5).
    pub fn strings(&self) -> Result<Vec<String>, HostError> {
        let mut v = vec![
            format!("-Djava.class.path={}", self.class_path),
            "-XX:+UnlockDiagnosticVMOptions".to_owned(),
            "-XX:-BytecodeVerificationRemote".to_owned(),
            "-Xint".to_owned(),
            "-XX:-ShowCodeDetailsInExceptionMessages".to_owned(),
            format!("-Xmx{}m", self.max_heap_mib.max(MIN_MAX_HEAP_MIB)),
        ];
        if let Some(dir) = &self.patch_dir {
            v.push(format!("--patch-module=java.base={}", utf8_path(dir)?));
        }
        v.extend(
            [
                "-Xrs",
                "-Xshare:off",
                "-XX:+UseSerialGC",
                "-XX:-UsePerfData",
                "-Xlog:jni+resolve=error",
            ]
            .map(str::to_owned),
        );
        if self.check_jni {
            v.push("-Xcheck:jni".to_owned());
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefix_is_dropped() {
        let plain = |s: &str| without_verbatim_prefix(Path::new(s));
        assert_eq!(
            plain(r"\\?\C:\Program Files (x86)\Steam\jre"),
            PathBuf::from(r"C:\Program Files (x86)\Steam\jre")
        );
        assert_eq!(
            plain(r"\\?\UNC\srv\share\vtm\jre"),
            PathBuf::from(r"\\srv\share\vtm\jre")
        );
        assert_eq!(plain(r"C:\Games\jre"), PathBuf::from(r"C:\Games\jre"));
        assert_eq!(
            plain(r"\\?\Volume{1234}\jre"),
            PathBuf::from(r"\\?\Volume{1234}\jre")
        );
        assert_eq!(plain("/opt/vtm/jre"), PathBuf::from("/opt/vtm/jre"));
    }

    #[cfg(windows)]
    #[test]
    fn bundled_image_has_no_verbatim_prefix() {
        let image = RuntimeImage::bundled(r"\\?\C:\Games\VTM\jre");
        assert_eq!(image.home, PathBuf::from(r"C:\Games\VTM\jre"));
        assert_eq!(
            image.libjvm(),
            PathBuf::from(r"C:\Games\VTM\jre\bin\server\jvm.dll")
        );
        assert_eq!(
            image.patch_dir,
            Some(PathBuf::from(r"C:\Games\VTM\jvm-patch\java.base"))
        );
    }
}
