//! The scenario driver: what happens at each tick
//! point — releases of tapped keys, the start-up checkpoints (`menu_ready` with the developer start, `level_loaded`),
//! the steps due at the scenario tick, the end conditions and the periodic checkpoints — and the checkpoint records
//! with their state records and shots.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Instant;

use vtm_platform::input::{Dik, Injection, MouseButton};
use vtm_trace::dump::{Checkpoint, Header, Shot, Status, Ui};
use vtm_trace::scenario::{
    Action, Answer, Button, CallSelf, Condition, ConversationDriver, ListLine, Scenario,
    ScriptInstance, StartMode, Step, Target, TypedValue,
};
use vtm_trace::writer::{CheckpointData, RunData, encode_png_rgb};

use crate::engine::Engine;
use crate::hooks::CodexCall;

/// Whether the run goes on after a tick point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Run the next frame.
    Continue,
    /// The run is over (`quit` written, or the wall timeout).
    Stop,
}

/// A `sequence` in progress.
#[derive(Clone, Debug)]
struct RunningSequence {
    steps: Vec<Step>,
    next: usize,
    /// Scenario tick at which the previous child ran (or the sequence started).
    last: u64,
    /// The scenario tick from which the current `wait_until` has been waiting.
    waiting_since: Option<u64>,
    /// The `conversation_driver` child this sequence waits for.
    blocked: Option<u64>,
}

/// A `conversation_driver` in progress.
#[derive(Clone, Debug)]
struct RunningDriver {
    id: u64,
    d: ConversationDriver,
    start: u64,
    /// Answer lists handled so far (k).
    lists: usize,
    /// The answer action in progress: its list number k, t0 and action.
    action: Option<(usize, u64, Answer)>,
    /// A conversation has been seen running since the start.
    seen: bool,
    /// The first tick at which the conversation ran with no answer list shown.
    first_line: Option<u64>,
    line_escape_done: bool,
    /// Write `<prefix>line_escape` at the next tick point.
    line_escape_cp: bool,
    /// The tick at which the driver completed.
    done: Option<u64>,
}

/// The driver of one scenario run.
pub struct ScenarioDriver {
    sc: Rc<Scenario>,
    started: Instant,
    /// Enforce `end.wall_timeout_ms`.
    pub wall_timeout: bool,
    shots: bool,
    res: (u32, u32),
    idle_since: Option<u64>,
    menu_ready: Option<u64>,
    /// `t` of the checkpoint at which `s = 0`.
    t0: Option<u64>,
    /// First tick point of the location whose `level_loaded` is awaited.
    awaiting_settle: Option<u64>,
    last_level_loaded: Option<u64>,
    level_loaded_count: u64,
    /// Steps are due (settled level, or the menu session).
    steps_active: bool,
    releases: Vec<Injection>,
    sequences: Vec<RunningSequence>,
    bindings: BTreeMap<String, i64>,
    /// Points remembered by `mouse_move` (virtual screen, single precision as handed to the game).
    remembered: BTreeMap<String, (f32, f32)>,
    timeouts: u64,
    names: HashMap<String, u32>,
    conversation_seen: Option<u64>,
    drivers: Vec<RunningDriver>,
    next_driver: u64,
    checkpoints: Vec<CheckpointData>,
    pending_shots: Vec<usize>,
    status: Option<Status>,
    /// Steps that could not be carried out (logged, no effect; the run continues).
    pub failed_steps: Vec<String>,
}

/// `mp harness` §10.6 (engine roles): when `VTM_CHECKPOINT_LOG` names a file (the pair runner's), the line
/// `<checkpoint>\t<unix_ms>` is appended to it as each checkpoint is taken, with the wall clock of that moment.
fn checkpoint_log(cp: &str) {
    let Some(path) = std::env::var_os("VTM_CHECKPOINT_LOG") else {
        return;
    };
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let line = format!("{cp}\t{ms}\n");
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    if let Err(e) = written {
        log::warn!(
            "checkpoint log {}: {e}",
            std::path::Path::new(&path).display()
        );
    }
}

impl ScenarioDriver {
    /// A driver for `sc`; `shots`: capture a screenshot for every checkpoint; `res`: the frame buffer size.
    pub fn new(sc: Scenario, shots: bool, res: (u32, u32)) -> ScenarioDriver {
        ScenarioDriver {
            sc: Rc::new(sc),
            started: Instant::now(),
            wall_timeout: true,
            shots,
            res,
            idle_since: None,
            menu_ready: None,
            t0: None,
            awaiting_settle: None,
            last_level_loaded: None,
            level_loaded_count: 0,
            steps_active: false,
            releases: Vec::new(),
            sequences: Vec::new(),
            bindings: BTreeMap::new(),
            remembered: BTreeMap::new(),
            timeouts: 0,
            names: HashMap::new(),
            conversation_seen: None,
            drivers: Vec::new(),
            next_driver: 0,
            checkpoints: Vec::new(),
            pending_shots: Vec::new(),
            status: None,
            failed_steps: Vec::new(),
        }
    }

