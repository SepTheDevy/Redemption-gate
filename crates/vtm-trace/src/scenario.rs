//! Neutral scenario files (`vtm-scenario` version 1, scenario format revision 3): types, parser and validation.
//!
//! [`Scenario::parse`] rejects unknown fields (top level, setup, selectors, step bodies; a step may carry `note`)
//! and malformed values, and fills the defaults of §7.1 and §7.10; [`Scenario::validate`] checks the cross-field
//! rules of the format, among them the step placement table of §7.11.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// Errors of the scenario parser.
#[derive(Debug, thiserror::Error)]
pub enum ScenarioError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("invalid scenario: {}", .0.join("; "))]
    Invalid(Vec<String>),
}

fn default_display() -> Display {
    Display {
        width: 640,
        height: 480,
        windowed: true,
    }
}
fn default_menu_delay() -> u64 {
    5
}
fn default_settle() -> u64 {
    30
}

/// A scenario file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    pub summary: String,
    pub setup: Setup,
    pub test_mode: TestMode,
    pub checkpoints: Periodic,
    pub end: EndCondition,
    #[serde(default)]
    pub things: BTreeMap<String, Selector>,
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outcome_intervals: Vec<Interval>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untranslated: Vec<Untranslated>,
    /// §1: an array of strings. A single string is read as a one-line array (the probe scenario
    /// `walkmark_probe11` writes its one note that way).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "notes_lines"
    )]
    pub notes: Vec<String>,
}

/// The `notes` field: an array of strings, or one string taken as a one-line array.
fn notes_lines<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Notes {
        Lines(Vec<String>),
        Line(String),
    }
    Ok(match Notes::deserialize(d)? {
        Notes::Lines(v) => v,
        Notes::Line(s) => vec![s],
    })
}

/// `setup`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub start: Start,
    #[serde(default)]
    pub videos: bool,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default = "default_display")]
    pub display: Display,
    #[serde(default)]
    pub save_dir: SaveDir,
    #[serde(default = "default_menu_delay")]
    pub menu_ready_delay_frames: u64,
    #[serde(default = "default_settle")]
    pub level_settle_frames: u64,
}

/// `setup.start`: level mode `{"mode": "level", "level": "<file>.nil", "scene": "<file>.nsd"}` (a developer
/// start into one level and scene, issued at the `menu_ready` tick point) or menu mode `{"mode": "menu"}` (no start;
/// the steps act on the main menu). The validator checks that `level` and `scene` are present exactly in level mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub mode: StartMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
}

/// `setup.start.mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartMode {
    /// Developer start; scenario tick `s = 0` at the first `level_loaded` checkpoint.
    Level,
    /// No start; `s = 0` at the `menu_ready` checkpoint, steps due during the menu session (rev 4).
    Menu,
}

/// The checkpoint at which scenario tick `s = 0` lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickZero {
    /// The first `level_loaded` checkpoint (level mode).
    FirstLevelLoaded,
    /// The `menu_ready` checkpoint (menu mode).
    MenuReady,
}

impl Start {
    /// Where scenario time starts in this mode.
    pub fn tick_zero(&self) -> TickZero {
        match self.mode {
            StartMode::Level => TickZero::FirstLevelLoaded,
            StartMode::Menu => TickZero::MenuReady,
        }
    }

    /// Whether a developer start is issued at the `menu_ready` tick point (level mode only).
    pub fn issues_start(&self) -> bool {
        self.mode == StartMode::Level
    }
}

/// `setup.display`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    pub windowed: bool,
}

/// `setup.save_dir`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveDir {
    #[default]
    Empty,
}

/// `test_mode`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestMode {
    pub clock: Clock,
    pub java_clock: JavaClock,
    /// The start state of the engine's C-library random generator (Microsoft C runtime `rand()`; 1 = its default
    /// state, never reseeded). Revision 7: observed in `m6/combat_rolls`. The parser and validation are unchanged.
    pub rand_seed: u32,
    pub keep_active: bool,
    pub real_input: bool,
}

/// `test_mode.clock`: the millisecond clock reads `ms_base + step_ms × c + k` and Java's wall clock
/// `962366400000 + step_ms × c`, where `c` is the game's frame counter at the read: `F` at a tick point and `F + 1`
/// during the frame that follows it (the counter is increased at the very start of a frame), so a read during frame
/// t sees `t + 1` until the first save-game load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub pinned: bool,
    pub step_ms: u32,
    pub ms_base: u64,
    pub local_time: String,
    pub weekday: String,
}

/// `test_mode.java_clock`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JavaClock {
    Pinned,
}

/// `checkpoints`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Periodic {
    pub every_frames: u64,
}

/// `end`: exactly one of `after_ticks` and `after_level_frames`, plus `wall_timeout_ms`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndCondition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_ticks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_level_frames: Option<u64>,
    pub wall_timeout_ms: u64,
}

