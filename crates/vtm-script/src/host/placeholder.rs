//! Native bindings and the placeholder for natives the engine does not implement yet.
//!
//! A placeholder receives the JNI environment and the class or object, ignores the descriptor's
//! arguments and returns the zero value of the descriptor's return kind (`false`, `0`, `0.0`, `null`, nothing): no
//! Java exception, no change of engine state. With the JNI calling convention of every supported target the caller
//! removes the arguments, so a function per return kind serves every descriptor. A placeholder makes no JNI call, so
//! it leaves the exception state as it found it.
//!
//! Each bound native gets its own placeholder function (a pool of [`SLOTS`] per return kind), so that the first call
//! of each (class, name, descriptor) can be logged and calls can be counted for the test-mode report; beyond the pool
//! a shared function per return kind is bound, whose calls are still counted and logged per kind.

use std::ffi::{CString, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use jni::sys::{self, jboolean, jbyte, jchar, jdouble, jfloat, jint, jlong, jobject, jshort};

use super::classes::NativeDecl;
use super::env::RetKind;
use super::native_call::JniZero;

/// Placeholder functions per return kind that identify their native.
pub const SLOTS: usize = 512;

static CALLS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

/// One identified placeholder: the native it stands for and whether it was called.
struct Slot {
    label: String,
    called: bool,
}

/// Per return kind: the identified placeholders handed out so far, in slot order.
static SLOT_TABLE: Mutex<[Vec<Slot>; 10]> = Mutex::new([const { Vec::new() }; 10]);

/// Slot number of the shared, unidentified placeholder of a return kind.
const SHARED: usize = usize::MAX;

static SHARED_CALLED: [std::sync::atomic::AtomicBool; 10] =
    [const { std::sync::atomic::AtomicBool::new(false) }; 10];

/// Count a placeholder call and log the first call of each native. Never panics.
fn note(kind: RetKind, slot: usize) {
    CALLS[kind.index()].fetch_add(1, Ordering::Relaxed);
    if slot == SHARED {
        if !SHARED_CALLED[kind.index()].swap(true, Ordering::Relaxed) {
            log::warn!("placeholder native called (return kind {kind:?}; not identified)");
        }
        return;
    }
    if let Ok(mut table) = SLOT_TABLE.lock()
        && let Some(s) = table[kind.index()].get_mut(slot)
        && !s.called
    {
        s.called = true;
        log::warn!("placeholder native called: {}", s.label);
    }
}

/// Calls made to placeholders returning `kind` since the process started.
pub fn placeholder_calls(kind: RetKind) -> u64 {
    CALLS[kind.index()].load(Ordering::Relaxed)
}

/// Calls made to all placeholders since the process started (for the test-mode report of §8.3 rule 3).
pub fn placeholder_calls_total() -> u64 {
    RetKind::ALL.iter().map(|&k| placeholder_calls(k)).sum()
}

/// The natives whose placeholder has been called, as `class.name descriptor`.
pub fn called_placeholders() -> Vec<String> {
    SLOT_TABLE.lock().map_or_else(
        |_| Vec::new(),
        |t| {
            t.iter()
                .flatten()
                .filter(|s| s.called)
                .map(|s| s.label.clone())
                .collect()
        },
    )
}

extern "system" fn slot<R: JniZero, const N: usize>(
    _env: *mut sys::JNIEnv,
    _receiver: jobject,
) -> R {
    note(R::KIND, N);
    R::ZERO
}

extern "system" fn shared<R: JniZero>(_env: *mut sys::JNIEnv, _receiver: jobject) -> R {
    note(R::KIND, SHARED);
    R::ZERO
}

type SlotFn<R> = extern "system" fn(*mut sys::JNIEnv, jobject) -> R;

macro_rules! slots8 {
    ($r:ty, $a:literal, $b:literal) => {
        [
            slot::<$r, { $a * 64 + $b * 8 }>,
            slot::<$r, { $a * 64 + $b * 8 + 1 }>,
            slot::<$r, { $a * 64 + $b * 8 + 2 }>,
            slot::<$r, { $a * 64 + $b * 8 + 3 }>,
            slot::<$r, { $a * 64 + $b * 8 + 4 }>,
            slot::<$r, { $a * 64 + $b * 8 + 5 }>,
            slot::<$r, { $a * 64 + $b * 8 + 6 }>,
            slot::<$r, { $a * 64 + $b * 8 + 7 }>,
        ]
    };
}

macro_rules! slots64 {
    ($r:ty, $a:literal) => {
        [
            slots8!($r, $a, 0),
            slots8!($r, $a, 1),
            slots8!($r, $a, 2),
            slots8!($r, $a, 3),
            slots8!($r, $a, 4),
            slots8!($r, $a, 5),
            slots8!($r, $a, 6),
            slots8!($r, $a, 7),
        ]
    };
}

/// The function of placeholder slot `n` of return type `R`, or the shared one past the pool.
fn slot_fn<R: JniZero>(n: usize) -> *mut c_void {
    if n >= SLOTS {
        return shared::<R> as SlotFn<R> as *mut c_void;
    }
    let table: [[[SlotFn<R>; 8]; 8]; 8] = [
        slots64!(R, 0),
        slots64!(R, 1),
        slots64!(R, 2),
        slots64!(R, 3),
        slots64!(R, 4),
        slots64!(R, 5),
        slots64!(R, 6),
        slots64!(R, 7),
    ];
    table[n / 64][(n / 8) % 8][n % 8] as *mut c_void
}

fn kind_slot_fn(kind: RetKind, n: usize) -> *mut c_void {
    match kind {
        RetKind::Void => slot_fn::<()>(n),
        RetKind::Boolean => slot_fn::<jboolean>(n),
        RetKind::Byte => slot_fn::<jbyte>(n),
        RetKind::Char => slot_fn::<jchar>(n),
        RetKind::Short => slot_fn::<jshort>(n),
        RetKind::Int => slot_fn::<jint>(n),
        RetKind::Long => slot_fn::<jlong>(n),
        RetKind::Float => slot_fn::<jfloat>(n),
        RetKind::Double => slot_fn::<jdouble>(n),
        RetKind::Object => slot_fn::<jobject>(n),
    }
}

/// The shared (unidentified) placeholder for a return kind, as a `RegisterNatives` function pointer.
pub fn placeholder_for(kind: RetKind) -> *mut c_void {
    kind_slot_fn(kind, SHARED)
}

/// A placeholder of its own for one native: the first call is logged with the native's class, name and descriptor.
pub fn placeholder_for_decl(decl: &NativeDecl) -> Option<*mut c_void> {
    let kind = RetKind::of_descriptor(&decl.descriptor)?;
    let n = match SLOT_TABLE.lock() {
        Ok(mut table) => {
            let slots = &mut table[kind.index()];
            if slots.len() < SLOTS {
                slots.push(Slot {
                    label: format!("{}.{} {}", decl.class, decl.method, decl.descriptor),
                    called: false,
                });
                slots.len() - 1
            } else {
                SHARED
            }
        }
        Err(_) => SHARED,
    };
    Some(kind_slot_fn(kind, n))
}

/// One native method with the function that implements it.
#[derive(Clone, Debug)]
pub struct Binding {
    pub decl: NativeDecl,
    /// A function with the JNI calling convention matching `decl` (environment, class or object, arguments).
    pub function: *mut c_void,
}

/// The bindings of one class, ready for `RegisterNatives`.
#[derive(Debug)]
pub struct ClassBindings {
    /// Internal binary name.
    pub class: String,
    pub bindings: Vec<Binding>,
    names: Vec<(CString, CString)>,
}

impl ClassBindings {
    /// The `RegisterNatives` table. The pointers stay valid while `self` lives.
    pub fn table(&self) -> Vec<sys::JNINativeMethod> {
        self.names
            .iter()
            .zip(&self.bindings)
            .map(|((name, sig), b)| sys::JNINativeMethod {
                name: name.as_ptr().cast_mut(),
                signature: sig.as_ptr().cast_mut(),
                fnPtr: b.function,
            })
            .collect()
    }
}

/// Group bindings by class (keeping their order). `implement` gives the function for a declaration, or `None` when
/// the engine does not implement it: that native stays unbound (§8.2 rule 4; equally conformant to a placeholder,
/// §8.3 rule 3). Declarations with an interior NUL in a name are dropped. Every function bound here must follow §8.3
/// (engine functions run their engine side through [`super::native_call::guarded`]).
pub fn bind(
    decls: &[NativeDecl],
    mut implement: impl FnMut(&NativeDecl) -> Option<*mut c_void>,
) -> Vec<ClassBindings> {
    let mut out: Vec<ClassBindings> = Vec::new();
    for d in decls {
        let (Ok(name), Ok(sig)) = (
            CString::new(d.method.as_str()),
            CString::new(d.descriptor.as_str()),
        ) else {
            continue;
        };
        let Some(function) = implement(d) else {
            continue;
        };
        if out.last().is_none_or(|c| c.class != d.class) {
            out.push(ClassBindings {
                class: d.class.clone(),
                bindings: Vec::new(),
                names: Vec::new(),
            });
        }
        if let Some(c) = out.last_mut() {
            c.bindings.push(Binding {
                decl: d.clone(),
                function,
            });
            c.names.push((name, sig));
        }
    }
    out
}

/// A placeholder for every declaration (the M1 table, §14).
pub fn placeholder_bindings(decls: &[NativeDecl]) -> Vec<ClassBindings> {
    bind(decls, placeholder_for_decl)
}