    /// The scenario.
    pub fn scenario(&self) -> &Scenario {
        &self.sc
    }

    /// The checkpoints written so far.
    pub fn checkpoints(&self) -> &[CheckpointData] {
        &self.checkpoints
    }

    /// The `t` at which `s = 0`, once reached.
    pub fn tick_zero(&self) -> Option<u64> {
        self.t0
    }

    /// How many times a location has settled (`level_loaded`) so far.
    pub fn level_loaded_count(&self) -> u64 {
        self.level_loaded_count
    }

    /// The run's status once it has ended.
    pub fn status(&self) -> Option<Status> {
        self.status
    }

    /// Runs the tick point before frame `eng.core.t`.
    pub fn tick_point(&mut self, eng: &mut Engine) -> Flow {
        if self.status.is_some() {
            return Flow::Stop;
        }
        if eng.core.closed() {
            self.status = Some(Status::Crash);
            return Flow::Stop;
        }
        let t = eng.core.t;
        // `loaded data` §2.3: a load made at tick point t (after its checkpoints, e.g. the developer start at
        // `menu_ready`) belongs to the first checkpoint after t, as a load of frame t does (`startup loop` §2.4
        // rev 3: the module-start set is exactly the loads of `menu_ready`).
        vtm_formats::archive::lookup::load_log::set_frame(t);
        if eng.hooks.game.conversation().is_some() {
            self.conversation_seen = Some(t);
        }
        // 1. Keys tapped and buttons clicked at the previous tick point are released.
        let time = eng.core.clock.last_reading();
        for r in std::mem::take(&mut self.releases) {
            eng.core.input.inject(r, time);
        }
        self.poll_location(eng);

        // 2. menu_ready (+ the developer start), then level_loaded.
        if self.menu_ready.is_none() {
            if eng.menu_idle() {
                let since = *self.idle_since.get_or_insert(t);
                if t >= since + self.sc.setup.menu_ready_delay_frames {
                    self.menu_ready = Some(t);
                    self.write_checkpoint(eng, "menu_ready", false);
                    match self.sc.setup.start.mode {
                        StartMode::Menu => {
                            self.t0 = Some(t);
                            self.steps_active = true;
                        }
                        StartMode::Level => {
                            let level = self.sc.setup.start.level.clone().unwrap_or_default();
                            let scene = self.sc.setup.start.scene.clone().unwrap_or_default();
                            eng.developer_start(&level, &scene);
                            self.poll_location(eng);
                        }
                    }
                }
            } else {
                self.idle_since = None;
            }
        }
        self.check_level_loaded(eng);

        // 3. The steps due at this scenario tick.
        if let (Some(t0), true) = (self.t0, self.steps_active) {
            self.run_steps(eng, t - t0);
            // Requests made at a tick point are carried out there (startup_loop §5.6).
            eng.carry_out_request(true);
            self.poll_location(eng);
        }

        // 4. after_ticks.
        if let (Some(n), Some(t0)) = (self.sc.end.after_ticks, self.t0)
            && t - t0 >= n
        {
            return self.quit(eng);
        }
        // 5. frame_<n>.
        let every = self.sc.checkpoints.every_frames;
        if every > 0 && t > 0 && t.is_multiple_of(every) {
            self.write_checkpoint(eng, &format!("frame_{t}"), false);
        }
        // 6. after_level_frames, wall_timeout_ms.
        if let (Some(n), Some(ll)) = (self.sc.end.after_level_frames, self.last_level_loaded)
            && t - ll >= n
        {
            return self.quit(eng);
        }
        if self.wall_timeout
            && self.started.elapsed().as_millis() >= u128::from(self.sc.end.wall_timeout_ms)
        {
            log::error!("wall timeout at t = {t}");
            self.status = Some(Status::Timeout);
            return Flow::Stop;
        }
        Flow::Continue
    }

