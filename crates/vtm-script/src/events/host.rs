//! [`ScriptHost`]: the Java side of the script contract.
//!
//! * Classes: looked up by name the first time an instance is made and kept while any instance of them lives;
//!   the callbacks of §9 are resolved once per class at that moment (§5.1: name and exact descriptor, inherited and
//!   non-public methods included; `tick` is never looked up, §5.3), together with the first public constructor.
//! * Construction: the object is allocated, its instance id stored in `Codex.guid`, then the constructor runs on
//!   it with arguments formed from the declared parameter types.
//! * Delivery: recipient rules, capture order and values, veto chains, the quirks of §6.4; nested deliveries
//!   inside natives are allowed to any depth, so no state borrow is held across a call into Java.
//! * Errors: a Java exception escaping a callback gives the zero result for that recipient; delivery goes on
//!   with no exception pending and every exception is cleared once the delivery (or constructor) is over.
//! * Timers, scene begin and end, save and load, lifetime. Revision 2 of the
//!   contract: the location starts of §7.2 are a new game, a developer start, a chronicle change, a location request
//!   and a save-game load; a scene change alone (`CodexSequence.ChangeScene` without a location request) replaces the
//!   location scene in place and is not one, so the engine calls neither [`ScriptHost::end_scene`] nor
//!   [`ScriptHost::begin_scene`] for it.
//!
//! The host is used on the thread that created the VM (jvm_host §12). The natives of [`crate::bridge::natives`] reach
//! it through [`with_current`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr;
use std::rc::{Rc, Weak};

use jni::sys::{self, jclass, jmethodID, jobject, jvalue};

use super::catalogue::{Callback, RESOLVED_COUNT};
use super::instances::{Instance, Origin, Registry, Stored};
use super::timers::{SavedTimer, TimerQueue};
use super::{Arg, Event, Group, Target};
use crate::bridge::java::{self, Handles};
use crate::bridge::{Guid, InstanceId, ScriptWorld, record};
use crate::host::{Jni, RetKind, Value};

/// `VTM_SCRIPT_EXCEPTIONS` set: a Java exception that escapes a callback or constructor is logged with its class
/// name and printed with its stack trace before it is cleared (a developer diagnostic; §10.1 is unchanged).
fn report_exception(jni: &Jni, what: std::fmt::Arguments<'_>) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("VTM_SCRIPT_EXCEPTIONS").is_some())
        && jni.exception_check()
    {
        log::warn!("script exception in {what}:");
        jni.exception_describe();
    }
}

/// At most this many constructor parameters are considered.
pub const MAX_CTOR_PARAMS: usize = 16;

/// How a declared constructor parameter type forms its argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Param {
    Int,
    Short,
    Long,
    Float,
    Text,
    /// `CodexThing` and the subclasses of §4.3: a new `CodexThing` object.
    Thing,
    /// Any other type: `null` (or the zero value of another primitive type).
    Zero,
}

impl Param {
    fn of(type_name: &str) -> Param {
        match type_name {
            "int" => Param::Int,
            "short" => Param::Short,
            "long" => Param::Long,
            "float" => Param::Float,
            "java.lang.String" => Param::Text,
            "CodexThing" | "CodexActor" | "CodexRegion" | "CodexPlayer" | "CodexItem"
            | "CodexProp" => Param::Thing,
            _ => Param::Zero,
        }
    }
}

/// A script class while instances of it live.
struct ClassEntry {
    /// Global reference.
    class: jclass,
    /// The resolved callbacks, by [`Callback::slot`]; `None` = absent.
    callbacks: [Option<jmethodID>; RESOLVED_COUNT],
    /// The first public constructor and its parameters, `None` when the class has none.
    ctor: Option<(jmethodID, Vec<Param>)>,
    /// The binary names of the constructor's parameter types.
    param_types: Vec<String>,
    /// Live instances of the class.
    users: usize,
}

struct State {
    reg: Registry,
    timers: TimerQueue,
    classes: HashMap<String, ClassEntry>,
    /// Instance id → global reference to its Java object.
    objects: HashMap<InstanceId, jobject>,
    /// Game time of the current frame in ms.
    now_ms: i64,
    /// Timers fired since the last [`ScriptHost::take_fired`], while the log is on.
    fired: Option<Vec<(InstanceId, i32)>>,
    /// Diagnostic limit of timers fired per frame (`None`: no limit, the contract's behaviour).
    fire_limit: Option<usize>,
    /// The limit stopped a frame's timers since the last [`ScriptHost::take_limit_hit`].
    limit_hit: bool,
    /// A load is restoring instances ([`ScriptHost::load_with`]): the thing arguments of the constructors are formed
    /// from the stored values without a look-up.
    loading: bool,
}

/// Resolve the callbacks of §5.1 on a class: each (name, descriptor) of `cb-002` … `cb-042` as an instance method with
/// JNI lookup semantics (inherited and non-public methods count). Absent ones are `None`; the lookup's exceptions are
/// cleared.
///
/// # Safety
/// `class` must be a live class reference; call with no exception pending (or through the rule of jvm_host §9.2).
pub unsafe fn resolve_callbacks(jni: &Jni, class: jclass) -> [Option<jmethodID>; RESOLVED_COUNT] {
    let mut callbacks = [None; RESOLVED_COUNT];
    for cb in Callback::resolved() {
        let (Ok(n), Ok(d), Some(slot)) = (
            std::ffi::CString::new(cb.name()),
            std::ffi::CString::new(cb.descriptor()),
            cb.slot(),
        ) else {
            continue;
        };
        // SAFETY: caller contract.
        match unsafe { jni.get_method_id(class, &n, &d) } {
            Ok(m) if !m.is_null() => callbacks[slot] = Some(m),
            Ok(_) => {}
            Err(_) => jni.exception_clear(),
        }
    }
    callbacks
}

