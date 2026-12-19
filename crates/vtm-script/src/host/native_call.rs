//! The behaviour every bound native must have.
//!
//! * A native always returns to Java normally. [`guarded`] runs the engine side of a native: a failure it reports
//!   (`Err`) or a panic is caught, logged, and turned into the zero value of the native's return type ([`JniZero`]),
//!   so nothing unwinds through the Java frames and neither the VM nor the process ends.
//! * A native never raises a Java exception of its own: [`guarded`] makes no JNI call, so it neither raises nor
//!   clears one. An exception raised by a JNI call the native made stays pending and is thrown in Java at the call
//!   site.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::sys::{jboolean, jbyte, jchar, jdouble, jfloat, jint, jlong, jobject, jshort};

use super::env::RetKind;

/// A JNI return type and its zero value (0, 0.0, `false`, `null`; nothing for `void`).
pub trait JniZero: Copy {
    /// The zero value.
    const ZERO: Self;
    /// The descriptor return kind of this type.
    const KIND: RetKind;
}

macro_rules! zero {
    ($($t:ty = $z:expr, $k:ident;)*) => {
        $(impl JniZero for $t {
            const ZERO: Self = $z;
            const KIND: RetKind = RetKind::$k;
        })*
    };
}

zero! {
    () = (), Void;
    jboolean = false, Boolean;
    jbyte = 0, Byte;
    jchar = 0, Char;
    jshort = 0, Short;
    jint = 0, Int;
    jlong = 0, Long;
    jfloat = 0.0, Float;
    jdouble = 0.0, Double;
    jobject = std::ptr::null_mut(), Object;
}

fn panic_text(p: &(dyn Any + Send)) -> &str {
    p.downcast_ref::<&str>()
        .copied()
        .or_else(|| p.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// Run the engine side of the native `what` (for the log, e.g. `class.method(descriptor)`) and return its result.
/// An `Err` (invalid argument, failed lookup, ...) or a panic is logged and gives [`JniZero::ZERO`].
/// A native whose own spec defines another result for a failure returns that result as `Ok`.
pub fn guarded<R: JniZero, E: std::fmt::Display>(
    what: &dyn std::fmt::Display,
    engine: impl FnOnce() -> Result<R, E>,
) -> R {
    match catch_unwind(AssertUnwindSafe(engine)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            log::error!("native {what} failed: {e}; returning the zero value");
            R::ZERO
        }
        Err(p) => {
            log::error!(
                "native {what} panicked: {}; returning the zero value",
                panic_text(p.as_ref())
            );
            R::ZERO
        }
    }
}