/// A thing selector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selector {
    pub template: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub near: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_class: Option<String>,
}

/// An outcome interval in scenario ticks; `to: None` = to the end of the run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    pub from: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u64>,
}

/// An `untranslated` entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Untranslated {
    pub step: String,
    pub proposal: String,
}

/// A thing reference.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ThingRef {
    /// `"player"`: party slot 0.
    Player,
    /// `"party:<n>"`.
    Party(u32),
    /// `"@<key>"`: a selector of `things`.
    Selector(String),
    /// `"$<name>"`: a binding.
    Binding(String),
    /// `"world"`.
    World,
}

impl ThingRef {
    /// Parses the string form.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "player" => Ok(ThingRef::Player),
            "world" => Ok(ThingRef::World),
            _ => {
                if let Some(n) = s.strip_prefix("party:") {
                    n.parse()
                        .map(ThingRef::Party)
                        .map_err(|_| format!("bad party slot in {s:?}"))
                } else if let Some(k) = s.strip_prefix('@').filter(|k| !k.is_empty()) {
                    Ok(ThingRef::Selector(k.into()))
                } else if s.len() > 1 && s.starts_with('$') {
                    Ok(ThingRef::Binding(s.into()))
                } else {
                    Err(format!("bad thing reference {s:?}"))
                }
            }
        }
    }
}

impl fmt::Display for ThingRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThingRef::Player => f.write_str("player"),
            ThingRef::Party(n) => write!(f, "party:{n}"),
            ThingRef::Selector(k) => write!(f, "@{k}"),
            ThingRef::Binding(b) => f.write_str(b),
            ThingRef::World => f.write_str("world"),
        }
    }
}

impl Serialize for ThingRef {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ThingRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        ThingRef::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// A key name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Key(pub String);

impl Key {
    /// True for the key names of §7.2.
    pub fn is_valid(s: &str) -> bool {
        const NAMED: [&str; 14] = [
            "ESCAPE",
            "ENTER",
            "SPACE",
            "TAB",
            "GRAVE",
            "MINUS",
            "EQUALS",
            "LEFT_BRACKET",
            "RIGHT_BRACKET",
            "UP",
            "DOWN",
            "LEFT",
            "RIGHT",
            "NUMPAD0",
        ];
        let b = s.as_bytes();
        if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
            return true;
        }
        if let Some(n) = s.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            return (1..=12).contains(&n) && !s[1..].starts_with('0');
        }
        if let Some(n) = s.strip_prefix("NUMPAD") {
            return n.len() == 1 && n.as_bytes()[0].is_ascii_digit();
        }
        NAMED.contains(&s)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        if Key::is_valid(&s) {
            Ok(Key(s))
        } else {
            Err(serde::de::Error::custom(format!("unknown key name {s:?}")))
        }
    }
}

/// A pane element named by layout file and element name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaneElement {
    pub pane: String,
    pub name: String,
}

/// A list line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListLine {
    pub pane: String,
    pub name: String,
    pub line: u32,
}

/// An inventory icon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemIcon {
    pub owner: ThingRef,
    /// A template name or a `$binding`.
    pub item: String,
}

/// A screen target, in the 640 × 480 virtual screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    Xy {
        xy: [f64; 2],
    },
    Element {
        element: PaneElement,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<[f64; 2]>,
    },
    ListLine {
        list_line: ListLine,
    },
    ListFirstVisible {
        list_first_visible: PaneElement,
    },
    ItemIcon {
        item_icon: ItemIcon,
    },
    Remembered {
        remembered: String,
    },
}

impl Target {
    fn from_value(v: &Value) -> Result<Self, String> {
        let obj = v.as_object().ok_or("target is not an object")?;
        let allowed: &[&str] = match obj
            .keys()
            .find(|k| k.as_str() != "offset")
            .map(String::as_str)
        {
            Some("element") => &["element", "offset"],
            Some(k @ ("xy" | "list_line" | "list_first_visible" | "item_icon" | "remembered")) => {
                match k {
                    "xy" => &["xy"],
                    "list_line" => &["list_line"],
                    "list_first_visible" => &["list_first_visible"],
                    "item_icon" => &["item_icon"],
                    _ => &["remembered"],
                }
            }
            other => return Err(format!("unknown target form {other:?}")),
        };
        if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!("unknown field {k:?} in target"));
        }
        serde_json::from_value(v.clone()).map_err(|e| format!("target: {e}"))
    }
}

/// `vec3` argument: a literal or a thing's position plus an offset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Vec3Arg {
    Literal([f64; 3]),
    PosOf(PosOf),
}

/// `{"pos_of": <ref>, "offset": [dx, dy, dz]}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PosOf {
    pub pos_of: ThingRef,
    /// Optional, default [0, 0, 0].
    #[serde(default)]
    pub offset: [f64; 3],
}

