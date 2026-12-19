//! The host of a started game, at protocol level: the answer to a client's
//! start request (`0x3f` to the revive place), the report `0x3d` and the snapshot of `sync model` §6 with the
//! placement `0x3e`, travel (§19: one `0x3f` to every client, the location made resident with the load-screen pair
//! `0x48`), the live locations, chat in play (`messages seq` §2.2, §2.3: prefixes, dice, whisper by
//! name, recipients), the action request `0x1e` with its refusals, the revive request `0x49`, the describe request
//! `0x12`, the other requests of `messages rpg` / `messages thing` / `messages seq` handed to the game
//! with the engine's sender checks, the ping echo, the storyteller's pause, kick and locks, a player gone
//! and the close in play, and the recipient sets of `sync model` §2 for everything the game sends.
//!
//! The game's side is a [`HostPlayWorld`] (like the client's `ClientWorld`): it owns the locations, things, scripts
//! and rules; the session decides what goes on the wire, when, and to whom. The game's own messages (walks, states,
//! effects, the rpg messages, script output) reach the clients through [`HostSession::route`] or the world's queue
//! [`HostPlayWorld::take_out`], with a recipient set [`To`].

use super::host_msg::{Request, path_end_slot};
use super::{HostSession, HostWorld, PlayChat, SessionEvent, SlotInfo, record, slot, speaker_name};
use crate::lobby::flags;
use crate::msg::{Chat, ChatLine};
use crate::packet::Msg;
use crate::play_msg::{
    ActionRequest, Field, Location, Place, Placement, Report, SceneIds, TextKey, WaitPane, Word, ty,
};

/// The limit of resident locations on the host.
pub const PLAY_RESIDENT_LIMIT: usize = 11;

/// The most host events kept while the screens do not take them ([`HostSession::take_host_events`]).
pub const HOST_EVENTS_KEPT: usize = 1_024;

/// The hearing distance of a say, an emote and a roll.
pub const NEAR: f32 = 5_000.0;

/// String keys the host's side of play uses.
pub mod key {
    pub const SAY_FAILED: &str = "MP_SAYFAILED";
    pub const WHISPER_NOT_FOUND: &str = "UI_NET_WHISPERNOTFOUND";
    pub const POSSESSED: &str = "UI_NET_POSSESSED";
    pub const PAUSE: &str = "UI_STSBPAUSE";
    pub const UNPAUSE: &str = "UI_STSBUNPAUSE";
    pub const LOCKED: &str = "UI_STCPLOCKED";
    pub const UNLOCKED: &str = "UI_STCPUNLOCKED";
    pub const COMMS_LOCKED: &str = "UI_STCPCOMMSLOCKED";
    pub const COMMS_UNLOCKED: &str = "UI_STCPCOMMSUNLOCKED";
}

/// The colour of the host's text lines to one client: white with alpha FF.
pub const WHITE: u32 = 0xFFFF_FFFF;
/// The colour of `UI_NET_WHISPERNOTFOUND`.
pub const WHISPER_NOT_FOUND_COLOUR: u32 = 0xFFFF_4040;

/// Where the host last sent a slot's player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceRecord {
    pub location: u32,
    /// An entrance number, or −2: at the end of a teleport.
    pub entry: i32,
    /// The teleport number (0 … 15), meaningful with entry −2 only.
    pub teleport: u32,
    /// The teleport end: 0 the caster end, 1 the place end.
    pub end: u8,
}

impl PlaceRecord {
    /// An entrance of a location (no teleport).
    pub fn entrance(location: u32, entry: i32) -> Self {
        PlaceRecord {
            location,
            entry,
            teleport: 0,
            end: 0,
        }
    }
}

/// A recipient set of `sync model` §2 (client slots only; the host's own side never receives these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// location(L): every client slot in state 4 with a player standing in L; `None` = the slots whose player stands
    /// in no location.
    Location(Option<u32>),
    /// world: every client slot in state 4.
    World,
    /// all: every client slot that is not free.
    All,
    /// slot(k): the one client slot k (nothing for 0).
    Slot(u8),
    /// The client slot whose player is this thing (nothing when none or the host's).
    PlayerOf(u32),
    /// The action message `0x1f`: location(L) of the actor and, for the player of a
    /// client slot standing in no location, that slot as well (it then gets the message twice).
    Action { location: Option<u32>, actor: u32 },
    /// A set the game computed (the distance audiences of `messages seq` §3, §5.3).
    Slots(Vec<u8>),
}

/// A message of the game for the clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Out {
    pub to: To,
    pub msg: Msg,
    pub guaranteed: bool,
}

impl Out {
    pub fn new(to: To, msg: Msg, guaranteed: bool) -> Self {
        Out {
            to,
            msg,
            guaranteed,
        }
    }
}

/// The host's own chat-box lines that are not deliveries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// `MP_TRIEDTOSAY` "%S tried to say '%T' (posessed)", colour DD4040.
    TriedToSay,
    /// `MP_WHISPERALT` "%S whispers to %R, '%T'", colour 40D040 (the storyteller's copy of a whisper).
    WhisperAlt,
    /// `MP_TEAMSAYALT` "%S tells team %D, '%T'", colour DD80FF (the storyteller's copy of a team line).
    TeamSayAlt,
}

impl NoteKind {
    pub fn key(self) -> &'static str {
        match self {
            NoteKind::TriedToSay => "MP_TRIEDTOSAY",
            NoteKind::WhisperAlt => "MP_WHISPERALT",
            NoteKind::TeamSayAlt => "MP_TEAMSAYALT",
        }
    }

    /// RGB, 0xRRGGBB.
    pub fn colour(self) -> u32 {
        let (r, g, b): (u32, u32, u32) = match self {
            NoteKind::TriedToSay => (0xDD, 0x40, 0x40),
            NoteKind::WhisperAlt => (0x40, 0xD0, 0x40),
            NoteKind::TeamSayAlt => (0xDD, 0x80, 0xFF),
        };
        (r << 16) | (g << 8) | b
    }
}