/// The shared host state; natives reach it through [`with_current`].
pub(crate) struct Shared {
    env: *mut sys::JNIEnv,
    pub(crate) handles: Handles,
    world: Box<dyn ScriptWorld>,
    state: RefCell<State>,
}

thread_local! {
    static CURRENT: RefCell<Weak<Shared>> = const { RefCell::new(Weak::new()) };
}

/// Run `f` with the host of this thread; `None` when there is none.
pub(crate) fn with_current<T>(f: impl FnOnce(&Shared) -> T) -> Option<T> {
    let host = CURRENT.with(|c| c.borrow().upgrade())?;
    Some(f(&host))
}

/// What a delivery did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delivered {
    /// Java methods invoked.
    pub invoked: usize,
    /// The answer of a veto chain: `false` when a recipient refused; `true` otherwise, also with no recipient.
    pub allowed: bool,
}

/// One saved script instance.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedInstance {
    pub id: InstanceId,
    pub class: String,
    pub thing: Option<Guid>,
    /// The constructor arguments as stored (thing arguments as guids, §4.3).
    pub args: Vec<Stored>,
}

/// What the host contributes to a save; the save file layout is the save spec's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedScripts {
    /// The instance id counter.
    pub counter: InstanceId,
    /// The saved instances in save order.
    pub instances: Vec<SavedInstance>,
    /// The pending timers in firing order (world saves only).
    pub timers: Vec<SavedTimer>,
    /// The capture lists of the saved things, newest capture first.
    pub captures: Vec<(Guid, Vec<(InstanceId, i32)>)>,
}

/// The script host. One per VM; it installs itself as the host the natives of this thread use.
pub struct ScriptHost {
    shared: Rc<Shared>,
}

impl ScriptHost {
    /// Create the host on the VM's thread, after VM creation and native registration (jvm_host §11).
    ///
    /// # Safety
    /// `env` must be the live JNI environment of the calling thread (the VM's creating thread), and the host must only
    /// be used on that thread while the VM runs.
    pub unsafe fn new(
        env: *mut sys::JNIEnv,
        world: Box<dyn ScriptWorld>,
    ) -> Result<ScriptHost, String> {
        // SAFETY: caller contract.
        let jni = unsafe { Jni::from_raw(env) };
        let handles = Handles::new(&jni)?;
        record::set_guid_field(handles.guid);
        let shared = Rc::new(Shared {
            env,
            handles,
            world,
            state: RefCell::new(State {
                reg: Registry::new(),
                timers: TimerQueue::new(),
                classes: HashMap::new(),
                objects: HashMap::new(),
                now_ms: 0,
                fired: None,
                fire_limit: None,
                limit_hit: false,
                loading: false,
            }),
        });
        CURRENT.with(|c| *c.borrow_mut() = Rc::downgrade(&shared));
        Ok(ScriptHost { shared })
    }

    /// The JNI environment of the host's thread.
    pub fn jni(&self) -> Jni {
        self.shared.jni()
    }

    /// The world the host was given.
    pub fn world(&self) -> &dyn ScriptWorld {
        self.shared.world.as_ref()
    }

    // ---- time and frames

    /// Set the game time of the current frame (or tick point), in ms.
    pub fn set_time(&self, now_ms: i64) {
        self.shared.state.borrow_mut().now_ms = now_ms;
    }

    /// The game time the host uses for `SetTimer`.
    pub fn now_ms(&self) -> i64 {
        self.shared.state.borrow().now_ms
    }

    /// Run the script part of a game frame: the frame's game time, then the posted events in group order
    /// (A world events, B camera path ends, C due timers, D conversation, E screens and requests), keeping the posting
    /// order within a group. Scene begin and end are separate calls the engine makes at group E.
    pub fn run_frame(&self, now_ms: i64, mut events: Vec<Event>) {
        self.set_time(now_ms);
        events.sort_by_key(Event::group);
        let mut timers_done = false;
        for ev in &events {
            if !timers_done && ev.group() > Group::B {
                self.fire_timers();
                timers_done = true;
            }
            self.deliver(ev);
        }
        if !timers_done {
            self.fire_timers();
        }
    }

    /// Fire every due timer.
    pub fn fire_timers(&self) {
        self.shared.fire_timers();
    }

    /// `SetTimer` for the engine side (the native does the same): `false` when the instance does not exist.
    pub fn set_timer(&self, id: InstanceId, delay_ms: i32, key: i32, params: [f32; 4]) -> bool {
        self.shared.set_timer(id, delay_ms, key, params)
    }

    /// Turn the log of fired timers on or off (diagnostics and tests).
    pub fn log_fired(&self, on: bool) {
        self.shared.state.borrow_mut().fired = on.then(Vec::new);
    }

