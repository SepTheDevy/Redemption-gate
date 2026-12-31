//! The conversation system in the running game: its ports over the live state, the
//! `Codex` conversation service, and the `dialogue` stream.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use vtm_formats::archive::request::Resource;
use vtm_formats::lipsync::Track;
use vtm_formats::text::read_lines_max;
use vtm_formats::voice::Voice;
use vtm_game::anim::motion::{self, MotionRequest};
use vtm_game::anim::player::LayerId;
use vtm_game::rpg::conversation::lips::{
    Addition, Coming, LipSync, Movement, Shown, mouth_additions,
};
use vtm_game::rpg::conversation::mouth;
use vtm_game::rpg::conversation::{
    ConvData, ConvScreen, ConvScripts, ConvSound, ConvWorld, ConversationSystem, DialogueKind,
    DialogueRecord, LoadedSound, Ports,
};
use vtm_game::services::codex::{ConversationRequest, Conversations};
use vtm_script::bridge::{Guid, InstanceId};
use vtm_script::events::Event;
use vtm_trace::dump::{Event as DumpEvent, Line, LineKind as DumpKind, Src, ThingKey};

use super::mouths::{Lines, Unheard};
use super::{Handle, UiCommand};

/// The conversation pane operations the UI carries out (`ConvScreen`, §12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConvOp {
    Begin,
    Subtitle(Vec<u8>, [u8; 3]),
    /// A line heard from another player's conversation: the subtitle pane opened if
    /// closed, the line added, the pane's showing time extended by these ms.
    Overheard(Vec<u8>, i64),
    Answer(Vec<u8>),
    ClearAnswers,
    End,
}

/// Line pieces of a text resource are at most this long.
const LINE_MAX: usize = 1023;

/// A loaded conversation voice.
#[derive(Clone, Debug, Default)]
pub struct LoadedVoice {
    /// The name it was loaded by.
    pub name: Vec<u8>,
    /// Its lip track (`None`: no lip file).
    pub track: Option<Rc<Track>>,
    /// Its duration in ms (the stream length, `lipsync` §3).
    pub duration: u64,
}

/// The lip tracks of the loaded voices and the running lip synchronisations (`lipsync` §1, §3;
/// `conversation` §10.2).
#[derive(Default)]
pub struct LipState {
    /// Per sound handle: the loaded voice. It stays with the sound until it is stopped or released.
    pub loaded: HashMap<u32, LoadedVoice>,
    /// Per speaking thing: its lip synchronisation.
    pub active: HashMap<Guid, LipSync>,
    /// Per speaking thing whose lip synchronisation follows a sound started as a sample voice (a foley `voice` sound,
    /// a `CodexSound` start with flag 0x100): that voice's sound instance. The lip synchronisation ends with the
    /// voice.
    pub samples: HashMap<Guid, u64>,
    /// Per thing: the mouth it showed last, until it is at rest.
    shown: HashMap<Guid, Shown>,
    /// The sample voices started since the last frame (their instances). The sound system is busy while they start,
    /// so their recordings are fetched by [`Handle::end_stopped_lip_voices`].
    unheard: Vec<(u64, Unheard)>,
    /// The words of the voices, read at the first one.
    lines: Option<Rc<Lines>>,
}

impl LipState {
    /// The sound is freed: its track goes, and every lip synchronisation following its voice ends (`lipsync` §3:
    /// it lasts while the voice exists).
    fn free(&mut self, sound: u32) {
        self.loaded.remove(&sound);
        self.active.retain(|_, l| l.sound != sound);
    }

    /// Ends the lip synchronisations that follow a sample voice no longer playing, and forgets
    /// the voices of things whose lip synchronisation has ended or been replaced.
    pub fn end_stopped_samples(&mut self, playing: impl Fn(u64) -> bool) {
        let active = &mut self.active;
        self.samples.retain(|g, inst| {
            if !active.get(g).is_some_and(|l| l.sound == SAMPLE_VOICE) {
                return false;
            }
            if playing(*inst) {
                return true;
            }
            active.remove(g);
            false
        });
    }

    /// Every mouth goes back to its animation (the things are replaced by those of another game).
    pub fn forget(&mut self) {
        self.active.clear();
        self.samples.clear();
        self.shown.clear();
        self.unheard.clear();
    }

    /// Starts a lip synchronisation. One that follows a sample voice (its instance in `sample`) without a lip track
    /// does not take the mouth from a line that still runs.
    fn start(&mut self, thing: Guid, l: LipSync, sample: Option<u64>, game_ms: u64) -> bool {
        let speaks = self.active.get(&thing).is_some_and(|l| l.active(game_ms));
        if sample.is_some() && l.track.is_none() && speaks {
            return false;
        }
        self.active.insert(thing, l);
        match sample {
            Some(inst) => self.samples.insert(thing, inst),
            None => self.samples.remove(&thing),
        };
        true
    }
}

/// The [`LipSync::sound`] of a lip synchronisation that follows a sample voice (its instance is in
/// [`LipState::samples`]); conversation and `PlayVoice` handles start at 1, so freeing one never ends it.
pub const SAMPLE_VOICE: u32 = 0;