/// What the host's side of play tells the host's screens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    /// A line for the host's chat box: `speaker` `None` = `MP_SOMEONE`; `other` the target's name (`%R`) or the team
    /// number (`%D`).
    Note {
        kind: NoteKind,
        speaker: Option<Vec<u8>>,
        other: Vec<u8>,
        text: Vec<u8>,
    },
    /// A screen message of the host's status bar (pause, locks).
    Status(&'static str),
    /// A client slot's player was placed in a location (its slot is in the world).
    Placed { slot: u8, location: u32 },
    /// A slot was kicked.
    Kicked { slot: u8 },
}

impl HostEvent {
    /// A note's line: `text` resolves a key (`MP_SOMEONE` included).
    pub fn render(&self, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Option<Vec<u8>> {
        let HostEvent::Note {
            kind,
            speaker,
            other,
            text: t,
        } = self
        else {
            return None;
        };
        let name = speaker.clone().unwrap_or_else(|| text(super::key::SOMEONE));
        let form = text(kind.key());
        let mut out = Vec::new();
        let mut i = 0;
        while i < form.len() {
            if form[i] == b'%' && i + 1 < form.len() {
                let sub: Option<&[u8]> = match form[i + 1] {
                    b'S' => Some(&name),
                    b'T' => Some(t),
                    b'R' | b'D' => Some(other),
                    _ => None,
                };
                if let Some(s) = sub {
                    out.extend_from_slice(s);
                    i += 2;
                    continue;
                }
            }
            out.push(form[i]);
            i += 1;
        }
        Some(out)
    }
}

/// The game side of a host in play: its locations, things, scripts and rules. The session calls it at the moments of
/// `session` part 2; every message it wants sent goes through [`HostPlayWorld::take_out`] (drained by the session
/// after each call and at each update) or [`HostSession::route`].
pub trait HostPlayWorld: HostWorld {
    /// The chronicle's number of locations.
    fn location_count(&mut self) -> u32;
    /// The revive place: location and entry (`reviveloc`, `session` §15).
    fn revive_place(&mut self) -> (u32, i32);
    /// Whether the location's world is built and kept (resident).
    fn is_resident(&mut self, location: u32) -> bool;
    /// Builds a location that is not resident (its scene things numbered from the host's id counter); false when it
    /// failed. The session sends the load-screen pair around the call and keeps it resident.
    fn build_location(&mut self, location: u32) -> bool;
    /// Frees a resident location that no player needs (the limit of §20).
    fn free_location(&mut self, _location: u32) {}
    /// The location's scene name as the host holds it (`null` for none, as the chronicle writes it).
    fn scene_name(&mut self, location: u32) -> Vec<u8>;
    /// The two id bases of a resident location: the level-scene base and the location-scene
    /// base (0 when the location has no location scene).
    fn scene_bases(&mut self, location: u32) -> (u32, u32);
    /// The id the host's counter gives next, with the host bit.
    fn next_thing_id(&mut self) -> u32;
    /// The scene ids of a resident location: list 0 (the level scene) and, when the
    /// location has one, list 1 (the location scene); 0 = no thing for that record.
    fn scene_ids(&mut self, location: u32) -> (Vec<u32>, Option<Vec<u32>>);
    /// Points 3 … 5 of the snapshot for the slot entering `location`, in order.
    fn snapshot(&mut self, location: u32, slot: u8) -> Vec<Msg>;
    /// A thing's place message `0x1b`; `None` when it does not exist.
    fn place_of(&mut self, thing: u32) -> Option<Place>;
    /// A thing's location and position; `None` when it does not exist or stands in no location.
    fn position(&mut self, thing: u32) -> Option<(u32, [f32; 3])>;
    /// A character's team (`GetActorTeam`).
    fn team(&mut self, _thing: u32) -> u8 {
        0
    }
    /// The display name of a character that is not a slot's player.
    fn character_name(&mut self, _thing: u32) -> Option<Vec<u8>> {
        None
    }
    /// Whether the thing exists and is an actor or a player.
    fn is_actor(&mut self, thing: u32) -> bool;
    /// The character the host's user controls (its own player, or one the storyteller possesses).
    fn host_controlled(&mut self) -> u32;
    /// Whether a client's player can be placed in this location now (its report is carried out then; until then it
    /// waits in state 3). Every location by default.
    fn can_place(&mut self, _location: u32) -> bool {
        true
    }
    /// `session` §18.4 step 5: puts the player of slot k at its place record (the entrance of (entry, member
    /// k + 1), else of (entry, member 2); at a teleport end for entry −2, with the teleport's clean-up); `None` when
    /// that place does not exist.
    fn place_player(&mut self, slot: u8, thing: u32, record: &PlaceRecord) -> Option<Placement>;
    /// §18.4 step 6: the scripts are told (`joined(player)` when `first`, then `beginscene(player, 0)`).
    fn player_entered(&mut self, slot: u8, thing: u32, location: u32, first: bool);
    /// §19 step 3 for every travelling slot (the action stopped, forced; the walk stopped; a possession ended; the
    /// brain back to its base mode unless frenzied) and, for a client slot (k ≠ 0), step 5: `endscene` to the location
    /// it leaves (`from`), the player taken out of its location, the slot's conversation ended and its trade closed.
    fn player_travels(&mut self, slot: u8, thing: u32, from: Option<u32>, to: &PlaceRecord);
    /// §19 step 4: the host's own player changes location as in single player (its screens closed; the location left
    /// written; the new one's scene begins with the host's party placed).
    fn host_enters(&mut self, record: &PlaceRecord);
    /// `messages thing` §6.1: carries out an action request whose checks the session has made.
    fn action(&mut self, slot: u8, request: &ActionRequest);
    /// Whether slot k may command `actor` (an engine host MAY refuse an actor that is not the sender's player or a
    /// pet / possessed actor of it, `sync model` §3 point 7; the default: only its own player).
    fn commands(&mut self, slot: u8, actor: u32, own: u32) -> bool {
        let _ = slot;
        actor == own
    }
    /// A request of `messages rpg`, `messages thing` §5.5 or `messages seq` from slot k whose player is
    /// `player` (the actor a request names is that player: checked by the session).
    fn request(&mut self, slot: u8, player: u32, request: Request);
    /// `session` §22: revives the player when it is dead or has health 0 (as `ReviveActor(1, 1)`); whether it
    /// did.
    fn revive_player(&mut self, slot: u8, thing: u32) -> bool;
    /// `messages thing` §3.4 for a thing that is no slot's player: what describes it to the sender (`0x35` for
    /// an item in an inventory, `0x03` for a thing in the sender's location), or nothing.
    fn describe(&mut self, _slot: u8, _thing: u32) -> Vec<Msg> {
        Vec::new()
    }
    /// The game's messages since the last call, in order.
    fn take_out(&mut self) -> Vec<Out> {
        Vec::new()
    }
}

/// The host's state of play.
#[derive(Debug, Clone)]
pub(super) struct HostPlay {
    /// The guarantee mark of every payload logged (tests).
    pub(super) marks: Vec<bool>,
    records: [Option<PlaceRecord>; 8],
    /// The location each slot's player stands in.
    standing: [Option<u32>; 8],
    /// The slot's player has been placed once (its `joined` was told).
    entered: [bool; 8],
    /// The thing of each slot's player as last seen (a change resets the slot's state of play).
    occupant: [u32; 8],
    /// The resident locations the session keeps, least recently used first.
    resident: Vec<u32>,
    /// A client's report `0x3d` for a location where its player cannot be placed yet
    /// ([`HostPlayWorld::can_place`]): carried out when it can.
    pending: [Option<Report>; 8],
    paused: bool,
    started: bool,
    rng: u64,
    /// What the host's screens are told ([`HostSession::take_host_events`]).
    events: Vec<HostEvent>,
}

impl HostPlay {
    pub(super) fn new(seed: u64) -> Self {
        HostPlay {
            marks: Vec::new(),
            records: [None; 8],
            standing: [None; 8],
            entered: [false; 8],
            occupant: [0; 8],
            resident: Vec::new(),
            pending: [None; 8],
            paused: false,
            started: false,
            rng: seed ^ 0x9E37_79B9_7F4A_7C15,
            events: Vec::new(),
        }
    }

