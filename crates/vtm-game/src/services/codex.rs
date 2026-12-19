//! Services behind the `Codex`, `CodexSystem` and `CodexConsole` natives.
//!
//! * The service traits, one per game system the natives forward to (column `system` of
//!   `natives.tsv`): [`ScriptInstances`], [`ThingTypes`], [`Strings`],
//!   [`TimedMessages`], [`MessageLog`], [`ScreenMessages`], [`Materials`], [`LightStyles`], [`Weather`],
//!   [`Preload`], [`AiMainFlags`], [`Conversations`], [`Shops`], [`ReadingTexts`], [`Videos`], [`Cutscenes`],
//!   [`Clock`], [`Panes`], [`Console`]. Systems of M6 (conversations, shops, reading texts, AI) are implemented behind
//!   them later; nothing here changes then.
//! * [`ServicesPort`]: the natives themselves. It implements the script crate's port
//!   ([`vtm_script::natives::codex::CodexPort`], which the JNI functions call) over the services, with the rules
//!   the spec gives each native: argument cuts, the instance-id and thing checks and failure results (§1.1,
//!   §1.2, §18), old-value results, placeholder formatting, message removal rules, the fixed network
//!   answers. [`install`] makes it the port of the calling thread.
//! * [`MessageTable`]: the 64-slot timed-message table of §11, for the engine's [`TimedMessages`] service.
//!
//! Services take `&self`: a native can raise script events that call natives again, so a
//! service keeps its state behind interior mutability and holds no borrow across such a call.
//!
//! Implementation-defined choices (spec I, the recommended ones): a `null` String argument is the empty string;
//! `MaterialSetFrame` on a material without frames does nothing (service), `MaterialPageFlip(0)` is 1 ms, a
//! `MaterialSlide` layer outside 0–3 and a light style outside 0–31 ignore the call; a `%` sequence other than
//! `%%` in a printed line is printed as it is.

use std::rc::Rc;

use vtm_script::bridge::{Guid, InstanceId};
use vtm_script::natives::codex::{CodexPort, Text};

/// Bytes kept of a String argument unless an entry says otherwise.
pub const NAME_BYTES: usize = 31;
/// `PlayVideo` file name.
pub const VIDEO_NAME_BYTES: usize = 127;
/// `FormatNLS` / `PrintFormatNLS` token string, and the formatted result.
pub const FORMAT_BYTES: usize = 1023;
/// `MessageBox` text.
pub const MESSAGE_BOX_BYTES: usize = 79;
/// `CodexConsole.Print` text, `Execute` line, `PrintNLS` key.
pub const CONSOLE_BYTES: usize = 255;
/// `FormatNLS`: at most this many values.
pub const FORMAT_VALUES: usize = 16;
/// `FormatNLS`: bytes kept of each value.
pub const FORMAT_VALUE_BYTES: usize = 127;
/// Slots of the timed-message table.
pub const MESSAGE_SLOTS: usize = 64;
/// Light styles.
pub const LIGHT_STYLES: i32 = 32;

/// Whether light style `style` is on at process start: 0, 1–9 and 16–23
/// on, 10–15 and 24–31 off.
pub fn light_style_on_at_start(style: i32) -> bool {
    matches!(style, 0..=9 | 16..=23)
}

/// The factor of a dynamic light's style on its base intensity (`natives thing` §11 rev 8, §13.2 rev 6,
/// `world` §14.1 rev 6): style 0 gives the base intensity whether style 0 is switched on or off (rev 6: the
/// switch reaches only style 0's level, read by the lightmap passes); a style 1–31 that is off gives 0; the animated
/// styles
/// 1–9 give their current curve value V (`curves`, I = base × V as a single, OBSERVED in `light_styles_observed.tsv`);
/// a style that is on without a curve (10–31) gives 1 (O for 10 and 16: `light_start.tsv`). A style beyond 0–31
/// counts as steady. `on(s)` is the switch of style s.
pub fn light_style_factor(
    style: i32,
    on: impl Fn(usize) -> bool,
    curves: &render::world3d::styles::StyleCurves,
) -> f32 {
    if style <= 0 || style >= LIGHT_STYLES {
        return 1.0;
    }
    if !on(style as usize) {
        return 0.0;
    }
    match style {
        1..=9 => curves.value(style as usize).unwrap_or(1.0),
        _ => 1.0,
    }
}

/// The per-frame recompute of a dynamic light's current intensity: it
/// runs only for a light whose thing is in a sector of the frame's visible set (`visible`), giving base × the style
/// factor ([`light_style_factor`]); any other light keeps its current intensity (the last value, a set value or the
/// template value), so style switches and `SetDynamicLightStyle` reach it only once it is visible again.
pub fn recomputed_light_intensity(
    current: f32,
    base: f32,
    style: i32,
    visible: bool,
    on: impl Fn(usize) -> bool,
    curves: &render::world3d::styles::StyleCurves,
) -> f32 {
    if !visible {
        return current;
    }
    base * light_style_factor(style, on, curves)
}