/// The lip track of a voice: the direct request of the voice sound's resolved path (`mp3 use`
/// §3: a streamed sound) with its extension replaced by `NLP`; `None` without a lip file.
pub fn voice_lip_track(i: &vtm_game::world::Install, sound: &[u8]) -> Option<Rc<Track>> {
    sound_lip_track(i, &Resource::StreamedSound(sound))
}

/// The lip track of any sound the game creates: the direct request of the sound's resolved path
/// with its extension replaced by `NLP`; `None` without a lip file (every archived WAV: the derived loose name does
/// not exist).
pub fn sound_lip_track(i: &vtm_game::world::Install, sound: &Resource<'_>) -> Option<Rc<Track>> {
    lip_file(&i.res, &i.fs, sound)
}

/// The lip-file request of a sound the game creates: the
/// direct request "the sound's resolved path with its extension replaced by `NLP`", made for every sound (WAV or MP3,
/// streamed or not), speech or not; the file's track, or `None` when the request fails (a failed open is harmless:
/// the sound has no lip synchronisation) or the sound itself is not found.
pub fn lip_file(
    res: &vtm_formats::archive::Resources,
    fs: &vtm_platform::fs::GameFs,
    sound: &Resource<'_>,
) -> Option<Rc<Track>> {
    let path = res.media_path(fs, sound)?;
    let mut o = res.open_resource(fs, &Resource::LipSync(&path))?;
    let (_, track) = vtm_formats::lipsync::read(&mut o.stream);
    Some(Rc::new(track))
}

/// The mouths of the frame at the running location's clocks: per thing index, the
/// additions of its motion set's mouth shapes; per member index, those of its portrait head's own set (the player
/// character's separate head model, §4). Lip synchronisations whose end has passed in game time, or whose thing is
/// gone, are dropped; a mouth that was open then closes softly.
pub fn lip_additions(lips: &mut LipState, run: &crate::game::Running) -> LipAdditions {
    let (real, game) = (run.scene.real_ms, run.scene.game_ms);
    let there = |g: Guid| run.index_of(g).filter(|&ti| !run.gone[ti]);
    lips.active
        .retain(|g, l| l.active(game) && there(*g).is_some());
    for g in lips.active.keys() {
        lips.shown.entry(*g).or_default();
    }
    let mut out = LipAdditions::default();
    let active = &mut lips.active;
    lips.shown.retain(|g, shown| {
        let Some(ti) = there(*g) else {
            return false;
        };
        let line = active.get_mut(g);
        // `startup loop` rev 16 §5.7: an active lip synchronisation whose voice has lip rows
        // makes the speaker's lip-sync step, which sets the rounding toward minus infinity.
        if line.as_ref().is_some_and(|l| l.blend(real).is_some()) {
            out.rounding.insert(ti);
        }
        let speaks = line.is_some();
        let (mut original, mut now) = (None, None);
        if let Some(l) = line {
            match l.movement(real) {
                Some(Movement::Track(b)) => original = Some(b),
                Some(Movement::Mouth(s)) => now = Some((l.line(), s)),
                None => {}
            }
        }
        let shape = shown.next(now, real);
        if original.is_none() && shape.is_none() {
            return speaks;
        }
        let adds = |a: &crate::game::Animated| {
            let set = a.set.as_ref()?;
            let mut adds = original.map_or_else(Vec::new, |b| mouth_additions(set, &b));
            let rest = |b: usize| a.model.bones.get(b).map(|b| b.rest_translation);
            adds.extend(shape.and_then(|s| mouth::additions(set, s, rest)));
            Some(adds)
        };
        if let Some(a) = run.anims[ti].as_ref().and_then(adds) {
            out.things.insert(ti, a);
        }
        if let Some(a) = run.heads.get(&ti).and_then(|h| adds(&h.anim)) {
            out.heads.insert(ti, a);
        }
        true
    });
    out
}

/// The mouths of one frame per thing index and per portrait head (member index).
#[derive(Default)]
pub struct LipAdditions {
    pub things: HashMap<usize, Vec<Addition>>,
    pub heads: HashMap<usize, Vec<Addition>>,
    /// The things that make a lip-sync step in this frame (an active lip synchronisation with lip rows,
    /// `startup loop` rev 16 §5.7): each sets the processor's rounding toward minus infinity in its update.
    pub rounding: std::collections::HashSet<usize>,
}

/// Makes the conversation system of the live state.
pub fn system(h: &Handle) -> Rc<ConversationSystem> {
    let rc = Rc::new(h.clone());
    Rc::new(ConversationSystem::new(Ports {
        data: rc.clone(),
        world: rc.clone(),
        sound: rc.clone(),
        screen: rc.clone(),
        scripts: rc,
    }))
}

impl Handle {
    fn ui_conv(&self, op: ConvOp) {
        self.0.ui.borrow_mut().commands.push(UiCommand::Conv(op));
    }

    /// The conversation system (cloned out, no borrow held).
    pub fn conv(&self) -> Option<Rc<ConversationSystem>> {
        self.0.conv.borrow().clone()
    }

    /// The conversation's `dialogue` records since the last call, as stream events at the current tick.
    pub fn take_dialogue(&self) {
        let Some(c) = self.conv() else { return };
        let recs = c.take_dialogue();
        if recs.is_empty() {
            return;
        }
        let t = self.st().t;
        for r in recs {
            match r.kind {
                DialogueKind::Offer => {
                    let last = self.last_answer(&r.conv, &r.event, &r.key);
                    self.0.ui.borrow_mut().list_complete = last;
                }
                DialogueKind::Pick => self.0.ui.borrow_mut().list_complete = false,
                DialogueKind::Line => {}
            }
            let e = self.dialogue_event(&r, t);
            self.stream(e);
        }
    }

