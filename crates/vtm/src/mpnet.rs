//! The lobby and the forming game of a run on
//! `vtm-mpnet`: the lobby socket and the DirectPlay session, created when the lobby opens or a game is hosted or
//! joined and dropped (sockets closed) when it closes. What the screens of
//! `vtm_game::ui::mp` see of them is [`Network::update`]'s [`LobbyUpdate`].
//!
//! A joined client plays: the session's world calls go to the client's world model and,
//! through the link of [`crate::netplay`], to the running game, which builds the location the host names, shows what
//! the host describes and sends the player's requests back ([`Network::take_play`] gives the screens of play their
//! lines and panes). A host in play runs its session over the running game ([`crate::nethost`]): its Start enters the
//! chronicle's revive place, and the session's world is the live state.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use vtm_game::mp::MpCharacter;
use vtm_game::ui::mp::{
    GameRow, JoinCheck, Line, LineBox, LobbyState, LobbyUpdate, PlayUpdate, Roster,
};
use vtm_game::world::Install;
use vtm_mpnet::dp::{DpDriver, MemDpDriver, MemDpLan};
use vtm_mpnet::lobby::{
    Hosted, LOBBY_PORT, Lobby, LobbyTransport, MemLan, NullTransport, UdpLobbyTransport,
};
use vtm_mpnet::mirror::MirrorWorld;
use vtm_mpnet::msg::{DisciplineEntry, EffectEnd, EffectStart, JoinRequest};
use vtm_mpnet::session::{
    self, BuiltPlayer, ClientCharacter, ClientSession, HostEvent, HostPlayer, HostSession,
    HostWorld, JoinTarget, SessionEvent, SlotInfo,
};

/// Where the lobby and the sessions send.
#[derive(Clone)]
pub enum NetMode {
    /// The game's own ports on every local IPv4 address: UDP 4994 to
    /// 255.255.255.255, DirectPlay on 27960 and 47624. A test runs it only inside a private network namespace.
    Game,
    /// An in-memory LAN (tests): the lobby bus and the DirectPlay LAN with their virtual clock, which follows the
    /// lobby clock of [`Network::update`].
    Memory { lan: MemLan, dp: MemDpLan },
    /// An in-memory LAN with another machine on it that a test runs (a host stub): `peer` is called with the lobby
    /// clock at every update, before the session's own work.
    MemoryPeer {
        lan: MemLan,
        dp: MemDpLan,
        peer: Peer,
    },
    /// No network: the lobby hears and is heard by nobody; hosting and joining fail.
    Off,
}

/// The other machine of a [`NetMode::MemoryPeer`] LAN, run at each update with the lobby clock.
pub type Peer = std::rc::Rc<std::cell::RefCell<dyn FnMut(u64)>>;

enum Session {
    Host(Box<HostSession>),
    Client(Box<ClientSession>),
}

/// The thing ids the engine host gives the players of its game (VERIFICATION Q2642): its own player's, and the first
/// joiner's (O `0x40000005` in every join run), the next ones two apart (a player and its unarmed weapon).
pub(crate) const HOST_THING: u32 = 0x4000_0003;
const FIRST_JOINER_THING: u32 = 0x4000_0005;
/// The first scene thing id of an engine host's first location (O: `0x40000006` after one joiner in every capture):
/// the host's id counter starts at its play above the ids its forming game gave out, and never below this.
pub(crate) const HOST_SCENE_BASE: u32 = 0x4000_0006;
/// The first effect instance id the host hands out for a joiner's effects (O: end id 3, start id 4; Q2643).
const FIRST_EFFECT_ID: u32 = 3;
/// The longest a join may block the frame (the profile's enumeration takes 5 s, the name table up to 20 s).
const JOIN_LIMIT: Duration = Duration::from_secs(30);

/// The host's game side: builds the joiners' players from the install's templates.
pub(crate) struct World<'a> {
    pub(crate) install: Option<&'a Install>,
    pub(crate) next_thing: &'a mut u32,
    pub(crate) next_effect: &'a mut u32,
    /// The characters of the players built for joiners, by thing id (their disciplines and sheet for the running
    /// game, `session` §4.3).
    pub(crate) chars: &'a mut std::collections::BTreeMap<u32, MpCharacter>,
    /// What the joiners brought besides their characters: money and carried items.
    pub(crate) joiners: &'a mut Joiners,
}

/// What the joiners of the host's game brought besides their characters (`session` §4.3,
/// `messages rpg` §5.1): each player's money from its join request and the items its `0x34`s announced (host
/// id, template, place), by player thing.
#[derive(Debug, Default, Clone)]
pub(crate) struct Joiners {
    pub money: std::collections::BTreeMap<u32, u32>,
    pub carried: std::collections::BTreeMap<u32, Vec<(u32, Vec<u8>, u32)>>,
}

impl HostWorld for World<'_> {
    fn has_template(&mut self, template: &[u8]) -> bool {
        let Some(i) = self.install else { return false };
        vtm_game::world::modifiers::collect_template(template, &i.tables.templates).is_ok()
    }

    fn build_player(&mut self, _slot: u8, r: &JoinRequest, _team: u8) -> Option<BuiltPlayer> {
        let install = self.install?;
        let kind =
            vtm_game::rpg::party::rank::ActorType::from_value(i32::from(r.actor_type.min(3)));
        let clan = (!r.clan.is_empty()).then_some(r.clan.as_slice());
        let made = MpCharacter::create(install, &r.template, &r.name, clan, kind).ok()?;
        let thing = *self.next_thing;
        *self.next_thing += 2;
        self.joiners.money.insert(thing, r.money);
        // §5 (O): building the player ends its template's effects and starts those of its type.
        let mut before = Vec::new();
        for _ in &made.actor().effects {
            let id = *self.next_effect;
            *self.next_effect += 1;
            before.push(
                EffectEnd {
                    thing,
                    id,
                    ai_hooks: 1,
                }
                .msg(),
            );
        }
        let mut done = made.clone();
        done.complete(install);
        // §4.3 step 3: the request's sheet (its stats, health and experience; `mp save` §7: the counts the
        // joiner's file brought).
        done.take_join_sheet(
            &r.stats,
            r.max_health,
            r.health,
            r.experience,
            r.total_experience,
        );
        self.chars.insert(thing, done.clone());
        for e in &done.actor().effects {
            let id = *self.next_effect;
            *self.next_effect += 1;
            before.push(
                EffectStart {
                    thing,
                    effect: e.name.text().to_vec(),
                    level: e.level(),
                    magnitude: e.value(),
                    creator: 0,
                    flags: 0,
                    duration: 0,
                    id,
                    iparam: 0,
                    fparam: 0.0,
                }
                .msg(),
            );
        }
        Some(BuiltPlayer {
            thing,
            actor_type: r.actor_type.min(3),
            before_reply: before,
            items: Vec::new(),
        })
    }

    /// `messages rpg` §5.1: a joiner's carried item: a template that makes an item (thing type 1, 5 or 6) gets
    /// an id of the host's counter and is kept for the player's thing (made when its player is made in the running
    /// game, `crate::nethost`).
    fn carried_item(
        &mut self,
        _slot: u8,
        item: &vtm_mpnet::msg::CarriedItem,
    ) -> Option<(u32, u32)> {
        let install = self.install?;
        let mods =
            vtm_game::world::modifiers::collect_template(&item.template, &install.tables.templates)
                .ok()?;
        let ty =
            vtm_game::world::modifiers::find(&mods, vtm_game::world::modifiers::id::THING_TYPE)
                .map(vtm_game::world::modifiers::Mod::int)?;
        if !matches!(ty, 1 | 5 | 6) {
            return None;
        }
        let id = *self.next_thing;
        *self.next_thing += 1;
        self.joiners.carried.entry(item.holder).or_default().push((
            id,
            item.template.clone(),
            item.place,
        ));
        Some((id, item.place))
    }
}

