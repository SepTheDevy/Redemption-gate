//! The script VM host: a jlinked Temurin 21 runtime embedded through the JNI
//! invocation API.
//!
//! * [`classpath`]: the class path built from the install (and a `-user` directory), with the case-correct view of
//!   loose directories, §3;
//! * [`options`]: the bundled runtime image, the java.base patch next to it and the exact VM option strings, §4, §5,
//!   §7.3;
//! * [`seed`]: the seed native of the java.base patch that gives `Math.random` its JDK 1.1 seeding, §6, §7;
//! * [`classes`] / [`classfile`]: the natives declared by the class files actually on the class path, §8.1;
//! * [`placeholder`]: native bindings and the placeholder for natives not implemented yet, §8.2, §8.3 rule 3;
//! * [`native_call`]: the guard every bound native runs its engine side in (no unwinding, zero value on failure, no
//!   own exceptions), §8.3 rules 1-2;
//! * [`env`]: the JNI environment with the pending-exception rule, §9.
//!
//! [`ScriptVm::create`] starts the one VM of the process on the calling thread, which must then make every JNI
//! call, binds the seed native without initialising its class, and [`ScriptVm::register_natives`] registers the
//! natives before any script runs.

pub mod classes;
pub mod classfile;
pub mod classpath;
pub mod env;
pub mod native_call;
pub mod options;
pub mod placeholder;
pub mod seed;

use std::ffi::{CString, c_void};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use jni::sys;
use jni::{InitArgsBuilder, JNIVersion, JavaVM};
use vtm_platform::time::JavaClock;

pub use classes::NativeDecl;
pub use env::{Jni, JniResult, Raised, RetKind, Value};
pub use native_call::{JniZero, guarded};
pub use options::{
    MIN_MAX_HEAP_MIB, PATCH_CLASS, RuntimeImage, VmOptions, without_verbatim_prefix,
};
pub use placeholder::ClassBindings;

/// Why the script VM could not be started.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("class path: {0}")]
    ClassPath(String),
    #[error("VM options: {0}")]
    Options(String),
    #[error("runtime image: no VM library at {0}")]
    RuntimeMissing(PathBuf),
    #[error("the script VM was already created in this process")]
    AlreadyCreated,
    #[error("VM creation failed: {0}")]
    Create(String),
    #[error("the Math.random seed native could not be bound: {0}")]
    SeedUnbound(String),
}

/// What [`ScriptVm::create`] needs.
#[derive(Clone, Debug)]
pub struct VmConfig {
    pub runtime: RuntimeImage,
    /// The class path entries in search order (absolute host paths, [`classpath::resolve`]).
    pub class_path: Vec<PathBuf>,
    /// An engine-private directory for the case-correct views of loose class-path directories; with
    /// `None` loose directories are passed as they are.
    pub view_dir: Option<PathBuf>,
    /// `-Xmx` in MiB (at least [`MIN_MAX_HEAP_MIB`]).
    pub max_heap_mib: u32,
    /// Add `-Xcheck:jni`.
    pub check_jni: bool,
    /// Treat a missing patch or an unbound seed native as an error (test mode, §7.1); otherwise it is logged and the
    /// VM runs with Java 21's seeding.
    pub require_seed: bool,
}

impl VmConfig {
    /// The class path the VM gets: [`VmConfig::class_path`] with the case-correct views of §3.3 rule 6 in place of
    /// loose directories when [`VmConfig::view_dir`] is set (the views are written now).
    pub fn effective_class_path(&self) -> Result<Vec<PathBuf>, HostError> {
        match &self.view_dir {
            Some(dir) => classpath::with_case_views(&self.class_path, dir),
            None => Ok(self.class_path.clone()),
        }
    }