    /// The timers fired since the last call (instance, key), in firing order, while the log is on.
    pub fn take_fired(&self) -> Vec<(InstanceId, i32)> {
        self.shared
            .state
            .borrow_mut()
            .fired
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// A diagnostic limit of timers fired per frame (`None`, the default, gives the contract's behaviour: every due
    /// timer fires, also when scripts keep re-arming with delay 0, §8.2). For test runs whose natives are placeholders.
    pub fn set_fire_limit(&self, limit: Option<usize>) {
        self.shared.state.borrow_mut().fire_limit = limit;
    }

    /// Whether the diagnostic limit stopped a frame's timers since the last call.
    pub fn take_limit_hit(&self) -> bool {
        std::mem::take(&mut self.shared.state.borrow_mut().limit_hit)
    }

    /// The pending timers in firing order.
    pub fn pending_timers(&self) -> Vec<SavedTimer> {
        self.shared.state.borrow().timers.save()
    }

    // ---- instances

    /// §3.1 step 1: a scripted scene thing gets an instance (constructed later, [`ScriptHost::construct`]). `None` when
    /// the class is not in the class path (the thing stays unscripted, no message).
    pub fn scene_thing(&self, thing: Guid, class: &str) -> Option<InstanceId> {
        self.shared.create(class, Origin::Thing, Some(thing))
    }

    /// §4: construct an instance's object with stored arguments (missing ones are zero, §4.3). `false` when the
    /// object could not be created (the instance is then removed, §4.4).
    pub fn construct(&self, id: InstanceId, args: &[Stored]) -> bool {
        self.shared.construct(id, args)
    }

    /// §7.2 step 2: the thing is brought alive: `created(guid)` to its own script.
    pub fn thing_alive(&self, thing: Guid) -> Delivered {
        self.deliver(&Event::created(thing))
    }

    /// §3.2: a thing created while a location runs gets its instance and its object at once (zero arguments);
    /// `created` follows with [`ScriptHost::thing_alive`].
    pub fn spawned_thing(&self, thing: Guid, class: &str) -> Option<InstanceId> {
        let id = self.shared.create(class, Origin::Thing, Some(thing))?;
        self.shared.construct(id, &[]).then_some(id)
    }

    /// §3.3: the chronicle's `script` lines in file order: free instances constructed at once with zero arguments; a
    /// missing class is skipped and takes no slot. Earlier chronicle scripts are destroyed first.
    pub fn load_chronicle(&self, classes: &[&str]) -> Vec<InstanceId> {
        self.clear_chronicle();
        classes
            .iter()
            .filter_map(|c| {
                let id = self.shared.create(c, Origin::Chronicle, None)?;
                self.shared.construct(id, &[]).then_some(id)
            })
            .collect()
    }

    /// Destroy the chronicle scripts (new game, chronicle change, load; §11.3).
    pub fn clear_chronicle(&self) {
        let ids = self.shared.state.borrow().reg.chronicle().to_vec();
        for id in ids {
            self.shared.destroy(id);
        }
    }

    /// The chronicle scripts in chronicle order.
    pub fn chronicle(&self) -> Vec<InstanceId> {
        self.shared.state.borrow().reg.chronicle().to_vec()
    }

    /// §3.4: an effect with a script class starts on an actor: a free instance constructed with zero arguments, then
    /// bound to the actor.
    pub fn start_effect(&self, class: &str, actor: Guid) -> Option<InstanceId> {
        let id = self.shared.create(class, Origin::Effect, None)?;
        if !self.shared.construct(id, &[]) {
            return None;
        }
        self.shared.state.borrow_mut().reg.bind(id, actor);
        Some(id)
    }

    /// §3.5: a discipline's script, bound to the actor before its constructor runs (zero arguments).
    pub fn add_discipline(&self, class: &str, actor: Guid) -> Option<InstanceId> {
        let id = self.shared.create(class, Origin::Discipline, Some(actor))?;
        self.shared.construct(id, &[]).then_some(id)
    }

    /// §3.6: `Codex.Spawn(className)`: a free instance constructed with zero arguments; 0 when the class cannot be
    /// found or the object cannot be created.
    pub fn spawn(&self, class: &str) -> InstanceId {
        self.shared.spawn(class)
    }

    /// Destroy an instance (effect or discipline end, §11.3): its timers, its captures and the engine's reference to its
    /// object go; no callback announces it.
    pub fn destroy(&self, id: InstanceId) {
        self.shared.destroy(id);
    }

    /// A thing is destroyed: its capture list is dropped, then its own script instance is destroyed.
    pub fn thing_destroyed(&self, thing: Guid) {
        let gone = self.shared.state.borrow_mut().reg.thing_destroyed(thing);
        if let Some(inst) = gone {
            self.shared.forget(&inst);
        }
    }

    /// The live instances (records, without their objects).
    pub fn instances(&self) -> Vec<Instance> {
        self.shared.state.borrow().reg.iter().cloned().collect()
    }

    /// One instance's record.
    pub fn instance(&self, id: InstanceId) -> Option<Instance> {
        self.shared.state.borrow().reg.get(id).cloned()
    }

    /// The thing's own script instance.
    pub fn own_script(&self, thing: Guid) -> Option<InstanceId> {
        self.shared.state.borrow().reg.own_script(thing)
    }

    /// Drop every capture link of a thing, no callback (`CodexThing.ReleaseAllCaptures`, natives_thing §4.4).
    pub fn release_all_captures(&self, thing: Guid) {
        self.shared.state.borrow_mut().reg.set_capturers(thing, &[]);
    }

    /// The thing's capturers, newest capture first.
    pub fn capturers(&self, thing: Guid) -> Vec<(InstanceId, i32)> {
        self.shared.state.borrow().reg.capturers(thing)
    }

    /// Whether the instance's class has the callback.
    pub fn has_callback(&self, id: InstanceId, cb: Callback) -> bool {
        self.shared.method(id, cb).is_some()
    }

    /// The callbacks a loaded class has, in catalogue order (the class must have a live instance).
    pub fn class_callbacks(&self, class: &str) -> Option<Vec<Callback>> {
        let st = self.shared.state.borrow();
        let e = st.classes.get(class)?;
        Some(
            Callback::resolved()
                .filter(|cb| cb.slot().is_some_and(|s| e.callbacks[s].is_some()))
                .collect(),
        )
    }

    /// The binary names of the parameter types of a loaded class's constructor (§4.3; the class must have a live
    /// instance).
    pub fn constructor_param_types(&self, class: &str) -> Option<Vec<String>> {
        self.shared
            .state
            .borrow()
            .classes
            .get(class)
            .map(|e| e.param_types.clone())
    }

    /// The Java object of an instance, as a new local reference (null when there is none).
    pub fn object(&self, id: InstanceId) -> jobject {
        self.shared.local_object(id)
    }

    // ---- delivery

    /// Deliver one event to its recipients, with the capture values, veto chains and quirks of §6.3–§6.4, and
    /// clear any Java exception afterwards.
    pub fn deliver(&self, ev: &Event) -> Delivered {
        self.shared.deliver(ev)
    }

    // ---- scenes, save and load

    /// The scene begins: with `location_save` (the saved things in save order) every saved script gets
    /// `save(0)` and the location's part of the save is returned; then `beginscene(player, 0)` goes to world+chron.
    /// Called at a location start only (contract revision 2 §7.2): never for a `ChangeScene` alone.
    pub fn begin_scene(&self, location_save: Option<&[Guid]>) -> Option<SavedScripts> {
        let saved = location_save.map(|things| self.save_world(things));
        self.deliver(&Event::beginscene(self.shared.world.player()));
        saved
    }

    /// The running scene ends: `endscene(0, 0, exit)` to world+chron while its things still exist.
    pub fn end_scene(&self, exit: i32) -> Delivered {
        self.deliver(&Event::endscene(exit))
    }

    /// Write a world: `save(0)` on the script of each saved thing, in the given order; the instances, the
    /// captures of those things, all pending timers and the id counter are returned for the save.
    pub fn save_world(&self, things: &[Guid]) -> SavedScripts {
        let mut out = SavedScripts::default();
        for &t in things {
            let Some(id) = self.own_script(t) else {
                continue;
            };
            self.deliver(&Event::new_own(Callback::Save, id, vec![Arg::Int(0)]));
            if let Some(s) = self.shared.saved_instance(id) {
                out.instances.push(s);
            }
            let caps = self.capturers(t);
            if !caps.is_empty() {
                out.captures.push((t, caps));
            }
        }
        let st = self.shared.state.borrow();
        out.timers = st.timers.save();
        out.counter = st.reg.counter();
        out
    }

    /// Write the chronicle: `save(1)` on each chronicle script.
    pub fn save_chronicle(&self) -> SavedScripts {
        let mut out = SavedScripts::default();
        for id in self.chronicle() {
            self.deliver(&Event::new_own(Callback::Save, id, vec![Arg::Int(1)]));
            if let Some(s) = self.shared.saved_instance(id) {
                out.instances.push(s);
            }
        }
        out.counter = self.shared.state.borrow().reg.counter();
        out
    }

    /// Load, after the engine has re-created the saved things: the id counter is restored; for each saved thing
    /// with a script, in save order, a new instance with the stored id is constructed with the stored arguments and gets
    /// `restore(0)`; the saved captures are put back; `restored(load_param)` goes to the world's scripts in broadcast
    /// order. The chronicle scripts follow with `restore(1)` and `restored(1)`. The scene then begins (no location
    /// save), and the saved timers are queued again on the instances that exist by then.
    pub fn load(
        &self,
        world: Option<&SavedScripts>,
        chronicle: Option<&SavedScripts>,
        load_param: i32,
    ) {
        self.load_with(world, chronicle, load_param, &mut |_| {});
    }

    /// [`ScriptHost::load`] with `before_restore(id)` called right before each instance's `restore` callback, so that
    /// the engine can open the read stream over that instance's saved bytes (natives_seq §7.1).
    pub fn load_with(
        &self,
        world: Option<&SavedScripts>,
        chronicle: Option<&SavedScripts>,
        load_param: i32,
        before_restore: &mut dyn FnMut(InstanceId),
    ) {
        self.load_with_hooks(
            world,
            chronicle,
            load_param,
            &mut |_| {},
            before_restore,
            true,
        );
    }

    /// [`ScriptHost::load_with`] with `before_construct(id)` called right before each world instance is created and
    /// constructed, and `before_restore(id)` before its
    /// `restore` callback. `begin`: the scene then begins here (a save-game load); a world read back on re-entering
    /// its location sends no `beginscene` (`quests chronicle` rev 9 §5.2, Q2004: the re-entry's one
    /// `beginscene` comes from its scene begin, after the members are placed and the automatic save is written).
    pub fn load_with_hooks(
        &self,
        world: Option<&SavedScripts>,
        chronicle: Option<&SavedScripts>,
        load_param: i32,
        before_construct: &mut dyn FnMut(InstanceId),
        before_restore: &mut dyn FnMut(InstanceId),
        begin: bool,
    ) {
        if let Some(c) = world.map(|w| w.counter).or(chronicle.map(|c| c.counter)) {
            self.shared.state.borrow_mut().reg.set_counter(c);
        }
        self.shared.state.borrow_mut().loading = true;
        if let Some(w) = world {
            for s in &w.instances {
                before_construct(s.id);
                if let Some(id) = self
                    .shared
                    .create_with_id(s.id, &s.class, Origin::Thing, s.thing)
                    && self.shared.construct(id, &s.args)
                {
                    before_restore(id);
                    self.deliver(&Event::new_own(Callback::Restore, id, vec![Arg::Int(0)]));
                }
            }
            {
                let mut st = self.shared.state.borrow_mut();
                for (thing, list) in &w.captures {
                    if self.shared.world.thing_exists(*thing) {
                        st.reg.set_capturers(*thing, list);
                    }
                }
            }
            self.deliver(&Event {
                callback: Callback::Restored,
                target: Target::World,
                args: vec![Arg::Int(load_param)],
            });
        }
        if let Some(c) = chronicle {
            self.clear_chronicle();
            for s in &c.instances {
                if let Some(id) =
                    self.shared
                        .create_with_id(s.id, &s.class, Origin::Chronicle, None)
                    && self.shared.construct(id, &s.args)
                {
                    before_restore(id);
                    self.deliver(&Event::new_own(Callback::Restore, id, vec![Arg::Int(1)]));
                }
            }
            self.deliver(&Event {
                callback: Callback::Restored,
                target: Target::Chron,
                args: vec![Arg::Int(1)],
            });
        }
        self.shared.state.borrow_mut().loading = false;
        // §8.5: the saved timers are queued again on the instances that exist by then, before the scene begins (O:
        // `saveload` t = 151, `StingerSound.beginscene`'s `KillAllTimers` finds the restored timer and succeeds).
        if let Some(w) = world {
            let mut st = self.shared.state.borrow_mut();
            let State { timers, reg, .. } = &mut *st;
            timers.load(&w.timers, |id| reg.exists(id));
        }
        if begin {
            self.begin_scene(None);
        }
    }
}

impl Drop for ScriptHost {
    fn drop(&mut self) {
        let mut st = self.shared.state.borrow_mut();
        // SAFETY: the references are this host's global references, not used afterwards.
        let jni = unsafe { Jni::from_raw(self.shared.env) };
        for (_, o) in st.objects.drain() {
            // SAFETY: as above.
            unsafe { jni.delete_global_ref(o) };
        }
        for (_, c) in st.classes.drain() {
            // SAFETY: as above.
            unsafe { jni.delete_global_ref(c.class) };
        }
    }
}

impl Event {
    fn new_own(callback: Callback, id: InstanceId, args: Vec<Arg>) -> Event {
        Event {
            callback,
            target: Target::Instance(id),
            args,
        }
    }
}

/// The zero value of a return kind (the result of a call that ended in an exception, §10.1).
fn zero(kind: RetKind) -> Value {
    match kind {
        RetKind::Void => Value::Void,
        RetKind::Boolean => Value::Boolean(false),
        RetKind::Byte => Value::Byte(0),
        RetKind::Char => Value::Char(0),
        RetKind::Short => Value::Short(0),
        RetKind::Int => Value::Int(0),
        RetKind::Long => Value::Long(0),
        RetKind::Float => Value::Float(0.0),
        RetKind::Double => Value::Double(0.0),
        RetKind::Object => Value::Object(ptr::null_mut()),
    }
}

impl Shared {
    pub(crate) fn jni(&self) -> Jni {
        // SAFETY: `env` is the environment of the VM's thread, on which the host is used (constructor contract).
        unsafe { Jni::from_raw(self.env) }
    }

