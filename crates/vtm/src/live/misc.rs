//! The services behind the `CodexPlayer`, `CodexSound`, `CodexQuest`, `CodexProjectile`, `CodexCollision`,
//! `CodexItem` and `CodexProp` natives over the live state (`vtm_game::services::misc`,
//! `natives misc`).

use std::collections::HashMap;

use vtm_formats::archive::request::Resource;
use vtm_formats::story_text::{Overflow, PIECE_510, stream_pieces};
use vtm_game::rpg::quest::{QuestHost, QuestSystem};
use vtm_game::services::misc::*;
use vtm_game::sim::collide::{Body, overlap, sector_order};
use vtm_game::world::orient;
use vtm_script::bridge::{Guid, InstanceId};

use super::Handle;

/// Script-only state of this group's systems.
#[derive(Default)]
pub struct MiscState {
    pub next_tag: i32,
    /// The name of the sound the last lookup found (the start that follows plays it).
    pub pending_name: String,
    /// The quest log and journal. Taken out while it runs ([`Handle::with_quests`]).
    pub quest: QuestSystem,
    /// Counts journal refreshes (the quest pane shows the log anew when it changes).
    pub journal_serial: u64,
    /// The current player when it is not the party's first member; 0 = the first member.
    pub current: Guid,
    /// A humanity end request was made in this frame: carried
    /// out at the end of the frame, once however many actors reached 0.
    pub humanity_end: bool,
    /// The viewer position last given to the sound listener (the frame's sound update, `load` rev 17 §10):
    /// the place of the scripts' range test.
    pub listener_pos: Option<Vec3>,
    /// An end notice (party dead or humanity lost) stands.
    pub end_notice: bool,
    /// Discipline instances that are new: created at level −1 and not yet listed by the
    /// discipline pane, (actor, catalogue name), oldest first.
    pub new_disc: Vec<(Guid, String)>,
    /// The new marks of the player the advancement screen began to show (restored by its reset).
    pub new_disc_snapshot: Vec<(Guid, String)>,
    /// Display names set by `SetPlayerName`.
    pub names: HashMap<Guid, String>,
    /// Group level bytes per player, indexed by group position.
    pub group_levels: HashMap<Guid, [u8; MAX_GROUPS]>,
    /// Experience (available, total) of players without the world's character record.
    pub xp: HashMap<Guid, (i64, i64)>,
    /// Prop flag words.
    pub prop_flags: HashMap<Guid, i32>,
    /// Sphere queries by handle.
    pub queries: Vec<Option<Query>>,
    /// The music and ambient levels and names as set by scripts, for the location start they were set in.
    pub loops: [LoopState; 2],
}

/// At most this many discipline groups.
pub const MAX_GROUPS: usize = 31;

/// A script voice line's subtitle shows for its duration plus this many ms (natives_misc §4.6 rule 3).
const VOICE_SUBTITLE_TAIL_MS: i64 = 1250;

/// Sphere query handles.
const MAX_QUERIES: usize = 128;
/// At most this many results of one sphere query.
const MAX_RESULTS: usize = 256;

/// One sphere query.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// Excluded thing categories, by bit.
    pub ignored: u32,
    pub results: Vec<Guid>,
}

/// A music or ambient loop as scripts changed it.
#[derive(Clone, Debug, Default)]
pub struct LoopState {
    /// The location start (guid base) the values belong to; at a new start the scene's values apply again.
    pub start: Option<i32>,
    pub level: Option<f32>,
    pub name: Option<String>,
}

impl LoopState {
    /// Forget the script's values when they belong to an earlier location start.
    fn renew(&mut self, location_start: i32) {
        if self.start == Some(location_start) {
            return;
        }
        self.level = None;
        self.name = None;
        self.start = Some(location_start);
    }
}

/// The world id of the running location.
const WORLD: WorldId = 1;

impl ThingWorlds for Handle {
    fn thing_world(&self, thing: Guid) -> Option<WorldId> {
        self.on(thing, |_, _, _| WORLD)
    }

    fn thing_position(&self, thing: Guid) -> Vec3 {
        self.on(thing, |r, ti, _| r.world.things[ti].position)
            .unwrap_or([0.0; 3])
    }

    fn instance_world(&self, id: InstanceId) -> Option<WorldId> {
        let g = self.host()?.instance(id)?.thing?;
        self.thing_world(g)
    }

    fn player_world(&self) -> Option<WorldId> {
        self.run(|r, _| (!r.world.party.is_empty()).then_some(WORLD))
            .flatten()
    }
}

impl Party for Handle {
    fn current_player(&self) -> Guid {
        // The party system holds the party once the install is open (m6-int-scn2, `party`).
        if let Some(r) = self.rpg()
            && r.party.current() != 0
        {
            return r.party.current();
        }
        let cur = self.st().sys.misc.current;
        self.run(|r, _| {
            if cur != 0
                && r.index_of(cur)
                    .is_some_and(|ti| r.world.party.contains(&ti))
            {
                return cur;
            }
            r.world.party.first().map_or(0, |&p| r.guid(p))
        })
        .unwrap_or(0)
    }

    fn party(&self) -> Vec<Guid> {
        if let Some(r) = self.rpg()
            && !r.party.members().is_empty()
        {
            return r.party.members();
        }
        self.run(|r, _| r.world.party.iter().map(|&p| r.guid(p)).collect())
            .unwrap_or_default()
    }

