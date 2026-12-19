//! The client of a started game: the location message and the report, the
//! placement, the scene ids, the waiting panes, the client's requests (actions, revive, the end of a reading screen,
//! the sheet of an advancement, ping), chat in play and the message log, and the
//! hand-over of every thing and rpg message to the game's world ([`ClientWorld`]; `sync model`,
//! `messages thing`, `messages rpg`).
//!
//! The client is a view: it never moves, creates or removes a thing the host describes by
//! itself; it applies what the host sends and asks the host with a request for everything its user does.

use super::{ClientSession, SessionEvent, slot, speaker_name};
use crate::msg::{Chat, DisciplineEntry};
use crate::packet::Msg;
use crate::play_msg::{
    self as pm, ActionRequest, FormatLine, Location, Placement, Reading, ReadingEnd, Report,
    SceneIds, SheetIn, SheetOut, TextKey, TextLine, WaitPane, Wear, Word, action, ty,
};

/// The game side of a client in play: its world (the locations it holds, their things) and its screens' state.
/// Every method has a do-nothing default, so that a forming game needs none ([`NoWorld`]).
pub trait ClientWorld {
    /// A slot's player became known (the client's own at the join reply, the others by their records): every client
    /// keeps every player, outside the world until the host places it.
    fn add_player(&mut self, _slot: u8, _thing: u32, _template: &[u8], _own: bool) {}
    /// `session` §18.3, the location message for the client's own slot: stop the own player's current action
    /// (forced), close every open screen, give the location the received scene name when its own differs (ignoring
    /// case), build the location's world with the two id bases when it is not held yet and
    /// make it current, take every slot's player (`players`, the own one included) out of it and delete every thing
    /// of it that is not a scene thing. The client reports `0x3d` after this returns.
    fn enter_location(&mut self, _l: &Location, _players: &[u32]) {}
    /// §18.3, the location message for another slot, and a slot freed: stop that player's action (forced), settle its
    /// motion, stop its walk and take it out of the client's world.
    fn drop_player(&mut self, _thing: u32) {}
    /// `messages seq` §8.1: place a player (the checks of that row); whether it was placed.
    fn place_player(&mut self, _p: &Placement) -> bool {
        true
    }
    /// `messages seq` §8.2: the scene ids of the current location.
    fn scene_ids(&mut self, _s: &SceneIds) {}
    /// Every other message of play a client handles: the thing messages of
    /// `messages thing`, the rpg messages of `messages rpg` and the quest messages, applied by their
    /// rows' receiver rules.
    fn apply(&mut self, _m: &Msg) {}
    /// The display name of a character that is not a slot's player; `None` when the id
    /// names no character.
    fn character_name(&mut self, _thing: u32) -> Option<Vec<u8>> {
        None
    }
    /// The items the own player wears, sent again after its placement.
    fn worn_items(&mut self, _own: u32) -> Vec<Wear> {
        Vec::new()
    }
    /// `messages seq` §2.4: a known speaker plays an emote motion (`Some(motion)`, at speed 30 on the base
    /// layer) or talks (`None`: `MOTION_TALK` for 3,000 ms unless it is moving, and the white shell flashes).
    fn chat_motion(&mut self, _speaker: u32, _motion: Option<u32>) {}
}

/// The world of a forming game: nothing.
pub struct NoWorld;

impl ClientWorld for NoWorld {}

/// The talk motion.
pub const MOTION_TALK: u32 = 117;

/// The emote words (the English texts of `MP_EMOTE_BOW`, `MP_EMOTE_MENACE`, `MP_EMOTE_TAUNT`, `MP_EMOTE_WAVE` of
/// `system.nls`) and their motions `gesture7` … `gesture10`, tried in this order.
pub const EMOTES: [(&[u8], u32); 4] = [
    (b"bow", 191),
    (b"menace", 192),
    (b"taunt", 193),
    (b"wave", 194),
];

/// A chat delivery of play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayChat {
    pub kind: u8,
    pub speaker: u32,
    /// The speaker's name: a player's multiplayer name or a character's display name; `None` = `MP_SOMEONE`.
    pub name: Option<Vec<u8>>,
    pub text: Vec<u8>,
    /// The client's own state was 2: the line goes to the lobby's game box instead of the chat box.
    pub lobby: bool,
}

