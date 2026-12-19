//! Java-visible handles and the JNI helpers the host needs beyond
//! [`crate::host::Jni`]. Every JNI function here runs under the pending-exception rule of jvm_host §9.2
//! ([`Jni::guarded`]).
//!
//! * Script objects and thing wrappers carry one number in the `int` field `guid` declared by `Codex`.
//! * A thing argument of a constructor is a new object of class `CodexThing` built with `CodexThing(int)`.

use std::ffi::{CStr, CString};
use std::ptr;

use jni::sys::{self, jclass, jfieldID, jmethodID, jobject, jstring, jvalue};

use crate::host::{Jni, JniResult, RetKind, Value};

/// Global references and ids the host keeps for the life of the VM.
#[derive(Debug)]
pub struct Handles {
    /// Class `Codex`.
    pub codex: jclass,
    /// Field `Codex.guid` (`I`).
    pub guid: jfieldID,
    /// Class `CodexThing`.
    pub thing: jclass,
    /// Constructor `CodexThing(int)`.
    pub thing_ctor: jmethodID,
    get_constructors: jmethodID,
    get_name: jmethodID,
    get_parameter_types: jmethodID,
}

/// Look up a class by its internal name; a failure is cleared and gives `None`.
pub fn find_class(jni: &Jni, name: &str) -> Option<jclass> {
    let n = CString::new(name).ok()?;
    match jni.find_class(&n) {
        Ok(c) if !c.is_null() => Some(c),
        Ok(_) => None,
        Err(_) => {
            jni.exception_clear();
            None
        }
    }
}

/// A global reference to `obj`; the local reference is deleted.
///
/// # Safety
/// `obj` must be a live local reference that is not used afterwards.
pub unsafe fn to_global(jni: &Jni, obj: jobject) -> Option<jobject> {
    // SAFETY: caller contract.
    unsafe {
        let g = jni.new_global_ref(obj).ok().filter(|g| !g.is_null());
        jni.delete_local_ref(obj);
        g
    }
}

impl Handles {
    /// Look up the classes, field and methods (after VM creation and native registration, jvm_host §11).
    pub fn new(jni: &Jni) -> Result<Handles, String> {
        let global = |name: &str| -> Result<jclass, String> {
            let c = find_class(jni, name).ok_or_else(|| format!("class {name} not found"))?;
            // SAFETY: `c` is the live local reference just obtained.
            unsafe { to_global(jni, c) }.ok_or_else(|| format!("no global reference to {name}"))
        };
        let codex = global("Codex")?;
        let thing = global("CodexThing")?;
        let class_class = find_class(jni, "java/lang/Class").ok_or("java/lang/Class")?;
        let ctor_class = find_class(jni, "java/lang/reflect/Constructor")
            .ok_or("java/lang/reflect/Constructor")?;
        // SAFETY: the class references are live; the strings are NUL-terminated.
        let ids = unsafe {
            let guid = jni.get_field_id(codex, c"guid", c"I");
            let thing_ctor = jni.get_method_id(thing, c"<init>", c"(I)V");
            let get_constructors = jni.get_method_id(
                class_class,
                c"getConstructors",
                c"()[Ljava/lang/reflect/Constructor;",
            );
            let get_name = jni.get_method_id(class_class, c"getName", c"()Ljava/lang/String;");
            let get_parameter_types =
                jni.get_method_id(ctor_class, c"getParameterTypes", c"()[Ljava/lang/Class;");
            jni.delete_local_ref(class_class);
            jni.delete_local_ref(ctor_class);
            (
                guid,
                thing_ctor,
                get_constructors,
                get_name,
                get_parameter_types,
            )
        };
        let (Ok(guid), Ok(thing_ctor), Ok(get_constructors), Ok(get_name), Ok(get_parameter_types)) =
            ids
        else {
            jni.exception_clear();
            return Err("Codex.guid, CodexThing(int) or the reflection methods not found".into());
        };
        Ok(Handles {
            codex,
            guid,
            thing,
            thing_ctor,
            get_constructors,
            get_name,
            get_parameter_types,
        })
    }

