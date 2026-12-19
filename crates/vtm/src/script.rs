//! The script VM in the engine: the VM is created at the
//! module start with the class path of the install, every native is bound (the host's own natives, the five natives
//! groups, a placeholder for any other declaration), the natives' ports are installed on this thread over the live
//! state ([`crate::live`]), and the script host is created.
//!
//! The scenario's `codex_call` steps (scenario format §7.5) call the real natives through JNI on an object of the
//! declaring class (a wrapper carrying the guid, the script object itself, or the class for a static native), so that
//! a call has exactly the effect of a script's.
//!
//! The typed call record of the natives ([`vtm_script::bridge::record`]) becomes the `natives` stream:
//! thing guids and script ids at the positions of `codex_refs.tsv` are written
//! as refs.

use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;
use std::rc::Rc;

use jni::sys::{jobject, jvalue};
use vtm_platform::fs::GameFs;
use vtm_platform::time::JavaClock;
use vtm_script::bridge::java::{self, Handles};
use vtm_script::bridge::record::{self, Receiver, Typed, Val};
use vtm_script::bridge::{Guid, InstanceId, ScriptWorld};
use vtm_script::events::ScriptHost;
use vtm_script::host::classes;
use vtm_script::host::placeholder::{bind, placeholder_for_decl};
use vtm_script::host::{Jni, RetKind, RuntimeImage, ScriptVm, Value, VmConfig, classpath};
use vtm_trace::dump::{
    Call, Event, NativeValue, QuestRef, Ref, ScriptRef, Src, ThingKey, ThingRef,
};

/// The `-Xmx` of the script VM in MiB.
const MAX_HEAP_MIB: u32 = 64;

/// The script runtime (jvm_host §4.3): the image and its java.base patch as [`crate::paths`] finds them
/// (`$VTM_JRE21` / `$VTM_JRE21_PATCH`, else `<exe dir>/jre` with `jvm-patch/java.base` next to it, else the developer
/// cache in non-release builds).
pub fn runtime_image() -> Option<RuntimeImage> {
    crate::paths::runtime_image()
}

/// The running script VM and its host.
pub struct Scripts {
    pub vm: ScriptVm,
    pub host: Rc<ScriptHost>,
    handles: Handles,
    /// Natives registered.
    pub natives: usize,
}

/// A receiver of a call made by the engine for the scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver2 {
    Static,
    /// An object of the declaring class carrying this `guid` (a thing, or a world handle).
    Guid(i32),
    /// The script object of an instance.
    Script(InstanceId),
}

/// An argument of a call made by the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum JArg {
    Int(i32),
    Float(f32),
    Bool(bool),
    Str(String),
    Floats(Vec<f32>),
}

impl Scripts {
    /// Create the VM (jvm_host §11), bind every native and create the host over `world`. `user_dir` is the session's
    /// user directory (class path entry, §3).
    pub fn boot(
        game_dir: &Path,
        user_dir: Option<&[u8]>,
        clock: JavaClock,
        world: Box<dyn ScriptWorld>,
    ) -> Result<Scripts, String> {
        let runtime = runtime_image().ok_or_else(|| {
            format!(
                "no script runtime at {} (set VTM_JRE21)",
                crate::paths::Lookup::current().jre_searched()
            )
        })?;
        let fs = GameFs::new(game_dir).map_err(|e| e.to_string())?;
        let cfg = VmConfig {
            runtime,
            class_path: classpath::resolve(&fs, user_dir),
            view_dir: None,
            max_heap_mib: MAX_HEAP_MIB,
            check_jni: std::env::var_os("VTM_CHECK_JNI").is_some_and(|v| v != "0"),
            require_seed: false,
        };
        let vm = ScriptVm::create(&cfg, clock).map_err(|e| e.to_string())?;
        log::info!("script vm created (checked JNI: {})", cfg.check_jni);
        let files = classes::class_files(vm.class_path()).map_err(|e| e.to_string())?;
        let (decls, _) = classes::native_decls(&files);
        let bindings = bind(&decls, |d| {
            vtm_script::bridge::natives::host_native(d)
                .or_else(|| vtm_script::natives::codex::codex_native(d))
                .or_else(|| vtm_script::natives::actor::actor_native(d))
                .or_else(|| vtm_script::natives::misc::misc_native(d))
                .or_else(|| vtm_script::natives::thing::native(d))
                .or_else(|| vtm_script::natives::seq::seq_native(d))
                .or_else(|| {
                    log::warn!(
                        "native {}.{}{} has no implementation: placeholder",
                        d.class,
                        d.method,
                        d.descriptor
                    );
                    placeholder_for_decl(d)
                })
        });
        let reg = vm.register_natives(&bindings);
        if !reg.failed.is_empty() {
            log::warn!("natives of {:?} could not be registered", reg.failed);
        }
        log::info!(
            "script vm: {} natives of {} classes registered; seed native bound: {}",
            reg.natives,
            reg.classes,
            vm.seed_bound()
        );
        let handles = Handles::new(vm.jni())?;
        // SAFETY: the environment of this thread, which created the VM; the host is used on this thread only.
        let host = unsafe { ScriptHost::new(vm.jni().raw(), world) }?;
        record::start_typed();
        Ok(Scripts {
            vm,
            host: Rc::new(host),
            handles,
            natives: reg.natives,
        })
    }