    /// Run host-internal JNI work with the exception state as if nothing were pending, and the earlier exception
    /// pending again afterwards (jvm_host §9.2); exceptions raised by the work itself are cleared.
    fn quietly<T>(&self, f: impl FnOnce(&Jni) -> T) -> T {
        let jni = self.jni();
        let old = jni.exception_occurred();
        if !old.is_null() {
            jni.exception_clear();
        }
        let r = f(&jni);
        jni.exception_clear();
        if !old.is_null() {
            // SAFETY: `old` is the live local reference taken above, not used afterwards.
            unsafe {
                jni.throw(old);
                jni.delete_local_ref(old);
            }
        }
        r
    }

    // ---- classes

    /// Take a reference to a class, looking it up and resolving its callbacks on first use. `false` when the class
    /// is not in the class path.
    fn acquire_class(&self, name: &str) -> bool {
        if let Some(e) = self.state.borrow_mut().classes.get_mut(name) {
            e.users += 1;
            return true;
        }
        let entry = self.quietly(|jni| {
            let class = java::find_class(jni, name)?;
            // SAFETY: `class` is the live local reference just obtained; it is turned into a global one.
            let class = unsafe { java::to_global(jni, class) }?;
            // SAFETY: `class` is a live class reference.
            let callbacks = unsafe { resolve_callbacks(jni, class) };
            // SAFETY: `class` is a live class reference.
            let ctor = unsafe { self.handles.first_public_constructor(jni, class) };
            Some(ClassEntry {
                class,
                callbacks,
                ctor: ctor
                    .as_ref()
                    .map(|(m, types)| (*m, types.iter().map(|t| Param::of(t)).collect())),
                param_types: ctor.map(|(_, t)| t).unwrap_or_default(),
                users: 1,
            })
        });
        match entry {
            Some(e) => {
                self.state.borrow_mut().classes.insert(name.to_owned(), e);
                true
            }
            None => false,
        }
    }