/// A typed Codex call argument.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypedValue {
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
    Vec3(Vec3Arg),
    Guid(ThingRef),
    ScriptOf(ThingRef),
    ScriptClass(String),
    /// `"$<name>"`.
    ValueOf(String),
}

impl TypedValue {
    /// The JNI type descriptor this value supplies.
    pub fn jni(&self) -> &'static str {
        match self {
            TypedValue::Int(_)
            | TypedValue::Guid(_)
            | TypedValue::ScriptOf(_)
            | TypedValue::ScriptClass(_)
            | TypedValue::ValueOf(_) => "I",
            TypedValue::Float(_) => "F",
            TypedValue::Bool(_) => "Z",
            TypedValue::String(_) => "Ljava/lang/String;",
            TypedValue::Vec3(_) => "[F",
        }
    }
}

/// The receiver of a Codex call: a thing reference (or `"world"`), a script instance, or `null` (static).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CallSelf {
    Thing(ThingRef),
    ScriptOf { script_of: ThingRef },
    ScriptClass { script_class: String },
}

/// A script instance (`codex_instance`): `{"script_of": ...}` or `{"script_class": ...}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScriptInstance {
    ScriptOf { script_of: ThingRef },
    ScriptClass { script_class: String },
}

/// A condition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    ConversationActive(bool),
    AnswerListShown(bool),
    NoConversationForTicks(u64),
    PaneOpen(String),
    LevelLoadedCount(u64),
    CursorCarriesItem(bool),
    Bound(String),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}

/// A conversation driver answer action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Pick(u32),
    Escape(bool),
    EndConversation(bool),
}

/// Mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
}

/// A control character of `text_input`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    #[serde(rename = "ENTER")]
    Enter,
    #[serde(rename = "ESCAPE")]
    Escape,
    #[serde(rename = "TAB")]
    Tab,
}

impl Control {
    /// The character code delivered.
    pub fn code(self) -> u32 {
        match self {
            Control::Enter => 13,
            Control::Escape => 27,
            Control::Tab => 9,
        }
    }
}

/// `escape_fallback`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscapeFallback {
    EndConversation,
}

fn default_skip_key() -> Key {
    Key("SPACE".into())
}

/// `conversation_driver`. Every field is optional in the file; an absent field takes the default of the
/// table (`answers` `[]`, `default_answer` 0, `skip_key` `SPACE`, `skip_every` 0 = never, `end_when_idle` false;
/// the `Option` fields absent = that feature off, `until_tick` absent = to the end of the run).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversationDriver {
    #[serde(default)]
    pub answers: Vec<Answer>,
    /// Line picked for every answer list after `answers` is used up.
    #[serde(default)]
    pub default_answer: u32,
    #[serde(default = "default_skip_key")]
    pub skip_key: Key,
    /// `skip_key` is tapped at scenario ticks that are multiples of this; 0 = never.
    #[serde(default)]
    pub skip_every: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_instance: Option<ScriptInstance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape_cursor: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escape_fallback: Option<EscapeFallback>,
    #[serde(default)]
    pub end_when_idle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_tick: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_escape_after: Option<u64>,
}

impl Default for ConversationDriver {
    /// A driver with every field absent.
    fn default() -> Self {
        ConversationDriver {
            answers: Vec::new(),
            default_answer: 0,
            skip_key: default_skip_key(),
            skip_every: 0,
            checkpoint_prefix: None,
            codex_instance: None,
            escape_cursor: None,
            escape_fallback: None,
            end_when_idle: false,
            until_tick: None,
            line_escape_after: None,
        }
    }
}

impl ConversationDriver {
    /// True when this driver blocks the sequence it is a child of until it completes: only with
    /// `end_when_idle: true`, and never at the top level.
    pub fn blocks(&self, in_sequence: bool) -> bool {
        in_sequence && self.end_when_idle
    }

    /// The last scenario tick on which the driver acts: `until_tick` with `end_when_idle: false` (absent = to the
    /// end of the run, `None`); `until_tick` is ignored with `end_when_idle: true`.
    pub fn last_tick(&self) -> Option<u64> {
        if self.end_when_idle {
            None
        } else {
            self.until_tick
        }
    }

    /// True when `skip_key` is due at scenario tick `s`.
    pub fn skip_due(&self, s: u64) -> bool {
        self.skip_every > 0 && s.is_multiple_of(self.skip_every)
    }
}