    /// The location number of a slot's player for its record `0x32`.
    pub(super) fn location_of(&self, k: usize) -> u32 {
        self.standing.get(k).copied().flatten().unwrap_or(0)
    }

    /// A die of ten sides.
    fn d10(&mut self) -> u8 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 33) % 10) as u8 + 1
    }
}

/// Blanks of the whisper match.
fn blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn starts_with_ci(text: &[u8], prefix: &[u8]) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// The text after a matched name, one blank after it skipped.
fn after_name(text: &[u8], n: usize) -> Vec<u8> {
    let mut i = n;
    if text.get(i).is_some_and(|b| blank(*b)) {
        i += 1;
    }
    text.get(i..).unwrap_or_default().to_vec()
}

/// The shortenings of a name, longest first: the last word dropped again and again while words remain.
fn shortenings(name: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut n = name.to_vec();
    loop {
        while n.last().is_some_and(|b| blank(*b)) {
            n.pop();
        }
        while n.last().is_some_and(|b| !blank(*b)) {
            n.pop();
        }
        while n.last().is_some_and(|b| blank(*b)) {
            n.pop();
        }
        if n.is_empty() {
            return out;
        }
        out.push(n.clone());
    }
}

/// The dice text of a roll: n read as the C library reads a number (blanks skipped, an
/// optional sign, digits; none → 0), taken as unsigned and capped at 20, max(n, 1) dice.
pub fn dice_count(rest: &[u8]) -> usize {
    let mut i = 0;
    while rest
        .get(i)
        .is_some_and(|b| b.is_ascii_whitespace() || *b == 0x0b)
    {
        i += 1;
    }
    let neg = match rest.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut n: u64 = 0;
    while let Some(d) = rest.get(i).filter(|b| b.is_ascii_digit()) {
        n = (n * 10 + u64::from(d - b'0')).min(1_000);
        i += 1;
    }
    let n = if neg && n > 0 { 20 } else { n.min(20) };
    n.max(1) as usize
}

impl HostSession {
    fn thing_of(&self, k: usize) -> Option<u32> {
        self.slots
            .get(k)
            .and_then(|s| s.player.as_ref())
            .map(|p| p.thing)
    }

    /// The slot (0 … 7) whose player is `thing`.
    fn slot_of_thing(&self, thing: u32) -> Option<usize> {
        if thing == 0 {
            return None;
        }
        (0..8).find(|&k| self.slots[k].occupied() && self.thing_of(k) == Some(thing))
    }

    /// The client slots a recipient set names, in slot order (a slot twice for [`To::Action`]'s double).
    pub fn recipients(&self, to: &To) -> Vec<usize> {
        let in_world =
            |k: usize| self.slots[k].state == slot::IN_WORLD && self.slots[k].player.is_some();
        match to {
            To::Location(l) => (1..8)
                .filter(|&k| in_world(k) && self.play.standing[k] == *l)
                .collect(),
            To::World => (1..8)
                .filter(|&k| self.slots[k].state == slot::IN_WORLD)
                .collect(),
            To::All => (1..8).filter(|&k| self.slots[k].occupied()).collect(),
            To::Slot(k) => {
                let k = usize::from(*k);
                ((1..8).contains(&k) && self.slots[k].occupied())
                    .then_some(k)
                    .into_iter()
                    .collect()
            }
            To::PlayerOf(t) => self
                .slot_of_thing(*t)
                .filter(|&k| k >= 1)
                .into_iter()
                .collect(),
            To::Action { location, actor } => {
                let mut v = self.recipients(&To::Location(*location));
                if let Some(k) = self.slot_of_thing(*actor).filter(|&k| k >= 1)
                    && self.play.standing[k].is_none()
                {
                    v.push(k);
                }
                v
            }
            To::Slots(v) => v
                .iter()
                .map(|k| usize::from(*k))
                .filter(|&k| (1..8).contains(&k) && self.slots[k].occupied())
                .collect(),
        }
    }

