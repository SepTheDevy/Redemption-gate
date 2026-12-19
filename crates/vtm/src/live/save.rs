//! Saving and loading in the live engine: the autosave of every location start,
//! the save of the save dialog, the slot list of the dialogs, and the files a load reads.
//!
//! The save tree ([`SaveTree`], `fs` §10.5 paths, case-insensitive) is an in-memory [`MemStore`] in a test-mode run,
//! which starts with an empty `SaveGames` of its own and must not write the install (scenario format §2, §3); `vtm
//! play` works on the game folder's own `SaveGames` on disk ([`Handle::use_game_folder_saves`], a [`DiskStore`]), the
//! same folders the original uses, each save, load and start-up doing there exactly the steps of `fs` §10.5. Both
//! log every file open as the `files` stream reports it, and a checkpoint copies the tree.
//!
//! The world file holds a record per saved thing of the location (save §4, §6.6: every thing but those with
//! `THING_FLAG_SAVENEVER`, projectiles, party members and worn items; blade trails are rebuilt with their wielders),
//! with its named model and the overlay animation its action layer holds, its script block
//! (class, instance id, constructor arguments, the bytes of its `save(0)`), the pending timers
//! and the captures; the main file holds the party members (save §3.10), the gold, the clock and the id
//! counters.

use std::collections::HashMap;
use std::path::Path;

use vtm_formats::save::{
    ActorPart, CaptureRecord, ChronicleSection, Collision, Discipline, EffectInstance, Frame,
    InstanceScript, Inventory, ItemPart, ItemSlot, LocationRecord, MainFile, Matrix, Movement,
    Part, PlayerPart, QuestItemRecord, QuestRecord, ScriptArg, ScriptBlock, ThingRecord,
    TimerRecord, WeaponPart, WorldFile, thing_type,
};
use vtm_formats::save::{Name32, Name120};
use vtm_game::rpg::items::Loc;
use vtm_game::save::repair::InstallRepair;
use vtm_game::save::store::{DiskStore, MemStore, OpenEvent, SaveStore, slot_dir};
use vtm_game::save::write::{
    AllEffectsSaved, MainSnapshot, PartySnapshot, SaveRules, ScriptSaver, WorldRepair,
    WorldSnapshot, WorldThing, build_main_file, build_world_file, write_slot_repaired,
};
use vtm_game::world::{Key, Origin};
use vtm_script::bridge::Guid;
use vtm_script::events::{Arg, Callback, Event, ScriptHost, Stored, Target};

use super::Handle;
use crate::clock::ClockState;

/// Argument types of a script block.
const ARG_INT: u32 = 1;
const ARG_FLOAT: u32 = 2;
const ARG_THING: u32 = 3;

/// `scene_ref` of a thing of the location scene: the scene id written for the location scene record (save §4.1,
/// §6.5 rev 10: 0, as in every golden).
const SCENE_LOCATION: i32 = vtm_game::save::head::SCENE_ID as i32;

/// Save rev 11 §4.1: the draw flag word of a thing record is the thing's render-flag word (`load`
/// §4.2 id 8) as it stands at the save: the collected modifier id 8 (template, then the scene record's own
/// modifiers; 0 without one), replaced by the word `SetRenderFlags` / `ClearRenderFlags` wrote. Reading replaces the
/// template's word with it. O: `record_words.tsv` part `draw`.
pub const DRAW_FLAGS_FROM_MODIFIER: u32 = 8;

pub use vtm_game::save::model::SCENE_MODEL_REFS_FROM_RECORD;
use vtm_game::save::model::model_part;

/// What an actor's save record takes from the item, discipline and party systems.
#[derive(Clone, Default)]
struct ActorSaved {
    base: Option<[f32; 19]>,
    soak: [f32; vtm_formats::save::SOAKS],
    soak_base: [f32; vtm_formats::save::SOAKS],
    inventory: Inventory,
    disciplines: Vec<Discipline>,
    /// The selected discipline, `None`: `...`.
    selected: Option<String>,
    name: Option<String>,
    xp: (i32, i32),
    /// The shape-shift record: the template changed into and the flags of the change.
    shape: Option<(String, i32)>,
}

/// What a shape-changed actor's record writes instead of the changed parts: the
/// own model file and foley set the change keeps for the return, so that the shape-shift
/// record, applied again on reading, changes the actor from its own parts. The head model written is the player's
/// modifier 57, which a change leaves as the own head (the shape's head is only the head view's); the wielded weapon
/// word is the worn weapon item's, the own one (a template weapon of a change is not an item).
#[derive(Clone, Default)]
struct OwnParts {
    /// The own model file (`None` inside: the thing had none of its own).
    model: Option<Option<Vec<u8>>>,
    /// The own script foley set (`None` inside: the template's).
    foley: Option<Option<String>>,
}

/// A save's thing identities in the dump (`neutral dump` §5.3: a thing restored from a save made in the same run
/// keeps its key): per saved thing id, its key and creation tick.
pub type SavedKeys = HashMap<u32, (Key, Option<u64>)>;

/// The script side of a save: `save(param)` with a write stream open (natives_seq §7.1), or the bytes the location
/// save of this location start already collected (`cached`: contract §7.2 step 3 ran every `save` once).
struct LiveSaver<'a> {
    h: &'a Handle,
    host: Option<std::rc::Rc<ScriptHost>>,
    cached: bool,
}

impl ScriptSaver for LiveSaver<'_> {
    fn save(&mut self, instance: u32, param: u32) -> Vec<u8> {
        let id = instance as i32;
        if self.cached {
            return self
                .h
                .st()
                .sys
                .seq
                .saved
                .get(&id)
                .cloned()
                .unwrap_or_default();
        }
        let Some(host) = self.host.clone() else {
            return Vec::new();
        };
        self.h.st().sys.seq.stream.open_write();
        host.deliver(&Event {
            callback: Callback::Save,
            target: Target::Instance(id),
            args: vec![Arg::Int(param as i32)],
        });
        let bytes = self.h.st().sys.seq.stream.close();
        self.h.st().sys.seq.saved.insert(id, bytes.clone());
        bytes
    }
}

/// The folders of the save tree a checkpoint copies: the current save folder, the 30 single-player slots and the 30
/// multiplayer slots.
fn folders() -> Vec<String> {
    let mut v = vec![vtm_game::save::store::CURRENT_DIR.to_string()];
    v.extend((0..30).map(|n| slot_dir(false, n)));
    v.extend((0..30).map(|n| slot_dir(true, n)));
    v
}

/// The clock words of a save (save §3.7) from the engine clock.
pub fn clock_words(c: &ClockState) -> [u32; vtm_formats::save::CLOCK_WORDS] {
    let mut w = [0u32; vtm_formats::save::CLOCK_WORDS];
    w[0] = 1;
    w[1] = c.frame as u32;
    w[2] = c.previous;
    w[4] = c.real_ms as u32;
    w[5] = (c.real_ms as f32 / 1000.0).to_bits();
    w[9] = 1.0f32.to_bits();
    w[11] = c.game_ms as u32;
    w[12] = (c.game_ms as f32 / 1000.0).to_bits();
    w[16] = c.scale.to_bits();
    // Word 17 (game paused) is 0 in every original file; a load unpauses anyway.
    w[17] = 0;
    w
}

/// The engine clock of a save's clock words (the inverse of [`clock_words`]).
pub fn clock_state(w: &[u32; vtm_formats::save::CLOCK_WORDS]) -> ClockState {
    let scale = f32::from_bits(w[16]);
    ClockState {
        frame: u64::from(w[1]),
        game_ms: u64::from(w[11]),
        real_ms: u64::from(w[4]),
        scale: if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        },
        paused: false,
        previous: w[2],
    }
}

/// A script's stored constructor arguments as save arguments (thing arguments as thing ids).
fn script_args(args: &[Stored]) -> Vec<ScriptArg> {
    args.iter()
        .map(|a| match a {
            Stored::Int(v) => ScriptArg::from_int(ARG_INT, *v),
            Stored::Float(v) => ScriptArg::from_int(ARG_FLOAT, v.to_bits() as i32),
            Stored::Text(s) => {
                let mut b = s.as_bytes().to_vec();
                b.push(0);
                ScriptArg::Text(b)
            }
            Stored::Thing(g) => ScriptArg::from_int(ARG_THING, g.unwrap_or(-1)),
        })
        .collect()
}