    fn in_party(&self, p: Guid) -> bool {
        if let Some(r) = self.rpg()
            && !r.party.members().is_empty()
        {
            return r.party.is_member(p);
        }
        self.run(|r, _| r.index_of(p).is_some_and(|ti| r.world.party.contains(&ti)))
            .unwrap_or(false)
    }

    fn is_dead(&self, a: Guid) -> bool {
        self.on(a, |r, ti, i| {
            r.world.things[ti].actor_flags & i.codex.actor_flag("DEAD") != 0
        })
        .unwrap_or(false)
    }

    fn set_current_player(&self, p: Guid) {
        if let Some(r) = self.rpg() {
            r.party.set_current(p);
            return;
        }
        self.st().sys.misc.current = p;
    }

    fn add_to_party(&self, p: Guid) {
        if let Some(r) = self.rpg() {
            r.party.join(p);
            return;
        }
        self.on(p, |r, ti, i| {
            if !r.world.party.contains(&ti) {
                r.world.party.push(ti);
            }
            r.world.things[ti].actor_flags |= i.codex.actor_flag("PARTY");
        });
    }

    fn remove_from_party(&self, p: Guid) {
        if let Some(r) = self.rpg() {
            r.party.leave(p);
            return;
        }
        let was_current = self.current_player() == p;
        let next = self
            .on(p, |r, ti, i| {
                r.world.party.retain(|&m| m != ti);
                r.world.things[ti].actor_flags &= !i.codex.actor_flag("PARTY");
                let dead = i.codex.actor_flag("DEAD");
                // The successor: the first remaining member without THING_AF_DEAD (all dead: game over, M6; the first
                // member stays current here).
                r.world
                    .party
                    .iter()
                    .find(|&&m| r.world.things[m].actor_flags & dead == 0)
                    .or(r.world.party.first())
                    .map(|&m| r.guid(m))
            })
            .flatten();
        if was_current {
            self.st().sys.misc.current = next.unwrap_or(0);
        }
    }

    fn network_slots(&self) -> Option<[Option<Guid>; 8]> {
        self.net_slots()
    }

    fn network_client(&self) -> bool {
        self.net_client()
    }

    fn network_award_players(&self) -> Option<Vec<Guid>> {
        if !self.net_hosting() {
            return None;
        }
        // `scripts` §5.3: the slots in the world that have a player (the host's own and its clients').
        Some(
            self.net_players()
                .into_iter()
                .filter(|&p| self.net_location_of(p).is_some())
                .collect(),
        )
    }

    fn award_experience(&self, p: Guid, xp: i32) {
        if let Some(r) = self.rpg() {
            r.party.award(p, xp);
            // `messages rpg` §6.1: a client player's new sheet goes to it.
            self.net_send_sheet(p);
            return;
        }
        const LIMIT: i64 = 100_000_000;
        let own = self
            .on(p, |r, ti, _| {
                let key = match &r.world.things[ti].key {
                    vtm_game::world::Key::Player(n) => n.clone(),
                    _ => return false,
                };
                let Some(c) = r.world.character.as_mut() else {
                    return false;
                };
                if !String::from_utf8_lossy(&c.name).eq_ignore_ascii_case(&key) {
                    return false;
                }
                let add = |v: Option<i32>| {
                    Some((i64::from(v.unwrap_or(0)) + i64::from(xp)).clamp(0, LIMIT) as i32)
                };
                c.experience = add(c.experience);
                c.total_experience = add(c.total_experience);
                true
            })
            .unwrap_or(false);
        if !own {
            let mut st = self.st();
            let e = st.sys.misc.xp.entry(p).or_default();
            e.0 = (e.0 + i64::from(xp)).clamp(0, LIMIT);
            e.1 = (e.1 + i64::from(xp)).clamp(0, LIMIT);
        }
    }
}

impl PartyPlaces for Handle {
    fn place_records(&self, table: PlaceTable) -> Option<Vec<PlaceKey>> {
        self.run(|r, _| {
            let places = match table {
                PlaceTable::Entrance => r.world.entrance_places(),
                PlaceTable::Conversation => r.world.conversation_places(),
            };
            places
                .iter()
                .map(|p| PlaceKey {
                    key: p.key,
                    order: p.order as i32,
                })
                .collect()
        })
    }

    /// `natives misc` rev 7 §3.3: for each member in this order: it is put on the place
    /// (position, rotation, sector, its standing polygon found there), then its walk is stopped as `Stop` stops it (a
    /// walking member plays its stop foley at the place it was just put and is given its idle motion), then its
    /// current action is cancelled, then its model's bones are set up at the new place (its pose evaluated when it has
    /// not been evaluated in this frame yet, `camera` rev 14 §8.3, Q1831).
    fn place_member(&self, member: Guid, table: PlaceTable, index: usize) {
        let placed = self
            .on(member, |r, ti, i| {
                let places = match table {
                    PlaceTable::Entrance => r.world.entrance_places(),
                    PlaceTable::Conversation => r.world.conversation_places(),
                };
                let Some(pl) = places.get(index).cloned() else {
                    return false;
                };
                Self::put_member(r, ti, i, &pl);
                true
            })
            .unwrap_or(false);
        if !placed {
            return;
        }
        vtm_game::services::thing::Movement::stop_move(self, member);
        vtm_game::services::actor::ActorCombat::cancel_action(self, member);
        self.on(member, |r, ti, _| {
            let frame = r.frame_no;
            if let Some(a) = r.anims[ti].as_mut() {
                a.player.ensure_pose(frame);
            }
        });
    }
}