    fn release_class(&self, name: &str) {
        let mut st = self.state.borrow_mut();
        let Some(e) = st.classes.get_mut(name) else {
            return;
        };
        e.users = e.users.saturating_sub(1);
        if e.users == 0
            && let Some(e) = st.classes.remove(name)
        {
            // SAFETY: the host's global reference, not used afterwards.
            unsafe { self.jni().delete_global_ref(e.class) };
        }
    }

    // ---- instances

    fn create(&self, class: &str, origin: Origin, thing: Option<Guid>) -> Option<InstanceId> {
        if !self.acquire_class(class) {
            return None;
        }
        Some(self.state.borrow_mut().reg.insert(class, origin, thing))
    }

    fn create_with_id(
        &self,
        id: InstanceId,
        class: &str,
        origin: Origin,
        thing: Option<Guid>,
    ) -> Option<InstanceId> {
        if id <= 0 || !self.acquire_class(class) {
            return None;
        }
        let displaced = self
            .state
            .borrow_mut()
            .reg
            .insert_with_id(id, class, origin, thing);
        if let Some(d) = displaced {
            self.forget(&d);
        }
        Some(id)
    }

    pub(crate) fn spawn(&self, class: &str) -> InstanceId {
        match self.create(class, Origin::Spawn, None) {
            Some(id) if self.construct(id, &[]) => id,
            _ => 0,
        }
    }