    /// Whether an offered answer is the last node of its event, so that the list is complete and waits for a pick.
    fn last_answer(&self, conv: &[u8], event: &[u8], key: &[u8]) -> bool {
        let mut file = conv.to_vec();
        file.extend_from_slice(b".nco");
        let Some(lines) = self.conversation_file(&file) else {
            return false;
        };
        let parsed = vtm_formats::conv::ConversationFile::parse(&lines);
        parsed.conversations.iter().any(|c| {
            c.events
                .iter()
                .filter(|e| e.name.eq_ignore_ascii_case(event))
                .any(|e| {
                    e.nodes
                        .last()
                        .and_then(|n| n.key())
                        .is_some_and(|k| k.eq_ignore_ascii_case(key))
                })
        })
    }

    fn dialogue_event(&self, r: &DialogueRecord, t: u64) -> DumpEvent {
        let low = |b: &[u8]| String::from_utf8_lossy(b).to_ascii_lowercase();
        let by = (r.by != 0)
            .then(|| self.on(r.by, |run, ti, _| ThingKey(run.world.things[ti].key.text())))
            .flatten();
        DumpEvent::Line(Line {
            t,
            src: Src::Script,
            kind: match r.kind {
                DialogueKind::Line => DumpKind::Line,
                DialogueKind::Offer => DumpKind::Offer,
                DialogueKind::Pick => DumpKind::Pick,
            },
            conv: Some(low(&r.conv)),
            event: Some(low(&r.event)),
            key: low(&r.key),
            speaker: r.speaker.as_ref().map(|s| low(s)),
            by,
            voice: r.voice.clone(),
        })
    }
}

impl Conversations for Handle {
    fn execute(&self, request: ConversationRequest) -> bool {
        // `scripts` §6.2, `conversation` §25: refused on a network game's client.
        if self.net_client() {
            return false;
        }
        // `conversation` §25.1: in a hosted game only with the auto-storyteller option; a client's player as
        // main character plays it on its side (`0x2e`), the host keeps the record.
        if self.net_hosting() {
            if self.net_options() & 0x800 == 0 {
                return false;
            }
            if let Some(k) = self.net_client_slot(request.starter) {
                return self.net_start_remote_conversation(k, &request);
            }
        }
        self.conv().is_some_and(|c| c.execute(request))
    }

    fn end_current(&self) -> bool {
        self.conv().is_some_and(|c| c.end_current())
    }
}

impl ConvData for Handle {
    fn conversation_file(&self, file: &[u8]) -> Option<Vec<Vec<u8>>> {
        let st = self.st();
        let i = st.install.as_ref()?;
        let mut o = i.res.open_resource(&i.fs, &Resource::Conversation(file))?;
        Some(read_lines_max(&mut o.stream, LINE_MAX))
    }

    fn voice(&self, key: &[u8]) -> Voice {
        // A level-mode start reads no chronicle manifest, so no voice table is loaded (m5/README): every key is
        // unknown there.
        self.st().voices.lookup(key)
    }

    fn text(&self, key: &[u8]) -> Vec<u8> {
        self.string_table(key).unwrap_or_else(|| key.to_vec())
    }

    fn main_character(&self) -> Vec<u8> {
        self.st()
            .chron
            .as_ref()
            .map(|c| c.speaker.clone())
            .unwrap_or_default()
    }

    fn force_subtitles(&self) -> bool {
        self.0.ui.borrow().force_subtitles
    }
}

impl ConvWorld for Handle {
    fn cast_lookup(&self, name: &[u8]) -> Guid {
        vtm_game::services::thing::PartyCast::cast_lookup(self, &String::from_utf8_lossy(name))
    }

    fn stop_walkers(&self) {
        self.run(|r, _| {
            for ti in 0..r.world.things.len() {
                r.sim.stop(ti);
            }
        });
    }

    fn cancel_action(&self, _thing: Guid) {}

    fn stop_walk(&self, thing: Guid) {
        // `conversation` §2.2 rev 8: the start stops the walk at once as `Stop` does:
        // a walking participant plays its stop foley and is given its idle motion inside the
        // starting call, before the listen motion is requested, so the listen motion is the one that stays (a party
        // placement right after the start finds the walk stopped).
        vtm_game::services::thing::Movement::stop_move(self, thing);
    }