/// The stored arguments of a save's script arguments (the inverse of [`script_args`]).
pub fn stored_args(args: &[ScriptArg]) -> Vec<Stored> {
    args.iter()
        .map(|a| match a {
            ScriptArg::Text(b) => {
                let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                Stored::Text(vtm_platform::cp1252::decode(&b[..end]))
            }
            ScriptArg::Value { ty, .. } => {
                let v = a.int().unwrap_or(0);
                match *ty {
                    ARG_FLOAT => Stored::Float(f32::from_bits(v as u32)),
                    ARG_INT => Stored::Int(v),
                    _ => Stored::Thing((v > 0).then_some(v)),
                }
            }
        })
        .collect()
}

/// A world thing's pose as a save matrix.
fn pose(rot: [[f32; 3]; 3], pos: [f32; 3]) -> Matrix {
    Matrix { axes: rot, pos }
}

/// The parameter types of a scene file's thing arguments: 5 region, 8 actor, 9 player, 10 item,
/// 11 prop.
const THING_ARG_TYPES: [u32; 5] = [5, 8, 9, 10, 11];

/// The collision shape of a thing record: the shape kind, radius and height movement holds (the
/// template's unless a script changed them), proximity radius 0 (O: every golden record), the model box for kind 3;
/// the box bytes of the other kinds are unspecified and written as zeros.
fn collision(m: &vtm_game::sim::walk::stub::MoveThing) -> Collision {
    use vtm_game::sim::walk::stub::ShapeKind;
    let kind = match m.shape {
        ShapeKind::None => 0,
        ShapeKind::Sphere => 1,
        ShapeKind::Cylinder => 2,
        ShapeKind::Box => Collision::BOX,
    };
    let mut bounds = [0u32; 6];
    if kind == Collision::BOX
        && let Some((lo, hi)) = m.bbox
    {
        for k in 0..3 {
            bounds[k] = (lo[k] as f32).to_bits();
            bounds[3 + k] = (hi[k] as f32).to_bits();
        }
    }
    Collision {
        kind,
        radius: m.radius as f32,
        proximity: 0.0,
        height: m.height as f32,
        bounds,
    }
}

/// The move kind of a thing record: a tracker with a
/// zero state (a writer MAY write zeros for a tracker at rest), a physics thing with its flags, velocity and rotation
/// increments (D: words 0, 1–3, 4–6).
fn movement(m: &vtm_game::sim::walk::stub::MoveThing) -> Movement {
    use vtm_game::sim::walk::stub::MoveKind;
    match m.move_kind {
        MoveKind::None => Movement::Plain(0),
        MoveKind::Walker => Movement::Plain(1),
        MoveKind::Tracker => Movement::Tracker(Box::new([0; 36])),
        MoveKind::Physics => {
            let mut w = [0u32; 18];
            w[0] = m.physics.flags();
            for k in 0..3 {
                w[1 + k] = (m.physics.velocity[k] as f32).to_bits();
                w[4 + k] = (m.physics.rot_velocity[k] as f32).to_bits();
            }
            Movement::Physics(w)
        }
    }
}

impl Handle {
    /// The save tree becomes the `SaveGames` folder of the game folder `game_dir` on disk (`vtm play`), with the
    /// start-up steps of `fs` §10.5: `SaveGames` created when missing, `__Current__` emptied and created again. The
    /// slots there are the player's own (also the original's): nothing else is read, written or renamed.
    /// `fs` rev 5 §10.5: the steps check no result; a tree that cannot be prepared is
    /// only logged (outside the game's own screens), the game starts as usual and the saves, loads and location
    /// changes then meet the folders as they are.
    pub fn use_game_folder_saves(&self, game_dir: &Path) -> Result<(), String> {
        let (store, ready) =
            DiskStore::start_up(game_dir).map_err(|e| format!("{}: {e}", game_dir.display()))?;
        if let Err(e) = ready {
            log::warn!(
                "saves: {} cannot be prepared ({e}); the game starts as usual",
                game_dir.join(vtm_game::save::store::SAVE_ROOT).display()
            );
        }
        *self.0.saves.borrow_mut() = SaveTree::Disk(Box::new(store));
        Ok(())
    }