/// The longest a new hosting or join, or the program's end, waits for a closing session ([`Network::wait_closing`]):
/// a leave's schedule from its control (`session` §9.1: a second queue check 500 ms after one that cancelled
/// payloads, the 1000 ms wait, the deletions, the reset 2750 ms later; 3.75 s with an empty queue).
pub const CLOSING_WAIT_MS: u64 =
    session::QUEUE_CHECK_MS + session::LEAVE_WAIT_MS + session::RESET_AFTER_MS;

/// The lobby, its socket and the game it is in.
pub struct Network {
    mode: NetMode,
    lobby: Option<Lobby>,
    transport: Option<Box<dyn LobbyTransport>>,
    /// The DirectPlay machine of an in-memory LAN, made when the lobby opens (its address is the lobby's).
    mem_driver: Option<MemDpDriver>,
    session: Option<Session>,
    /// Sessions left or refused, updated until their DirectPlay close is done.
    closing: Vec<Session>,
    /// Lines and boxes for the next update.
    pending: LobbyUpdate,
    /// Session lines for the next update, rendered there with the string tables.
    session_lines: Vec<(LineBox, session::Line)>,
    roster: Option<Roster>,
    next_thing: u32,
    next_effect: u32,
    /// The characters of the game's players by thing id (the joiners' and, when hosting, the host's own).
    chars: std::collections::BTreeMap<u32, MpCharacter>,
    /// The joiners' money and carried items.
    joiners: Joiners,
    /// The local player's character (the one the lobby was opened with).
    me: Option<MpCharacter>,
    /// A reading screen of the host's `0x26` is open.
    reading_open: bool,
    /// A reading screen of the host's `0x26` to open when the location runs.
    pending_reading: Option<vtm_mpnet::play_msg::Reading>,
    seed: u64,
    now: u64,
    /// The client's world in play: the record of what the host describes, made at the
    /// join from the joined game's chronicle (its scenes counted from the install).
    client_world: Option<MirrorWorld>,
    /// The joined game's chronicle, for the client's world.
    joined_chronicle: Option<Vec<u8>>,
    /// The client's state of play for the game's screens.
    play: ClientPlayState,
    /// The link to the running game (`crate::netplay`): the client's world calls go to the game's world through it.
    link: Option<crate::netplay::NetLink>,
    /// What the session gave the screens of play since they last looked.
    play_out: PlayUpdate,
    /// The game's live state (the host's world in play, `crate::nethost`), reached through the UI's link.
    ui: Option<crate::live::UiLink>,
    /// The hosted game's chronicle (its locations, revive place and scene names).
    host_chronicle: Option<vtm_formats::chronicle::Chronicle>,
    /// The host's own chat lines of play, said at the next update (they need the host's world).
    says: Vec<Vec<u8>>,
    /// The host's own revive request, carried out at its next update with its world.
    revive_own: bool,
    /// The host's first entry was handed to the screens (the lobby closes once).
    host_entered: bool,
    /// The saved game the hosted game starts from, read at the hosting.
    saved: Option<std::rc::Rc<vtm_formats::save::MainFile>>,
    /// This program left a session since the last [`Network::take_left`] (`mp save` §6.1 item 2: the host gone,
    /// kicked, the session lost, a refused join), with its own player's record as the game held it then.
    left: Option<Option<OwnRecord>>,
    /// The host's options word between games: 0 at the start
    /// and after every session close; a failed hosting leaves its bits.
    options_word: u32,
}

/// The own player's record as the running game held it, and whether this program hosted the game.
pub(crate) type OwnRecord = (vtm_formats::save::ThingRecord, bool);

/// What a client in play has to show: the game's play screens read
/// it (the status bar's chat box and message log, the waiting panes, the reading and advancement screens).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClientPlayState {
    /// The location the host last sent the client's player to, and its entry.
    pub location: Option<(u32, i32)>,
    /// The host placed the client's player: the lobby screen closes and the location's scene begins.
    pub in_world: bool,
    /// The waiting pane that stands: 0 the network load screen, else the pause menu.
    pub wait_pane: Option<u8>,
    /// Chat-box lines (text, RGB colour or none, UI sound) not yet taken.
    pub chat: Vec<(Vec<u8>, Option<u32>, Option<&'static str>)>,
    /// Message-log lines not yet taken.
    pub log: Vec<session::LogLine>,
    /// The reading screen asked for.
    pub reading: Option<vtm_mpnet::play_msg::Reading>,
    /// The advancement screen asked for, with the experience to spend.
    pub advancement: Option<u32>,
    /// Console lines typed into the chat field for the game's console.
    pub console: Vec<Vec<u8>>,
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// The box of a session line (`mp screens` §5.5, §6; O `dupname`: the joiner's refusal line in the room chat,
/// the host's in the game chat; `forming`: `UI_NET_DISCONNECTED` in the room chat).
fn line_box(key: &str) -> LineBox {
    use session::key as k;
    match key {
        k::JOIN_FULL
        | k::JOIN_BANNED
        | k::JOIN_REJECTED
        | k::JOIN_CLOSED
        | k::JOIN_DUPLICATE
        | k::BAD_DATA
        | k::BAD_TEMPLATE
        | k::JOIN_FAILED
        | k::DISCONNECTED
        | k::YOU_LEFT => LineBox::Room,
        _ => LineBox::Game,
    }
}

fn roster_of(phase: u8, slots: &[SlotInfo; 8]) -> Roster {
    Roster {
        phase,
        slots: slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.occupied())
            .map(|(i, s)| (i as u8, s.name.clone()))
            .collect(),
    }
}

impl Network {
    pub fn new(mode: NetMode) -> Network {
        Network {
            mode,
            lobby: None,
            transport: None,
            mem_driver: None,
            session: None,
            closing: Vec::new(),
            pending: LobbyUpdate::default(),
            session_lines: Vec::new(),
            roster: None,
            next_thing: FIRST_JOINER_THING,
            next_effect: FIRST_EFFECT_ID,
            chars: Default::default(),
            joiners: Joiners::default(),
            me: None,
            reading_open: false,
            pending_reading: None,
            seed: seed(),
            now: 0,
            client_world: None,
            joined_chronicle: None,
            play: ClientPlayState::default(),
            link: None,
            play_out: PlayUpdate::default(),
            ui: None,
            host_chronicle: None,
            says: Vec::new(),
            revive_own: false,
            host_entered: false,
            saved: None,
            left: None,
            options_word: 0,
        }
    }

    /// Whether this program is in a session.
    pub fn in_session(&self) -> bool {
        self.session.is_some()
    }

    /// The hosted game was hosted from a saved game.
    pub fn hosted_from_save(&self) -> bool {
        matches!(&self.session, Some(Session::Host(h)) if h.options() & vtm_game::ui::mp::option::LOADED_SAVE != 0)
    }

    /// The own player's record as the running game holds it, when a game of the session runs:
    /// the host's slot-0 player or the client's own player.
    pub(crate) fn own_record(&self) -> Option<OwnRecord> {
        let link = self.link.as_ref()?;
        let host = matches!(&self.session, Some(Session::Host(_)));
        let thing = {
            let l = link.borrow();
            match &self.session {
                Some(Session::Host(_)) => l.host.own.as_ref().map(|p| p.thing),
                Some(Session::Client(_)) => l.own.as_ref().map(|p| p.thing),
                None => None,
            }
        }?;
        Some((self.live_handle()?.player_record(thing)?, host))
    }

    /// A leave of the session that the session itself brought about since the last call (the record taken just
    /// before the game was left).
    pub(crate) fn take_left(&mut self) -> Option<Option<OwnRecord>> {
        self.left.take()
    }