    /// The `guid` field of a `Codex` object (a script's instance id, a wrapper's thing guid); 0 for `null`.
    ///
    /// # Safety
    /// `obj` must be null or a live reference to a `Codex` object.
    pub unsafe fn guid_of(&self, jni: &Jni, obj: jobject) -> i32 {
        if obj.is_null() {
            return 0;
        }
        // SAFETY: caller contract; `self.guid` is the field id of `Codex.guid`.
        unsafe { jni.guarded(|e| ((**e).v1_2.GetIntField)(e, obj, self.guid)) }.unwrap_or(0)
    }

    /// Store `value` in the `guid` field.
    ///
    /// # Safety
    /// `obj` must be a live non-null reference to a `Codex` object.
    pub unsafe fn set_guid(&self, jni: &Jni, obj: jobject, value: i32) -> JniResult<()> {
        // SAFETY: caller contract.
        unsafe { jni.guarded(|e| ((**e).v1_2.SetIntField)(e, obj, self.guid, value)) }
    }

    /// `new CodexThing(guid)`, a local reference.
    pub fn new_thing(&self, jni: &Jni, guid: i32) -> JniResult<jobject> {
        // SAFETY: `thing` and `thing_ctor` are the live class and its `(I)V` constructor.
        unsafe { jni.new_object(self.thing, self.thing_ctor, &[jvalue { i: guid }]) }
    }

    /// Whether `obj` is a thing wrapper (`CodexThing` or a subclass).
    ///
    /// # Safety
    /// `obj` must be null or a live reference.
    pub unsafe fn is_thing_wrapper(&self, jni: &Jni, obj: jobject) -> bool {
        // SAFETY: caller contract.
        !obj.is_null()
            && unsafe { jni.guarded(|e| ((**e).v1_2.IsInstanceOf)(e, obj, self.thing)) }
                .unwrap_or(false)
    }

    /// The first public constructor of `class` in the order of `Class.getConstructors()`: its method id and the
    /// binary names of its parameter types (`int`, `float`, `java.lang.String`, `CodexThing`, ...). `None` when the
    /// class has no public constructor; a Java exception on the way is cleared.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn first_public_constructor(
        &self,
        jni: &Jni,
        class: jclass,
    ) -> Option<(jmethodID, Vec<String>)> {
        // SAFETY: caller contract; every reference below is a live local reference obtained just before.
        let r = unsafe {
            let ctors = match jni.call_method(class, self.get_constructors, RetKind::Object, &[]) {
                Ok(Value::Object(a)) if !a.is_null() => a,
                _ => {
                    jni.exception_clear();
                    return None;
                }
            };
            let out = (|| {
                if array_length(jni, ctors)? < 1 {
                    return None;
                }
                let ctor = array_element(jni, ctors, 0)?;
                let id = jni
                    .guarded(|e| ((**e).v1_2.FromReflectedMethod)(e, ctor))
                    .ok()
                    .filter(|m| !m.is_null());
                let types =
                    match jni.call_method(ctor, self.get_parameter_types, RetKind::Object, &[]) {
                        Ok(Value::Object(a)) if !a.is_null() => a,
                        _ => {
                            jni.delete_local_ref(ctor);
                            return None;
                        }
                    };
                let mut names = Vec::new();
                for i in 0..array_length(jni, types)? {
                    let t = array_element(jni, types, i)?;
                    let n = match jni.call_method(t, self.get_name, RetKind::Object, &[]) {
                        Ok(Value::Object(s)) => s,
                        _ => ptr::null_mut(),
                    };
                    names.push(string_of(jni, n).unwrap_or_default());
                    jni.delete_local_ref(n);
                    jni.delete_local_ref(t);
                }
                jni.delete_local_ref(types);
                jni.delete_local_ref(ctor);
                Some((id?, names))
            })();
            jni.delete_local_ref(ctors);
            out
        };
        if r.is_none() {
            jni.exception_clear();
        }
        r
    }
}

/// `GetArrayLength`.
///
/// # Safety
/// `array` must be a live array reference.
unsafe fn array_length(jni: &Jni, array: jobject) -> Option<i32> {
    // SAFETY: caller contract.
    unsafe { jni.guarded(|e| ((**e).v1_2.GetArrayLength)(e, array)) }.ok()
}

/// `GetObjectArrayElement`, a local reference (null elements give `None`).
///
/// # Safety
/// `array` must be a live object-array reference.
unsafe fn array_element(jni: &Jni, array: jobject, i: i32) -> Option<jobject> {
    // SAFETY: caller contract.
    unsafe { jni.guarded(|e| ((**e).v1_2.GetObjectArrayElement)(e, array, i)) }
        .ok()
        .filter(|o| !o.is_null())
}