impl Handle {
    /// The placement part of [`PartyPlaces::place_member`]: position, rotation, sector and standing polygon.
    fn put_member(
        r: &mut crate::game::Running,
        ti: usize,
        i: &vtm_game::world::Install,
        pl: &vtm_formats::world::nsd::Place,
    ) {
        r.sim.place(ti, pl.position.map(f64::from));
        let t = &mut r.world.things[ti];
        t.position = pl.position;
        t.rotation = orient::matrix_of_rows(pl.rotation);
        t.euler = None;
        t.sector = Some(pl.sector as usize);
        let yaw = t.reported_orientation()[2];
        let m = &mut r.sim.things[ti];
        m.pos = pl.position.map(f64::from);
        m.sector = Some(pl.sector);
        m.yaw = yaw;
        m.axes = t.rotation.map(|row| row.map(f64::from));
        // `load` §8.3 (rev 6): the member keeps the place's stored rotation as it is; the movement state's facing
        // is in step with it, so the write-back does not rebuild the matrix from the yaw.
        r.yaws[ti] = yaw;
        // `movement` rev 29 §9.1: a party placement tests no region and keeps the remembered states (a
        // player character remembers "outside" from its game start), so a member placed inside a region gets
        // `entered` at its first walk step there; only the carry-over of the new sector is made.
        r.region_update(ti, i, false, &mut Vec::new());
    }
}

impl PlayerRecord for Handle {
    fn player_name(&self, p: Guid) -> String {
        if let Some(n) = self.st().sys.misc.names.get(&p) {
            return n.clone();
        }
        self.on(p, |r, ti, _| match &r.world.things[ti].key {
            vtm_game::world::Key::Player(n) => {
                if let Some(c) = &r.world.character
                    && String::from_utf8_lossy(&c.name).eq_ignore_ascii_case(n)
                {
                    return String::from_utf8_lossy(&c.name).into_owned();
                }
                let mut c = n.chars();
                c.next().map_or(String::new(), |f| {
                    f.to_uppercase().collect::<String>() + c.as_str()
                })
            }
            _ => String::new(),
        })
        .unwrap_or_default()
    }

    fn set_player_name(&self, p: Guid, name: &str) {
        // The thing key follows the name (natives_misc §3.4 I, neutral_dump key rule).
        self.on(p, |r, ti, _| {
            r.world.things[ti].key =
                vtm_game::world::Key::Player(vtm_game::world::player_key_name(name));
        });
        self.st().sys.misc.names.insert(p, name.to_owned());
        // `party` rev 10 §6.3: `SetPlayerName` on the current player fills the character pane for it.
        if self.rpg().is_some_and(|r| r.party.current() == p) {
            self.fill_character_pane(p);
        }
    }

    fn discipline_group(&self, name: &str) -> Option<usize> {
        self.run(|_, i| {
            i.tables
                .groups
                .groups
                .iter()
                .take(MAX_GROUPS)
                .position(|g| g.name.eq_ignore_ascii_case(name.as_bytes()))
        })
        .flatten()
    }

    fn group_level(&self, p: Guid, group: usize) -> u8 {
        self.st()
            .sys
            .misc
            .group_levels
            .get(&p)
            .map_or(0, |l| l.get(group).copied().unwrap_or(0))
    }

    fn set_group_level(&self, p: Guid, group: usize, level: u8) {
        if group < MAX_GROUPS {
            self.st()
                .sys
                .misc
                .group_levels
                .entry(p)
                .or_insert([0; MAX_GROUPS])[group] = level;
        }
    }

    /// `natives misc` §3.4 "Head model": the same name (without extension, ASCII case-insensitive) → true, no
    /// change; another model must exist and have the current head's bone count, then it replaces the head
    /// ([`crate::game::replace_head_model`]: the head keeps its animation state, the head bitmap is requested again).
    fn set_head_model(&self, p: Guid, model: &str) -> bool {
        let Some(head) = self
            .on(p, |r, ti, _| {
                crate::game::head_model_name(&r.world.things[ti])
            })
            .flatten()
        else {
            return false;
        };
        let stem = |n: &[u8]| {
            let n = n.to_ascii_lowercase();
            match n.iter().rposition(|&b| b == b'.') {
                Some(i) => n[..i].to_vec(),
                None => n,
            }
        };
        if stem(&head) == stem(model.as_bytes()) {
            return true;
        }
        let mut name = model.as_bytes().to_vec();
        name.truncate(31);
        if !name.contains(&b'.') {
            name.extend_from_slice(b".nod");
        }
        // Another head: the model must exist (model lookup) with the current head's bone count.
        self.on(p, |r, ti, i| {
            let bones = |n: &[u8]| {
                vtm_game::anim::clip::load_model(&i.fs, &i.res, n).map(|m| m.bones.len())
            };
            let Some(cur) = bones(&head) else {
                return false;
            };
            match r.assets.model(i, &name) {
                Some(new) if new.bones.len() == cur => {
                    crate::game::replace_head_model(i, r, ti, &name, new);
                    true
                }
                _ => false,
            }
        })
        .unwrap_or(false)
    }
}