    /// The record of thing `ti` of the running location (save §4.1–§4.6), its script block without bytes (the
    /// `save` callback fills them). `None` for a thing that is never written (blade trails).
    fn thing_record(&self, ti: usize, loc: u32) -> Option<ThingRecord> {
        let host = self.host();
        let g = self.run(|r, _| r.guid(ti))?;
        let self_effects = self.dump_effects(g).unwrap_or_default();
        let effect_words = self.effect_words(g, &self_effects);
        let is_actor = self
            .run(|r, _| {
                let ty = r.world.things[ti].thing_type.max(0) as u32;
                ty == thing_type::ACTOR || ty == thing_type::PLAYER
            })
            .unwrap_or(false);
        let saved = if is_actor {
            self.actor_saved(g, loc)
        } else {
            ActorSaved::default()
        };
        let item_state = self.item_saved(g);
        // `party` rev 13 §2.5 (VERIFICATION Q720 answered): the whole second flag word is written as save §4.2
        // states: `THING_AF2_RESTRAINED` cleared while the actor is the victim of a feed; bit 0x800 (an own
        // description text follows) is written cleared, as this engine keeps no such text.
        let restrained = self.af2_value("RESTRAINED") as u32;
        let fed_on = self.rpg().is_some_and(|r| r.disc.feeder_of(g).is_some());
        let flags2_word = self
            .st()
            .sys
            .actor
            .ext
            .get(&g)
            .and_then(|e| e.flags2)
            .map_or(0, |w| {
                flags2_written(w as u32, if fed_on { restrained } else { 0 })
            });
        // Save rev 11 §4.1: the render-flag word a script wrote, when one did.
        let written_render_flags = self.st().sys.thing.ext.get(&g).and_then(|e| e.render_flags);
        // `save` rev 17 §4, §4.2 with `combat` rev 26 §12 "Later": the thing's running
        // expiry (a timed life, a dead body's removal) and a dead actor's fade start (the actor part's word after the
        // current soak).
        let (expiry_word, fade_word) = self.st().sys.thing.ext.get(&g).map_or((0, 0), |e| {
            (e.expire_ms.max(0) as u32, e.death_fade_ms.max(0) as u32)
        });
        // save rev 10 §4.1: the fields read over the template are the thing's own values.
        // A carried item is out of the world: its own modifiers are read through its record.
        let own = |id: u32| {
            self.on_record(g, |r, ti, _| {
                r.world.things[ti]
                    .modifier(id)
                    .map(|m| m.name().to_vec())
                    .filter(|n| !n.is_empty())
            })
            .flatten()
        };
        use vtm_game::world::modifiers::id as mid;
        let description = vtm_game::services::thing::ThingRegistry::description_id(self, g)
            .map(String::into_bytes)
            .or_else(|| own(mid::DESCRIPTION));
        let own_parts = self
            .st()
            .sys
            .actor
            .shapes
            .get(&g)
            .map(|k| OwnParts {
                model: k.model.as_ref().map(|(file, _)| file.clone()),
                foley: k.foley.clone(),
            })
            .unwrap_or_default();
        // `save` rev 12 §4.2: the foley set is written when the actor has one at all: its own set
        // when the change replaced it (a script's set, else its template's), else the set in use (the shape's when the
        // actor had none of its own, the own one when flag 4 kept it).
        let foley = match &own_parts.foley {
            Some(Some(f)) => Some(f.clone().into_bytes()),
            Some(None) => own(mid::FOLEY).or_else(|| self.thing_foley_file(g)),
            None => self.thing_foley_file(g).or_else(|| own(mid::FOLEY)),
        };
        let (level_scene_name, location_scene_name) = self.scene_file_names(loc);
        self.run(|r, install| {
            let t = &r.world.things[ti];
            if t.origin == Origin::BladeTrail {
                return None;
            }
            let scene_rec = crate::game::scene_record(&r.world, t);
            let scene_file: Option<&[u8]> = match t.origin {
                Origin::LevelScene => Some(&level_scene_name),
                Origin::LocationScene => location_scene_name.as_deref(),
                _ => None,
            };
            let guid = r.guid(ti);
            let (scene_ref, scene_index) = match (&t.origin, t.scene_key()) {
                (Origin::LevelScene, Key::Scene { index, .. }) => {
                    (vtm_formats::save::SCENE_LEVEL, *index as i32)
                }
                (Origin::LocationScene, Key::Scene { index, .. }) => {
                    (SCENE_LOCATION, *index as i32)
                }
                // O: a thing made during play is written with scene index 0 in every golden record.
                _ => (vtm_formats::save::SCENE_NONE, 0),
            };
            let script = r.scripts[ti].and_then(|id| {
                let i = host.as_ref()?.instance(id)?;
                let mut args = script_args(&i.args);
                // save §5 rev 10 (SHOULD): a thing argument takes the scene file's parameter type.
                if let Some(rec) = scene_rec {
                    for (a, p) in args.iter_mut().zip(&rec.params) {
                        if let ScriptArg::Value { ty, .. } = a
                            && *ty == ARG_THING
                            && THING_ARG_TYPES.contains(&p.ty)
                        {
                            *ty = p.ty;
                        }
                    }
                }
                Some(InstanceScript {
                    class: Name32::new(i.class.as_bytes()),
                    instance: id as u32,
                    block: ScriptBlock {
                        flags: 0,
                        args,
                        data: Vec::new(),
                    },
                })
            });
            let m = &r.sim.things[ti];
            let ty = t.thing_type.max(0) as u32;
            let effects: Vec<EffectInstance> = self_effects
                .iter()
                .zip(&effect_words)
                .map(|((name, _), words)| EffectInstance {
                    name: Name32::new(name.as_bytes()),
                    words: *words,
                    script: None,
                })
                .collect();
            let actor = || {
                Box::new(ActorPart {
                    flags: t.actor_flags,
                    // save §4.2, `party` rev 13 §2.5: the actor's whole second flag word.
                    flags2: flags2_word,
                    actor_type: t.actor_kind,
                    aura: 0,
                    treasure_class: 0,
                    word_a: 0,
                    aura_text: Vec::new(),
                    clan: None,
                    own_description: None,
                    team: t.team.clamp(0, 255) as u8,
                    original_team: t.team.clamp(0, 255) as u8,
                    health: t.health,
                    max_health: t.max_health,
                    // save rev 10 §4.2: the actor's speeds (the template's unless a script changed them).
                    walk_speed: m.walk_speed as f32,
                    run_speed: m.run_speed as f32,
                    scales: [1.0, 1.0],
                    experience: 0,
                    base_stats: saved.base.unwrap_or_else(|| {
                        std::array::from_fn(|i| t.stats.get(i).copied().unwrap_or(0.0))
                    }),
                    base_soak: saved.soak_base,
                    stats: std::array::from_fn(|i| t.stats.get(i).copied().unwrap_or(0.0)),
                    soak: saved.soak,
                    word_b: fade_word,
                    effects: effects.clone(),
                    inventory: saved.inventory.clone(),
                    disciplines: saved.disciplines.clone(),
                    selected: Name32::new(saved.selected.as_deref().unwrap_or("...").as_bytes()),
                    // save §4.2: the shape-shift record of a shape-changed actor (natives_actor §7.4).
                    shape: saved
                        .shape
                        .as_ref()
                        .map(|(n, f)| (Name32::new(n.as_bytes()), *f as u32)),
                })
            };
            let item = || {
                item_state.clone().unwrap_or(ItemPart {
                    flags: t.item_flags,
                    amount: t.count,
                    cell: [-1, -1],
                    ..ItemPart::default()
                })
            };
            let part = match ty {
                thing_type::ACTOR => Part::Actor(actor()),
                thing_type::PLAYER => Part::Player(
                    actor(),
                    Box::new(PlayerPart {
                        name: Name32::new(saved.name.as_deref().unwrap_or(&t.tmpl).as_bytes()),
                        experience_available: saved.xp.0,
                        experience_total: saved.xp.1,
                        // save §4.3: presence 1 and the player's head model (O `christofH.nod`,
                        // `christof_humanH.nod` after `SetPlayerHeadModel`); `saveload` §3: restored by a load.
                        head: crate::game::head_model_name(t).map(|h| Name32::new(&h)),
                        reserved: [0; 32],
                        bytes: [0; 2],
                    }),
                ),
                thing_type::ITEM => Part::Item(item()),
                thing_type::WEAPON => Part::Weapon(item(), WeaponPart::default()),
                thing_type::ARMOUR => Part::Armour(item(), [0; 2]),
                thing_type::PROP => Part::Prop([0; 2]),
                thing_type::REGION => Part::Region(r.region_flags(ti) as u32),
                thing_type::CONTAINER => Part::Container([0; 3]),
                _ => Part::None,
            };
            let _ = install;
            // save §4.1 model kind 2: the named model's overlay animation when the action layer holds a clip with
            // `endpause` or a finished one.
            // `save repair` §3: a dead actor whose action layer holds no such clip is written with the
            // death clip its motion set gives.
            let dead = is_actor && t.actor_flags & vtm_game::save::accept::AF_DEAD != 0;
            let overlay = r.anims[ti]
                .as_ref()
                .and_then(|a| {
                    vtm_game::anim::save::save_action(&a.player).or_else(|| {
                        a.set
                            .as_deref()
                            .filter(|_| dead && t.model.is_some())
                            .and_then(vtm_game::anim::save::death_action)
                    })
                })
                .map(|s| (Name32::new(&s.clip), s.word()));
            Some(ThingRecord {
                thing_type: ty,
                id: guid as u32,
                template: Name32::new(t.tmpl.as_bytes()),
                description: Name32::new(description.as_deref().unwrap_or_default()),
                location: loc as i32,
                scene_ref,
                sector: t.sector.map_or(-1, |s| s as i32),
                pose: pose(t.rotation, t.position),
                // `ai` §3.8 rev 11: the second pose is the pose the thing had when it was brought alive.
                home_pose: t.birth_pose.map_or_else(
                    || pose(t.rotation, t.position),
                    |(rows, pos)| pose(rows, pos),
                ),
                expiry: expiry_word,
                flags: t.flags,
                draw_flags: written_render_flags.map_or_else(
                    || {
                        t.modifier(DRAW_FLAGS_FROM_MODIFIER)
                            .map_or(0, vtm_game::world::modifiers::Mod::word)
                    },
                    |w| w as u32,
                ),
                collision: collision(m),
                movement: movement(m),
                frames: scene_rec.map_or_else(Vec::new, |rec| {
                    rec.frames
                        .iter()
                        .map(|f| Frame {
                            angles: f.angles,
                            pos: f.position,
                        })
                        .collect()
                }),
                // save rev 10 §4.1: presence 1 and the foley set name (lower case in every golden record).
                foley: foley.map(|f| Name32::new(f.to_ascii_lowercase())),
                scene_index,
                model: match &own_parts.model {
                    Some(file) => model_part(
                        &vtm_game::world::Thing {
                            model: file.clone(),
                            ..t.clone()
                        },
                        scene_rec,
                        scene_file,
                        overlay,
                    ),
                    None => model_part(t, scene_rec, scene_file, overlay),
                },
                holder: 0,
                attached: Vec::new(),
                script,
                part,
            })
        })
        .flatten()
    }

    /// The file names of location `loc`'s scene files as its world file writes them: the level scene
    /// `<level stem>.NSD`, and the location scene as the chronicle names it when the running world has one.
    fn scene_file_names(&self, loc: u32) -> (Vec<u8>, Option<Vec<u8>>) {
        let st = self.st();
        let run = st.running.as_ref();
        let (level, scene) = st
            .chron
            .as_ref()
            .and_then(|c| c.locs.get(loc as usize))
            .map(|l| (l.level.clone(), l.scene.clone()))
            .unwrap_or_else(|| {
                run.map_or_else(Default::default, |r| {
                    (
                        r.world.level_stem.clone().into_bytes(),
                        r.world.scene_stem.clone().unwrap_or_default().into_bytes(),
                    )
                })
            });
        let has_scene = run.is_some_and(|r| r.world.scenes[1].is_some());
        // The scene the running world holds: a `ChangeScene` to a file that does not exist left it in place while
        // the chronicle names the other.
        let live = st
            .chron
            .as_ref()
            .is_none_or(|c| c.live_loc == Some(loc as usize));
        let scene = run
            .filter(|_| live)
            .and_then(|r| r.world.scene_file.clone())
            .filter(|f| vtm_game::world::load::stem_of(f) != vtm_game::world::load::stem_of(&scene))
            .unwrap_or(scene);
        (
            vtm_game::save::head::level_scene_name(&level),
            has_scene.then_some(scene),
        )
    }

