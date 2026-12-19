//! Recording placeholders: a placeholder (jvm_host §8.3 rule 3: zero result, no Java exception, no engine state) that
//! also notes each call with its native and its receiver, for the test-mode report and for comparing the natives
//! calls of script callbacks before the natives themselves exist (contract §7.6).
//!
//! The receiver is reported as the neutral dump names it (contract §2.2): a script object for an instance native
//! declared by `Codex` itself (its `guid`, the instance id), a thing wrapper's guid for the instance natives of the
//! other classes, nothing for static natives. The host's own natives ([`super::natives`]) note their calls here too,
//! with arguments and result.
//!
//! Recording is off until [`start`] is called; it is per thread (the engine's main thread makes every JNI call,
//! jvm_host §12).

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;

use jni::sys::{
    self, jboolean, jbyte, jchar, jdouble, jfieldID, jfloat, jint, jlong, jobject, jshort,
};

use crate::host::classes::NativeDecl;
use crate::host::{Jni, JniZero, RetKind};

/// The receiver of a recorded native call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Receiver {
    /// A static native.
    Static,
    /// An instance native declared by `Codex`, called on a script object: its instance id.
    Script(i32),
    /// An instance native of another class: the receiver's `guid` (a thing guid for thing wrappers).
    Object(i32),
}

/// One recorded native call.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// `Class.method`.
    pub native: String,
    pub receiver: Receiver,
    /// Arguments and result, for the host's own natives (`-` for placeholders, whose arguments are not read).
    pub detail: String,
}

thread_local! {
    static SINK: RefCell<Option<Vec<Call>>> = const { RefCell::new(None) };
    static GUID_FIELD: RefCell<Option<usize>> = const { RefCell::new(None) };
}

/// Start recording on this thread (clears what was recorded).
pub fn start() {
    SINK.with(|s| *s.borrow_mut() = Some(Vec::new()));
}

/// The calls recorded since the last [`take`] or [`start`]; recording goes on.
pub fn take() -> Vec<Call> {
    SINK.with(|s| {
        s.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

/// Whether recording is on.
pub fn is_on() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

/// Note a call (no effect while recording is off).
pub fn note(call: Call) {
    SINK.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut()
            && let Some(v) = s.as_mut()
        {
            v.push(call);
        }
    });
}

/// A value of a typed call record, as Java sees it (for the natives stream, `neutral dump` §6.2).
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Int(i32),
    Float(f32),
    Bool(bool),
    /// A `String` (`None` = `null`).
    Str(Option<String>),
    /// A `float[]` (`None` = `null`).
    Floats(Option<Vec<f32>>),
    /// An object other than a string or array: whether it is non-null.
    Object(bool),
    /// The result of a `void` native.
    Void,
}

impl Val {
    /// A string value from modified UTF-8 bytes (`None` = `null`).
    pub fn bytes(b: Option<&[u8]>) -> Val {
        Val::Str(b.map(|b| String::from_utf8_lossy(b).into_owned()))
    }
}

/// One native call with its typed arguments and result (the natives stream).
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub class: &'static str,
    pub method: String,
    pub descriptor: String,
    pub receiver: Receiver,
    pub args: Vec<Val>,
    pub ret: Val,
    /// The names of the call's refs as the game's state gave them when the call was recorded (`neutral dump`
    /// §6.2 rev 26: a ref is named at the call, never again); `None` without a namer ([`set_namer`]).
    pub names: Option<Names>,
}

/// A script ref's names: the class and the key of the bound thing.
pub type ScriptName = (String, Option<String>);

/// The names of a call's refs taken at the call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// Thing ids and their keys (`None`: the id named no thing then).
    pub things: Vec<(i32, Option<String>)>,
    /// Script instance ids and their refs (class, key of the bound thing); `None`: no instance then.
    pub scripts: Vec<(i32, Option<ScriptName>)>,
}

