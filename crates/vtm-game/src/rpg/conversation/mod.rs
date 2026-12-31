//! Conversations: start, node walk, answers, endings, voices and callbacks.
//!
//! [`ConversationSystem`] holds the registered conversations and the running conversation. The
//! engine drives it:
//! * [`ConversationSystem::start`] (the `Codex.ExecuteConversation` native, through the [`Conversations`] service of
//!   `services::codex`) and [`ConversationSystem::end_current`] (`Codex.EndConversation`);
//! * [`ConversationSystem::update`] once per game frame with the frame's game time, after the script timers;
//! * [`ConversationSystem::skip`] (SPACE, §7.1), [`ConversationSystem::abort_key`] (ESCAPE, §7.2) and
//!   [`ConversationSystem::pick`] (a press on an answer line, §5.3) from the frame's input;
//! * [`ConversationSystem::scene_end`] after the `endscene` callbacks, [`ConversationSystem::thing_removed`]
//!   and [`ConversationSystem::discard_registered`] when the running game is left.
//!
//! It talks to the rest of the game through the [`ports`]; the camera, fades and experience are the owner scripts'
//! work in the callbacks, never the conversation's. [`ConversationSystem::take_dialogue`] gives the records
//! of the `dialogue` stream and [`ConversationSystem::take_steps`] the walk for diagnostics.
//!
//! Implementation-defined points (spec I, D cases without a shipped instance): a target event that does not exist ends
//! the conversation when the `JUMP` or the picked `ANSWERGOTO` would continue there (`conversation` §5; for such a
//! pick `convchosen` reports the current event); participants beyond 32 speak without a thing; answer lists have no
//! limit; a pick when the main character has no thing removes the focus, as a line without a speaker thing does.

pub mod hands;
pub mod lips;
pub mod mouth;
pub mod performance;
pub mod ports;
pub mod reading;
pub mod screen;
pub mod timing;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use vtm_formats::conv::{Conversation, ConversationFile, Conversations as Registry, Node};
use vtm_formats::story_text::eq31;
use vtm_script::bridge::{Guid, InstanceId};
use vtm_script::events::Event;

use crate::services::codex::{ConversationRequest, Conversations};
pub use ports::{ConvData, ConvScreen, ConvScripts, ConvSound, ConvWorld, LoadedSound};
use timing::{JUMP_MS, OFFER_MS, SKIP_MS, node_duration_ms, voice_volume};

/// `Codex.CONV_XFLAG_*` (natives_codex §7).
pub mod flags {
    pub const NOAUTOBEGIN: i32 = 1;
    pub const NOAUTOEND: i32 = 2;
    pub const WANTFEEDBACK: i32 = 4;
    pub const ALLOWABORT: i32 = 8;
    pub const NOSKIP: i32 = 16;
    pub const NOTALKLISTEN: i32 = 32;
    pub const STOPACTORS: i32 = 256;
    pub const NOREMOVEWEAPONS: i32 = 512;
    pub const NORESTOREWEAPONS: i32 = 1024;
}

/// `MOTION_LISTEN`.
pub const MOTION_LISTEN: i32 = 118;
/// `MOTION_TALK`.
pub const MOTION_TALK: i32 = 117;
/// `MOTION_STAND`, for a focus thing without a listen motion.
pub const MOTION_STAND: i32 = 33;
/// Speed of every conversation motion request.
pub const MOTION_SPEED: i32 = 30;
/// At most this many participants have a thing.
pub const MAX_PARTICIPANTS: usize = 32;
/// At most this many voices are kept.
pub const MAX_KEPT_VOICES: usize = 7;
/// Subtitle line colours, alternating from the first line after the pane opened.
pub const SUBTITLE_COLORS: [[u8; 3]; 2] = [[255, 255, 255], [175, 175, 175]];

/// The layout of the subtitle pane and its text box.
pub const SUBTITLE_PANE: &str = "subtitle.nui";
pub const SUBTITLE_BOX: &str = "subtitleTextBox";
/// The layout of the conversation pane and its answer list.
pub const CONVERSATION_PANE: &str = "conversationPane.nui";
pub const ANSWER_LIST: &str = "convResponse";

