//! The JNI environment of the engine's main thread, with the pending-exception rule of spec §9.2.
//!
//! HotSpot refuses most JNI functions while an exception is pending; JDK 1.1 ignored the pending exception. Every
//! function here other than the ones JNI allows with an exception pending therefore runs as if none were pending:
//! the pending exception (if any) is taken and cleared, the function runs, and if it raised nothing the taken
//! exception is thrown again (the same object; re-throwing does not change its stack trace). The result tells the two
//! outcomes apart: `Err(Raised)` only when the function raised its own exception, which is then the pending one.

use std::ffi::CStr;
use std::ptr;

use jni::sys::{self, jclass, jfieldID, jmethodID, jobject, jstring, jthrowable, jvalue};

/// The function raised its own exception; it is now the pending one (any earlier exception was replaced).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raised;

/// Result of a JNI function under the pending-exception rule.
pub type JniResult<T> = Result<T, Raised>;

/// A method's return kind: the first character after `)` in its descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RetKind {
    Void,
    Boolean,
    Byte,
    Char,
    Short,
    Int,
    Long,
    Float,
    Double,
    /// A class or array type.
    Object,
}

impl RetKind {
    /// Every kind, in a fixed order (the index used by [`RetKind::index`]).
    pub const ALL: [RetKind; 10] = [
        RetKind::Void,
        RetKind::Boolean,
        RetKind::Byte,
        RetKind::Char,
        RetKind::Short,
        RetKind::Int,
        RetKind::Long,
        RetKind::Float,
        RetKind::Double,
        RetKind::Object,
    ];

    /// The return kind of a method descriptor, `None` when the descriptor has no return part.
    pub fn of_descriptor(descriptor: &str) -> Option<RetKind> {
        let ret = descriptor.rsplit_once(')')?.1;
        Some(match ret.as_bytes().first()? {
            b'V' => RetKind::Void,
            b'Z' => RetKind::Boolean,
            b'B' => RetKind::Byte,
            b'C' => RetKind::Char,
            b'S' => RetKind::Short,
            b'I' => RetKind::Int,
            b'J' => RetKind::Long,
            b'F' => RetKind::Float,
            b'D' => RetKind::Double,
            b'L' | b'[' => RetKind::Object,
            _ => return None,
        })
    }

    /// Position in [`RetKind::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A value returned by a Java method.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Void,
    Boolean(bool),
    Byte(i8),
    Char(u16),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    /// A local reference (may be null).
    Object(jobject),
}

/// The JNI environment of the thread that created the VM. Not `Send`: a JNI environment belongs to one thread.
#[derive(Debug)]
pub struct Jni {
    env: *mut sys::JNIEnv,
}

impl Jni {
    /// Wrap a raw environment.
    ///
    /// # Safety
    /// `env` must be the live JNI environment of the calling thread, and the wrapper must only be used on that thread
    /// while the VM runs.
    pub unsafe fn from_raw(env: *mut sys::JNIEnv) -> Jni {
        Jni { env }
    }

    /// The raw environment.
    pub fn raw(&self) -> *mut sys::JNIEnv {
        self.env
    }

    /// The function table (every function used here exists from JNI 1.2 on, which the runtime supports).
    fn fns(&self) -> &sys::JNINativeInterface__1_2 {
        // SAFETY: `env` is a live JNIEnv of this thread (constructor contract); its table outlives the VM's use.
        unsafe { &(**self.env).v1_2 }
    }

    // ---- Functions JNI allows with an exception pending (not guarded).

    /// `ExceptionOccurred`: a local reference to the pending exception, or null.
    pub fn exception_occurred(&self) -> jthrowable {
        // SAFETY: allowed with an exception pending; `env` is valid.
        unsafe { (self.fns().ExceptionOccurred)(self.env) }
    }

    /// `ExceptionCheck`.
    pub fn exception_check(&self) -> bool {
        // SAFETY: as above.
        unsafe { (self.fns().ExceptionCheck)(self.env) }
    }

    /// `ExceptionClear`.
    pub fn exception_clear(&self) {
        // SAFETY: as above.
        unsafe { (self.fns().ExceptionClear)(self.env) }
    }

    /// `ExceptionDescribe`: print the pending exception and its stack trace to standard error; it is cleared.
    pub fn exception_describe(&self) {
        // SAFETY: allowed with an exception pending; `env` is valid.
        unsafe { (self.fns().ExceptionDescribe)(self.env) }
    }

    /// `Throw`: make `obj` the pending exception.
    ///
    /// # Safety
    /// `obj` must be a live reference to a `Throwable`.
    pub unsafe fn throw(&self, obj: jthrowable) -> i32 {
        // SAFETY: caller contract.
        unsafe { (self.fns().Throw)(self.env, obj) }
    }

    /// `DeleteLocalRef` (null is ignored).
    ///
    /// # Safety
    /// `obj` must be null or a live local reference of this environment that is not used afterwards.
    pub unsafe fn delete_local_ref(&self, obj: jobject) {
        if !obj.is_null() {
            // SAFETY: caller contract.
            unsafe { (self.fns().DeleteLocalRef)(self.env, obj) }
        }
    }

