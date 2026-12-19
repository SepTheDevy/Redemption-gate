//! The link between a joined client's session and the running game (`session` part 2,
//! `sync model`, `messages thing`): what the host describes reaches the game's world, and what
//! the player does in the world goes to the host as a request.
//!
//! The session runs in the UI's update (the lobby screen's update, then the play update of the status bar,
//! `mp screens` §5.7), the world in the game's frame. The session's world calls ([`ClientWorld`]) are kept in
//! the client's world model ([`MirrorWorld`]: ids, places, scene records) and queued here as [`NetCmd`]s in their
//! order; the game carries them out in its frame ([`crate::game`]'s network client): the location load with the two
//! id bases at the location message, the snapshot, the placement, then every later thing message. The player's
//! requests go the other way as [`NetOut`]s.
//!
//! With no session nothing is queued and nothing reads the link: single player is untouched.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use vtm_mpnet::mirror::MirrorWorld;
use vtm_mpnet::packet::Msg;
use vtm_mpnet::play_msg::{Location, Placement, SceneIds, Wear};
use vtm_mpnet::session::ClientWorld;

/// A slot's player as the session knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetPlayer {
    pub slot: u8,
    /// The player's thing id (the host's).
    pub thing: u32,
    /// Its template.
    pub template: Vec<u8>,
    /// The slot's name (the multiplayer name, `session` §7.2).
    pub name: Vec<u8>,
}

/// One world call of the session, in the order it was made.
#[derive(Clone, Debug, PartialEq)]
pub enum NetCmd {
    /// The location message for the own slot: load the location with the two id bases, take
    /// every player out of it and delete its spawned things. `players`: every slot's player.
    Enter {
        location: Location,
        players: Vec<u32>,
    },
    /// The location message for another slot, or a slot freed: that player leaves the client's world.
    Drop(u32),
    /// A player placed; `own`: the client's own player (the scene begins).
    Place { placement: Placement, own: bool },
    /// The scene ids of the current location.
    SceneIds(SceneIds),
    /// A thing message of play.
    Msg(Msg),
    /// A chat speaker's motion: an emote's gesture or the talk motion.
    Motion { speaker: u32, motion: Option<u32> },
}

/// A request of the player in the world, for the session.
#[derive(Clone, Debug, PartialEq)]
pub enum NetOut {
    /// A click on the floor: the point and the face key under it.
    Move {
        point: [f32; 3],
        face: Option<u32>,
        flags: u32,
    },
    /// Another action request (`0x1e`): action number, target, point, flags, the attack fields of action 2.
    Action {
        action: u32,
        target: u32,
        point: [f32; 3],
        flags: u32,
        attack: Option<(u8, u32)>,
    },
    /// The describe request `0x12` for an id an item message named that the client does not hold.
    Describe(u32),
    /// The cast request `0x18`: the discipline's name (empty: the current one).
    Cast {
        discipline: Vec<u8>,
        target: u32,
        point: [f32; 3],
        scroll: u32,
        flags: u32,
    },
    /// The use request `0x17` of an item of the own player.
    Use { item: u32, amount: u32 },
    /// The wear request `0x13`.
    Wear { item: u32, place: u32 },
    /// The cancel request `0x1a` of an own effect.
    CancelEffect(u32),
    /// The advancement screen's OK: the changed disciplines, then the sheet.
    AdvanceOk {
        changed: Vec<vtm_mpnet::msg::DisciplineEntry>,
        sheet: vtm_mpnet::play_msg::SheetOut,
    },
    /// Any other message of play to the host (the conversation progress `0x30`, the trade `0x43`, the path end `0x2d`,
    /// the take-off, swap, stash and money requests), guaranteed or not.
    Raw { msg: Msg, guaranteed: bool },
}