/// A conversation to start (natives_codex §7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartRequest {
    /// The calling instance: the owner.
    pub owner: InstanceId,
    pub name: Vec<u8>,
    pub file: Vec<u8>,
    /// `CONV_XFLAG_*`.
    pub flags: i32,
    pub starter: Guid,
    /// The `npc` argument: its removal ends the conversation; 0 in every single-player call.
    pub npc: Guid,
}

/// The kind of a `dialogue` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DialogueKind {
    Line,
    Offer,
    Pick,
}

/// A record of the `dialogue` stream. Names are as written in the files (the stream writer lowercases them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogueRecord {
    pub kind: DialogueKind,
    /// The `.nco` stem the conversation was registered from.
    pub conv: Vec<u8>,
    /// The event's name.
    pub event: Vec<u8>,
    /// The voice key.
    pub key: Vec<u8>,
    /// The SPEAKER token of a line.
    pub speaker: Option<Vec<u8>>,
    /// The speaking thing of a line, 0 when none.
    pub by: Guid,
    /// The locator of the voice file a line plays.
    pub voice: Option<String>,
}

/// How a conversation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The last node's time was over (a line, a pause, the end of an event).
    Finished,
    /// A picked `ANSWERRETURN`'s time was over.
    Returned,
    /// ESCAPE with `CONV_XFLAG_ALLOWABORT`.
    AbortKey,
    /// The running scene ended.
    SceneEnd,
    /// The `npc` thing was removed.
    NpcRemoved,
    /// `Codex.EndConversation`.
    EndConversation,
    /// Another conversation started.
    Replaced,
}

impl Ending {
    /// The `aborted` argument of `convended`.
    pub fn aborted(self) -> bool {
        !matches!(self, Ending::Finished | Ending::Returned)
    }

    /// Whether `convended` is sent.
    pub fn sends_convended(self) -> bool {
        !matches!(self, Ending::EndConversation | Ending::Replaced)
    }
}

/// One step of the walk, for diagnostics and tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A node was played: event and node index (file order) and its wait in ms (an offer's 50, a jump's 1).
    Node {
        event: usize,
        node: usize,
        duration_ms: i64,
    },
    /// An answer of the waiting list was picked: its index in the list and its duration.
    Picked { index: usize, duration_ms: i64 },
    /// The conversation ended: how, `convended`'s return value.
    Ended { how: Ending, result: i32 },
}

/// The game ports of the system.
#[derive(Clone)]
pub struct Ports {
    pub data: Rc<dyn ConvData>,
    pub world: Rc<dyn ConvWorld>,
    pub sound: Rc<dyn ConvSound>,
    pub screen: Rc<dyn ConvScreen>,
    pub scripts: Rc<dyn ConvScripts>,
}

#[derive(Clone, Debug)]
struct Participant {
    name: Vec<u8>,
    thing: Guid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Continuation {
    Goto(Option<usize>),
    Return(i32),
}

#[derive(Clone, Debug)]
struct Offered {
    /// The answer's node index in its event.
    node: usize,
    key: Vec<u8>,
    text: Vec<u8>,
    flags: i32,
    sound: Option<LoadedSound>,
    duration_ms: i64,
    then: Continuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    Start,
    /// A line, an offered answer or a pause.
    Node,
    Jump(Option<usize>),
    Picked(Continuation),
}

struct Running {
    conv: Conversation,
    stem: Vec<u8>,
    owner: InstanceId,
    starter: Guid,
    flags: i32,
    npc: Guid,
    main: Participant,
    others: Vec<Participant>,
    event: usize,
    node: usize,
    wait: Wait,
    /// Game time the wait is over; `None` while a complete answer list waits for a pick.
    due: Option<i64>,
    focus: Guid,
    kept: VecDeque<u32>,
    offered: Vec<Offered>,
    /// The offered answers form a complete list (the last node of the event was offered).
    complete: bool,
    result: i32,
    subtitle_lines: usize,
}

impl Running {
    fn has(&self, f: i32) -> bool {
        self.flags & f != 0
    }

