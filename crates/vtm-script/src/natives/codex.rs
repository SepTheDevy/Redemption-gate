//! The natives of `Codex`, `CodexSystem` and `CodexConsole` that the script host
//! does not implement itself: 65 of the group's 73. The other 8 (`SetTimer`, `KillTimer`, `KillAllTimers`,
//! `CaptureThing`, `ReleaseThing`, `GetClassThing`, `GetChronicleScript`, `Spawn`) are the host's
//! ([`crate::bridge::natives`]).
//!
//! The game systems these natives forward to are declared as service traits in `vtm-game` (`services::codex`), which
//! depends on this crate; this crate cannot name them. The natives therefore call a [`CodexPort`] port: one method
//! per native, in Rust types. `vtm-game` implements the port over its services (the spec's rules live there) and
//! installs it with [`install`].
//!
//! Each native here only converts values: a `String` argument becomes its modified-UTF-8 bytes (`None` for `null`),
//! a `String` result a new Java string, a `float[]` result a new array; booleans, `int` and `float` pass unchanged.
//! The port runs through [`crate::host::guarded`] (jvm_host §8.3): without an installed port, or when the port
//! panics, the native returns the zero value of its return type and nothing unwinds into Java. The port is taken out
//! of its slot before the call, so a native called again from inside (a script event raised by the call, contract
//! §6.5) reaches it too. Every call is noted for [`crate::bridge::record`] with its arguments and result.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_void};
use std::fmt::Write as _;
use std::rc::Rc;

use jni::sys::{self, jboolean, jfloat, jint, jobject, jstring};

use crate::bridge::record::{self, Call, Receiver, Typed, Val};
use crate::events::host::with_current;
use crate::host::classes::NativeDecl;
use crate::host::{Jni, JniZero, guarded};

/// A `String` argument: its modified-UTF-8 bytes, `None` for `null`.
pub type Text<'a> = Option<&'a [u8]>;

/// The 65 natives as the engine implements them (spec sections in brackets). Instance natives of `Codex` ignore
/// their receiver; the ones acting for a script take its instance id first. Methods take `&self`: a call can
/// raise script events that call natives again, so an implementation keeps its state behind interior
/// mutability and must not hold a borrow across a call into a service that may re-enter.
pub trait CodexPort {
    // ---- Codex, static
    /// `AIGetMainFlags()`.
    fn ai_get_main_flags(&self) -> i32;
    /// `AISetMainFlags(mask)`: the word before the call.
    fn ai_set_main_flags(&self, mask: i32) -> i32;
    /// `AIClearMainFlags(mask)`: the word before the call.
    fn ai_clear_main_flags(&self, mask: i32) -> i32;
    /// `IsActorGuid(thing)`.
    fn is_actor_guid(&self, thing: i32) -> bool;
    /// `IsPlayerGuid(thing)`.
    fn is_player_guid(&self, thing: i32) -> bool;
    /// `IsItemGuid(thing)`.
    fn is_item_guid(&self, thing: i32) -> bool;
    /// `IsWeaponGuid(thing)`.
    fn is_weapon_guid(&self, thing: i32) -> bool;
    /// `IsArmorGuid(thing)`.
    fn is_armor_guid(&self, thing: i32) -> bool;
    /// `IsRegionGuid(thing)`.
    fn is_region_guid(&self, thing: i32) -> bool;
    /// `IsPropGuid(thing)`.
    fn is_prop_guid(&self, thing: i32) -> bool;
    /// `NetIsConnected()`.
    fn net_is_connected(&self) -> bool;
    /// `NetIsServer()`.
    fn net_is_server(&self) -> bool;
    /// `NetIsClient()`.
    fn net_is_client(&self) -> bool;
    /// `NetIsNoAutoConversations()`.
    fn net_is_no_auto_conversations(&self) -> bool;
    /// `NetIsNoAutoAdvance()`.
    fn net_is_no_auto_advance(&self) -> bool;
    /// `GetLocalizedString(key)`.
    fn get_localized_string(&self, key: Text) -> Vec<u8>;
    /// `FormatNLS(key, tokens)`.
    fn format_nls(&self, key: Text, tokens: Text) -> Vec<u8>;
    /// `MessageAddUser(key, output, lifetimeMs, repeats, periodMs)`.
    fn message_add_user(
        &self,
        key: Text,
        output: i32,
        lifetime_ms: i32,
        repeats: i32,
        period_ms: i32,
    ) -> i32;
    /// `MessageAddSystem(systemId, output, lifetimeMs, repeats, periodMs)`.
    fn message_add_system(
        &self,
        system_id: i32,
        output: i32,
        lifetime_ms: i32,
        repeats: i32,
        period_ms: i32,
    ) -> i32;
    /// `MessageRemoveByGuid(n)`.
    fn message_remove_by_guid(&self, serial: i32);
    /// `MessageRemoveByStringId(key)`.
    fn message_remove_by_string_id(&self, key: Text);
    /// `MessageRemoveBySystemId(n)`.
    fn message_remove_by_system_id(&self, system_id: i32);
    /// `MaterialSetFrame(material, frame)`.
    fn material_set_frame(&self, material: Text, frame: i32);
    /// `MaterialPageFlip(material, intervalMs)`.
    fn material_page_flip(&self, material: Text, interval_ms: i32);
    /// `MaterialFlicker(material, style)`.
    fn material_flicker(&self, material: Text, style: i32);
    /// `MaterialGlowRamp(material, style)`.
    fn material_glow_ramp(&self, material: Text, style: i32);
    /// `MaterialSlide(material, u, v, layer)`.
    fn material_slide(&self, material: Text, u_per_s: f32, v_per_s: f32, layer: i32);
    /// `MaterialPlayback(material, video, preload, loop, show)`.
    fn material_playback(
        &self,
        material: Text,
        video: Text,
        preload: bool,
        looped: bool,
        show: bool,
    );
    /// `EnableLightStyle(style)`.
    fn enable_light_style(&self, style: i32);
    /// `DisableLightStyle(style)`.
    fn disable_light_style(&self, style: i32);
    /// `GetWeatherEffect()`.
    fn get_weather_effect(&self) -> Vec<u8>;
    /// `SetWeatherEffect(name)`.
    fn set_weather_effect(&self, name: Text);
    /// `PreloadModel(model)`.
    fn preload_model(&self, model: Text) -> bool;
    /// `PreloadTemplate(template)`.
    fn preload_template(&self, template: Text) -> bool;