/// Thing types (`Codex.THING_TYPE_*`, natives thing §1.2).
pub mod thing_type {
    pub const ACTOR: i32 = 0;
    pub const ITEM: i32 = 1;
    pub const PROP: i32 = 2;
    pub const REGION: i32 = 3;
    pub const PROJECTILE: i32 = 4;
    pub const WEAPON: i32 = 5;
    pub const ARMOR: i32 = 6;
    pub const PLAYER: i32 = 7;
    pub const CONTAINER: i32 = 8;
}

/// The first `n` bytes of a String argument; `null` is the empty string.
pub fn cut(s: Text<'_>, n: usize) -> &[u8] {
    let s = s.unwrap_or_default();
    &s[..s.len().min(n)]
}

/// `> 0`, NaN not.
fn positive(x: f32) -> bool {
    x > 0.0
}

fn cut_vec(mut v: Vec<u8>, n: usize) -> Vec<u8> {
    v.truncate(n);
    v
}

// ---------------------------------------------------------------------------------------------------------------------
// Service traits.

/// Script host: which instance ids are live (contract §4.1, §10.3).
pub trait ScriptInstances {
    /// Whether a live instance has this id (0, an id never given and a destroyed instance's id are not).
    fn instance_exists(&self, id: InstanceId) -> bool;
}

/// Thing registry: thing ids.
pub trait ThingTypes {
    /// The type of the thing (`thing_type`), `None` for an unknown thing (0, an id never given, a removed thing).
    fn thing_type(&self, thing: Guid) -> Option<i32>;
}

/// The result of a string-table lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub text: Vec<u8>,
    /// The key was defined before this lookup (by a table or an earlier unknown lookup).
    pub known: bool,
}

/// String tables.
pub trait Strings {
    /// The key lookup of strings §4: compared ASCII case-insensitively on the first 31 bytes; an unknown key
    /// yields itself as given and from then on counts as defined with that text.
    fn lookup(&self, key: &[u8]) -> Lookup;
}

/// Which removal rule a timed message answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    /// Added by `MessageAddUser`.
    User,
    /// Added by `MessageAddSystem`.
    System,
}

/// A timed message to add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimedMessage {
    pub kind: MessageKind,
    /// The text as looked up (printed as a C-style format, §17.1).
    pub text: Vec<u8>,
    /// `GAMEMESSAGE_OUTPUT_*`: stored, no effect.
    pub output: i32,
    /// Game time after which the message is removed; 0 = no limit.
    pub lifetime_ms: u32,
    /// Prints in all; 0 = no limit.
    pub repeats: u32,
    /// Game time between prints; 0 = print once.
    pub period_ms: u32,
}

/// Timed messages: see [`MessageTable`].
pub trait TimedMessages {
    /// Add a message; the slot index it occupies, 0 when the table is full.
    fn add(&self, message: TimedMessage) -> i32;
    /// Remove the first message with this serial number.
    fn remove_by_serial(&self, serial: i32);
    /// Remove every message of this kind.
    fn remove_kind(&self, kind: MessageKind);
}

/// The message log of the status bar.
pub trait MessageLog {
    /// Add a line, already formatted, in colour 0xRRGGBB; `None`: the log's
    /// default colour.
    fn print(&self, line: &[u8], color: Option<u32>);
    /// Remove every line and reset the scrolling.
    fn clear(&self);
}

/// A floating text.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatText {
    /// Non-empty.
    pub text: Vec<u8>,
    /// `DefaultFont10`, `DefaultFont15`, `DefaultFont20` or `DefaultFont`.
    pub font: &'static str,
    /// The text box is `max_lines + 1` font heights high, at most 640 pixels wide.
    pub max_lines: i32,
    /// Layout position in the 640 × 480 space; `y` measured up from the bottom.
    pub x: i32,
    pub y: i32,
    /// Real time.
    pub lifetime_ms: i32,
    pub fade_in_ms: i32,
    pub fade_out_ms: i32,
}

/// Screen messages (render 2d §9).
pub trait ScreenMessages {
    fn show(&self, text: FloatText);
    /// Remove every screen message, the engine's own included.
    fn clear_all(&self);
}