/// The action of a step (`do`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    KeyTap {
        key: Key,
    },
    KeyDown {
        key: Key,
    },
    KeyUp {
        key: Key,
    },
    MouseMove {
        to: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remember: Option<String>,
    },
    MouseClick {
        button: Button,
    },
    /// Relative mouse movement in device units (`SCENARIO EXT`, §7.3a as proposed there; used by
    /// the scenarios `cam_mouselook` and `cam_headlook`).
    MouseMotion {
        dx: i32,
        dy: i32,
    },
    /// Engine runner only: the button goes down and stays down,
    /// seen by the next frame. Not a step of the reference's scenario format.
    MouseDown {
        button: Button,
    },
    /// Engine runner only (as [`Action::MouseDown`]): the button goes up, seen by the next frame.
    MouseUp {
        button: Button,
    },
    /// Engine runner only (as [`Action::MouseDown`]): three counts of x movement (a relative movement of 3, 0), which
    /// pass the drag threshold of `discipline pane` §3.1 at the next frame while a button is down.
    MouseDragNudge,
    TextInput {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        control: Vec<Control>,
    },
    CodexCall {
        class: String,
        method: String,
        sig: String,
        #[serde(rename = "self")]
        this: Option<CallSelf>,
        args: Vec<TypedValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bind: Option<String>,
    },
    Checkpoint {
        name: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        end_state: bool,
    },
    Repeat {
        every: u64,
        to: u64,
        steps: Vec<Step>,
    },
    WaitUntil {
        cond: Condition,
        timeout_ticks: u64,
    },
    Sequence {
        steps: Vec<Step>,
    },
    ConversationDriver(ConversationDriver),
}

impl Action {
    /// The `do` name.
    pub fn name(&self) -> &'static str {
        match self {
            Action::KeyTap { .. } => "key_tap",
            Action::KeyDown { .. } => "key_down",
            Action::KeyUp { .. } => "key_up",
            Action::MouseMove { .. } => "mouse_move",
            Action::MouseClick { .. } => "mouse_click",
            Action::MouseMotion { .. } => "mouse_motion",
            Action::MouseDown { .. } => "mouse_down",
            Action::MouseUp { .. } => "mouse_up",
            Action::MouseDragNudge => "mouse_drag_nudge",
            Action::TextInput { .. } => "text_input",
            Action::CodexCall { .. } => "codex_call",
            Action::Checkpoint { .. } => "checkpoint",
            Action::Repeat { .. } => "repeat",
            Action::WaitUntil { .. } => "wait_until",
            Action::Sequence { .. } => "sequence",
            Action::ConversationDriver(_) => "conversation_driver",
        }
    }
}

/// A step: common fields plus the action.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Scenario tick of a top-level step (required there, not allowed elsewhere).
    pub at: Option<u64>,
    /// Delay of a sequence child as written (optional, default 0, see [`Step::delay`]; not allowed elsewhere).
    pub after: Option<u64>,
    pub when: Option<Condition>,
    /// `"proposed"` when present.
    pub status: Option<String>,
    pub replaces: Option<String>,
    pub note: Option<String>,
    pub action: Action,
}

impl Step {
    /// The `after` delay of a sequence child: ticks after the previous child ran, for the first child after the
    /// sequence started; absent = 0.
    pub fn delay(&self) -> u64 {
        self.after.unwrap_or(0)
    }
}

const COMMON: [&str; 6] = ["at", "after", "if", "status", "replaces", "note"];

impl<'de> Deserialize<'de> for Step {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut m = Map::<String, Value>::deserialize(d)?;
        let mut common = Map::new();
        for k in COMMON {
            if let Some(v) = m.remove(k) {
                common.insert(k.to_string(), v);
            }
        }
        let tick = |k: &str| -> Result<Option<u64>, D::Error> {
            common
                .get(k)
                .map(|v| {
                    v.as_u64()
                        .ok_or_else(|| D::Error::custom(format!("{k} must be a tick")))
                })
                .transpose()
        };
        let text = |k: &str| -> Result<Option<String>, D::Error> {
            common
                .get(k)
                .map(|v| {
                    v.as_str()
                        .map(String::from)
                        .ok_or_else(|| D::Error::custom(format!("{k} must be a string")))
                })
                .transpose()
        };
        let when = common
            .get("if")
            .map(|v| serde_json::from_value(v.clone()).map_err(D::Error::custom))
            .transpose()?;
        let what = m
            .get("do")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        if what == "mouse_move"
            && let Some(to) = m.get("to")
        {
            Target::from_value(to).map_err(D::Error::custom)?;
        }
        let action: Action = serde_json::from_value(Value::Object(m))
            .map_err(|e| D::Error::custom(format!("step {what}: {e}")))?;
        Ok(Step {
            at: tick("at")?,
            after: tick("after")?,
            when,
            status: text("status")?,
            replaces: text("replaces")?,
            note: text("note")?,
            action,
        })
    }
}

impl Serialize for Step {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let mut v = serde_json::to_value(&self.action).map_err(S::Error::custom)?;
        let m = v
            .as_object_mut()
            .ok_or_else(|| S::Error::custom("action is not an object"))?;
        if let Some(t) = self.at {
            m.insert("at".into(), t.into());
        }
        if let Some(t) = self.after {
            m.insert("after".into(), t.into());
        }
        if let Some(c) = &self.when {
            m.insert(
                "if".into(),
                serde_json::to_value(c).map_err(S::Error::custom)?,
            );
        }
        for (k, f) in [
            ("status", &self.status),
            ("replaces", &self.replaces),
            ("note", &self.note),
        ] {
            if let Some(x) = f {
                m.insert(k.into(), x.clone().into());
            }
        }
        v.serialize(s)
    }
}