    fn play_motion(&self, thing: Guid, motion_id: i32, speed: i32) {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(clips)) = (st.running.as_mut(), st.clips.as_mut()) else {
            return;
        };
        let Some(ti) = run.index_of(thing) else {
            return;
        };
        let Ok(m) = u16::try_from(motion_id) else {
            return;
        };
        let mut rng = st.rand.clone().expect("random generator");
        if let Some(a) = run.anims[ti].as_mut()
            && let Some(set) = a.set.clone()
        {
            let mut req = MotionRequest::game(m, LayerId::Base);
            req.speed = speed as f32;
            let _ = motion::request(&mut a.player, &set, clips, &req, &mut rng);
        }
    }

    fn has_motion(&self, thing: Guid, motion_id: i32) -> bool {
        let Ok(m) = u16::try_from(motion_id) else {
            return false;
        };
        self.on(thing, |r, ti, _| {
            r.anims[ti]
                .as_ref()
                .and_then(|a| a.set.as_ref())
                .is_some_and(|s| !s.run(m, false).is_empty())
        })
        .unwrap_or(false)
    }

    fn set_conversation_flag(&self, thing: Guid, on: bool) {
        let bit = self
            .st()
            .install
            .as_ref()
            .and_then(|i| i.codex.actor_flag2.value_of("THING_AF2_CONVERSATION"))
            .unwrap_or(0);
        // `natives actor` rev 19 §4.5: a conversation's start sets the alpha of
        // every dead player character with a model among its actors to 1 at once (as `SetAlpha(1, 0)`).
        if on
            && self.is_player_character(thing)
            && self.rpg_flag(thing, vtm_game::rpg::disciplines::world::Flag::Dead)
            && vtm_game::services::thing::RenderModel::has_model(self, thing)
        {
            vtm_game::services::thing::RenderModel::set_alpha(self, thing, 1.0, 0.0);
        }
        if bit == 0 {
            return;
        }
        let old = vtm_game::services::actor::ActorRecord::int_field(
            self,
            thing,
            vtm_game::services::actor::IntField::Flags2,
        );
        let new = if on { old | bit } else { old & !bit };
        vtm_game::services::actor::ActorRecord::set_int_field(
            self,
            thing,
            vtm_game::services::actor::IntField::Flags2,
            new,
        );
    }

    fn return_to_idle(&self, thing: Guid) {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return;
        };
        let Some(ti) = run.index_of(thing) else {
            return;
        };
        let mut rng = st.rand.clone().expect("random generator");
        crate::game::request_standard(install, run, ti, clips, &mut rng);
    }

    fn is_player_character(&self, thing: Guid) -> bool {
        self.on(thing, |r, ti, i| {
            Some(r.world.things[ti].thing_type) == i.codex.type_value("PLAYER")
        })
        .unwrap_or(false)
    }

    /// The weapons of a player-category participant (`conversation` rev 5 §2.5; the conversation calls this only
    /// for those participants, at the start unless `CONV_XFLAG_NOREMOVEWEAPONS` and in the teardown unless
    /// `CONV_XFLAG_NORESTOREWEAPONS`): removing them hides the model of the wielded weapon (not while the participant
    /// has `THING_AF2_WEAPONOVERRIDE` or `THING_AF2_WEAPONNOHANDS`: a scene's override weapon stays visible) and the
    /// model of the worn shield (in every case), and switches the hands variant of §2.4 on; restoring them shows both
    /// again and switches the hands off. Armour stays; the items stay worn.
    fn set_weapon_shown(&self, thing: Guid, shown: bool) {
        self.set_hands(thing, !shown);
        if !vtm_game::services::thing::RenderModel::has_model(self, thing) {
            return;
        }
        let shield = self.rpg().map_or(0, |r| r.items.worn_shield(thing));
        if shown {
            self.ext(thing, |e| {
                e.parts.weapon_hidden = false;
                e.parts.shield_hidden = None;
            });
            return;
        }
        use vtm_game::services::actor::{ActorRecord, IntField};
        let keep = self.af2_value("WEAPONOVERRIDE") | self.af2_value("WEAPONNOHANDS");
        let keeps_weapon = ActorRecord::int_field(self, thing, IntField::Flags2) & keep != 0;
        let wields = self.wield_model(thing).is_some();
        self.ext(thing, |e| {
            if wields && !keeps_weapon {
                e.parts.weapon_hidden = true;
            }
            if shield != 0 {
                e.parts.shield_hidden = Some(shield);
            }
        });
    }
}

impl Handle {
    /// The hands variant and `THING_AF2_USINGHANDS`. On: the extra model part
    /// `<model base name>_F.nod` is requested (once per model: the location's model cache keeps the result) and the bit
    /// is set only when the file exists. Off: the bit is cleared. Nothing when the bit is already in the requested state
    /// or the actor has no model. While on, the part is drawn with the model in its pose and the model's
    /// `fist_lshape` / `fist_rshape` meshes are hidden (`Running::hands`). Rev 6: the name carries `_<armour model>`
    /// when the actor wears body armour whose template has a model name (`christof_chain_F.nod`).
    pub fn set_hands(&self, thing: Guid, on: bool) {
        use vtm_game::rpg::conversation::hands;
        use vtm_game::services::actor::{ActorRecord, IntField};
        let Some(bit) = self
            .st()
            .install
            .as_ref()
            .and_then(|i| i.codex.actor_flag2.value_of("THING_AF2_USINGHANDS"))
        else {
            return;
        };
        let Some(model) = self
            .on(thing, |r, ti, _| r.world.things[ti].model.clone())
            .flatten()
        else {
            return;
        };
        let flags = ActorRecord::int_field(self, thing, IntField::Flags2);
        // Rev 6 §2.4: the middle part is the model name of the worn body armour (modifier 79), when it has one.
        let armour = self.worn_armour_model(thing);
        let (now_on, _) = hands::apply(flags & bit != 0, Some(on), || {
            let name = hands::variant_name(&model, armour.as_deref());
            let mut st = self.st();
            let st = &mut *st;
            match (st.running.as_mut(), st.install.as_ref()) {
                (Some(run), Some(install)) => run.assets.model(install, &name).is_some(),
                _ => false,
            }
        });
        // The part shown while the bit is set.
        let name = hands::variant_name(&model, armour.as_deref());
        self.on(thing, |r, ti, _| {
            if now_on {
                r.hands.insert(ti, name.clone());
            } else {
                r.hands.remove(&ti);
            }
        });
        let new = if now_on { flags | bit } else { flags & !bit };
        if new != flags {
            ActorRecord::set_int_field(self, thing, IntField::Flags2, new);
        }
    }
}

