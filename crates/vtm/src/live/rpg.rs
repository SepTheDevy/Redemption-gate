//! The M6 gameplay systems in the live engine (m6-int-scn): the headless systems of `vtm_game::rpg` and
//! `vtm_game::ai` run over the live state through their engine ports, implemented here on [`Handle`].
//!
//! * [`Rpg`]: the systems of one game (made when the install is opened) and the engine-side state their ports need
//!   (script instances of effects and disciplines, action times, marks that have no Codex flag).
//! * `impl DisciplineWorld for Handle`: `disciplines` (effects, casting, blood pool, frenzy, feeding).
//!
//! Borrow discipline as in [`super`]: every port method takes and releases its own borrow of the state; a system
//! method is never called while a borrow of the state is held.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::{Rc, Weak};

use vtm_game::anim::random::RandomSource;
use vtm_game::rpg::combat::types::ActorKind;
use vtm_game::rpg::disciplines::world::{
    Bark, CastMotion, DisciplineWorld, EndReason, FeedMotion, FeedStage, Flag,
};
use vtm_game::rpg::disciplines::{Disciplines, Id};
use vtm_game::services::actor::{ActorClans, ActorCombat, ActorStats};
use vtm_script::bridge::{Guid, InstanceId};
use vtm_script::events::{Arg, Callback, Event, Target};

/// The distances (minDist, maxDist) a discipline's sound at a thing carries: the
/// distance law of such a sound played on a 2-D voice.
const DISCIPLINE_SOUND_DISTANCES: (f32, f32) = (200.0, 5000.0);
use vtm_script::natives::actor::{CastTarget, Layer};

use super::Handle;

/// The motion identities of the four cast animations of `game.ndd` (`cast` 0 general, 1 hands, 2 throw, 3 spit;
/// `nms_keys.tsv`: `spell`, `handsspell`, `throwspell`, `spitspell`).
const CAST_MOTIONS: [i32; 4] = [145, 146, 147, 148];

/// The AI's feeding hold Lf: 5,000 ms.
const FEED_HOLD_MS: f32 = 5_000.0;

/// The Codex constants the ports pass to scripts, read from `Codex.class` of the install by name.
#[derive(Default)]
pub struct Consts(HashMap<String, i32>);

impl Consts {
    fn read(i: &vtm_game::world::Install) -> Consts {
        for (_, m) in i.res.all_archives() {
            if !m.file_name.eq_ignore_ascii_case(b"Codex.nob") {
                continue;
            }
            let entries = m.archive.entries();
            let Some(k) = entries
                .iter()
                .position(|e| e.name.eq_ignore_ascii_case(b"Codex.class"))
            else {
                continue;
            };
            let Ok(bytes) = m.archive.member_bytes(k) else {
                continue;
            };
            let Ok(info) = vtm_script::host::classfile::parse(&bytes) else {
                continue;
            };
            return Consts(
                info.fields
                    .into_iter()
                    .filter_map(|f| match f.constant {
                        Some(vtm_script::host::classfile::ConstValue::Int(v)) => Some((f.name, v)),
                        _ => None,
                    })
                    .collect(),
            );
        }
        Consts::default()
    }

    /// The value of a Codex constant, if the class declares it.
    pub fn get(&self, name: &str) -> Option<i32> {
        self.0.get(name).copied()
    }
}

/// The gameplay systems of one game and the engine state of their ports.
pub struct Rpg {
    pub disc: Disciplines,
    pub ai: super::ai::AiPart,
    pub combat: super::combat::CombatPart,
    /// The item system.
    pub items: super::items::Items,
    /// The party system and the `SetupAdvance` / `Advance` request.
    pub party: super::party::Party,
    pub advance: RefCell<vtm_game::rpg::party::AdvanceSetup>,
    pub consts: Consts,
    /// The script instance of each running effect, by effect id (contract §3.4).
    effect_scripts: RefCell<HashMap<i32, InstanceId>>,
    /// The script instance of each discipline an actor has, by (actor, class) (contract §3.5).
    disc_scripts: RefCell<HashMap<(Guid, String), InstanceId>>,
    /// The time from which an actor may start a new action (game ms).
    action_time: RefCell<HashMap<Guid, u64>>,
    /// Marks without a Codex flag (an actor feeding).
    marks: RefCell<HashSet<(Guid, u8)>>,
    /// Actors whose cast motion has reached its cast tag in this frame's thing updates.
    pub cast_tags: RefCell<Vec<Guid>>,
}

impl Rpg {
    /// The effect script objects of restored effect instances follow the instances to their saved ids (each pair
    /// (id given at the restore, saved id) at once; [`Disciplines::restore_effect_ids`]).
    pub fn rekey_effect_scripts(&self, pairs: &[(i32, i32)]) {
        let mut scripts = self.effect_scripts.borrow_mut();
        let moved: Vec<(i32, InstanceId)> = pairs
            .iter()
            .filter(|&&(given, saved)| saved > 0 && saved != given)
            .filter_map(|&(given, saved)| scripts.remove(&given).map(|inst| (saved, inst)))
            .collect();
        scripts.extend(moved);
    }

    pub fn new(install: &vtm_game::world::Install, live: std::rc::Weak<super::Live>) -> Rpg {
        let items = super::items::items(live.clone(), install);
        let party = super::party::party(live, install);
        // items §8.1: the shared generator is seeded when the treasure file is read at start-up (the local time
        // within the hour; 0 under the pinned clock of test mode).
        items.seed(0);
        Rpg {
            disc: Disciplines::from_tables(&install.tables),
            ai: super::ai::AiPart::new(install),
            combat: super::combat::CombatPart::default(),
            items,
            party,
            advance: RefCell::default(),
            consts: Consts::read(install),
            effect_scripts: RefCell::default(),
            disc_scripts: RefCell::default(),
            action_time: RefCell::default(),
            marks: RefCell::default(),
            cast_tags: RefCell::default(),
        }
    }
}

