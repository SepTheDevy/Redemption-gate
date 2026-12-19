//! A forming game in both roles, on a `vtm-dplay` endpoint configured with the
//! game's profile: the host ([`HostSession`]: the DirectPlay session, the join checks and replies, the acceptance burst,
//! rosters and slot names, forming-game chat, a player gone, the close, the start) and the client
//! ([`ClientSession`]: enumeration and DirectPlay join, the join request, the reply, rosters, chat, leaving, losing the
//! host, the start request). Messages travel as runs in payloads with the batching of `packet` (§3: flushed at
//! the start of each update, before reading).
//!
//! What happens after the start (entering a location, play) is part 2 and not here: the host's start gives
//! [`SessionEvent::Started`], a client's `0x40` gives the host [`SessionEvent::EnterRequested`].

use std::net::{Ipv4Addr, SocketAddrV4};

use vtm_dplay::engine::{Endpoint, Event, JoinError, SessionInfo, Target};
use vtm_dplay::profile::{
    self, DPERR_INVALIDPASSWORD, DPERR_NONEWPLAYERS, ENUM_FLAGS, ENUM_PORT, SERVER_PLAYER,
    SESSION_PORT,
};

use crate::dp::DpDriver;
use crate::lobby::flags;
use crate::msg::{
    self, CarriedItem, Chat, ChatLine, DisciplineEntry, Disciplines, JoinReply, JoinRequest,
    PlayerItem, PlayerRecord, QuestList, Roster, RosterSlot, SlotGone, SlotName, code, ty,
};
use crate::packet::{self, Msg, Outbox, Side};
use crate::text;

mod leave;
mod play;
pub use leave::{LEAVE_WAIT_MS, Leave, QUEUE_CHECK_MS, RESET_AFTER_MS};
pub use play::{ClientWorld, EMOTES, LogLine, MOTION_TALK, NoWorld, PlayChat};

/// Slot roles and states.
pub mod slot {
    pub const ROLE_EMPTY: u8 = 0;
    pub const ROLE_CLIENT: u8 = 1;
    pub const ROLE_HOST: u8 = 2;
    pub const FREE: u8 = 0;
    pub const JOINED: u8 = 2;
    pub const TRAVELLING: u8 = 3;
    pub const IN_WORLD: u8 = 4;
    pub const ENTERING: u8 = 5;
}

/// Game phases.
pub mod phase {
    pub const NONE: u8 = 0;
    pub const FORMING: u8 = 1;
    pub const STARTED: u8 = 2;
}

/// String-table keys of the lines and boxes.
pub mod key {
    pub const HAS_JOINED: &str = "UI_NET_HASJOINED";
    pub const DUPLICATE_NAME: &str = "UI_NET_DUPLICATENAME";
    pub const HAS_DISCONNECTED: &str = "UI_NET_HASDISCONNECTED";
    pub const HAS_LEFT: &str = "UI_NET_HASLEFT";
    pub const DISCONNECTED: &str = "UI_NET_DISCONNECTED";
    pub const YOU_JOINED: &str = "UI_NET_YOUJOINEDGAME";
    pub const YOU_LEFT: &str = "UI_NET_YOULEFTGAME";
    pub const JOIN_FULL: &str = "UI_NET_JOINFULL";
    pub const JOIN_BANNED: &str = "UI_NET_JOINBANNED";
    pub const JOIN_REJECTED: &str = "UI_NET_JOINREJECTED";
    pub const JOIN_CLOSED: &str = "UI_NET_JOINCLOSED";
    pub const JOIN_DUPLICATE: &str = "UI_NET_JOINDUPLICATE";
    pub const BAD_DATA: &str = "UI_NET_BADDATA";
    pub const BAD_TEMPLATE: &str = "UI_NET_BADTEMPLATE";
    pub const JOIN_FAILED: &str = "UI_NET_JOINFAILED";
    pub const SOMEONE: &str = "MP_SOMEONE";
    pub const CONNECTION_ERROR: &str = "UI_NET_CONNECTIONERROR";
    pub const JOIN_GAME_ERROR: &str = "UI_NET_JOINGAMEERROR";
    pub const BAD_ADDR: &str = "UI_NET_BADADDR";
    pub const NO_NEW_PLAYERS: &str = "UI_NET_NONEWPLAYERS";
    pub const WRONG_PASSWORD: &str = "UI_NET_WRONGGAMEPASSWORD";
    pub const BAD_PROTOCOL: &str = "UI_NET_BADPROTOCOL";
    pub const BAD_CHRON: &str = "UI_NET_BADCHRON";
}

/// The line of a join reply code on the joiner.
pub fn reply_line_key(c: u8) -> &'static str {
    match c {
        code::FULL => key::JOIN_FULL,
        code::BANNED => key::JOIN_BANNED,
        code::REJECTED => key::JOIN_REJECTED,
        code::CLOSED => key::JOIN_CLOSED,
        code::DUPLICATE => key::JOIN_DUPLICATE,
        code::BAD_DATA => key::BAD_DATA,
        code::BAD_TEMPLATE => key::BAD_TEMPLATE,
        _ => key::JOIN_FAILED,
    }
}

/// A line for the lobby screen's boxes. The screen resolves the key's text; a name is put before it with a space
/// (`Alpha rejected - duplicate name`), an argument after it with a space unless the text holds `%s`, which the
/// argument then replaces (`You have joined the game Alpha's game`); Q2663.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Text {
        key: &'static str,
        name: Option<Vec<u8>>,
        arg: Option<Vec<u8>>,
    },
    /// A forming-game chat line `<speaker>: <text>`; `speaker` `None` = the text of
    /// `MP_SOMEONE`.
    Chat {
        speaker: Option<Vec<u8>>,
        text: Vec<u8>,
    },
}

impl Line {
    fn key(key: &'static str) -> Line {
        Line::Text {
            key,
            name: None,
            arg: None,
        }
    }

    fn named(name: &[u8], key: &'static str) -> Line {
        Line::Text {
            key,
            name: Some(name.to_vec()),
            arg: None,
        }
    }

    /// The line's bytes, with `text` resolving a key.
    pub fn render(&self, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Vec<u8> {
        match self {
            Line::Text { key, name, arg } => {
                let mut t = text(key);
                if let Some(a) = arg {
                    match t.windows(2).position(|w| w == b"%s") {
                        Some(i) => {
                            t.splice(i..i + 2, a.iter().copied());
                        }
                        None => {
                            t.push(b' ');
                            t.extend_from_slice(a);
                        }
                    }
                }
                match name {
                    Some(n) => {
                        let mut v = n.clone();
                        v.push(b' ');
                        v.extend(t);
                        v
                    }
                    None => t,
                }
            }
            Line::Chat { speaker, text: t } => {
                let mut v = match speaker {
                    Some(s) => s.clone(),
                    None => text(key::SOMEONE),
                };
                v.extend_from_slice(b": ");
                v.extend_from_slice(t);
                v
            }
        }
    }
}

/// Why a DirectPlay join failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinFailure {
    /// No session found at the address.
    NoSession,
    /// The session takes no new players (DirectPlay's own limit).
    NoNewPlayers,
    WrongPassword,
    /// The session was joined but the player could not be created (the session is closed again).
    PlayerNotCreated,
    Other,
}