impl ConvSound for Handle {
    fn load(&self, sound: &[u8]) -> Option<LoadedSound> {
        if sound.is_empty() {
            return None;
        }
        let snd = self.0.sound.borrow().clone()?;
        let name = String::from_utf8_lossy(sound).into_owned();
        let (id, length_ms, locator) = snd.borrow_mut().load_voice(&name)?;
        // lipsync §1: the lip file is read once, when the sound is created (the sound system's request of the
        // sound's resolved path with its extension replaced, `sounds/dialog/christof_3_2_34.mp3` → `.nlp`).
        let track = snd.borrow_mut().lip_track(&name, true);
        self.st().sys.lips.loaded.insert(
            id,
            LoadedVoice {
                name: sound.to_vec(),
                track,
                duration: length_ms,
            },
        );
        Some(LoadedSound {
            id,
            length_ms,
            locator,
        })
    }

    fn play(&self, sound: u32, volume: f32) {
        let Some(snd) = self.0.sound.borrow().clone() else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut().play_voice(&mut log, t, sound, volume);
        self.st().streams.extend(log.events);
    }

    fn stop(&self, sound: u32) {
        let Some(snd) = self.0.sound.borrow().clone() else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut().stop_voice_stream(&mut log, t, sound);
        let mut st = self.st();
        st.streams.extend(log.events);
        st.sys.lips.free(sound);
    }

    fn release(&self, sound: u32) {
        self.st().sys.lips.free(sound);
        if let Some(snd) = self.0.sound.borrow().clone() {
            snd.borrow_mut().release_voice(sound);
        }
    }

    /// `conversation` §10.2, `lipsync` §3, §4: the speaker (an actor or the player character) follows the voice
    /// from now on: play time on the scene's real-time clock, end after the sound's duration in game time.
    /// A new voice replaces the thing's previous lip synchronisation. The line is the speaker's spoken line either way.
    fn start_lip_sync(&self, thing: Guid, sound: u32) {
        let Some(voice) = self.st().sys.lips.loaded.get(&sound).cloned() else {
            return;
        };
        // `natives actor` rev 13 §4.3: a conversation line spoken by the actor with a sound is a spoken line (it
        // starts whatever line plays and sets the end time anew).
        self.start_spoken_line(thing, voice.duration);
        self.start_speech(thing, sound, &voice);
    }

    fn set_ducked(&self, _on: bool) {
        // natives_misc §4.4 rule 2: every switch of the duck first cuts the music and ambient levels to whole
        // percents (the cut levels stay; the music level is kept in [0, 1]). The halved gain of the voices is the
        // sound system's (not built here).
        use vtm_game::services::misc::MusicAmbient;
        use vtm_script::natives::misc::Loop;
        for which in [Loop::Music, Loop::Ambient] {
            let mut l = vtm_game::rpg::conversation::timing::cut_level(self.loop_level(which));
            if matches!(which, Loop::Music) {
                l = l.clamp(0.0, 1.0);
            }
            self.set_loop_level(which, l);
        }
    }
}

impl ConvScreen for Handle {
    fn begin(&self) {
        self.ui_conv(ConvOp::Begin);
    }

    fn add_subtitle(&self, text: &[u8], color: [u8; 3]) {
        self.ui_conv(ConvOp::Subtitle(text.to_vec(), color));
    }

    fn add_answer(&self, text: &[u8]) {
        self.ui_conv(ConvOp::Answer(text.to_vec()));
    }

    fn clear_answers(&self) {
        self.ui_conv(ConvOp::ClearAnswers);
    }

    fn end(&self) {
        self.ui_conv(ConvOp::End);
    }
}

impl ConvScripts for Handle {
    fn instance_exists(&self, id: InstanceId) -> bool {
        self.host().is_some_and(|h| h.instance(id).is_some())
    }

    fn deliver(&self, event: &Event) {
        self.deliver_now(event);
    }

    fn net_progress(
        &self,
        action: u8,
        a: u32,
        b: u32,
        c: u32,
        d: u32,
        line: Option<(Option<&[u8]>, &[u8])>,
    ) {
        if self.net_client() {
            // `messages seq` §5.2: a conversation of the host's reports its progress (c = d = 0 at the end).
            let Ok(ui) = self.0.ui.try_borrow() else {
                return;
            };
            let Ok(mut l) = ui.net.try_borrow_mut() else {
                return;
            };
            if !l.remote_conversation {
                return;
            }
            let (c, d) = if action == 2 { (0, 0) } else { (c, d) };
            let mut body = vec![action];
            for v in [a, b, c, d] {
                body.extend_from_slice(&v.to_le_bytes());
            }
            l.out.push(crate::netplay::NetOut::Raw {
                msg: vtm_mpnet::packet::Msg::new(0x30, body),
                guaranteed: true,
            });
            if action == 2 {
                l.remote_conversation = false;
            }
            return;
        }
        // §5.3: the host's own conversation is heard by the client players near its player.
        if action <= 1
            && self.net_hosting()
            && let Some((speaker, key)) = line
        {
            let own = self.net_slot_player(0).unwrap_or(0);
            self.net_overheard(0, own, speaker, key);
        }
    }
}