    /// After a frame: hands a captured picture to the checkpoints waiting for their shot.
    pub fn after_frame(&mut self, eng: &mut Engine) {
        if let Some(cap) = eng.core.take_capture() {
            match encode_png_rgb(cap.width, cap.height, &cap.rgb) {
                Ok(png) => {
                    for i in self.pending_shots.drain(..) {
                        self.checkpoints[i].shot_png = Some(png.clone());
                    }
                }
                Err(e) => log::error!("shot encoding failed: {e}"),
            }
        }
        if !self.pending_shots.is_empty() {
            eng.core.want_capture = true;
        }
    }

    fn quit(&mut self, eng: &mut Engine) -> Flow {
        self.write_checkpoint(eng, "quit", true);
        self.status = Some(Status::Clean);
        Flow::Stop
    }

    fn poll_location(&mut self, eng: &mut Engine) {
        if eng.core.take_location_left() {
            self.steps_active = false;
            self.awaiting_settle = None;
        }
        if let Some(tl) = eng.core.take_location_event() {
            // A location event ends the settled level or the menu session and (re)starts the settle wait.
            self.steps_active = false;
            self.awaiting_settle = Some(tl);
        }
    }

    fn check_level_loaded(&mut self, eng: &mut Engine) {
        let t = eng.core.t;
        if let Some(tl) = self.awaiting_settle
            && t >= tl + self.sc.setup.level_settle_frames
        {
            self.awaiting_settle = None;
            self.last_level_loaded = Some(t);
            self.level_loaded_count += 1;
            if self.t0.is_none() && self.sc.setup.start.mode == StartMode::Level {
                self.t0 = Some(t);
            }
            self.steps_active = true;
            self.write_checkpoint(eng, "level_loaded", false);
        }
    }

    /// Writes checkpoint `name` (a repeated name gets `.2`, `.3`, ..., neutral dump §5.2) at the current tick.
    fn write_checkpoint(&mut self, eng: &mut Engine, name: &str, end: bool) {
        let n = self.names.entry(name.to_string()).or_insert(0);
        *n += 1;
        let cp = if *n == 1 {
            name.to_string()
        } else {
            format!("{name}.{n}")
        };
        let t = eng.core.t;
        checkpoint_log(&cp);
        let s = self.t0.map(|t0| t - t0);
        let loc = eng.hooks.game.location().unwrap_or_default();
        let checkpoint = Checkpoint {
            cp: cp.clone(),
            t,
            lt: self.last_level_loaded.map(|l| t - l),
            game_ms: eng.core.clock.game_ms(),
            chronicle: loc.chronicle.or_else(|| eng.hooks.game.forming_chronicle()),
            level: loc.level,
            scene: loc.scene,
            profile: self.sc.profile_at(s),
            end,
            counts: BTreeMap::new(),
        };
        let mut data = CheckpointData::new(checkpoint);
        eng.hooks.game.checkpoint_state(&mut data);
        data.ui = Some(Ui {
            cp: String::new(),
            panes: eng
                .hooks
                .menus
                .open_panes()
                .into_iter()
                .map(|p| p.to_ascii_lowercase())
                .collect(),
            conversation: eng.hooks.game.conversation(),
        });
        self.checkpoints.push(data);
        if self.shots {
            self.pending_shots.push(self.checkpoints.len() - 1);
            eng.core.want_capture = true;
        }
    }

    fn condition(&self, eng: &Engine, c: &Condition) -> bool {
        let t = eng.core.t;
        match c {
            Condition::ConversationActive(b) => eng.hooks.game.conversation().is_some() == *b,
            Condition::AnswerListShown(b) => eng.hooks.menus.answer_list_shown() == *b,
            Condition::NoConversationForTicks(n) => {
                eng.hooks.game.conversation().is_none()
                    && self.conversation_seen.is_none_or(|seen| seen + n <= t)
            }
            Condition::PaneOpen(f) => eng.hooks.menus.pane_open(f),
            Condition::LevelLoadedCount(n) => self.level_loaded_count >= *n,
            Condition::CursorCarriesItem(b) => eng.hooks.menus.cursor_carries_item() == *b,
            Condition::Bound(name) => self
                .bindings
                .get(name.trim_start_matches('$'))
                .is_some_and(|v| *v != 0),
            Condition::All(v) => v.iter().all(|c| self.condition(eng, c)),
            Condition::Any(v) => v.iter().any(|c| self.condition(eng, c)),
            Condition::Not(c) => !self.condition(eng, c),
        }
    }

    fn when(&self, eng: &Engine, step: &Step) -> bool {
        step.when.as_ref().is_none_or(|c| self.condition(eng, c))
    }