impl JoinFailure {
    /// The box (title key, text key) the joiner shows.
    pub fn box_keys(self) -> (&'static str, &'static str) {
        match self {
            JoinFailure::NoNewPlayers | JoinFailure::PlayerNotCreated => {
                (key::CONNECTION_ERROR, key::NO_NEW_PLAYERS)
            }
            JoinFailure::WrongPassword => (key::JOIN_GAME_ERROR, key::WRONG_PASSWORD),
            JoinFailure::NoSession | JoinFailure::Other => (key::CONNECTION_ERROR, key::BAD_ADDR),
        }
    }

    fn of(e: &JoinError) -> JoinFailure {
        match e {
            JoinError::Refused(DPERR_INVALIDPASSWORD) => JoinFailure::WrongPassword,
            JoinError::Refused(DPERR_NONEWPLAYERS) => JoinFailure::NoNewPlayers,
            _ => JoinFailure::Other,
        }
    }
}

/// What an update tells the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// A line for the lobby screen's boxes.
    Line(Line),
    /// The roster, a slot's name or a slot's player changed: redraw the roster box.
    RosterChanged,
    /// Client: the host accepted the join (code 0): its slot and its player's thing id. The joiner's own player's
    /// effects that are not persistent end (the game's part, `session` §6).
    Joined { slot: u8, thing: u32 },
    /// Client: the DirectPlay join failed; show [`JoinFailure::box_keys`]. The joiner stays in the lobby.
    JoinFailed(JoinFailure),
    /// Client: the host refused the join with this code (its line came before); the chronicle loaded for the join is
    /// unloaded and the joiner is back in the lobby without `UI_NET_YOULEFTGAME`, its game list kept.
    Refused { code: u8 },
    /// The game is over for this side (left, closed, lost): back to the lobby's room mode with the steps of
    /// `lan lobby` §7.3 (`UI_NET_YOULEFTGAME`, game list emptied, datagrams drained, advert stopped).
    Left,
    /// Host: the game was started; the chronicle's start location follows (part 2).
    Started,
    /// Host: a client in state 2 asked to enter (`0x40`); its slot is now in state 5 and part 2 takes over.
    EnterRequested { slot: u8 },
    /// Host: a message of play from a slot's client (`0x3d`, `0x1e`, `0x49`, `0x27`, `0x36`, `0x13` … `0x18`, `0x1a`,
    /// `0x12`, a chat line of play `0x07`; slot 0 for the host's own chat line of play), for the game's host side.
    FromSlot { slot: u8, msg: Msg },
    /// A message of the client's handled types that this part does not act on (effects, items of other players and
    /// play), for the game.
    Message(Msg),
    /// Client, play: the host sent the client's own player to a location; the world has been
    /// loaded for it (the game's [`ClientWorld::enter_location`]) and the report `0x3d` is queued.
    Entered { location: u32, entry: i32 },
    /// Client, play: the host placed the client's own player: its slot is in the
    /// world, the lobby screen closes and the location's scene begins (no entrance of its own).
    InWorld,
    /// Client, play: open (`true`) or close the waiting pane of `mode` (0 the network load screen, any other
    /// mode the pause menu).
    WaitPane { mode: u8, open: bool },
    /// Client, play: a chat delivery of play.
    Chat(PlayChat),
    /// Client, play: a line for the status bar's message log.
    Log(LogLine),
    /// Client, play: the host opens the reading screen for the client's player.
    Reading(crate::play_msg::Reading),
    /// Client, play: the host runs an advancement for the client's player: the screen
    /// opens with this much experience to spend.
    Advancement { experience: u32 },
    /// Client: a console command typed into the chat line (`*` dropped; `messages seq` §2.1), other than the
    /// network `ping` that the session runs itself.
    Console(Vec<u8>),
}

/// One item a player carries (for the records of `messages rpg` §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub template: Vec<u8>,
    /// The item's thing id (the host's).
    pub thing: u32,
    pub place: u32,
}

/// The player of a slot as the session knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub thing: u32,
    pub template: Vec<u8>,
    pub ori_team: u8,
    pub team: u8,
    pub actor_type: u8,
    pub items: Vec<Item>,
}

/// One of the eight slots.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotInfo {
    pub role: u8,
    pub state: u8,
    pub value: u32,
    pub name: Vec<u8>,
    /// The DirectPlay player id of the slot's player (slot 0: the host's server player).
    pub dp_player: u32,
    pub player: Option<Player>,
}

impl SlotInfo {
    pub fn occupied(&self) -> bool {
        self.state != slot::FREE
    }
}

/// The players-in-game lines of the roster box: for each occupied slot in slot order, its
/// number counted from 1 and its name.
pub fn roster_lines(slots: &[SlotInfo; 8], player_word: &[u8]) -> Vec<Vec<u8>> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.occupied())
        .map(|(i, s)| {
            let mut v = player_word.to_vec();
            v.extend_from_slice(format!(" {} : ", i + 1).as_bytes());
            v.extend_from_slice(&s.name);
            v
        })
        .collect()
}

/// The game side of a host: its templates and the players it builds.
pub trait HostWorld {
    /// `session` §4.1 check 5: the host has a character template of that name.
    fn has_template(&mut self, template: &[u8]) -> bool;
    /// §4.1 check 6 and §4.3 steps 2–7: builds slot `slot`'s player from the request (team and original team
    /// `team`); `None` when the template does not make a player character (refusal 8).
    fn build_player(&mut self, slot: u8, request: &JoinRequest, team: u8) -> Option<BuiltPlayer>;
    /// §9.2 steps 3–4, §9.5: the slot's player leaves and is deleted.
    fn remove_player(&mut self, _slot: u8, _thing: u32) {}
    /// The host's quest log for `0x46`.
    fn quests(&mut self) -> QuestList {
        QuestList::default()
    }
    /// The held-things message `0x0e` of a slot's player, sent at a join to the slots in
    /// the world; `None` sends nothing.
    fn held_things(&mut self, _slot: u8, _thing: u32) -> Option<Msg> {
        None
    }
    /// `0x38` from a slot's player: the entries up to `end`, levels limited.
    fn disciplines(&mut self, _slot: u8, _thing: u32, _entries: &[DisciplineEntry]) {}
    /// `0x34` from a slot's player: the host makes the item into the holder's inventory;
    /// `Some((host id, place))` when it did, which the host then announces with `0x35` to every client.
    fn carried_item(&mut self, _slot: u8, _item: &CarriedItem) -> Option<(u32, u32)> {
        None
    }
}

/// A player the host built for a joiner.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltPlayer {
    pub thing: u32,
    pub actor_type: u8,
    /// The messages building the player caused (O: the effect end `0x1a` and start `0x19` of `ef_decreasefrenzy`),
    /// queued to the joiner before the reply.
    pub before_reply: Vec<Msg>,
    pub items: Vec<Item>,
}