impl PlayChat {
    /// The string key of the line's form, `None` for kind 3 (name, space, text) and kind 5 (the text alone), and for
    /// the kinds without a line (4, 9 … 255; see [`PlayChat::has_line`]).
    pub fn key(&self) -> Option<&'static str> {
        match self.kind {
            0 => Some("MP_SAY"),
            1 => Some("MP_SHOUT"),
            2 => Some("MP_WHISPER"),
            6 => Some("MP_ROLLS"),
            7 => Some("MP_TEAMSAY"),
            8 => Some("MP_LOBBYSAY"),
            _ => None,
        }
    }

    pub fn has_line(&self) -> bool {
        matches!(self.kind, 0..=3 | 5..=8)
    }

    /// The line's colour as RGB, 0xRRGGBB (`None`: the box's default colour).
    pub fn colour(&self) -> Option<u32> {
        let (r, g, b) = match self.kind {
            0 | 8 => (0xDD, 0xDD, 0xFF),
            1 => (0xD0, 0x40, 0x40),
            2 => (0x40, 0xD0, 0x40),
            3 => (0x40, 0xDD, 0xDD),
            6 => (0xD0, 0xD0, 0x40),
            7 => (0xDD, 0x80, 0xFF),
            _ => return None,
        };
        Some((r << 16) | (g << 8) | b)
    }

    /// The UI sound event of the line (`ui.nag`).
    pub fn sound(&self) -> Option<&'static str> {
        match self.kind {
            0..=2 | 7 | 8 => Some("MPMESSAGE1"),
            6 => Some("MPMESSAGE2"),
            _ => None,
        }
    }

    /// The line as shown: `text` resolves a key (`MP_SOMEONE` included); `%S` is the speaker's name and `%T` the
    /// text. `None` for the kinds without a line.
    pub fn render(&self, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Option<Vec<u8>> {
        if !self.has_line() {
            return None;
        }
        let name = self
            .name
            .clone()
            .unwrap_or_else(|| text(super::key::SOMEONE));
        Some(match self.kind {
            3 => [name.as_slice(), b" ", &self.text].concat(),
            5 => self.text.clone(),
            _ => {
                let form = text(self.key().unwrap_or("MP_SAY"));
                substitute(&form, &name, &self.text)
            }
        })
    }

    /// The motion a known speaker plays: the emote's gesture for kind 3 when its text begins with an emote word
    /// (ignoring ASCII case), else `None` = it talks.
    pub fn motion(&self) -> Option<u32> {
        if self.kind != 3 {
            return None;
        }
        EMOTES.iter().find_map(|(w, m)| {
            (self.text.len() >= w.len() && self.text[..w.len()].eq_ignore_ascii_case(w))
                .then_some(*m)
        })
    }
}