    fn speaker_thing(&self, speaker: &[u8]) -> Guid {
        if !self.main.name.is_empty() && eq31(speaker, &self.main.name) {
            return self.main.thing;
        }
        self.others
            .iter()
            .find(|p| eq31(&p.name, speaker))
            .map_or(0, |p| p.thing)
    }

    /// The distinct things of the participants.
    fn things(&self) -> Vec<Guid> {
        let mut v: Vec<Guid> = Vec::new();
        for t in std::iter::once(self.main.thing).chain(self.others.iter().map(|p| p.thing)) {
            if t != 0 && !v.contains(&t) {
                v.push(t);
            }
        }
        v
    }

    fn event_name(&self) -> Vec<u8> {
        self.conv
            .events
            .get(self.event)
            .map(|e| e.name.clone())
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct State {
    registry: Registry,
    /// The `.nco` stem of each registered conversation (by registration key).
    stems: HashMap<Vec<u8>, Vec<u8>>,
    running: Option<Running>,
    dialogue: Vec<DialogueRecord>,
    steps: Vec<Step>,
    discard_keys: bool,
    /// §7.4 rev 9: the scene end of a location change that keeps the chronicle; the participants that are not
    /// among these travelling things keep `THING_AF2_CONVERSATION` (they stay behind, as the location's file has
    /// them).
    leaving: Option<Vec<Guid>>,
}

/// The conversation system.
pub struct ConversationSystem {
    ports: Ports,
    state: RefCell<State>,
}

/// The work of one call with the state borrowed; the callbacks are delivered after the borrow ends.
struct Ctx<'a> {
    p: &'a Ports,
    st: &'a mut State,
    now: i64,
    callbacks: Vec<(InstanceId, Event)>,
}

fn stem_of(file: &[u8]) -> Vec<u8> {
    let name = file
        .rsplit(|&b| b == b'/' || b == b'\\')
        .next()
        .unwrap_or(file);
    match name.iter().rposition(|&b| b == b'.') {
        Some(dot) => name[..dot].to_vec(),
        None => name.to_vec(),
    }
}

fn subtitle_text(name: &[u8], text: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(name.len() + text.len() + 3);
    v.push(b'<');
    v.extend_from_slice(name);
    v.extend_from_slice(b"> ");
    v.extend_from_slice(text);
    v
}

impl ConversationSystem {
    pub fn new(ports: Ports) -> ConversationSystem {
        ConversationSystem {
            ports,
            state: RefCell::new(State::default()),
        }
    }