    /// The head of the running location's world file for the written thing records: one
    /// sector record per level sector (flag words as scripts changed them), the level scene's entrance places and
    /// interest points, the location scene's conversation places and both scene records.
    fn world_head(&self, loc: u32, written: &[&ThingRecord]) -> vtm_game::save::head::Head {
        use vtm_game::save::head::{RegionThing, SceneFile, world_head};
        let (level_scene, location_scene) = self.scene_file_names(loc);
        self.run(|r, _| {
            let lists: Vec<(u32, Option<Vec<u32>>)> = written
                .iter()
                .filter(|t| t.thing_type == thing_type::REGION)
                .map(|t| {
                    let sectors = r.index_of(t.id as i32).and_then(|ti| {
                        let th = &r.world.things[ti];
                        matches!(th.origin, Origin::LevelScene | Origin::LocationScene)
                            .then(|| th.region_sectors.clone())
                    });
                    (t.id, sectors)
                })
                .collect();
            let regions: Vec<RegionThing<'_>> = lists
                .iter()
                .map(|(id, s)| RegionThing {
                    id: *id,
                    sectors: s.as_deref(),
                })
                .collect();
            world_head(
                loc,
                &r.world.level,
                r.world.scenes[0].as_ref().map(|scene| SceneFile {
                    name: &level_scene,
                    scene,
                }),
                r.world.scenes[1]
                    .as_ref()
                    .zip(location_scene.as_deref())
                    .map(|(scene, name)| SceneFile { name, scene }),
                &regions,
                &|i| r.world.sector_words.get(&i).copied(),
            )
        })
        .unwrap_or_default()
    }

    /// The ten words of each listed effect of an actor: word 0 the end time (0 = no
    /// end), word 1 the next tick of an over-time effect, word 2 200.0, word 3 the instance id, word 6 the level,
    /// word 7 the value; each listed (name, level) takes the first not yet used effect of that name.
    fn effect_words(&self, g: Guid, list: &[(String, i32)]) -> Vec<[u32; 10]> {
        let active = self.rpg().map(|r| (r.disc.effects(g), r)).map(|(fx, r)| {
            fx.into_iter()
                .map(|e| {
                    let def = r.disc.effect_table.get(e.def);
                    let over_time = vtm_game::rpg::disciplines::rules::kind::is_over_time(def.kind);
                    (def.name.to_ascii_lowercase(), e, over_time)
                })
                .collect::<Vec<_>>()
        });
        let active = active.unwrap_or_default();
        let mut taken = vec![false; active.len()];
        list.iter()
            .map(|(name, level)| {
                let mut words = [0u32; 10];
                words[2] = 200.0f32.to_bits();
                words[6] = *level as u32;
                let found = active
                    .iter()
                    .enumerate()
                    .find(|(k, (n, _, _))| !taken[*k] && n.eq_ignore_ascii_case(name));
                if let Some((k, (_, e, over_time))) = found {
                    taken[k] = true;
                    words[0] = e.expiry.map_or(0, |x| x as u32);
                    if *over_time {
                        words[1] = e.next_tick as u32;
                    }
                    words[3] = e.id as u32;
                    words[7] = e.magnitude.to_bits();
                }
                words
            })
            .collect()
    }

    /// The actor state of a save record that the item, discipline and party systems hold.
    fn actor_saved(&self, g: Guid, loc: u32) -> ActorSaved {
        let mut out = ActorSaved::default();
        let ext = self.soak_ext(g, |e| (e.base, e.soak, e.soak_base));
        out.base = ext.0;
        out.soak = ext.1;
        out.soak_base = ext.2;
        out.shape = self
            .st()
            .sys
            .actor
            .shapes
            .get(&g)
            .map(|k| (k.template.clone(), k.flags));
        let Some(rpg) = self.rpg() else { return out };
        out.selected = rpg.disc.current_name(g);
        // save rev 8 §4.2: the list order, the most recently learned first (the instances are kept in the order
        // they were gained).
        out.disciplines = rpg
            .disc
            .instances(g)
            .iter()
            .rev()
            .map(|i| Discipline {
                name: Name32::new(rpg.disc.catalogue.get(i.def).name.as_bytes()),
                flags: 0,
                level: i.level,
                quick_slot: if i.slot >= 0 { i.slot } else { -1 },
                word: 0,
                instance: 0,
            })
            .collect();
        if let Some((name, _)) = self.dump_player(g) {
            out.name = Some(name);
        }
        let xp = rpg.party.experience(g);
        out.xp = (xp.available, xp.total);
        // The inventory: the list's items (newest first), the held item, the equipped ids.
        let items = &rpg.items;
        let list = items.inventory(g);
        // `save` rev 7 §4.1: a carried item's record holds the same pose twice (its home pose is not a world pose).
        let record = |id: Guid| {
            let ti = self.on_record(id, |_, ti, _| ti)?;
            self.thing_record(ti, loc).map(|mut r| {
                r.home_pose = r.pose;
                r
            })
        };
        out.inventory.items = list.iter().filter_map(|&id| record(id)).collect();
        if let Some(h) = items.hand(g)
            && let Some(r) = record(h)
        {
            out.inventory.held = ItemSlot {
                id: h as u32,
                record: Some(Box::new(r)),
            };
        }
        let worn = |slot: Loc| {
            list.iter().copied().find(|&x| {
                items.item(x).is_some_and(|i| {
                    i.place == vtm_game::rpg::items::Place::Worn { owner: g, slot }
                })
            })
        };
        let type_of = |x: Guid| items.item(x).and_then(|i| i.template.item_type);
        let left = worn(Loc::LeftWeapon);
        // `save` §4.2 rev 16: an actor that wielded nothing before its change and was given the
        // shape's weapon writes that weapon's id (0 when the change was applied again during a save's reading).
        let shape_weapon = self
            .st()
            .sys
            .actor
            .shapes
            .get(&g)
            .filter(|k| k.weapon == Some(None))
            .map_or(0, |k| k.weapon_id);
        out.inventory.equipped = [
            worn(Loc::RightWeapon).map_or(shape_weapon, |x| x as u32),
            0,
            left.filter(|&x| type_of(x) == Some(3)).unwrap_or(0) as u32,
            worn(Loc::Body).unwrap_or(0) as u32,
            0,
            left.filter(|&x| type_of(x) == Some(10)).unwrap_or(0) as u32,
        ];
        out
    }

    /// The item part of an item the item system knows: its flags, amount, value, sell flags,
    /// restrictions and effects, and its inventory position word with the two cell words (save §4.4 revision 6:
    /// grid and top-left cell, a worn slot with (0, 0), else 0 and (−1, −1)).
    fn item_saved(&self, g: Guid) -> Option<ItemPart> {
        let item = self.rpg()?.items.item(g)?;
        let t = &item.template;
        let (inventory_pos, cell) = vtm_game::rpg::items::saved::position_words(item.place);
        Some(ItemPart {
            flags: item.flags,
            amount: item.amount,
            base_cost: t.value,
            sell_mask: t.sell_flags as u32,
            min_perception: 0,
            inventory_pos,
            cell,
            restrictions: t
                .restrictions
                .iter()
                .map(|&(k, v)| (k as u32, v.to_bits()))
                .collect(),
            effects: item
                .effects
                .iter()
                .map(|e| {
                    (
                        Name32::new(&e.name),
                        vtm_game::rpg::items::saved::effect_words(e),
                    )
                })
                .collect(),
        })
    }