    /// The option strings this configuration passes to the VM, with `class_path` as the class path. The patch
    /// option is given only when the patch class is present.
    pub fn option_strings_for(&self, class_path: &[PathBuf]) -> Result<Vec<String>, HostError> {
        VmOptions {
            class_path: classpath::join(class_path)?,
            patch_dir: self
                .runtime
                .check_patch()
                .ok()
                .and(self.runtime.patch_dir.clone()),
            max_heap_mib: self.max_heap_mib,
            check_jni: self.check_jni,
        }
        .strings()
    }

    /// The option strings with [`VmConfig::class_path`] as given (no views are written).
    pub fn option_strings(&self) -> Result<Vec<String>, HostError> {
        self.option_strings_for(&self.class_path)
    }
}

/// Outcome of [`ScriptVm::register_natives`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registration {
    /// Classes whose table was registered.
    pub classes: usize,
    /// Natives registered.
    pub natives: usize,
    /// Classes that could not be found or whose table was refused (the exception was cleared; §8.2 rule 3).
    pub failed: Vec<String>,
}

static VM_CREATED: AtomicBool = AtomicBool::new(false);

/// Load a library of the runtime image by full path and keep it for the life of the process
/// ([`RuntimeImage::preload_libraries`]).
#[cfg(windows)]
fn preload(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        /// Win32 `LoadLibraryW` (kernel32): the module handle, or null with the thread's last error set.
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 path; loading the C++ runtime DLLs runs their initialisation only.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        return Err(format!(
            "{}: {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn preload(path: &std::path::Path) -> Result<(), String> {
    Err(format!(
        "{}: preloading is for Windows only",
        path.display()
    ))
}

/// The process's script VM, bound to the thread that created it.
#[derive(Debug)]
pub struct ScriptVm {
    vm: JavaVM,
    jni: Jni,
    seed_bound: bool,
    class_path: Vec<PathBuf>,
}

impl ScriptVm {
    /// Create the VM with `config` on the calling thread, then bind the seed native. The
    /// seed is read from `clock` at the first `Math.random()` call. Only one VM per process: a second call fails.
    pub fn create(config: &VmConfig, clock: JavaClock) -> Result<ScriptVm, HostError> {
        let libjvm = config.runtime.libjvm();
        if !libjvm.is_file() {
            return Err(HostError::RuntimeMissing(libjvm));
        }
        // §7.3: the VM starts silently without the patch, so its presence is checked here.
        if let Err(why) = config.runtime.check_patch() {
            if config.require_seed {
                return Err(HostError::SeedUnbound(why));
            }
            log::warn!("script vm: {why}; Math.random keeps Java 21 seeding (not reproducible)");
        }
        if VM_CREATED.load(Ordering::SeqCst) {
            return Err(HostError::AlreadyCreated);
        }
        let class_path = config.effective_class_path()?;
        let options = config.option_strings_for(&class_path)?;
        if VM_CREATED.swap(true, Ordering::SeqCst) {
            return Err(HostError::AlreadyCreated);
        }
        seed::install_clock(clock);

        let mut builder = InitArgsBuilder::new()
            .version(JNIVersion::V1_8)
            .ignore_unrecognized(false);
        for o in &options {
            builder = builder.option(o.as_str());
        }
        let args = builder
            .build()
            .map_err(|e| HostError::Options(e.to_string()))?;
        for lib in config.runtime.preload_libraries() {
            // A missing file is left to the system's own copy (an image from another vendor may not ship it).
            if lib.is_file() {
                preload(&lib).map_err(HostError::Create)?;
            }
        }
        let vm = JavaVM::with_libjvm(args, || Ok(libjvm.clone()))
            .map_err(|e| HostError::Create(e.to_string()))?;
        let env = raw_env(&vm)?;
        // SAFETY: `env` is the environment of this thread, which created the VM and stays attached.
        let jni = unsafe { Jni::from_raw(env) };
        let mut host = ScriptVm {
            vm,
            jni,
            seed_bound: false,
            class_path,
        };
        match host.bind_seed() {
            Ok(()) => host.seed_bound = true,
            Err(why) if config.require_seed => return Err(HostError::SeedUnbound(why)),
            Err(why) => {
                log::warn!("script vm: Math.random keeps Java 21 seeding (not reproducible): {why}")
            }
        }
        Ok(host)
    }

    /// Bind the seed native on the holder class, obtained without initialising it.
    fn bind_seed(&self) -> Result<(), String> {
        let jni = &self.jni;
        jni.exception_clear();
        let holder = match jni.boot_class_uninitialised(seed::HOLDER_CLASS) {
            Ok(c) if !c.is_null() => c,
            _ => {
                jni.exception_clear();
                return Err("holder class not found".to_owned());
            }
        };
        let table = [sys::JNINativeMethod {
            name: seed::SEED_METHOD.as_ptr().cast_mut(),
            signature: seed::SEED_DESCRIPTOR.as_ptr().cast_mut(),
            fnPtr: seed::host_seed_millis as *mut c_void,
        }];
        // SAFETY: `holder` is a live class reference; the table's strings are static and the function matches `()J`.
        let r = unsafe { jni.register_natives(holder, &table) };
        // SAFETY: `holder` is not used afterwards.
        unsafe { jni.delete_local_ref(holder) };
        match r {
            Ok(0) => Ok(()),
            _ => {
                jni.exception_clear();
                Err("the holder class declares no seed native (patch not applied)".to_owned())
            }
        }
    }

    /// Register every binding, each on the class that declares it. The exception state is cleared before
    /// each class lookup and each registration; a class that cannot be found, or whose table is refused, is skipped
    /// with its exception cleared.
    pub fn register_natives(&self, bindings: &[ClassBindings]) -> Registration {
        let jni = &self.jni;
        let mut out = Registration::default();
        for cb in bindings {
            jni.exception_clear();
            let class = match CString::new(cb.class.as_str()).map(|n| jni.find_class(&n)) {
                Ok(Ok(c)) if !c.is_null() => c,
                _ => {
                    jni.exception_clear();
                    out.failed.push(cb.class.clone());
                    continue;
                }
            };
            let table = cb.table();
            jni.exception_clear();
            // SAFETY: `class` is a live class reference; `table` points into `cb`, which outlives the call; every
            // function implements its method with the JNI calling convention (placeholders: see `placeholder`).
            let r = unsafe { jni.register_natives(class, &table) };
            // SAFETY: `class` is not used afterwards.
            unsafe { jni.delete_local_ref(class) };
            if r == Ok(0) {
                out.classes += 1;
                out.natives += table.len();
            } else {
                jni.exception_clear();
                out.failed.push(cb.class.clone());
            }
        }
        out
    }

    /// The JNI environment of the creating thread.
    pub fn jni(&self) -> &Jni {
        &self.jni
    }

    /// The class path the VM was given (with the case-correct views, §3.3 rule 6); the natives to bind are read from
    /// the class files on it ([`classes::class_files`], §8.2 rule 4).
    pub fn class_path(&self) -> &[PathBuf] {
        &self.class_path
    }

    /// Whether the seed native of the java.base patch is bound.
    pub fn seed_bound(&self) -> bool {
        self.seed_bound
    }

    /// The raw `JavaVM`.
    pub fn raw_vm(&self) -> *mut sys::JavaVM {
        self.vm.get_raw()
    }
}

/// The JNI environment of the calling thread (which created the VM and so is attached).
fn raw_env(vm: &JavaVM) -> Result<*mut sys::JNIEnv, HostError> {
    let raw = vm.get_raw();
    let mut env: *mut c_void = ptr::null_mut();
    // SAFETY: `raw` is the live VM just created; GetEnv only writes `env`.
    let rc = unsafe { ((**raw).v1_2.GetEnv)(raw, &mut env, sys::JNI_VERSION_1_8) };
    if rc != sys::JNI_OK || env.is_null() {
        return Err(HostError::Create(format!("GetEnv failed ({rc})")));
    }
    Ok(env.cast())
}