/// The namer of the typed record: names a call's refs from the game's state when the call is recorded.
pub type Namer = Box<dyn Fn(&Typed) -> Names>;

thread_local! {
    static TYPED: RefCell<Option<Vec<Typed>>> = const { RefCell::new(None) };
    static NAMER: RefCell<Option<Namer>> = const { RefCell::new(None) };
}

/// Set (or clear) the namer that names each typed call's refs when it is recorded.
pub fn set_namer(namer: Option<Namer>) {
    NAMER.with(|n| *n.borrow_mut() = namer);
}

/// Start the typed record on this thread (clears it).
pub fn start_typed() {
    TYPED.with(|s| *s.borrow_mut() = Some(Vec::new()));
}

/// Whether the typed record is on.
pub fn typed_on() -> bool {
    TYPED.with(|s| s.try_borrow().map(|s| s.is_some()).unwrap_or(false))
}

/// Add a typed call (no effect while the record is off).
pub fn note_typed(mut call: Typed) {
    if !typed_on() {
        return;
    }
    if call.names.is_none() {
        call.names = NAMER.with(|n| n.try_borrow().ok()?.as_ref().map(|f| f(&call)));
    }
    TYPED.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut()
            && let Some(v) = s.as_mut()
        {
            v.push(call);
        }
    });
}