    fn jni(&self) -> &Jni {
        self.vm.jni()
    }

    /// Call a native as a script would (scenario format §7.5). Returns its result as an `i64` (`int`, `boolean`),
    /// `None` for other result types; an error when the method cannot be found or the call cannot be made.
    pub fn call(
        &self,
        class: &str,
        method: &str,
        sig: &str,
        recv: Receiver2,
        args: &[JArg],
    ) -> Result<Option<i64>, String> {
        let jni = self.jni();
        let ret = RetKind::of_descriptor(sig).ok_or("bad signature")?;
        let cname = CString::new(class).map_err(|e| e.to_string())?;
        let cls = java::find_class(jni, class).ok_or_else(|| format!("class {class} not found"))?;
        let _ = cname;
        let m = CString::new(method).map_err(|e| e.to_string())?;
        let s = CString::new(sig).map_err(|e| e.to_string())?;
        let mut locals: Vec<jobject> = vec![cls];
        let result = (|| -> Result<Value, String> {
            let mut vals: Vec<jvalue> = Vec::with_capacity(args.len());
            for a in args {
                vals.push(match a {
                    JArg::Int(v) => jvalue { i: *v },
                    JArg::Float(v) => jvalue { f: *v },
                    JArg::Bool(v) => jvalue { z: *v },
                    JArg::Str(t) => {
                        let o = java::new_string(jni, t).map_err(|_| "string")?;
                        locals.push(o);
                        jvalue { l: o }
                    }
                    JArg::Floats(v) => {
                        let n = v.len() as i32;
                        // SAFETY: a new array of `n` floats, filled from `v` (length n).
                        let o = unsafe {
                            let o = jni
                                .guarded(|e| ((**e).v1_2.NewFloatArray)(e, n))
                                .map_err(|_| "float[]")?;
                            jni.guarded(|e| {
                                ((**e).v1_2.SetFloatArrayRegion)(e, o, 0, n, v.as_ptr())
                            })
                            .map_err(|_| "float[]")?;
                            o
                        };
                        locals.push(o);
                        jvalue { l: o }
                    }
                });
            }
            match recv {
                Receiver2::Static => {
                    // SAFETY: `cls` is a live class reference; the method id is looked up with the call's descriptor.
                    unsafe {
                        match jni.get_static_method_id(cls, &m, &s) {
                            Ok(mid) if !mid.is_null() => jni
                                .call_static(cls, mid, ret, &vals)
                                .map_err(|_| "exception".to_string()),
                            _ => {
                                // `self: null` also names an instance native whose receiver the dump writes as
                                // `null` (CodexSound, CodexWorld, ...): an object of the class with `guid` 0.
                                jni.exception_clear();
                                let mid = jni
                                    .get_method_id(cls, &m, &s)
                                    .map_err(|_| format!("no {class}.{method}{sig}"))?;
                                let obj = jni.alloc_object(cls).map_err(|_| "alloc")?;
                                locals.push(obj);
                                jni.call_method(obj, mid, ret, &vals)
                                    .map_err(|_| "exception".to_string())
                            }
                        }
                    }
                }
                Receiver2::Guid(g) => {
                    // SAFETY: as above; the object is allocated from the declaring class and carries `g` in `guid`.
                    unsafe {
                        let mid = jni
                            .get_method_id(cls, &m, &s)
                            .map_err(|_| format!("no {class}.{method}{sig}"))?;
                        let obj = jni.alloc_object(cls).map_err(|_| "alloc")?;
                        locals.push(obj);
                        self.handles.set_guid(jni, obj, g).map_err(|_| "guid")?;
                        jni.call_method(obj, mid, ret, &vals)
                            .map_err(|_| "exception".to_string())
                    }
                }
                Receiver2::Script(id) => {
                    let obj = self.host.object(id);
                    if obj.is_null() {
                        return Err(format!("no script instance {id}"));
                    }
                    locals.push(obj);
                    // SAFETY: `obj` is a live local reference to the instance's object, an instance of a subclass of
                    // `Codex`, which declares the instance natives.
                    unsafe {
                        let mid = jni
                            .get_method_id(cls, &m, &s)
                            .map_err(|_| format!("no {class}.{method}{sig}"))?;
                        jni.call_method(obj, mid, ret, &vals)
                            .map_err(|_| "exception".to_string())
                    }
                }
            }
        })();
        jni.exception_clear();
        for l in locals {
            // SAFETY: local references made above, not used afterwards.
            unsafe { jni.delete_local_ref(l) };
        }
        let v = result?;
        Ok(match v {
            Value::Int(i) => Some(i64::from(i)),
            Value::Boolean(b) => Some(i64::from(b)),
            Value::Short(i) => Some(i64::from(i)),
            Value::Byte(i) => Some(i64::from(i)),
            Value::Char(i) => Some(i64::from(i)),
            Value::Long(i) => Some(i),
            Value::Object(o) => {
                if !o.is_null() {
                    // SAFETY: a local reference returned by the call.
                    unsafe { jni.delete_local_ref(o) };
                }
                None
            }
            _ => None,
        })
    }
}