/// Where a [`Flag`] is kept: a `THING_AF_*`, `THING_AF2_*` or `THING_FLAG_*` bit, or an engine mark.
enum FlagHome {
    Af(&'static str),
    Af2(&'static str),
    Thing(&'static str),
    Mark(u8),
}

/// The layout of the feeding bar.
const FEED_BAR: &str = "feedBar.nui";

fn flag_home(f: Flag) -> FlagHome {
    use FlagHome::*;
    match f {
        Flag::Dead => Af("DEAD"),
        Flag::Staked => Af("STAKED"),
        Flag::NoDisc => Af("NODISC"),
        Flag::NoShapeDisc => Af("NOSHAPEDISC"),
        Flag::NoBleed => Af("NOBLEED"),
        Flag::NoFeed => Af("NOFEED"),
        Flag::Ethereal => Af("ETHEREAL"),
        Flag::TalkTo => Af("TALKTO"),
        Flag::Pickup => Af("PICKUP"),
        Flag::Neutral => Af("NEUTRAL"),
        Flag::FastDrinker => Af("FASTDRINKER"),
        Flag::Restrained => Af2("RESTRAINED"),
        Flag::Limping => Af2("LIMPING"),
        Flag::IsBeheaded => Af2("ISBEHEADED"),
        Flag::ScrollCast => Af2("SCROLLCAST"),
        Flag::PermaFrenzy => Af2("PERMAFRENZY"),
        Flag::Targetted => Thing("TARGETTED"),
        Flag::HumanityTrack => Af("HUMANITYTRACK"),
        Flag::HumanityLoss => Af("HUMANITYLOSS"),
        Flag::Feeding => Mark(0),
    }
}

thread_local! {
    /// The gameplay systems last made on this thread ([`Handle::open_rpg`]), for the free functions of the motion
    /// choice that have no handle.
    static CURRENT_RPG: RefCell<Weak<Rpg>> = const { RefCell::new(Weak::new()) };
}

/// Whether the brain of `g` is in `AI_MODE_ENEMY`; false
/// without systems or brain.
pub(crate) fn brain_in_enemy_mode(g: Guid) -> bool {
    CURRENT_RPG
        .with(|c| c.borrow().upgrade())
        .is_some_and(|r| r.ai.ai.mode(g) == Some(vtm_game::ai::Mode::Enemy))
}

impl Handle {
    /// The gameplay systems, once the install is open.
    pub fn rpg(&self) -> Option<Rc<Rpg>> {
        self.0.rpg.borrow().clone()
    }

    /// The feeding rows of a cancelled action of `a`: its feed
    /// ends as `StopFeeding`, a feed on it ends (it is freed), its approach to feed ends. Whether one ended.
    pub fn cancel_feeding(&self, a: Guid) -> bool {
        self.rpg().is_some_and(|r| r.disc.cancel_feeding(self, a))
    }

    /// Makes the systems for the opened install (once).
    pub fn open_rpg(&self) {
        if self.0.rpg.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(&self.0);
        let rpg = {
            let st = self.st();
            st.install.as_ref().map(|i| Rc::new(Rpg::new(i, weak)))
        };
        CURRENT_RPG.with(|c| *c.borrow_mut() = rpg.as_ref().map_or_else(Weak::new, Rc::downgrade));
        *self.0.rpg.borrow_mut() = rpg;
    }

    fn now_ms_u64(&self) -> u64 {
        self.st().game_ms.max(0) as u64
    }

    fn type_is(&self, t: Guid, suffix: &str) -> bool {
        self.on(t, |r, ti, i| {
            i.codex.type_value(suffix) == Some(r.world.things[ti].thing_type)
        })
        .unwrap_or(false)
    }

    fn af2_bits(&self, a: Guid) -> i32 {
        self.st()
            .sys
            .actor
            .ext
            .get(&a)
            .and_then(|e| e.flags2)
            .unwrap_or(0)
    }

    pub(crate) fn af2_value(&self, name: &str) -> i32 {
        self.run(|_, i| i.codex.actor_flag2_value(name).unwrap_or(0))
            .unwrap_or(0)
    }

    /// Reads a [`Flag`] of a thing.
    pub fn rpg_flag(&self, t: Guid, f: Flag) -> bool {
        match flag_home(f) {
            FlagHome::Af(n) => self
                .on(t, |r, ti, i| {
                    r.world.things[ti].actor_flags & i.codex.actor_flag(n) != 0
                })
                .unwrap_or(false),
            FlagHome::Af2(n) => {
                let v = self.af2_value(n);
                v != 0 && self.af2_bits(t) & v != 0
            }
            FlagHome::Thing(n) => self
                .on(t, |r, ti, i| {
                    r.world.things[ti].flags & i.codex.flag(n) != 0
                })
                .unwrap_or(false),
            FlagHome::Mark(m) => self
                .rpg()
                .is_some_and(|s| s.marks.borrow().contains(&(t, m))),
        }
    }

    /// Sets or clears a [`Flag`] of a thing.
    pub fn set_rpg_flag(&self, t: Guid, f: Flag, on: bool) {
        if matches!(f, Flag::Limping) {
            // `hud` §6 rev 3: `head_hurt` while the member limps, `head_idle` again after.
            let was = self.rpg_flag(t, Flag::Limping);
            if was != on {
                self.head_motion(t, if on { b"head_hurt" } else { b"head_idle" });
            }
        }
        match flag_home(f) {
            FlagHome::Af(n) => {
                self.on(t, |r, ti, i| {
                    let bit = i.codex.actor_flag(n);
                    let th = &mut r.world.things[ti];
                    if on {
                        th.actor_flags |= bit;
                    } else {
                        th.actor_flags &= !bit;
                    }
                    if n == "DEAD" {
                        r.sim.things[ti].dead = on;
                    }
                });
            }
            FlagHome::Af2(n) => {
                let v = self.af2_value(n);
                if v == 0 {
                    return;
                }
                let mut st = self.st();
                let e = st.sys.actor.ext.entry(t).or_default();
                let w = e.flags2.unwrap_or(0);
                e.flags2 = Some(if on { w | v } else { w & !v });
            }
            FlagHome::Thing(n) => {
                self.on(t, |r, ti, i| {
                    let bit = i.codex.flag(n);
                    if on {
                        r.world.things[ti].flags |= bit;
                    } else {
                        r.world.things[ti].flags &= !bit;
                    }
                });
            }
            FlagHome::Mark(m) => {
                if let Some(s) = self.rpg() {
                    let mut marks = s.marks.borrow_mut();
                    if on {
                        marks.insert((t, m));
                    } else {
                        marks.remove(&(t, m));
                    }
                }
            }
        }
    }

    /// A 3-D sound of the game on a thing (not a script sound).
    pub fn game_sound_3d(&self, at: Guid, name: &str, volume: f32) {
        let Some(sound) = self.0.sound.borrow().clone() else {
            return;
        };
        let Some((pos, key)) = self.on(at, |r, ti, _| {
            (r.world.things[ti].position, r.world.things[ti].key.text())
        }) else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        // `load` rev 28 §10: the game's own sound at a thing carries distances like a script's (a
        // discipline's sound 200 and 5000), so a stereo or MP3 one on a 2-D voice takes the distance law.
        let inst = sound.borrow_mut().request_3d_law(
            &mut log,
            t,
            name,
            volume,
            1,
            pos,
            Some(key),
            DISCIPLINE_SOUND_DISTANCES,
        );
        if inst.is_some() {
            self.sound_linked(at);
        }
        self.st().streams.extend(log.events);
    }

    /// A 2-D sound of the game.
    pub fn game_sound_2d(&self, name: &str, volume: f32) {
        let Some(sound) = self.0.sound.borrow().clone() else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        let _ = sound.borrow_mut().request_2d(&mut log, t, name, volume, 1);
        self.st().streams.extend(log.events);
    }

    /// The level start: the start effects of the location's things, in world
    /// order, through the effects system (ids from its game-wide counter), and the player characters' disciplines
    /// and quick slots from their character file. A thing registered before (a world brought
    /// live again) keeps its effects.
    pub fn register_start_effects(&self) {
        let Some(rpg) = self.rpg() else { return };
        let list: Vec<(Guid, Vec<(String, i32)>)> = self
            .run(|r, _| {
                let mut v = Vec::new();
                for ti in 0..r.world.things.len() {
                    if !r.gone[ti] {
                        let g = r.guid(ti);
                        v.push((g, std::mem::take(&mut r.world.things[ti].effects)));
                    }
                }
                v
            })
            .unwrap_or_default();
        for (g, effects) in list {
            let known = !rpg.disc.effects(g).is_empty();
            if known {
                continue;
            }
            for (name, level) in effects {
                rpg.disc.start_effect(
                    self,
                    g,
                    &name,
                    vtm_script::natives::actor::Magnitude::Level(level),
                    0,
                    0,
                );
            }
        }
        // The default player's character file: its disciplines and quick slots.
        let player = self
            .run(|r, _| {
                let c = r.world.character.clone()?;
                let p = *r.world.party.first()?;
                Some((r.guid(p), c))
            })
            .flatten();
        if let Some((g, c)) = player
            && rpg.disc.instances(g).is_empty()
        {
            for d in c.disciplines.iter().filter(|d| d.known) {
                let name = String::from_utf8_lossy(&d.name).into_owned();
                rpg.disc.learn(g, &name, d.level);
                if let Some(q) = d.quick {
                    rpg.disc.set_discipline_slot(g, &name, q);
                }
            }
        }
    }

    /// A thing created while the location runs: its `create` foley
    /// ([`Handle::play_create_foley`]), its start effects and its brain.
    pub fn rpg_thing_created(&self, g: Guid) {
        self.play_create_foley(g);
        // `load` §4.4 rev 12: after the foley, the `create` motion request (with the speed draw of a
        // `variable` clip) and the standard motion; then the default weapon, the start effects and the brain.
        self.bring_alive_rest_of(g);
        let Some(rpg) = self.rpg() else { return };
        let effects = self
            .on(g, |r, ti, _| {
                std::mem::take(&mut r.world.things[ti].effects)
            })
            .unwrap_or_default();
        for (name, level) in effects {
            rpg.disc.start_effect(
                self,
                g,
                &name,
                vtm_script::natives::actor::Magnitude::Level(level),
                0,
                0,
            );
        }
        self.register_item(&rpg, g);
        self.player_created(g);
        self.create_brain(g);
        self.combat_thing_created(g);
    }

    /// The animation steps of bringing a created thing alive that follow its `create` foley (`game::bring_alive_rest`).
    fn bring_alive_rest_of(&self, g: Guid) {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return;
        };
        let Some(ti) = run.index_of(g) else {
            return;
        };
        let Some(mut rng) = st.rand.clone() else {
            return;
        };
        crate::game::bring_alive_rest(install, run, ti, clips, &mut rng, false);
    }

    /// `load` §4.4 rev 11, `combat` §11.1 and §15 rev 11: a thing brought alive plays the `create` event of its
    /// foley set (template id 6, or the set a script gave it); with several entries this is one draw of the shared
    /// C-library generator, at that moment, before anything the thing does in its first update (for an explosion:
    /// before the chance draw of its first `CREATE`). O for a scripted `exp_hazmat` (`expGrenade.nag`, two entries;
    /// `rand_walk.tsv` `bnote` / `ievent`). Its place among the steps of bringing a thing alive (`load` rev 12 §4.4,
    /// Q85): after the brain is made and the first `create` request of a render-flag-256 thing, before the `create`
    /// motion's request, the default weapon, the start effects and the script's `created`.
    pub fn play_create_foley(&self, g: Guid) {
        if let Some(create) = vtm_formats::ent::foley::event_of(b"create") {
            self.play_foley_event(g, i32::from(create.index()));
        }
    }

    /// The `create` foley of the scene things a location start brings alive ([`Handle::play_create_foley`],
    /// `load` §4.4 rev 12), one thing after the other in world order (scene-record order), after their foley sets
    /// are loaded. No shipped scene thing has a set with `create` entries (`load` §4.4: only explosion and
    /// projectile sets), so with the shipped data this plays nothing and makes no draw (O: `m6/rand_start_probe10`);
    /// the rule's place of each foley between the thing's two `create` requests is therefore not observable at a
    /// location start, and the motions of the start (`game::level_start_motions`) come first here.
    pub fn start_create_foleys(&self) {
        let things: Vec<Guid> = self
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti])
                    .map(|ti| r.guid(ti))
                    .collect()
            })
            .unwrap_or_default();
        for g in things {
            self.play_create_foley(g);
        }
    }

    /// The dump's `effects` of an actor.
    pub fn dump_effects(&self, g: Guid) -> Option<Vec<(String, i32)>> {
        let rpg = self.rpg()?;
        let mut v = rpg.disc.effect_names(g);
        v.sort();
        Some(v)
    }

    /// The `THING_AF2_*` names of an actor's second flag word (the dump's `aflags`, `neutral dump` §5.3).
    pub fn dump_af2(&self, g: Guid) -> Vec<String> {
        let w = self.af2_bits(g) as u32;
        if w == 0 {
            return Vec::new();
        }
        self.run(|_, i| i.codex.actor_flag2.bit_names(w, &[]))
            .unwrap_or_default()
    }

    /// The dump's `disc` of an actor: discipline name (lower case) to its quick slot 1..5.
    pub fn dump_disc(&self, g: Guid) -> Option<BTreeMap<String, i64>> {
        let rpg = self.rpg()?;
        Some(
            rpg.disc
                .instances(g)
                .iter()
                .filter(|i| (1..=5).contains(&i.slot))
                .map(|i| {
                    (
                        rpg.disc.catalogue.get(i.def).name.to_ascii_lowercase(),
                        i64::from(i.slot),
                    )
                })
                .collect(),
        )
    }

    /// One update of the disciplines system for every actor of the location, in update order.
    pub fn update_disciplines(&self) {
        let Some(rpg) = self.rpg() else { return };
        let tags = std::mem::take(&mut *rpg.cast_tags.borrow_mut());
        if !tags.is_empty() {
            // The frame's update order (the most recently entered first, `ai` §4.3): a cast point fires inside its
            // caster's update, so the links it makes are composed now when their top-most parent is
            // the caster or is updated after it.
            let place: HashMap<Guid, usize> = self
                .run(|r, _| {
                    r.entry_order()
                        .into_iter()
                        .rev()
                        .enumerate()
                        .map(|(k, g)| (g, k))
                        .collect()
                })
                .unwrap_or_default();
            for g in tags {
                let since = self.links_made();
                rpg.disc.cast_point(self, g);
                let at = place.get(&g).copied();
                self.compose_links_since(since, &|t| {
                    at.is_some_and(|a| place.get(&t).is_some_and(|&k| k >= a))
                });
            }
        }
        let actors: Vec<Guid> = self
            .run(|r, i| {
                let (a, p) = (i.codex.type_value("ACTOR"), i.codex.type_value("PLAYER"));
                // The things of a world update in the reverse order of their entry.
                r.entry_order()
                    .into_iter()
                    .rev()
                    .filter(|&g| {
                        r.index_of(g).is_some_and(|ti| {
                            let ty = Some(r.world.things[ti].thing_type);
                            !r.gone[ti] && (ty == a || ty == p)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        for g in actors {
            rpg.disc.update_actor_after_pass(self, g);
        }
    }

    /// The script instance of an actor's discipline, made on first use (contract §3.5).
    fn disc_instance(&self, a: Guid, script: &str) -> Option<InstanceId> {
        let rpg = self.rpg()?;
        let key = (a, script.to_string());
        if let Some(&id) = rpg.disc_scripts.borrow().get(&key) {
            return Some(id);
        }
        let host = self.host()?;
        let id = host.add_discipline(script, a)?;
        rpg.disc_scripts.borrow_mut().insert(key, id);
        Some(id)
    }

    fn end_reason_value(&self, r: EndReason) -> i32 {
        // `natives actor` §6.1 (rev 7): every way an effect ends (removal, expiry, end-all, creator death,
        // negation) sends the reason 2.
        let _ = r;
        2
    }

    fn feed_stage_value(&self, s: FeedStage) -> i32 {
        let name = match s {
            FeedStage::Start => "ACTORFEED_STATUS_START",
            FeedStage::InProgress => "ACTORFEED_STATUS_INPROGRESS",
            FeedStage::Stopped => "ACTORFEED_STATUS_STOPPED",
            FeedStage::StopKilled => "ACTORFEED_STATUS_STOPKILLED",
        };
        self.rpg()
            .and_then(|r| r.consts.get(name))
            .unwrap_or_default()
    }
}

/// The "being fed" motion of a victim's motion set.
const EMBRACED_MOTION: u16 = 120;

impl DisciplineWorld for Handle {
    fn now_ms(&self) -> u64 {
        self.now_ms_u64()
    }

    // `disciplines` §2.3: the console's `freecasting` makes every cast free.
    fn free_casting(&self) -> bool {
        self.0
            .console_settings
            .borrow()
            .switch(vtm_game::ui::console::Switch::FreeCasting)
    }

    // `disciplines` §2.2: `freecasting` also skips the requirement test of player characters (`console`
    // rev 5 §7).
    fn ignore_requirements(&self) -> bool {
        self.free_casting()
    }

    // `console` rev 5 §7: the recompute of an effect type replaces a level `setdetect` / `sethide` set.
    fn effect_value_changed(&self, a: Id, kind: u32, _subtype: u32, _value: f32) {
        self.0
            .console_settings
            .borrow_mut()
            .effects_recomputed(a, kind);
    }

    // `natives actor` rev 13 §4.3 "can bark" (the spoken line on the game clock).
    fn can_bark(&self, a: Id) -> bool {
        Handle::can_bark(self, a)
    }

    // `disciplines` §3.6: the scroll is used up at the cast point while the caster still holds it.
    fn use_up_scroll(&self, a: Id, item: Id) -> bool {
        let Some(rpg) = self.rpg() else { return false };
        if rpg.items.hand(a) != Some(item) {
            return false;
        }
        rpg.items.use_up_held(a, item);
        true
    }

    // ---- the AI hooks ----

    // An AI-mode effect (types 23, 25, 26, 27, 28, 32) starts toward its creator, or the last one of its type ends.
    fn ai_mode_effect(&self, a: Id, kind: u32, creator: Id, on: bool) {
        let Some(rpg) = self.rpg() else { return };
        if on {
            rpg.ai.ai.effect_started(self, a, kind as i32, creator);
        } else {
            let table = &rpg.disc.effect_table;
            // A type-28 effect started while the actor was already dominated (the quiet quirk, `natives actor`
            // §6.2) never made the domination, so it does not keep it (O `m5/natives_actor_probe` `scn_unpossessed`:
            // the camera is the player's again after the first removal).
            let left = rpg
                .disc
                .effects(a)
                .iter()
                .any(|e| table.get(e.def).kind == kind && !e.quiet);
            if !left {
                rpg.ai.ai.effect_ended(self, a, kind as i32);
            }
        }
    }

    fn ai_dominated(&self, a: Id) -> bool {
        self.rpg()
            .and_then(|r| r.ai.ai.get(a, |b| b.dominated_by != 0))
            .unwrap_or(false)
    }

    fn ai_frenzy(&self, a: Id, on: bool) {
        // `messages thing` §6.2: the clients see the frenzy start (23) and end (24).
        let action = if on {
            super::netrpg::act::FRENZY_ON
        } else {
            super::netrpg::act::FRENZY_OFF
        };
        self.net_action(a, action, 0, [0.0; 3], 0);
        let Some(rpg) = self.rpg() else { return };
        if on {
            rpg.ai.ai.frenzy_started(self, a);
        } else {
            rpg.ai.ai.frenzy_ended(self, a);
        }
    }

    fn ai_attacked(&self, a: Id, by: Id) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.attacked(self, a, by);
        }
    }

    fn ai_has_target(&self, a: Id) -> bool {
        self.rpg().is_some_and(|r| r.ai.ai.target(a) != 0)
    }

    fn has_ai_class(&self, a: Id) -> bool {
        self.rpg().is_some_and(|r| r.ai.ai.has_brain(a))
    }

    // `disciplines` §8.3: an AI feeder stops after 4,000 (a party character 9,000) + U_e·Lf ms, Lf the AI's
    // feeding hold of 5,000 ms. Rev 11: that time is the feeder's next think step, which
    // the controlled character does not make; the feeding update counts it only while the feeder is not controlled.
    fn ai_feed_duration(&self, a: Id) -> Option<f32> {
        self.has_ai_class(a).then_some(FEED_HOLD_MS)
    }

    fn ai_feed_victim(&self, feeder: Id, victim: Id) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.feed_victim(self, feeder, victim);
        }
    }

    fn ai_feed_wait(&self, feeder: Id, u: f64) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.feed_wait(self, feeder, u);
        }
    }

    fn cast_attack_target(&self, a: Id, t: Option<Id>) {
        self.note_action_target(a, t);
    }

    fn cast_attack_point(&self, a: Id, p: [f32; 3]) {
        self.note_attack_point(a, p);
    }

    fn ai_feed_ended(&self, feeder: Id, victim: Id) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.feed_ended(self, feeder, victim);
        }
    }

    fn is_walking(&self, a: Id) -> bool {
        self.on(a, |r, ti, _| r.sim.walk(ti).is_some())
            .unwrap_or(false)
    }

    fn ai_dazed(&self, a: Id) -> bool {
        self.rpg()
            .is_some_and(|r| r.ai.ai.mode(a) == Some(vtm_game::ai::consts::Mode::Dazed))
    }

    fn alert_party(&self, a: Id, target: Id) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.party_alert(self, a, target, false);
        }
    }

    fn next_rand(&self) -> u32 {
        let rand = self.st().rand.clone();
        rand.map_or(0, |mut r| r.next_rand())
    }

    fn exists(&self, t: Id) -> bool {
        self.on(t, |r, ti, _| !r.gone[ti]).unwrap_or(false)
    }

    fn feed_victim_present(&self, _f: Id, v: Id) -> bool {
        // The running location is the feeder's world: a victim out of it is not found there.
        DisciplineWorld::exists(self, v) && DisciplineWorld::is_actor(self, v)
    }

    fn is_actor(&self, t: Id) -> bool {
        self.type_is(t, "ACTOR") || self.type_is(t, "PLAYER")
    }

    fn is_player_character(&self, a: Id) -> bool {
        self.type_is(a, "PLAYER")
    }

    fn is_controlled(&self, a: Id) -> bool {
        self.run(|r, _| r.controlled().map(|p| r.guid(p)) == Some(a))
            .unwrap_or(false)
    }

    fn position(&self, t: Id) -> [f32; 3] {
        self.on(t, |r, ti, _| r.world.things[ti].position)
            .unwrap_or([0.0; 3])
    }

    fn rows(&self, t: Id) -> [[f32; 3]; 3] {
        self.on(t, |r, ti, _| r.world.things[ti].rotation)
            .unwrap_or(vtm_game::world::orient::IDENTITY)
    }

    fn place(&self, t: Id, position: [f32; 3], rows: [[f32; 3]; 3]) {
        if position
            .iter()
            .chain(rows.iter().flatten())
            .any(|v| !v.is_finite())
        {
            return;
        }
        vtm_game::services::thing::Movement::set_position(self, t, position);
        self.on(t, |r, ti, _| {
            // `movement` rev 7 §9.1: a victim put in front of its feeder tests the regions as a walk step does.
            r.mark_region_test(ti);
            r.world.things[ti].rotation = rows;
            r.world.things[ti].euler = None;
            r.sim.things[ti].yaw = r.world.things[ti].reported_orientation()[2];
        });
    }

    fn face(&self, a: Id, p: [f32; 3]) {
        let at = DisciplineWorld::position(self, a);
        let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
        if dx.is_finite() && dy.is_finite() && (dx != 0.0 || dy != 0.0) {
            vtm_game::services::thing::ThingRegistry::set_heading(self, a, dx, dy);
        }
    }

    fn flag(&self, t: Id, f: Flag) -> bool {
        self.rpg_flag(t, f)
    }

    // `disciplines` rev 15 §8.2: "holds a weapon" is a current weapon, the template's default weapon included
    // (O `m6/feed_kill`: the three `convknight` victims with empty inventories make the resist roll).
    fn holds_weapon(&self, a: Id) -> bool {
        self.on(a, |r, ti, _| r.world.things[ti].wielded.is_some())
            .unwrap_or(false)
    }

    // `natives actor` §7.2: an animation set and, unless the victim is a player, the "being fed" motion (120,
    // `embraced`; O `lv_mon1`: `halfCorpse.nms` has none, `ai` rev 25 §7.2).
    fn can_be_fed(&self, v: Id) -> bool {
        let player = self.is_player_character(v);
        self.on(v, |r, ti, _| {
            r.anims
                .get(ti)
                .and_then(|x| x.as_ref())
                .and_then(|x| x.set.as_ref())
                .is_some_and(|set| player || !set.run(EMBRACED_MOTION, false).is_empty())
        })
        .unwrap_or(false)
    }

    fn set_flag(&self, t: Id, f: Flag, on: bool) {
        self.set_rpg_flag(t, f, on);
    }

    fn actor_kind(&self, a: Id) -> ActorKind {
        let k = self
            .on(a, |r, ti, _| i32::from(r.world.things[ti].actor_kind))
            .unwrap_or(3);
        ActorKind::from_i32(k)
    }

    fn clan_id(&self, a: Id) -> i32 {
        ActorClans::clan_id(self, a)
    }

    // §7.2 rev 5: the clan's `weakns` word has the "decrement social on frenzy" bit.
    fn loses_social_on_frenzy(&self, a: Id) -> bool {
        let Some(clan) = self.clan_of(a) else {
            return false;
        };
        self.run(|_, i| i.tables.clans.get(&clan).map(|c| c.weaknesses))
            .flatten()
            .is_some_and(vtm_game::rpg::disciplines::rules::loses_social_on_frenzy)
    }

    fn friends(&self, a: Id, b: Id) -> bool {
        let team = |g| self.on(g, |r, ti, _| r.world.things[ti].team);
        match (team(a), team(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
    }

    fn in_party(&self, a: Id) -> bool {
        self.run(|r, _| r.world.party.iter().any(|&p| r.guid(p) == a))
            .unwrap_or(false)
    }

    fn stat(&self, a: Id, s: i32) -> f32 {
        ActorStats::stat(self, a, Layer::Current, s)
    }

    fn base_stat(&self, a: Id, s: i32) -> f32 {
        ActorStats::stat(self, a, Layer::Base, s)
    }

    fn store_stat(&self, a: Id, s: i32, v: f32) {
        // The system runs the blood rules itself (`stat_changed`).
        self.set_stat_with(a, Layer::Current, s, v, false);
    }

    fn store_base_stat(&self, a: Id, s: i32, v: f32) {
        ActorStats::set_stat(self, a, Layer::Base, s, v);
    }

    fn soak(&self, a: Id, t: i32) -> f32 {
        ActorStats::soak(self, a, Layer::Current, t)
    }

    fn base_soak(&self, a: Id, t: i32) -> f32 {
        ActorStats::soak(self, a, Layer::Base, t)
    }

    fn store_soak(&self, a: Id, t: i32, v: f32) {
        ActorStats::set_soak(self, a, Layer::Current, t, v);
    }

    fn store_base_soak(&self, a: Id, t: i32, v: f32) {
        ActorStats::set_soak(self, a, Layer::Base, t, v);
    }

    fn health(&self, a: Id) -> f32 {
        ActorStats::health(self, a)
    }

    fn max_health(&self, a: Id) -> f32 {
        ActorStats::max_health(self, a)
    }

    fn damage(&self, a: Id, amount: f32, damage_type: i32, by: Id) {
        ActorCombat::damage(self, a, amount, damage_type, by);
    }

    fn heal(&self, a: Id, amount: f32) {
        ActorCombat::heal(self, a, amount);
    }

    fn kill(&self, a: Id, killer: Id) {
        ActorCombat::kill(self, a, killer);
    }

    fn net_effect_started(
        &self,
        a: Id,
        e: &vtm_game::rpg::disciplines::effects::ActiveEffect,
        def_flags: u32,
        name: &str,
        duration_ms: i32,
    ) {
        self.net_send_effect_start(a, e, def_flags, name, duration_ms);
    }

    fn net_effect_ended(
        &self,
        a: Id,
        e: &vtm_game::rpg::disciplines::effects::ActiveEffect,
        def_flags: u32,
    ) {
        self.net_send_effect_end(a, e, def_flags);
    }

    fn effect_started(&self, a: Id, script: &str, id: i32, creator: Id, duration_ms: i32) {
        let Some(host) = self.host() else { return };
        let Some(inst) = host.start_effect(script, a) else {
            return;
        };
        if let Some(rpg) = self.rpg() {
            rpg.effect_scripts.borrow_mut().insert(id, inst);
        }
        host.deliver(&Event::effectstarted(inst, a, id, creator, duration_ms));
    }

    fn effect_script_bound(&self, a: Id, script: &str, id: i32) {
        let Some(host) = self.host() else { return };
        let Some(inst) = host.start_effect(script, a) else {
            return;
        };
        if let Some(rpg) = self.rpg() {
            rpg.effect_scripts.borrow_mut().insert(id, inst);
        }
    }

    fn effect_ended(&self, a: Id, _script: &str, id: i32, creator: Id, reason: EndReason) {
        let Some(inst) = self
            .rpg()
            .and_then(|r| r.effect_scripts.borrow_mut().remove(&id))
        else {
            return;
        };
        let Some(host) = self.host() else { return };
        let reason = self.end_reason_value(reason);
        host.deliver(&Event::effectended(inst, a, id, creator, reason));
        host.destroy(inst);
    }

    fn can_cast(&self, a: Id, script: &str, level: i32, target: CastTarget) -> bool {
        let (Some(inst), Some(host)) = (self.disc_instance(a, script), self.host()) else {
            return true;
        };
        let (t, pos) = match target {
            CastTarget::None => (0, None),
            CastTarget::Thing(t) => (t, None),
            CastTarget::Pos(p) => (0, Some(p)),
        };
        host.deliver(&Event::cancast(inst, level, a, t, pos))
            .allowed
    }

    fn cast(&self, a: Id, script: &str, level: i32, target: CastTarget) {
        let (Some(inst), Some(host)) = (self.disc_instance(a, script), self.host()) else {
            return;
        };
        let ev = match target {
            CastTarget::None => Event::cast_self(inst, level, a),
            CastTarget::Thing(t) => Event::cast_thing(inst, level, a, t),
            CastTarget::Pos(p) => Event::cast_ground(inst, level, a, p),
        };
        host.deliver(&ev);
    }

    fn actor_cast(&self, a: Id, discipline: &str, level: i32, count: u32) {
        self.deliver_now(&Event::actorcast(a, discipline, level, count as i32));
    }

    fn actor_feed(&self, feeder: Id, victim: Id, stage: FeedStage) {
        // The `feedBar` pane (`disciplines` §8.1, §8.3 golden notes: it opens in the tick the controlled
        // character's feeding begins and closes at the feed's stop or kill; O `feed`, `m4/anim_feed`, `m6/feed_kill`;
        // VERIFICATION Q320 for a feeder that is not the controlled character).
        if DisciplineWorld::is_controlled(self, feeder) && stage != FeedStage::InProgress {
            self.0
                .ui
                .borrow_mut()
                .commands
                .push(super::UiCommand::Pane {
                    file: FEED_BAR.to_owned(),
                    open: stage == FeedStage::Start,
                });
        }
        // `combat` §3.4 rev 19: a feed sets the attack target (the feeder's to its victim, the victim's
        // to its feeder); the end of a feed clears it for both.
        // `messages thing` §6.2: a feeding starts (8, the victim) and ends (21, extra 2; O `rpg1`).
        match stage {
            FeedStage::Start => {
                let at = DisciplineWorld::position(self, victim);
                self.net_action(feeder, super::netrpg::act::FEED, victim, at, 0);
            }
            FeedStage::Stopped | FeedStage::StopKilled => {
                self.net_action(feeder, super::netrpg::act::END_FEED, 0, [0.0; 3], 2);
            }
            FeedStage::InProgress => {}
        }
        match stage {
            FeedStage::Start => {
                self.note_action_target(feeder, Some(victim));
                self.note_action_target(victim, Some(feeder));
            }
            FeedStage::Stopped | FeedStage::StopKilled => {
                self.note_action_target(feeder, None);
                self.note_action_target(victim, None);
            }
            FeedStage::InProgress => {}
        }
        let stage = self.feed_stage_value(stage);
        self.deliver_now(&Event {
            callback: Callback::ActorFeed,
            target: Target::Thing(feeder),
            args: vec![Arg::Int(feeder), Arg::Int(victim), Arg::Int(stage)],
        });
    }

    fn action_time(&self, a: Id) -> u64 {
        self.rpg()
            .and_then(|r| r.action_time.borrow().get(&a).copied())
            .unwrap_or(0)
    }

    fn set_action_time(&self, a: Id, ms: u64) {
        if let Some(r) = self.rpg() {
            r.action_time.borrow_mut().insert(a, ms);
        }
    }

    // The cancel of the current action in a cast request that passed the "can act" test and at the entry into
    // frenzy: the action layer is emptied, then a feed of the actor or on it ends as a cancelled action,
    // its stop motion starting on the emptied layer.
    fn cancel_action(&self, a: Id) {
        vtm_game::services::thing::Animation::stop_action(self, a);
        self.cancel_feeding(a);
    }

    fn stop_walking(&self, a: Id) {
        vtm_game::services::thing::Movement::stop_move(self, a);
    }

    fn cast_motion(&self, a: Id, cast: u32, fps: f32) -> Option<CastMotion> {
        let motion = *CAST_MOTIONS.get(cast as usize)?;
        let ms = vtm_game::services::thing::Animation::play_motion(self, a, motion, false, fps);
        if ms < 0 {
            return None;
        }
        // The cast point is the motion's cast tag; a clip
        // without one reaches it at the motion's end.
        Some(CastMotion {
            duration_ms: ms as u64,
            cast_point_ms: ms as u64,
        })
    }

    // The feeding motions of each side: the start
    // `feed` / `embraced` (gentle `feedwrist` / `embracedwrist`), after each end of the start clip `feeding` /
    // `draining` (`feedingwrist` / `drainingwrist`), the stop `feedrelease` / `feedreleased` (`feedreleasewrist` /
    // `feedreleasedwrist`), the kill `feederdrained` / `deathdrained`. O `m6/feed_kill` t = 51: the monk shows
    // `victimembrace`, the `embraced` entry of `civ09Monk.nms`.
    fn motion(&self, a: Id, m: FeedMotion, victim_side: bool) -> Option<u64> {
        let id = match (m, victim_side) {
            (FeedMotion::Feeding, false) => 128,
            (FeedMotion::Feeding, true) => 129,
            (FeedMotion::FeedingWrist, false) => 136,
            (FeedMotion::FeedingWrist, true) => 137,
            (FeedMotion::Feed, false) => 119,
            (FeedMotion::Feed, true) => 120,
            (FeedMotion::FeedWrist, false) => 134,
            (FeedMotion::FeedWrist, true) => 135,
            (FeedMotion::Recoil, _) => 236,
            (FeedMotion::Release, false) => 130,
            (FeedMotion::Release, true) => 133,
            (FeedMotion::ReleaseWrist, false) => 138,
            (FeedMotion::ReleaseWrist, true) => 139,
            (FeedMotion::Kill, false) => 131,
            (FeedMotion::Kill, true) => 132,
            (FeedMotion::Frenzy, _) => 234,
        };
        let ms = vtm_game::services::thing::Animation::play_motion(self, a, id, false, 30.0);
        (ms >= 0).then_some(ms as u64)
    }

    // The feeding reach is the trait's default reach test over these shapes.
    fn collision_shape(&self, t: Id) -> vtm_game::rpg::combat::world::Shape {
        if t < 0 {
            return vtm_game::rpg::combat::world::Shape::None;
        }
        vtm_game::ai::AiWorld::shape(self, t)
    }

    // §8.1 rev 5: the feeding approach walks towards the victim; the feeding begins once the reach test holds
    // (made by the model every 250 ms of the approach). `natives actor` §7.2: "walks or runs" (the order's
    // default pace).
    fn approach(&self, a: Id, target: Id, _distance: f32) -> bool {
        if a < 0 || target < 0 {
            return false;
        }
        let p = DisciplineWorld::position(self, target);
        vtm_game::services::actor::ActorMovement::send_to_pos(self, a, p, 0.0)
    }

    /// `natives actor` §7.4: a shape-changed caster is refused.
    fn shape_changed(&self, a: Id) -> bool {
        Handle::shape_changed(self, a)
    }

    fn template_exists(&self, template: &str) -> bool {
        self.run(|_, i| {
            i.tables
                .templates
                .get(template.to_ascii_lowercase().as_bytes())
                .is_some()
        })
        .unwrap_or(false)
    }

    fn sound_3d(&self, at: Id, name: &str, volume: f32) {
        self.game_sound_3d(at, name, volume);
    }

    fn sound_2d(&self, name: &str, volume: f32) {
        self.game_sound_2d(name, volume);
    }

    // The barks this spec names play their foley event on the actor (`foley` §3: one entry of the event, a draw
    // when it has more than one); the others have no event of their own.
    fn bark(&self, a: Id, b: Bark) {
        if a < 0 {
            return;
        }
        if let Some(word) = b.event()
            && let Some(ev) = vtm_formats::ent::foley::event_of(word.as_bytes())
        {
            self.play_foley_event(a, i32::from(ev.index()));
            self.net_send_foley(a, a, i32::from(ev.index()));
        }
    }
}