    // ---- Codex, instance
    /// `ExecuteConversation(id, name, file, flags, starter, npc)`.
    #[allow(clippy::too_many_arguments)]
    fn execute_conversation(
        &self,
        id: i32,
        name: Text,
        file: Text,
        flags: i32,
        starter: i32,
        npc: i32,
    ) -> bool;
    /// `BeginConversation(id, flags, starter)`.
    fn begin_conversation(&self, id: i32, flags: i32, starter: i32) -> bool;
    /// `EndConversation(id, flags, starter)`.
    fn end_conversation(&self, id: i32, flags: i32, starter: i32) -> bool;
    /// `AddBuySell(id, file, keeper, titleKey, flags, buyRate, sellRate, buyMask)`.
    #[allow(clippy::too_many_arguments)]
    fn add_buy_sell(
        &self,
        id: i32,
        file: Text,
        keeper: i32,
        title_key: Text,
        flags: i32,
        buy_rate: f32,
        sell_rate: f32,
        buy_mask: i32,
    ) -> bool;
    /// `ExecuteBuySell(id, keeper, customer, flags)`.
    fn execute_buy_sell(&self, id: i32, keeper: i32, customer: i32, flags: i32) -> bool;
    /// `BeginBuySell(id, flags)`.
    fn begin_buy_sell(&self, id: i32, flags: i32) -> bool;
    /// `EndBuySell(id, flags)`.
    fn end_buy_sell(&self, id: i32, flags: i32) -> bool;
    /// `RefillAllBuySells()`.
    fn refill_all_buy_sells(&self);
    /// `ExecuteText(id, reader, item, textName)`.
    fn execute_text(&self, id: i32, reader: i32, item: i32, text_name: Text) -> bool;
    /// `PlayVideo(id, file, param)`.
    fn play_video(&self, id: i32, file: Text, param: i32) -> bool;
    /// `BeginCutscene(viewer, unused)`.
    fn begin_cutscene(&self, viewer: i32, unused: i32);
    /// `EndCutscene(viewer, unused)`.
    fn end_cutscene(&self, viewer: i32, unused: i32);
    /// `DisplayFloatText(thing, key, size, maxLines, x, lifetimeMs, fadeInMs, fadeOutMs, y)`.
    #[allow(clippy::too_many_arguments)]
    fn display_float_text(
        &self,
        thing: i32,
        key: Text,
        size: i32,
        max_lines: i32,
        x: i32,
        lifetime_ms: i32,
        fade_in_ms: i32,
        fade_out_ms: i32,
        y: i32,
    );
    /// `ClearAllFloatTexts(unused)`.
    fn clear_all_float_texts(&self, unused: i32);

    // ---- CodexSystem
    /// `GetGameTime()`.
    fn get_game_time(&self) -> i32;
    /// `GetPlatformDate()`: `None` gives `null`.
    fn get_platform_date(&self) -> Option<[f32; 3]>;
    /// `GetPlatformTime()`: `None` gives `null`.
    fn get_platform_time(&self) -> Option<[f32; 3]>;
    /// `GetTimeScale()`.
    fn get_time_scale(&self) -> f32;
    /// `SetTimeScale(scale)`: the previous scale.
    fn set_time_scale(&self, scale: f32) -> f32;
    /// `GetInventoryPaneState()`.
    fn get_inventory_pane_state(&self) -> bool;
    /// `SetInventoryPaneState(open)`: the previous state.
    fn set_inventory_pane_state(&self, open: bool) -> bool;
    /// `GetCharacterPaneState()`.
    fn get_character_pane_state(&self) -> bool;
    /// `SetCharacterPaneState(open)`: the previous state.
    fn set_character_pane_state(&self, open: bool) -> bool;
    /// `GetStatusPaneState()`.
    fn get_status_pane_state(&self) -> bool;
    /// `SetStatusPaneState(open)`: the previous state.
    fn set_status_pane_state(&self, open: bool) -> bool;
    /// `MessageBox(text)`.
    fn message_box(&self, text: Text) -> bool;

    // ---- CodexConsole
    /// `Print(client, flags, text, color)`.
    fn print(&self, client: i32, flags: i32, text: Text, color: i32);
    /// `PrintNLS(client, flags, key, color)`.
    fn print_nls(&self, client: i32, flags: i32, key: Text, color: i32);
    /// `PrintFormatNLS(client, flags, key, tokens, color)`.
    fn print_format_nls(&self, client: i32, flags: i32, key: Text, tokens: Text, color: i32);
    /// `Clear(client, flags)`.
    fn clear(&self, client: i32, flags: i32);
    /// `Execute(line)`.
    fn execute(&self, line: Text) -> bool;
}