    fn run<T>(&self, now: i64, f: impl FnOnce(&mut Ctx<'_>) -> T) -> T {
        let (out, callbacks) = {
            let mut st = self.state.borrow_mut();
            let mut cx = Ctx {
                p: &self.ports,
                st: &mut st,
                now,
                callbacks: Vec::new(),
            };
            let out = f(&mut cx);
            (out, cx.callbacks)
        };
        for (owner, ev) in callbacks {
            if self.ports.scripts.instance_exists(owner) {
                self.ports.scripts.deliver(&ev);
            }
        }
        out
    }

    /// `messages seq` §5.3: the speaker and the key of node `node` of event `event` of a conversation (looked up,
    /// loading `file` when the name is not known yet): a line's SPEAKER token and voice key; an answer's key with no
    /// speaker (the picking player speaks). `None` when the conversation, the event or the node does not exist, or
    /// the node has no key.
    pub fn node_line(
        &self,
        name: &[u8],
        file: &[u8],
        event: usize,
        node: usize,
    ) -> Option<(Option<Vec<u8>>, Vec<u8>)> {
        self.run(0, |cx| {
            let (conv, _) = cx.lookup(name, file)?;
            let n = conv.events.get(event)?.nodes.get(node)?;
            match n {
                Node::Line { key, speaker, .. } => Some((Some(speaker.clone()), key.clone())),
                other => other.key().map(|k| (None, k.to_vec())),
            }
        })
    }

    /// Whether a conversation runs.
    pub fn is_running(&self) -> bool {
        self.state.borrow().running.is_some()
    }

    /// Whether ESCAPE would abort the running conversation (`CONV_XFLAG_ALLOWABORT`, §7.2).
    pub fn abortable(&self) -> bool {
        self.state
            .borrow()
            .running
            .as_ref()
            .is_some_and(|r| r.has(flags::ALLOWABORT))
    }

    /// The `.nco` stem of the running conversation (the `ui.conversation` checkpoint field).
    pub fn running_stem(&self) -> Option<Vec<u8>> {
        self.state.borrow().running.as_ref().map(|r| r.stem.clone())
    }

    /// The `dialogue` records since the last call.
    pub fn take_dialogue(&self) -> Vec<DialogueRecord> {
        std::mem::take(&mut self.state.borrow_mut().dialogue)
    }

    /// The walk steps since the last call.
    pub fn take_steps(&self) -> Vec<Step> {
        std::mem::take(&mut self.state.borrow_mut().steps)
    }

    /// Whether a conversation ended with `convended` (or would have, without an owner) since the last call: the key
    /// presses of that frame not yet handled are discarded.
    pub fn take_key_discard(&self) -> bool {
        std::mem::take(&mut self.state.borrow_mut().discard_keys)
    }

    /// `Codex.ExecuteConversation`: find or register the conversation and start it. False:
    /// `starter` = 0, or the conversation is not found. A running conversation is ended first, without `convended`.
    /// The first node plays in the next conversation update.
    pub fn start(&self, req: StartRequest) -> bool {
        if req.starter == 0 {
            return false;
        }
        self.run(0, |cx| cx.start(req))
    }

    /// `Codex.EndConversation`: end the running conversation without `convended`; false when none runs.
    pub fn end_current(&self) -> bool {
        self.run(0, |cx| {
            if cx.st.running.is_none() {
                return false;
            }
            cx.finish(Ending::EndConversation);
            true
        })
    }

    /// The conversation update of a frame whose game time is `now_ms`: at most one node is played when the
    /// due time has come.
    pub fn update(&self, now_ms: i64) {
        self.run(now_ms, |cx| cx.update());
    }

    /// SPACE while no pane holds the cursor. True when the conversation was skipped.
    pub fn skip(&self, now_ms: i64) -> bool {
        self.run(now_ms, |cx| cx.skip())
    }

    /// ESCAPE while no pane holds the cursor: with `CONV_XFLAG_ALLOWABORT` the conversation is aborted. True
    /// when it ended.
    pub fn abort_key(&self) -> bool {
        self.run(0, |cx| {
            let Some(r) = cx.st.running.as_ref() else {
                return false;
            };
            if !r.has(flags::ALLOWABORT) {
                return false;
            }
            cx.remove_focus();
            cx.finish(Ending::AbortKey);
            true
        })
    }

    /// A press on line `index` of the answer list. True when an answer was picked.
    pub fn pick(&self, index: usize, now_ms: i64) -> bool {
        self.run(now_ms, |cx| cx.pick(index))
    }

    /// The running scene ended at a location change that keeps the chronicle (an exit, `Jump`, a teleport; §7.4 rev
    /// 9, Q1458): the location's world file was written first, so the participants that stay behind (every one not in
    /// `travelling`, the party's members) keep `THING_AF2_CONVERSATION`; the conversation ends as at every scene end.
    pub fn scene_end_leaving(&self, travelling: &[Guid]) {
        self.state.borrow_mut().leaving = Some(travelling.to_vec());
        self.scene_end();
        self.state.borrow_mut().leaving = None;
    }

    /// The running scene ended, after its `endscene` callbacks.
    pub fn scene_end(&self) {
        self.run(0, |cx| {
            if cx.st.running.is_some() {
                cx.finish(Ending::SceneEnd);
            }
        });
    }

    /// A thing was removed: when it is the running conversation's `npc`, the conversation is aborted.
    pub fn thing_removed(&self, thing: Guid) {
        self.run(0, |cx| {
            if thing != 0 && cx.st.running.as_ref().is_some_and(|r| r.npc == thing) {
                cx.remove_focus();
                cx.finish(Ending::NpcRemoved);
            }
        });
    }

    /// The running game is left (return to the main menu, before a new or saved game starts): every registered
    /// conversation is discarded.
    pub fn discard_registered(&self) {
        let mut st = self.state.borrow_mut();
        st.registry = Registry::new();
        st.stems.clear();
    }
}

impl Conversations for ConversationSystem {
    fn execute(&self, request: ConversationRequest) -> bool {
        self.start(StartRequest {
            owner: request.owner,
            name: request.name,
            file: request.file,
            flags: request.flags,
            starter: request.starter,
            npc: 0,
        })
    }