impl DisciplineStates for Handle {
    fn discipline_mark(&self, a: Guid, discipline: &str) -> Option<bool> {
        self.rpg()?.disc.discipline_mark(a, discipline)
    }
    fn set_discipline_mark(&self, a: Guid, discipline: &str, on: bool) {
        if let Some(r) = self.rpg() {
            r.disc.set_discipline_mark(a, discipline, on);
        }
    }
    fn selected_discipline_recast(&self, p: Guid, level: i32) -> Option<i32> {
        self.rpg()?.disc.selected_recast(p, level)
    }
}

impl ScriptSounds for Handle {
    /// `natives misc` §4.2 rule 5: the viewer thing's position as last given to the listener (the viewer, which
    /// the camera follows: the controlled character, or the actor it possesses, `ai` rev 26 §8.5; at the frame's
    /// sound update before the thing updates, `load` rev 17 §10, Q406; audit m8-audit8-4 item 8), not the party's
    /// first member; before the first sound update the viewer's current position (audit m8-audit8-5 note 7).
    fn listener_position(&self) -> Vec3 {
        if let Some(p) = self.st().sys.misc.listener_pos {
            return p;
        }
        self.run(|r, _| r.viewer().map(|v| r.world.things[v].position))
            .flatten()
            .unwrap_or([0.0; 3])
    }

    fn find_sound(&self, name: &str, stream: bool) -> Option<SoundId> {
        let _ = stream;
        if name.is_empty() {
            return None;
        }
        if !self.sound_exists(name) {
            return None;
        }
        self.st().sys.misc.pending_name = name.to_owned();
        Some(0)
    }

    fn make_room(&self, sound: SoundId) {
        // §4.2 rule 8: the per-sound cap of the sound the lookup found (the start that follows plays it), before the
        // range test and the voice search, so a start that then fails has still stopped the oldest voice.
        let _ = sound;
        let Some(snd) = self.0.sound.borrow().clone() else {
            return;
        };
        let (t, name) = {
            let st = self.st();
            (st.t, st.sys.misc.pending_name.clone())
        };
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut().make_room(&mut log, t, &name);
        self.st().streams.extend(log.events);
    }
    fn start_voice(&self, sound: SoundId, start: &VoiceStart) -> i32 {
        let _ = sound;
        self.start_script_sound(start)
    }

    fn stop_voice(&self, tag: i32) {
        self.stop_script_sound(tag);
    }

    fn net_sound_at_thing(
        &self,
        thing: Guid,
        name: &str,
        min_dist: f32,
        max_dist: f32,
        volume: i32,
        flags: i32,
    ) {
        self.net_send_sound_at(thing, name, min_dist, max_dist, volume, flags);
    }

    fn play_voice_line(&self, thing: Guid, line: &str, level: f32) -> Option<i32> {
        // §4.6 rules 2–4: the voice-table line's sound as a 2-D centred stream at `level`, with the speaker's lip
        // sync. Without a sound the subtitle strip shows the line's text for the estimate + 1,250 ms;
        // with one, only when the `ForceSubtitles` option is on, for the sound's length + 1,250 ms (rule 3).
        let force = self.0.ui.borrow().force_subtitles;
        let voice = self.st().voices.lookup(line.as_bytes());
        let loaded = (!voice.sound.is_empty())
            .then(|| self.0.sound.borrow().clone())
            .flatten()
            .and_then(|snd| {
                let name = String::from_utf8_lossy(&voice.sound).into_owned();
                let got = snd.borrow_mut().load_voice(&name);
                got.map(|v| (snd, v))
            });
        let Some((snd, (h, ms, _))) = loaded else {
            let estimate = vtm_game::rpg::conversation::timing::estimate_ms(&voice.text);
            self.0
                .ui
                .borrow_mut()
                .commands
                .push(super::UiCommand::VoiceSubtitle {
                    text: voice.text.clone(),
                    ms: u64::try_from(estimate + VOICE_SUBTITLE_TAIL_MS).unwrap_or(0),
                });
            return None;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut()
            .play_voice_from(&mut log, t, h, level, vtm_trace::dump::Src::Script);
        self.st().streams.extend(log.events);
        if force {
            self.0
                .ui
                .borrow_mut()
                .commands
                .push(super::UiCommand::VoiceSubtitle {
                    text: voice.text.clone(),
                    ms: ms + VOICE_SUBTITLE_TAIL_MS as u64,
                });
        }
        // `natives actor` rev 13 §4.3: `PlayVoice` for an actor is its spoken line (it starts whatever line plays).
        self.start_spoken_line(thing, ms);
        // `lipsync` §1, §4: the voice and its lip file (read when the sound is created) drive the speaker's mouth.
        let track = {
            let st = self.st();
            st.install
                .as_ref()
                .and_then(|i| super::conv::voice_lip_track(i, &voice.sound))
        };
        let spoken = super::conv::LoadedVoice {
            name: voice.sound,
            track,
            duration: ms,
        };
        self.start_speech(thing, h, &spoken);
        Some(ms as i32)
    }
}

impl Handle {
    /// The scene's music or ambient name and level, the values that apply until a script changes them.
    pub(crate) fn scene_loop(&self, which: Loop) -> (String, f32) {
        let playing_music = {
            let snd = self.0.sound.borrow();
            snd.as_ref()
                .and_then(|s| s.borrow().music().map(str::to_owned))
        };
        self.run(|r, _| {
            let s = &r.world.settings;
            match which {
                Loop::Music => {
                    let level = if s.music.is_empty() {
                        1.0
                    } else {
                        vtm_game::world::load::percent_level(i64::from(s.music_volume))
                    };
                    (
                        playing_music.clone().map(|n| stem(&n)).unwrap_or_default(),
                        level,
                    )
                }
                Loop::Ambient => {
                    let level = if s.ambient.is_empty() {
                        vtm_game::world::load::AMBIENT_START_LEVEL
                    } else {
                        vtm_game::world::load::scene_ambient_level(s)
                    };
                    (stem(&String::from_utf8_lossy(&s.ambient)), level)
                }
            }
        })
        .unwrap_or_else(|| {
            (
                String::new(),
                match which {
                    Loop::Music => 1.0,
                    Loop::Ambient => vtm_game::world::load::AMBIENT_START_LEVEL,
                },
            )
        })
    }