    /// The Java side of a removed instance: timers, object reference, class reference.
    fn forget(&self, inst: &Instance) {
        let obj = {
            let mut st = self.state.borrow_mut();
            st.timers.kill_all(inst.id);
            st.objects.remove(&inst.id)
        };
        if let Some(o) = obj {
            // SAFETY: the host's global reference, not used afterwards.
            unsafe { self.jni().delete_global_ref(o) };
        }
        self.release_class(&inst.class);
    }

    pub(crate) fn destroy(&self, id: InstanceId) {
        let gone = self.state.borrow_mut().reg.remove(id);
        if let Some(inst) = gone {
            self.forget(&inst);
        }
    }

    /// Allocate, store the id, run the constructor. On failure to create the object the instance is removed.
    fn construct(&self, id: InstanceId, args: &[Stored]) -> bool {
        let (class_ref, ctor) = {
            let st = self.state.borrow();
            let Some(inst) = st.reg.get(id) else {
                return false;
            };
            let Some(e) = st.classes.get(&inst.class) else {
                return false;
            };
            (e.class, e.ctor.clone())
        };
        let Some((ctor, params)) = ctor else {
            log::warn!(
                "script host: class of instance {id} has no public constructor; no instance"
            );
            self.destroy(id);
            return false;
        };
        if params.len() > MAX_CTOR_PARAMS {
            // §4.2 considers at most 16 parameters; what happens with more is not specified (no shipped class).
            log::error!(
                "script host: constructor with {} parameters (more than {MAX_CTOR_PARAMS}) not supported; no instance",
                params.len()
            );
            self.destroy(id);
            return false;
        }
        let jni = self.jni();
        // SAFETY: `class_ref` is the class's live global reference.
        let obj = match unsafe { jni.alloc_object(class_ref) } {
            Ok(o) if !o.is_null() => o,
            _ => {
                jni.exception_clear();
                self.destroy(id);
                return false;
            }
        };
        // SAFETY: `obj` is a live instance of a subclass of `Codex` (every script class, §4.1).
        if unsafe { self.handles.set_guid(&jni, obj, id) }.is_err() {
            jni.exception_clear();
        }
        // SAFETY: `obj` is the live local reference just made.
        let Some(global) = (unsafe { java::to_global(&jni, obj) }) else {
            self.destroy(id);
            return false;
        };
        let stored_args: Vec<Stored> = {
            let mut st = self.state.borrow_mut();
            st.objects.insert(id, global);
            let formed: Vec<Stored> = params
                .iter()
                .enumerate()
                .map(|(i, p)| args.get(i).cloned().unwrap_or_else(|| zero_stored(*p)))
                .collect();
            if let Some(inst) = st.reg.get_mut(id) {
                inst.args = formed.clone();
            }
            formed
        };
        let mut locals = Vec::new();
        let values: Vec<jvalue> = params
            .iter()
            .zip(&stored_args)
            .map(|(p, s)| self.ctor_arg(&jni, *p, s, &mut locals))
            .collect();
        // SAFETY: `global` is a live instance of the class `class_ref`, `ctor` its constructor, `values` formed from its
        // declared parameter types.
        let r = unsafe { java::run_constructor(&jni, global, class_ref, ctor, &values) };
        if r.is_err() {
            log::debug!("script host: constructor of instance {id} threw; cleared (§10.1)");
            report_exception(&jni, format_args!("constructor of instance {id}"));
        }
        for l in locals {
            // SAFETY: the local references made for the arguments, not used afterwards.
            unsafe { jni.delete_local_ref(l) };
        }
        jni.exception_clear();
        true
    }

    /// One constructor argument.
    fn ctor_arg(&self, jni: &Jni, p: Param, s: &Stored, locals: &mut Vec<jobject>) -> jvalue {
        match (p, s) {
            (Param::Int, Stored::Int(v)) => jvalue { i: *v },
            (Param::Short, Stored::Int(v)) => jvalue { s: *v as i16 },
            (Param::Long, Stored::Int(v)) => jvalue { j: i64::from(*v) },
            (Param::Float, Stored::Float(v)) => jvalue { f: *v },
            (Param::Text, Stored::Text(t)) => {
                let s = java::new_string(jni, t).unwrap_or(ptr::null_mut());
                locals.push(s);
                jvalue { l: s }
            }
            // §4.3 rev 8: during a load a thing argument is a `CodexThing(int)` wrapper of the stored value
            // without a look-up, never `null`: the thing of a later record need not exist yet, and a stored "none"
            // gives guid 0 (the public constructor turns a negative value into 0).
            (Param::Thing, Stored::Thing(g)) if self.state.borrow().loading => {
                let o = self
                    .handles
                    .new_thing(jni, g.unwrap_or(0).max(0))
                    .unwrap_or(ptr::null_mut());
                locals.push(o);
                jvalue { l: o }
            }
            (Param::Thing, Stored::Thing(Some(g))) if self.world.thing_exists(*g) => {
                let o = self.handles.new_thing(jni, *g).unwrap_or(ptr::null_mut());
                locals.push(o);
                jvalue { l: o }
            }
            (Param::Thing | Param::Text, Stored::Thing(_)) | (Param::Zero, _) => jvalue { j: 0 },
            (_, s) => {
                log::warn!(
                    "script host: stored constructor value {s:?} does not match parameter {p:?}; zero"
                );
                jvalue { j: 0 }
            }
        }
    }