    fn end_current(&self) -> bool {
        ConversationSystem::end_current(self)
    }
}

impl Ctx<'_> {
    fn running(&mut self) -> &mut Running {
        self.st.running.as_mut().expect("a running conversation")
    }

    // ---- start

    fn lookup(&mut self, name: &[u8], file: &[u8]) -> Option<(Conversation, Vec<u8>)> {
        let data = &self.p.data;
        let stems = &mut self.st.stems;
        let conv = self
            .st
            .registry
            .request(name, file, |f| {
                let lines = data.conversation_file(f)?;
                let stem = stem_of(f);
                for c in ConversationFile::parse(&lines).conversations {
                    stems.entry(c.key()).or_insert_with(|| stem.clone());
                }
                Some(lines)
            })?
            .clone();
        let stem = self
            .st
            .stems
            .get(&conv.key())
            .cloned()
            .unwrap_or_else(|| stem_of(file));
        Some((conv, stem))
    }

    fn start(&mut self, req: StartRequest) -> bool {
        let Some((conv, stem)) = self.lookup(&req.name, &req.file) else {
            return false;
        };
        if self.st.running.is_some() {
            self.finish(Ending::Replaced);
        }
        let p = self.p;
        let (data, world) = (&p.data, &p.world);

        // Participants.
        let main_name = data.main_character();
        let main = Participant {
            thing: if main_name.is_empty() {
                0
            } else {
                world.cast_lookup(&main_name)
            },
            name: main_name,
        };
        let mut others: Vec<Participant> = Vec::new();
        for ev in &conv.events {
            for node in &ev.nodes {
                let Node::Line { speaker, .. } = node else {
                    continue;
                };
                if (!main.name.is_empty() && eq31(speaker, &main.name))
                    || others.iter().any(|p| eq31(&p.name, speaker))
                {
                    continue;
                }
                let thing = if others.len() + 1 < MAX_PARTICIPANTS {
                    world.cast_lookup(speaker)
                } else {
                    0
                };
                others.push(Participant {
                    name: speaker.clone(),
                    thing,
                });
            }
        }

        let run = Running {
            conv,
            stem,
            owner: req.owner,
            starter: req.starter,
            flags: req.flags,
            npc: req.npc,
            main,
            others,
            event: 0,
            node: 0,
            wait: Wait::Start,
            due: Some(i64::MIN),
            focus: 0,
            kept: VecDeque::new(),
            offered: Vec::new(),
            complete: false,
            result: 0,
            subtitle_lines: 0,
        };

        // What the start does.
        if run.has(flags::STOPACTORS) {
            world.stop_walkers();
        }
        p.screen.begin();
        p.sound.set_ducked(true);
        for thing in run.things() {
            world.cancel_action(thing);
            world.stop_walk(thing);
            world.play_motion(thing, MOTION_LISTEN, MOTION_SPEED);
            world.set_conversation_flag(thing, true);
            if world.is_player_character(thing) && !run.has(flags::NOREMOVEWEAPONS) {
                world.set_weapon_shown(thing, false);
            }
        }
        self.st.running = Some(run);
        true
    }

    // ---- the walk