    /// Queues a message of the game to a recipient set.
    pub fn route(&mut self, to: &To, m: &Msg, guaranteed: bool) {
        for k in self.recipients(to) {
            self.send_to(k, m, guaranteed);
        }
    }

    /// The recipients of an effect start by the definition's flags: 0x80 none; 0x40
    /// the owner's client slot only; otherwise all for a player, the actor's location for any other actor.
    pub fn effect_start_to(
        &self,
        def_flags: u32,
        actor: u32,
        actor_is_player: bool,
        location: Option<u32>,
    ) -> Option<To> {
        if def_flags & 0x80 != 0 {
            None
        } else if def_flags & 0x40 != 0 {
            self.slot_of_thing(actor)
                .filter(|&k| k >= 1)
                .map(|k| To::Slot(k as u8))
        } else if actor_is_player {
            Some(To::All)
        } else {
            Some(To::Location(location))
        }
    }

    /// The recipients of an effect end: 0x80 none; 0x40 for a player only, its client
    /// slot, or world for the host's own player and a player of no slot; otherwise world for a player, the actor's
    /// location for any other actor.
    pub fn effect_end_to(
        &self,
        def_flags: u32,
        actor: u32,
        actor_is_player: bool,
        location: Option<u32>,
    ) -> Option<To> {
        if def_flags & 0x80 != 0 {
            None
        } else if def_flags & 0x40 != 0 {
            if !actor_is_player {
                return None;
            }
            Some(match self.slot_of_thing(actor).filter(|&k| k >= 1) {
                Some(k) => To::Slot(k as u8),
                None => To::World,
            })
        } else if actor_is_player {
            Some(To::World)
        } else {
            Some(To::Location(location))
        }
    }

    /// The place record of a slot (where the host last sent its player).
    pub fn place_record(&self, k: usize) -> Option<PlaceRecord> {
        self.play.records.get(k).copied().flatten()
    }

    /// The location a slot's player stands in.
    pub fn standing(&self, k: usize) -> Option<u32> {
        self.play.standing.get(k).copied().flatten()
    }

    /// The locations a slot's player is on its way to (`session` §15: a slot in state 3 or 5 that stands in no
    /// location, by its place record): the host keeps them resident for the coming placement.
    pub fn travel_targets(&self) -> std::collections::BTreeSet<u32> {
        (0..8)
            .filter(|&k| {
                self.slots[k].occupied()
                    && matches!(self.slots[k].state, slot::TRAVELLING | slot::ENTERING)
                    && self.play.standing[k].is_none()
            })
            .filter_map(|k| self.play.records[k].map(|r| r.location))
            .collect()
    }

    /// Whether the storyteller has paused the game.
    pub fn paused(&self) -> bool {
        self.play.paused
    }

    /// The resident locations the session keeps, least recently used first.
    pub fn resident(&self) -> &[u32] {
        &self.play.resident
    }

    /// What the host's side of play told the host's screens since the last call (notes for its chat box, status-bar
    /// messages, placements, kicks); its own chat-box deliveries come as [`SessionEvent::Chat`].
    pub fn take_host_events(&mut self) -> Vec<HostEvent> {
        std::mem::take(&mut self.play.events)
    }

    /// The guarantee marks of the payloads logged since the last call (with [`HostSession::log_payloads`]).
    pub fn take_payload_marks(&mut self) -> Vec<bool> {
        std::mem::take(&mut self.play.marks)
    }

    /// A slot whose player changed (freed, or a new joiner) starts its state of play afresh; the screens' events not
    /// taken are kept to [`HOST_EVENTS_KEPT`].
    fn sync_slots(&mut self) {
        let n = self.play.events.len();
        if n > HOST_EVENTS_KEPT {
            self.play.events.drain(..n - HOST_EVENTS_KEPT);
        }
        for k in 0..8 {
            let t = if self.slots[k].occupied() {
                self.thing_of(k).unwrap_or(0)
            } else {
                0
            };
            if t != self.play.occupant[k] {
                self.play.occupant[k] = t;
                self.play.records[k] = None;
                self.play.standing[k] = None;
                self.play.entered[k] = false;
                self.play.pending[k] = None;
            }
        }
    }

    /// Sends the game's queued messages.
    fn drain(&mut self, world: &mut dyn HostPlayWorld) {
        for o in world.take_out() {
            self.route(&o.to, &o.msg, o.guaranteed);
        }
    }

    /// One net update of a started game: the game's queued messages, then the batched payloads go out, then everything
    /// waiting is read; the client messages of play are carried out here (instead of [`SessionEvent::FromSlot`]), the
    /// start request answered with the location message. The forming game's part is [`HostSession::update`]'s.
    pub fn update_play(&mut self, world: &mut dyn HostPlayWorld) -> Vec<SessionEvent> {
        self.sync_slots();
        self.drain(world);
        // A report that waited for its location (the host's own entry to it, a build in the game's frame).
        for k in 1..8 {
            if let Some(r) = self.play.pending[k]
                && world.can_place(r.location)
            {
                self.play.pending[k] = None;
                self.report(k, r, world);
            }
        }
        let base: &mut dyn HostWorld = &mut *world;
        let evs = self.update(base);
        self.play_events(evs, world)
    }

    /// Handles one payload as if DirectPlay had delivered it from player `from` (the replay and fuzz tests), with the
    /// host's side of play; its answers are queued for the next update.
    pub fn receive_play(
        &mut self,
        from: u32,
        data: &[u8],
        world: &mut dyn HostPlayWorld,
    ) -> Vec<SessionEvent> {
        self.sync_slots();
        let base: &mut dyn HostWorld = &mut *world;
        self.receive_payload(from, data, base);
        let evs = std::mem::take(&mut self.events);
        self.play_events(evs, world)
    }