impl Handle {
    /// `messages seq` §5.1 on the host: the conversation of a client slot's player: recorded for the slot and
    /// sent to it (`0x2e`: the file, the name and the start word 0, Q2343).
    fn net_start_remote_conversation(&self, k: u8, r: &ConversationRequest) -> bool {
        use vtm_mpnet::play_msg::Field;
        let mut body = Field::of(&r.file).0.to_vec();
        body.extend_from_slice(&Field::of(&r.name).0);
        body.extend_from_slice(&0u32.to_le_bytes());
        self.net_send(
            vtm_mpnet::session::To::Slot(k),
            vtm_mpnet::packet::Msg::new(0x2e, body),
            true,
        );
        if let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.host.conversations.insert(
                k,
                crate::netplay::NetConversation {
                    name: r.name.clone(),
                    file: r.file.clone(),
                    owner: r.owner as u32,
                    flags: r.flags,
                    starter: r.starter as u32,
                    npc: 0,
                },
            );
        }
        true
    }

    /// `messages seq` §5.3: a line of a conversation whose main character is `about` (the player of slot
    /// `speaking`), heard by every other client player in its location less than 800 units from it (`0x31`), and by
    /// the host's own player under the same rule when the conversation is a client's.
    pub(crate) fn net_overheard(
        &self,
        speaking: u8,
        about: Guid,
        speaker: Option<&[u8]>,
        key: &[u8],
    ) {
        use vtm_mpnet::play_msg::Field;
        let Some(l) = self.net_location_of(about) else {
            return;
        };
        let pos = |g: Guid| {
            self.run(|run, _| run.index_of(g).map(|ti| run.world.things[ti].position))
                .flatten()
        };
        let Some(at) = pos(about) else { return };
        let near = |g: Guid| {
            g != 0
                && self.net_location_of(g) == Some(l)
                && pos(g).is_some_and(|p| {
                    let d = [p[0] - at[0], p[1] - at[1], p[2] - at[2]];
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() < 800.0
                })
        };
        type Slots = (Vec<(u8, Guid)>, Vec<(u8, Vec<u8>)>);
        let (players, names): Slots = {
            let Ok(ui) = self.0.ui.try_borrow() else {
                return;
            };
            let Ok(link) = ui.net.try_borrow() else {
                return;
            };
            let all: Vec<&crate::netplay::NetPlayer> = link
                .host
                .own
                .iter()
                .chain(link.host.players.values())
                .collect();
            (
                all.iter().map(|p| (p.slot, p.thing as Guid)).collect(),
                all.iter().map(|p| (p.slot, p.name.clone())).collect(),
            )
        };
        let (kind, name) = match speaker.filter(|s| !s.is_empty()) {
            Some(s) => (0u8, s.to_vec()),
            None => (
                1u8,
                names
                    .iter()
                    .find(|(k, _)| *k == speaking)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default(),
            ),
        };
        let mut body = vec![kind];
        body.extend_from_slice(&Field::of(&name).0);
        body.extend_from_slice(&Field::of(key).0);
        let m = vtm_mpnet::packet::Msg::new(0x31, body);
        for (k, g) in players {
            if k == speaking || !near(g) {
                continue;
            }
            if k == 0 {
                self.net_show_overheard(&m.body);
            } else {
                self.net_send(vtm_mpnet::session::To::Slot(k), m.clone(), true);
            }
        }
    }

    /// `conversation` §25.3: an overheard line `0x31` shown as a subtitle: `<NAME> TEXT`, NAME the name key's text
    /// (kind 0) or the name as received, TEXT the voice table's text of the key (else the key).
    pub(crate) fn net_show_overheard(&self, body: &[u8]) {
        if body.len() < 65 {
            return;
        }
        let field = |b: &[u8]| -> Vec<u8> { b.iter().take_while(|&&x| x != 0).copied().collect() };
        let name = field(&body[1..33]);
        let key = field(&body[33..65]);
        let name = if body[0] == 0 {
            ConvData::text(self, &name)
        } else {
            name
        };
        let voice = ConvData::voice(self, &key);
        let text = if voice.text.is_empty() {
            key
        } else {
            voice.text
        };
        let mut line = Vec::with_capacity(name.len() + text.len() + 3);
        line.push(b'<');
        line.extend_from_slice(&name);
        line.extend_from_slice(b"> ");
        line.extend_from_slice(&text);
        let ms = 1_500 + vtm_game::rpg::conversation::timing::estimate_ms(&line);
        self.ui_conv(ConvOp::Overheard(line, ms));
    }

    /// `messages seq` §5.1 on a client: the host's conversation, started with the controlled character as main
    /// character, no npc, the received word as flags and no owner (no callback runs here); its progress is reported.
    pub(crate) fn net_conversation_from_host(&self, body: &[u8]) {
        if body.len() < 68 {
            return;
        }
        let field = |b: &[u8]| -> Vec<u8> { b.iter().take_while(|&&x| x != 0).copied().collect() };
        let file = field(&body[0..32]);
        let name = field(&body[32..64]);
        let flags = i32::from_le_bytes([body[64], body[65], body[66], body[67]]);
        let Some(me) = self
            .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
            .flatten()
        else {
            return;
        };
        if self.net_location_of(me).is_none() {
            return;
        }
        if let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.remote_conversation = true;
        }
        let ok = self.conv().is_some_and(|c| {
            c.start(vtm_game::rpg::conversation::StartRequest {
                owner: 0,
                name,
                file,
                flags,
                starter: me,
                npc: 0,
            })
        });
        if !ok
            && let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.remote_conversation = false;
        }
    }
}