    fn update(&mut self) {
        let now = self.now;
        let Some(run) = self.st.running.as_ref() else {
            return;
        };
        if !run.due.is_some_and(|d| now >= d) {
            return;
        }
        let (wait, event, next) = (run.wait, run.event, run.node + 1);
        let len = run.conv.events.get(event).map_or(0, |e| e.nodes.len());
        match wait {
            Wait::Start => self.play(0, 0),
            Wait::Node => {
                if next < len {
                    self.play(event, next);
                } else {
                    self.finish(Ending::Finished);
                }
            }
            Wait::Jump(Some(target)) | Wait::Picked(Continuation::Goto(Some(target))) => {
                self.play(target, 0)
            }
            Wait::Jump(None) | Wait::Picked(Continuation::Goto(None)) => {
                self.finish(Ending::Finished)
            }
            Wait::Picked(Continuation::Return(_)) => self.finish(Ending::Returned),
        }
    }

    /// Plays node `node` of event `event`; a node that does not exist ends the conversation.
    fn play(&mut self, event: usize, node: usize) {
        let now = self.now;
        let run = self.running();
        run.event = event;
        run.node = node;
        let Some(n) = run
            .conv
            .events
            .get(event)
            .and_then(|e| e.nodes.get(node))
            .cloned()
        else {
            self.finish(Ending::Finished);
            return;
        };
        let duration = match n {
            Node::Line {
                key,
                speaker,
                flags,
                extra_ms,
            } => self.play_line(&key, &speaker, flags, extra_ms),
            Node::AnswerGoto {
                key,
                target,
                flags,
                extra_ms,
                ..
            } => self.offer(&key, flags, extra_ms, Continuation::Goto(target)),
            Node::AnswerReturn {
                key,
                result,
                flags,
                extra_ms,
            } => self.offer(&key, flags, extra_ms, Continuation::Return(result)),
            Node::Jump { target, .. } => {
                let run = self.running();
                run.wait = Wait::Jump(target);
                run.due = Some(now + JUMP_MS);
                JUMP_MS
            }
            Node::Delay { ms } => {
                let d = i64::from(ms);
                let run = self.running();
                run.wait = Wait::Node;
                run.due = Some(now + d);
                self.convreached(d, 0);
                d
            }
        };
        self.st.steps.push(Step::Node {
            event,
            node,
            duration_ms: duration,
        });
    }

    fn play_line(&mut self, key: &[u8], speaker: &[u8], flags: i32, extra_ms: i32) -> i64 {
        let now = self.now;
        let voice = self.p.data.voice(key);
        let loaded = self.p.sound.load(&voice.sound);
        let d = node_duration_ms(
            flags,
            extra_ms,
            loaded.as_ref().map(|s| s.length_ms),
            &voice.text,
        );
        let thing = self.running().speaker_thing(speaker);
        if let Some(s) = &loaded {
            self.start_voice(s.id, voice_volume(flags));
            if thing != 0 {
                self.p.sound.start_lip_sync(thing, s.id);
            }
        }
        if loaded.is_none() || self.p.data.force_subtitles() {
            let name = self.p.data.text(speaker);
            self.subtitle(&subtitle_text(&name, &voice.text));
        }
        if thing != 0 {
            self.set_focus(thing);
        } else {
            self.remove_focus();
        }
        let run = self.running();
        let record = DialogueRecord {
            kind: DialogueKind::Line,
            conv: run.stem.clone(),
            event: run.event_name(),
            key: key.to_vec(),
            speaker: Some(speaker.to_vec()),
            by: thing,
            voice: loaded.map(|s| s.locator),
        };
        run.wait = Wait::Node;
        run.due = Some(now + d);
        self.st.dialogue.push(record);
        self.convreached(d, thing);
        d
    }

    fn offer(&mut self, key: &[u8], flags: i32, extra_ms: i32, then: Continuation) -> i64 {
        let now = self.now;
        let voice = self.p.data.voice(key);
        let sound = self.p.sound.load(&voice.sound);
        let duration_ms = node_duration_ms(
            flags,
            extra_ms,
            sound.as_ref().map(|s| s.length_ms),
            &voice.text,
        );
        self.p.screen.add_answer(&voice.text);
        self.remove_focus();
        let run = self.running();
        let last = run
            .conv
            .events
            .get(run.event)
            .is_some_and(|e| run.node + 1 >= e.nodes.len());
        let node = run.node;
        run.offered.push(Offered {
            node,
            key: key.to_vec(),
            text: voice.text.clone(),
            flags,
            sound,
            duration_ms,
            then,
        });
        run.complete = last;
        run.wait = Wait::Node;
        run.due = if last { None } else { Some(now + OFFER_MS) };
        let record = DialogueRecord {
            kind: DialogueKind::Offer,
            conv: run.stem.clone(),
            event: run.event_name(),
            key: key.to_vec(),
            speaker: None,
            by: 0,
            voice: None,
        };
        let main = run.main.thing;
        self.st.dialogue.push(record);
        self.convreached(OFFER_MS, main);
        OFFER_MS
    }