    /// The steps of scenario tick `s`: top-level steps in document order (a `repeat` instance and a starting
    /// `sequence` at the document position of their entry), then the sequences started earlier, in start order.
    fn run_steps(&mut self, eng: &mut Engine, s: u64) {
        let sc = Rc::clone(&self.sc);
        for step in &sc.steps {
            let at = step.at.unwrap_or(0);
            match &step.action {
                Action::Repeat { every, to, steps } => {
                    if *every > 0
                        && s >= at
                        && s <= *to
                        && (s - at).is_multiple_of(*every)
                        && self.when(eng, step)
                    {
                        for child in steps {
                            if self.when(eng, child) {
                                self.act(eng, &child.action, Some(s));
                            }
                        }
                    }
                }
                Action::Sequence { steps } => {
                    if at == s && self.when(eng, step) {
                        self.sequences.push(RunningSequence {
                            steps: steps.clone(),
                            next: 0,
                            last: s,
                            waiting_since: None,
                            blocked: None,
                        });
                        let i = self.sequences.len() - 1;
                        // Children due now run at the entry's document position; a wait is tested only after the
                        // top-level steps of the tick.
                        self.advance_sequence(eng, i, s, true);
                    }
                }
                action => {
                    if at == s && self.when(eng, step) {
                        self.act(eng, action, None);
                    }
                }
            }
        }
        // The running conversation drivers act, then the sequences in start order: those started earlier, and
        // the waits of those started at this tick.
        self.drive_all(eng, s);
        for i in 0..self.sequences.len() {
            self.advance_sequence(eng, i, s, false);
        }
        self.sequences
            .retain(|q| q.next < q.steps.len() || q.blocked.is_some());
        self.drivers.retain(|d| d.done.is_none());
    }

    /// Runs the children of sequence `i` that are due at `s`. `defer_waits`: stop at a `wait_until` without
    /// testing it (the sequence's own entry, before the remaining top-level steps of the tick, §7.8).
    ///
    /// A sequence acts only at tick points at which steps are due; outside the settled periods it is suspended:
    /// when steps are due again, a child whose `after` elapsed in the gap runs at that tick
    /// point, and a suspended wait is tested and timed from its original due tick.
    fn advance_sequence(&mut self, eng: &mut Engine, i: usize, s: u64, defer_waits: bool) {
        loop {
            if let Some(id) = self.sequences[i].blocked {
                match self.drivers.iter().find(|d| d.id == id) {
                    Some(d) if d.done.is_none() => return,
                    found => {
                        let at = found.and_then(|d| d.done).unwrap_or(s);
                        let q = &mut self.sequences[i];
                        q.blocked = None;
                        q.last = at;
                    }
                }
            }
            let q = &self.sequences[i];
            let Some(child) = q.steps.get(q.next).cloned() else {
                return;
            };
            let due = q.last + child.delay();
            if let Action::WaitUntil {
                cond,
                timeout_ticks,
            } = &child.action
            {
                if due > s || defer_waits {
                    return;
                }
                // §7.8: at every tick point from the due tick d on, the condition first; then the timeout once
                // s >= d + n (n = 0: at d itself).
                let since = *self.sequences[i].waiting_since.get_or_insert(due);
                let done = if !self.when(eng, &child) || self.condition(eng, cond) {
                    true
                } else if s >= since + timeout_ticks {
                    self.timeouts += 1;
                    let name = format!("scn_timeout_{}", self.timeouts);
                    self.write_checkpoint(eng, &name, false);
                    true
                } else {
                    false
                };
                if !done {
                    return;
                }
                let q = &mut self.sequences[i];
                q.waiting_since = None;
                q.last = s;
                q.next += 1;
                continue;
            }
            if due > s {
                return;
            }
            // A child due at an earlier tick fell due while the sequence was suspended: it runs now.
            if self.when(eng, &child) {
                if let Action::ConversationDriver(d) = &child.action {
                    let id = self.start_driver(d.clone(), s);
                    self.drive(eng, id, s);
                    if d.blocks(true) {
                        let q = &mut self.sequences[i];
                        q.next += 1;
                        q.last = s;
                        q.blocked = Some(id);
                        continue;
                    }
                } else {
                    self.act(eng, &child.action, None);
                }
            }
            let q = &mut self.sequences[i];
            q.last = s;
            q.next += 1;
        }
    }

    fn fail(&mut self, eng: &Engine, what: String) {
        log::warn!("t={}: step failed: {what}", eng.core.t);
        self.failed_steps.push(format!("t={}: {what}", eng.core.t));
    }

