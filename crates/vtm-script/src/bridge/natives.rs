//! The `Codex` natives whose behaviour the script contract defines and the host implements (spec
//! `contract`):
//!
//! | native | § |
//! |---|---|
//! | `SetTimer(id, delayMs, key, p0, p1, p2, p3)`, `KillTimer(id, key)`, `KillAllTimers(id)` | 8.1 |
//! | `CaptureThing(id, thing, value)`, `ReleaseThing(id, thing)` | 6.2 |
//! | `GetClassThing(id)` | 11.1 |
//! | `GetChronicleScript(i)` | 3.3, 11.1 |
//! | `Spawn(className)` | 3.6 |
//!
//! The instance natives take the instance id as their first argument; an unknown id or thing gives the failure
//! value (`false`, 0, `null`) without a Java exception. Each runs its engine side through
//! [`crate::host::guarded`] (jvm_host §8.3) and notes its call for [`super::record`].

use std::ffi::c_void;

use jni::sys::{self, jboolean, jclass, jfloat, jint, jobject, jstring};

use super::java;
use super::record::{self, Call, Receiver, Typed, Val};
use crate::events::host::with_current;
use crate::host::classes::NativeDecl;
use crate::host::{Jni, guarded};

/// Run the engine side of a host native; no host gives the failure value.
fn host<R: crate::host::JniZero>(
    what: &str,
    f: impl FnOnce(&crate::events::host::Shared) -> R,
) -> R {
    guarded(&what, || {
        with_current(f).ok_or("no script host on this thread")
    })
}

/// Note a call of a host native on a script receiver.
fn note(env: *mut sys::JNIEnv, this: jobject, native: &str, detail: String) {
    if !record::is_on() {
        return;
    }
    let receiver = if this.is_null() {
        Receiver::Static
    } else {
        // SAFETY: `env` is the environment the VM passed to the native; `this` its receiver, a `Codex` object.
        let id =
            with_current(|h| unsafe { h.handles.guid_of(&Jni::from_raw(env), this) }).unwrap_or(0);
        Receiver::Script(id)
    };
    record::note(Call {
        native: format!("Codex.{native}"),
        receiver,
        detail,
    });
}

/// Add a call of a host native to the typed record (the natives stream).
fn typed(
    env: *mut sys::JNIEnv,
    this: jobject,
    method: &str,
    descriptor: &str,
    args: Vec<Val>,
    ret: Val,
) {
    if !record::typed_on() {
        return;
    }
    let receiver = if this.is_null() {
        Receiver::Static
    } else {
        // SAFETY: `env` is the environment the VM passed to the native; `this` its receiver, a `Codex` object.
        let id =
            with_current(|h| unsafe { h.handles.guid_of(&Jni::from_raw(env), this) }).unwrap_or(0);
        Receiver::Script(id)
    };
    record::note_typed(Typed {
        class: "Codex",
        method: method.to_owned(),
        descriptor: descriptor.to_owned(),
        receiver,
        args,
        ret,
        names: None,
    });
}

#[allow(clippy::too_many_arguments)]
extern "system" fn set_timer(
    env: *mut sys::JNIEnv,
    this: jobject,
    id: jint,
    delay: jint,
    key: jint,
    p0: jfloat,
    p1: jfloat,
    p2: jfloat,
    p3: jfloat,
) -> jboolean {
    let r = host("Codex.SetTimer", |h| {
        h.set_timer(id, delay, key, [p0, p1, p2, p3])
    });
    typed(
        env,
        this,
        "SetTimer",
        "(IIIFFFF)Z",
        vec![
            Val::Int(id),
            Val::Int(delay),
            Val::Int(key),
            Val::Float(p0),
            Val::Float(p1),
            Val::Float(p2),
            Val::Float(p3),
        ],
        Val::Bool(r),
    );
    note(
        env,
        this,
        "SetTimer",
        format!("{id} {delay} {key} {p0} {p1} {p2} {p3} -> {r}"),
    );
    r
}

extern "system" fn kill_timer(
    env: *mut sys::JNIEnv,
    this: jobject,
    id: jint,
    key: jint,
) -> jboolean {
    let r = host("Codex.KillTimer", |h| h.kill_timer(id, key));
    typed(
        env,
        this,
        "KillTimer",
        "(II)Z",
        vec![Val::Int(id), Val::Int(key)],
        Val::Bool(r),
    );
    note(env, this, "KillTimer", format!("{id} {key} -> {r}"));
    r
}