    /// The script-set state of a loop, reset at a new location start.
    fn loop_state<T>(&self, which: Loop, f: impl FnOnce(&mut LoopState) -> T) -> T {
        let mut guard = self.st();
        let st = &mut *guard;
        let idx = match which {
            Loop::Music => 0,
            Loop::Ambient => 1,
        };
        let entry = &mut st.sys.misc.loops[idx];
        entry.renew(st.next_guid);
        f(entry)
    }

    /// Run `f` on the quest system with this handle as its host. The system is taken out of the state while it runs
    /// (its host borrows the state).
    pub fn with_quests<T>(&self, f: impl FnOnce(&mut QuestSystem, &mut dyn QuestHost) -> T) -> T {
        let mut q = std::mem::take(&mut self.st().sys.misc.quest);
        let (t, game_ms) = {
            let st = self.st();
            (st.t, st.game_ms)
        };
        q.set_tick(t);
        q.set_game_ms(game_ms.max(0) as u64);
        let mut host = QuestPort(self.clone());
        let r = f(&mut q, &mut host);
        self.st().sys.misc.quest = q;
        r
    }
}

impl Handle {
    /// The dump's `quest` records at checkpoint `cp`: one per quest in the log, sorted by
    /// the `.nqd` stem, items in file order with their complete and hidden flags.
    pub fn dump_quests(&self, cp: &str) -> Vec<vtm_trace::dump::Quest> {
        use vtm_game::rpg::quest::log::{
            QUEST_FLAG_COMPLETE, QUESTITEM_FLAG_COMPLETE, QUESTITEM_FLAG_HIDDEN,
        };
        let st = self.st();
        let mut out: Vec<_> = st
            .sys
            .misc
            .quest
            .log()
            .quests()
            .map(|(_, q)| vtm_trace::dump::Quest {
                cp: cp.to_owned(),
                quest: stem(&String::from_utf8_lossy(&q.name)),
                complete: q.flags & QUEST_FLAG_COMPLETE != 0,
                items: q
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, it)| vtm_trace::dump::QuestItem {
                        i: i as u32,
                        complete: it.flags & QUESTITEM_FLAG_COMPLETE != 0,
                        hidden: it.flags & QUESTITEM_FLAG_HIDDEN != 0,
                    })
                    .collect(),
            })
            .collect();
        out.sort_by(|a, b| a.quest.cmp(&b.quest));
        out
    }
}

/// The name as stored for a loop: lower case, without extension.
fn stem(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    match n.rfind('.') {
        Some(i) => n[..i].to_owned(),
        None => n,
    }
}

impl MusicAmbient for Handle {
    fn start_loop(&self, which: Loop, name: &str) -> bool {
        if name.is_empty() || !self.sound_exists(name) {
            return false;
        }
        let level = self.loop_level(which);
        if let Some(sound) = self.0.sound.borrow().clone() {
            let t = self.st().t;
            let mut log = crate::hooks::EventLog::default();
            let mut snd = sound.borrow_mut();
            let gain = match which {
                Loop::Music => level * snd.settings().music_volume,
                Loop::Ambient => level,
            };
            match which {
                Loop::Music => snd.play_scene_streams(&mut log, t, Some((name, gain)), None),
                Loop::Ambient => snd.play_scene_streams(&mut log, t, None, Some((name, gain))),
            }
            drop(snd);
            self.st().streams.extend(log.events);
        }
        self.loop_state(which, |l| l.name = Some(stem(name)));
        true
    }

    fn stop_loop(&self, which: Loop) {
        if let Some(sound) = self.0.sound.borrow().clone() {
            let t = self.st().t;
            let mut log = crate::hooks::EventLog::default();
            match which {
                Loop::Music => sound.borrow_mut().stop_music(&mut log, t),
                Loop::Ambient => sound.borrow_mut().stop_ambient(&mut log, t),
            }
            self.st().streams.extend(log.events);
        }
        self.loop_state(which, |l| l.name = Some(String::new()));
    }

    fn loop_name(&self, which: Loop) -> String {
        if let Some(n) = self.loop_state(which, |l| l.name.clone()) {
            return n;
        }
        self.scene_loop(which).0
    }