/// What the game and the session share while a joined client plays.
#[derive(Default)]
pub struct NetPlay {
    /// A session is joined: the game is a client of a network game.
    pub joined: bool,
    /// The joined game's chronicle (the advert's name, `lan lobby` §8).
    pub chronicle: Vec<u8>,
    /// The own slot and player (from the join reply).
    pub own: Option<NetPlayer>,
    /// Every slot's player, by thing id.
    pub players: BTreeMap<u32, NetPlayer>,
    /// The session's world calls not yet carried out by the game.
    pub cmds: VecDeque<NetCmd>,
    /// The player's requests not yet sent.
    pub out: Vec<NetOut>,
    /// The game has a location of the network game running (the scene began at the own placement).
    pub in_world: bool,
    /// The host's side.
    pub host: HostLink,
    /// The players' characters by thing id (their disciplines and sheet when their thing is made in the running game):
    /// on the host every player's, on a client its own.
    pub characters: BTreeMap<u32, vtm_game::mp::MpCharacter>,
    /// A client plays a conversation the host started on it: its progress goes to the host.
    pub remote_conversation: bool,
    /// A client's trade screen of a shop the host opened: the keeper, the shop's flags word
    /// and handle of `0x42`, the offers bought and the items sold waiting for the host's answer.
    pub remote_shop: Option<RemoteShop>,
    /// A client plays a camera path the host sent: the handle to report at its end.
    pub remote_path: Option<u32>,
    /// A client's party money: written only by the state of a
    /// player that carries `THING_AF_PARTY` (the host's own player's); 0 until one comes. It is the money the
    /// neutral dump shows while the client plays.
    pub party_money: u32,
    /// A client: the own money of each player whose state came without the party mark. The own player's is
    /// also the money the client's player pays and drops with (`items` §6: without the mark it is not a party
    /// player character on the client), kept in the item system.
    pub player_money: BTreeMap<u32, u32>,
}

/// A shop the host opened on a client.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteShop {
    pub keeper: u32,
    pub flags: u32,
    pub handle: u32,
}

/// Work the host's session asks of the running game (carried out in the game's frame).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostCmd {
    /// `session` §17 item 1, §19 step 4: the host's own player enters (location, entry) as in single player
    /// (the first entry loads the hosted chronicle).
    /// `teleport`, `end`: the teleport and its end with entry −2 (a teleport used by the host's own player,
    /// `session` §19).
    Enter {
        location: u32,
        entry: i32,
        teleport: u32,
        end: u8,
    },
    /// §19 step 2, §20: a location made resident on the host without its own player entering it.
    Build(u32),
}