    /// The virtual-screen point of a target: a real number rounded to single precision, never truncated
    /// (revision 6: `xy` and `offset` need not be integers).
    fn resolve(&self, eng: &Engine, target: &Target) -> Option<(f32, f32)> {
        match target {
            Target::Xy { xy } => {
                let [x, y] = *xy;
                (x.is_finite() && y.is_finite()).then_some((x as f32, y as f32))
            }
            Target::Remembered { remembered } => self.remembered.get(remembered).copied(),
            Target::ItemIcon { item_icon } => {
                let owner = eng.hooks.game.ref_guid(&item_icon.owner, &self.bindings);
                let sel = match item_icon.item.strip_prefix('$') {
                    Some(b) => crate::hooks::ItemSel::Thing(
                        self.bindings.get(b).copied().unwrap_or(0) as i32,
                    ),
                    None => crate::hooks::ItemSel::Template(&item_icon.item),
                };
                eng.hooks.menus.item_icon(owner, sel)
            }
            other => eng.hooks.menus.resolve_target(other),
        }
    }

    /// Carries out one step action at this tick point. `repeat_s`: the scenario tick of a `repeat` instance, for
    /// `{s}` in names.
    fn act(&mut self, eng: &mut Engine, action: &Action, repeat_s: Option<u64>) {
        let expand = |name: &str| match repeat_s {
            Some(s) => name.replace("{s}", &s.to_string()),
            None => name.to_string(),
        };
        let time = eng.core.clock.last_reading();
        match action {
            Action::KeyTap { key } | Action::KeyDown { key } | Action::KeyUp { key } => {
                let Some(dik) = Dik::from_key_name(&key.0) else {
                    self.fail(eng, format!("unknown key {}", key.0));
                    return;
                };
                let down = !matches!(action, Action::KeyUp { .. });
                eng.core.input.inject(Injection::Key { dik, down }, time);
                if matches!(action, Action::KeyTap { .. }) {
                    self.releases.push(Injection::Key { dik, down: false });
                }
            }
            Action::MouseMove { to, remember } => match self.resolve(eng, to) {
                Some((x, y)) => {
                    // The device state holds whole pixels; the UI takes the virtual position as given, fraction
                    // included (scenario_format §6.4: hit tests truncate, the drawn cursor keeps the fraction).
                    let whole = |v: f32| v.trunc().clamp(i32::MIN as f32, i32::MAX as f32) as i32;
                    eng.core.input.inject(
                        Injection::MouseMove {
                            x: whole(x),
                            y: whole(y),
                        },
                        time,
                    );
                    eng.core.cursor = Some((x, y));
                    if let Some(r) = remember {
                        self.remembered.insert(r.clone(), (x, y));
                    }
                }
                None => self.fail(eng, format!("mouse_move target not resolved: {to:?}")),
            },
            Action::MouseClick { button } => {
                let button = match button {
                    Button::Left => MouseButton::Left,
                    Button::Right => MouseButton::Right,
                };
                eng.core
                    .input
                    .inject(Injection::MouseButton { button, down: true }, time);
                self.releases.push(Injection::MouseButton {
                    button,
                    down: false,
                });
            }
            // Engine runner only: a button held down and let go in later steps,
            // and the three counts of x movement that pass the drag threshold.
            Action::MouseDown { button } | Action::MouseUp { button } => {
                let button = match button {
                    Button::Left => MouseButton::Left,
                    Button::Right => MouseButton::Right,
                };
                let down = matches!(action, Action::MouseDown { .. });
                eng.core
                    .input
                    .inject(Injection::MouseButton { button, down }, time);
            }
            Action::MouseDragNudge => {
                eng.core
                    .input
                    .inject(Injection::MouseMotion { dx: 3, dy: 0 }, time);
            }
            Action::TextInput { text, control } => {
                if let Some(text) = text {
                    eng.core.input.inject(Injection::Text(text.clone()), time);
                }
                for c in control {
                    // The control codes 9, 13, 27 fit a byte.
                    eng.core.input.inject(Injection::Char(c.code() as u8), time);
                }
            }
            Action::CodexCall {
                class,
                method,
                sig,
                this,
                args,
                bind,
            } => {
                let result = {
                    let call = CodexCall {
                        class,
                        method,
                        sig,
                        this: this.as_ref(),
                        args,
                        bindings: &self.bindings,
                    };
                    let mut ctx = eng.core.ctx();
                    let r = eng.hooks.game.codex_call(&mut ctx, &call);
                    eng.hooks.menus.scenario_call_done(&mut ctx);
                    r
                };
                match result {
                    Ok(v) => {
                        if let Some(b) = bind {
                            // Bindings are kept without the `$` that names them (scenario format §7.5).
                            let key = expand(b).trim_start_matches('$').to_string();
                            self.bindings.insert(key, v.unwrap_or(0));
                        }
                    }
                    Err(e) => self.fail(eng, format!("codex_call {class}.{method}: {e}")),
                }
            }
            Action::Checkpoint { name, end_state } => {
                let cp = format!("scn_{}", expand(name));
                self.write_checkpoint(eng, &cp, *end_state);
            }
            Action::MouseMotion { dx, dy } => {
                // `SCENARIO EXT` §7.3a: the frame after this tick point reads the movement; steps of
                // one tick point add up. The frame decides what it moves (the camera's look modes or the cursor).
                eng.core
                    .input
                    .inject(Injection::MouseMotion { dx: *dx, dy: *dy }, time);
            }
            Action::ConversationDriver(d) => {
                // A top-level driver always runs alongside the other steps; it acts from this tick on.
                let s = self.t0.map_or(0, |t0| eng.core.t - t0);
                let id = self.start_driver(d.clone(), s);
                self.drive(eng, id, s);
            }
            Action::Repeat { .. } | Action::Sequence { .. } | Action::WaitUntil { .. } => {
                self.fail(eng, format!("{} not allowed here", action.name()));
            }
        }
    }