    fn loop_level(&self, which: Loop) -> f32 {
        // `load` rev 24 §10: one stored level each for music and ambient, the last one set (a scene's
        // level when its music or ambient starts, `StartMusic` / `StartAmbient`, `SetMusicVolume` /
        // `SetAmbientVolume`) cut by every duck switch since; a scene without music or ambient leaves it, and a
        // location or chronicle change restores none.
        if let Some(sound) = self.0.sound.borrow().clone() {
            let s = sound.borrow();
            return match which {
                Loop::Music => s.music_level(),
                Loop::Ambient => s.ambient_level(),
            };
        }
        if let Some(v) = self.loop_state(which, |l| l.level) {
            return v;
        }
        self.scene_loop(which).1
    }

    fn set_loop_level(&self, which: Loop, level: f32) {
        // The playing voice's gain (and the ambient ceiling) is the sound system's. The ambient level is one stored
        // level: the sound system starts the next ambient loop at it (`natives misc` §4.4 rule 1,
        // `neutral dump` rev 15 §6.1).
        self.loop_state(which, |l| l.level = Some(level));
        if let Some(sound) = self.0.sound.borrow().clone() {
            match which {
                Loop::Ambient => sound.borrow_mut().set_ambient_level(level),
                // The stored music level also outlives the location (the main menu's music of a return to the main
                // menu starts at it, `menus` §9.2, `natives misc` §4.4 rule 1).
                Loop::Music => sound.borrow_mut().set_music_level(level),
            }
        }
    }
}

/// The quest system's view of the engine.
struct QuestPort(Handle);

impl QuestHost for QuestPort {
    fn read_quest_file(&mut self, name: &[u8]) -> Option<Vec<Vec<u8>>> {
        let st = self.0.st();
        let i = st.install.as_ref()?;
        let mut o = i.res.open_resource(&i.fs, &Resource::Quest(name))?;
        Some(stream_pieces(&mut o.stream, PIECE_510, Overflow::Split))
    }

    fn award_party_experience(&mut self, xp: i32) {
        // `scripts` §5.3, §6.2: nothing changes on a network game's client.
        if self.0.net_client() {
            return;
        }
        // As `AwardPartyExperience(xp)` (natives_misc §3.2): every member without THING_AF_DEAD, in slot order.
        let xp = xp.wrapping_abs();
        for p in Party::party(&self.0) {
            if !Party::is_dead(&self.0, p) {
                Party::award_experience(&self.0, p, xp);
            }
        }
    }

    fn message_line(&mut self, key: &[u8]) {
        let text = self.0.string_table(key).unwrap_or_else(|| key.to_vec());
        vtm_game::services::codex::MessageLog::print(&self.0, &text, None);
    }

    fn journal_changed(&mut self) {
        self.0.st().sys.misc.journal_serial += 1;
    }
}

impl QuestLog for Handle {
    fn quest_load(&self, name: &str) -> i32 {
        // `scripts` §5.3, §6.2: refused on a network game's client (−1; its quests come from the host).
        if self.net_client() {
            return -1;
        }
        let known = self
            .st()
            .sys
            .misc
            .quest
            .log()
            .find(name.as_bytes())
            .is_some();
        let slot = self.with_quests(|q, h| q.load(h, name.as_bytes()));
        // `messages seq` §4.1: a quest the host creates goes to every client slot that is not free, with the
        // name as the script gave it.
        if !known && slot >= 0 && self.net_hosting() {
            let f = vtm_mpnet::play_msg::Field::of(name.as_bytes());
            let m =
                vtm_mpnet::packet::Msg::new(vtm_mpnet::play_msg::ty::QUEST_CREATED, f.0.to_vec());
            self.net_send(vtm_mpnet::session::To::All, m, true);
        }
        // `quests chronicle` §3.2 rev 7: the quest's icon is made in the `Load` call: its
        // picture (ICON, a UI image) is loaded now, and the hover picture ICON + `_R` is looked for (the shipped
        // ICON values carry the extension, so that look-up fails). Its quest items use the same picture.
        let icon = self
            .st()
            .sys
            .misc
            .quest
            .log()
            .get(slot)
            .map(|q| q.icon.clone())
            .unwrap_or_default();
        if !icon.is_empty() {
            use vtm_formats::nui::Resolver;
            let st = self.st();
            if let Some(i) = st.install.as_ref() {
                let mut r = vtm_formats::nui::LookupResolver::new(&i.fs, &i.res);
                r.bitmap(&vtm_formats::nui::bitmap_request(&icon));
                let mut hover = icon.clone();
                hover.extend_from_slice(b"_R");
                r.bitmap(&hover);
            }
        }
        slot
    }

    fn quest_exists(&self, slot: i32) -> bool {
        self.st().sys.misc.quest.log().get(slot).is_some()
    }

    fn quest_destroy(&self, slot: i32) {
        self.with_quests(|q, h| q.destroy(h, slot));
    }

    fn quest_flags(&self, slot: i32) -> i32 {
        self.st().sys.misc.quest.log().flags(slot).unwrap_or(-1)
    }

    fn set_quest_flags(&self, slot: i32, flags: i32) {
        let changed = {
            let mut st = self.st();
            match st.sys.misc.quest.log_mut().quest_mut(slot) {
                Some(q) if q.flags != flags => {
                    q.flags = flags;
                    Some(q.name.to_ascii_lowercase())
                }
                Some(q) => {
                    q.flags = flags;
                    None
                }
                None => None,
            }
        };
        // `messages seq` §4.2: a changed word goes to every client in the world, the name in lower case.
        if let Some(name) = changed
            && self.net_hosting()
        {
            let m = vtm_mpnet::play_msg::QuestFlags {
                name: vtm_mpnet::play_msg::Field::of(&name),
                flags: flags as u32,
            }
            .msg();
            self.net_send(vtm_mpnet::session::To::World, m, true);
        }
    }