impl Handle {
    /// `lipsync` §3, §4: the speaker (an actor or the player character) follows a voice from now on: play time on
    /// the scene's real-time clock, end after the sound's duration in game time. Nothing for another kind of thing; a
    /// new voice replaces the thing's previous lip synchronisation. `sound`: the voice handle (conversation,
    /// `PlayVoice`), which follows its lip track alone, or [`SAMPLE_VOICE`] with the sample voice's instance in
    /// `sample` (a foley `voice` sound, a `CodexSound` start with flag 0x100), which is listened to as well.
    pub(crate) fn start_lips(
        &self,
        thing: Guid,
        track: Option<Rc<Track>>,
        sound: u32,
        sample: Option<u64>,
        duration: u64,
    ) {
        let coming = sample.map(|_| Coming::default());
        let started = self.start_mouth(
            thing,
            track.clone(),
            coming.clone(),
            sound,
            sample,
            duration,
        );
        if let (true, Some(inst), Some(coming)) = (started, sample, coming) {
            let unheard = Unheard {
                coming,
                track,
                duration_ms: duration,
            };
            self.st().sys.lips.unheard.push((inst, unheard));
        }
    }

    /// The speaker says the words of a loaded voice from now on (conversation, `PlayVoice`): as
    /// [`Handle::start_lips`], with a mouth that is moved by them.
    pub(crate) fn start_speech(&self, thing: Guid, sound: u32, voice: &LoadedVoice) {
        let coming = Coming::default();
        let (track, duration) = (voice.track.clone(), voice.duration);
        if !self.start_mouth(
            thing,
            track.clone(),
            Some(Arc::clone(&coming)),
            sound,
            None,
            duration,
        ) {
            return;
        }
        let recording = self
            .0
            .sound
            .borrow()
            .as_ref()
            .and_then(|s| s.try_borrow().ok()?.voice_recording(sound));
        let lines = self.spoken_lines();
        let unheard = Unheard {
            coming,
            track,
            duration_ms: duration,
        };
        unheard.work_out(lines.of(&voice.name), recording);
    }

    /// The words of the voices, read once.
    fn spoken_lines(&self) -> Rc<Lines> {
        let mut st = self.st();
        let st = &mut *st;
        let read = || Rc::new(st.install.as_ref().map(Lines::read).unwrap_or_default());
        Rc::clone(st.sys.lips.lines.get_or_insert_with(read))
    }

    /// Whether a lip synchronisation started.
    fn start_mouth(
        &self,
        thing: Guid,
        track: Option<Rc<Track>>,
        mouth: Option<Coming>,
        sound: u32,
        sample: Option<u64>,
        duration: u64,
    ) -> bool {
        let clocks = self
            .on(thing, |r, ti, i| {
                let ty = Some(r.world.things[ti].thing_type);
                let speaks =
                    ty == i.codex.type_value("ACTOR") || ty == i.codex.type_value("PLAYER");
                speaks.then_some((r.scene.real_ms, r.scene.game_ms))
            })
            .flatten();
        let Some((real, game)) = clocks else {
            return false;
        };
        LipSync::start(track, mouth, sound, real, game, duration)
            .is_some_and(|l| self.st().sys.lips.start(thing, l, sample, game))
    }

    /// The lip track of a sound effect started on a thing as a sample (its `Resource::Sound` lookup, `lipsync`
    /// §1): the one the sound system read when it created the sound.
    pub(crate) fn sample_lip_track(&self, name: &str) -> Option<Rc<Track>> {
        let snd = self.0.sound.borrow().clone()?;
        snd.borrow_mut().lip_track(name, false)
    }