thread_local! {
    /// The port of this thread (the engine's main thread makes every JNI call, jvm_host §12).
    static PORT: RefCell<Option<Rc<dyn CodexPort>>> = const { RefCell::new(None) };
}

/// Install the port the natives call on this thread; returns the one it replaces.
pub fn install(port: Rc<dyn CodexPort>) -> Option<Rc<dyn CodexPort>> {
    PORT.with(|p| p.borrow_mut().replace(port))
}

/// Remove the port of this thread (the natives then return their zero values).
pub fn uninstall() -> Option<Rc<dyn CodexPort>> {
    PORT.with(|p| p.borrow_mut().take())
}

fn port() -> Option<Rc<dyn CodexPort>> {
    PORT.with(|p| p.borrow().clone())
}

// ---------------------------------------------------------------------------------------------------------------------
// Value conversion.

/// How a native's result is written in the call record.
trait Shown {
    fn shown(&self) -> String;
    fn val(&self) -> Val;
}

impl Shown for () {
    fn shown(&self) -> String {
        "void".into()
    }
    fn val(&self) -> Val {
        Val::Void
    }
}

impl Shown for bool {
    fn shown(&self) -> String {
        self.to_string()
    }
    fn val(&self) -> Val {
        Val::Bool(*self)
    }
}

impl Shown for i32 {
    fn shown(&self) -> String {
        self.to_string()
    }
    fn val(&self) -> Val {
        Val::Int(*self)
    }
}

impl Shown for f32 {
    fn shown(&self) -> String {
        self.to_string()
    }
    fn val(&self) -> Val {
        Val::Float(*self)
    }
}

impl Shown for Vec<u8> {
    fn shown(&self) -> String {
        format!("{:?}", String::from_utf8_lossy(self))
    }
    fn val(&self) -> Val {
        Val::bytes(Some(self))
    }
}

impl Shown for Option<[f32; 3]> {
    fn shown(&self) -> String {
        self.map_or_else(|| "null".into(), |v| format!("{v:?}"))
    }
    fn val(&self) -> Val {
        Val::Floats(self.map(|v| v.to_vec()))
    }
}

/// An argument as written in the call record.
fn shown_val(v: &Val) -> String {
    match v {
        Val::Int(i) => format!("{i:?}"),
        Val::Float(f) => format!("{f:?}"),
        Val::Bool(b) => format!("{b:?}"),
        Val::Str(Some(s)) => format!("{s:?}"),
        Val::Str(None) | Val::Floats(None) | Val::Object(false) => "null".into(),
        Val::Floats(Some(v)) => format!("{v:?}"),
        Val::Object(true) => "object".into(),
        Val::Void => "void".into(),
    }
}

/// An argument's typed record form.
trait ToVal {
    fn to_val(&self) -> Val;
}

impl ToVal for jint {
    fn to_val(&self) -> Val {
        Val::Int(*self)
    }
}

impl ToVal for jfloat {
    fn to_val(&self) -> Val {
        Val::Float(*self)
    }
}

impl ToVal for jboolean {
    fn to_val(&self) -> Val {
        Val::Bool(*self)
    }
}

impl ToVal for Option<Vec<u8>> {
    fn to_val(&self) -> Val {
        Val::bytes(self.as_deref())
    }
}

macro_rules! vals {
    ($($a:expr),*) => {
        vec![$(ToVal::to_val(&$a)),*]
    };
}

/// The modified-UTF-8 bytes of a `String` argument; `None` for `null` (or when the VM cannot give them).
///
/// # Safety
/// `env` must be the live environment of this thread, `s` null or a live `java.lang.String` reference.
unsafe fn text(env: *mut sys::JNIEnv, s: jstring) -> Option<Vec<u8>> {
    if s.is_null() || env.is_null() {
        return None;
    }
    // SAFETY: caller contract; the chars are released below and not used afterwards.
    unsafe {
        let jni = Jni::from_raw(env);
        let chars = jni
            .guarded(|e| ((**e).v1_2.GetStringUTFChars)(e, s, std::ptr::null_mut()))
            .ok()
            .filter(|c| !c.is_null())?;
        let bytes = CStr::from_ptr(chars).to_bytes().to_vec();
        ((**env).v1_2.ReleaseStringUTFChars)(env, s, chars);
        Some(bytes)
    }
}

/// The modified UTF-8 form of engine bytes for `NewStringUTF`. Valid UTF-8 is re-encoded exactly (NUL as `C0 80`,
/// supplementary characters as surrogate pairs); a byte that is not part of valid UTF-8 becomes U+FFFD
/// (jvm_host §10.2 leaves such bytes open; this keeps `NewStringUTF` well-defined).
pub fn modified_utf8(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        match unit {
            1..=0x7f => out.push(unit as u8),
            0 | 0x80..=0x7ff => {
                out.push(0xc0 | (unit >> 6) as u8);
                out.push(0x80 | (unit & 0x3f) as u8);
            }
            _ => {
                out.push(0xe0 | (unit >> 12) as u8);
                out.push(0x80 | ((unit >> 6) & 0x3f) as u8);
                out.push(0x80 | (unit & 0x3f) as u8);
            }
        }
    }
    out
}