    /// Notes a leave brought about by the session (host gone, kick, session lost, refused join).
    fn note_left(&mut self) {
        if self.left.is_none() {
            let rec = self.own_record();
            self.left = Some(rec);
        }
    }

    /// The UI's link to the game (the live state the host's world in play reads).
    pub fn set_ui_link(&mut self, ui: crate::live::UiLink) {
        self.ui = Some(ui);
    }

    /// The sessions run on an in-memory LAN (their joins do not block the frame).
    fn in_memory(&self) -> bool {
        matches!(
            self.mode,
            NetMode::Memory { .. } | NetMode::MemoryPeer { .. }
        )
    }

    /// The link to the running game (`crate::netplay`).
    pub fn set_link(&mut self, link: crate::netplay::NetLink) {
        self.link = Some(link);
    }

    /// The game is over for the running game: nothing more reaches it.
    fn unlink(&mut self) {
        if let Some(l) = &self.link {
            l.borrow_mut().reset();
        }
    }

    /// What the session gave the screens of play since the last call.
    pub fn take_play(&mut self) -> PlayUpdate {
        std::mem::take(&mut self.play_out)
    }

    /// A line typed into the status bar's chat line.
    pub fn play_chat(&mut self, line: &[u8]) {
        match &mut self.session {
            Some(Session::Client(c)) => c.chat(line),
            // `messages seq` §2.1: the host's line is said at once at its next update (with its world).
            Some(Session::Host(_)) => self.says.push(line.to_vec()),
            None => {}
        }
    }

    /// The multiplayer escape menu's revive button: a client's request goes to the host; the
    /// host's is handled at its next update with its world.
    pub fn revive(&mut self) {
        match &mut self.session {
            Some(Session::Client(c)) => c.revive(),
            Some(Session::Host(_)) => self.revive_own = true,
            None => {}
        }
    }

    /// The running game's live state, when the screens have one.
    pub(crate) fn live_handle(&self) -> Option<crate::live::Handle> {
        let ui = self.ui.as_ref()?;
        ui.borrow().live.clone()
    }

    /// `menus` §10.3.1: the revive button is enabled when the client's controlled character is its own player
    /// and is dead or has health 0 in the running game.
    pub fn can_revive(&self) -> bool {
        // The host's own player (slot 0) on the host, the client's own player on a client.
        let (me, controlled) = match &self.session {
            Some(Session::Client(c)) => (c.own_thing(), c.controlled()),
            Some(Session::Host(h)) => {
                let me = h.slots()[0].player.as_ref().map_or(0, |p| p.thing);
                let live = self.live_handle();
                let ctl = live.as_ref().map_or(0, |h| h.st().sys.misc.current as u32);
                (me, ctl)
            }
            None => return false,
        };
        let live = self.live_handle();
        match (me != 0 && controlled == me, live) {
            (true, Some(h)) => h
                .run(|r, i| {
                    let t = &r.world.things[r.index_of(me as vtm_script::bridge::Guid)?];
                    let dead = t.actor_flags & i.codex.actor_flag("DEAD") != 0;
                    Some(dead || t.health <= 0.0)
                })
                .flatten()
                .unwrap_or(false),
            _ => false,
        }
    }

    /// The player's requests of the running game go to the session.
    fn send_requests(&mut self) {
        // `messages seq` §9.3: the reading screen of a `0x26` opens when the location runs.
        if let Some(r) = self.pending_reading
            && let Some(h) = self.live_handle()
            && self.link.as_ref().is_some_and(|l| l.borrow().in_world)
            && h.net_client()
        {
            self.pending_reading = None;
            self.reading_open =
                h.open_reading(None, r.reader as vtm_script::bridge::Guid, &r.entry.text());
        }
        // `messages seq` §9.3: the reading screen of a `0x26` closed.
        let reading_closed = self.reading_open
            && self
                .live_handle()
                .is_none_or(|h| h.0.st.borrow().sys.story.reading.is_none());
        if reading_closed {
            self.reading_open = false;
            if let Some(Session::Client(c)) = &mut self.session {
                c.close_reading();
            }
        }
        let (Some(link), Some(Session::Client(c))) = (&self.link, &mut self.session) else {
            return;
        };
        let out = std::mem::take(&mut link.borrow_mut().out);
        for o in out {
            match o {
                crate::netplay::NetOut::Move { point, face, flags } => {
                    c.request_move(point, face, flags)
                }
                crate::netplay::NetOut::Action {
                    action,
                    target,
                    point,
                    flags,
                    attack,
                } => c.request_action(vtm_mpnet::play_msg::ActionRequest {
                    actor: 0,
                    action,
                    target,
                    face: 0,
                    point,
                    flags,
                    attack,
                }),
                crate::netplay::NetOut::Describe(id) => c.describe(id),
                crate::netplay::NetOut::Cast {
                    discipline,
                    target,
                    point,
                    scroll,
                    flags,
                } => c.request_cast(session::Cast {
                    caster: 0,
                    target,
                    scroll,
                    flags,
                    point,
                    discipline: vtm_mpnet::play_msg::Field::of(&discipline),
                }),
                crate::netplay::NetOut::Use { item, amount } => c.request_use(item, amount),
                crate::netplay::NetOut::Wear { item, place } => c.request_wear(item, place),
                crate::netplay::NetOut::CancelEffect(id) => c.cancel_effect(id),
                crate::netplay::NetOut::AdvanceOk { changed, sheet } => {
                    c.advancement_ok(&changed, sheet)
                }
                crate::netplay::NetOut::Raw { msg, guaranteed } => c.send_play(&msg, guaranteed),
            }
        }
    }

    /// The slots' names and players as the running game shows them.
    fn share_players(&mut self) {
        let (Some(link), Some(Session::Client(c))) = (&self.link, &self.session) else {
            return;
        };
        let mut l = link.borrow_mut();
        let own_slot = c.own_slot();
        // The own character for the running game (its disciplines and sheet, `session` §18.3).
        if let (Some(m), Some(t)) = (self.me.as_ref(), Some(c.own_thing()).filter(|&t| t != 0))
            && !l.characters.contains_key(&t)
        {
            l.characters.insert(t, m.clone());
        }
        for (k, s) in c.slots().iter().enumerate() {
            let Some(p) = &s.player else { continue };
            let player = crate::netplay::NetPlayer {
                slot: k as u8,
                thing: p.thing,
                template: p.template.clone(),
                name: s.name.clone(),
            };
            if own_slot == Some(k as u8) {
                l.own = Some(player.clone());
            }
            l.players.insert(p.thing, player);
        }
    }

    pub fn state(&self) -> LobbyState {
        if self.lobby.is_none() {
            return LobbyState::Closed;
        }
        match &self.session {
            Some(Session::Host(h)) if h.in_game() => LobbyState::Game {
                host: true,
                name: h.game().to_vec(),
                in_progress: h.phase() >= session::phase::STARTED,
            },
            Some(Session::Client(c)) if c.in_game() => LobbyState::Game {
                host: false,
                name: c.game().to_vec(),
                in_progress: c.phase() >= session::phase::STARTED,
            },
            _ => LobbyState::Room,
        }
    }

    /// The lobby opens: the socket bound, both lists empty, presence due at once.
    pub fn open(&mut self, name: &[u8]) {
        if self.lobby.is_some() {
            return;
        }
        let transport: Box<dyn LobbyTransport> = match &self.mode {
            NetMode::Game => match UdpLobbyTransport::game() {
                Ok(t) => Box::new(t),
                Err(e) => {
                    // §2 point 5: the port cannot be bound; the lobby shows empty and binds no other port.
                    log::warn!(
                        "lobby: UDP {LOBBY_PORT} cannot be bound ({e}); the lobby stays empty"
                    );
                    Box::new(NullTransport)
                }
            },
            NetMode::Memory { lan, dp } | NetMode::MemoryPeer { lan, dp, .. } => {
                let d = dp.machine(true);
                let port = lan.join(d.ip());
                self.mem_driver = Some(d);
                Box::new(port)
            }
            NetMode::Off => Box::new(NullTransport),
        };
        self.transport = Some(transport);
        self.lobby = Some(Lobby::new(name));
        self.pending = LobbyUpdate::default();
        self.session_lines.clear();
        self.roster = None;
    }