/// The host's own player (slot 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPlayer {
    pub name: Vec<u8>,
    pub template: Vec<u8>,
    pub thing: u32,
    pub actor_type: u8,
    pub items: Vec<Item>,
}

/// Why hosting failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// DirectPlay refused to create the session.
    Session,
}

fn record(i: usize, s: &SlotInfo, location: u32) -> Option<PlayerRecord> {
    let p = s.player.as_ref()?;
    Some(PlayerRecord {
        slot: i as u8,
        state: s.state,
        template: p.template.clone(),
        name: s.name.clone(),
        thing: p.thing,
        location,
        ori_team: p.ori_team,
        team: p.team,
        actor_type: p.actor_type,
    })
}

fn speaker_name(slots: &[SlotInfo; 8], thing: u32) -> Option<Vec<u8>> {
    if thing == 0 {
        return None;
    }
    slots
        .iter()
        .find(|s| s.player.as_ref().is_some_and(|p| p.thing == thing))
        .map(|s| s.name.clone())
}

/// The host of a forming game.
pub struct HostSession {
    ep: Endpoint,
    driver: Box<dyn DpDriver>,
    out: Outbox,
    slots: [SlotInfo; 8],
    phase: u8,
    options: u32,
    game: Vec<u8>,
    chronicle: Vec<u8>,
    events: Vec<SessionEvent>,
    leaving: Option<Leave>,
    done: bool,
    log: Option<Vec<(u32, Vec<u8>)>>,
    play: host::HostPlay,
}

impl HostSession {
    /// Hosts a game: the DirectPlay session of the profile with the game
    /// name and the password (both cut to 31 bytes), the game phase forming, slot 0 the host's (role 2, state 2).
    pub fn create(
        driver: Box<dyn DpDriver>,
        seed: u64,
        game: &[u8],
        password: Option<&[u8]>,
        chronicle: &[u8],
        options: u32,
        me: HostPlayer,
    ) -> Result<HostSession, HostError> {
        let mut ep = Endpoint::new(profile::config(seed), driver.ports());
        let game = text::cut(game);
        let password = password.map(text::cut).filter(|p| !p.is_empty());
        let name = text::cp1252_to_string(&game);
        let pw = password.as_deref().map(text::cp1252_to_string);
        ep.host(driver.now(), profile::session_params(&name, pw.as_deref()))
            .map_err(|_| HostError::Session)?;
        let mut slots: [SlotInfo; 8] = Default::default();
        slots[0] = SlotInfo {
            role: slot::ROLE_HOST,
            state: slot::JOINED,
            value: 0,
            name: text::cut(&me.name),
            dp_player: SERVER_PLAYER.id,
            player: Some(Player {
                thing: me.thing,
                template: me.template,
                ori_team: 0,
                team: 0,
                actor_type: me.actor_type,
                items: me.items,
            }),
        };
        let mut options = options;
        if password.is_some() {
            options |= flags::PASSWORD;
        }
        Ok(HostSession {
            ep,
            driver,
            out: Outbox::new(),
            slots,
            phase: phase::FORMING,
            options,
            game,
            chronicle: text::cut(chronicle),
            events: Vec::new(),
            leaving: None,
            done: false,
            log: None,
            play: host::HostPlay::new(seed),
        })
    }

    /// The session's instance identifier (the advert's last field, `lan lobby` §3.2).
    pub fn instance_id(&self) -> [u8; 16] {
        self.ep.session().map_or([0; 16], |d| d.instance.0)
    }

    pub fn game(&self) -> &[u8] {
        &self.game
    }

    pub fn chronicle(&self) -> &[u8] {
        &self.chronicle
    }

    /// The host's options word as it is now.
    pub fn options(&self) -> u32 {
        self.options
    }

    /// Changes the options word (the storyteller's locks `0x8`, `0x80` during play).
    pub fn set_options(&mut self, options: u32) {
        self.options = options;
    }

    pub fn phase(&self) -> u8 {
        self.phase
    }

    pub fn slots(&self) -> &[SlotInfo; 8] {
        &self.slots
    }

    /// The occupied slots, the host included (the advert's players count).
    pub fn players(&self) -> u8 {
        self.slots.iter().filter(|s| s.occupied()).count() as u8
    }

    /// Whether the session is closed and its endpoint gone (the caller drops it).
    pub fn is_closed(&self) -> bool {
        self.done
    }

    /// Whether the game is still on for the screen (not closing).
    pub fn in_game(&self) -> bool {
        self.leaving.is_none() && !self.done
    }

    /// Where the host's leave stands (`None` before the close).
    pub fn leave_state(&self) -> Option<Leave> {
        self.leaving
    }

    /// The program ends while the session closes: its remaining leave steps at once ([`Leave::finish`]).
    pub fn finish(&mut self) {
        if let Some(mut l) = self.leaving.take() {
            let now = self.now();
            l.finish(now, &mut self.ep, &mut *self.driver);
            self.leaving = Some(l);
            self.done = true;
        }
    }

    /// The endpoint (for tests and diagnostics).
    pub fn endpoint(&self) -> &Endpoint {
        &self.ep
    }

    fn now(&self) -> u64 {
        self.driver.now()
    }

    /// Keeps every payload sent from now on (for tests): see [`HostSession::take_payloads`].
    pub fn log_payloads(&mut self) {
        self.log.get_or_insert_with(Vec::new);
    }