/// The text of a Java string (modified UTF-8, read lossily); `None` for `null`.
///
/// # Safety
/// `s` must be null or a live `java.lang.String` reference.
pub unsafe fn string_of(jni: &Jni, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: caller contract; the chars are released below and not used afterwards.
    unsafe {
        let chars = jni
            .guarded(|e| ((**e).v1_2.GetStringUTFChars)(e, s, ptr::null_mut()))
            .ok()
            .filter(|c| !c.is_null())?;
        let text = CStr::from_ptr(chars).to_string_lossy().into_owned();
        ((**jni.raw()).v1_2.ReleaseStringUTFChars)(jni.raw(), s, chars);
        Some(text)
    }
}

/// A new Java string (modified UTF-8; an interior NUL ends the text), a local reference.
pub fn new_string(jni: &Jni, text: &str) -> JniResult<jstring> {
    let end = text.find('\0').unwrap_or(text.len());
    let c = CString::new(&text[..end]).unwrap_or_default();
    jni.new_string_utf(&c)
}

/// Run the constructor `ctor` of `class` on the already allocated object `obj` (`CallNonvirtualVoidMethodA`).
///
/// # Safety
/// `obj` must be a live instance of `class`, `ctor` a constructor of `class`, `args` matching its descriptor.
pub unsafe fn run_constructor(
    jni: &Jni,
    obj: jobject,
    class: jclass,
    ctor: jmethodID,
    args: &[jvalue],
) -> JniResult<()> {
    // SAFETY: caller contract.
    unsafe {
        jni.guarded(|e| ((**e).v1_2.CallNonvirtualVoidMethodA)(e, obj, class, ctor, args.as_ptr()))
    }
}

/// `NewLocalRef` (null for null).
///
/// # Safety
/// `obj` must be null or a live reference.
pub unsafe fn new_local_ref(jni: &Jni, obj: jobject) -> jobject {
    if obj.is_null() {
        return obj;
    }
    // SAFETY: caller contract.
    unsafe { jni.guarded(|e| ((**e).v1_2.NewLocalRef)(e, obj)) }.unwrap_or(ptr::null_mut())
}

/// The raw environment pointer type, for natives.
pub type Env = *mut sys::JNIEnv;

/// Whether `obj` is an instance of the class `name` (a JNI class name).
///
/// # Safety
/// `obj` must be a live reference.
unsafe fn instance_of(jni: &Jni, obj: jobject, name: &std::ffi::CStr) -> bool {
    let Ok(class) = jni.find_class(name) else {
        jni.exception_clear();
        return false;
    };
    if class.is_null() {
        jni.exception_clear();
        return false;
    }
    // SAFETY: caller contract; `class` is a live local reference, deleted after use.
    unsafe {
        let r = jni
            .guarded(|e| ((**e).v1_2.IsInstanceOf)(e, obj, class))
            .unwrap_or(false);
        jni.delete_local_ref(class);
        r
    }
}

/// The text of `obj` when it is a `String`.
///
/// # Safety
/// `obj` must be a live reference.
pub unsafe fn string_if_string(jni: &Jni, obj: jobject) -> Option<String> {
    // SAFETY: caller contract.
    unsafe {
        if !instance_of(jni, obj, c"java/lang/String") {
            return None;
        }
        string_of(jni, obj)
    }
}

/// The elements of `obj` when it is a `float[]`.
///
/// # Safety
/// `obj` must be a live reference.
pub unsafe fn floats_if_array(jni: &Jni, obj: jobject) -> Option<Vec<f32>> {
    // SAFETY: caller contract; the region read lies within the array (length read first).
    unsafe {
        if !instance_of(jni, obj, c"[F") {
            return None;
        }
        let n = jni.guarded(|e| ((**e).v1_2.GetArrayLength)(e, obj)).ok()?;
        let mut buf = vec![0f32; usize::try_from(n).unwrap_or(0)];
        jni.guarded(|e| ((**e).v1_2.GetFloatArrayRegion)(e, obj, 0, n, buf.as_mut_ptr()))
            .ok()?;
        Some(buf)
    }
}