    /// The world, party and main state of the running location as a save (slot `slot`, title `title`); returns the
    /// file opens. `cached`: the scripts' `save` callbacks of this location start already ran (the autosave).
    fn write_save(
        &self,
        slot: Option<u32>,
        title: Name120,
        clock: &ClockState,
        cached: bool,
    ) -> Vec<OpenEvent> {
        // `mp save` §3.3: a network game's client never saves (no autosave, no world file, no slot).
        if self.0.net_client.get() {
            return Vec::new();
        }
        // §4: a save written while this program hosts a network game is a network save: its slot is `MP<n>`,
        // the main file has no party section, no world file holds a player record or a thing with
        // `THING_FLAG_SAVESUSPEND`.
        let network = self.0.net_host.get();
        let slot = slot.map(|n| {
            if network {
                vtm_game::save::store::mp_slot(n)
            } else {
                n
            }
        });
        let suspend = if network {
            self.run(|_, i| i.codex.flag("SAVESUSPEND")).unwrap_or(0)
        } else {
            0
        };
        let Some(rules) = self.run(|_, i| SaveRules::from_codex(&i.codex)) else {
            return Vec::new();
        };
        let (loc, level, scene, gold, party_idx) = {
            let st = self.st();
            let Some(run) = st.running.as_ref() else {
                return Vec::new();
            };
            let loc = st.chron.as_ref().and_then(|c| c.live_loc).unwrap_or(0) as u32;
            (
                loc,
                run.world.level_stem.clone(),
                run.world.scene_stem.clone().unwrap_or_default(),
                run.world.gold,
                run.world.party.clone(),
            )
        };
        // The party's money is the item system's once it runs.
        let gold = self.money().map_or(gold, i64::from);
        // Thing records in the world list's order: a thing joins at the head
        // of the list, so the list is the entry order reversed (newest first; a world read back from its file
        // entered its records in file order, so it is written again in the reverse of that file); the party members
        // go into the main file (save §3.10).
        let order: Vec<usize> = self
            .run(|r, _| {
                let mut o = r.entry_indices();
                o.reverse();
                o
            })
            .unwrap_or_default();
        let mut things = Vec::new();
        let mut members = Vec::new();
        let mut keys = SavedKeys::new();
        for ti in order {
            let gone = self.run(|r, _| r.gone[ti]).unwrap_or(true);
            if gone {
                continue;
            }
            let Some(rec) = self.thing_record(ti, loc) else {
                continue;
            };
            if network
                && (rec.thing_type == thing_type::PLAYER
                    || (suspend != 0 && rec.flags & suspend != 0))
            {
                continue;
            }
            if let Some((k, born)) = self.run(|r, _| {
                let t = &r.world.things[ti];
                (t.key.clone(), t.born)
            }) {
                keys.insert(rec.id, (k, born));
            }
            for n in rec.nested() {
                if let Some(kb) = self.on_record(n.id as Guid, |r, ti, _| {
                    let t = &r.world.things[ti];
                    (t.key.clone(), t.born)
                }) {
                    keys.insert(n.id, kb);
                }
            }
            if party_idx.contains(&ti) {
                members.push((party_idx.iter().position(|&p| p == ti).unwrap_or(0), rec));
            } else {
                things.push(WorldThing {
                    projectile: rec.thing_type == thing_type::PROJECTILE,
                    explosion: false,
                    record: rec,
                });
            }
        }
        members.sort_by_key(|(slot, _)| *slot);
        let members: Vec<ThingRecord> = members.into_iter().map(|(_, r)| r).collect();
        let current_member = members.first().map_or(0, |m| m.id);
        let host = self.host();
        let timers: Vec<TimerRecord> = host
            .as_ref()
            .map(|h| h.pending_timers())
            .unwrap_or_default()
            .into_iter()
            .map(|t| TimerRecord {
                instance: t.instance as u32,
                key: t.key as u32,
                due: t.due_ms.max(0) as u32,
                args: t.params.map(f32::to_bits),
            })
            .collect();
        let captures: Vec<CaptureRecord> = things
            .iter()
            .flat_map(|w| {
                let g = w.record.id as i32;
                host.as_ref()
                    .map(|h| h.capturers(g))
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |(inst, v)| CaptureRecord {
                        thing: g as u32,
                        instance: inst as u32,
                        value: v as u32,
                    })
            })
            .collect();
        let mut saver = LiveSaver {
            h: self,
            host: host.clone(),
            cached,
        };
        let written: Vec<&ThingRecord> = things
            .iter()
            .filter(|t| rules.writes(t))
            .map(|t| &t.record)
            .collect();
        let head = self.world_head(loc, &written);
        let world = build_world_file(
            WorldSnapshot {
                sectors: head.sectors,
                entrances: head.entrances,
                conversation_places: head.conversation_places,
                volumes: head.volumes,
                level_scene: head.level_scene,
                location_scene: head.location_scene,
                things,
                timers,
                captures,
            },
            &rules,
            &AllEffectsSaved,
            &mut saver,
        );
        let (next_guid, next_effect) = {
            let st = self.st();
            (st.next_guid, 0u32)
        };
        let next_script = host
            .as_ref()
            .map_or(0, |h| h.save_world(&[]).counter.max(0) as u32);
        let next_effect = self
            .rpg()
            .map_or(next_effect, |r| r.disc.next_effect_id() as u32);
        // The location's level and scene files as the chronicle names them (`natives seq` §1.3: the developer
        // start's names as given).
        let (level, scene, chron_section) = {
            let st = self.st();
            let c = st.chron.as_ref();
            let (level, scene) = c
                .and_then(|c| c.locs.get(loc as usize))
                .map(|l| (l.level.clone(), l.scene.clone()))
                .unwrap_or((level.into_bytes(), scene.into_bytes()));
            // A chronicle read from its file (save §3.2): its section with the running locations.
            let section = c.and_then(|c| {
                let base = c.section.as_ref()?;
                Some(vtm_game::save::write::chronicle_section(base, &c.locs))
            });
            (level, scene, section)
        };
        let chronicle = match chron_section {
            Some(mut c) => {
                c.current = loc as i32;
                c
            }
            None => ChronicleSection {
                file: Name32::new(b"AutoChronicle"),
                active: 1,
                current: loc as i32,
                locations: vec![LocationRecord {
                    level: Name32::new(&level),
                    scene: Name32::new(&scene),
                    ..LocationRecord::default()
                }],
                ..ChronicleSection::default()
            },
        };
        let flag_bits = {
            let st = self.st();
            let mut w = [0u32; 32];
            for (bit, word) in (0..1024).map(|b| (b, b / 32)) {
                if st.sys.seq.flags.get(bit) {
                    w[word] |= 1 << (bit % 32);
                }
            }
            w
        };
        let quests = self.quest_records();
        let chronicle_scripts: Vec<vtm_game::save::write::ChronicleInstance> = host
            .as_ref()
            .map(|h| {
                h.chronicle()
                    .into_iter()
                    .filter_map(|id| {
                        let i = h.instance(id)?;
                        Some(vtm_game::save::write::ChronicleInstance {
                            class: Name32::new(i.class.as_bytes()),
                            instance: id as u32,
                            args: script_args(&i.args),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // save §3.6 rev 9: the 16 teleport records (natives_seq §6.6).
        let teleporters = self.st().sys.seq.teleports.words();
        let main = build_main_file(
            MainSnapshot {
                chronicle,
                flag_bits,
                quests,
                chronicle_scripts,
                teleporters,
                clock: clock_words(clock),
                next_thing_id: next_guid.max(0) as u32,
                next_script_id: next_script,
                next_treasure_serial: self.rpg().map_or(0, |r| r.items.treasure_serials()),
                next_effect_id: next_effect,
                shops: self.rpg().map_or(Vec::new(), |r| r.items.shop_saves()),
                party: (!network).then_some(PartySnapshot {
                    gold: gold as i32,
                    words: [1, 1, 1, 1],
                    current_member,
                    members,
                }),
            },
            title,
            &AllEffectsSaved,
            &mut saver,
        );
        self.0.save_keys.borrow_mut().extend(keys);
        let mut store = self.0.saves.borrow_mut();
        match slot {
            Some(slot) => {
                // `save repair` §2: the other world files of the current save folder that the engine
                // wrote before save rev 10 are repaired on their way into the slot.
                let st = self.st();
                let mut repair = st
                    .install
                    .as_ref()
                    .map(|i| InstallRepair::new(i, &main.chronicle));
                let r = write_slot_repaired(
                    &mut *store,
                    slot,
                    &main,
                    loc,
                    &world,
                    repair.as_mut().map(|r| r as &mut dyn WorldRepair),
                );
                if let Err(e) = r {
                    log::warn!("save into slot {slot}: {e}");
                }
                let (logs, foreign) = repair.map(|r| (r.log, r.foreign)).unwrap_or_default();
                for l in foreign {
                    log::warn!(
                        "save into slot {slot}: location {l}: its world file holds no scene record and its scene \
                         things' records are not of the location's scene; copied as it is"
                    );
                }
                for l in logs {
                    log::info!(
                        "save into slot {slot}: location {} repaired (head rebuilt: {}, corpses given their death \
                         clip: {}, without one: {})",
                        l.location,
                        l.repaired.head,
                        l.repaired.corpses,
                        l.repaired.corpses_left
                    );
                }
            }
            None => {
                if !vtm_game::save::write::write_location(&mut *store, loc, &world) {
                    log::warn!("location {loc}: its world file cannot be written");
                }
            }
        }
        store.take_opens()
    }

    /// The quest log as save records (save §3.4, `quests chronicle` §7).
    fn quest_records(&self) -> Vec<QuestRecord> {
        let log = self.with_quests(|q, _| q.saved());
        log.slots
            .iter()
            .enumerate()
            .filter_map(|(i, q)| {
                let q = q.as_ref()?;
                Some(QuestRecord {
                    slot: i as u32,
                    name: Name32::new(&q.name),
                    title_key: Name32::new(&q.short_key),
                    description_key: Name32::new(&q.long_key),
                    number: i as u32,
                    flags: q.flags as u32,
                    value: q.value as i32,
                    icon: Name32::new(&q.icon),
                    word: 0,
                    items: q
                        .items
                        .iter()
                        .map(|it| QuestItemRecord {
                            name: Name32::new(&it.name_key),
                            description_key: Name32::new(&it.desc_key),
                            flags: it.flags as u32,
                            value: it.value as i32,
                            icon: Name32::new(&it.icon),
                            steps: it.steps.max(0) as u32,
                            current_step: it.cur_step.max(0) as u32,
                        })
                        .collect(),
                })
            })
            .collect()
    }

    /// The autosave of a location start: the current location's world into the current save
    /// folder (after its read attempt, `quests chronicle` §5.1), then slot 0. Returns the file opens it made.
    pub fn autosave(&self, clock: &ClockState) -> Vec<OpenEvent> {
        // `mp save` §3.3: a client writes no autosave and reads no world file.
        if self.0.net_client.get() {
            return Vec::new();
        }
        let loc = {
            let st = self.st();
            if st.running.is_none() {
                return Vec::new();
            }
            st.chron.as_ref().and_then(|c| c.live_loc).unwrap_or(0) as u32
        };
        // The location's own world file is looked for first.
        let _ = self
            .0
            .saves
            .borrow_mut()
            .read(&vtm_game::save::store::current_location(loc));
        let mut opens = self.0.saves.borrow_mut().take_opens();
        let title = vtm_game::save::slots::title(&self.autosave_title(clock.game_ms));
        opens.extend(self.write_save(Some(0), title, clock, true));
        opens
    }

    /// The autosave title: `<scene name> (hh:mm:ss)`, the scene name the text of the string
    /// key `<location scene stem>S` (the key itself when no string table holds it; `<unknown scene>` without a location
    /// scene), the game time of the save.
    pub fn autosave_title(&self, game_ms: u64) -> Vec<u8> {
        let scene = self
            .st()
            .running
            .as_ref()
            .and_then(|r| r.world.scene_stem.clone());
        let name = scene.map(|s| {
            let key = vtm_game::save::slots::scene_title_key(s.to_ascii_uppercase().as_bytes());
            self.string_table(&key).unwrap_or(key)
        });
        vtm_game::save::slots::autosave_text(
            name.as_deref(),
            game_ms.min(u64::from(u32::MAX)) as u32,
        )
    }

    /// A location left for another one is written to the current save folder (`quests chronicle` §5.1; its
    /// scripts' `save` callbacks have just run). Returns the file opens.
    pub fn write_location(&self, clock: &ClockState) -> Vec<OpenEvent> {
        if self.st().running.is_none() {
            return Vec::new();
        }
        self.write_save(None, Name120::default(), clock, true)
    }

    /// The save of the save dialog into `slot` with the input text as its title; the
    /// scripts' `save` callbacks run (contract §7.4). Returns the file opens.
    pub fn save_game(&self, slot: u32, title: &[u8], clock: &ClockState) -> Vec<OpenEvent> {
        self.write_save(
            Some(slot),
            vtm_game::save::slots::title(title),
            clock,
            false,
        )
    }

    /// The titles of the slots 0 … 29 without opening a file (the save dialog's list): the multiplayer slots while
    /// this program hosts a network game.
    pub fn save_titles(&self) -> Vec<Option<Vec<u8>>> {
        self.slot_titles(self.0.net_host.get())
    }

    /// The titles of the single-player or the multiplayer slots 0 … 29 without opening a file.
    pub fn slot_titles(&self, multiplayer: bool) -> Vec<Option<Vec<u8>>> {
        let base = if multiplayer {
            vtm_game::save::store::MP_SLOT_BASE
        } else {
            0
        };
        let store = self.0.saves.borrow();
        (0..30u32)
            .map(|slot| {
                let b = store.get(&vtm_game::save::store::slot_main(base + slot))?;
                Some(MainFile::read_title(&b).ok()?.text().to_vec())
            })
            .collect()
    }

    /// The lobby's load dialog reads the title of every existing multiplayer slot (`mp save` §3.1, O
    /// `mp3s_fromsave`: `mp0/!main.nsg` and `mp1/!main.nsg` read when it opens); returns the file opens.
    pub fn read_mp_slot_titles(&self) -> Vec<OpenEvent> {
        let mut store = self.0.saves.borrow_mut();
        let _ = vtm_game::save::slots::list_slots_of(&mut *store, true);
        store.take_opens()
    }

    /// Load Saved on the create-game screen: the main file of multiplayer slot
    /// `n` is read (no party section is used), the current save folder is emptied and made again and every world
    /// file of the slot copied into it; no location is entered. `None` when the slot does not exist or its main file
    /// is damaged. The file opens stay in the tree's log ([`Handle::take_save_opens`]).
    pub fn read_mp_save(&self, n: u32) -> Option<MainFile> {
        use vtm_game::save::restore::prepare_load;
        use vtm_game::save::store::{
            CURRENT_DIR, current_location, join, location_file, slot_folder,
        };
        let slot = vtm_game::save::store::mp_slot(n);
        let mut store = self.0.saves.borrow_mut();
        let main = match prepare_load(&mut *store, slot, &mut vtm_formats::save::ScanForEnd) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("multiplayer load: {e}");
                return None;
            }
        };
        if !store.recreate_dir(CURRENT_DIR) {
            log::warn!("multiplayer load: the current save folder cannot be rebuilt");
        }
        let dir = slot_folder(slot);
        for i in 0..main.chronicle.locations.len() as u32 {
            let _ = store.copy(&join(&dir, &location_file(i)), &current_location(i));
        }
        Some(main)
    }

    /// The record of player `id` as it stands in the running game (`mp save` §6.3: what a leaving write of the
    /// character file takes), as a save writes a thing record. `None` when the thing is not in the live location.
    pub fn player_record(&self, id: u32) -> Option<ThingRecord> {
        let loc = self
            .st()
            .chron
            .as_ref()
            .and_then(|c| c.live_loc)
            .unwrap_or(0) as u32;
        let ti = self.run(|r, _| r.index_of(id as i32))??;
        self.thing_record(ti, loc)
    }

    /// The load dialog reads the title of every existing slot; returns the file opens.
    pub fn read_slot_titles(&self) -> Vec<OpenEvent> {
        let mut store = self.0.saves.borrow_mut();
        let _ = vtm_game::save::slots::list_slots(&mut *store);
        store.take_opens()
    }

    /// The save tree's file opens not yet reported.
    pub fn take_save_opens(&self) -> Vec<OpenEvent> {
        self.0.saves.borrow_mut().take_opens()
    }

    /// Reads slot `slot` for a load: the main file, after the current
    /// save folder has taken the slot's location files (fs §10.5), and the world file of the saved current location
    /// read from there (two reads). `None` when the slot does not exist or its main file is damaged (refused).
    pub fn read_save(&self, slot: u32) -> Option<(MainFile, Option<WorldFile>)> {
        use vtm_game::save::restore::{prepare_load, read_location};
        use vtm_game::save::store::{CURRENT_DIR, current_location, join, location_file};
        let mut store = self.0.saves.borrow_mut();
        let main = match prepare_load(&mut *store, slot, &mut vtm_formats::save::ScanForEnd) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("load: {e}");
                return None;
            }
        };
        if !store.recreate_dir(CURRENT_DIR) {
            log::warn!("load: the current save folder cannot be rebuilt");
        }
        let dir = slot_dir(false, slot);
        for i in 0..main.chronicle.locations.len() as u32 {
            let _ = store.copy(&join(&dir, &location_file(i)), &current_location(i));
        }
        let cur = u32::try_from(main.chronicle.current).unwrap_or(0);
        let world = read_location(&mut *store, cur).and_then(|w| match w {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("load: location {cur}: {e}");
                None
            }
        });
        drop(store);
        Some((main, world))
    }