    /// The payloads sent since the last call, with their DirectPlay destination player.
    pub fn take_payloads(&mut self) -> Vec<(u32, Vec<u8>)> {
        self.log.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn send_payload(&mut self, to: u32, p: packet::Payload) {
        if let Some(l) = self.log.as_mut() {
            l.push((to, p.bytes.clone()));
            self.play.marks.push(p.guaranteed);
        }
        let now = self.now();
        let _ = self.ep.send(
            now,
            SERVER_PLAYER.id,
            Target::Player(to),
            &p.bytes,
            p.guaranteed,
        );
    }

    /// Queues a message to client slot `k`, guaranteed.
    fn queue(&mut self, k: usize, m: &Msg) {
        if k == 0 || k > 7 || !self.slots[k].occupied() {
            return;
        }
        if let Some(p) = self.out.queue(k, m, true) {
            let to = self.slots[k].dp_player;
            self.send_payload(to, p);
        }
    }

    /// Queues a message to every client slot that is not free.
    fn queue_all(&mut self, m: &Msg) {
        for k in 1..8 {
            self.queue(k, m);
        }
    }

    fn flush(&mut self) {
        let slots = &self.slots;
        let ps = self.out.flush(|i| i >= 1 && slots[i].occupied());
        for (k, p) in ps {
            let to = self.slots[k].dp_player;
            self.send_payload(to, p);
        }
    }

    fn roster(&self) -> Roster {
        let mut r = Roster {
            phase: self.phase,
            ..Default::default()
        };
        for (d, s) in r.slots.iter_mut().zip(&self.slots) {
            *d = RosterSlot {
                role: s.role,
                state: s.state,
                value: s.value,
            };
        }
        r
    }

    /// The roster and then one slot name per occupied slot, to every client.
    fn send_roster_and_names(&mut self) {
        let r = self.roster().msg();
        self.queue_all(&r);
        for i in 0..8 {
            if self.slots[i].occupied() {
                let m = SlotName {
                    slot: i as u8,
                    name: self.slots[i].name.clone(),
                }
                .msg();
                self.queue_all(&m);
            }
        }
    }

    /// One net update: the batched payloads are sent, then everything waiting is read and
    /// handled. Returns the events for the screen.
    pub fn update(&mut self, world: &mut dyn HostWorld) -> Vec<SessionEvent> {
        if self.done {
            return std::mem::take(&mut self.events);
        }
        if let Some(mut l) = self.leaving {
            self.driver.poll(&mut self.ep);
            while self.ep.poll_event().is_some() {}
            let now = self.now();
            self.done = l.step(now, &mut self.ep, &mut *self.driver);
            self.leaving = Some(l);
            return std::mem::take(&mut self.events);
        }
        self.flush();
        self.driver.poll(&mut self.ep);
        let mut sent_at_once = false;
        while let Some(e) = self.ep.poll_event() {
            match e {
                Event::Received {
                    from: Some(p),
                    data,
                    ..
                } => sent_at_once |= self.payload(p, &data, world),
                Event::PlayerDestroyed { id, .. } => self.player_gone(id, world),
                Event::SessionLost => {
                    self.close(world);
                    break;
                }
                _ => {}
            }
        }
        if sent_at_once {
            // A refusal goes at once.
            self.driver.poll(&mut self.ep);
        }
        std::mem::take(&mut self.events)
    }

    /// Handles one payload as if DirectPlay had delivered it from player `from` (replay and fuzz tests); the
    /// events go to the next [`HostSession::update`].
    pub fn receive_payload(&mut self, from: u32, data: &[u8], world: &mut dyn HostWorld) {
        if self.in_game() {
            self.payload(from, data, world);
        }
    }

    /// Handles one payload from DirectPlay player `from`; true when a reply was sent at once.
    fn payload(&mut self, from: u32, data: &[u8], world: &mut dyn HostWorld) -> bool {
        let k = (1..8).find(|&k| self.slots[k].occupied() && self.slots[k].dp_player == from);
        let mut at_once = false;
        for m in packet::cut(data, Side::Host) {
            let Some(k) = k else {
                // A player in no slot: only the join request and the ping, echoed at once
                // and alone to any sender.
                if m.ty == ty::JOIN_REQUEST {
                    at_once |= self.join_request(from, &m.body, world);
                } else if m.ty == crate::play_msg::ty::PING
                    && let Some(p) = packet::alone(&m, false)
                {
                    self.send_payload(from, p);
                    at_once = true;
                }
                continue;
            };
            match m.ty {
                ty::JOIN_REQUEST => at_once |= self.join_request(from, &m.body, world),
                ty::CHAT_LINE => {
                    if let Some(l) = ChatLine::decode(&m.body) {
                        self.chat_line(k, &l);
                    }
                }
                ty::DISCIPLINES => {
                    if let (Some(d), Some(p)) =
                        (Disciplines::decode(&m.body), self.slots[k].player.as_ref())
                    {
                        let thing = p.thing;
                        world.disciplines(k as u8, thing, &d.applied());
                    }
                }
                ty::CARRIED_ITEM => self.carried_item(k, &m.body, world),
                ty::START if self.slots[k].state == slot::JOINED => {
                    self.slots[k].state = slot::ENTERING;
                    self.events
                        .push(SessionEvent::EnterRequested { slot: k as u8 });
                }
                // §28: the host echoes `0x52` to its sender, plain (any sender; a client slot's queue here).
                crate::play_msg::ty::PING => {
                    if let Some(p) = self.out.queue(k, &m, false) {
                        let to = self.slots[k].dp_player;
                        self.send_payload(to, p);
                    }
                }
                // `0x0a` from a client: an engine host MAY ignore it. The types of play go to the game.
                ty::SLOT_GONE | ty::START => {}
                _ => self.events.push(SessionEvent::FromSlot {
                    slot: k as u8,
                    msg: m,
                }),
            }
        }
        at_once
    }

    fn refuse(&mut self, to: u32, c: u8) {
        if let Some(p) = packet::alone(&JoinReply::Refused(c).msg(), true) {
            self.send_payload(to, p);
        }
    }

    /// A join request: the checks in order, a refusal at once, or the acceptance and the burst of §5. True when a
    /// refusal was sent.
    fn join_request(&mut self, from: u32, body: &[u8], world: &mut dyn HostWorld) -> bool {
        let Some(req) = JoinRequest::decode(body) else {
            self.refuse(from, code::BAD_DATA);
            return true;
        };
        if self.options & flags::CLOSED != 0 {
            self.refuse(from, code::CLOSED);
            return true;
        }
        if req.chronicle != self.chronicle {
            self.refuse(from, code::BAD_DATA);
            return true;
        }
        if self
            .slots
            .iter()
            .any(|s| s.occupied() && s.name == req.name)
        {
            self.refuse(from, code::DUPLICATE);
            self.events.push(SessionEvent::Line(Line::named(
                &req.name,
                key::DUPLICATE_NAME,
            )));
            return true;
        }
        let Some(k) = (1..8).find(|&k| !self.slots[k].occupied()) else {
            self.refuse(from, code::FULL);
            return true;
        };
        if !world.has_template(&req.template) {
            self.refuse(from, code::BAD_TEMPLATE);
            return true;
        }
        let team = if self.options & flags::COOP != 0 {
            0
        } else {
            k as u8
        };
        let Some(built) = world.build_player(k as u8, &req, team) else {
            self.refuse(from, code::BAD_DATA);
            return true;
        };
        self.out.clear(k);
        self.slots[k] = SlotInfo {
            role: slot::ROLE_CLIENT,
            state: slot::JOINED,
            value: 0,
            name: req.name.clone(),
            dp_player: from,
            player: Some(Player {
                thing: built.thing,
                template: req.template.clone(),
                ori_team: team,
                team,
                actor_type: built.actor_type,
                items: built.items.clone(),
            }),
        };
        for m in &built.before_reply {
            self.queue(k, m);
        }
        self.queue(
            k,
            &JoinReply::Accepted {
                slot: k as u8,
                thing: built.thing,
            }
            .msg(),
        );
        self.events
            .push(SessionEvent::Line(Line::named(&req.name, key::HAS_JOINED)));
        // §5 item 1: every other slot's player record and its items, to the joiner.
        for i in 0..8 {
            if i == k || !self.slots[i].occupied() {
                continue;
            }
            let Some(r) = record(i, &self.slots[i], self.play.location_of(i)) else {
                continue;
            };
            self.queue(k, &r.msg());
            let items = self.slots[i]
                .player
                .as_ref()
                .map(|p| p.items.clone())
                .unwrap_or_default();
            for it in items {
                let m = PlayerItem {
                    holder: r.thing,
                    template: it.template,
                    item: it.thing,
                    client_item: 0,
                    place: it.place,
                }
                .msg();
                self.queue(k, &m);
            }
            // That player's held things go only to the slots in the world (a joiner of a forming game gets none).
            if let Some(m) = world.held_things(i as u8, r.thing) {
                for w in 1..8 {
                    if self.slots[w].state == slot::IN_WORLD {
                        self.queue(w, &m);
                    }
                }
            }
        }
        // Item 2: the quest list.
        let q = world.quests().msg();
        self.queue(k, &q);
        // Item 3: the joiner's record to every client.
        if let Some(r) = record(k, &self.slots[k], 0) {
            self.queue_all(&r.msg());
        }
        // Item 4: the roster and the slot names.
        self.send_roster_and_names();
        self.events.push(SessionEvent::RosterChanged);
        false
    }

    fn carried_item(&mut self, k: usize, body: &[u8], world: &mut dyn HostWorld) {
        let Some(item) = CarriedItem::decode(body) else {
            return;
        };
        let Some(own) = self.slots[k].player.as_ref().map(|p| p.thing) else {
            return;
        };
        // An engine host accepts only the sender's own player.
        if item.holder != own {
            return;
        }
        if let Some((id, place)) = world.carried_item(k as u8, &item) {
            if let Some(p) = self.slots[k].player.as_mut() {
                p.items.push(Item {
                    template: item.template.clone(),
                    thing: id,
                    place,
                });
            }
            let m = PlayerItem {
                holder: own,
                template: item.template,
                item: id,
                client_item: item.item,
                place,
            }
            .msg();
            self.queue_all(&m);
        }
    }

    /// The host's handling of a chat line from slot `k` and its delivery.
    fn chat_line(&mut self, k: usize, l: &ChatLine) {
        let Some(own) = self.slots[k].player.as_ref().map(|p| p.thing) else {
            return;
        };
        if l.thing != 0 {
            let known = if k == 0 {
                speaker_name(&self.slots, l.thing).is_some()
            } else {
                l.thing == own
            };
            if !known {
                return;
            }
        }
        if self.slots[k].state == slot::IN_WORLD && l.thing != 0 {
            // The kinds 0 … 7 of play: the game's host side.
            self.events.push(SessionEvent::FromSlot {
                slot: k as u8,
                msg: l.msg(),
            });
            return;
        }
        let chat = Chat::new(msg::KIND_FORMING, own, &l.text());
        let m = chat.msg();
        let locked = self.options & flags::CHAT_LOCKED != 0;
        if !locked || self.options & flags::STORYTELLER != 0 {
            self.receive_chat(&chat);
        }
        for i in 1..8 {
            let s = &self.slots[i];
            if s.occupied() && (!locked || s.state != slot::IN_WORLD) {
                self.queue(i, &m);
            }
        }
    }

    /// The host's own receipt of a delivery to slot 0.
    fn receive_chat(&mut self, c: &Chat) {
        if c.kind == msg::KIND_FORMING && self.slots[0].state == slot::JOINED {
            self.events.push(SessionEvent::Line(Line::Chat {
                speaker: speaker_name(&self.slots, c.speaker),
                text: c.text(),
            }));
        }
    }

    /// The host's own game line: an empty line and a console line (`*`) are not sent;
    /// otherwise it is handled at once as a line of slot 0.
    pub fn chat(&mut self, line: &[u8]) {
        if line.is_empty() || line[0] == b'*' || !self.in_game() {
            return;
        }
        self.chat_line(0, &ChatLine::new(0, line));
    }

    /// DirectPlay's "player gone".
    fn player_gone(&mut self, id: u32, world: &mut dyn HostWorld) {
        let Some(k) = (1..8).find(|&k| self.slots[k].occupied() && self.slots[k].dp_player == id)
        else {
            return;
        };
        let gone = SlotGone { slot: k as u32 }.msg();
        for i in 1..8 {
            if i != k && self.slots[i].state == slot::IN_WORLD {
                self.queue(i, &gone);
            }
        }
        // Step 2 (rev 9: the status bar's text box only, no other box): the line exists only while the host plays;
        // a host in a forming game shows no line for the leave (O `forming3`, both runs).
        if self.slots[0].state == slot::IN_WORLD {
            self.events.push(SessionEvent::Log(LogLine::Named {
                name: self.slots[k].name.clone(),
                key: key::HAS_DISCONNECTED,
            }));
        }
        if let Some(p) = &self.slots[k].player {
            world.remove_player(k as u8, p.thing);
        }
        self.slots[k] = SlotInfo::default();
        self.out.clear(k);
        self.events.push(SessionEvent::RosterChanged);
    }

    /// Queues a message to client slot `k` (1 … 7, not free), guaranteed or plain; the host's
    /// side of play (part 2) sends with it.
    pub fn send_to(&mut self, k: usize, m: &Msg, guaranteed: bool) {
        if k == 0 || k > 7 || !self.slots[k].occupied() {
            return;
        }
        if let Some(p) = self.out.queue(k, m, guaranteed) {
            let to = self.slots[k].dp_player;
            self.send_payload(to, p);
        }
    }

    /// Sets a slot's state (part 2: 3 travelling, 4 in the world, 5 entering).
    pub fn set_slot_state(&mut self, k: usize, state: u8) {
        if k <= 7 && self.slots[k].occupied() {
            self.slots[k].state = state;
        }
    }

    /// The host's own chat line of play (slot 0, handled at once, `packet` §3.4): given to the game's host side
    /// as [`SessionEvent::FromSlot`] for slot 0 once the host plays.
    pub fn chat_play(&mut self, line: &[u8]) {
        if line.is_empty() || line[0] == b'*' || !self.in_game() {
            return;
        }
        let thing = self.slots[0].player.as_ref().map_or(0, |p| p.thing);
        self.chat_line(0, &ChatLine::new(thing, line));
    }

    /// The host presses Start: its slot goes to state 4, the phase to 2, the roster and the names go to every
    /// client. The chronicle's start location follows (part 2).
    pub fn start(&mut self) {
        if !self.in_game() || self.phase == phase::STARTED {
            return;
        }
        self.slots[0].state = slot::IN_WORLD;
        self.phase = phase::STARTED;
        self.send_roster_and_names();
        self.events.push(SessionEvent::Started);
        self.events.push(SessionEvent::RosterChanged);
    }

    /// The host closes the game: phase 0 and a last roster queued (it never reaches the wire, as in the
    /// original), every slot freed, then the steps of [`Leave`] over the next updates (the DirectPlay session closed
    /// 1000 ms after the send queue is found empty, the connections reset [`RESET_AFTER_MS`] later). Gives
    /// [`SessionEvent::Left`].
    pub fn close(&mut self, world: &mut dyn HostWorld) {
        if !self.in_game() {
            return;
        }
        self.phase = phase::NONE;
        let r = self.roster().msg();
        self.queue_all(&r);
        for k in 1..8 {
            if let Some(p) = &self.slots[k].player {
                world.remove_player(k as u8, p.thing);
            }
            self.slots[k] = SlotInfo::default();
            self.out.clear(k);
        }
        self.slots[0] = SlotInfo::default();
        let now = self.now();
        let mut l = Leave::start(now);
        l.step(now, &mut self.ep, &mut *self.driver);
        self.leaving = Some(l);
        self.events.push(SessionEvent::Left);
    }
}

/// Where the joiner finds the host: its enumeration socket (UDP) and its stream socket (TCP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinTarget {
    pub enum_udp: SocketAddrV4,
    pub stream: SocketAddrV4,
}