    fn start_driver(&mut self, d: ConversationDriver, s: u64) -> u64 {
        self.next_driver += 1;
        let id = self.next_driver;
        self.drivers.push(RunningDriver {
            id,
            d,
            start: s,
            lists: 0,
            action: None,
            seen: false,
            first_line: None,
            line_escape_done: false,
            line_escape_cp: false,
            done: None,
        });
        id
    }

    fn drive_all(&mut self, eng: &mut Engine, s: u64) {
        let ids: Vec<u64> = self
            .drivers
            .iter()
            .filter(|d| d.done.is_none())
            .map(|d| d.id)
            .collect();
        for id in ids {
            self.drive(eng, id, s);
        }
    }

    fn tap(&mut self, eng: &mut Engine, dik: Dik) {
        let time = eng.core.clock.last_reading();
        eng.core
            .input
            .inject(Injection::Key { dik, down: true }, time);
        self.releases.push(Injection::Key { dik, down: false });
    }

    /// `Codex.EndConversation(instance, 0, 0)` for a driver.
    fn end_conversation(&mut self, eng: &mut Engine, inst: Option<&ScriptInstance>) {
        let Some(inst) = inst else {
            self.fail(
                eng,
                "conversation_driver: end_conversation without codex_instance".into(),
            );
            return;
        };
        let value = match inst {
            ScriptInstance::ScriptOf { script_of } => TypedValue::ScriptOf(script_of.clone()),
            ScriptInstance::ScriptClass { script_class } => {
                TypedValue::ScriptClass(script_class.clone())
            }
        };
        let this = match inst {
            ScriptInstance::ScriptOf { script_of } => CallSelf::ScriptOf {
                script_of: script_of.clone(),
            },
            ScriptInstance::ScriptClass { script_class } => CallSelf::ScriptClass {
                script_class: script_class.clone(),
            },
        };
        let args = [value, TypedValue::Int(0), TypedValue::Int(0)];
        let result = {
            let call = CodexCall {
                class: "Codex",
                method: "EndConversation",
                sig: "(III)Z",
                this: Some(&this),
                args: &args,
                bindings: &self.bindings,
            };
            let mut ctx = eng.core.ctx();
            let r = eng.hooks.game.codex_call(&mut ctx, &call);
            eng.hooks.menus.scenario_call_done(&mut ctx);
            r
        };
        if let Err(e) = result {
            self.fail(eng, format!("conversation_driver: EndConversation: {e}"));
        }
    }