/// Animation of loaded materials. Every method does nothing for a name that is not loaded; none loads.
pub trait Materials {
    /// Show frame `frame` (limited to the last frame; nothing on a material without frames).
    fn set_frame(&self, material: &[u8], frame: u8);
    /// Cycle the frames, one step each time more than `interval_ms` of real time passed (never 0).
    fn page_flip(&self, material: &[u8], interval_ms: i32);
    /// `None` stops; `Some(s)`: frame 1 (frame 0 on a one-frame material) while light style `s` has a non-zero
    /// level, else frame 0.
    fn flicker(&self, material: &[u8], style: Option<u8>);
    /// `None` stops; `Some(style)`: the glow colour follows the level of light style `style` (the low byte of the
    /// script's number, §13.1 rev 10) as a grey value.
    fn glow_ramp(&self, material: &[u8], style: Option<u8>);
    /// Scroll texture layer `layer` (0–3) by (u, v) units per second; (0, 0) stops all layers.
    fn slide(&self, material: &[u8], u_per_s: f32, v_per_s: f32, layer: u8);
    /// Play `video` (path as given) into the material's first layer image.
    fn playback(&self, material: &[u8], video: &[u8], preload: bool, looped: bool, show: bool);
}

/// Light styles.
pub trait LightStyles {
    /// Switch style `style` (0–31) on or off. Revision 3 (O): disabling style 1 removes its light and lightmaps;
    /// disabling style 0 darkens only what style 0 lights beyond the steady lightmaps (render `world` §7.3).
    fn set_enabled(&self, style: u8, on: bool);
}

/// The process-wide weather name.
pub trait Weather {
    fn weather(&self) -> Vec<u8>;
    /// Store the name (at most 31 bytes) and, while a location runs, raise `weatherchanged()` to the scripts of the
    /// world's things and the chronicle scripts, nested in the call.
    fn set_weather(&self, name: &[u8]);
}

/// Resource preloading.
pub trait Preload {
    /// Load the model (`.nod` appended when the name has no `.`, directory `3D/Models`) with its materials into the
    /// cache and release it; whether it was found.
    fn preload_model(&self, name: &[u8]) -> bool;
    /// Create a thing of the template and shut it down at once (its script constructor runs); `false` when there is
    /// no such template.
    fn preload_template(&self, name: &[u8]) -> bool;
}

/// The AI master flag word. The reset to 0 when a game is left or loaded clears the whole word, the bits the game
/// options give (`0x100`, `0x200`, the `NOPARTYCAST…` bits) included; they come back only when the options are applied
/// again (revision 4, D).
pub trait AiMainFlags {
    fn main_flags(&self) -> i32;
    fn set_main_flags(&self, word: i32);
}

/// A conversation to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationRequest {
    /// The calling instance (owner with `WANTFEEDBACK`).
    pub owner: InstanceId,
    pub name: Vec<u8>,
    pub file: Vec<u8>,
    /// `CONV_XFLAG_*`.
    pub flags: i32,
    pub starter: Guid,
}

/// Conversations.
pub trait Conversations {
    /// Look the conversation up (loading `file` when the name is not known yet) and make it current, ending another
    /// current one without `convended`. `false`: not found, `starter` = 0, out of memory. Revision 3: on success the
    /// subtitle pane opens (the answer pane only at the first offer) and the HUD's status-bar panes close; with
    /// `NOTALKLISTEN` only the speaker's talk/listen switching is suppressed (the start listen pose and the end idle
    /// are still requested).
    fn execute(&self, request: ConversationRequest) -> bool;
    /// End the current conversation at once without `convended`; `false` when none is current.
    fn end_current(&self) -> bool;
}

/// A shop to give a keeper.
#[derive(Clone, Debug, PartialEq)]
pub struct ShopRequest {
    pub owner: InstanceId,
    /// Store file, requested as given.
    pub file: Vec<u8>,
    /// A known thing.
    pub keeper: Guid,
    pub title_key: Vec<u8>,
    /// `BUYSELL_XFLAG_*`.
    pub flags: i32,
    /// Both > 0.
    pub buy_rate: f32,
    pub sell_rate: f32,
    /// `BUYSELL_ITEM_*` bits the shop buys from the player.
    pub buy_mask: i32,
}

/// Shops.
pub trait Shops {
    /// Give the keeper the shop (or update the factors, mask and flags of the same file's shop); `false` when the
    /// store file is missing. Shops are saved with the game (revision 3: `save` §3.9).
    fn add(&self, shop: ShopRequest) -> bool;
    /// Open the trade screen between the keeper's shop and the player; `flags` replace the shop's. `false`: the
    /// keeper has no shop, or a shop is already open. Revision 3: the trade pane opens together with the inventory
    /// pane and the game is **not** paused (simulation and game clock run on, `items` §10).
    fn execute(&self, owner: InstanceId, keeper: Guid, flags: i32) -> bool;
    /// `ExecuteBuySell` with its customer (a network game's host opens a client customer's shop on its side,
    /// `messages seq` §6.1); single player: [`Shops::execute`].
    fn execute_for(&self, owner: InstanceId, keeper: Guid, customer: Guid, flags: i32) -> bool {
        let _ = customer;
        self.execute(owner, keeper, flags)
    }
    /// Regenerate every sold-out stock entry of every shop.
    fn refill_all(&self);
}