/// One row of `codex_refs.tsv`: signature, position (`None` = the result), kind.
type RefRow = (String, Option<usize>, RefKind);

/// The kind of a ref position (`codex_refs.tsv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Thing,
    Script,
    Quest,
}

/// The ref positions of `codex_refs.tsv` (part of the dump spec): (class, method) → (position or
/// `None` for the result, kind). The signature column is kept for overloads.
pub struct RefTable {
    rows: HashMap<(String, String), Vec<RefRow>>,
}

const CODEX_REFS: &str = include_str!("codex_refs.tsv");

impl RefTable {
    pub fn load() -> RefTable {
        let mut rows: HashMap<(String, String), Vec<RefRow>> = HashMap::new();
        for line in CODEX_REFS.lines() {
            if line.starts_with('#') || line.starts_with("class\t") || line.trim().is_empty() {
                continue;
            }
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 5 {
                continue;
            }
            let pos = if c[3] == "ret" {
                None
            } else {
                match c[3].parse() {
                    Ok(p) => Some(p),
                    Err(_) => continue,
                }
            };
            let kind = match c[4] {
                "thing" => RefKind::Thing,
                "script" => RefKind::Script,
                "quest" => RefKind::Quest,
                _ => continue,
            };
            rows.entry((c[0].to_owned(), c[1].to_owned()))
                .or_default()
                .push((c[2].to_owned(), pos, kind));
        }
        RefTable { rows }
    }

    /// The ref kind of argument `pos` (or the result, `None`) of a call.
    pub fn kind(
        &self,
        class: &str,
        method: &str,
        sig: &str,
        pos: Option<usize>,
    ) -> Option<RefKind> {
        let rows = self.rows.get(&(class.to_owned(), method.to_owned()))?;
        rows.iter()
            .find(|(s, p, _)| *p == pos && (sig.is_empty() || s == sig))
            .map(|(_, _, k)| *k)
    }
}

/// How the natives stream names things and scripts.
pub trait Namer {
    /// The thing key of a guid; `None` when no thing has it (written `{"thing": "?"}`).
    fn thing_key(&self, guid: Guid) -> Option<String>;
    /// The script ref of an instance id: (class, thing key of the bound thing).
    fn script(&self, id: InstanceId) -> Option<(String, Option<String>)>;
}

/// Classes whose instance natives' receiver is written as `null`.
const NULL_SELF: [&str; 5] = [
    "CodexWorld",
    "CodexSector",
    "CodexSound",
    "CodexCollision",
    "CodexQuest",
];

fn float_value(v: f32) -> NativeValue {
    if v.is_finite() {
        NativeValue::from_f32(v)
    } else {
        NativeValue::Null
    }
}

fn thing_ref(namer: &dyn Namer, g: i32) -> NativeValue {
    // Zero is the null reference; any other value that names no thing (−1 included) is `{"thing": "?"}`.
    if g == 0 {
        return NativeValue::Null;
    }
    NativeValue::Ref(Ref::Thing(ThingRef {
        thing: namer.thing_key(g).unwrap_or_else(|| "?".to_owned()),
    }))
}

fn script_ref(namer: &dyn Namer, id: i32) -> NativeValue {
    match namer.script(id) {
        Some((class, on)) => NativeValue::Ref(Ref::Script(ScriptRef {
            script: class,
            on: on.map(ThingKey),
        })),
        None => NativeValue::Null,
    }
}