/// Where a step sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A top-level step.
    Top,
    /// A child of a `sequence`.
    Sequence,
    /// A child of a `repeat`.
    Repeat,
}

impl Action {
    /// The placement table of §7.11: whether a step of this kind may appear at `place`.
    pub fn allowed_at(&self, place: Place) -> bool {
        match self {
            Action::KeyTap { .. }
            | Action::KeyDown { .. }
            | Action::KeyUp { .. }
            | Action::MouseMove { .. }
            | Action::MouseClick { .. }
            | Action::MouseMotion { .. }
            | Action::MouseDown { .. }
            | Action::MouseUp { .. }
            | Action::MouseDragNudge
            | Action::TextInput { .. }
            | Action::CodexCall { .. }
            | Action::Checkpoint { .. } => true,
            Action::Repeat { .. } | Action::Sequence { .. } => place == Place::Top,
            Action::WaitUntil { .. } => place == Place::Sequence,
            Action::ConversationDriver(_) => place != Place::Repeat,
        }
    }
}

/// The parts of a JNI method signature: argument descriptors and the return descriptor.
pub fn parse_jni_sig(sig: &str) -> Result<(Vec<String>, String), String> {
    let rest = sig
        .strip_prefix('(')
        .ok_or_else(|| format!("signature {sig:?} does not start with '('"))?;
    let (args, ret) = rest
        .split_once(')')
        .ok_or_else(|| format!("signature {sig:?} has no ')'"))?;
    fn one(s: &str) -> Result<(String, &str), String> {
        let b = s.as_bytes();
        match b.first() {
            Some(b'Z' | b'B' | b'C' | b'S' | b'I' | b'J' | b'F' | b'D' | b'V') => {
                Ok((s[..1].to_string(), &s[1..]))
            }
            Some(b'L') => {
                let end = s.find(';').ok_or("unterminated class type")?;
                Ok((s[..=end].to_string(), &s[end + 1..]))
            }
            Some(b'[') => {
                let (inner, rest) = one(&s[1..])?;
                Ok((format!("[{inner}"), rest))
            }
            _ => Err(format!("bad type descriptor at {s:?}")),
        }
    }
    let mut out = Vec::new();
    let mut s = args;
    while !s.is_empty() {
        let (t, r) = one(s)?;
        if t == "V" {
            return Err("void argument".into());
        }
        out.push(t);
        s = r;
    }
    let (r, tail) = one(ret)?;
    if !tail.is_empty() {
        return Err(format!("trailing text after return type in {sig:?}"));
    }
    Ok((out, r))
}

fn is_cp_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_java_ident(s: &str) -> bool {
    let mut b = s.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_alphabetic() || c == b'_' || c == b'$')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$')
}

fn has_ext(s: &str, ext: &str) -> bool {
    s.len() > ext.len() && s.to_ascii_lowercase().ends_with(ext)
}

struct Checker<'a> {
    sc: &'a Scenario,
    errors: Vec<String>,
    checkpoints: Vec<String>,
    binds: BTreeSet<String>,
    remembered: BTreeSet<String>,
    refs: Vec<(String, String)>,
}