/// The typed calls since the last take; recording goes on.
pub fn take_typed() -> Vec<Typed> {
    TYPED.with(|s| {
        s.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

/// The typed record form of an object result: a `String`'s text, a `float[]`'s elements, else whether it is non-null.
///
/// # Safety
/// `obj` must be null or a live reference of the VM's thread.
pub unsafe fn object_val(obj: jobject) -> Val {
    if obj.is_null() {
        return Val::Object(false);
    }
    crate::events::host::with_current(|h| {
        let jni = h.jni();
        // SAFETY: `obj` is a live local reference the native is about to return, on the VM's thread.
        unsafe {
            if let Some(s) = super::java::string_if_string(&jni, obj) {
                return Val::Str(Some(s));
            }
            if let Some(v) = super::java::floats_if_array(&jni, obj) {
                return Val::Floats(Some(v));
            }
        }
        Val::Object(true)
    })
    .unwrap_or(Val::Object(true))
}

/// Give the recorder the field id of `Codex.guid` (to name receivers).
pub fn set_guid_field(field: jfieldID) {
    GUID_FIELD.with(|g| *g.borrow_mut() = Some(field as usize));
}

/// The `guid` of a receiver object, 0 when unknown.
fn guid_of(env: *mut sys::JNIEnv, obj: jobject) -> i32 {
    let Some(field) = GUID_FIELD.with(|g| *g.borrow()) else {
        return 0;
    };
    if env.is_null() || obj.is_null() {
        return 0;
    }
    // SAFETY: `env` is the environment the VM passed to the native on this thread, `obj` its receiver (an instance of a
    // subclass of `Codex`, which declares the field).
    unsafe {
        let jni = Jni::from_raw(env);
        jni.guarded(|e| ((**e).v1_2.GetIntField)(e, obj, field as jfieldID))
            .unwrap_or(0)
    }
}

/// Slot description.
struct Slot {
    native: String,
    kind: SlotKind,
}

#[derive(Clone, Copy)]
enum SlotKind {
    Static,
    CodexInstance,
    OtherInstance,
}

/// Recording placeholders per return kind.
pub const SLOTS: usize = 512;

static TABLE: Mutex<[Vec<Slot>; 10]> = Mutex::new([const { Vec::new() }; 10]);

fn note_slot(env: *mut sys::JNIEnv, this: jobject, kind: RetKind, n: usize) {
    if !is_on() {
        return;
    }
    let Some((native, slot_kind)) = TABLE
        .lock()
        .ok()
        .and_then(|t| t[kind.index()].get(n).map(|s| (s.native.clone(), s.kind)))
    else {
        return;
    };
    let receiver = match slot_kind {
        SlotKind::Static => Receiver::Static,
        SlotKind::CodexInstance => Receiver::Script(guid_of(env, this)),
        SlotKind::OtherInstance => Receiver::Object(guid_of(env, this)),
    };
    note(Call {
        native,
        receiver,
        detail: "-".to_owned(),
    });
}

extern "system" fn rec<R: JniZero, const N: usize>(env: *mut sys::JNIEnv, this: jobject) -> R {
    // Never unwinds into Java (jvm_host §8.3 rule 1).
    let _ = std::panic::catch_unwind(|| note_slot(env, this, R::KIND, N));
    R::ZERO
}

type RecFn<R> = extern "system" fn(*mut sys::JNIEnv, jobject) -> R;

macro_rules! rec8 {
    ($r:ty, $a:literal, $b:literal) => {
        [
            rec::<$r, { $a * 64 + $b * 8 }>,
            rec::<$r, { $a * 64 + $b * 8 + 1 }>,
            rec::<$r, { $a * 64 + $b * 8 + 2 }>,
            rec::<$r, { $a * 64 + $b * 8 + 3 }>,
            rec::<$r, { $a * 64 + $b * 8 + 4 }>,
            rec::<$r, { $a * 64 + $b * 8 + 5 }>,
            rec::<$r, { $a * 64 + $b * 8 + 6 }>,
            rec::<$r, { $a * 64 + $b * 8 + 7 }>,
        ]
    };
}

macro_rules! rec64 {
    ($r:ty, $a:literal) => {
        [
            rec8!($r, $a, 0),
            rec8!($r, $a, 1),
            rec8!($r, $a, 2),
            rec8!($r, $a, 3),
            rec8!($r, $a, 4),
            rec8!($r, $a, 5),
            rec8!($r, $a, 6),
            rec8!($r, $a, 7),
        ]
    };
}

fn rec_fn<R: JniZero>(n: usize) -> *mut c_void {
    let table: [[[RecFn<R>; 8]; 8]; 8] = [
        rec64!(R, 0),
        rec64!(R, 1),
        rec64!(R, 2),
        rec64!(R, 3),
        rec64!(R, 4),
        rec64!(R, 5),
        rec64!(R, 6),
        rec64!(R, 7),
    ];
    table[n / 64][(n / 8) % 8][n % 8] as *mut c_void
}

fn kind_fn(kind: RetKind, n: usize) -> *mut c_void {
    match kind {
        RetKind::Void => rec_fn::<()>(n),
        RetKind::Boolean => rec_fn::<jboolean>(n),
        RetKind::Byte => rec_fn::<jbyte>(n),
        RetKind::Char => rec_fn::<jchar>(n),
        RetKind::Short => rec_fn::<jshort>(n),
        RetKind::Int => rec_fn::<jint>(n),
        RetKind::Long => rec_fn::<jlong>(n),
        RetKind::Float => rec_fn::<jfloat>(n),
        RetKind::Double => rec_fn::<jdouble>(n),
        RetKind::Object => rec_fn::<jobject>(n),
    }
}

/// A recording placeholder of its own for one native; `None` when the descriptor has no return kind or the pool of
/// its return kind is used up (the native then stays unbound or gets a plain placeholder, as the caller decides).
pub fn recording_for_decl(decl: &NativeDecl) -> Option<*mut c_void> {
    let kind = RetKind::of_descriptor(&decl.descriptor)?;
    let mut table = TABLE.lock().ok()?;
    let slots = &mut table[kind.index()];
    if slots.len() >= SLOTS {
        return None;
    }
    slots.push(Slot {
        native: format!("{}.{}", decl.class, decl.method),
        kind: if decl.is_static {
            SlotKind::Static
        } else if decl.class == "Codex" {
            SlotKind::CodexInstance
        } else {
            SlotKind::OtherInstance
        },
    });
    Some(kind_fn(kind, slots.len() - 1))
}