/// What the host's session and the running game share while the host plays: the game's
/// work queued by the session, and the game's messages for the clients (the walks, creations and removals of
/// `sync model` §5.4, §7 that the game's frame finds), with the ids of what the clients were told.
#[derive(Default)]
pub struct HostLink {
    /// The host's game is in play (after its Start, `session` §17).
    pub active: bool,
    /// The hosted game's options word.
    pub options: u32,
    /// The hosted chronicle (the advert's name).
    pub chronicle: Vec<u8>,
    /// The saved game a game hosted from a save starts from, until the host's first entry.
    pub saved: Option<std::rc::Rc<vtm_formats::save::MainFile>>,
    /// The first id the host's counter may give in play (above the forming game's player ids).
    pub first_id: u32,
    /// The host's own player (slot 0).
    pub own: Option<NetPlayer>,
    /// Every client slot's player, by thing id (for their placement in the host's world).
    pub players: BTreeMap<u32, NetPlayer>,
    /// The session's work for the game, in order.
    pub cmds: VecDeque<HostCmd>,
    /// The game's messages for the session's recipient sets, in order.
    pub out: Vec<vtm_mpnet::session::Out>,
    /// The scripts' location requests of the host's world for the session:
    /// location and entry.
    pub jumps: Vec<(u32, i32)>,
    /// The scripts' requests to move one player (`scripts` §5.3 `TakeExit`, `PlayerJump`; a teleport,
    /// `session` §19): slot and place record.
    pub travels: Vec<(u8, vtm_mpnet::session::PlaceRecord)>,
    /// The locations a client slot's player is on its way to (the session's place records of the slots in state 3 or
    /// 5), kept resident and not freed by the residency limit.
    pub targets: std::collections::BTreeSet<u32>,
    /// The id bases each location was built with.
    pub bases: BTreeMap<u32, (u32, u32)>,
    /// The location the host's own player is on its way to (its entry queued, not yet carried out).
    pub entering: Option<u32>,
    /// The walk leg last sent for each thing: its target point and speed.
    pub walks: BTreeMap<u32, ([f32; 3], f32)>,
    /// The ids of each live location's things the clients know of (its scene things and those created since), for
    /// the creations and removals of `sync model` §3 point 1; none for a location until its first frame as a
    /// live location (or its first placement of a client player).
    pub known: BTreeMap<u32, std::collections::BTreeSet<u32>>,
    /// What each player held at the last frame: item id → place bits.
    pub inv: BTreeMap<u32, BTreeMap<u32, u32>>,
    /// The state `0x04` of each thing of each live location (by location) as last seen, and the things whose
    /// state has changed since their location was built (`THING_FLAG_EVERMODIFIED`: the snapshot's state rows, §6).
    pub states: BTreeMap<u32, BTreeMap<u32, vtm_mpnet::play_msg::State>>,
    pub ever: std::collections::BTreeSet<u32>,
    /// The vitals `0x06` of each client player and feeding victim as last seen: blood,
    /// mana, frenzy, health.
    pub vitals: BTreeMap<u32, [f32; 4]>,
    /// The money of each client slot's player.
    pub money: BTreeMap<u32, u32>,
    /// The items a joiner announced with `0x34`, made when its player is made: holder →
    /// (host id, template, place).
    pub carried: BTreeMap<u32, Vec<(u32, Vec<u8>, u32)>>,
    /// Each client slot's running conversation: owner instance, flags, starter, npc.
    pub conversations: BTreeMap<u8, crate::netplay::NetConversation>,
    /// Each client slot's open shop: the keeper and the shop's owner instance.
    pub shops: BTreeMap<u8, (u32, u32)>,
    /// The script instance a camera path sent to a client slot reports to.
    pub paths: BTreeMap<u8, u32>,
    /// The two shot targets the host holds for each client slot's camera.
    pub shot_targets: BTreeMap<u8, (u32, u32)>,
    /// The storyteller: its mode, selection, possession and viewer, and its work for the
    /// session.
    pub st: StState,
}

/// The storyteller's state on the host.
#[derive(Clone, Debug, Default)]
pub struct StState {
    /// Storyteller mode (`statusBarST` shown, §1).
    pub mode: bool,
    /// The selected thing, by id.
    pub selected: Option<u32>,
    /// The controlled character when it is not the host's own player (a possession, the viewer; §5).
    pub controlled: Option<u32>,
    /// The viewer actor, while it stands in the world.
    pub viewer: Option<u32>,
    /// The actor the camera follows as the storyteller set it (the world's possession viewer), when set by it.
    pub camera: Option<i32>,
    /// Bumped at every change the storyteller's lists show.
    pub generation: u64,
    /// The game is paused.
    pub paused: bool,
    /// The game time since the game's start, and the game clock last seen.
    pub elapsed_ms: u64,
    pub last_ms: Option<i64>,
    /// The tools' work for the session (pause, locks, kick, travels), in order.
    pub cmds: Vec<StCmd>,
}

/// A storyteller tool's work the session carries out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StCmd {
    Pause(bool),
    GameLock(bool),
    CommLock(bool),
    AutoSt(bool),
    Kick(u8),
    /// The location pane's Load of a slot's player: the travel of that slot to (location, entry 0).
    Travel {
        slot: u8,
        location: u32,
    },
    /// Jump all.
    JumpAll(u32),
}

/// A client player's conversation that the host keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetConversation {
    pub name: Vec<u8>,
    pub file: Vec<u8>,
    pub owner: u32,
    pub flags: i32,
    pub starter: u32,
    pub npc: u32,
}

impl HostLink {
    /// A client slot's player (not the host's own).
    pub fn client_player(&self, thing: u32) -> Option<&NetPlayer> {
        self.players.get(&thing)
    }
}

impl NetPlay {
    /// The game is a client of a network game.
    pub fn client(&self) -> bool {
        self.joined
    }