    /// After a load's build: the saved state the item,
    /// discipline and party systems hold is put back: the shops, and per saved actor its stats (base and current),
    /// soak, disciplines with levels and quick slots, a player's name and experience, and its inventory (the carried
    /// items' things were made by the build, out of the world): worn items in their slots, grid items at their saved
    /// cells, the held item in the hand, the rest by the placement rule.
    pub fn restore_saved_state(&self, main: &MainFile, world: &WorldFile) {
        let Some(rpg) = self.rpg() else { return };
        rpg.items.restore_shops(&main.shops);
        let members = main.party.as_ref().map_or(&[][..], |p| &p.members[..]);
        let records: Vec<&ThingRecord> = members.iter().chain(world.things.iter()).collect();
        self.restore_saved_actors(&records);
        self.restore_follow_flags(members);
        // `save` §3.8 mark 17: the load restores the next effect id; the instances started for the restored
        // effects took their saved ids above, so the ids they were first given are free again.
        rpg.disc
            .set_effect_id_after_load(i32::try_from(main.next_effect_id).unwrap_or(i32::MAX));
    }

    /// The members' second flag words after a load (`party` rev 13 §2.5, save §4.2; VERIFICATION Q720
    /// answered): each member's whole word is restored as read, the follow flag (4096) with the other bits, also when
    /// every member's word is 0 (a slot saved with every member's flag cleared loads with every member standing by;
    /// nothing else sets the flag).
    pub(crate) fn restore_follow_flags(&self, members: &[ThingRecord]) {
        let words: Vec<(Guid, u32)> = members
            .iter()
            .filter_map(|r| r.actor().map(|a| (r.id as Guid, a.flags2)))
            .collect();
        for (g, w) in words {
            if self.on(g, |_, _, _| ()).is_none() {
                continue;
            }
            self.aext(g, |e| e.flags2 = Some(w as i32));
        }
    }