    fn quest_value(&self, slot: i32) -> i32 {
        self.st()
            .sys
            .misc
            .quest
            .log()
            .get(slot)
            .map_or(0, |q| q.value as i32)
    }

    fn quest_completed(&self, _slot: i32) {
        // The "quest complete" foley request: no shipped foley set defines its event (quests_chronicle §2.4).
    }

    fn quest_changed(&self, _slot: i32) {
        self.with_quests(|q, h| q.announce(h));
    }

    fn journal_refresh(&self) {
        self.with_quests(|q, h| q.refresh_journal(h));
    }

    fn quest_text(&self, slot: i32, long: bool) -> String {
        let key = self
            .st()
            .sys
            .misc
            .quest
            .description_key(slot, long)
            .map(<[u8]>::to_vec)
            .unwrap_or_default();
        let text = self.string_table(&key).unwrap_or(key);
        String::from_utf8_lossy(&text).into_owned()
    }

    fn quest_item_count(&self, slot: i32) -> i32 {
        self.st().sys.misc.quest.num_items(slot)
    }

    fn quest_item(&self, slot: i32, index: i32) -> QuestItem {
        let st = self.st();
        st.sys
            .misc
            .quest
            .log()
            .get(slot)
            .and_then(|q| q.items.get(usize::try_from(index).ok()?))
            .map(|it| QuestItem {
                flags: it.flags,
                value: it.value as i32,
                steps: it.steps,
                cur_step: it.cur_step,
            })
            .unwrap_or_default()
    }

    fn set_quest_item_flags(&self, slot: i32, index: i32, flags: i32) {
        if let Some(it) = self
            .st()
            .sys
            .misc
            .quest
            .log_mut()
            .quest_mut(slot)
            .and_then(|q| q.items.get_mut(usize::try_from(index).ok()?))
        {
            it.flags = flags;
        }
    }

    fn set_quest_item_steps(&self, slot: i32, index: i32, steps: i32, cur_step: i32) {
        if let Some(it) = self
            .st()
            .sys
            .misc
            .quest
            .log_mut()
            .quest_mut(slot)
            .and_then(|q| q.items.get_mut(usize::try_from(index).ok()?))
        {
            it.steps = steps;
            it.cur_step = cur_step;
        }
    }

    fn quest_item_text(&self, slot: i32, index: i32, long: bool) -> String {
        let key = self
            .st()
            .sys
            .misc
            .quest
            .item_description_key(slot, index, long)
            .map(<[u8]>::to_vec)
            .unwrap_or_default();
        let text = self.string_table(&key).unwrap_or(key);
        String::from_utf8_lossy(&text).into_owned()
    }
}

/// The template modifier ids of a projectile's flags, damage and damage type: a projectile's
/// fields live in its collected modifiers, which combat reads at every hit and explosion
/// ([`vtm_game::rpg::combat::data::ProjectileData::from_mods`]).
const PROJ_FLAGS_MOD: u32 = 84;
const PROJ_DAMAGE_MOD: u32 = 85;
const PROJ_DAMAGE_TYPE_MOD: u32 = 86;

/// A projectile field from its collected modifiers.
/// The owner is not a modifier.
fn projectile_mod_field(mods: &[vtm_game::world::modifiers::Mod], field: ProjectileField) -> i32 {
    let d = vtm_game::rpg::combat::data::ProjectileData::from_mods(mods);
    match field {
        ProjectileField::Damage => d.damage,
        ProjectileField::DamageType => d.damage_type as i32,
        ProjectileField::Flags => d.flags as i32,
        ProjectileField::Owner => 0,
    }
}

/// Stores a projectile field in its collected modifiers (§6: any value as given; the range of a damage type is the
/// native's check): the modifier of that id is replaced in its place, or added. The owner is not a modifier.
fn set_projectile_mod_field(
    mods: &mut Vec<vtm_game::world::modifiers::Mod>,
    field: ProjectileField,
    value: i32,
) {
    use vtm_game::world::modifiers::Mod;
    let id = match field {
        ProjectileField::Damage => PROJ_DAMAGE_MOD,
        ProjectileField::DamageType => PROJ_DAMAGE_TYPE_MOD,
        ProjectileField::Flags => PROJ_FLAGS_MOD,
        ProjectileField::Owner => return,
    };
    let m = Mod::with_int(id, value as u32);
    match mods.iter_mut().find(|m| m.id == id) {
        Some(old) => *old = m,
        None => mods.push(m),
    }
}

impl ProjectileFields for Handle {
    fn projectile_field(&self, proj: Guid, field: ProjectileField) -> i32 {
        if field == ProjectileField::Owner {
            // The actor that fired it (combat's record), or the id a script stored; 0 for none.
            return vtm_game::rpg::combat::world::CombatWorld::owner(self, proj);
        }
        self.on(proj, |r, ti, _| {
            projectile_mod_field(&r.world.things[ti].modifiers, field)
        })
        .unwrap_or(0)
    }