    /// Ends the lip synchronisations whose sample voice has stopped (before the frame's mouth shapes), and listens to
    /// those that have just started.
    pub fn end_stopped_lip_voices(&self) {
        let unheard = std::mem::take(&mut self.st().sys.lips.unheard);
        let lines = (!unheard.is_empty()).then(|| self.spoken_lines());
        let snd = self.0.sound.borrow().clone();
        for (inst, voice) in unheard {
            let found = snd.as_ref().and_then(|s| s.borrow().sample_recording(inst));
            let (name, recording) = found.unzip();
            let words = lines
                .as_deref()
                .zip(name.as_ref())
                .map_or(&[][..], |(l, n)| l.of(n.as_bytes()));
            voice.work_out(words, recording);
        }
        let Some(snd) = snd else { return };
        let snd = snd.borrow();
        self.st()
            .sys
            .lips
            .end_stopped_samples(|inst| snd.instance_playing(inst));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Live;
    use crate::{data::GameData, hooks::EventLog, sound::SoundSystem};
    use std::time::{Duration, Instant};
    use vtm_game::anim::pose::BonePose;
    use vtm_game::rpg::conversation::lips;
    use vtm_game::world::Install;

    /// Real lines and a real cry from the sound to the turn of the player character's jaw.
    #[test]
    #[ignore = "uses the local game archives"]
    fn the_player_speaks() {
        const FRAME: u64 = 16;
        let path = std::env::var_os("VTM_DATA").unwrap();
        let path = std::path::Path::new(&path);
        let mut install = Install::open(path).unwrap();
        let world = install
            .chronicle_location(b"p1_egnt.nil", None, 0, b"christof")
            .unwrap();
        let hero = world.party[0];
        let run = crate::game::rehearsal_unseen(&install, world);
        let guid = run.guid(hero);
        let bones = run.anims[hero].as_ref().unwrap().model.bones.len();
        let h = Handle(Live::new(Default::default()));
        {
            let mut st = h.st();
            st.install = Some(install);
            st.running = Some(run);
        }
        let data = GameData::open(path, None);
        let sound = Rc::new(std::cell::RefCell::new(SoundSystem::new(
            data,
            Default::default(),
            None,
            None,
        )));
        *h.0.sound.borrow_mut() = Some(Rc::clone(&sound));

        // The jaw of the next frame, in degrees.
        let step = || {
            h.end_stopped_lip_voices();
            let mut st = h.st();
            let st = &mut *st;
            let run = st.running.as_mut().unwrap();
            run.scene.advance(FRAME as u32, FRAME as u32);
            let adds = lip_additions(&mut st.sys.lips, run);
            let mut pose = vec![BonePose::default(); bones];
            if let Some(adds) = adds.things.get(&hero) {
                lips::add_to_pose(&mut pose, adds);
            }
            let turned: Vec<f32> = pose.iter().map(|b| b.rotation[0]).collect();
            turned
                .iter()
                .copied()
                .fold(0.0, |a: f32, b| if b.abs() > a.abs() { b } else { a })
        };
        // The curve is worked out within a frame or two; a debug build needs longer.
        let ready = || {
            let start = Instant::now();
            while h
                .st()
                .sys
                .lips
                .active
                .values()
                .any(|l| l.mouth.as_ref().is_some_and(|m| m.get().is_none()))
            {
                assert!(start.elapsed() < Duration::from_secs(20));
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let fastest = |jaw: &[f32]| {
            let steps = jaw.windows(2).map(|w| (w[1] - w[0]).abs());
            steps.fold(0.0, f32::max) * 1000.0 / FRAME as f32
        };

        let lines = h.spoken_lines();
        for name in ["christof_3_2_34", "Christof_37_3_1345"] {
            assert!(!lines.of(name.as_bytes()).is_empty(), "no words for {name}");
            let clip = ConvSound::load(&h, name.as_bytes()).unwrap();
            let frames = clip.length_ms / FRAME;
            ConvSound::play(&h, clip.id, 1.0);
            ConvSound::start_lip_sync(&h, guid, clip.id);
            ready();
            let jaw: Vec<f32> = (0..frames + 20).map(|_| step()).collect();
            let widest = jaw.iter().copied().fold(0.0, f32::min);
            println!(
                "{name}: {frames} frames, widest {widest:.1}, fastest {:.0}",
                fastest(&jaw)
            );
            assert!((-17.0..-4.0).contains(&widest), "{widest}");
            assert!(fastest(&jaw) < 230.0);
            assert_eq!(jaw[jaw.len() - 5..], [0.0; 5], "at rest after the line");
            assert!(h.st().sys.lips.shown.is_empty());

            // The same line, cut off where the mouth is open.
            ConvSound::start_lip_sync(&h, guid, clip.id);
            ready();
            let at = jaw.iter().position(|&x| x < widest * 0.7).unwrap();
            let mut cut: Vec<f32> = (0..=at).map(|_| step()).collect();
            ConvSound::stop(&h, clip.id);
            cut.extend((0..12).map(|_| step()));
            assert!(
                cut[at] < widest * 0.6 && cut[at + 2] < 0.0,
                "it lets go softly"
            );
            assert_eq!(cut[cut.len() - 1], 0.0);
        }

        // A cry without words, started as a sample.
        let name = "Christof_Grunt_11";
        let mut log = EventLog::default();
        let (inst, ms) = {
            let mut s = sound.borrow_mut();
            let ms = s.sample_duration_ms(name).unwrap();
            (s.request_2d(&mut log, 0, name, 1.0, 1).unwrap(), ms)
        };
        h.start_lips(guid, None, SAMPLE_VOICE, Some(inst), ms);
        assert_eq!(h.st().sys.lips.unheard.len(), 1);
        step();
        ready();
        let jaw: Vec<f32> = (0..ms / FRAME + 20).map(|_| step()).collect();
        let widest = jaw.iter().copied().fold(0.0, f32::min);
        println!(
            "{name}: {ms} ms, widest {widest:.1}, fastest {:.0}",
            fastest(&jaw)
        );
        assert!((-17.0..-4.0).contains(&widest), "{widest}");
        assert_eq!(jaw[jaw.len() - 1], 0.0);
        sound.borrow_mut().stop_instance(&mut log, 0, inst);
    }
}