    /// The lobby closes: the lists forgotten, the socket closed, the session dropped. A session still closing
    /// (a game left with the lobby) keeps taking its leave steps ([`Network::closing_update`]).
    pub fn close(&mut self) {
        self.lobby = None;
        self.transport = None;
        self.mem_driver = None;
        self.session = None;
        self.roster = None;
        self.play = ClientPlayState::default();
        self.client_world = None;
        self.unlink();
    }

    fn driver(&mut self, host: bool) -> Option<Box<dyn DpDriver>> {
        match &self.mode {
            NetMode::Game => {
                // The game's fixed ports are still held by a session that is closing (its leave runs in the
                // background, Q2661, where the original waits): the new hosting or join waits until that leave is
                // out.
                self.wait_closing();
                let bind = vtm_dplay::profile::bind(Ipv4Addr::UNSPECIFIED, host);
                match vtm_dplay::io::SocketDriver::bind(bind) {
                    Ok(d) => Some(Box::new(d)),
                    Err(e) => {
                        log::warn!("multiplayer: the DirectPlay ports cannot be bound: {e}");
                        None
                    }
                }
            }
            NetMode::Memory { dp, .. } | NetMode::MemoryPeer { dp, .. } => {
                let dp = dp.clone();
                self.wait_closing();
                let d = self.mem_driver.take().unwrap_or_else(|| dp.machine(true));
                Some(Box::new(d))
            }
            NetMode::Off => None,
        }
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.seed
    }

    /// Hosts a game from a saved game: as [`Network::host`] on the save's chronicle
    /// with option bit `0x40`; the start then begins from `saved`.
    #[allow(clippy::too_many_arguments)]
    pub fn host_saved(
        &mut self,
        name: &[u8],
        password: Option<&[u8]>,
        options: u32,
        me: &MpCharacter,
        install: &Install,
        saved: vtm_formats::save::MainFile,
    ) -> bool {
        // `lan lobby` §3.2: the advert names the save's chronicle without an extension.
        let mut chronicle = saved.chronicle.file.text().to_vec();
        if chronicle.len() > 4 && chronicle[chronicle.len() - 4..].eq_ignore_ascii_case(b".nsc") {
            chronicle.truncate(chronicle.len() - 4);
        }
        let options = options | vtm_game::ui::mp::option::LOADED_SAVE;
        if !self.host(name, &chronicle, password, options, me, install) {
            return false;
        }
        self.saved = Some(std::rc::Rc::new(saved));
        true
    }

    /// Hosts a game: the DirectPlay session, then the advert.
    pub fn host(
        &mut self,
        name: &[u8],
        chronicle: &[u8],
        password: Option<&[u8]>,
        options: u32,
        me: &MpCharacter,
        install: &Install,
    ) -> bool {
        if self.lobby.is_none() || self.session.is_some() {
            return false;
        }
        // `mp screens` §8.3 step 3: the word is set from the four boxes and the password's `0x4` and keeps its
        // other bits (0 since the last session close unless an earlier hosting failed, which leaves its `0x4`);
        // `mp save` §5.1, §5.2: an engine sets `0x40` only for a game hosted from a save (given by the caller).
        {
            use vtm_game::ui::mp::option;
            let boxes = option::COOPERATIVE
                | option::TRACK_HUMANITY
                | option::STORYTELLER
                | option::AUTO_STORYTELLER;
            self.options_word = (self.options_word & !(boxes | option::LOADED_SAVE)) | options;
        }
        let options = self.options_word;
        // §9: the chronicle must load.
        if !chronicle_installed(install, chronicle) {
            return false;
        }
        let Some(driver) = self.driver(true) else {
            return false;
        };
        let seed = self.next_seed();
        let player = HostPlayer {
            name: me.name().to_vec(),
            template: me.template().to_vec(),
            thing: HOST_THING,
            actor_type: me.actor().actor_type,
            items: Vec::new(),
        };
        let host =
            match HostSession::create(driver, seed, name, password, chronicle, options, player) {
                Ok(h) => h,
                Err(e) => {
                    log::warn!("multiplayer: hosting failed: {e:?}");
                    return false;
                }
            };
        let hosted = Hosted {
            game: host.game().to_vec(),
            chronicle: host.chronicle().to_vec(),
            flags: host.options(),
            players: host.players(),
            id: host.instance_id(),
        };
        if let Some(l) = &mut self.lobby {
            l.host(hosted);
        }
        self.next_thing = FIRST_JOINER_THING;
        self.next_effect = FIRST_EFFECT_ID;
        self.chars.clear();
        self.joiners = Joiners::default();
        self.host_chronicle = read_chronicle(install, chronicle);
        self.host_entered = false;
        // `mp save` §5.2: a game created from the chronicle list starts as a new game.
        self.saved = None;
        self.says.clear();
        self.revive_own = false;
        self.roster = Some(roster_of(host.phase(), host.slots()));
        self.session = Some(Session::Host(Box::new(host)));
        true
    }

    /// The join preconditions.
    pub fn join_check(&mut self, game: usize, install: Option<&Install>) -> JoinCheck {
        let Some(g) = self.lobby.as_ref().and_then(|l| l.games().get(game)) else {
            return JoinCheck::BadProtocol;
        };
        if !g.protocol_ok() {
            return JoinCheck::BadProtocol;
        }
        if !install.is_some_and(|i| chronicle_installed(i, &g.chronicle)) {
            return JoinCheck::BadChronicle;
        }
        if g.needs_password() {
            JoinCheck::Password
        } else {
            JoinCheck::Ready
        }
    }

    /// The chronicle name a listed game's advert gives; `None` for no such game.
    pub fn game_chronicle(&self, game: usize) -> Option<Vec<u8>> {
        self.lobby
            .as_ref()
            .and_then(|l| l.games().get(game))
            .map(|g| g.chronicle.clone())
    }