    fn play_events(
        &mut self,
        evs: Vec<SessionEvent>,
        world: &mut dyn HostPlayWorld,
    ) -> Vec<SessionEvent> {
        self.sync_slots();
        let mut out = Vec::new();
        for e in evs {
            match e {
                SessionEvent::FromSlot { slot: k, msg } => {
                    self.play_message(usize::from(k), msg, world);
                }
                SessionEvent::EnterRequested { slot: k } => {
                    self.enter(usize::from(k), world);
                    out.push(e);
                }
                SessionEvent::Started => {
                    self.begin_play(world);
                    out.push(e);
                }
                e => out.push(e),
            }
            self.sync_slots();
        }
        self.drain(world);
        out.extend(std::mem::take(&mut self.events));
        out
    }

    /// The host presses Start in play mode: the roster and names of phase 2 go to
    /// every client, then the host's player enters the revive place (made resident).
    pub fn start_play(&mut self, world: &mut dyn HostPlayWorld) {
        self.start();
        self.begin_play(world);
    }

    fn begin_play(&mut self, world: &mut dyn HostPlayWorld) {
        if self.play.started || self.phase != super::phase::STARTED {
            return;
        }
        self.play.started = true;
        self.sync_slots();
        let (l, e) = world.revive_place();
        let rec = PlaceRecord::entrance(l, e);
        self.make_resident(l, world);
        world.host_enters(&rec);
        self.play.records[0] = Some(rec);
        self.play.standing[0] = Some(l);
        self.drain(world);
    }

    /// Makes a location resident: building it, with `0x48` {0, 1} before and {0, 0} after to every client in
    /// the world, when it is not; then the least recently used location beyond [`PLAY_RESIDENT_LIMIT`] that no
    /// player stands in or travels to is freed.
    fn make_resident(&mut self, l: u32, world: &mut dyn HostPlayWorld) -> bool {
        self.play.resident.retain(|&r| r != l);
        if world.is_resident(l) {
            self.play.resident.push(l);
            return true;
        }
        self.route(
            &To::World,
            &WaitPane {
                mode: 0,
                open: true,
            }
            .msg(),
            true,
        );
        let built = world.build_location(l);
        self.drain(world);
        self.route(
            &To::World,
            &WaitPane {
                mode: 0,
                open: false,
            }
            .msg(),
            true,
        );
        if built {
            self.play.resident.push(l);
            while self.play.resident.len() > PLAY_RESIDENT_LIMIT {
                let needed = |r: u32, s: &Self| {
                    (0..8).any(|k| {
                        s.play.standing[k] == Some(r)
                            || (matches!(s.slots[k].state, slot::TRAVELLING | slot::ENTERING)
                                && s.play.records[k].is_some_and(|p| p.location == r))
                    })
                };
                let Some(i) = (0..self.play.resident.len())
                    .find(|&i| !needed(self.play.resident[i], self) && self.play.resident[i] != l)
                else {
                    break;
                };
                let r = self.play.resident.remove(i);
                world.free_location(r);
            }
        }
        built
    }

    /// The location message `0x3f` for slot k going to `rec`: the bases of the resident location, or the id
    /// the counter gives next and 0.
    fn location_msg(&mut self, k: u8, rec: &PlaceRecord, world: &mut dyn HostPlayWorld) -> Msg {
        let (level_base, location_base) = if world.is_resident(rec.location) {
            world.scene_bases(rec.location)
        } else {
            (world.next_thing_id(), 0)
        };
        Location {
            slot: k,
            location: rec.location,
            entry: rec.entry,
            teleport: if rec.entry == -2 { rec.teleport } else { 0 },
            end: if rec.entry == -2 { rec.end } else { 0 },
            scene: Field::of(&world.scene_name(rec.location)),
            level_base,
            location_base,
        }
        .msg()
    }

    /// §18.2: the answer to a start request (the slot is in state 5): the revive place, made resident, then `0x3f` to
    /// that slot only.
    fn enter(&mut self, k: usize, world: &mut dyn HostPlayWorld) {
        if !(1..8).contains(&k) || self.thing_of(k).is_none() {
            return;
        }
        let (l, e) = world.revive_place();
        let rec = PlaceRecord::entrance(l, e);
        self.play.records[k] = Some(rec);
        self.play.standing[k] = None;
        self.make_resident(l, world);
        let m = self.location_msg(k as u8, &rec, world);
        self.send_to(k, &m, true);
    }

    /// The travel of slot k's player: `0x3f` to every client slot that is not free (k included), the location
    /// made resident, the travel's resets; the host's own player changes location at once, a client's player stands
    /// nowhere in state 3 until its report.
    pub fn travel(&mut self, k: u8, rec: PlaceRecord, world: &mut dyn HostPlayWorld) {
        let ku = usize::from(k);
        if ku > 7 || !self.in_game() || rec.location >= world.location_count() {
            return;
        }
        let Some(thing) = self.thing_of(ku) else {
            return;
        };
        if ku != 0 && matches!(self.slots[ku].state, slot::FREE | slot::JOINED) {
            return;
        }
        let m = self.location_msg(k, &rec, world);
        self.route(&To::All, &m, true);
        self.make_resident(rec.location, world);
        let from = self.play.standing[ku];
        world.player_travels(k, thing, from, &rec);
        self.play.records[ku] = Some(rec);
        self.play.pending[ku] = None;
        if ku == 0 {
            world.host_enters(&rec);
            self.play.standing[0] = Some(rec.location);
        } else {
            self.play.standing[ku] = None;
            self.slots[ku].state = slot::TRAVELLING;
        }
        self.drain(world);
    }

    /// `Jump(location, entry)` and the host's console `jump`: every client slot whose state is neither 0 nor 2
    /// and that has a player, in slot order, then the host's player last.
    pub fn jump(&mut self, location: u32, entry: i32, world: &mut dyn HostPlayWorld) {
        let rec = PlaceRecord::entrance(location, entry);
        for k in 1..8u8 {
            let s = &self.slots[usize::from(k)];
            if !matches!(s.state, slot::FREE | slot::JOINED) && s.player.is_some() {
                self.travel(k, rec, world);
            }
        }
        if self.slots[0].player.is_some() {
            self.travel(0, rec, world);
        }
    }