    /// One tick point of a conversation driver.
    fn drive(&mut self, eng: &mut Engine, id: u64, s: u64) {
        let Some(i) = self.drivers.iter().position(|d| d.id == id) else {
            return;
        };
        let d = self.drivers[i].d.clone();
        let prefix = d.checkpoint_prefix.clone();
        let cp = |this: &mut Self, eng: &mut Engine, name: String| {
            if let Some(p) = &prefix {
                this.write_checkpoint(eng, &format!("scn_{p}{name}"), false);
            }
        };
        if self.drivers[i].line_escape_cp {
            self.drivers[i].line_escape_cp = false;
            cp(self, eng, "line_escape".into());
        }
        let running = eng.hooks.game.conversation().is_some();
        if running {
            self.drivers[i].seen = true;
        }
        // Completion.
        if self.drivers[i].action.is_none() {
            if d.end_when_idle {
                if self.drivers[i].seen && !running {
                    self.drivers[i].done = Some(s);
                    return;
                }
                if !self.drivers[i].seen && s >= self.drivers[i].start + 60 {
                    cp(self, eng, "no_conversation".into());
                    self.drivers[i].done = Some(s);
                    return;
                }
            } else if d.last_tick().is_some_and(|u| s > u) {
                self.drivers[i].done = Some(s);
                return;
            }
        }
        // A new answer list.
        if self.drivers[i].action.is_none() && running && eng.hooks.menus.answer_list_shown() {
            let k = self.drivers[i].lists;
            self.drivers[i].lists += 1;
            let a = d
                .answers
                .get(k)
                .cloned()
                .unwrap_or(Answer::Pick(d.default_answer));
            self.drivers[i].action = Some((k, s, a));
        }
        if let Some((k, t0, a)) = self.drivers[i].action.clone() {
            let dt = s - t0;
            let mut ended = false;
            match a {
                Answer::Pick(n) => {
                    if dt == 0 {
                        cp(self, eng, format!("answers{k}"));
                        let target = Target::ListLine {
                            list_line: ListLine {
                                pane: "conversationPane.nui".into(),
                                name: "convResponse".into(),
                                line: n,
                            },
                        };
                        self.act(
                            eng,
                            &Action::MouseMove {
                                to: target,
                                remember: None,
                            },
                            None,
                        );
                    } else if dt == 3 {
                        self.act(
                            eng,
                            &Action::MouseClick {
                                button: Button::Left,
                            },
                            None,
                        );
                    } else if dt == 6 {
                        cp(self, eng, format!("picked{k}"));
                        self.drivers[i].action = None;
                        ended = true;
                    }
                }
                Answer::Escape(_) => {
                    if dt == 0 {
                        cp(self, eng, format!("answers{k}"));
                        if let Some([x, y]) = d.escape_cursor {
                            self.act(
                                eng,
                                &Action::MouseMove {
                                    to: Target::Xy { xy: [x, y] },
                                    remember: None,
                                },
                                None,
                            );
                        }
                    } else if dt == 2 {
                        self.tap(eng, Dik::ESCAPE);
                    } else if dt == 5 {
                        if d.escape_fallback.is_some() && running {
                            self.end_conversation(eng, d.codex_instance.as_ref());
                        }
                    } else if dt == 6 {
                        cp(self, eng, format!("ended{k}"));
                        self.drivers[i].action = None;
                        ended = true;
                    }
                }
                Answer::EndConversation(_) => {
                    if dt == 0 {
                        cp(self, eng, format!("answers{k}"));
                    } else if dt == 2 {
                        self.end_conversation(eng, d.codex_instance.as_ref());
                    } else if dt == 6 {
                        cp(self, eng, format!("ended{k}"));
                        self.drivers[i].action = None;
                        ended = true;
                    }
                }
            }
            // `scenario format` rev 13 §7.10: the action is over at t0 + 6, and in that same tick point the driver
            // acts as at a tick point without an action: with no answer list shown, the skip of `skip_every`.
            if !ended || eng.hooks.menus.answer_list_shown() {
                return;
            }
        }
        // Spoken lines: the skip key, or the one line escape.
        if running {
            let first = *self.drivers[i].first_line.get_or_insert(s);
            if let Some(n) = d.line_escape_after
                && !self.drivers[i].line_escape_done
                && s == first + n
            {
                self.drivers[i].line_escape_done = true;
                self.drivers[i].line_escape_cp = true;
                self.tap(eng, Dik::ESCAPE);
                return;
            }
            if d.skip_due(s) {
                let Some(dik) = Dik::from_key_name(&d.skip_key.0) else {
                    return;
                };
                self.tap(eng, dik);
            }
        }
    }

    /// The run data for the writer: the header given, every checkpoint, the engine's events, the end record values.
    pub fn finish(mut self, eng: &mut Engine, header: Header) -> RunData {
        // A shot not taken has the game resolution in force now (the display options may have changed the start
        // size, `menus` §10.4.3).
        self.res = eng.core.input.config().game_size;
        for i in std::mem::take(&mut self.pending_shots) {
            let c = &mut self.checkpoints[i];
            c.shot = Some(Shot {
                cp: c.checkpoint.cp.clone(),
                file: None,
                gamma_file: (),
                w: self.res.0,
                h: self.res.1,
                taken: false,
                sha256: None,
            });
        }
        RunData {
            header,
            checkpoints: self.checkpoints,
            loaded: Vec::new(),
            status: self.status.unwrap_or(Status::Crash),
            end_t: eng.core.t,
            events: std::mem::take(&mut eng.core.events.events),
        }
    }
}