    /// The join: blocks until DirectPlay's outcome (as the original's frame).
    pub fn join(
        &mut self,
        game: usize,
        password: &[u8],
        me: &MpCharacter,
    ) -> Result<(), (String, String)> {
        let bad = || {
            (
                session::key::CONNECTION_ERROR.to_string(),
                session::key::BAD_ADDR.to_string(),
            )
        };
        let Some(g) = self
            .lobby
            .as_ref()
            .and_then(|l| l.games().get(game))
            .cloned()
        else {
            return Err(bad());
        };
        if self.session.is_some() {
            return Err(bad());
        }
        let Some(driver) = self.driver(false) else {
            return Err(bad());
        };
        let (request, character) = join_request(me, &g.chronicle);
        self.joined_chronicle = Some(g.chronicle.clone());
        if let Some(l) = &self.link {
            let mut l = l.borrow_mut();
            l.reset();
            l.chronicle = g.chronicle.clone();
        }
        self.client_world = None;
        self.play = ClientPlayState::default();
        let seed = self.next_seed();
        let pw = (!password.is_empty()).then_some(password);
        let mut c = ClientSession::join(
            driver,
            seed,
            JoinTarget::profile(g.addr),
            &g.game,
            pw,
            request,
            character,
        );
        // §8 step 4: the join blocks the frame until its outcome. On an in-memory LAN the other machines run in the
        // same thread, so the join goes on in the following updates instead (its failure box comes with them).
        let mut events = Vec::new();
        if !self.in_memory() {
            let start = Instant::now();
            while c.joining() && start.elapsed() < JOIN_LIMIT {
                events.extend(c.update());
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        events.extend(c.update());
        let pending = c.joining();
        // `session` §6: a refusal by the game (a `0x3c` code other than 0) is the line in the lobby's box
        // alone; the join had an outcome, so no connection box follows (O `dupname`: no box on the joiner).
        let refused = events
            .iter()
            .any(|e| matches!(e, SessionEvent::Refused { .. }));
        self.session = Some(Session::Client(Box::new(c)));
        let mut failure = None;
        self.events(events, &mut |f| failure = Some(f));
        let in_game = matches!(self.state(), LobbyState::Game { .. });
        let outcome = join_outcome(failure, refused, pending && self.in_memory(), in_game);
        if outcome == Err(None) {
            // The outcome did not come within the limit (or the session ended at once): as any other failure.
            if let Some(s) = self.session.take() {
                self.closing.push(s);
            }
        }
        outcome.map_err(|e| e.unwrap_or_else(bad))
    }

    /// A lobby chat line.
    pub fn room_chat(&mut self, text: &[u8]) {
        if let (Some(l), Some(t)) = (&mut self.lobby, &mut self.transport) {
            l.send_chat(text, t.as_mut());
        }
    }

    /// A game chat line.
    pub fn game_chat(&mut self, text: &[u8]) {
        match &mut self.session {
            Some(Session::Host(h)) => h.chat(text),
            Some(Session::Client(c)) => c.chat(text),
            None => {}
        }
    }

    /// The leave steps of the sessions still closing (`session` §9.1, §9.5: the waits, the close, the reset of
    /// the connections); a closed one is dropped.
    fn update_closing(&mut self) {
        for s in &mut self.closing {
            let mut world = World {
                install: None,
                next_thing: &mut self.next_thing,
                next_effect: &mut self.next_effect,
                chars: &mut self.chars,
                joiners: &mut self.joiners,
            };
            let _ = match s {
                Session::Host(h) => h.update(&mut world),
                Session::Client(c) => c.update(),
            };
        }
        self.closing.retain(|s| match s {
            Session::Host(h) => !h.is_closed(),
            Session::Client(c) => !c.is_closed(),
        });
    }

    /// A frame without a lobby or play update (the lobby closed): the sessions still closing take their leave steps.
    pub fn closing_update(&mut self, now: u64) {
        if self.closing.is_empty() {
            return;
        }
        self.now = now;
        match &self.mode {
            NetMode::Memory { dp, .. } | NetMode::MemoryPeer { dp, .. } => dp.set_now(now),
            NetMode::Game | NetMode::Off => {}
        }
        self.update_closing();
    }

    /// Sessions still closing ([`Network::closing_update`]).
    pub fn closing_sessions(&self) -> usize {
        self.closing.len()
    }

    /// A session that is still closing is never cut short while the program lives (`dplay profile` §2.1 point 3, §8 point 1: deletions followed at once by the reset of the
    /// connections can be lost at the peer, Q3075): a new hosting or join, and the program's end, wait until every
    /// closing session's leave is out — its deletions, then the reset [`session::RESET_AFTER_MS`] later; at most the
    /// leave's own schedule ([`CLOSING_WAIT_MS`]: the queue check, the wait before the deletions and the reset), after
    /// which what is left is finished at once. The frames stand still meanwhile, as the original's do for its whole
    /// leave. Over the real sockets the wait is real time; on the in-memory LAN its clock is advanced.
    pub fn wait_closing(&mut self) {
        if self.closing.is_empty() {
            return;
        }
        let step = 5;
        match &self.mode {
            NetMode::Game => {
                let start = std::time::Instant::now();
                while !self.closing.is_empty()
                    && start.elapsed() < std::time::Duration::from_millis(CLOSING_WAIT_MS)
                {
                    std::thread::sleep(std::time::Duration::from_millis(step));
                    self.update_closing();
                }
            }
            NetMode::Memory { dp, .. } | NetMode::MemoryPeer { dp, .. } => {
                let dp = dp.clone();
                let t0 = dp.now();
                let mut t = t0;
                while !self.closing.is_empty() && t < t0 + CLOSING_WAIT_MS {
                    t += step;
                    dp.set_now(t);
                    self.update_closing();
                }
            }
            NetMode::Off => {}
        }
        if !self.closing.is_empty() {
            log::warn!("multiplayer: a closing session outlived its leave; finished at once");
        }
        self.finish_closing();
    }

    /// What is left of a closing session's leave is taken at once (the deletions if not yet sent, then the reset of
    /// its connections), so that none is left to the orderly close of a drop: after [`Network::wait_closing`].
    pub fn finish_closing(&mut self) {
        for s in &mut self.closing {
            match s {
                Session::Host(h) => h.finish(),
                Session::Client(c) => c.finish(),
            }
        }
        self.closing.clear();
    }

    /// Leaves the game.
    pub fn leave_game(&mut self) {
        let Some(mut s) = self.session.take() else {
            return;
        };
        match &mut s {
            Session::Host(h) if h.phase() >= session::phase::STARTED && self.link.is_some() => {
                let link = self.link.clone().expect("link");
                let live = self.ui.as_ref().and_then(|u| u.borrow().live.clone());
                let mut world = crate::nethost::HostGame {
                    forming: World {
                        install: None,
                        next_thing: &mut self.next_thing,
                        next_effect: &mut self.next_effect,
                        chars: &mut self.chars,
                        joiners: &mut self.joiners,
                    },
                    chronicle: self.host_chronicle.as_ref(),
                    live,
                    link: &link,
                };
                // `session` §27: the host's own player's `disconnected`, the game closed for every client.
                h.close_play(&mut world);
            }
            Session::Host(h) => {
                let mut world = World {
                    install: None,
                    next_thing: &mut self.next_thing,
                    next_effect: &mut self.next_effect,
                    chars: &mut self.chars,
                    joiners: &mut self.joiners,
                };
                h.close(&mut world);
            }
            Session::Client(c) => c.leave(),
        }
        self.host_entered = false;
        self.says.clear();
        self.revive_own = false;
        // `mp save` §5.2: closing the session clears the options word (the next game is a new one).
        self.saved = None;
        self.options_word = 0;
        self.closing.push(s);
        if let (Some(l), Some(t)) = (&mut self.lobby, &mut self.transport) {
            l.leave_game(t.as_mut());
        }
        self.roster = None;
        self.pending.games = Some(Vec::new());
        self.play = ClientPlayState::default();
        self.client_world = None;
        self.unlink();
    }

    /// The start.
    pub fn start(&mut self) {
        match &mut self.session {
            Some(Session::Host(h)) => h.start(),
            Some(Session::Client(c)) => c.start(),
            None => {}
        }
    }

    pub fn roster(&self) -> Option<Roster> {
        self.roster.clone()
    }

    /// The client's state of play.
    pub fn play_state(&self) -> &ClientPlayState {
        &self.play
    }

    /// The client's world model in play.
    pub fn client_world(&self) -> Option<&MirrorWorld> {
        self.client_world.as_ref()
    }

    /// The events of play into [`ClientPlayState`]; a chat line of play while the client's own state is 2 goes to the
    /// lobby's game box.
    fn play_events(&mut self, events: &[SessionEvent], text: &mut dyn FnMut(&str) -> Vec<u8>) {
        for e in events {
            match e {
                SessionEvent::Joined { .. } => {
                    if let Some(l) = &self.link {
                        l.borrow_mut().joined = true;
                    }
                }
                SessionEvent::Entered { location, entry } => {
                    self.play.location = Some((*location, *entry));
                    self.play.in_world = false;
                }
                SessionEvent::InWorld => {
                    // The scene begins once, at the first placement of an entry.
                    if !self.play.in_world {
                        self.play_out.in_world = true;
                    }
                    self.play.in_world = true;
                }
                SessionEvent::WaitPane { mode, open } => {
                    self.play.wait_pane = open.then_some(*mode);
                    self.play_out.wait = Some(open.then_some(*mode));
                }
                SessionEvent::Chat(c) => {
                    if let Some(line) = c.render(text) {
                        if c.lobby {
                            self.pending.lines.push((LineBox::Game, Line::Text(line)));
                        } else {
                            // `messages seq` §2.4: the line's UI sound event of `ui.nag` (Q2725: the event
                            // plays the file the foley data give it; an event the data lack plays nothing).
                            if let (Some(snd), Some(h)) = (c.sound(), self.live_handle()) {
                                h.ui_nag_sound(snd);
                            }
                            let rgb = c.colour().map(rgb_of);
                            self.play_out.chat.push((line.clone(), rgb));
                            self.play.chat.push((line, c.colour(), c.sound()));
                        }
                    }
                }
                SessionEvent::Log(l) => {
                    self.play_out.log.push(log_line(l, text));
                    self.play.log.push(l.clone());
                }
                SessionEvent::Reading(r) => {
                    self.play.reading = Some(*r);
                    // `messages seq` §9.3: the reading screen of the episode text, once the location the host
                    // placed the player in runs (its close sends `0x27`).
                    self.pending_reading = Some(*r);
                }
                SessionEvent::Advancement { experience } => {
                    self.play.advancement = Some(*experience);
                }
                SessionEvent::Console(l) => self.play.console.push(l.clone()),
                SessionEvent::Left => {
                    // `mp save` §6.1 item 2: the game ends for this program (host gone, kicked, lost).
                    self.note_left();
                    self.pending_reading = None;
                    self.reading_open = false;
                    self.play = ClientPlayState::default();
                    self.client_world = None;
                    self.play_out.ended = true;
                    self.unlink();
                }
                _ => {}
            }
        }
    }

    /// The session's events into the screen's update; a failure box goes to `fail` (the join's caller).
    fn events(&mut self, events: Vec<SessionEvent>, fail: &mut dyn FnMut((String, String))) {
        for e in events {
            match e {
                SessionEvent::Line(l) => {
                    let b = match &l {
                        session::Line::Text { key, .. } => line_box(key),
                        session::Line::Chat { .. } => LineBox::Game,
                    };
                    self.session_lines.push((b, l));
                }
                SessionEvent::RosterChanged | SessionEvent::Joined { .. } => {
                    self.roster = match &self.session {
                        Some(Session::Host(h)) => Some(roster_of(h.phase(), h.slots())),
                        Some(Session::Client(c)) => Some(roster_of(c.phase(), c.slots())),
                        None => None,
                    };
                    self.pending.roster = self.roster.clone();
                }
                SessionEvent::JoinFailed(f) => {
                    let (t, m) = f.box_keys();
                    fail((t.to_string(), m.to_string()));
                    if let Some(s) = self.session.take() {
                        self.closing.push(s);
                    }
                }
                SessionEvent::Refused { .. } => {
                    // §6: back in the lobby without `UI_NET_YOULEFTGAME`, the game list kept; `mp save` §6.1
                    // item 2: a refused join writes the character file.
                    self.note_left();
                    if let Some(s) = self.session.take() {
                        self.closing.push(s);
                    }
                    self.roster = None;
                }
                SessionEvent::Left => {
                    // The game is over for this side (lost, closed by the host): §7.3.
                    self.note_left();
                    self.saved = None;
                    if let Some(s) = self.session.take() {
                        self.closing.push(s);
                    }
                    if let (Some(l), Some(t)) = (&mut self.lobby, &mut self.transport) {
                        l.leave_game(t.as_mut());
                    }
                    self.roster = None;
                    self.pending.games = Some(Vec::new());
                    self.pending
                        .lines
                        .push((LineBox::Room, Line::Key(session::key::YOU_LEFT.to_string())));
                }
                SessionEvent::Started
                | SessionEvent::EnterRequested { .. }
                | SessionEvent::Message(_)
                | SessionEvent::Entered { .. }
                | SessionEvent::InWorld
                | SessionEvent::WaitPane { .. }
                | SessionEvent::Chat(_)
                | SessionEvent::Log(_)
                | SessionEvent::Reading(_)
                | SessionEvent::Advancement { .. }
                | SessionEvent::Console(_)
                | SessionEvent::FromSlot { .. } => {}
            }
        }
    }

    /// One lobby update at the lobby clock `now`.
    pub fn update(
        &mut self,
        now: u64,
        me: Option<&MpCharacter>,
        install: Option<std::rc::Rc<Install>>,
        text: &mut dyn FnMut(&str) -> Vec<u8>,
    ) -> LobbyUpdate {
        self.now = now;
        if let Some(m) = me {
            self.me = Some(m.clone());
        }
        match &self.mode {
            NetMode::Memory { dp, .. } => dp.set_now(now),
            NetMode::MemoryPeer { dp, peer, .. } => {
                dp.set_now(now);
                (peer.borrow_mut())(now);
            }
            NetMode::Game | NetMode::Off => {}
        }
        // The session first: its sends and what arrived.
        let events = match &mut self.session {
            Some(Session::Host(h))
                if h.phase() >= session::phase::STARTED && self.link.is_some() =>
            {
                // `session` part 2: the host in play, its world the running game (`crate::nethost`).
                let link = self.link.clone().expect("link");
                share_host_players(&link, h, self.next_thing, &self.joiners, self.saved.clone());
                {
                    // The players' characters for the running game: the joiners' and the host's own.
                    let mut l = link.borrow_mut();
                    let own = l.host.own.as_ref().map(|p| p.thing);
                    let mut chars = self.chars.clone();
                    if let (Some(t), Some(m)) = (own, self.me.as_ref()) {
                        chars.insert(t, m.clone());
                    }
                    l.characters = chars;
                }
                let live = self.ui.as_ref().and_then(|u| u.borrow().live.clone());
                // The foley sounds of client players made in an earlier update, read once this update has sent what
                // that update queued (the entry's answer; `crate::live::Handle::net_late_foley`).
                let late_foley = live
                    .as_ref()
                    .map(|h| std::mem::take(&mut *h.0.net_deferred_foley.borrow_mut()))
                    .unwrap_or_default();
                // One id counter: a player joining the running game takes an id above the
                // world's, and the world's next id lies above the players'.
                if let Some(h) = &live {
                    let next = h.0.st.borrow().next_guid.max(0) as u32;
                    self.next_thing = self.next_thing.max(next);
                }
                let mut world = crate::nethost::HostGame {
                    forming: World {
                        install: install.as_deref(),
                        next_thing: &mut self.next_thing,
                        next_effect: &mut self.next_effect,
                        chars: &mut self.chars,
                        joiners: &mut self.joiners,
                    },
                    chronicle: self.host_chronicle.as_ref(),
                    live,
                    link: &link,
                };
                let jumps = std::mem::take(&mut link.borrow_mut().host.jumps);
                for (l, e) in jumps {
                    h.jump(l, e, &mut world);
                }
                // `scripts` §5.3: a script's `TakeExit` or `PlayerJump` moves one player.
                let travels = std::mem::take(&mut link.borrow_mut().host.travels);
                for (k, rec) in travels {
                    h.travel(k, rec, &mut world);
                }
                // `storyteller` §4, §11, §13: the storyteller's work for the session.
                let st_cmds = std::mem::take(&mut link.borrow_mut().host.st.cmds);
                for c in st_cmds {
                    use crate::netplay::StCmd;
                    match c {
                        StCmd::Pause(on) => h.pause(on),
                        StCmd::GameLock(on) => h.set_game_lock(on),
                        StCmd::CommLock(on) => h.set_comms_lock(on),
                        StCmd::AutoSt(on) => h.set_auto_storyteller(on),
                        StCmd::Kick(k) => h.kick(usize::from(k), &mut world),
                        StCmd::Travel { slot, location } => h.travel(
                            slot,
                            session::PlaceRecord::entrance(location, 0),
                            &mut world,
                        ),
                        StCmd::JumpAll(l) => h.jump(l, 0, &mut world),
                    }
                }
                link.borrow_mut().host.options = h.options();
                for line in std::mem::take(&mut self.says) {
                    h.say(&line, &mut world);
                }
                if std::mem::take(&mut self.revive_own) {
                    h.revive_own(&mut world);
                }
                let ev = h.update_play(&mut world);
                drop(world);
                link.borrow_mut().host.targets = h.travel_targets();
                if let Some(h) = self.ui.as_ref().and_then(|u| u.borrow().live.clone()) {
                    h.net_late_foley(late_foley);
                }
                if let Some(h) = self.ui.as_ref().and_then(|u| u.borrow().live.clone()) {
                    {
                        let mut st = h.0.st.borrow_mut();
                        if st.chron.is_some() {
                            st.next_guid = st.next_guid.max(self.next_thing as i32);
                        }
                    }
                    // `messages seq` §2.4 on the host's own side: a delivered line's known speaker in the
                    // host's world plays its emote's gesture, or the talk motion when it does not walk.
                    for e in &ev {
                        if let SessionEvent::Chat(c) = e
                            && !c.lobby
                            && c.name.is_some()
                        {
                            // In the world of the speaker (another live location's included).
                            let (h2, sp, mo) = (h.clone(), c.speaker, c.motion());
                            if h.with_world_of(sp as vtm_script::bridge::Guid, || {
                                crate::nethost::chat_motion(&h2, sp, mo)
                            })
                            .is_none()
                            {
                                crate::nethost::chat_motion(&h, sp, mo);
                            }
                        }
                    }
                }
                for e in h.take_host_events() {
                    if let HostEvent::Note { kind, .. } = &e
                        && let Some(line) = e.render(text)
                    {
                        self.play_out.chat.push((line, Some(rgb_of(kind.colour()))));
                    }
                    // `storyteller` §4, §13: the storyteller's pause and lock lines in the host's message log.
                    if let HostEvent::Status(key) = &e
                        && let Some(h) = self.ui.as_ref().and_then(|u| u.borrow().live.clone())
                    {
                        h.st_log_key(key.as_bytes(), None);
                    }
                }
                if let Some(l) = &mut self.lobby {
                    l.set_players(h.players());
                }
                // §17 item 1: the host's first entry is queued: the lobby closes and the location begins.
                let entering = {
                    let l = link.borrow();
                    !l.in_world
                        && l.host
                            .cmds
                            .iter()
                            .any(|c| matches!(c, crate::netplay::HostCmd::Enter { .. }))
                };
                if entering && !self.host_entered {
                    self.host_entered = true;
                    self.play_out.in_world = true;
                }
                ev
            }
            Some(Session::Host(h)) => {
                let mut world = World {
                    install: install.as_deref(),
                    next_thing: &mut self.next_thing,
                    next_effect: &mut self.next_effect,
                    chars: &mut self.chars,
                    joiners: &mut self.joiners,
                };
                let ev = h.update(&mut world);
                if let Some(l) = &mut self.lobby {
                    l.set_players(h.players());
                }
                ev
            }
            Some(Session::Client(c)) => {
                if self.client_world.is_none()
                    && let (Some(i), Some(ch)) = (install.clone(), self.joined_chronicle.as_ref())
                {
                    self.client_world = InstallScenes::open(i, ch).map(MirrorWorld::new);
                    // A join that blocked the frame (the game's sockets) was carried out with no world: the slots'
                    // players its reply and roster named are given to the new world model now, as an update with
                    // the world would have given them.
                    if let Some(w) = self.client_world.as_mut() {
                        use vtm_mpnet::session::ClientWorld;
                        let own = c.own_slot();
                        for (k, s) in c.slots().iter().enumerate() {
                            if let Some(p) = &s.player {
                                w.add_player(k as u8, p.thing, &p.template, own == Some(k as u8));
                            }
                        }
                    }
                }
                match (self.client_world.as_mut(), &self.link) {
                    (Some(w), Some(link)) => {
                        let own = c.own_thing();
                        let mut tee = crate::netplay::TeeWorld {
                            mirror: w,
                            link,
                            own,
                        };
                        c.update_with(&mut tee)
                    }
                    (Some(w), None) => c.update_with(w),
                    (None, _) => c.update(),
                }
            }
            None => Vec::new(),
        };
        self.play_events(&events, text);
        self.share_players();
        self.send_requests();
        let mut boxes = Vec::new();
        self.events(events, &mut |b| boxes.push(b));
        self.update_closing();
        let mut u = std::mem::take(&mut self.pending);
        let lines: Vec<(LineBox, Line)> = std::mem::take(&mut self.session_lines)
            .into_iter()
            .map(|(b, l)| (b, Line::Text(l.render(text))))
            .collect();
        // The session's lines come before the lines queued by the screen's own actions of this frame.
        let own = std::mem::replace(&mut u.lines, lines);
        u.lines.extend(own);
        u.boxes.extend(boxes);
        let (Some(l), Some(t)) = (&mut self.lobby, &mut self.transport) else {
            return u;
        };
        let lu = l.update(now, t.as_mut());
        if lu.people_changed {
            u.people = Some(l.people().iter().map(|p| p.name.clone()).collect());
        }
        if lu.games_changed || u.games.is_some() {
            u.games = Some(
                l.games()
                    .iter()
                    .map(|g| GameRow {
                        key: u64::from(u32::from(g.addr)),
                        name: g.game.clone(),
                        players: g.players,
                        chronicle: text(&String::from_utf8_lossy(&g.chronicle)),
                        options: g.flags,
                    })
                    .collect(),
            );
        }
        for c in lu.chat {
            u.lines.push((LineBox::Room, Line::Text(c)));
        }
        u
    }
}

/// An 0xRRGGBB colour as its three bytes.
fn rgb_of(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// A message-log line of play as shown: its text and colour.
fn log_line(
    l: &session::LogLine,
    text: &mut dyn FnMut(&str) -> Vec<u8>,
) -> (Vec<u8>, Option<[u8; 3]>) {
    use session::LogLine as L;
    use vtm_game::services::codex::{fill_placeholders, log_format};
    let key = |k: &[u8], text: &mut dyn FnMut(&str) -> Vec<u8>| text(&String::from_utf8_lossy(k));
    match l {
        L::Key { key: k, colour } => (key(k, text), Some(rgb_of(*colour))),
        // `messages seq` §3.3: the text with the `%` rule of a message-log line.
        L::Text { text: t, colour } => (log_format(t), Some(rgb_of(*colour))),
        // §3.4: `FormatNLS(key, tokens)` in the receiver's own language (`natives codex` §10: each `%x` of the
        // key's text filled from the tokens, a lower-case identifier's value looked up as a key), then as a log line.
        L::Format {
            key: k,
            tokens,
            colour,
        } => {
            let found = key(k, text);
            let text = std::cell::RefCell::new(text);
            let filled = fill_placeholders(&found, tokens, |v| {
                (text.borrow_mut())(&String::from_utf8_lossy(v))
            });
            (log_format(&filled), Some(rgb_of(*colour)))
        }
        L::PingReply { ms } => (session::LogLine::ping_text(*ms), None),
        L::Named { name, key: k } => {
            let mut v = name.clone();
            v.push(b' ');
            v.extend(text(k));
            (v, None)
        }
    }
}

/// The join request of a character for a game of `chronicle`, and what the joiner sends after
/// its acceptance: its disciplines in the actor's order.
pub fn join_request(me: &MpCharacter, chronicle: &[u8]) -> (JoinRequest, ClientCharacter) {
    let f = me.join_fields(None);
    let request = JoinRequest {
        template: f.template,
        name: f.name,
        clan: f.clan,
        chronicle: chronicle.to_vec(),
        flags: f.flags,
        flags2: f.flags2,
        stats: f.base_stats_wire,
        max_health: f.max_health,
        health: f.health,
        money: f.money,
        experience: f.experience,
        total_experience: f.total_experience,
        actor_type: f.actor_type,
    };
    let character = ClientCharacter {
        disciplines: me
            .actor()
            .disciplines
            .iter()
            .map(|d| DisciplineEntry {
                name: d.name.text().to_vec(),
                level: d.level.clamp(-1, 5) as i8,
            })
            .collect(),
        items: Vec::new(),
    };
    (request, character)
}

/// The sheet a client sends at its advancement screen's OK: the character's stats 13, 11, 1, 4,
/// 12, 3, 2, 0, 5, its experience to spend (`experience` when the host sent one, `0x37` / `0x36`) and total, stat 10,
/// the maximum health, the actor type and the generation (stat 9) as an integer.
pub fn sheet_out(me: &MpCharacter, experience: Option<u32>) -> vtm_mpnet::play_msg::SheetOut {
    let f = me.join_fields(None);
    let stat = |n: u8| {
        vtm_game::mp::character::WIRE_STAT_ORDER
            .iter()
            .position(|&s| s == usize::from(n))
            .map_or(0.0, |i| f.base_stats_wire[i])
    };
    let mut stats = [0f32; 9];
    for (v, n) in stats.iter_mut().zip(vtm_mpnet::play_msg::SHEET_OUT_STATS) {
        *v = stat(n);
    }
    vtm_mpnet::play_msg::SheetOut {
        stats,
        experience: experience.unwrap_or(f.experience),
        total_experience: f.total_experience,
        stat10: stat(10),
        max_health: f.max_health,
        actor_type: f.actor_type,
        generation: stat(9) as u8,
    }
}

/// The scenes of a chronicle's locations from the install: the record counts of a
/// location's level scene and of the location scene the location message names, for a
/// client's world model ([`vtm_mpnet::mirror::MirrorWorld`]).
pub struct InstallScenes {
    install: std::rc::Rc<Install>,
    chronicle: vtm_formats::chronicle::Chronicle,
}

impl InstallScenes {
    /// The chronicle `Chronicles\<name>.nsc` of the install; `None` when it does not load.
    pub fn open(install: std::rc::Rc<Install>, name: &[u8]) -> Option<InstallScenes> {
        let mut file = name.to_vec();
        if !file.to_ascii_lowercase().ends_with(b".nsc") {
            file.extend_from_slice(b".nsc");
        }
        let mut o = install.res.open_resource(
            &install.fs,
            &vtm_formats::archive::Resource::Chronicle(&file),
        )?;
        let lines = vtm_formats::text::read_lines_max(&mut o.stream, 510);
        let chronicle = vtm_formats::chronicle::Chronicle::parse(&lines).ok()?;
        Some(InstallScenes { install, chronicle })
    }

    /// The chronicle's locations: (name, level, scene).
    pub fn locations(&self) -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
        self.chronicle
            .locations
            .iter()
            .map(|l| (l.name.clone(), l.level.clone(), l.scene.clone()))
            .collect()
    }

    fn count(&self, r: &vtm_formats::archive::Resource<'_>) -> usize {
        vtm_formats::ent::read_resource(&self.install.fs, &self.install.res, r)
            .and_then(|f| vtm_formats::world::nsd::parse(&f.content).ok())
            .map_or(0, |s| s.things.len())
    }
}

impl vtm_mpnet::mirror::SceneSource for InstallScenes {
    fn records(&mut self, location: u32, scene: &[u8]) -> Option<(usize, usize)> {
        let l = self.chronicle.locations.get(location as usize)?;
        let level = self.count(&vtm_formats::archive::Resource::SceneOfLevel(&l.level));
        let none = scene.is_empty() || scene.eq_ignore_ascii_case(b"null");
        let loc = if none {
            0
        } else {
            self.count(&vtm_formats::archive::Resource::Scene(scene))
        };
        Some((level, loc))
    }
}

/// The chronicle `Chronicles\<name>.nsc` of the install; `None` when it does not load.
fn read_chronicle(install: &Install, name: &[u8]) -> Option<vtm_formats::chronicle::Chronicle> {
    let mut file = name.to_vec();
    if !file.to_ascii_lowercase().ends_with(b".nsc") {
        file.extend_from_slice(b".nsc");
    }
    let mut o = install.res.open_resource(
        &install.fs,
        &vtm_formats::archive::Resource::Chronicle(&file),
    )?;
    let lines = vtm_formats::text::read_lines_max(&mut o.stream, 510);
    vtm_formats::chronicle::Chronicle::parse(&lines).ok()
}

/// The host in play shares its slots' players with the game (`crate::netplay::HostLink`): its own (slot 0) and every
/// client slot's; the first entry makes the link active.
fn share_host_players(
    link: &crate::netplay::NetLink,
    h: &HostSession,
    next_thing: u32,
    joiners: &Joiners,
    saved: Option<std::rc::Rc<vtm_formats::save::MainFile>>,
) {
    let mut l = link.borrow_mut();
    l.host.options = h.options();
    // The joiners' money (from their join requests; later changes are the game's) and their carried items.
    for (&t, &m) in &joiners.money {
        l.host.money.entry(t).or_insert(m);
    }
    for (&t, items) in &joiners.carried {
        let known = l.host.carried.entry(t).or_default();
        for it in items {
            if !known.iter().any(|k| k.0 == it.0) {
                known.push(it.clone());
            }
        }
    }
    if !l.host.active {
        l.host.active = true;
        l.host.chronicle = h.chronicle().to_vec();
        l.host.first_id = next_thing.max(HOST_SCENE_BASE);
        // `mp save` §5.2: the start of a game hosted from a save begins from it.
        l.host.saved = saved;
    }
    let mut players = std::collections::BTreeMap::new();
    for (k, s) in h.slots().iter().enumerate() {
        let Some(p) = &s.player else { continue };
        let player = crate::netplay::NetPlayer {
            slot: k as u8,
            thing: p.thing,
            template: p.template.clone(),
            name: s.name.clone(),
        };
        if k == 0 {
            l.host.own = Some(player);
        } else {
            players.insert(p.thing, player);
        }
    }
    l.host.players = players;
}

/// Whether the chronicle `Chronicles\<name>.nsc` loads.
fn chronicle_installed(install: &Install, name: &[u8]) -> bool {
    let mut file = name.to_vec();
    if !file.to_ascii_lowercase().ends_with(b".nsc") {
        file.extend_from_slice(b".nsc");
    }
    install
        .res
        .open_resource(
            &install.fs,
            &vtm_formats::archive::Resource::Chronicle(&file),
        )
        .is_some()
}

/// The address of an in-memory machine as a lobby source (tests).
pub fn mem_addr(i: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(10, 77, 0, i), LOBBY_PORT)
}

/// What a join that has returned shows: the box of a
/// DirectPlay failure; nothing for a refusal by the game (its line is in the lobby's box), for a join still going on
/// over an in-memory LAN, or for a joined game; otherwise (no outcome within the limit) the connection box,
/// `Err(None)`.
type JoinOutcome = Result<(), Option<(String, String)>>;

fn join_outcome(
    failure: Option<(String, String)>,
    refused: bool,
    pending_in_memory: bool,
    in_game: bool,
) -> JoinOutcome {
    match failure {
        Some(e) => Err(Some(e)),
        None if refused || pending_in_memory || in_game => Ok(()),
        None => Err(None),
    }
}