    /// The host's own revive request (`session` §22: the escape menu's revive button on the host is handled
    /// at once by the host's own receiving side): as a `0x49` from slot 0.
    pub fn revive_own(&mut self, world: &mut dyn HostPlayWorld) {
        let own = self.thing_of(0).unwrap_or(0);
        self.play_message(0, Msg::new(ty::REVIVE, own.to_le_bytes().to_vec()), world);
    }

    /// A message of play from client slot k (or the host's own chat line, slot 0).
    fn play_message(&mut self, k: usize, m: Msg, world: &mut dyn HostPlayWorld) {
        let Some(own) = self.thing_of(k) else {
            return;
        };
        match m.ty {
            ty::REPORT => {
                if let Some(r) = Report::decode(&m.body) {
                    self.report(k, r, world);
                }
            }
            0x07 => {
                if let Some(l) = ChatLine::decode(&m.body) {
                    self.play_chat(k, l.thing, &l.text(), world);
                }
            }
            ty::ACTION_REQUEST => self.action_request(k, own, &m.body, world),
            ty::REVIVE => {
                // §22: the id in the body is not used; a short body is ignored.
                if m.body.len() >= 4 && world.revive_player(k as u8, own) {
                    self.drain(world);
                    let (l, e) = world.revive_place();
                    self.travel(k as u8, PlaceRecord::entrance(l, e), world);
                }
            }
            ty::DESCRIBE => self.describe(k, &m.body, world),
            // Neither handled from a client (`messages thing` §3.3 SHOULD ignore `0x11`; `0x31` and `0x08` are
            // the host's own).
            0x11 | 0x31 | 0x08 => {}
            0x2d => {
                if path_end_slot(&m.body) == Some(k as u8)
                    && let Some(r) = Request::decode(m.ty, &m.body)
                {
                    world.request(k as u8, own, r);
                }
            }
            t => {
                if k == 0 {
                    return;
                }
                if let Some(r) = Request::decode(t, &m.body) {
                    // `messages rpg` §9: only the sender's own player.
                    if r.actor().is_some_and(|a| a != own) {
                        return;
                    }
                    world.request(k as u8, own, r);
                }
            }
        }
        self.drain(world);
    }

    /// §18.4 and `sync model` §6: the report, the snapshot, the placement, the scripts.
    fn report(&mut self, k: usize, r: Report, world: &mut dyn HostPlayWorld) {
        if k == 0 || r.location >= world.location_count() || self.play.standing[k].is_some() {
            return;
        }
        let (Some(thing), Some(rec)) = (self.thing_of(k), self.play.records[k]) else {
            return;
        };
        if r.location != rec.location {
            self.travel(k as u8, rec, world);
            return;
        }
        if r.entry != rec.entry {
            return;
        }
        let l = rec.location;
        self.slots[k].state = slot::TRAVELLING;
        if !world.can_place(l) {
            self.play.pending[k] = Some(r);
            return;
        }
        self.play.pending[k] = None;
        // 1. Every other slot's player in that location: its place.
        for i in 0..8 {
            if i == k || self.play.standing[i] != Some(l) {
                continue;
            }
            if let Some(p) = self.thing_of(i).and_then(|t| world.place_of(t)) {
                self.send_to(k, &p.msg(), true);
            }
        }
        // 2. The scene ids, list 0 then list 1, in chunks of 32.
        let (level, location) = world.scene_ids(l);
        for (list, ids) in [(0u16, Some(level)), (1, location)] {
            let Some(ids) = ids else { continue };
            for (c, chunk) in ids.chunks(SceneIds::MAX).enumerate() {
                let m = SceneIds {
                    list,
                    start: (c * SceneIds::MAX) as u16,
                    ids: chunk.to_vec(),
                }
                .msg();
                self.send_to(k, &m, true);
            }
        }
        // 3 … 5. The location's things.
        for m in world.snapshot(l, k as u8) {
            self.send_to(k, &m, true);
        }
        self.drain(world);
        // The placement (an engine SHOULD place a player whose entrance or teleport end is missing on entry 0, §29).
        let mut placed = world.place_player(k as u8, thing, &rec);
        if placed.is_none() && (rec.entry != 0 || rec.teleport != 0 || rec.end != 0) {
            placed = world.place_player(k as u8, thing, &PlaceRecord::entrance(l, 0));
        }
        let Some(p) = placed else {
            self.drain(world);
            return;
        };
        self.slots[k].state = slot::IN_WORLD;
        self.play.standing[k] = Some(l);
        self.route(&To::Location(Some(l)), &p.msg(), true);
        let first = !self.play.entered[k];
        self.play.entered[k] = true;
        world.player_entered(k as u8, thing, l, first);
        self.drain(world);
        self.play.events.push(HostEvent::Placed {
            slot: k as u8,
            location: l,
        });
        self.events.push(SessionEvent::RosterChanged);
    }

    /// A text line by key `0x29` to slot k.
    fn text_key(&mut self, k: usize, key: &str, colour: u32) {
        if k >= 1 {
            let m = TextKey {
                key: Field::of(key.as_bytes()),
                colour,
            }
            .msg();
            self.send_to(k, &m, true);
        }
    }

    /// `messages thing` §6.1.
    fn action_request(&mut self, k: usize, own: u32, body: &[u8], world: &mut dyn HostPlayWorld) {
        let Some(a) = ActionRequest::decode(body) else {
            return;
        };
        if !world.is_actor(a.actor) {
            return;
        }
        if a.actor == world.host_controlled() {
            self.text_key(k, key::POSSESSED, WHITE);
            return;
        }
        if self.play.paused {
            self.text_key(k, key::PAUSE, WHITE);
            return;
        }
        if !world.commands(k as u8, a.actor, own) {
            return;
        }
        world.action(k as u8, &a);
    }