/// `%S` → the name, `%T` → the text in a chat form.
fn substitute(form: &[u8], name: &[u8], t: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(form.len() + name.len() + t.len());
    let mut i = 0;
    while i < form.len() {
        if form[i] == b'%' && i + 1 < form.len() {
            match form[i + 1] {
                b'S' => {
                    out.extend_from_slice(name);
                    i += 2;
                    continue;
                }
                b'T' => {
                    out.extend_from_slice(t);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(form[i]);
        i += 1;
    }
    out
}

/// A line for the status bar's message log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogLine {
    /// `0x29`: a string key's text (an unknown key shows itself), in the colour as received.
    Key { key: Vec<u8>, colour: u32 },
    /// `0x2a`: a text, in the colour.
    Text { text: Vec<u8>, colour: u32 },
    /// `0x51`: `FormatNLS(key, tokens)` formatted by the receiver.
    Format {
        key: Vec<u8>,
        tokens: Vec<u8>,
        colour: u32,
    },
    /// `session` §28: `Ping reply, <n> msec`.
    PingReply { ms: u32 },
    /// A name, a space and a key's text (`UI_NET_HASLEFT`, §23).
    Named { name: Vec<u8>, key: &'static str },
}

impl LogLine {
    /// The ping line's text.
    pub fn ping_text(ms: u32) -> Vec<u8> {
        format!("Ping reply, {ms} msec").into_bytes()
    }
}

/// The client's state of play.
#[derive(Debug, Clone, Default)]
pub(super) struct ClientPlay {
    /// The controlled character (the own player from the client's Start, `session` §17 item 2).
    pub(super) controlled: u32,
    /// The place of the last location message for the own slot: location, entry, teleport, end.
    stored: Option<(u32, i32, u32, u8)>,
    /// The own player was placed (own state 4, `messages seq` §8.1).
    pub(super) in_world: bool,
    /// The open waiting pane's mode.
    pane: Option<u8>,
    /// The open reading screen.
    reading: Option<Reading>,
    /// The advancement screen is open.
    advancing: bool,
}

impl ClientSession {
    fn own_state(&self) -> u8 {
        self.own.map_or(slot::FREE, |k| self.slots[k].state)
    }

    fn players(&self) -> Vec<u32> {
        self.slots
            .iter()
            .filter_map(|s| s.player.as_ref().map(|p| p.thing))
            .collect()
    }

    /// The messages of play a client handles that part 1 does not.
    pub(super) fn play_message(&mut self, m: Msg, world: &mut dyn ClientWorld) {
        match m.ty {
            ty::LOCATION => {
                if let Some(l) = Location::decode(&m.body) {
                    self.location(l, world);
                }
            }
            ty::PLACEMENT => {
                if let Some(p) = Placement::decode(&m.body) {
                    self.placement(p, world);
                }
            }
            ty::SCENE_IDS => {
                if let Some(s) = SceneIds::decode(&m.body) {
                    world.scene_ids(&s);
                }
            }
            ty::WAIT_PANE => {
                if let Some(w) = WaitPane::decode(&m.body) {
                    self.wait_pane(w);
                }
            }
            ty::PING => {
                if let Some(w) = Word::decode(ty::PING, &m.body) {
                    let now = self.now() as u32;
                    self.events.push(SessionEvent::Log(LogLine::PingReply {
                        ms: now.wrapping_sub(w.value),
                    }));
                }
            }
            ty::READING => {
                if let Some(r) = Reading::decode(&m.body)
                    && r.reader != 0
                    && r.reader == self.play.controlled
                {
                    self.play.reading = Some(r);
                    self.events.push(SessionEvent::Reading(r));
                }
            }
            ty::TEXT_KEY => {
                if let Some(t) = TextKey::decode(&m.body) {
                    self.events.push(SessionEvent::Log(LogLine::Key {
                        key: t.key.text(),
                        colour: t.colour,
                    }));
                }
            }
            ty::TEXT_LINE => {
                if let Some(t) = TextLine::decode(&m.body) {
                    self.events.push(SessionEvent::Log(LogLine::Text {
                        text: t.text(),
                        colour: t.colour,
                    }));
                }
            }
            ty::FORMAT_LINE => {
                if let Some(t) = FormatLine::decode(&m.body) {
                    self.events.push(SessionEvent::Log(LogLine::Format {
                        key: t.key.text(),
                        tokens: t.tokens(),
                        colour: t.colour,
                    }));
                }
            }
            ty::ADVANCEMENT => {
                if let Some(a) = pm::Advancement::decode(&m.body)
                    && a.id == self.own_thing
                    && !self.play.advancing
                {
                    self.play.advancing = true;
                    world.apply(&m);
                    self.events.push(SessionEvent::Advancement {
                        experience: a.experience,
                    });
                }
            }
            ty::SHEET => {
                // §6.1: the own player's sheet, not while the advancement screen is open.
                if let Some(s) = SheetIn::decode(&m.body)
                    && s.id == self.own_thing
                    && !self.play.advancing
                {
                    world.apply(&m);
                }
            }
            ty::REMOVE => {
                if let Some(w) = Word::decode(ty::REMOVE, &m.body) {
                    // `messages thing` §3.2: a slot whose player it is no longer refers to it.
                    for s in self.slots.iter_mut().skip(1) {
                        if s.player.as_ref().is_some_and(|p| p.thing == w.value) {
                            s.player = None;
                        }
                    }
                    world.apply(&m);
                }
            }
            _ => {
                world.apply(&m);
                self.events.push(SessionEvent::Message(m));
            }
        }
    }

    /// `session` §18.3.
    fn location(&mut self, l: Location, world: &mut dyn ClientWorld) {
        let k = usize::from(l.slot);
        if k > 7 {
            return;
        }
        if Some(k) == self.own {
            if self.own_state() == slot::TRAVELLING
                && self
                    .play
                    .stored
                    .is_some_and(|(loc, e, _, _)| loc == l.location && e == l.entry)
            {
                return;
            }
            self.play.stored = Some((l.location, l.entry, l.teleport, l.end));
            // The reading screen closes with the other screens (its end is not reported: it was not closed by the
            // reader).
            self.play.reading = None;
            self.play.advancing = false;
            let players = self.players();
            world.enter_location(&l, &players);
            self.play.in_world = false;
            let r = Report {
                location: l.location,
                entry: l.entry,
            }
            .msg();
            self.queue(&r);
            self.events.push(SessionEvent::Entered {
                location: l.location,
                entry: l.entry,
            });
        } else if let Some(p) = &self.slots[k].player {
            world.drop_player(p.thing);
        }
    }

    /// `messages seq` §8.1, `session` §18.4 (the own player's placement).
    fn placement(&mut self, p: Placement, world: &mut dyn ClientWorld) {
        if !world.place_player(&p) {
            return;
        }
        if p.thing != 0 && p.thing == self.play.controlled {
            if let Some(k) = self.own {
                self.slots[k].state = slot::IN_WORLD;
            }
            self.play.in_world = true;
            for w in world.worn_items(self.own_thing) {
                self.queue(&w.msg());
            }
            self.events.push(SessionEvent::InWorld);
            self.events.push(SessionEvent::RosterChanged);
        }
    }

    /// `session` §21.
    fn wait_pane(&mut self, w: WaitPane) {
        if w.open {
            if self.play.pane.is_none() {
                self.play.pane = Some(w.mode);
                self.events.push(SessionEvent::WaitPane {
                    mode: w.mode,
                    open: true,
                });
            }
        } else if let Some(mode) = self.play.pane.take() {
            self.events
                .push(SessionEvent::WaitPane { mode, open: false });
        }
    }

    /// `messages seq` §2.4: a chat delivery of play (and kind 8 while the own state is not 2).
    pub(super) fn play_chat(&mut self, c: &Chat, lobby: bool, world: &mut dyn ClientWorld) {
        let player_name = speaker_name(&self.slots, c.speaker);
        let known = c.speaker != 0;
        let name = match player_name {
            Some(n) => Some(n),
            None if known => world.character_name(c.speaker),
            None => None,
        };
        let pc = PlayChat {
            kind: c.kind,
            speaker: c.speaker,
            name: name.clone(),
            text: c.text(),
            lobby,
        };
        if name.is_some() {
            world.chat_motion(c.speaker, pc.motion());
        }
        self.events.push(SessionEvent::Chat(pc));
    }

    /// A console line of the chat field (`*` dropped).
    pub(super) fn console(&mut self, line: &[u8]) {
        let word: Vec<u8> = line
            .iter()
            .copied()
            .skip_while(u8::is_ascii_whitespace)
            .take_while(|b| !b.is_ascii_whitespace())
            .collect();
        if word.eq_ignore_ascii_case(b"ping") {
            // §28: an engine client MUST NOT send type 0; it MAY send `0x52` {its clock}, which a host echoes.
            let m = Word::new(ty::PING, self.now() as u32).msg();
            if let Some(p) = self.out.queue(0, &m, false) {
                self.send_payload(&p.bytes, p.guaranteed);
            }
            return;
        }
        self.events.push(SessionEvent::Console(line.to_vec()));
    }

    /// Whether the client plays: accepted, Start pressed and placed by the host.
    pub fn in_world(&self) -> bool {
        self.in_game() && self.play.in_world
    }

    /// The controlled character (0 before the client's Start).
    pub fn controlled(&self) -> u32 {
        self.play.controlled
    }

    /// The own player's thing id (0 before the join reply).
    pub fn own_thing(&self) -> u32 {
        self.own_thing
    }

    /// The open waiting pane's mode.
    pub fn wait_pane_open(&self) -> Option<u8> {
        self.play.pane
    }

    /// An action of the user: the request goes to the host instead of the action; the
    /// actor is the controlled character. Guaranteed, except action 30.
    pub fn request_action(&mut self, mut r: ActionRequest) {
        if !self.in_world() || self.play.controlled == 0 {
            return;
        }
        r.actor = self.play.controlled;
        if r.action != action::ATTACK {
            r.attack = None;
        }
        let guaranteed = r.action != action::ACTION_30;
        if let Some(p) = self.out.queue(0, &r.msg(), guaranteed) {
            self.send_payload(&p.bytes, p.guaranteed);
        }
    }

    /// A click on the floor (action 1 at the point, on the face under it; `messages thing` §6.1: a 1.1 client
    /// sends a move only with a face).
    pub fn request_move(&mut self, point: [f32; 3], face: Option<u32>, flags: u32) {
        let Some(face) = face else { return };
        self.request_action(ActionRequest {
            actor: 0,
            action: action::MOVE,
            target: 0,
            face,
            point,
            flags,
            attack: None,
        });
    }

    /// The multiplayer escape menu's revive button: `0x49` {the controlled character}. The
    /// menu shows the button greyed unless the controlled character is the own player and is dead or has health 0.
    pub fn revive(&mut self) {
        if self.in_game() {
            let m = Word::new(ty::REVIVE, self.play.controlled).msg();
            self.queue(&m);
        }
    }

    /// The reading screen of a received `0x26` closes: `0x27` {reader, handle}; nothing
    /// with a handle of 0.
    pub fn close_reading(&mut self) {
        if let Some(r) = self.play.reading.take()
            && r.handle != 0
            && self.in_game()
        {
            let m = ReadingEnd {
                reader: r.reader,
                handle: r.handle,
            }
            .msg();
            self.queue(&m);
        }
    }

    /// The reading screen that is open.
    pub fn reading(&self) -> Option<Reading> {
        self.play.reading
    }

    /// The advancement screen's OK: the changed disciplines (`0x38`, each once),
    /// then the own player's sheet `0x36`.
    pub fn advancement_ok(&mut self, changed: &[DisciplineEntry], sheet: SheetOut) {
        self.play.advancing = false;
        if !self.in_game() {
            return;
        }
        self.send_disciplines(changed);
        self.queue(&sheet.msg());
    }

    /// The advancement screen closes without OK: nothing is sent.
    pub fn advancement_closed(&mut self) {
        self.play.advancing = false;
    }

    /// Wear request `0x13` for the own player: place 0 sends nothing.
    pub fn request_wear(&mut self, item: u32, place: u32) {
        if place != 0 && self.in_game() {
            let m = Wear {
                actor: self.own_thing,
                item,
                place,
            }
            .msg();
            self.queue(&m);
        }
    }

    /// The cast request `0x18` of the own player: the caster is the own player; the
    /// discipline name as given (all zero bytes: the current one).
    pub fn request_cast(&mut self, mut c: super::host_msg::Cast) {
        if !self.in_game() || self.own_thing == 0 {
            return;
        }
        c.caster = self.own_thing;
        let mut b = Vec::with_capacity(60);
        for v in [c.caster, c.target, c.scroll, c.flags] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in c.point {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&c.discipline.0);
        self.queue(&Msg::new(0x18, b));
    }

    /// The use request `0x17` of an item of the own player: the engine client's 12-byte
    /// form {actor, item, amount u32}, not guaranteed.
    pub fn request_use(&mut self, item: u32, amount: u32) {
        if !self.in_game() || self.own_thing == 0 {
            return;
        }
        let mut b = Vec::with_capacity(12);
        for v in [self.own_thing, item, amount] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        if let Some(p) = self.out.queue(0, &Msg::new(0x17, b), false) {
            self.send_payload(&p.bytes, p.guaranteed);
        }
    }

    /// The cancel request of an own effect: `0x1a` {effect id}.
    pub fn cancel_effect(&mut self, effect: u32) {
        if self.in_game() {
            self.queue(&Msg::new(0x1a, effect.to_le_bytes().to_vec()));
        }
    }

    /// Any other message of play to the host (`messages seq` §5.2, §6.2, §7.3; `messages rpg` §5.5 …
    /// §5.7, §5.11): sent only while the client is in the game.
    pub fn send_play(&mut self, m: &Msg, guaranteed: bool) {
        if !self.in_game() {
            return;
        }
        if let Some(p) = self.out.queue(0, m, guaranteed) {
            self.send_payload(&p.bytes, p.guaranteed);
        }
    }

    /// A describe request for an id the client does not hold.
    pub fn describe(&mut self, id: u32) {
        if self.in_game() {
            self.queue(&Word::new(ty::DESCRIBE, id).msg());
        }
    }
}