impl Checker<'_> {
    fn err(&mut self, at: &str, msg: impl fmt::Display) {
        self.errors.push(format!("{at}: {msg}"));
    }

    fn thing_ref(&mut self, at: &str, r: &ThingRef) {
        match r {
            ThingRef::Selector(k) if !self.sc.things.contains_key(k) => {
                self.err(at, format!("unknown selector @{k}"))
            }
            ThingRef::Binding(b) => self.refs.push((at.to_string(), b.clone())),
            _ => {}
        }
    }

    fn pane(&mut self, at: &str, pane: &str) {
        if !has_ext(pane, ".nui") {
            self.err(at, format!("pane {pane:?} is not a .nui file"));
        }
    }

    fn cond(&mut self, at: &str, c: &Condition) {
        match c {
            Condition::PaneOpen(p) => self.pane(at, p),
            Condition::Bound(b) => {
                if !b.starts_with('$') {
                    self.err(at, format!("binding {b:?} does not start with '$'"));
                }
                // `bound` tests whether the binding exists; a binding no step defines is simply never bound
                // (the probe `m34_scn_probe` waits on such a binding to time out with n = 0).
            }
            Condition::All(v) | Condition::Any(v) => {
                if v.is_empty() {
                    self.err(at, "empty all/any");
                }
                v.iter().for_each(|c| self.cond(at, c));
            }
            Condition::Not(c) => self.cond(at, c),
            _ => {}
        }
    }

    fn target(&mut self, at: &str, t: &Target) {
        match t {
            Target::Element { element: e, .. }
            | Target::ListFirstVisible {
                list_first_visible: e,
            } => self.pane(at, &e.pane.clone()),
            Target::ListLine { list_line } => self.pane(at, &list_line.pane.clone()),
            Target::ItemIcon { item_icon } => {
                self.thing_ref(at, &item_icon.owner.clone());
                if item_icon.item.starts_with('$') {
                    self.refs.push((at.to_string(), item_icon.item.clone()));
                }
            }
            Target::Remembered { remembered } => {
                self.refs.push((at.to_string(), format!("~{remembered}")))
            }
            Target::Xy { .. } => {}
        }
    }

    fn instance(&mut self, at: &str, i: &ScriptInstance) {
        if let ScriptInstance::ScriptOf { script_of } = i {
            self.thing_ref(at, script_of);
        }
    }

    /// Checks a step list; `ticks` are the scenario ticks a repeat body runs at (for `{s}` expansion).
    fn steps(&mut self, steps: &[Step], place: Place, ticks: &[u64], path: &str) {
        for (i, s) in steps.iter().enumerate() {
            let at = format!("{path}[{i}] {}", s.action.name());
            match place {
                Place::Top => {
                    if s.at.is_none() {
                        self.err(&at, "top-level step without `at`");
                    }
                    if s.after.is_some() {
                        self.err(&at, "`after` outside a sequence");
                    }
                }
                Place::Sequence => {
                    if s.at.is_some() {
                        self.err(&at, "`at` inside a sequence");
                    }
                }
                Place::Repeat => {
                    if s.at.is_some() || s.after.is_some() {
                        self.err(&at, "`at`/`after` inside a repeat");
                    }
                }
            }
            match s.status.as_deref() {
                None if s.replaces.is_some() => self.err(&at, "`replaces` without `status`"),
                Some(st) if st != "proposed" => self.err(&at, format!("status {st:?}")),
                _ => {}
            }
            if !s.action.allowed_at(place) {
                let where_ = match place {
                    Place::Top => "at the top level",
                    Place::Sequence => "inside a sequence",
                    Place::Repeat => "inside a repeat",
                };
                self.err(
                    &at,
                    format!("{} is not allowed {where_} (§7.11)", s.action.name()),
                );
            }
            if let Some(c) = &s.when {
                self.cond(&at, c);
            }
            self.action(&s.action, s.at, place, ticks, &at);
        }
    }

    fn expand(&self, name: &str, ticks: &[u64]) -> Vec<String> {
        if ticks.is_empty() || !name.contains("{s}") {
            vec![name.to_string()]
        } else {
            ticks
                .iter()
                .map(|t| name.replace("{s}", &t.to_string()))
                .collect()
        }
    }

    fn action(&mut self, a: &Action, step_at: Option<u64>, place: Place, ticks: &[u64], at: &str) {
        match a {
            Action::KeyTap { .. }
            | Action::KeyDown { .. }
            | Action::KeyUp { .. }
            | Action::MouseClick { .. }
            | Action::MouseMotion { .. }
            | Action::MouseDown { .. }
            | Action::MouseUp { .. }
            | Action::MouseDragNudge => {}
            Action::MouseMove { to, remember } => {
                self.target(at, to);
                if let Some(r) = remember {
                    self.remembered.insert(format!("~{r}"));
                }
            }
            Action::TextInput { text, control } => {
                if text.is_none() && control.is_empty() {
                    self.err(at, "text_input without text or control");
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
                if !is_java_ident(class) || !is_java_ident(method) {
                    self.err(at, "class/method is not a Java identifier");
                }
                match parse_jni_sig(sig) {
                    Err(e) => self.err(at, e),
                    Ok((types, _)) => {
                        if types.len() != args.len() {
                            self.err(at, format!("{} arguments for signature {sig}", args.len()));
                        } else {
                            for (n, (t, v)) in types.iter().zip(args).enumerate() {
                                if t != v.jni() {
                                    self.err(
                                        at,
                                        format!(
                                            "argument {n} is {} but the signature says {t}",
                                            v.jni()
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }
                match this {
                    Some(CallSelf::Thing(ThingRef::World)) if class != "CodexWorld" => {
                        self.err(at, "\"world\" as self of a non-CodexWorld method")
                    }
                    Some(CallSelf::Thing(r)) => self.thing_ref(at, &r.clone()),
                    Some(CallSelf::ScriptOf { script_of }) => {
                        self.thing_ref(at, &script_of.clone())
                    }
                    Some(CallSelf::ScriptClass { script_class })
                        if !is_java_ident(script_class) =>
                    {
                        self.err(at, "script_class is not a Java identifier")
                    }
                    _ => {}
                }
                for v in args {
                    match v {
                        TypedValue::Guid(r) | TypedValue::ScriptOf(r) => self.thing_ref(at, r),
                        TypedValue::Vec3(Vec3Arg::PosOf(p)) => {
                            self.thing_ref(at, &p.pos_of.clone())
                        }
                        TypedValue::ValueOf(b) => {
                            if !b.starts_with('$') {
                                self.err(at, format!("value_of {b:?} does not start with '$'"));
                            }
                            self.refs.push((at.to_string(), b.clone()));
                        }
                        TypedValue::ScriptClass(c) if !is_java_ident(c) => {
                            self.err(at, "script_class is not a Java identifier")
                        }
                        _ => {}
                    }
                }
                if let Some(b) = bind {
                    if !b.starts_with('$') || b.len() < 2 {
                        self.err(at, format!("bind {b:?} does not start with '$'"));
                    }
                    for n in self.expand(b, ticks) {
                        self.binds.insert(n);
                    }
                }
            }
            Action::Checkpoint { name, .. } => {
                if name.contains("{s}") && place != Place::Repeat && ticks.is_empty() {
                    self.err(at, "`{s}` outside a repeat");
                }
                for n in self.expand(name, ticks) {
                    if !is_cp_name(&n) {
                        self.err(at, format!("checkpoint name {n:?}"));
                    }
                    self.checkpoints.push(n);
                }
            }
            Action::Repeat { every, to, steps } => {
                let from = step_at.unwrap_or(0);
                if *every == 0 {
                    self.err(at, "repeat every 0");
                } else if *to < from {
                    self.err(at, "repeat ends before it starts");
                }
                let mut t = Vec::new();
                if *every > 0 {
                    let mut s = from;
                    while s <= *to {
                        t.push(s);
                        s += every;
                    }
                }
                self.steps(steps, Place::Repeat, &t, &format!("{at}.steps"));
            }
            Action::WaitUntil { cond, .. } => self.cond(at, cond),
            Action::Sequence { steps } => {
                self.steps(steps, Place::Sequence, ticks, &format!("{at}.steps"));
            }
            Action::ConversationDriver(d) => {
                for a in &d.answers {
                    if matches!(a, Answer::Escape(false) | Answer::EndConversation(false)) {
                        self.err(at, "answer action with value false");
                    }
                }
                if let Some(p) = &d.checkpoint_prefix
                    && !is_cp_name(p)
                {
                    self.err(at, format!("checkpoint_prefix {p:?}"));
                }
                if let Some(i) = &d.codex_instance {
                    self.instance(at, i);
                }
                let ends = d
                    .answers
                    .iter()
                    .any(|a| matches!(a, Answer::EndConversation(_)))
                    || d.escape_fallback.is_some();
                if ends && d.codex_instance.is_none() {
                    self.err(at, "EndConversation needs codex_instance");
                }
            }
        }
    }
}

impl Scenario {
    /// Parses scenario JSON (structure only; see [`Scenario::validate`]).
    pub fn parse(text: &str) -> Result<Self, ScenarioError> {
        serde_json::from_str(text).map_err(|e| ScenarioError::Parse(e.to_string()))
    }

    /// Reads, parses and validates `scenarios/<name>.json` (the name must equal the file stem).
    pub fn load(path: &Path) -> Result<Self, ScenarioError> {
        let text = std::fs::read_to_string(path)?;
        let sc = Scenario::parse(&text)?;
        let stem = path.file_stem().and_then(|s| s.to_str());
        sc.validate(stem)?;
        Ok(sc)
    }

    /// Checks the cross-field rules of the format; `stem` is the file stem the name must equal.
    pub fn validate(&self, stem: Option<&str>) -> Result<(), ScenarioError> {
        let mut c = Checker {
            sc: self,
            errors: Vec::new(),
            checkpoints: Vec::new(),
            binds: BTreeSet::new(),
            remembered: BTreeSet::new(),
            refs: Vec::new(),
        };
        if self.format != "vtm-scenario" {
            c.err("format", format!("{:?}", self.format));
        }
        if self.format_version != 1 {
            c.err("format_version", self.format_version);
        }
        if !is_cp_name(&self.name) {
            c.err("name", format!("{:?} does not match [a-z0-9_]+", self.name));
        }
        if let Some(s) = stem
            && s != self.name
        {
            c.err(
                "name",
                format!("{:?} differs from the file stem {s:?}", self.name),
            );
        }
        let st = &self.setup.start;
        match st.mode {
            StartMode::Level => match (&st.level, &st.scene) {
                (Some(l), Some(sc)) if has_ext(l, ".nil") && has_ext(sc, ".nsd") => {}
                _ => c.err(
                    "setup.start",
                    "level mode needs level (a .nil file) and scene (a .nsd file)",
                ),
            },
            StartMode::Menu => {
                // §2.2: no other field; videos false; the end is after_ticks only.
                if st.level.is_some() || st.scene.is_some() {
                    c.err("setup.start", "menu mode takes no level or scene");
                }
                if self.setup.videos {
                    c.err("setup.videos", "must be false in menu mode");
                }
                if self.end.after_level_frames.is_some() {
                    c.err("end", "menu mode ends after_ticks only");
                }
            }
        }
        if self.setup.videos && self.checkpoints.every_frames != 0 {
            c.err("checkpoints.every_frames", "must be 0 with videos: true");
        }
        if self.setup.display.width == 0 || self.setup.display.height == 0 {
            c.err("setup.display", "zero size");
        }
        let clk = &self.test_mode.clock;
        if clk.step_ms == 0 {
            c.err("test_mode.clock.step_ms", "0");
        }
        let lt = clk.local_time.as_bytes();
        let date_ok = lt.len() == 19
            && lt.iter().enumerate().all(|(i, b)| match i {
                4 | 7 => *b == b'-',
                10 => *b == b'T',
                13 | 16 => *b == b':',
                _ => b.is_ascii_digit(),
            });
        if !date_ok {
            c.err(
                "test_mode.clock.local_time",
                format!("{:?} is not YYYY-MM-DDTHH:MM:SS", clk.local_time),
            );
        }
        const DAYS: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        if !DAYS.contains(&clk.weekday.as_str()) {
            c.err("test_mode.clock.weekday", format!("{:?}", clk.weekday));
        }
        if self.end.after_ticks.is_some() == self.end.after_level_frames.is_some() {
            c.err("end", "exactly one of after_ticks and after_level_frames");
        }
        for (k, s) in &self.things {
            let at = format!("things.{k}");
            if k.is_empty() || s.template.is_empty() {
                c.err(&at, "empty key or template");
            }
            if let Some(cat) = &s.category
                && !cat.starts_with("THING_TYPE_")
            {
                c.err(&at, format!("category {cat:?}"));
            }
        }
        for (i, iv) in self.outcome_intervals.iter().enumerate() {
            if iv.from < 1 {
                c.err(&format!("outcome_intervals[{i}]"), "from must be >= 1");
            }
            if iv.to.is_some_and(|t| t < iv.from) {
                c.err(&format!("outcome_intervals[{i}]"), "to < from");
            }
        }
        c.steps(&self.steps, Place::Top, &[], "steps");
        let mut seen = BTreeSet::new();
        for n in c.checkpoints.clone() {
            if !seen.insert(n.clone()) {
                c.err("steps", format!("checkpoint name {n:?} used twice"));
            }
        }
        for (at, r) in std::mem::take(&mut c.refs) {
            let known = if r.starts_with('~') {
                c.remembered.contains(&r)
            } else {
                c.binds.contains(&r)
            };
            // A `{s}` binding is resolved per repeat instance; accept any expansion.
            let templ = r.contains("{s}")
                && c.binds
                    .iter()
                    .any(|b| b.starts_with(&r[..r.find("{s}").unwrap_or(0)]));
            if !known && !templ {
                c.err(
                    &at,
                    format!(
                        "{} {} is never defined",
                        if r.starts_with('~') {
                            "remembered point"
                        } else {
                            "binding"
                        },
                        r.trim_start_matches('~')
                    ),
                );
            }
        }
        if c.errors.is_empty() {
            Ok(())
        } else {
            Err(ScenarioError::Invalid(c.errors))
        }
    }

    /// The `scn_<name>` checkpoints the steps write (`checkpoint` steps, `{s}` expanded), in document order.
    /// Driver and timeout checkpoints depend on the run and are not included.
    pub fn step_checkpoints(&self) -> Vec<String> {
        fn walk(steps: &[Step], ticks: &[u64], out: &mut Vec<String>) {
            for s in steps {
                match &s.action {
                    Action::Checkpoint { name, .. } => {
                        if ticks.is_empty() || !name.contains("{s}") {
                            out.push(format!("scn_{name}"));
                        } else {
                            out.extend(
                                ticks.iter().map(|t| {
                                    format!("scn_{}", name.replace("{s}", &t.to_string()))
                                }),
                            );
                        }
                    }
                    Action::Repeat { every, to, steps } if *every > 0 => {
                        let from = s.at.unwrap_or(0);
                        let t: Vec<u64> = (0..)
                            .map(|k| from + k * every)
                            .take_while(|x| x <= to)
                            .collect();
                        walk(steps, &t, out);
                    }
                    Action::Sequence { steps } => walk(steps, ticks, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.steps, &[], &mut out);
        out
    }

    /// The comparison profile of a checkpoint written at scenario tick `s`; `None` = before `s = 0`.
    pub fn profile_at(&self, s: Option<u64>) -> crate::dump::Profile {
        match s {
            Some(s)
                if self
                    .outcome_intervals
                    .iter()
                    .any(|iv| iv.from <= s && iv.to.is_none_or(|t| s <= t)) =>
            {
                crate::dump::Profile::Outcome
            }
            _ => crate::dump::Profile::Exact,
        }
    }
}