    /// The actors' part of [`Handle::restore_saved_state`] (also for a location read back from its file on
    /// re-entering it, `quests chronicle` §5.2).
    pub fn restore_saved_actors(&self, records: &[&ThingRecord]) {
        use vtm_game::rpg::items::{ItemData, Restored, flag, saved::effect_of};
        let Some(rpg) = self.rpg() else { return };
        // The first id handed to an effect instance that then took its saved id.
        let mut first_given: Option<i32> = None;
        for &r in records {
            let Some(a) = r.actor() else { continue };
            let g = r.id as Guid;
            if self.on(g, |_, _, _| ()).is_none() {
                continue;
            }
            // `save` rev 17 with `combat` rev 26 §12 "Later": a dead body's expiry and fade
            // start are part of the saved thing.
            {
                let st = &mut *self.st();
                let e = st.sys.thing.ext.entry(g).or_default();
                e.expire_ms = r.expiry.min(i32::MAX as u32) as i32;
                e.death_fade_ms = a.word_b.min(i32::MAX as u32) as i32;
                e.death_fade_started = false;
            }
            let stats_saved = a.stats.iter().any(|&v| v != 0.0);
            self.on(g, |run, ti, _| {
                let t = &mut run.world.things[ti];
                if stats_saved {
                    for (d, s) in t.stats.iter_mut().zip(a.stats.iter()) {
                        *d = *s;
                    }
                }
            });
            if a.base_stats.iter().any(|&v| v != 0.0) {
                self.aext(g, |e| {
                    e.base = Some(std::array::from_fn(|i| a.base_stats[i]));
                    e.soak = a.soak;
                    e.soak_base = a.base_soak;
                    e.soak_set = true;
                });
            }
            // save rev 8 §4.2, `saveload` rev 6 §4.2: the saved instances with their levels and slots, in
            // the reverse of the saved order, the named one selected (a non-player actor's brain, made after this,
            // then takes its class levels and numbers the slots again, `ai` rev 13 §3.8).
            let saved: Vec<(String, i32, i32)> = a
                .disciplines
                .iter()
                .map(|d| {
                    (
                        String::from_utf8_lossy(d.name.text()).into_owned(),
                        d.level,
                        d.quick_slot,
                    )
                })
                .filter(|(n, _, _)| !n.is_empty())
                .collect();
            let selected = String::from_utf8_lossy(a.selected.text()).into_owned();
            let selected = (!selected.is_empty() && selected != "...").then_some(selected);
            rpg.disc.restore_saved(g, &saved, selected.as_deref());
            // Every effect word restored as read: an over-time effect keeps its next-tick time
            // (word 1), so it does not tick at the load. The effects were started in the saved order;
            // each saved record goes to the first not yet matched effect of its name.
            let mut taken: Vec<i32> = Vec::new();
            let mut ids: Vec<(i32, i32)> = Vec::new();
            let active = rpg.disc.effects(g);
            for e in a.effects.iter().filter(|e| e.level() >= 0) {
                let name = String::from_utf8_lossy(e.name.text()).to_ascii_lowercase();
                let Some(x) = active.iter().find(|x| {
                    !taken.contains(&x.id)
                        && rpg
                            .disc
                            .effect_table
                            .get(x.def)
                            .name
                            .eq_ignore_ascii_case(&name)
                }) else {
                    continue;
                };
                taken.push(x.id);
                rpg.disc
                    .restore_next_tick(g, x.id, u64::from(e.next_tick()));
                // Word 3, the instance id, restored as read too: the restored instance takes no new id (O
                // `saveload`, `m6/saveload_sp3` t 151: the first `AddActorEffectByLevel` after the load gets the saved
                // next id).
                ids.push((x.id, i32::try_from(e.instance_id()).unwrap_or(0)));
            }
            rpg.disc.restore_effect_ids(g, &ids);
            rpg.rekey_effect_scripts(&ids);
            if let Some(first) = ids
                .iter()
                .filter(|&&(given, saved)| saved > 0 && saved != given)
                .map(|&(given, _)| given)
                .min()
            {
                first_given = Some(first_given.map_or(first, |f: i32| f.min(first)));
            }
            if let vtm_formats::save::Part::Player(_, p) = &r.part {
                let name = String::from_utf8_lossy(p.name.text()).into_owned();
                if !name.is_empty() {
                    rpg.party.host.names.borrow_mut().insert(g, name);
                }
                rpg.party.set_experience(
                    g,
                    vtm_game::rpg::party::system::Experience {
                        available: p.experience_available,
                        total: p.experience_total,
                    },
                );
            }
            // The inventory: what the actor holds now goes; the saved items come back.
            for old in rpg.items.clear_inventory(g) {
                if rpg.items.host.held.borrow_mut().remove(&old) {
                    self.remove_thing(old);
                }
            }
            let inv = &a.inventory;
            let eq = inv.equipped;
            let held = inv.held.record.as_deref().filter(|_| inv.held.id != 0);
            let items = inv
                .items
                .iter()
                .rev()
                .map(|ir| (ir, false))
                .chain(held.map(|ir| (ir, true)));
            for (ir, in_hand) in items {
                let id = ir.id as Guid;
                if self.on_record(id, |_, _, _| ()).is_none() {
                    continue;
                }
                let Some(template) = rpg
                    .items
                    .data
                    .item_template(&ir.template.text().to_ascii_lowercase())
                else {
                    continue;
                };
                let part = ir.item().cloned().unwrap_or_default();
                let effects = part.effects.iter().map(|(n, w)| effect_of(n, w)).collect();
                let place = if in_hand {
                    Restored::Hand
                } else if part.flags & flag::BEINGWORN != 0 {
                    let by_word = vtm_game::rpg::items::saved::position_loc(part.inventory_pos)
                        .filter(|l| !l.is_grid());
                    let slot = if by_word.is_some() {
                        by_word
                    } else if ir.id == eq[0] {
                        Some(Loc::RightWeapon)
                    } else if ir.id == eq[2] || ir.id == eq[5] {
                        Some(Loc::LeftWeapon)
                    } else if ir.id == eq[3] {
                        Some(Loc::Body)
                    } else {
                        None
                    };
                    Restored::Worn(slot)
                } else if let Some(loc) =
                    vtm_game::rpg::items::saved::position_loc(part.inventory_pos)
                        .filter(|l| l.is_grid())
                    && part.cell[0] >= 0
                    && part.cell[1] >= 0
                {
                    // save §4.4 rev 6: put back at the saved position and cell.
                    Restored::Grid(loc, (part.cell[0] as u8, part.cell[1] as u8))
                } else if part.cell[0] >= 0 && part.cell[1] >= 0 {
                    Restored::Cell((part.cell[0] as u8, part.cell[1] as u8))
                } else {
                    Restored::Auto
                };
                rpg.items.host.held.borrow_mut().insert(id);
                rpg.items.host.restoring.set(true);
                rpg.items.restore_item(
                    g,
                    vtm_game::rpg::items::saved::SavedItem {
                        id,
                        template,
                        flags: part.flags,
                        amount: part.amount,
                        effects,
                    },
                    place,
                );
                rpg.items.host.restoring.set(false);
            }
            // save §4.2: "on reading the shape-shift is applied again" (D): the saved template and flags, after the
            // inventory is back (natives_actor §7.4: the items cannot be taken out while changed).
            if let Some((name, flags)) = &a.shape {
                let template = String::from_utf8_lossy(name.text()).into_owned();
                // `save` §4.2 rev 16: the weapon of the change applied again gets no thing id.
                self.st().sys.actor.shape_reading = true;
                let applied = vtm_game::services::actor::ActorDisciplines::shape_shift(
                    self,
                    g,
                    &template,
                    *flags as i32,
                );
                self.st().sys.actor.shape_reading = false;
                if !applied {
                    log::warn!(
                        "load: actor {g}: the shape change into {template:?} cannot be applied again"
                    );
                }
            }
        }
        // `save` §4.2: a restored effect instance takes no new id, so the ids it was given while its actor
        // was rebuilt are handed out again (O `m5/quest_chronicle` t 866, 1066: the location's scripts' first
        // `AddActorEffectByValue` after a re-entry gets the id that follows the last one handed out before it).
        if let Some(first) = first_given {
            rpg.disc.give_back_effect_ids(first);
        }
    }