    /// `messages thing` §3.4: only from a client slot in the world.
    fn describe(&mut self, k: usize, body: &[u8], world: &mut dyn HostPlayWorld) {
        let Some(w) = Word::decode(ty::DESCRIBE, body) else {
            return;
        };
        if k == 0 || self.slots[k].state != slot::IN_WORLD || w.value == 0 {
            return;
        }
        if let Some(i) = self.slot_of_thing(w.value) {
            if let Some(r) = record(i, &self.slots[i], self.play.location_of(i)) {
                self.send_to(k, &r.msg(), true);
            }
            if let Some(p) = world.place_of(w.value) {
                self.send_to(k, &p.msg(), true);
            }
            return;
        }
        for m in world.describe(k as u8, w.value) {
            self.send_to(k, &m, true);
        }
    }

    /// The host's own chat line in play: an empty
    /// line and a console line (`*`) are not sent; the speaker is the host's controlled character. Before the host is
    /// in the world, the forming game's kind 8.
    pub fn say(&mut self, line: &[u8], world: &mut dyn HostPlayWorld) {
        if line.is_empty() || line[0] == b'*' || !self.in_game() {
            return;
        }
        let speaker = world.host_controlled();
        if self.slots[0].state == slot::IN_WORLD && speaker != 0 {
            if !world.is_actor(speaker) {
                return;
            }
            let l = ChatLine::new(speaker, line);
            self.play_chat(0, speaker, &l.text(), world);
            self.drain(world);
        } else {
            self.chat_line(0, &ChatLine::new(0, line));
        }
    }

    fn name_of(&self, thing: u32, world: &mut dyn HostPlayWorld) -> Option<Vec<u8>> {
        speaker_name(&self.slots, thing).or_else(|| world.character_name(thing))
    }

    /// One delivery `0x08` to the slots `to` (slot 0: the host's own chat box at once).
    fn deliver(
        &mut self,
        kind: u8,
        speaker: u32,
        text: &[u8],
        to: &[usize],
        world: &mut dyn HostPlayWorld,
    ) {
        let chat = Chat::new(kind, speaker, text);
        let m = chat.msg();
        for &i in to {
            if i == 0 {
                let name = self.name_of(speaker, world);
                let lobby = self.slots[0].state == slot::JOINED;
                self.events.push(SessionEvent::Chat(PlayChat {
                    kind,
                    speaker,
                    name,
                    text: chat.text(),
                    lobby,
                }));
            } else {
                self.queue(i, &m);
            }
        }
    }

    fn has_player(s: &SlotInfo) -> bool {
        s.role != 0 && s.player.is_some()
    }

    /// `messages seq` §2.2 and §2.3: the line of slot k (its checks of `session` §8.2 made) in play.
    fn play_chat(&mut self, k: usize, speaker: u32, text: &[u8], world: &mut dyn HostPlayWorld) {
        let locked = self.options & flags::CHAT_LOCKED != 0;
        let storyteller = self.options & flags::STORYTELLER != 0;
        // 1. A possessed speaker says nothing.
        if k != 0 && speaker == world.host_controlled() {
            let name = self.name_of(speaker, world);
            self.play.events.push(HostEvent::Note {
                kind: NoteKind::TriedToSay,
                speaker: name,
                other: Vec::new(),
                text: text.to_vec(),
            });
            self.text_key(k, key::SAY_FAILED, WHITE);
            return;
        }
        let rest = text.get(1..).unwrap_or_default();
        match text.first() {
            Some(b'!') => {
                let to = self.everyone(locked);
                self.deliver(1, speaker, rest, &to, world);
            }
            Some(b':') => {
                let to = self.near(speaker, locked, storyteller, world);
                self.deliver(3, speaker, rest, &to, world);
            }
            Some(b'.') => self.whisper(0, speaker, rest, storyteller, world),
            Some(b';') if k == 0 => {
                let to = self.everyone(locked);
                self.deliver(5, speaker, rest, &to, world);
            }
            Some(b',') => {
                let team = world.team(speaker);
                let to: Vec<usize> = (0..8)
                    .filter(|&i| Self::has_player(&self.slots[i]))
                    .filter(|&i| {
                        let t = self.thing_of(i).unwrap_or(0);
                        world.team(t) == team
                    })
                    .collect();
                self.deliver(7, speaker, rest, &to, world);
                let host_team = self.thing_of(0).map(|t| world.team(t));
                if storyteller && host_team != Some(team) {
                    let name = self.name_of(speaker, world);
                    self.play.events.push(HostEvent::Note {
                        kind: NoteKind::TeamSayAlt,
                        speaker: name,
                        other: team.to_string().into_bytes(),
                        text: rest.to_vec(),
                    });
                }
            }
            Some(b'%') => {
                let n = dice_count(rest);
                let values: Vec<String> = (0..n).map(|_| self.play.d10().to_string()).collect();
                let to = self.near(speaker, locked, storyteller, world);
                self.deliver(6, speaker, values.join(", ").as_bytes(), &to, world);
            }
            Some(b'/') => self.whisper_by_name(k, speaker, rest, storyteller, world),
            _ => {
                let to = self.near(speaker, locked, storyteller, world);
                self.deliver(0, speaker, text, &to, world);
            }
        }
    }

    /// Kinds 1 and 5: every slot with a state and a player, except, when the chat is locked, the slots in state 2.
    fn everyone(&self, locked: bool) -> Vec<usize> {
        (0..8)
            .filter(|&i| {
                let s = &self.slots[i];
                s.occupied() && s.player.is_some() && !(locked && s.state == slot::JOINED)
            })
            .collect()
    }