/// The reading screen.
pub trait ReadingTexts {
    /// Show episode-text entry `name`; `false` when another reading screen is open or the entry is unknown (the
    /// music then stays ducked: every call switches the duck on, and each switch cuts the levels again,
    /// natives_misc §4.4 rule 2 revision 4; O `m5/natives_r3_probe`). The owner need not exist (no id check).
    fn execute(&self, owner: InstanceId, reader: Guid, name: &[u8]) -> bool;
}

/// Script videos.
pub trait Videos {
    /// Request a full-screen video for the end of the frame; `videoended(param)` goes to `owner` when it ends, is
    /// skipped or cannot be played (nothing when the instance is gone by then).
    fn request(&self, owner: InstanceId, file: &[u8], param: i32);
}

/// Cutscene camera.
pub trait Cutscenes {
    fn begin(&self, viewer: Guid);
    fn end(&self, viewer: Guid);
}

/// The local wall clock (pinned in test mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// 1–12.
    pub month: i32,
    /// 1–31.
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub millisecond: i32,
}

/// Clocks and time scale.
pub trait Clock {
    /// The game time of the current frame (unsigned, ms).
    fn game_time_ms(&self) -> u32;
    fn local_time(&self) -> LocalTime;
    fn time_scale(&self) -> f32;
    /// Store the scale (≥ 0), in effect from the next frame.
    fn set_time_scale(&self, scale: f32);
}

/// The panes of §16.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    Inventory,
    Character,
    /// The status bar (`statusBarSP.nui`).
    Status,
}

/// UI panes.
pub trait Panes {
    /// Open and on screen.
    fn pane_open(&self, pane: Pane) -> bool;
    /// Open or close it as the player's key or button does, without the click sound (called only on a change).
    fn set_pane_open(&self, pane: Pane, open: bool);
    /// Show the `Note!` box with `text` (at most 79 bytes); `false` when one is already open.
    fn message_box(&self, text: &[u8]) -> bool;
}

/// The network game of this side, for the network queries.
pub trait NetGame {
    /// The local slot's role: 0 not connected (single player), 1 a client, 2 the host.
    fn net_role(&self) -> u8 {
        0
    }
    /// `scripts` §5.4: the host sends a float text for the player of a client slot to that client (`0x28`) and
    /// shows nothing; true when it was sent. False elsewhere.
    #[allow(clippy::too_many_arguments)]
    fn net_float_text(
        &self,
        thing: i32,
        key: &[u8],
        size: i32,
        max_lines: i32,
        x: i32,
        times: [i32; 3],
        y: i32,
    ) -> bool {
        let _ = (thing, key, size, max_lines, x, times, y);
        false
    }
    /// The host's options have the automatic storyteller (`0x800`, `mp screens` §8.1); false elsewhere.
    fn net_auto_storyteller(&self) -> bool {
        false
    }
    /// A console line of a network game: the host sends it to the
    /// clients its `client` and `flags` name; whether this side's own log shows it too. Single player: true.
    fn net_console(&self, client: i32, flags: i32, line: &NetLine<'_>, color: i32) -> bool {
        let _ = (client, flags, line, color);
        true
    }
}