impl JoinTarget {
    /// The profile's ports at the advert's source address.
    pub fn profile(host: Ipv4Addr) -> Self {
        JoinTarget {
            enum_udp: SocketAddrV4::new(host, ENUM_PORT),
            stream: SocketAddrV4::new(host, SESSION_PORT),
        }
    }
}

/// An item the joiner's own player carries, announced by `0x34` on acceptance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnItem {
    /// The new id the item gets on the client before it is sent.
    pub thing: u32,
    pub template: Vec<u8>,
    pub place: u32,
}

/// What the joiner sends after its acceptance: its disciplines (actor order) and items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientCharacter {
    pub disciplines: Vec<DisciplineEntry>,
    pub items: Vec<OwnItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    Enumerating { found: Option<Box<SessionInfo>> },
    Joining,
    CreatingPlayer,
    AwaitReply,
    Joined,
    Closing(Leave),
    Done,
}

/// A client of a forming game: from the DirectPlay join to the leave.
pub struct ClientSession {
    ep: Endpoint,
    driver: Box<dyn DpDriver>,
    out: Outbox,
    stage: Stage,
    slots: [SlotInfo; 8],
    phase: u8,
    own: Option<usize>,
    own_thing: u32,
    my_player: u32,
    game: Vec<u8>,
    password: Option<String>,
    request: JoinRequest,
    character: ClientCharacter,
    events: Vec<SessionEvent>,
    log: Option<Vec<Vec<u8>>>,
    play: play::ClientPlay,
}