    fn saved_instance(&self, id: InstanceId) -> Option<SavedInstance> {
        let st = self.state.borrow();
        let i = st.reg.get(id)?;
        Some(SavedInstance {
            id,
            class: i.class.clone(),
            thing: i.thing,
            args: i.args.clone(),
        })
    }

    pub(crate) fn local_object(&self, id: InstanceId) -> jobject {
        let obj = self.state.borrow().objects.get(&id).copied();
        match obj {
            // SAFETY: `o` is a live global reference of the host.
            Some(o) => unsafe { java::new_local_ref(&self.jni(), o) },
            None => ptr::null_mut(),
        }
    }

    // ---- natives' engine side

    pub(crate) fn set_timer(
        &self,
        id: InstanceId,
        delay_ms: i32,
        key: i32,
        params: [f32; 4],
    ) -> bool {
        let mut st = self.state.borrow_mut();
        if !st.reg.exists(id) {
            return false;
        }
        let now = st.now_ms;
        st.timers.set(id, now, delay_ms, key, params);
        true
    }

    pub(crate) fn kill_timer(&self, id: InstanceId, key: i32) -> bool {
        self.state.borrow_mut().timers.kill(id, key)
    }

    pub(crate) fn kill_all_timers(&self, id: InstanceId) -> bool {
        self.state.borrow_mut().timers.kill_all(id)
    }

    pub(crate) fn capture(&self, id: InstanceId, thing: Guid, value: i32) -> bool {
        if !self.world.thing_exists(thing) {
            return false;
        }
        let mut st = self.state.borrow_mut();
        if !st.reg.exists(id) {
            return false;
        }
        st.reg.capture(id, thing, value);
        true
    }

    pub(crate) fn release(&self, id: InstanceId, thing: Guid) -> bool {
        self.state.borrow_mut().reg.release(id, thing)
    }

    /// `GetClassThing(id)`: the bound thing, 0 for a free instance or an unknown id.
    pub(crate) fn class_thing(&self, id: InstanceId) -> Guid {
        self.state
            .borrow()
            .reg
            .get(id)
            .and_then(|i| i.thing)
            .unwrap_or(0)
    }

    /// `GetChronicleScript(i)`: the chronicle script's object (a new local reference) or null.
    pub(crate) fn chronicle_object(&self, slot: i32) -> jobject {
        let id = {
            let st = self.state.borrow();
            usize::try_from(slot)
                .ok()
                .and_then(|s| st.reg.chronicle().get(s).copied())
        };
        id.map_or(ptr::null_mut(), |id| self.local_object(id))
    }

    // ---- timers

    fn fire_timers(&self) {
        let mut fired = 0usize;
        // `scripts` §3.5 (a network game's host): timers of things in another live location wait for that
        // location's update; they go back into the queue as they were once this firing is over.
        let mut waiting = Vec::new();
        loop {
            let limit = self.state.borrow().fire_limit;
            if limit.is_some_and(|l| fired >= l) {
                log::error!(
                    "script host: more than {fired} timers in one frame; the rest waits (diagnostic limit)"
                );
                self.state.borrow_mut().limit_hit = true;
                break;
            }
            fired += 1;
            let next = {
                let mut st = self.state.borrow_mut();
                let now = st.now_ms;
                st.timers.pop_due(now)
            };
            let Some(t) = next else { break };
            let (keep, wait) = {
                let st = self.state.borrow();
                match st.reg.get(t.instance) {
                    None => (false, false),
                    Some(i) => match (i.origin, i.thing) {
                        (Origin::Thing | Origin::Discipline, Some(g)) => {
                            if self.world.in_location(g) {
                                (true, false)
                            } else {
                                (false, self.world.waits_elsewhere(g))
                            }
                        }
                        (Origin::Effect, Some(g))
                            if !self.world.in_location(g) && self.world.waits_elsewhere(g) =>
                        {
                            (false, true)
                        }
                        _ => (true, false),
                    },
                }
            };
            if wait {
                waiting.push(t);
                continue;
            }
            if keep {
                if let Some(f) = self.state.borrow_mut().fired.as_mut() {
                    f.push((t.instance, t.key));
                }
                self.deliver(&Event::timer(t.instance, t.key, t.params));
            }
        }
        if !waiting.is_empty() {
            let mut st = self.state.borrow_mut();
            for t in waiting {
                st.timers.put_back(t);
            }
        }
    }

    // ---- delivery

    fn method(&self, id: InstanceId, cb: Callback) -> Option<jmethodID> {
        let st = self.state.borrow();
        let inst = st.reg.get(id)?;
        st.classes.get(&inst.class)?.callbacks[cb.slot()?]
    }

    /// Invoke `cb` on one instance with `args` (+ `cap` when given). `None` when the instance or its method is
    /// absent; the zero value when the method ended in an exception.
    fn invoke(
        &self,
        id: InstanceId,
        cb: Callback,
        args: &[Arg],
        cap: Option<i32>,
    ) -> Option<Value> {
        let method = self.method(id, cb)?;
        let obj = self.local_object(id);
        if obj.is_null() {
            return None;
        }
        let jni = self.jni();
        let mut locals = vec![obj];
        let mut values: Vec<jvalue> = args
            .iter()
            .map(|a| match a {
                Arg::Int(v) => jvalue { i: *v },
                Arg::Float(v) => jvalue { f: *v },
                Arg::Bool(v) => jvalue { z: *v },
                Arg::Str(s) => {
                    let s = java::new_string(&jni, s).unwrap_or(ptr::null_mut());
                    locals.push(s);
                    jvalue { l: s }
                }
            })
            .collect();
        if let Some(c) = cap {
            values.push(jvalue { i: c });
        }
        // SAFETY: `obj` is a live reference to the instance's object, `method` its class's callback with descriptor
        // `cb.descriptor()`, and `values` follow that descriptor.
        let r = unsafe { jni.call_method(obj, method, cb.ret(), &values) };
        for l in locals {
            // SAFETY: local references made here, not used afterwards.
            unsafe { jni.delete_local_ref(l) };
        }
        Some(match r {
            Ok(v) => v,
            Err(_) => {
                log::debug!(
                    "script host: {}{} of instance {id} threw; cleared (§10.1)",
                    cb.name(),
                    cb.descriptor()
                );
                let class = self
                    .state
                    .borrow()
                    .reg
                    .get(id)
                    .map(|i| i.class.clone())
                    .unwrap_or_default();
                report_exception(
                    &jni,
                    format_args!("{class}.{}{} (instance {id})", cb.name(), cb.descriptor()),
                );
                jni.exception_clear();
                zero(cb.ret())
            }
        })
    }