    /// The game is the host of a network game in play.
    pub fn hosting(&self) -> bool {
        self.host.active
    }

    /// The player of a thing id.
    pub fn player(&self, thing: u32) -> Option<&NetPlayer> {
        self.players.get(&thing)
    }

    /// Forgets the game (left, lost, closed): nothing more is carried out.
    pub fn reset(&mut self) {
        *self = NetPlay::default();
    }
}

/// The shared link (one per run; the game's live state and the multiplayer state hold it).
pub type NetLink = Rc<RefCell<NetPlay>>;

/// Whether a network game's client raises a callback (`scripts` §3.2: the rows marked "–" are the host's alone;
/// the client learns their outcomes from the host's messages). `beginscene`, the location save and the scripts'
/// location requests are kept out by the game's network client itself.
pub fn client_event(cb: vtm_script::events::Callback) -> bool {
    use vtm_script::events::Callback as C;
    !matches!(
        cb,
        C::Clicked
            | C::Worn
            | C::Unworn
            | C::Used
            | C::CastThing
            | C::CastSelf
            | C::CastGround
            | C::ActorCast
            | C::Entered
            | C::Exited
            | C::Touched
            | C::ConvEnded
            | C::ConvReached
            | C::ConvChosen
            | C::BeginScene
            | C::Awaken
            | C::Save
            | C::Restore
            | C::Restored
            | C::Advance
            | C::Hit
            | C::TextEnded
            | C::VideoEnded
            | C::CanUse
            | C::Joined
            | C::BuySellQuery
    )
}

/// The client's world during a session update: the model keeps what the host described (ids, places, scene records,
/// the answers the session reads back), and every call is queued for the game.
pub struct TeeWorld<'a> {
    pub mirror: &'a mut MirrorWorld,
    pub link: &'a NetLink,
    /// The own player's thing id.
    pub own: u32,
}

impl TeeWorld<'_> {
    fn push(&self, c: NetCmd) {
        self.link.borrow_mut().cmds.push_back(c);
    }
}

impl ClientWorld for TeeWorld<'_> {
    fn add_player(&mut self, slot: u8, thing: u32, template: &[u8], own: bool) {
        self.mirror.add_player(slot, thing, template, own);
        let mut l = self.link.borrow_mut();
        let name = l
            .players
            .get(&thing)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let p = NetPlayer {
            slot,
            thing,
            template: template.to_vec(),
            name,
        };
        if own {
            l.own = Some(p.clone());
            self.own = thing;
        }
        l.players.insert(thing, p);
    }

    fn enter_location(&mut self, l: &Location, players: &[u32]) {
        self.mirror.enter_location(l, players);
        self.push(NetCmd::Enter {
            location: *l,
            players: players.to_vec(),
        });
    }

    fn drop_player(&mut self, thing: u32) {
        self.mirror.drop_player(thing);
        self.push(NetCmd::Drop(thing));
    }

    fn place_player(&mut self, p: &Placement) -> bool {
        let placed = self.mirror.place_player(p);
        if placed {
            let own = self
                .link
                .borrow()
                .own
                .as_ref()
                .is_some_and(|o| o.thing == p.thing);
            self.push(NetCmd::Place { placement: *p, own });
        }
        placed
    }

    fn scene_ids(&mut self, s: &SceneIds) {
        self.mirror.scene_ids(s);
        self.push(NetCmd::SceneIds(s.clone()));
    }

    fn apply(&mut self, m: &Msg) {
        self.mirror.apply(m);
        self.push(NetCmd::Msg(m.clone()));
    }

    fn character_name(&mut self, thing: u32) -> Option<Vec<u8>> {
        self.mirror.character_name(thing)
    }

    fn worn_items(&mut self, own: u32) -> Vec<Wear> {
        self.mirror.worn_items(own)
    }

    fn chat_motion(&mut self, speaker: u32, motion: Option<u32>) {
        self.mirror.chat_motion(speaker, motion);
        self.push(NetCmd::Motion { speaker, motion });
    }
}