    /// `DeleteGlobalRef` (null is ignored).
    ///
    /// # Safety
    /// `obj` must be null or a live global reference that is not used afterwards.
    pub unsafe fn delete_global_ref(&self, obj: jobject) {
        if !obj.is_null() {
            // SAFETY: caller contract.
            unsafe { (self.fns().DeleteGlobalRef)(self.env, obj) }
        }
    }

    // ---- The rule of §9.2.

    /// Run one JNI function as if no exception were pending (see the module documentation).
    ///
    /// # Safety
    /// `call` must make one JNI function call on this environment with valid arguments.
    pub unsafe fn guarded<T>(&self, call: impl FnOnce(*mut sys::JNIEnv) -> T) -> JniResult<T> {
        let old = self.exception_occurred();
        if !old.is_null() {
            self.exception_clear();
        }
        let r = call(self.env);
        let raised = self.exception_check();
        if !old.is_null() {
            if !raised {
                // SAFETY: `old` is the live local reference taken above.
                unsafe { self.throw(old) };
            }
            // SAFETY: `old` is no longer used.
            unsafe { self.delete_local_ref(old) };
        }
        if raised { Err(Raised) } else { Ok(r) }
    }

    /// `FindClass` (internal name, e.g. `java/lang/Object`). Null without an exception does not occur.
    pub fn find_class(&self, name: &CStr) -> JniResult<jclass> {
        // SAFETY: `name` is a NUL-terminated string.
        unsafe { self.guarded(|e| (self.fns().FindClass)(e, name.as_ptr())) }
    }