    /// Kinds 0, 3, 6: a slot in state 2 while the chat is not locked; otherwise the same location within 5,000
    /// units; slot 0 also when the host is the storyteller.
    fn near(
        &self,
        speaker: u32,
        locked: bool,
        storyteller: bool,
        world: &mut dyn HostPlayWorld,
    ) -> Vec<usize> {
        let at = world.position(speaker);
        (0..8)
            .filter(|&i| Self::has_player(&self.slots[i]))
            .filter(|&i| {
                if self.slots[i].state == slot::JOINED && !locked {
                    return true;
                }
                if i == 0 && storyteller {
                    return true;
                }
                let them = self.thing_of(i).and_then(|t| world.position(t));
                match (at, them) {
                    (Some((la, pa)), Some((lb, pb))) => {
                        let d2: f32 = (0..3).map(|j| (pa[j] - pb[j]).powi(2)).sum();
                        la == lb && d2 <= NEAR * NEAR
                    }
                    _ => false,
                }
            })
            .collect()
    }

    /// Kind 2 to one slot (when its state is not 0 and it has a player), with the storyteller's copy.
    fn whisper(
        &mut self,
        target: usize,
        speaker: u32,
        text: &[u8],
        storyteller: bool,
        world: &mut dyn HostPlayWorld,
    ) {
        if target > 7 || !self.slots[target].occupied() || self.slots[target].player.is_none() {
            return;
        }
        let target_name = self.slots[target].name.clone();
        self.deliver(2, speaker, text, &[target], world);
        if storyteller && target != 0 {
            let name = self.name_of(speaker, world);
            self.play.events.push(HostEvent::Note {
                kind: NoteKind::WhisperAlt,
                speaker: name,
                other: target_name,
                text: text.to_vec(),
            });
        }
    }

    /// `/name text`: the first slot whose whole name begins the text, else every slot by its shortened names,
    /// then the not-found line to the sender.
    fn whisper_by_name(
        &mut self,
        k: usize,
        speaker: u32,
        rest: &[u8],
        storyteller: bool,
        world: &mut dyn HostPlayWorld,
    ) {
        for i in 0..8 {
            let name = self.slots[i].name.clone();
            if !self.slots[i].occupied() || name.is_empty() || !starts_with_ci(rest, &name) {
                continue;
            }
            let t = after_name(rest, name.len());
            if !t.is_empty() {
                self.whisper(i, speaker, &t, storyteller, world);
            }
            return;
        }
        for i in 0..8 {
            let name = self.slots[i].name.clone();
            if !self.slots[i].occupied() || name.len() < 2 {
                continue;
            }
            if let Some(short) = shortenings(&name)
                .into_iter()
                .find(|s| starts_with_ci(rest, s))
            {
                let t = after_name(rest, short.len());
                if t.is_empty() {
                    return;
                }
                self.whisper(i, speaker, &t, storyteller, world);
            }
        }
        self.text_key(k, key::WHISPER_NOT_FOUND, WHISPER_NOT_FOUND_COLOUR);
    }

    /// The storyteller's pause button: `0x48` {1, 1} / {1, 0} to every client in the world; the host's status
    /// bar shows `UI_STSBPAUSE` / `UI_STSBUNPAUSE`. While paused, action requests are refused (`messages thing`
    /// §6.1).
    pub fn pause(&mut self, on: bool) {
        if !self.in_game() || self.play.paused == on {
            return;
        }
        self.play.paused = on;
        self.route(&To::World, &WaitPane { mode: 1, open: on }.msg(), true);
        self.play.events.push(HostEvent::Status(if on {
            key::PAUSE
        } else {
            key::UNPAUSE
        }));
    }

    /// The game lock: option bit `0x8`; no message.
    pub fn set_game_lock(&mut self, on: bool) {
        self.set_flag(flags::CLOSED, on, key::LOCKED, key::UNLOCKED);
    }

    /// The comms lock: option bit `0x80`; no message.
    pub fn set_comms_lock(&mut self, on: bool) {
        self.set_flag(
            flags::CHAT_LOCKED,
            on,
            key::COMMS_LOCKED,
            key::COMMS_UNLOCKED,
        );
    }

    /// The automatic storyteller box: option bit `0x800`; no message.
    pub fn set_auto_storyteller(&mut self, on: bool) {
        if on {
            self.options |= flags::AUTO_STORYTELLER;
        } else {
            self.options &= !flags::AUTO_STORYTELLER;
        }
    }

    fn set_flag(&mut self, bit: u32, on: bool, on_key: &'static str, off_key: &'static str) {
        if on {
            self.options |= bit;
        } else {
            self.options &= !bit;
        }
        self.play
            .events
            .push(HostEvent::Status(if on { on_key } else { off_key }));
    }

    /// The storyteller's kick: the slot is freed as for "player gone" (the scripts' `disconnected` and the
    /// player's removal are the world's [`HostWorld::remove_player`]) and its DirectPlay player destroyed, but no
    /// `0x0a` and no `UI_NET_HASDISCONNECTED` line.
    pub fn kick(&mut self, k: usize, world: &mut dyn HostPlayWorld) {
        if !(1..8).contains(&k) || !self.slots[k].occupied() || !self.in_game() {
            return;
        }
        let dp = self.slots[k].dp_player;
        if let Some(t) = self.thing_of(k) {
            world.remove_player(k as u8, t);
        }
        self.play.pending[k] = None;
        self.slots[k] = SlotInfo::default();
        self.out.clear(k);
        let now = self.now();
        let _ = self.ep.destroy_remote_player(now, dp);
        self.driver.poll(&mut self.ep);
        self.sync_slots();
        self.drain(world);
        self.play.events.push(HostEvent::Kicked { slot: k as u8 });
        self.events.push(SessionEvent::RosterChanged);
    }

    /// The host closes a started game: its own player's `disconnected` too, then
    /// the close of [`HostSession::close`].
    pub fn close_play(&mut self, world: &mut dyn HostPlayWorld) {
        if !self.in_game() {
            return;
        }
        if let Some(t) = self.thing_of(0) {
            world.remove_player(0, t);
        }
        let base: &mut dyn HostWorld = &mut *world;
        self.close(base);
        self.sync_slots();
        self.play.resident.clear();
        self.play.started = false;
    }
}