    /// The bound scripts of the world's things in broadcast order.
    fn world_scripts(&self) -> Vec<InstanceId> {
        let order = self.world.entry_order();
        let st = self.state.borrow();
        order
            .iter()
            .rev()
            .filter_map(|t| st.reg.own_script(*t))
            .collect()
    }

    pub(crate) fn deliver(&self, ev: &Event) -> Delivered {
        let cb = ev.callback;
        let mut out = Delivered {
            invoked: 0,
            allowed: true,
        };
        if cb == Callback::Tick {
            // §5.3: never invoked.
            return out;
        }
        // One recipient; `false` stops a veto chain.
        let call = |out: &mut Delivered, id: InstanceId, cb: Callback, cap: Option<i32>| -> bool {
            match self.invoke(id, cb, &ev.args, cap) {
                Some(v) => {
                    out.invoked += 1;
                    if ev.callback.is_veto() && v == Value::Boolean(false) {
                        out.allowed = false;
                        return false;
                    }
                    true
                }
                None => true,
            }
        };
        let (own, caps) = match &ev.target {
            Target::Thing(t) | Target::ActorCast { actor: t } => {
                let st = self.state.borrow();
                (st.reg.own_script(*t), st.reg.capturers(*t))
            }
            _ => (None, Vec::new()),
        };
        match &ev.target {
            Target::Instance(id) => {
                call(&mut out, *id, cb, None);
            }
            Target::World | Target::WorldChron | Target::Chron => {
                let mut ids = Vec::new();
                if !matches!(ev.target, Target::Chron) {
                    ids.extend(self.world_scripts());
                }
                if !matches!(ev.target, Target::World) {
                    ids.extend(self.state.borrow().reg.chronicle().iter().copied());
                }
                for id in ids {
                    if !call(&mut out, id, cb, None) {
                        break;
                    }
                }
            }
            Target::Thing(_) => {
                if cb == Callback::Triggered && own.is_none() {
                    // §6.1: a thing without its own script delivers `triggered` to no capturer.
                } else if let Some(id) = own
                    && !call(&mut out, id, cb, cb.takes_capture().then_some(0))
                {
                    // Refused by the own script.
                } else if cb != Callback::Created {
                    for (c, v) in caps {
                        if cb == Callback::Unworn && self.method(c, Callback::Unworn).is_some() {
                            // §6.4 item 1: the capturer's `worn` with the `unworn` arguments; its (undefined) answer
                            // counts as `true`.
                            log::warn!(
                                "script host: unworn capture quirk: worn(III)V of capturer {c} invoked"
                            );
                            if self.invoke(c, Callback::Worn, &ev.args, Some(v)).is_some() {
                                out.invoked += 1;
                            }
                            continue;
                        }
                        if !call(&mut out, c, cb, Some(v)) {
                            break;
                        }
                    }
                }
            }
            Target::Text { owner, reader } => {
                call(&mut out, *owner, cb, None);
                let caps = self.state.borrow().reg.capturers(*reader);
                for (c, _) in caps {
                    if c != *owner {
                        call(&mut out, c, cb, None);
                    }
                }
            }
            Target::Hit { weapon, owner } => {
                // §6.4 item 2: the weapon (own script, capturers), then the owner (own script, capturers); every
                // capturer that has `hit` makes the weapon's own script run again with the capturer's value.
                let weapon_script = self.state.borrow().reg.own_script(*weapon);
                for thing in [*weapon, *owner] {
                    let (o, cs) = {
                        let st = self.state.borrow();
                        (st.reg.own_script(thing), st.reg.capturers(thing))
                    };
                    if let Some(o) = o {
                        call(&mut out, o, cb, Some(0));
                    }
                    for (c, v) in cs {
                        if self.method(c, cb).is_some()
                            && let Some(w) = weapon_script
                        {
                            call(&mut out, w, cb, Some(v));
                        }
                    }
                }
            }
            Target::ActorCast { .. } => {
                // §6.4 item 3: every capturer that has `actorcast` makes the actor's own script run again.
                if let Some(o) = own {
                    call(&mut out, o, cb, Some(0));
                }
                for (c, v) in caps {
                    if self.method(c, cb).is_some()
                        && let Some(o) = own
                    {
                        call(&mut out, o, cb, Some(v));
                    }
                }
            }
        }
        // §10.1: whatever is pending after the delivery is cleared.
        self.jni().exception_clear();
        out
    }
}

/// The stored zero value for a parameter (instances made outside scene files, §4.3): 0, 0.0, `null`.
fn zero_stored(p: Param) -> Stored {
    match p {
        Param::Int | Param::Short | Param::Long => Stored::Int(0),
        Param::Float => Stored::Float(0.0),
        Param::Text | Param::Thing | Param::Zero => Stored::Thing(None),
    }
}