    /// `GetMethodID`.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn get_method_id(
        &self,
        class: jclass,
        name: &CStr,
        sig: &CStr,
    ) -> JniResult<jmethodID> {
        // SAFETY: caller contract; the strings are NUL-terminated.
        unsafe { self.guarded(|e| (self.fns().GetMethodID)(e, class, name.as_ptr(), sig.as_ptr())) }
    }

    /// `GetStaticMethodID`.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn get_static_method_id(
        &self,
        class: jclass,
        name: &CStr,
        sig: &CStr,
    ) -> JniResult<jmethodID> {
        // SAFETY: caller contract.
        unsafe {
            self.guarded(|e| (self.fns().GetStaticMethodID)(e, class, name.as_ptr(), sig.as_ptr()))
        }
    }

    /// `GetFieldID`.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn get_field_id(
        &self,
        class: jclass,
        name: &CStr,
        sig: &CStr,
    ) -> JniResult<jfieldID> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().GetFieldID)(e, class, name.as_ptr(), sig.as_ptr())) }
    }

    /// `GetStaticFieldID`.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn get_static_field_id(
        &self,
        class: jclass,
        name: &CStr,
        sig: &CStr,
    ) -> JniResult<jfieldID> {
        // SAFETY: caller contract.
        unsafe {
            self.guarded(|e| (self.fns().GetStaticFieldID)(e, class, name.as_ptr(), sig.as_ptr()))
        }
    }

    /// `GetObjectClass`.
    ///
    /// # Safety
    /// `obj` must be a live non-null reference.
    pub unsafe fn get_object_class(&self, obj: jobject) -> JniResult<jclass> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().GetObjectClass)(e, obj)) }
    }

    /// `IsSameObject`.
    ///
    /// # Safety
    /// Both must be null or live references.
    pub unsafe fn is_same_object(&self, a: jobject, b: jobject) -> JniResult<bool> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().IsSameObject)(e, a, b)) }
    }

    /// `NewGlobalRef`.
    ///
    /// # Safety
    /// `obj` must be null or a live reference.
    pub unsafe fn new_global_ref(&self, obj: jobject) -> JniResult<jobject> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().NewGlobalRef)(e, obj)) }
    }

    /// `AllocObject`: a new instance without running a constructor.
    ///
    /// # Safety
    /// `class` must be a live class reference.
    pub unsafe fn alloc_object(&self, class: jclass) -> JniResult<jobject> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().AllocObject)(e, class)) }
    }

    /// `NewObjectA`.
    ///
    /// # Safety
    /// `class` must be a live class reference, `ctor` a constructor of it, `args` match its descriptor.
    pub unsafe fn new_object(
        &self,
        class: jclass,
        ctor: jmethodID,
        args: &[jvalue],
    ) -> JniResult<jobject> {
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().NewObjectA)(e, class, ctor, args.as_ptr())) }
    }

    /// `NewStringUTF` (modified UTF-8).
    pub fn new_string_utf(&self, text: &CStr) -> JniResult<jstring> {
        // SAFETY: `text` is NUL-terminated.
        unsafe { self.guarded(|e| (self.fns().NewStringUTF)(e, text.as_ptr())) }
    }

    /// `RegisterNatives`. Returns the JNI status (0 on success).
    ///
    /// # Safety
    /// `class` must be a live class reference; every entry's name and signature must be NUL-terminated strings that
    /// outlive the call, and its function pointer must implement that method with the JNI calling convention.
    pub unsafe fn register_natives(
        &self,
        class: jclass,
        methods: &[sys::JNINativeMethod],
    ) -> JniResult<i32> {
        let n = i32::try_from(methods.len()).unwrap_or(i32::MAX);
        // SAFETY: caller contract.
        unsafe { self.guarded(|e| (self.fns().RegisterNatives)(e, class, methods.as_ptr(), n)) }
    }

    /// `CallStatic<Type>MethodA`.
    ///
    /// # Safety
    /// `class` must be a live class reference, `method` a static method of it whose descriptor returns `ret` and
    /// takes `args`.
    pub unsafe fn call_static(
        &self,
        class: jclass,
        method: jmethodID,
        ret: RetKind,
        args: &[jvalue],
    ) -> JniResult<Value> {
        let a = args.as_ptr();
        // SAFETY: caller contract.
        unsafe {
            self.guarded(|e| match ret {
                RetKind::Void => {
                    (self.fns().CallStaticVoidMethodA)(e, class, method, a);
                    Value::Void
                }
                RetKind::Boolean => {
                    Value::Boolean((self.fns().CallStaticBooleanMethodA)(e, class, method, a))
                }
                RetKind::Byte => {
                    Value::Byte((self.fns().CallStaticByteMethodA)(e, class, method, a))
                }
                RetKind::Char => {
                    Value::Char((self.fns().CallStaticCharMethodA)(e, class, method, a))
                }
                RetKind::Short => {
                    Value::Short((self.fns().CallStaticShortMethodA)(e, class, method, a))
                }
                RetKind::Int => Value::Int((self.fns().CallStaticIntMethodA)(e, class, method, a)),
                RetKind::Long => {
                    Value::Long((self.fns().CallStaticLongMethodA)(e, class, method, a))
                }
                RetKind::Float => {
                    Value::Float((self.fns().CallStaticFloatMethodA)(e, class, method, a))
                }
                RetKind::Double => {
                    Value::Double((self.fns().CallStaticDoubleMethodA)(e, class, method, a))
                }
                RetKind::Object => {
                    Value::Object((self.fns().CallStaticObjectMethodA)(e, class, method, a))
                }
            })
        }
    }

    /// `Call<Type>MethodA` (virtual dispatch).
    ///
    /// # Safety
    /// `obj` must be a live non-null reference, `method` an instance method of its class whose descriptor returns
    /// `ret` and takes `args`.
    pub unsafe fn call_method(
        &self,
        obj: jobject,
        method: jmethodID,
        ret: RetKind,
        args: &[jvalue],
    ) -> JniResult<Value> {
        let a = args.as_ptr();
        // SAFETY: caller contract.
        unsafe {
            self.guarded(|e| match ret {
                RetKind::Void => {
                    (self.fns().CallVoidMethodA)(e, obj, method, a);
                    Value::Void
                }
                RetKind::Boolean => {
                    Value::Boolean((self.fns().CallBooleanMethodA)(e, obj, method, a))
                }
                RetKind::Byte => Value::Byte((self.fns().CallByteMethodA)(e, obj, method, a)),
                RetKind::Char => Value::Char((self.fns().CallCharMethodA)(e, obj, method, a)),
                RetKind::Short => Value::Short((self.fns().CallShortMethodA)(e, obj, method, a)),
                RetKind::Int => Value::Int((self.fns().CallIntMethodA)(e, obj, method, a)),
                RetKind::Long => Value::Long((self.fns().CallLongMethodA)(e, obj, method, a)),
                RetKind::Float => Value::Float((self.fns().CallFloatMethodA)(e, obj, method, a)),
                RetKind::Double => Value::Double((self.fns().CallDoubleMethodA)(e, obj, method, a)),
                RetKind::Object => Value::Object((self.fns().CallObjectMethodA)(e, obj, method, a)),
            })
        }
    }

    /// `Class.forName(name, false, null)`: the class from the boot loader, **not** initialised (spec §6.1 rule 5;
    /// JNI `FindClass` would initialise it). `name` is the binary name with dots.
    pub fn boot_class_uninitialised(&self, name: &CStr) -> JniResult<jclass> {
        let class_class = self.find_class(c"java/lang/Class")?;
        // SAFETY: `class_class` is the live local reference just obtained; the descriptor matches the arguments.
        unsafe {
            let r = self
                .get_static_method_id(
                    class_class,
                    c"forName",
                    c"(Ljava/lang/String;ZLjava/lang/ClassLoader;)Ljava/lang/Class;",
                )
                .and_then(|m| {
                    let s = self.new_string_utf(name)?;
                    let args = [
                        jvalue { l: s },
                        jvalue { z: false },
                        jvalue { l: ptr::null_mut() },
                    ];
                    let r = self.call_static(class_class, m, RetKind::Object, &args);
                    self.delete_local_ref(s);
                    r
                });
            self.delete_local_ref(class_class);
            match r? {
                Value::Object(c) => Ok(c),
                _ => Ok(ptr::null_mut()),
            }
        }
    }
}