    fn set_projectile_field(&self, proj: Guid, field: ProjectileField, value: i32) {
        if field == ProjectileField::Owner {
            // Stored unchecked; combat credits hits and spawned explosions to it and never hits it.
            if let Some(r) = self.combat_part() {
                let mut owners = r.combat.owners.borrow_mut();
                if value == 0 {
                    owners.remove(&proj);
                } else {
                    owners.insert(proj, value);
                }
            }
            return;
        }
        self.on(proj, |r, ti, _| {
            set_projectile_mod_field(&mut r.world.things[ti].modifiers, field, value)
        });
    }
}

impl CollisionQueries for Handle {
    fn query_create(&self) -> i32 {
        let mut st = self.st();
        let q = &mut st.sys.misc.queries;
        if q.len() < MAX_QUERIES {
            q.resize(MAX_QUERIES, None);
        }
        match q.iter().position(Option::is_none) {
            Some(h) => {
                q[h] = Some(Query::default());
                h as i32
            }
            None => -1,
        }
    }

    fn query_exists(&self, h: i32) -> bool {
        let st = self.st();
        usize::try_from(h)
            .ok()
            .and_then(|h| st.sys.misc.queries.get(h))
            .is_some_and(Option::is_some)
    }

    fn query_free(&self, h: i32) {
        let mut st = self.st();
        if let Some(q) = usize::try_from(h)
            .ok()
            .and_then(|h| st.sys.misc.queries.get_mut(h))
        {
            *q = None;
        }
    }

    fn query_ignore_all(&self, h: i32) {
        self.with_query(h, |q| q.ignored = u32::MAX);
    }

    fn query_accept(&self, h: i32, category: i32) {
        if (0..32).contains(&category) {
            self.with_query(h, |q| q.ignored &= !(1u32 << category));
        }
    }

    fn query_sphere(&self, h: i32, world: WorldId, pos: Vec3, radius: f32) -> Option<i32> {
        if world != WORLD {
            return None;
        }
        let ignored = self.with_query(h, |q| q.ignored)?;
        let results = self
            .run(|r, i| {
                let p = pos.map(f64::from);
                let sphere = Body::sphere(p, f64::from(radius));
                let start = r.sim.nav.first_sector(p)?;
                let disable = i.codex.flag("DISABLECOLLIDE");
                let lists = r.sim.sector_lists();
                let mut out = Vec::new();
                for s in sector_order(&r.sim.nav, Some(start), p, f64::from(radius)) {
                    for ti in lists.recent_first(s) {
                        if out.len() >= MAX_RESULTS {
                            break;
                        }
                        let (Some(t), Some(m)) = (r.world.things.get(ti), r.sim.things.get(ti))
                        else {
                            continue;
                        };
                        if r.gone.get(ti).copied().unwrap_or(true) || t.flags & disable != 0 {
                            continue;
                        }
                        let cat = t.thing_type;
                        if (0..32).contains(&cat) && ignored & (1u32 << cat) != 0 {
                            continue;
                        }
                        if overlap(&sphere, &Body::of(m, m.pos)).is_some() {
                            out.push(r.guid(ti));
                        }
                    }
                }
                Some(out)
            })
            .flatten()?;
        let n = results.len() as i32;
        self.with_query(h, |q| q.results = results);
        Some(n)
    }

    fn query_count(&self, h: i32) -> i32 {
        self.with_query(h, |q| q.results.len() as i32).unwrap_or(0)
    }

    fn query_result(&self, h: i32, index: i32) -> Guid {
        self.with_query(h, |q| {
            usize::try_from(index)
                .ok()
                .and_then(|i| q.results.get(i).copied())
                .unwrap_or(0)
        })
        .unwrap_or(0)
    }
}

impl Handle {
    fn with_query<T>(&self, h: i32, f: impl FnOnce(&mut Query) -> T) -> Option<T> {
        let mut st = self.st();
        let q = usize::try_from(h)
            .ok()
            .and_then(|h| st.sys.misc.queries.get_mut(h))?
            .as_mut()?;
        Some(f(q))
    }
}

impl ItemSystem for Handle {
    fn item_flags(&self, item: Guid) -> i32 {
        if let Some(r) = self.rpg()
            && r.items.is_item(item)
        {
            return r.items.flags(item) as i32;
        }
        self.on(item, |r, ti, _| r.world.things[ti].item_flags as i32)
            .unwrap_or(0)
    }

    fn set_item_flags(&self, item: Guid, flags: i32) {
        if let Some(r) = self.rpg() {
            r.items.set_flags(item, flags as u32);
        }
        self.on_record(item, |r, ti, _| {
            r.world.things[ti].item_flags = flags as u32
        });
    }

    fn item_hover_refresh(&self, _item: Guid) {
        // The hover text is not drawn by this build (HUD rollovers).
    }

    fn inventory_step(&self, item: Guid, step: InventoryStep) -> Guid {
        self.rpg()
            .map_or(0, |r| r.items.list_step(item, step == InventoryStep::Next))
    }

    fn remove_from_inventory(&self, item: Guid) -> Guid {
        self.rpg()
            .map_or(0, |r| r.items.remove_from_inventory(item))
    }
}

impl PropFlags for Handle {
    fn prop_flags(&self, prop: Guid) -> i32 {
        self.st()
            .sys
            .misc
            .prop_flags
            .get(&prop)
            .copied()
            .unwrap_or(0)
    }

    fn set_prop_flags(&self, prop: Guid, flags: i32) {
        self.st().sys.misc.prop_flags.insert(prop, flags);
    }
}