extern "system" fn kill_all_timers(env: *mut sys::JNIEnv, this: jobject, id: jint) -> jboolean {
    let r = host("Codex.KillAllTimers", |h| h.kill_all_timers(id));
    typed(
        env,
        this,
        "KillAllTimers",
        "(I)Z",
        vec![Val::Int(id)],
        Val::Bool(r),
    );
    note(env, this, "KillAllTimers", format!("{id} -> {r}"));
    r
}

extern "system" fn capture_thing(
    env: *mut sys::JNIEnv,
    this: jobject,
    id: jint,
    thing: jint,
    value: jint,
) -> jboolean {
    let r = host("Codex.CaptureThing", |h| h.capture(id, thing, value));
    typed(
        env,
        this,
        "CaptureThing",
        "(III)Z",
        vec![Val::Int(id), Val::Int(thing), Val::Int(value)],
        Val::Bool(r),
    );
    note(
        env,
        this,
        "CaptureThing",
        format!("{id} {thing} {value} -> {r}"),
    );
    r
}

extern "system" fn release_thing(
    env: *mut sys::JNIEnv,
    this: jobject,
    id: jint,
    thing: jint,
) -> jboolean {
    let r = host("Codex.ReleaseThing", |h| h.release(id, thing));
    typed(
        env,
        this,
        "ReleaseThing",
        "(II)Z",
        vec![Val::Int(id), Val::Int(thing)],
        Val::Bool(r),
    );
    note(env, this, "ReleaseThing", format!("{id} {thing} -> {r}"));
    r
}

extern "system" fn get_class_thing(env: *mut sys::JNIEnv, this: jobject, id: jint) -> jint {
    let r = host("Codex.GetClassThing", |h| h.class_thing(id));
    typed(
        env,
        this,
        "GetClassThing",
        "(I)I",
        vec![Val::Int(id)],
        Val::Int(r),
    );
    note(env, this, "GetClassThing", format!("{id} -> {r}"));
    r
}

extern "system" fn get_chronicle_script(
    env: *mut sys::JNIEnv,
    this: jobject,
    slot: jint,
) -> jobject {
    let r = host("Codex.GetChronicleScript", |h| h.chronicle_object(slot));
    typed(
        env,
        this,
        "GetChronicleScript",
        "(I)Ljava/lang/Object;",
        vec![Val::Int(slot)],
        Val::Object(!r.is_null()),
    );
    note(
        env,
        this,
        "GetChronicleScript",
        format!("{slot} -> {}", if r.is_null() { "null" } else { "object" }),
    );
    r
}

extern "system" fn spawn(env: *mut sys::JNIEnv, _class: jclass, name: jstring) -> jint {
    let mut shown = None;
    let r = host("Codex.Spawn", |h| {
        // SAFETY: `name` is the native's `String` argument (or null).
        shown = unsafe { java::string_of(&h.jni(), name) };
        match &shown {
            Some(class) => h.spawn(class),
            None => 0,
        }
    });
    typed(
        env,
        std::ptr::null_mut(),
        "Spawn",
        "(Ljava/lang/String;)I",
        vec![Val::Str(shown)],
        Val::Int(r),
    );
    note(env, std::ptr::null_mut(), "Spawn", format!("-> {r}"));
    r
}

/// The host's implementation of a declared native, if it is one of the table above (matched by class, name and
/// descriptor, jvm_host §8.2 rule 4).
pub fn host_native(decl: &NativeDecl) -> Option<*mut c_void> {
    if decl.class != "Codex" {
        return None;
    }
    let f: *mut c_void = match (
        decl.method.as_str(),
        decl.descriptor.as_str(),
        decl.is_static,
    ) {
        ("SetTimer", "(IIIFFFF)Z", false) => set_timer as *mut c_void,
        ("KillTimer", "(II)Z", false) => kill_timer as *mut c_void,
        ("KillAllTimers", "(I)Z", false) => kill_all_timers as *mut c_void,
        ("CaptureThing", "(III)Z", false) => capture_thing as *mut c_void,
        ("ReleaseThing", "(II)Z", false) => release_thing as *mut c_void,
        ("GetClassThing", "(I)I", false) => get_class_thing as *mut c_void,
        ("GetChronicleScript", "(I)Ljava/lang/Object;", false) => {
            get_chronicle_script as *mut c_void
        }
        ("Spawn", "(Ljava/lang/String;)I", true) => spawn as *mut c_void,
        _ => return None,
    };
    Some(f)
}

/// Names of the natives [`host_native`] implements.
pub const HOST_NATIVES: [&str; 8] = [
    "SetTimer",
    "KillTimer",
    "KillAllTimers",
    "CaptureThing",
    "ReleaseThing",
    "GetClassThing",
    "GetChronicleScript",
    "Spawn",
];