impl ClientSession {
    /// Starts the join of `lan lobby` §8 step 4: the profile's enumeration of `target`, then (after its 5 s
    /// wait) the DirectPlay join of the first session found with the password, the player's creation and the join
    /// request. `game` is the advert's game name (the joined game's name, cut to 31 bytes).
    pub fn join(
        driver: Box<dyn DpDriver>,
        seed: u64,
        target: JoinTarget,
        game: &[u8],
        password: Option<&[u8]>,
        request: JoinRequest,
        character: ClientCharacter,
    ) -> ClientSession {
        let mut ep = Endpoint::new(profile::config(seed), driver.ports());
        ep.enumerate_at(
            driver.now(),
            target.enum_udp,
            Some(target.stream),
            None,
            ENUM_FLAGS,
        );
        let mut s = ClientSession {
            ep,
            driver,
            out: Outbox::new(),
            stage: Stage::Enumerating { found: None },
            slots: Default::default(),
            phase: phase::NONE,
            own: None,
            own_thing: 0,
            my_player: 0,
            game: text::cut(game),
            password: password.map(text::cp1252_to_string),
            request,
            character,
            events: Vec::new(),
            log: None,
            play: play::ClientPlay::default(),
        };
        s.driver.poll(&mut s.ep);
        s
    }

    /// A client whose DirectPlay join is taken as done (the replay of captured frames, `mp harness` §6 kinds
    /// 1 and 2): the join request goes out at once (into the payload log, see [`ClientSession::log_payloads`]), then
    /// the session waits for the host's reply as after a real join. `driver` gives the clock; nothing is sent on it.
    pub fn replay(
        driver: Box<dyn DpDriver>,
        seed: u64,
        game: &[u8],
        request: JoinRequest,
        character: ClientCharacter,
    ) -> ClientSession {
        let ep = Endpoint::new(profile::config(seed), driver.ports());
        let mut s = ClientSession {
            ep,
            driver,
            out: Outbox::new(),
            stage: Stage::AwaitReply,
            slots: Default::default(),
            phase: phase::NONE,
            own: None,
            own_thing: 0,
            my_player: 2,
            game: text::cut(game),
            password: None,
            request,
            character,
            events: Vec::new(),
            log: Some(Vec::new()),
            play: play::ClientPlay::default(),
        };
        let m = s.request.msg();
        s.send_now(&m);
        s
    }

    pub fn slots(&self) -> &[SlotInfo; 8] {
        &self.slots
    }

    pub fn phase(&self) -> u8 {
        self.phase
    }

    pub fn own_slot(&self) -> Option<u8> {
        self.own.map(|k| k as u8)
    }

    pub fn game(&self) -> &[u8] {
        &self.game
    }

    /// Whether the join's outcome is still pending (the DirectPlay join or the host's reply).
    pub fn joining(&self) -> bool {
        matches!(
            self.stage,
            Stage::Enumerating { .. } | Stage::Joining | Stage::CreatingPlayer | Stage::AwaitReply
        )
    }

    /// Whether the joiner is in the game (accepted, not left).
    pub fn in_game(&self) -> bool {
        self.stage == Stage::Joined
    }

    /// Whether the session is closed and its endpoint gone (the caller drops it).
    pub fn is_closed(&self) -> bool {
        self.stage == Stage::Done
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.ep
    }

    fn now(&self) -> u64 {
        self.driver.now()
    }

    /// Keeps every payload sent from now on (for tests): see [`ClientSession::take_payloads`].
    pub fn log_payloads(&mut self) {
        self.log.get_or_insert_with(Vec::new);
    }