/// A new Java string (local reference); null when it cannot be made.
fn java_string(jni: &Jni, bytes: &[u8]) -> jstring {
    CString::new(modified_utf8(bytes))
        .ok()
        .and_then(|c| jni.new_string_utf(&c).ok())
        .unwrap_or(std::ptr::null_mut())
}

/// A new `float[3]` (local reference); null for `None` or when it cannot be made.
fn java_floats(jni: &Jni, v: Option<[f32; 3]>) -> jobject {
    let Some(v) = v else {
        return std::ptr::null_mut();
    };
    // SAFETY: plain JNI calls on the live environment with valid arguments; `v` outlives the copy.
    unsafe {
        let Some(array) = jni
            .guarded(|e| ((**e).v1_2.NewFloatArray)(e, 3))
            .ok()
            .filter(|a| !a.is_null())
        else {
            return std::ptr::null_mut();
        };
        if jni
            .guarded(|e| ((**e).v1_2.SetFloatArrayRegion)(e, array, 0, 3, v.as_ptr()))
            .is_err()
        {
            jni.delete_local_ref(array);
            return std::ptr::null_mut();
        }
        array
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The call path shared by every native.

/// Run `call` on the installed port, convert its value with `out`, and note the call.
fn run<V: Shown, R: JniZero>(
    env: *mut sys::JNIEnv,
    this: jobject,
    instance: bool,
    native: &'static str,
    args: impl FnOnce() -> Vec<Val>,
    call: impl FnOnce(&dyn CodexPort) -> V,
    out: impl FnOnce(&Jni, V) -> R,
) -> R {
    let mut shown = None;
    let mut ret = None;
    let typed = record::typed_on();
    let args = (typed || record::is_on()).then(args);
    let r = guarded(&native, || {
        let p = port().ok_or("no codex services installed")?;
        let v = call(&*p);
        shown = Some(v.shown());
        ret = Some(v.val());
        // SAFETY: `env` is the environment the VM passed to the native.
        let jni = unsafe { Jni::from_raw(env) };
        Ok::<R, &str>(out(&jni, v))
    });
    if typed || record::is_on() {
        let receiver = if instance {
            // SAFETY: `env` is the native's environment; `this` its receiver, a `Codex` object.
            let id = with_current(|h| unsafe { h.handles.guid_of(&Jni::from_raw(env), this) })
                .unwrap_or(0);
            Receiver::Script(id)
        } else {
            Receiver::Static
        };
        let args = args.unwrap_or_default();
        if typed {
            let (class, method) = native.split_once('.').unwrap_or(("Codex", native));
            let class = match class {
                "CodexSystem" => "CodexSystem",
                "CodexConsole" => "CodexConsole",
                _ => "Codex",
            };
            record::note_typed(Typed {
                class,
                method: method.to_owned(),
                descriptor: String::new(),
                receiver,
                args: args.clone(),
                ret: ret.clone().unwrap_or(Val::Void),
                names: None,
            });
        }
        let mut detail = args.iter().map(shown_val).collect::<Vec<_>>().join(" ");
        let _ = write!(
            detail,
            " -> {}",
            shown.unwrap_or_else(|| "(no result)".into())
        );
        record::note(Call {
            native: native.to_owned(),
            receiver,
            detail,
        });
    }
    r
}

fn same<T>(_: &Jni, v: T) -> T {
    v
}

fn void(_: &Jni, _: ()) {}

fn string_out(jni: &Jni, v: Vec<u8>) -> jstring {
    java_string(jni, &v)
}

fn floats_out(jni: &Jni, v: Option<[f32; 3]>) -> jobject {
    java_floats(jni, v)
}

type Env = *mut sys::JNIEnv;

/// Static natives: no arguments beyond `int`s and `float`s, or the declared ones.
macro_rules! static_fn {
    ($fname:ident, $native:literal, ($($a:ident: $t:ty),*) -> $r:ty, $method:ident, $out:expr) => {
        extern "system" fn $fname(env: Env, _class: jobject $(, $a: $t)*) -> $r {
            run(
                env,
                std::ptr::null_mut(),
                false,
                $native,
                || vals![$($a),*],
                |p| p.$method($($a),*),
                $out,
            )
        }
    };
}

/// Instance natives of `Codex` whose arguments are `int`s and `float`s.
macro_rules! instance_fn {
    ($fname:ident, $native:literal, ($($a:ident: $t:ty),*) -> $r:ty, $method:ident, $out:expr) => {
        extern "system" fn $fname(env: Env, this: jobject $(, $a: $t)*) -> $r {
            run(
                env,
                this,
                true,
                $native,
                || vals![$($a),*],
                |p| p.$method($($a),*),
                $out,
            )
        }
    };
}

// ---- Codex, static, numeric arguments
static_fn!(ai_get_main_flags, "Codex.AIGetMainFlags", () -> jint, ai_get_main_flags, same);
static_fn!(ai_set_main_flags, "Codex.AISetMainFlags", (mask: jint) -> jint, ai_set_main_flags, same);
static_fn!(ai_clear_main_flags, "Codex.AIClearMainFlags", (mask: jint) -> jint, ai_clear_main_flags, same);
static_fn!(is_actor_guid, "Codex.IsActorGuid", (thing: jint) -> jboolean, is_actor_guid, same);
static_fn!(is_player_guid, "Codex.IsPlayerGuid", (thing: jint) -> jboolean, is_player_guid, same);
static_fn!(is_item_guid, "Codex.IsItemGuid", (thing: jint) -> jboolean, is_item_guid, same);
static_fn!(is_weapon_guid, "Codex.IsWeaponGuid", (thing: jint) -> jboolean, is_weapon_guid, same);
static_fn!(is_armor_guid, "Codex.IsArmorGuid", (thing: jint) -> jboolean, is_armor_guid, same);
static_fn!(is_region_guid, "Codex.IsRegionGuid", (thing: jint) -> jboolean, is_region_guid, same);
static_fn!(is_prop_guid, "Codex.IsPropGuid", (thing: jint) -> jboolean, is_prop_guid, same);
static_fn!(net_is_connected, "Codex.NetIsConnected", () -> jboolean, net_is_connected, same);
static_fn!(net_is_server, "Codex.NetIsServer", () -> jboolean, net_is_server, same);
static_fn!(net_is_client, "Codex.NetIsClient", () -> jboolean, net_is_client, same);
static_fn!(
    net_is_no_auto_conversations,
    "Codex.NetIsNoAutoConversations",
    () -> jboolean,
    net_is_no_auto_conversations,
    same
);
static_fn!(net_is_no_auto_advance, "Codex.NetIsNoAutoAdvance", () -> jboolean, net_is_no_auto_advance, same);
static_fn!(
    message_add_system,
    "Codex.MessageAddSystem",
    (system_id: jint, output: jint, lifetime: jint, repeats: jint, period: jint) -> jint,
    message_add_system,
    same
);
static_fn!(message_remove_by_guid, "Codex.MessageRemoveByGuid", (serial: jint) -> (), message_remove_by_guid, void);
static_fn!(
    message_remove_by_system_id,
    "Codex.MessageRemoveBySystemId",
    (system_id: jint) -> (),
    message_remove_by_system_id,
    void
);
static_fn!(enable_light_style, "Codex.EnableLightStyle", (style: jint) -> (), enable_light_style, void);
static_fn!(disable_light_style, "Codex.DisableLightStyle", (style: jint) -> (), disable_light_style, void);
static_fn!(get_weather_effect, "Codex.GetWeatherEffect", () -> jstring, get_weather_effect, string_out);

// ---- Codex, instance, numeric arguments
instance_fn!(
    begin_conversation,
    "Codex.BeginConversation",
    (id: jint, flags: jint, starter: jint) -> jboolean,
    begin_conversation,
    same
);
instance_fn!(
    end_conversation,
    "Codex.EndConversation",
    (id: jint, flags: jint, starter: jint) -> jboolean,
    end_conversation,
    same
);
instance_fn!(
    execute_buy_sell,
    "Codex.ExecuteBuySell",
    (id: jint, keeper: jint, customer: jint, flags: jint) -> jboolean,
    execute_buy_sell,
    same
);
instance_fn!(begin_buy_sell, "Codex.BeginBuySell", (id: jint, flags: jint) -> jboolean, begin_buy_sell, same);
instance_fn!(end_buy_sell, "Codex.EndBuySell", (id: jint, flags: jint) -> jboolean, end_buy_sell, same);
instance_fn!(refill_all_buy_sells, "Codex.RefillAllBuySells", () -> (), refill_all_buy_sells, void);
instance_fn!(begin_cutscene, "Codex.BeginCutscene", (viewer: jint, unused: jint) -> (), begin_cutscene, void);
instance_fn!(end_cutscene, "Codex.EndCutscene", (viewer: jint, unused: jint) -> (), end_cutscene, void);
instance_fn!(
    clear_all_float_texts,
    "Codex.ClearAllFloatTexts",
    (unused: jint) -> (),
    clear_all_float_texts,
    void
);

// ---- CodexSystem
static_fn!(get_game_time, "CodexSystem.GetGameTime", () -> jint, get_game_time, same);
static_fn!(get_platform_date, "CodexSystem.GetPlatformDate", () -> jobject, get_platform_date, floats_out);
static_fn!(get_platform_time, "CodexSystem.GetPlatformTime", () -> jobject, get_platform_time, floats_out);
static_fn!(get_time_scale, "CodexSystem.GetTimeScale", () -> jfloat, get_time_scale, same);
static_fn!(set_time_scale, "CodexSystem.SetTimeScale", (scale: jfloat) -> jfloat, set_time_scale, same);
static_fn!(
    get_inventory_pane_state,
    "CodexSystem.GetInventoryPaneState",
    () -> jboolean,
    get_inventory_pane_state,
    same
);
static_fn!(
    set_inventory_pane_state,
    "CodexSystem.SetInventoryPaneState",
    (open: jboolean) -> jboolean,
    set_inventory_pane_state,
    same
);
static_fn!(
    get_character_pane_state,
    "CodexSystem.GetCharacterPaneState",
    () -> jboolean,
    get_character_pane_state,
    same
);
static_fn!(
    set_character_pane_state,
    "CodexSystem.SetCharacterPaneState",
    (open: jboolean) -> jboolean,
    set_character_pane_state,
    same
);
static_fn!(get_status_pane_state, "CodexSystem.GetStatusPaneState", () -> jboolean, get_status_pane_state, same);
static_fn!(
    set_status_pane_state,
    "CodexSystem.SetStatusPaneState",
    (open: jboolean) -> jboolean,
    set_status_pane_state,
    same
);

// ---- CodexConsole, numeric arguments
static_fn!(clear, "CodexConsole.Clear", (client: jint, flags: jint) -> (), clear, void);

// ---- Natives with String arguments (decoded before the call).

extern "system" fn get_localized_string(env: Env, _class: jobject, key: jstring) -> jstring {
    // SAFETY: `key` is the native's String argument.
    let key = unsafe { text(env, key) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.GetLocalizedString",
        || vals![key],
        |p| p.get_localized_string(key.as_deref()),
        string_out,
    )
}

extern "system" fn format_nls(env: Env, _class: jobject, key: jstring, tokens: jstring) -> jstring {
    // SAFETY: String arguments of the native.
    let (key, tokens) = unsafe { (text(env, key), text(env, tokens)) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.FormatNLS",
        || vals![key, tokens],
        |p| p.format_nls(key.as_deref(), tokens.as_deref()),
        string_out,
    )
}

extern "system" fn message_add_user(
    env: Env,
    _class: jobject,
    key: jstring,
    output: jint,
    lifetime: jint,
    repeats: jint,
    period: jint,
) -> jint {
    // SAFETY: String argument of the native.
    let key = unsafe { text(env, key) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.MessageAddUser",
        || vals![key, output, lifetime, repeats, period],
        |p| p.message_add_user(key.as_deref(), output, lifetime, repeats, period),
        same,
    )
}

extern "system" fn message_remove_by_string_id(env: Env, _class: jobject, key: jstring) {
    // SAFETY: String argument of the native.
    let key = unsafe { text(env, key) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.MessageRemoveByStringId",
        || vals![key],
        |p| p.message_remove_by_string_id(key.as_deref()),
        void,
    )
}

/// The four material natives of the form `(String material, int value)`.
macro_rules! material_int_fn {
    ($fname:ident, $native:literal, $method:ident) => {
        extern "system" fn $fname(env: Env, _class: jobject, material: jstring, value: jint) {
            // SAFETY: String argument of the native.
            let material = unsafe { text(env, material) };
            run(
                env,
                std::ptr::null_mut(),
                false,
                $native,
                || vals![material, value],
                |p| p.$method(material.as_deref(), value),
                void,
            )
        }
    };
}

material_int_fn!(
    material_set_frame,
    "Codex.MaterialSetFrame",
    material_set_frame
);
material_int_fn!(
    material_page_flip,
    "Codex.MaterialPageFlip",
    material_page_flip
);
material_int_fn!(material_flicker, "Codex.MaterialFlicker", material_flicker);
material_int_fn!(
    material_glow_ramp,
    "Codex.MaterialGlowRamp",
    material_glow_ramp
);

extern "system" fn material_slide(
    env: Env,
    _class: jobject,
    material: jstring,
    u: jfloat,
    v: jfloat,
    layer: jint,
) {
    // SAFETY: String argument of the native.
    let material = unsafe { text(env, material) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.MaterialSlide",
        || vals![material, u, v, layer],
        |p| p.material_slide(material.as_deref(), u, v, layer),
        void,
    )
}

extern "system" fn material_playback(
    env: Env,
    _class: jobject,
    material: jstring,
    video: jstring,
    preload: jboolean,
    looped: jboolean,
    show: jboolean,
) {
    // SAFETY: String arguments of the native.
    let (material, video) = unsafe { (text(env, material), text(env, video)) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.MaterialPlayback",
        || vals![material, video, preload, looped, show],
        |p| p.material_playback(material.as_deref(), video.as_deref(), preload, looped, show),
        void,
    )
}

extern "system" fn set_weather_effect(env: Env, _class: jobject, name: jstring) {
    // SAFETY: String argument of the native.
    let name = unsafe { text(env, name) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "Codex.SetWeatherEffect",
        || vals![name],
        |p| p.set_weather_effect(name.as_deref()),
        void,
    )
}

/// The static natives of the form `boolean f(String)`.
macro_rules! static_text_bool_fn {
    ($fname:ident, $native:literal, $method:ident) => {
        extern "system" fn $fname(env: Env, _class: jobject, s: jstring) -> jboolean {
            // SAFETY: String argument of the native.
            let s = unsafe { text(env, s) };
            run(
                env,
                std::ptr::null_mut(),
                false,
                $native,
                || vals![s],
                |p| p.$method(s.as_deref()),
                same,
            )
        }
    };
}

static_text_bool_fn!(preload_model, "Codex.PreloadModel", preload_model);
static_text_bool_fn!(preload_template, "Codex.PreloadTemplate", preload_template);
static_text_bool_fn!(message_box, "CodexSystem.MessageBox", message_box);
static_text_bool_fn!(execute, "CodexConsole.Execute", execute);

#[allow(clippy::too_many_arguments)]
extern "system" fn execute_conversation(
    env: Env,
    this: jobject,
    id: jint,
    name: jstring,
    file: jstring,
    flags: jint,
    starter: jint,
    npc: jint,
) -> jboolean {
    // SAFETY: String arguments of the native.
    let (name, file) = unsafe { (text(env, name), text(env, file)) };
    run(
        env,
        this,
        true,
        "Codex.ExecuteConversation",
        || vals![id, name, file, flags, starter, npc],
        |p| p.execute_conversation(id, name.as_deref(), file.as_deref(), flags, starter, npc),
        same,
    )
}

#[allow(clippy::too_many_arguments)]
extern "system" fn add_buy_sell(
    env: Env,
    this: jobject,
    id: jint,
    file: jstring,
    keeper: jint,
    title_key: jstring,
    flags: jint,
    buy_rate: jfloat,
    sell_rate: jfloat,
    buy_mask: jint,
) -> jboolean {
    // SAFETY: String arguments of the native.
    let (file, title_key) = unsafe { (text(env, file), text(env, title_key)) };
    run(
        env,
        this,
        true,
        "Codex.AddBuySell",
        || {
            vals![
                id, file, keeper, title_key, flags, buy_rate, sell_rate, buy_mask
            ]
        },
        |p| {
            p.add_buy_sell(
                id,
                file.as_deref(),
                keeper,
                title_key.as_deref(),
                flags,
                buy_rate,
                sell_rate,
                buy_mask,
            )
        },
        same,
    )
}

extern "system" fn execute_text(
    env: Env,
    this: jobject,
    id: jint,
    reader: jint,
    item: jint,
    text_name: jstring,
) -> jboolean {
    // SAFETY: String argument of the native.
    let text_name = unsafe { text(env, text_name) };
    run(
        env,
        this,
        true,
        "Codex.ExecuteText",
        || vals![id, reader, item, text_name],
        |p| p.execute_text(id, reader, item, text_name.as_deref()),
        same,
    )
}

extern "system" fn play_video(
    env: Env,
    this: jobject,
    id: jint,
    file: jstring,
    param: jint,
) -> jboolean {
    // SAFETY: String argument of the native.
    let file = unsafe { text(env, file) };
    run(
        env,
        this,
        true,
        "Codex.PlayVideo",
        || vals![id, file, param],
        |p| p.play_video(id, file.as_deref(), param),
        same,
    )
}

#[allow(clippy::too_many_arguments)]
extern "system" fn display_float_text(
    env: Env,
    this: jobject,
    thing: jint,
    key: jstring,
    size: jint,
    max_lines: jint,
    x: jint,
    lifetime: jint,
    fade_in: jint,
    fade_out: jint,
    y: jint,
) {
    // SAFETY: String argument of the native.
    let key = unsafe { text(env, key) };
    run(
        env,
        this,
        true,
        "Codex.DisplayFloatText",
        || {
            vals![
                thing, key, size, max_lines, x, lifetime, fade_in, fade_out, y
            ]
        },
        |p| {
            p.display_float_text(
                thing,
                key.as_deref(),
                size,
                max_lines,
                x,
                lifetime,
                fade_in,
                fade_out,
                y,
            )
        },
        void,
    )
}

/// `Print` and `PrintNLS`: `(int client, int flags, String s, int color)`.
macro_rules! console_print_fn {
    ($fname:ident, $native:literal, $method:ident) => {
        extern "system" fn $fname(
            env: Env,
            _class: jobject,
            client: jint,
            flags: jint,
            s: jstring,
            color: jint,
        ) {
            // SAFETY: String argument of the native.
            let s = unsafe { text(env, s) };
            run(
                env,
                std::ptr::null_mut(),
                false,
                $native,
                || vals![client, flags, s, color],
                |p| p.$method(client, flags, s.as_deref(), color),
                void,
            )
        }
    };
}

console_print_fn!(print, "CodexConsole.Print", print);
console_print_fn!(print_nls, "CodexConsole.PrintNLS", print_nls);

extern "system" fn print_format_nls(
    env: Env,
    _class: jobject,
    client: jint,
    flags: jint,
    key: jstring,
    tokens: jstring,
    color: jint,
) {
    // SAFETY: String arguments of the native.
    let (key, tokens) = unsafe { (text(env, key), text(env, tokens)) };
    run(
        env,
        std::ptr::null_mut(),
        false,
        "CodexConsole.PrintFormatNLS",
        || vals![client, flags, key, tokens, color],
        |p| p.print_format_nls(client, flags, key.as_deref(), tokens.as_deref(), color),
        void,
    )
}

// ---------------------------------------------------------------------------------------------------------------------
// Registration.

/// One native of the table: class, name, descriptor, static, function.
pub struct Entry {
    pub class: &'static str,
    pub method: &'static str,
    pub descriptor: &'static str,
    pub is_static: bool,
    pub function: *mut c_void,
}

macro_rules! entries {
    ($($class:literal $method:literal $desc:literal $static:literal => $f:ident;)*) => {
        vec![$(Entry {
            class: $class,
            method: $method,
            descriptor: $desc,
            is_static: $static,
            function: $f as *mut c_void,
        }),*]
    };
}

/// The 65 natives implemented here, in the order of the spec's index.
pub fn table() -> Vec<Entry> {
    entries! {
        "Codex" "IsActorGuid" "(I)Z" true => is_actor_guid;
        "Codex" "IsPlayerGuid" "(I)Z" true => is_player_guid;
        "Codex" "IsItemGuid" "(I)Z" true => is_item_guid;
        "Codex" "IsWeaponGuid" "(I)Z" true => is_weapon_guid;
        "Codex" "IsArmorGuid" "(I)Z" true => is_armor_guid;
        "Codex" "IsRegionGuid" "(I)Z" true => is_region_guid;
        "Codex" "IsPropGuid" "(I)Z" true => is_prop_guid;
        "Codex" "ExecuteConversation" "(ILjava/lang/String;Ljava/lang/String;III)Z" false => execute_conversation;
        "Codex" "BeginConversation" "(III)Z" false => begin_conversation;
        "Codex" "EndConversation" "(III)Z" false => end_conversation;
        "Codex" "AddBuySell" "(ILjava/lang/String;ILjava/lang/String;IFFI)Z" false => add_buy_sell;
        "Codex" "ExecuteBuySell" "(IIII)Z" false => execute_buy_sell;
        "Codex" "BeginBuySell" "(II)Z" false => begin_buy_sell;
        "Codex" "EndBuySell" "(II)Z" false => end_buy_sell;
        "Codex" "RefillAllBuySells" "()V" false => refill_all_buy_sells;
        "Codex" "ExecuteText" "(IIILjava/lang/String;)Z" false => execute_text;
        "Codex" "PlayVideo" "(ILjava/lang/String;I)Z" false => play_video;
        "Codex" "BeginCutscene" "(II)V" false => begin_cutscene;
        "Codex" "EndCutscene" "(II)V" false => end_cutscene;
        "Codex" "GetLocalizedString" "(Ljava/lang/String;)Ljava/lang/String;" true => get_localized_string;
        "Codex" "FormatNLS" "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;" true => format_nls;
        "Codex" "MessageAddUser" "(Ljava/lang/String;IIII)I" true => message_add_user;
        "Codex" "MessageAddSystem" "(IIIII)I" true => message_add_system;
        "Codex" "MessageRemoveByGuid" "(I)V" true => message_remove_by_guid;
        "Codex" "MessageRemoveByStringId" "(Ljava/lang/String;)V" true => message_remove_by_string_id;
        "Codex" "MessageRemoveBySystemId" "(I)V" true => message_remove_by_system_id;
        "Codex" "DisplayFloatText" "(ILjava/lang/String;IIIIIII)V" false => display_float_text;
        "Codex" "ClearAllFloatTexts" "(I)V" false => clear_all_float_texts;
        "Codex" "MaterialSetFrame" "(Ljava/lang/String;I)V" true => material_set_frame;
        "Codex" "MaterialPageFlip" "(Ljava/lang/String;I)V" true => material_page_flip;
        "Codex" "MaterialFlicker" "(Ljava/lang/String;I)V" true => material_flicker;
        "Codex" "MaterialGlowRamp" "(Ljava/lang/String;I)V" true => material_glow_ramp;
        "Codex" "MaterialSlide" "(Ljava/lang/String;FFI)V" true => material_slide;
        "Codex" "MaterialPlayback" "(Ljava/lang/String;Ljava/lang/String;ZZZ)V" true => material_playback;
        "Codex" "EnableLightStyle" "(I)V" true => enable_light_style;
        "Codex" "DisableLightStyle" "(I)V" true => disable_light_style;
        "Codex" "GetWeatherEffect" "()Ljava/lang/String;" true => get_weather_effect;
        "Codex" "SetWeatherEffect" "(Ljava/lang/String;)V" true => set_weather_effect;
        "Codex" "PreloadModel" "(Ljava/lang/String;)Z" true => preload_model;
        "Codex" "PreloadTemplate" "(Ljava/lang/String;)Z" true => preload_template;
        "Codex" "AIGetMainFlags" "()I" true => ai_get_main_flags;
        "Codex" "AISetMainFlags" "(I)I" true => ai_set_main_flags;
        "Codex" "AIClearMainFlags" "(I)I" true => ai_clear_main_flags;
        "Codex" "NetIsConnected" "()Z" true => net_is_connected;
        "Codex" "NetIsServer" "()Z" true => net_is_server;
        "Codex" "NetIsClient" "()Z" true => net_is_client;
        "Codex" "NetIsNoAutoConversations" "()Z" true => net_is_no_auto_conversations;
        "Codex" "NetIsNoAutoAdvance" "()Z" true => net_is_no_auto_advance;
        "CodexSystem" "GetGameTime" "()I" true => get_game_time;
        "CodexSystem" "GetPlatformDate" "()[F" true => get_platform_date;
        "CodexSystem" "GetPlatformTime" "()[F" true => get_platform_time;
        "CodexSystem" "GetTimeScale" "()F" true => get_time_scale;
        "CodexSystem" "SetTimeScale" "(F)F" true => set_time_scale;
        "CodexSystem" "GetInventoryPaneState" "()Z" true => get_inventory_pane_state;
        "CodexSystem" "SetInventoryPaneState" "(Z)Z" true => set_inventory_pane_state;
        "CodexSystem" "GetCharacterPaneState" "()Z" true => get_character_pane_state;
        "CodexSystem" "SetCharacterPaneState" "(Z)Z" true => set_character_pane_state;
        "CodexSystem" "GetStatusPaneState" "()Z" true => get_status_pane_state;
        "CodexSystem" "SetStatusPaneState" "(Z)Z" true => set_status_pane_state;
        "CodexSystem" "MessageBox" "(Ljava/lang/String;)Z" true => message_box;
        "CodexConsole" "Print" "(IILjava/lang/String;I)V" true => print;
        "CodexConsole" "PrintNLS" "(IILjava/lang/String;I)V" true => print_nls;
        "CodexConsole" "PrintFormatNLS" "(IILjava/lang/String;Ljava/lang/String;I)V" true => print_format_nls;
        "CodexConsole" "Clear" "(II)V" true => clear;
        "CodexConsole" "Execute" "(Ljava/lang/String;)Z" true => execute;
    }
}

/// The implementation of a declared native, if it is one of [`table`] (matched by class, name, descriptor and kind,
/// jvm_host §8.2 rule 4).
pub fn codex_native(decl: &NativeDecl) -> Option<*mut c_void> {
    if !matches!(
        decl.class.as_str(),
        "Codex" | "CodexSystem" | "CodexConsole"
    ) {
        return None;
    }
    table()
        .into_iter()
        .find(|e| {
            e.class == decl.class
                && e.method == decl.method
                && e.descriptor == decl.descriptor
                && e.is_static == decl.is_static
        })
        .map(|e| e.function)
}