fn value(v: &Val, kind: Option<RefKind>, namer: &dyn Namer) -> NativeValue {
    match (v, kind) {
        (Val::Int(g), Some(RefKind::Thing)) => thing_ref(namer, *g),
        (Val::Int(id), Some(RefKind::Script)) => script_ref(namer, *id),
        // The reference run's encoding of `CodexQuest.Load`: slot 0 null, else "?".
        (Val::Int(q), Some(RefKind::Quest)) => {
            if *q == 0 {
                NativeValue::Null
            } else {
                NativeValue::Ref(Ref::Quest(QuestRef { quest: "?".into() }))
            }
        }
        (Val::Int(i), _) => NativeValue::Int(i64::from(*i)),
        (Val::Float(f), _) => float_value(*f),
        (Val::Bool(b), _) => NativeValue::Bool(*b),
        (Val::Str(s), _) => s.clone().map_or(NativeValue::Null, NativeValue::Str),
        (Val::Floats(v), _) => v.as_ref().map_or(NativeValue::Null, |v| {
            NativeValue::Array(v.iter().map(|&x| float_value(x)).collect())
        }),
        // Object results other than strings and arrays are written as null by the reference run.
        (Val::Object(_), _) | (Val::Void, _) => NativeValue::Null,
    }
}

/// The names of a call's refs from the game's state now (`neutral dump` §6.2 rev 26, Q1151: a ref is named at the
/// call): the receiver, the arguments and the result that `call_event` writes as thing or script refs.
pub fn names_of(c: &Typed, refs: &RefTable, namer: &dyn Namer) -> record::Names {
    let mut out = record::Names::default();
    let thing = |g: i32, out: &mut record::Names| {
        if g != 0 && !out.things.iter().any(|&(x, _)| x == g) {
            out.things.push((g, namer.thing_key(g)));
        }
    };
    let script = |id: i32, out: &mut record::Names| {
        if !out.scripts.iter().any(|(x, _)| *x == id) {
            out.scripts.push((id, namer.script(id)));
        }
    };
    match c.receiver {
        Receiver::Static => {}
        Receiver::Script(id) => script(id, &mut out),
        Receiver::Object(g) => {
            if !NULL_SELF.contains(&c.class) {
                thing(g, &mut out);
            }
        }
    }
    let vals = c
        .args
        .iter()
        .enumerate()
        .map(|(i, v)| (Some(i), v))
        .chain(std::iter::once((None, &c.ret)));
    for (pos, v) in vals {
        match (v, refs.kind(c.class, &c.method, &c.descriptor, pos)) {
            (Val::Int(g), Some(RefKind::Thing)) => thing(*g, &mut out),
            (Val::Int(id), Some(RefKind::Script)) => script(*id, &mut out),
            _ => {}
        }
    }
    out
}

/// A namer that gives the names a call's refs had at the call, else the live ones.
struct AtCall<'a> {
    names: &'a record::Names,
    live: &'a dyn Namer,
}

impl Namer for AtCall<'_> {
    fn thing_key(&self, guid: Guid) -> Option<String> {
        match self.names.things.iter().find(|&&(g, _)| g == guid) {
            Some((_, k)) => k.clone(),
            None => self.live.thing_key(guid),
        }
    }

    fn script(&self, id: InstanceId) -> Option<(String, Option<String>)> {
        match self.names.scripts.iter().find(|(x, _)| *x == id) {
            Some((_, s)) => s.clone(),
            None => self.live.script(id),
        }
    }
}

/// A typed call as a `natives` stream event at tick `t`; its refs are named as they were at the call when the record
/// has their names.
pub fn call_event(c: &Typed, t: u64, src: Src, refs: &RefTable, namer: &dyn Namer) -> Event {
    let at_call;
    let namer: &dyn Namer = match &c.names {
        Some(names) => {
            at_call = AtCall { names, live: namer };
            &at_call
        }
        None => namer,
    };
    let this = match c.receiver {
        Receiver::Static => None,
        Receiver::Script(id) => match script_ref(namer, id) {
            NativeValue::Ref(r) => Some(r),
            _ => None,
        },
        Receiver::Object(g) => {
            if NULL_SELF.contains(&c.class) {
                None
            } else {
                match thing_ref(namer, g) {
                    NativeValue::Ref(r) => Some(r),
                    _ => None,
                }
            }
        }
    };
    let args = c
        .args
        .iter()
        .enumerate()
        .map(|(i, v)| {
            value(
                v,
                refs.kind(c.class, &c.method, &c.descriptor, Some(i)),
                namer,
            )
        })
        .collect();
    let ret = value(
        &c.ret,
        refs.kind(c.class, &c.method, &c.descriptor, None),
        namer,
    );
    Event::Call(Call {
        t,
        src,
        cls: c.class.to_owned(),
        m: c.method.clone(),
        this,
        args,
        ret,
        out: Vec::new(),
    })
}