/// Runs a scenario to its end: tick point, frame, tick point, ... then the shutdown. Returns the status.
pub fn run(eng: &mut Engine, driver: &mut ScenarioDriver) -> Status {
    // `VTM_FRAME_STATS` set: the wall time of every frame after the first `level_loaded` is logged as a summary at
    // the end (a developer diagnostic; nothing of it reaches the dump).
    let mut stats = std::env::var_os("VTM_FRAME_STATS").map(|_| FrameStats::default());
    let pace = Pace::from_env();
    loop {
        // `neutral dump` §6.7: the span of tick t is its tick point and the frame that follows.
        vtm_platform::draws::begin_tick(eng.core.t);
        // `neutral dump` rev 28 §6.8: the particle trace record's spans are those of §6.7.
        crate::ptrace::begin_tick(eng.core.t);
        // `neutral dump` rev 30 §6.9: the walker trace record's spans are those of §6.7.
        crate::wtrace::begin_tick(eng.core.t);
        if driver.tick_point(eng) == Flow::Stop {
            crate::ptrace::end_span();
            crate::wtrace::end_span();
            break;
        }
        vtm_platform::draws::begin_frame();
        let start = std::time::Instant::now();
        let ran = eng.frame();
        if let Some(s) = stats.as_mut() {
            s.add(driver.level_loaded_count, start.elapsed());
        }
        if let Some(p) = pace {
            p.wait(start, driver.level_loaded_count > 0);
        }
        if !ran {
            continue;
        }
        driver.after_frame(eng);
    }
    if let Some(s) = stats {
        s.log();
    }
    eng.shutdown();
    driver.status().unwrap_or(Status::Crash)
}

/// The pacing of a pair run's engine role (`mp harness` §3.5: a runner MAY pace the frames; the clock stays
/// what the run says): with the game clock on real time (`VTM_CLOCK=real`) and `VTM_FRAME_MS=<menus>[,<level>]`, a
/// frame starts no sooner than that many milliseconds of real time after the previous one (the second value once a
/// location has been loaded), so that the role's scenario ticks keep about the original's rate (§3.5: 150 … 300
/// ticks per second). Neither set: frames are not paced (every other run).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pace {
    menus: std::time::Duration,
    level: std::time::Duration,
}

impl Pace {
    fn from_env() -> Option<Pace> {
        if std::env::var("VTM_CLOCK").ok()? != "real" {
            return None;
        }
        Pace::parse(&std::env::var("VTM_FRAME_MS").ok()?)
    }

    fn parse(v: &str) -> Option<Pace> {
        let ms = |s: &str| {
            s.trim()
                .parse::<f64>()
                .ok()
                .filter(|m| m.is_finite() && *m > 0.0 && *m < 1000.0)
                .map(|m| std::time::Duration::from_secs_f64(m / 1000.0))
        };
        let (a, b) = v.split_once(',').unwrap_or((v, v));
        Some(Pace {
            menus: ms(a)?,
            level: ms(b)?,
        })
    }

    fn wait(self, start: std::time::Instant, in_level: bool) {
        let d = if in_level { self.level } else { self.menus };
        if let Some(rest) = d.checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// Wall times of frames (developer diagnostic of [`run`]).
#[derive(Default)]
struct FrameStats {
    /// Until the first `level_loaded`.
    before_level: std::time::Duration,
    /// Each frame after it, in microseconds.
    level_us: Vec<u64>,
}

impl FrameStats {
    fn add(&mut self, level_loaded_count: u64, d: std::time::Duration) {
        if level_loaded_count == 0 {
            self.before_level += d;
        } else {
            self.level_us
                .push(u64::try_from(d.as_micros()).unwrap_or(u64::MAX));
        }
    }

    fn log(mut self) {
        self.level_us.sort_unstable();
        let n = self.level_us.len();
        let ms = |us: u64| us as f64 / 1000.0;
        let (mean, p95, max) = if n == 0 {
            (0.0, 0.0, 0.0)
        } else {
            let sum: u64 = self.level_us.iter().sum();
            (
                ms(sum) / n as f64,
                ms(self.level_us[(n * 95 / 100).min(n - 1)]),
                ms(self.level_us[n - 1]),
            )
        };
        log::info!(
            "frame stats: start-up {:.0} ms; {n} level frames, mean {mean:.2} ms, p95 {p95:.2} ms, max {max:.2} ms",
            self.before_level.as_secs_f64() * 1000.0
        );
    }
}