/// A console native's line for [`NetGame::net_console`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetLine<'a> {
    /// `Print`: the text (cut to 200 bytes by the caller).
    Text(&'a [u8]),
    /// `PrintNLS`: the string key.
    Key(&'a [u8]),
    /// `PrintFormatNLS`: the key and the token string.
    Format { key: &'a [u8], tokens: &'a [u8] },
}

/// The developer console.
pub trait Console {
    /// Run the line as typed and confirmed (history, pane closed, field cleared). `true` for a known command; for an
    /// unknown one the console prints `Unrecognized command` to the message log and gives `false`. The commands are
    /// `console`'s (revision 3 of natives_codex: `netstat` crashes the original; the console spec decides).
    fn execute(&self, line: &[u8]) -> bool;
}

// ---------------------------------------------------------------------------------------------------------------------
// Formatting.

/// `FormatNLS` on a looked-up text: `tokens` is a sequence of `%`, an identifier byte and a value up to the
/// next `%` (bytes before the first `%` are not part of any value); each `%x` of the text becomes the value of x, as
/// is for an upper-case letter, else the text of the value looked up as a key; a `%x` without a value is removed.
/// An empty `tokens` leaves the text unchanged. At most [`FORMAT_VALUES`] values of [`FORMAT_VALUE_BYTES`]; when an
/// identifier is given twice, the first value counts. The result is cut at [`FORMAT_BYTES`].
pub fn fill_placeholders(text: &[u8], tokens: &[u8], lookup: impl Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
    if tokens.is_empty() {
        return cut_vec(text.to_vec(), FORMAT_BYTES);
    }
    let mut values: Vec<(u8, &[u8])> = Vec::new();
    let mut rest = tokens;
    while let Some(p) = rest.iter().position(|&b| b == b'%') {
        rest = &rest[p + 1..];
        let Some((&id, after)) = rest.split_first() else {
            break;
        };
        let end = after.iter().position(|&b| b == b'%').unwrap_or(after.len());
        if values.len() < FORMAT_VALUES {
            values.push((id, &after[..end.min(FORMAT_VALUE_BYTES)]));
        }
        rest = &after[end..];
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%' && i + 1 < text.len() {
            let id = text[i + 1];
            if let Some(&(_, v)) = values.iter().find(|(k, _)| *k == id) {
                if id.is_ascii_uppercase() {
                    out.extend_from_slice(v);
                } else {
                    out.extend_from_slice(&lookup(v));
                }
            }
            i += 2;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    cut_vec(out, FORMAT_BYTES)
}

/// A line sent to the message log is used as a C-style format with no arguments: `%%` prints one `%`; any
/// other `%` sequence is printed as it is (I).
pub fn log_format(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%' && text.get(i + 1) == Some(&b'%') {
            out.push(b'%');
            i += 2;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// The `float` seconds value of `GetPlatformTime`: second + millisecond × k, k the `float` nearest 0.001,
/// formed exactly and rounded once.
pub fn seconds_value(second: i32, millisecond: i32) -> f32 {
    (f64::from(second) + f64::from(millisecond) * f64::from(0.001f32)) as f32
}

/// The font of a floating text of `size`.
pub fn float_text_font(size: i32) -> &'static str {
    match size {
        10 => "DefaultFont10",
        15 => "DefaultFont15",
        20 => "DefaultFont20",
        _ => "DefaultFont",
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The timed-message table.

#[derive(Clone, Debug)]
struct Slot {
    serial: i32,
    message: TimedMessage,
    added_ms: u32,
    last_print_ms: Option<u32>,
    prints: u32,
}

/// The timed messages of §11: [`MESSAGE_SLOTS`] slots, a new message takes the lowest free slot; every message
/// carries a serial number (1, 2, … in order of creation). The engine calls [`MessageTable::update`] once per game
/// frame while a game runs; it is not cleared by location changes, new games or loads, and not saved.
#[derive(Clone, Debug)]
pub struct MessageTable {
    slots: Vec<Option<Slot>>,
    last_serial: i32,
}

impl Default for MessageTable {
    fn default() -> MessageTable {
        MessageTable {
            slots: vec![None; MESSAGE_SLOTS],
            last_serial: 0,
        }
    }
}

impl MessageTable {
    pub fn new() -> MessageTable {
        MessageTable::default()
    }

    /// Add a message at game time `now_ms`: its slot index, or 0 without adding when every slot is taken.
    pub fn add(&mut self, now_ms: u32, message: TimedMessage) -> i32 {
        let Some(i) = self.slots.iter().position(Option::is_none) else {
            return 0;
        };
        self.last_serial = self.last_serial.wrapping_add(1);
        self.slots[i] = Some(Slot {
            serial: self.last_serial,
            message,
            added_ms: now_ms,
            last_print_ms: None,
            prints: 0,
        });
        i as i32
    }

    /// Remove the first message (in slot order) with serial number `serial`.
    pub fn remove_by_serial(&mut self, serial: i32) {
        if let Some(s) = self
            .slots
            .iter_mut()
            .find(|s| s.as_ref().is_some_and(|s| s.serial == serial))
        {
            *s = None;
        }
    }

    /// Remove every message of `kind`.
    pub fn remove_kind(&mut self, kind: MessageKind) {
        for s in &mut self.slots {
            if s.as_ref().is_some_and(|s| s.message.kind == kind) {
                *s = None;
            }
        }
    }

    /// Messages in the table.
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The message update of a game frame at `now_ms`, slots in order: a message is due at the first update after it
    /// was added and then whenever `period_ms` passed since its last print; a message whose lifetime has passed is
    /// removed, after printing once more if it is also due. A message without period, or with all its repeats
    /// printed, is removed after printing. `print` receives each line ready for the log (§17.1 formatting applied;
    /// default colour).
    pub fn update(&mut self, now_ms: u32, mut print: impl FnMut(&[u8])) {
        for s in &mut self.slots {
            let Some(slot) = s else { continue };
            let m = &slot.message;
            let due = slot
                .last_print_ms
                .is_none_or(|last| m.period_ms > 0 && now_ms.wrapping_sub(last) >= m.period_ms);
            let expired = m.lifetime_ms > 0 && now_ms.wrapping_sub(slot.added_ms) >= m.lifetime_ms;
            if due {
                print(&log_format(&m.text));
                slot.prints = slot.prints.saturating_add(1);
                slot.last_print_ms = Some(now_ms);
            }
            let done = m.period_ms == 0 || (m.repeats > 0 && slot.prints >= m.repeats);
            if expired || (due && done) {
                *s = None;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The natives over the services.

/// The services the natives use. Each field may be a different object; tests use one fake for all.
#[derive(Clone)]
pub struct ServicesPort {
    pub instances: Rc<dyn ScriptInstances>,
    pub things: Rc<dyn ThingTypes>,
    pub strings: Rc<dyn Strings>,
    pub messages: Rc<dyn TimedMessages>,
    pub log: Rc<dyn MessageLog>,
    pub screen: Rc<dyn ScreenMessages>,
    pub materials: Rc<dyn Materials>,
    pub lights: Rc<dyn LightStyles>,
    pub weather: Rc<dyn Weather>,
    pub preload: Rc<dyn Preload>,
    pub ai: Rc<dyn AiMainFlags>,
    pub conversations: Rc<dyn Conversations>,
    pub shops: Rc<dyn Shops>,
    pub texts: Rc<dyn ReadingTexts>,
    pub videos: Rc<dyn Videos>,
    pub cutscenes: Rc<dyn Cutscenes>,
    pub clock: Rc<dyn Clock>,
    pub panes: Rc<dyn Panes>,
    pub console: Rc<dyn Console>,
    /// The network game this side is part of.
    pub net: Rc<dyn NetGame>,
}

/// Make `services` the natives' port on this thread (the engine's main thread); returns the port it replaces.
pub fn install(services: ServicesPort) -> Option<Rc<dyn CodexPort>> {
    vtm_script::natives::codex::install(Rc::new(services))
}

impl ServicesPort {
    fn is_type(&self, thing: i32, types: &[i32]) -> bool {
        self.things
            .thing_type(thing)
            .is_some_and(|t| types.contains(&t))
    }

    fn known_thing(&self, thing: i32) -> bool {
        self.things.thing_type(thing).is_some()
    }

    fn text_of(&self, key: &[u8]) -> Vec<u8> {
        self.strings.lookup(key).text
    }

    fn format(&self, key: Text, tokens: Text) -> Vec<u8> {
        let found = self.strings.lookup(cut(key, NAME_BYTES));
        if !found.known {
            return found.text;
        }
        fill_placeholders(&found.text, cut(tokens, FORMAT_BYTES), |k| self.text_of(k))
    }

    fn add_message(&self, kind: MessageKind, text: Vec<u8>, args: [i32; 4]) -> i32 {
        let [output, lifetime, repeats, period] = args;
        self.messages.add(TimedMessage {
            kind,
            text,
            output,
            lifetime_ms: lifetime as u32,
            repeats: repeats as u32,
            period_ms: period as u32,
        })
    }

    fn pane(&self, pane: Pane, open: bool) -> bool {
        let old = self.panes.pane_open(pane);
        if old != open {
            self.panes.set_pane_open(pane, open);
        }
        old
    }

    fn log_line(&self, text: &[u8], color: i32) {
        self.log
            .print(&log_format(text), Some(color as u32 & 0x00ff_ffff));
    }
}

impl CodexPort for ServicesPort {
    fn ai_get_main_flags(&self) -> i32 {
        self.ai.main_flags()
    }

    fn ai_set_main_flags(&self, mask: i32) -> i32 {
        let old = self.ai.main_flags();
        self.ai.set_main_flags(old | mask);
        old
    }

    fn ai_clear_main_flags(&self, mask: i32) -> i32 {
        let old = self.ai.main_flags();
        self.ai.set_main_flags(old & !mask);
        old
    }

    fn is_actor_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::ACTOR, thing_type::PLAYER])
    }

    fn is_player_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::PLAYER])
    }

    fn is_item_guid(&self, thing: i32) -> bool {
        self.is_type(
            thing,
            &[thing_type::ITEM, thing_type::WEAPON, thing_type::ARMOR],
        )
    }

    fn is_weapon_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::WEAPON])
    }

    fn is_armor_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::ARMOR])
    }

    fn is_region_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::REGION])
    }

    fn is_prop_guid(&self, thing: i32) -> bool {
        self.is_type(thing, &[thing_type::PROP])
    }

    fn net_is_connected(&self) -> bool {
        self.net.net_role() != 0
    }

    fn net_is_server(&self) -> bool {
        self.net.net_role() == 2
    }

    fn net_is_client(&self) -> bool {
        self.net.net_role() == 1
    }

    // `scripts` §4: the host answers true unless its options have the automatic storyteller (`0x800`); a client
    // and single player answer true.
    fn net_is_no_auto_conversations(&self) -> bool {
        !(self.net.net_role() == 2 && self.net.net_auto_storyteller())
    }

    fn net_is_no_auto_advance(&self) -> bool {
        self.net_is_no_auto_conversations()
    }

    fn get_localized_string(&self, key: Text) -> Vec<u8> {
        self.text_of(cut(key, NAME_BYTES))
    }

    fn format_nls(&self, key: Text, tokens: Text) -> Vec<u8> {
        self.format(key, tokens)
    }

    fn message_add_user(
        &self,
        key: Text,
        output: i32,
        lifetime_ms: i32,
        repeats: i32,
        period_ms: i32,
    ) -> i32 {
        let text = self.text_of(cut(key, NAME_BYTES));
        self.add_message(
            MessageKind::User,
            text,
            [output, lifetime_ms, repeats, period_ms],
        )
    }

    fn message_add_system(
        &self,
        system_id: i32,
        output: i32,
        lifetime_ms: i32,
        repeats: i32,
        period_ms: i32,
    ) -> i32 {
        let key = format!("GAMEMESSAGE_SYSTEM{system_id}");
        let text = self.text_of(key.as_bytes());
        self.add_message(
            MessageKind::System,
            text,
            [output, lifetime_ms, repeats, period_ms],
        )
    }

    fn message_remove_by_guid(&self, serial: i32) {
        self.messages.remove_by_serial(serial);
    }

    fn message_remove_by_string_id(&self, key: Text) {
        if !cut(key, NAME_BYTES).is_empty() {
            self.messages.remove_kind(MessageKind::User);
        }
    }

    fn message_remove_by_system_id(&self, system_id: i32) {
        if system_id == 0 {
            self.messages.remove_kind(MessageKind::System);
        }
    }

    fn material_set_frame(&self, material: Text, frame: i32) {
        self.materials
            .set_frame(cut(material, NAME_BYTES), frame.rem_euclid(256) as u8);
    }

    fn material_page_flip(&self, material: Text, interval_ms: i32) {
        let interval = if interval_ms == 0 { 1 } else { interval_ms };
        self.materials
            .page_flip(cut(material, NAME_BYTES), interval);
    }

    fn material_flicker(&self, material: Text, style: i32) {
        let s = style.rem_euclid(256) as u8;
        self.materials
            .flicker(cut(material, NAME_BYTES), (s != 0).then_some(s));
    }

    // §13.1 rev 10: the low byte is taken once, for both the stop test (0, 256, 512 … stop) and the style a
    // started ramp follows (300 follows 44); the number as given is used for neither.
    fn material_glow_ramp(&self, material: Text, style: i32) {
        let s = style.rem_euclid(256) as u8;
        self.materials
            .glow_ramp(cut(material, NAME_BYTES), (s != 0).then_some(s));
    }

    fn material_slide(&self, material: Text, u_per_s: f32, v_per_s: f32, layer: i32) {
        if let Ok(layer @ 0..=3) = u8::try_from(layer) {
            self.materials
                .slide(cut(material, NAME_BYTES), u_per_s, v_per_s, layer);
        }
    }

    fn material_playback(
        &self,
        material: Text,
        video: Text,
        preload: bool,
        looped: bool,
        show: bool,
    ) {
        self.materials.playback(
            cut(material, NAME_BYTES),
            cut(video, NAME_BYTES),
            preload,
            looped,
            show,
        );
    }

    fn enable_light_style(&self, style: i32) {
        if (0..LIGHT_STYLES).contains(&style) {
            self.lights.set_enabled(style as u8, true);
        }
    }

    fn disable_light_style(&self, style: i32) {
        if (0..LIGHT_STYLES).contains(&style) {
            self.lights.set_enabled(style as u8, false);
        }
    }

    fn get_weather_effect(&self) -> Vec<u8> {
        self.weather.weather()
    }

    fn set_weather_effect(&self, name: Text) {
        self.weather.set_weather(cut(name, NAME_BYTES));
    }

    fn preload_model(&self, model: Text) -> bool {
        self.preload.preload_model(cut(model, NAME_BYTES))
    }

    fn preload_template(&self, template: Text) -> bool {
        self.preload.preload_template(cut(template, NAME_BYTES))
    }

    fn execute_conversation(
        &self,
        id: i32,
        name: Text,
        file: Text,
        flags: i32,
        starter: i32,
        _npc: i32,
    ) -> bool {
        self.instances.instance_exists(id)
            && self.conversations.execute(ConversationRequest {
                owner: id,
                name: cut(name, NAME_BYTES).to_vec(),
                file: cut(file, NAME_BYTES).to_vec(),
                flags,
                starter,
            })
    }

    fn begin_conversation(&self, id: i32, _flags: i32, _starter: i32) -> bool {
        self.instances.instance_exists(id)
    }

    fn end_conversation(&self, id: i32, _flags: i32, _starter: i32) -> bool {
        self.instances.instance_exists(id) && self.conversations.end_current()
    }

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
    ) -> bool {
        if !self.instances.instance_exists(id)
            || !self.known_thing(keeper)
            || !positive(buy_rate)
            || !positive(sell_rate)
        {
            return false;
        }
        self.shops.add(ShopRequest {
            owner: id,
            file: cut(file, NAME_BYTES).to_vec(),
            keeper,
            title_key: cut(title_key, NAME_BYTES).to_vec(),
            flags,
            buy_rate,
            sell_rate,
            buy_mask,
        })
    }

    fn execute_buy_sell(&self, id: i32, keeper: i32, customer: i32, flags: i32) -> bool {
        self.instances.instance_exists(id)
            && self.known_thing(keeper)
            && self.shops.execute_for(id, keeper, customer, flags)
    }

    fn begin_buy_sell(&self, _id: i32, _flags: i32) -> bool {
        false
    }

    fn end_buy_sell(&self, _id: i32, _flags: i32) -> bool {
        false
    }

    fn refill_all_buy_sells(&self) {
        self.shops.refill_all();
    }

    fn execute_text(&self, id: i32, reader: i32, _item: i32, text_name: Text) -> bool {
        self.texts.execute(id, reader, cut(text_name, NAME_BYTES))
    }

    fn play_video(&self, id: i32, file: Text, param: i32) -> bool {
        if !self.instances.instance_exists(id) {
            return false;
        }
        self.videos.request(id, cut(file, VIDEO_NAME_BYTES), param);
        true
    }

    fn begin_cutscene(&self, viewer: i32, _unused: i32) {
        self.cutscenes.begin(viewer);
    }

    fn end_cutscene(&self, viewer: i32, _unused: i32) {
        self.cutscenes.end(viewer);
    }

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
    ) {
        if self.net.net_float_text(
            thing,
            cut(key, 31),
            size,
            max_lines,
            x,
            [lifetime_ms, fade_in_ms, fade_out_ms],
            y,
        ) {
            return;
        }
        let text = self.text_of(cut(key, NAME_BYTES));
        if text.is_empty() {
            return;
        }
        self.screen.show(FloatText {
            text,
            font: float_text_font(size),
            max_lines,
            x,
            y,
            lifetime_ms,
            fade_in_ms,
            fade_out_ms,
        });
    }

    fn clear_all_float_texts(&self, _unused: i32) {
        self.screen.clear_all();
    }

    fn get_game_time(&self) -> i32 {
        self.clock.game_time_ms() as i32
    }

    fn get_platform_date(&self) -> Option<[f32; 3]> {
        let t = self.clock.local_time();
        Some([t.year as f32, t.month as f32, t.day as f32])
    }

    fn get_platform_time(&self) -> Option<[f32; 3]> {
        let t = self.clock.local_time();
        Some([
            t.hour as f32,
            t.minute as f32,
            seconds_value(t.second, t.millisecond),
        ])
    }

    fn get_time_scale(&self) -> f32 {
        self.clock.time_scale()
    }

    fn set_time_scale(&self, scale: f32) -> f32 {
        let old = self.clock.time_scale();
        // ≤ 0 and NaN store 0.
        self.clock
            .set_time_scale(if scale > 0.0 { scale } else { 0.0 });
        old
    }

    fn get_inventory_pane_state(&self) -> bool {
        self.panes.pane_open(Pane::Inventory)
    }

    fn set_inventory_pane_state(&self, open: bool) -> bool {
        self.pane(Pane::Inventory, open)
    }

    fn get_character_pane_state(&self) -> bool {
        self.panes.pane_open(Pane::Character)
    }

    fn set_character_pane_state(&self, open: bool) -> bool {
        self.pane(Pane::Character, open)
    }

    fn get_status_pane_state(&self) -> bool {
        self.panes.pane_open(Pane::Status)
    }

    fn set_status_pane_state(&self, open: bool) -> bool {
        self.pane(Pane::Status, open)
    }

    fn message_box(&self, text: Text) -> bool {
        self.panes.message_box(cut(text, MESSAGE_BOX_BYTES))
    }

    fn print(&self, client: i32, flags: i32, text: Text, color: i32) {
        let line = cut(text, CONSOLE_BYTES);
        if !self
            .net
            .net_console(client, flags, &NetLine::Text(line), color)
        {
            return;
        }
        self.log_line(line, color);
    }

    fn print_nls(&self, client: i32, flags: i32, key: Text, color: i32) {
        let key = cut(key, CONSOLE_BYTES);
        if !self
            .net
            .net_console(client, flags, &NetLine::Key(key), color)
        {
            return;
        }
        let text = self.text_of(key);
        self.log_line(&text, color);
    }

    fn print_format_nls(&self, client: i32, flags: i32, key: Text, tokens: Text, color: i32) {
        let line = NetLine::Format {
            key: key.unwrap_or_default(),
            tokens: tokens.unwrap_or_default(),
        };
        if !self.net.net_console(client, flags, &line, color) {
            return;
        }
        let text = self.format(key, tokens);
        self.log_line(cut(Some(text.as_slice()), FORMAT_BYTES), color);
    }

    fn clear(&self, _client: i32, _flags: i32) {
        self.log.clear();
    }

    fn execute(&self, line: Text) -> bool {
        let line = cut(line, CONSOLE_BYTES);
        let known = self.console.execute(line);
        known && !line.is_empty()
    }
}