    /// The world file of a location in the current save folder (`quests chronicle` §5.2: a location entered
    /// again is restored from it; two read opens, the existence test and the read). `None` when there is none or it
    /// cannot be read.
    pub fn read_saved_location(&self, loc: u32) -> Option<WorldFile> {
        let mut store = self.0.saves.borrow_mut();
        match vtm_game::save::restore::read_location(&mut *store, loc)? {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("location {loc}: its world file cannot be read: {e}");
                None
            }
        }
    }

    /// The current save folder is emptied.
    pub fn clear_current_saves(&self) {
        let ok = self
            .0
            .saves
            .borrow_mut()
            .recreate_dir(vtm_game::save::store::CURRENT_DIR);
        if !ok {
            log::warn!("saves: the current save folder cannot be emptied");
        }
    }

    /// The saved keys of the things of this run's saves.
    pub fn saved_key(&self, id: u32) -> Option<(Key, Option<u64>)> {
        self.0.save_keys.borrow().get(&id).cloned()
    }

    /// The files of the save tree (paths relative to `SaveGames`, lower case, `/`-separated) and their bytes.
    pub fn save_tree(&self) -> Vec<(String, Vec<u8>)> {
        let store = self.0.saves.borrow();
        let mut v = Vec::new();
        for d in folders() {
            for name in store.list(&d) {
                let path = format!("{d}\\{name}");
                if let Some(b) = store.get(&path) {
                    let rel = path.replace('\\', "/").to_ascii_lowercase();
                    let rel = rel.strip_prefix("savegames/").unwrap_or(&rel).to_string();
                    v.push((rel, b));
                }
            }
        }
        v.sort();
        v
    }
}

/// The quest log of a save's quest records (the inverse of the save's records; `quests chronicle` §7).
pub fn quest_log(records: &[QuestRecord]) -> vtm_game::rpg::quest::SavedQuestLog {
    use vtm_game::rpg::quest::log::QuestItem;
    let mut slots: Vec<Option<vtm_game::rpg::quest::Quest>> = Vec::new();
    for r in records {
        let i = r.slot as usize;
        if slots.len() <= i {
            slots.resize(i + 1, None);
        }
        slots[i] = Some(vtm_game::rpg::quest::Quest {
            name: r.name.text().to_vec(),
            flags: r.flags as i32,
            short_key: r.title_key.text().to_vec(),
            long_key: r.description_key.text().to_vec(),
            icon: r.icon.text().to_vec(),
            value: r.value.max(0) as u32,
            items: r
                .items
                .iter()
                .map(|it| QuestItem {
                    flags: it.flags as i32,
                    steps: it.steps as i32,
                    cur_step: it.current_step as i32,
                    name_key: it.name.text().to_vec(),
                    desc_key: it.description_key.text().to_vec(),
                    icon: it.icon.text().to_vec(),
                    picture: it.icon.text().to_vec(),
                    value: it.value.max(0) as u32,
                })
                .collect(),
        });
    }
    vtm_game::rpg::quest::SavedQuestLog { slots }
}

/// File opens of the save tree as `files` events of tick `t`.
pub fn push_opens(events: &mut crate::hooks::EventLog, t: u64, opens: Vec<OpenEvent>) {
    use vtm_trace::dump::{Event as DumpEvent, OpenEvent as FileOpen, OpenMode, Src};
    for o in opens {
        events.push(DumpEvent::Open(FileOpen {
            t,
            src: Src::Engine,
            res: o.path,
            mode: if o.mode == 'w' {
                OpenMode::W
            } else {
                OpenMode::R
            },
            ok: o.ok,
        }));
    }
}

/// The save tree of a new run.
pub fn new_store() -> SaveTree {
    SaveTree::Mem(MemStore::new())
}

/// The save tree of a run: in memory (a test-mode run) or the game folder's `SaveGames` on disk (`vtm play`).
pub enum SaveTree {
    Mem(MemStore),
    Disk(Box<DiskStore>),
}

impl SaveTree {
    fn store(&mut self) -> &mut dyn SaveStore {
        match self {
            SaveTree::Mem(s) => s,
            SaveTree::Disk(s) => &mut **s,
        }
    }

    /// The file's bytes without logging an open.
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        match self {
            SaveTree::Mem(s) => s.get(path).cloned(),
            SaveTree::Disk(s) => s.get(path),
        }
    }

    /// The files of a folder.
    pub fn list(&self, dir: &str) -> Vec<String> {
        match self {
            SaveTree::Mem(s) => s.list(dir),
            SaveTree::Disk(s) => s.list(dir),
        }
    }

    /// Takes the logged opens.
    pub fn take_opens(&mut self) -> Vec<OpenEvent> {
        match self {
            SaveTree::Mem(s) => s.take_opens(),
            SaveTree::Disk(s) => s.take_opens(),
        }
    }

    /// Logs an open made outside the save tree (a network game's chronicle reads), with the save opens.
    pub fn log_open(&mut self, mode: char, ok: bool, path: String) {
        let e = OpenEvent { mode, ok, path };
        match self {
            SaveTree::Mem(s) => s.opens.push(e),
            SaveTree::Disk(s) => s.opens.push(e),
        }
    }
}

impl SaveStore for SaveTree {
    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        self.store().read(path)
    }

    fn peek(&mut self, path: &str) -> Option<Vec<u8>> {
        self.store().peek(path)
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        self.store().write(path, bytes)
    }

    fn dir_exists(&self, dir: &str) -> bool {
        match self {
            SaveTree::Mem(s) => s.dir_exists(dir),
            SaveTree::Disk(s) => s.dir_exists(dir),
        }
    }

    fn recreate_dir(&mut self, dir: &str) -> bool {
        self.store().recreate_dir(dir)
    }

    fn copy(&mut self, from: &str, to: &str) -> bool {
        self.store().copy(from, to)
    }
}

/// Bit 0x800 of actor flag word 2: an own description text follows the record (save §4.2).
const AF2_OWN_DESCRIPTION: u32 = 0x800;

/// The second flag word as a save writes it: the actor's word
/// with `cleared` (the restrained bit of a feed's victim) and bit 0x800 (no own description text is kept) taken out.
fn flags2_written(word: u32, cleared: u32) -> u32 {
    word & !cleared & !AF2_OWN_DESCRIPTION
}