    // ---- answers

    fn release_offered(&mut self) {
        let offered = std::mem::take(&mut self.running().offered);
        for o in offered {
            if let Some(s) = o.sound {
                self.p.sound.release(s.id);
            }
        }
        self.running().complete = false;
    }

    fn pick(&mut self, index: usize) -> bool {
        let now = self.now;
        let Some(run) = self.st.running.as_mut() else {
            return false;
        };
        if run.offered.is_empty() {
            return false;
        }
        if !run.complete {
            // A click while the list is still being offered: nothing is picked, the list is cleared.
            self.release_offered();
            self.p.screen.clear_answers();
            return false;
        }
        if index >= run.offered.len() {
            return false;
        }
        let answer = run.offered.remove(index);
        self.release_offered();
        self.p.screen.clear_answers();
        self.stop_voices();
        let main = self.running().main.clone();
        if let Some(s) = &answer.sound {
            self.start_voice(s.id, voice_volume(answer.flags));
            if main.thing != 0 {
                self.p.sound.start_lip_sync(main.thing, s.id);
            }
        }
        if answer.sound.is_none() || self.p.data.force_subtitles() {
            let name = if main.name.is_empty() {
                Vec::new()
            } else {
                self.p.data.text(&main.name)
            };
            self.subtitle(&subtitle_text(&name, &answer.text));
        }
        let run = self.running();
        let record = DialogueRecord {
            kind: DialogueKind::Pick,
            conv: run.stem.clone(),
            event: run.event_name(),
            key: answer.key.clone(),
            speaker: None,
            by: 0,
            voice: None,
        };
        let event = match answer.then {
            Continuation::Goto(Some(target)) => target,
            _ => run.event,
        } as i32;
        if let Continuation::Return(r) = answer.then {
            run.result = r;
        }
        run.wait = Wait::Picked(answer.then);
        run.due = Some(now + answer.duration_ms);
        let (owner, starter, feedback) = (run.owner, run.starter, run.has(flags::WANTFEEDBACK));
        let picked_in = run.event;
        self.st.dialogue.push(record);
        self.p.scripts.net_progress(
            1,
            answer.node as u32,
            picked_in as u32,
            main.thing as u32,
            answer.duration_ms.max(0) as u32,
            Some((None, &answer.key)),
        );
        if main.thing != 0 {
            self.set_focus(main.thing);
        } else {
            self.remove_focus();
        }
        if feedback {
            self.callbacks.push((
                owner,
                Event::convchosen(
                    owner,
                    starter,
                    event,
                    index as i32,
                    answer.duration_ms as i32,
                    main.thing,
                ),
            ));
        }
        self.st.steps.push(Step::Picked {
            index,
            duration_ms: answer.duration_ms,
        });
        true
    }

    // ---- skip and end

    fn skip(&mut self) -> bool {
        let now = self.now;
        let Some(run) = self.st.running.as_ref() else {
            return false;
        };
        if run.has(flags::NOSKIP) {
            return false;
        }
        self.remove_focus();
        self.stop_voices();
        let run = self.running();
        if run.due.is_some() {
            run.due = Some(now + SKIP_MS);
        }
        true
    }