    /// The payloads sent since the last call.
    pub fn take_payloads(&mut self) -> Vec<Vec<u8>> {
        self.log.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn send_payload(&mut self, bytes: &[u8], guaranteed: bool) {
        if let Some(l) = self.log.as_mut() {
            l.push(bytes.to_vec());
        }
        let now = self.now();
        let _ = self.ep.send(
            now,
            self.my_player,
            Target::Player(SERVER_PLAYER.id),
            bytes,
            guaranteed,
        );
    }

    fn send_now(&mut self, m: &Msg) {
        if let Some(r) = m.run() {
            self.send_payload(&r, true);
        }
    }

    fn queue(&mut self, m: &Msg) {
        if let Some(p) = self.out.queue(0, m, true) {
            self.send_payload(&p.bytes, p.guaranteed);
        }
    }

    /// Ends the session's part for the screen; the endpoint follows the steps of [`Leave`] over the next updates.
    fn end(&mut self) {
        self.play = play::ClientPlay::default();
        self.slots = Default::default();
        self.own = None;
        self.phase = phase::NONE;
        self.out = Outbox::new();
        let now = self.now();
        let mut l = Leave::start(now);
        l.step(now, &mut self.ep, &mut *self.driver);
        self.stage = Stage::Closing(l);
    }

    /// The DirectPlay part ends at once (a join that failed or was given up): the endpoint is closed now and its
    /// connections are reset [`RESET_AFTER_MS`] later (`dplay profile` §2.1 point 3; O `password`: the
    /// refused joiner's reset 2.50 s after the host's refusal).
    fn close_now(&mut self) {
        let now = self.now();
        self.ep.close(now);
        self.driver.poll(&mut self.ep);
        self.stage = Stage::Closing(Leave::closed(now));
    }

    fn fail(&mut self, f: JoinFailure) {
        self.events.push(SessionEvent::JoinFailed(f));
        self.close_now();
    }

    /// Where the client's leave stands (`None` before the leave).
    pub fn leave_state(&self) -> Option<Leave> {
        match self.stage {
            Stage::Closing(l) => Some(l),
            Stage::Done => Some(Leave::Done),
            _ => None,
        }
    }

    /// The program ends while the session closes: its remaining leave steps at once ([`Leave::finish`]).
    pub fn finish(&mut self) {
        if let Stage::Closing(mut l) = self.stage {
            let now = self.now();
            l.finish(now, &mut self.ep, &mut *self.driver);
            self.stage = Stage::Done;
        }
    }

    /// One net update with no world (a forming game: [`NoWorld`]).
    pub fn update(&mut self) -> Vec<SessionEvent> {
        self.update_with(&mut NoWorld)
    }

    /// One net update: the batched payload goes to the host, then everything waiting is read and handled; the messages
    /// of play go to `world`.
    pub fn update_with(&mut self, world: &mut dyn ClientWorld) -> Vec<SessionEvent> {
        match self.stage {
            Stage::Done => return std::mem::take(&mut self.events),
            Stage::Closing(mut l) => {
                self.driver.poll(&mut self.ep);
                while self.ep.poll_event().is_some() {}
                let now = self.now();
                self.stage = if l.step(now, &mut self.ep, &mut *self.driver) {
                    Stage::Done
                } else {
                    Stage::Closing(l)
                };
                return std::mem::take(&mut self.events);
            }
            _ => {}
        }
        if self.stage == Stage::Joined {
            for (_, p) in self.out.flush(|i| i == 0) {
                self.send_payload(&p.bytes, p.guaranteed);
            }
        }
        self.driver.poll(&mut self.ep);
        while let Some(e) = self.ep.poll_event() {
            self.event(e, world);
            if matches!(self.stage, Stage::Closing(_) | Stage::Done) {
                while self.ep.poll_event().is_some() {}
                break;
            }
        }
        std::mem::take(&mut self.events)
    }

    fn event(&mut self, e: Event, world: &mut dyn ClientWorld) {
        let now = self.now();
        match (&mut self.stage, e) {
            (Stage::Enumerating { found }, Event::SessionFound(s)) => {
                if found.is_none() {
                    *found = Some(Box::new(s));
                }
            }
            (Stage::Enumerating { found }, Event::EnumerationDone) => match found.take() {
                Some(s) => {
                    self.stage = Stage::Joining;
                    let pw = self.password.clone();
                    if self.ep.join(now, &s, pw.as_deref()).is_err() {
                        self.fail(JoinFailure::Other);
                    }
                }
                None => self.fail(JoinFailure::NoSession),
            },
            (Stage::Joining, Event::Joined { .. }) => {
                self.stage = Stage::CreatingPlayer;
                if self.ep.create_player(now, "", None, &[]).is_err() {
                    self.fail(JoinFailure::PlayerNotCreated);
                }
            }
            (Stage::Joining, Event::JoinFailed(j)) => self.fail(JoinFailure::of(&j)),
            (
                Stage::CreatingPlayer,
                Event::PlayerCreated {
                    id, local: true, ..
                },
            ) => {
                self.my_player = id;
                self.stage = Stage::AwaitReply;
                let m = self.request.msg();
                self.send_now(&m);
            }
            (Stage::CreatingPlayer, Event::PlayerCreateFailed { .. }) => {
                self.fail(JoinFailure::PlayerNotCreated)
            }
            (Stage::AwaitReply | Stage::Joined, Event::Received { from, data, .. }) => {
                // §11: only messages from the host's player.
                if from == Some(SERVER_PLAYER.id) {
                    self.receive_payload_with(&data, world);
                }
            }
            (Stage::CreatingPlayer | Stage::AwaitReply | Stage::Joined, Event::SessionLost) => {
                self.lost();
            }
            (
                Stage::CreatingPlayer | Stage::AwaitReply | Stage::Joined,
                Event::PlayerDestroyed { id, .. },
            ) => {
                if id == SERVER_PLAYER.id || id == self.my_player {
                    self.lost();
                } else if let Some(k) = (1..8).find(|&k| {
                    Some(k) != self.own && self.slots[k].occupied() && self.slots[k].dp_player == id
                }) {
                    // §23: that slot is freed (its player leaves the client's world).
                    if let Some(p) = &self.slots[k].player {
                        world.drop_player(p.thing);
                    }
                    self.slots[k] = SlotInfo::default();
                    self.events.push(SessionEvent::RosterChanged);
                }
            }
            _ => {}
        }
    }

    /// Handles one payload as if it came from the host's player (replay and fuzz tests); the events go to the next
    /// [`ClientSession::update`].
    pub fn receive_payload(&mut self, data: &[u8]) {
        self.receive_payload_with(data, &mut NoWorld);
    }

    /// [`ClientSession::receive_payload`] with the world of play.
    pub fn receive_payload_with(&mut self, data: &[u8], world: &mut dyn ClientWorld) {
        if matches!(self.stage, Stage::AwaitReply | Stage::Joined) {
            for m in packet::cut(data, Side::Client) {
                self.message(m, world);
                if !matches!(self.stage, Stage::AwaitReply | Stage::Joined) {
                    break;
                }
            }
        }
    }

    /// The host is lost: `UI_NET_DISCONNECTED`, then the client leaves as §9.1.
    fn lost(&mut self) {
        self.events
            .push(SessionEvent::Line(Line::key(key::DISCONNECTED)));
        self.end();
        self.events.push(SessionEvent::Left);
    }

    fn message(&mut self, m: Msg, world: &mut dyn ClientWorld) {
        if self.stage == Stage::AwaitReply {
            if m.ty == ty::JOIN_REPLY
                && let Some(r) = JoinReply::decode(&m.body)
            {
                self.reply(r);
                if let Some(k) = self.own {
                    world.add_player(k as u8, self.own_thing, &self.request.template, true);
                }
            }
            return;
        }
        let own = self.own.unwrap_or(usize::MAX);
        match m.ty {
            ty::ROSTER => {
                if let Some(r) = Roster::decode(&m.body) {
                    self.phase = r.phase;
                    for (s, rs) in self.slots.iter_mut().zip(&r.slots) {
                        s.role = rs.role;
                        s.state = rs.state;
                        s.value = rs.value;
                    }
                    self.events.push(SessionEvent::RosterChanged);
                }
            }
            ty::SLOT_NAME => {
                if let Some(n) = SlotName::decode(&m.body) {
                    let k = usize::from(n.slot);
                    if k <= 7 && k != own {
                        self.slots[k].name = n.name;
                        self.events.push(SessionEvent::RosterChanged);
                    }
                }
            }
            ty::PLAYER_RECORD => {
                if let Some(r) = PlayerRecord::decode(&m.body) {
                    let k = usize::from(r.slot);
                    if k <= 7 && k != own {
                        let s = &mut self.slots[k];
                        s.state = r.state;
                        let new = s.player.is_none();
                        if new {
                            s.name = r.name.clone();
                        }
                        let p = s.player.get_or_insert_with(|| Player {
                            thing: r.thing,
                            template: r.template.clone(),
                            ori_team: 0,
                            team: 0,
                            actor_type: 0,
                            items: Vec::new(),
                        });
                        p.team = r.team;
                        p.ori_team = r.team;
                        p.actor_type = r.actor_type;
                        let (thing, template) = (p.thing, p.template.clone());
                        if k == 0 {
                            s.dp_player = SERVER_PLAYER.id;
                        }
                        if new {
                            world.add_player(k as u8, thing, &template, false);
                        }
                        self.events.push(SessionEvent::RosterChanged);
                    }
                }
            }
            ty::PLAYER_ITEM => {
                if let Some(it) = PlayerItem::decode(&m.body)
                    && it.place != 0
                    && it.holder != self.own_thing
                    && let Some(p) = self
                        .slots
                        .iter_mut()
                        .filter_map(|s| s.player.as_mut())
                        .find(|p| p.thing == it.holder)
                {
                    p.items.push(Item {
                        template: it.template,
                        thing: it.item,
                        place: it.place,
                    });
                }
                world.apply(&m);
                self.events.push(SessionEvent::Message(m));
            }
            ty::CHAT => {
                if let Some(c) = Chat::decode(&m.body) {
                    let lobby = self
                        .own
                        .is_some_and(|k| self.slots[k].state == slot::JOINED);
                    if c.kind == msg::KIND_FORMING && lobby {
                        self.events.push(SessionEvent::Line(Line::Chat {
                            speaker: speaker_name(&self.slots, c.speaker),
                            text: c.text(),
                        }));
                    } else {
                        self.play_chat(&c, lobby, world);
                    }
                }
            }
            ty::SLOT_GONE => {
                let Some(k) = m.body.first().map(|b| usize::from(*b)) else {
                    return;
                };
                if m.body.len() < 4 || k > 7 {
                    return;
                }
                let name = self.slots[k].name.clone();
                self.events
                    .push(SessionEvent::Line(Line::named(&name, key::HAS_LEFT)));
                if self.play.in_world {
                    // §23: the line goes to the status bar's message log too.
                    self.events.push(SessionEvent::Log(LogLine::Named {
                        name: name.clone(),
                        key: key::HAS_LEFT,
                    }));
                }
                if k == 0 {
                    self.end();
                    self.events.push(SessionEvent::Left);
                } else {
                    if let Some(p) = &self.slots[k].player {
                        world.drop_player(p.thing);
                    }
                    self.slots[k] = SlotInfo::default();
                    self.events.push(SessionEvent::RosterChanged);
                }
            }
            _ => self.play_message(m, world),
        }
    }

    /// The join reply.
    fn reply(&mut self, r: JoinReply) {
        match r {
            JoinReply::Accepted { slot: k, thing } if (1..=7).contains(&k) => {
                let k = usize::from(k);
                self.own = Some(k);
                self.own_thing = thing;
                self.slots[k] = SlotInfo {
                    role: slot::ROLE_CLIENT,
                    state: slot::JOINED,
                    value: 0,
                    name: text::cut(&self.request.name),
                    dp_player: self.my_player,
                    player: Some(Player {
                        thing,
                        template: self.request.template.clone(),
                        ori_team: 0,
                        team: 0,
                        actor_type: self.request.actor_type,
                        items: Vec::new(),
                    }),
                };
                self.slots[0].dp_player = SERVER_PLAYER.id;
                self.stage = Stage::Joined;
                self.events.push(SessionEvent::Line(Line::Text {
                    key: key::YOU_JOINED,
                    name: None,
                    arg: Some(self.game.clone()),
                }));
                for m in Disciplines::split(&self.character.disciplines) {
                    self.queue(&m);
                }
                for it in self.character.items.clone() {
                    let m = CarriedItem {
                        item: it.thing,
                        holder: thing,
                        template: it.template,
                        place: it.place,
                    }
                    .msg();
                    self.queue(&m);
                }
                self.events.push(SessionEvent::Joined {
                    slot: k as u8,
                    thing,
                });
                self.events.push(SessionEvent::RosterChanged);
            }
            JoinReply::Accepted { .. } => self.refused(4),
            JoinReply::Refused(c) => self.refused(c),
        }
    }

    fn refused(&mut self, c: u8) {
        self.events
            .push(SessionEvent::Line(Line::key(reply_line_key(c))));
        self.end();
        self.events.push(SessionEvent::Refused { code: c });
    }

    /// The client's game line: an empty line is not sent; a console line (`*`) is
    /// run as a console command instead (the network `ping` by the session, `session` §28; every other word is
    /// the game's, [`SessionEvent::Console`]); the speaker is the controlled character, 0 when there is none (a forming
    /// game, before the client's own Start).
    pub fn chat(&mut self, line: &[u8]) {
        if line.is_empty() || !self.in_game() {
            return;
        }
        if line[0] == b'*' {
            self.console(&line[1..]);
            return;
        }
        let m = ChatLine::new(self.play.controlled, line).msg();
        self.queue(&m);
    }

    /// The client presses Start: its slot's player becomes its party's leader and controlled
    /// character, and `0x40` with an empty body goes to the host when its own slot state is neither 0 nor 4.
    pub fn start(&mut self) {
        let Some(k) = self.own else { return };
        let s = self.slots[k].state;
        if self.in_game() && s != slot::FREE && s != slot::IN_WORLD {
            self.play.controlled = self.own_thing;
            self.queue(&msg::start_request());
        }
    }

    /// The leave control: no game message; the screen goes back to the lobby at once (gives
    /// [`SessionEvent::Left`]); the endpoint follows the steps of [`Leave`] over further updates.
    pub fn leave(&mut self) {
        match self.stage {
            Stage::Closing(_) | Stage::Done => {}
            Stage::Joined | Stage::AwaitReply | Stage::CreatingPlayer => {
                self.end();
                self.events.push(SessionEvent::Left);
            }
            Stage::Enumerating { .. } | Stage::Joining => {
                self.close_now();
                self.events.push(SessionEvent::Left);
            }
        }
    }

    /// The disciplines a client sends again after its advancement screen's OK.
    pub fn send_disciplines(&mut self, changed: &[DisciplineEntry]) {
        if !self.in_game() || changed.is_empty() {
            return;
        }
        for m in Disciplines::split(changed) {
            self.queue(&m);
        }
    }
}

// The host's side of a started game, on top of the host above.
mod host;
mod host_msg;
pub use host::{HostEvent, HostPlayWorld, NoteKind, Out, PLAY_RESIDENT_LIMIT, PlaceRecord, To};
pub use host_msg::{Cast, Request, Trade};