    /// The teardown, then `convended` where it applies.
    fn finish(&mut self, how: Ending) {
        self.stop_voices();
        self.release_offered();
        let Some(run) = self.st.running.take() else {
            return;
        };
        let p = self.p;
        let (screen, sound, world) = (&p.screen, &p.sound, &p.world);
        screen.end();
        sound.set_ducked(false);
        if run.focus != 0 {
            listen(world.as_ref(), run.focus);
        }
        let leaving = self.st.leaving.clone().filter(|_| how == Ending::SceneEnd);
        for thing in run.things() {
            if leaving.as_ref().is_none_or(|t| t.contains(&thing)) {
                world.set_conversation_flag(thing, false);
            }
            world.return_to_idle(thing);
            if world.is_player_character(thing) && !run.has(flags::NORESTOREWEAPONS) {
                world.set_weapon_shown(thing, true);
            }
        }
        self.st.steps.push(Step::Ended {
            how,
            result: run.result,
        });
        self.p
            .scripts
            .net_progress(2, run.result as u32, u32::from(how.aborted()), 0, 0, None);
        if how.sends_convended() {
            self.st.discard_keys = true;
            if run.has(flags::WANTFEEDBACK) {
                self.callbacks.push((
                    run.owner,
                    Event::convended(run.owner, run.starter, how.aborted(), run.result),
                ));
            }
        }
    }

    // ---- voices, subtitles, focus, callbacks

    fn start_voice(&mut self, id: u32, volume: f32) {
        let run = self.running();
        let oldest = (run.kept.len() >= MAX_KEPT_VOICES)
            .then(|| run.kept.pop_front())
            .flatten();
        run.kept.push_back(id);
        if let Some(old) = oldest {
            self.p.sound.stop(old);
        }
        self.p.sound.play(id, volume);
    }

    fn stop_voices(&mut self) {
        let Some(run) = self.st.running.as_mut() else {
            return;
        };
        for id in std::mem::take(&mut run.kept) {
            self.p.sound.stop(id);
        }
    }

    fn subtitle(&mut self, text: &[u8]) {
        let run = self.running();
        let color = SUBTITLE_COLORS[run.subtitle_lines % 2];
        run.subtitle_lines += 1;
        self.p.screen.add_subtitle(text, color);
    }

    fn set_focus(&mut self, thing: Guid) {
        let run = self.running();
        if run.has(flags::NOTALKLISTEN) {
            return;
        }
        let prev = std::mem::replace(&mut run.focus, thing);
        if prev != 0 {
            listen(self.p.world.as_ref(), prev);
        }
        self.p.world.play_motion(thing, MOTION_TALK, MOTION_SPEED);
    }

    fn remove_focus(&mut self) {
        let Some(run) = self.st.running.as_mut() else {
            return;
        };
        let prev = std::mem::replace(&mut run.focus, 0);
        if prev != 0 {
            listen(self.p.world.as_ref(), prev);
        }
    }

    fn convreached(&mut self, duration_ms: i64, speaker: Guid) {
        let run = self.running();
        let (event, node) = (run.event, run.node);
        let line = run
            .conv
            .events
            .get(event)
            .and_then(|e| e.nodes.get(node))
            .and_then(|n| match n {
                Node::Line { key, speaker, .. } => Some((Some(speaker.clone()), key.clone())),
                other => other.key().map(|k| (None, k.to_vec())),
            });
        self.p.scripts.net_progress(
            0,
            node as u32,
            event as u32,
            speaker as u32,
            duration_ms.max(0) as u32,
            line.as_ref().map(|(s, k)| (s.as_deref(), k.as_slice())),
        );
        let run = self.running();
        if !run.has(flags::WANTFEEDBACK) {
            return;
        }
        let ev = Event::convreached(
            run.owner,
            run.starter,
            run.event as i32,
            run.node as i32,
            duration_ms as i32,
            speaker,
        );
        let owner = run.owner;
        self.callbacks.push((owner, ev));
    }
}

/// The listen motion of a thing that loses the focus: `MOTION_LISTEN`, or `MOTION_STAND` without one.
fn listen(world: &dyn ConvWorld, thing: Guid) {
    let motion = if world.has_motion(thing, MOTION_LISTEN) {
        MOTION_LISTEN
    } else {
        MOTION_STAND
    };
    world.play_motion(thing, motion, MOTION_SPEED);
}
