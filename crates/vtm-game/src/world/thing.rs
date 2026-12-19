//! Things: the properties a thing gets from its collected modifiers and its key.

use super::codex::Codex;
use super::modifiers::{Mod, find, id, stat_of_id};
use super::orient::{self, Matrix};

/// Number of soak damage types.
pub const SOAK_COUNT: usize = 10;
/// The modifier id of the soak of damage type 0 (ids 148 … 157 give types 0 … 9, `combat` §8.3).
pub const SOAK_FIRST_ID: u32 = 148;
/// Number of actor stats (`ACTOR_STAT_*` values 0 .. 18).
pub const STAT_COUNT: usize = 19;
/// Value of an actor stat that no modifier sets.
pub const STAT_DEFAULT: f32 = 20.0;
/// Default health and maximum health of an actor.
pub const HEALTH_DEFAULT: f32 = 100.0;
/// Highest team value.
pub const TEAM_MAX: i32 = 19;

/// The identity of a thing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    /// `player:<name>` (lower-cased name).
    Player(String),
    /// `scene:<stem>#<index>` with `@<instance>` for instance 2 and later.
    Scene {
        stem: String,
        index: u32,
        instance: u32,
    },
    /// `spawn:<template>#<ordinal>`.
    Spawn { template: String, ordinal: u32 },
}

/// The name part of a `player:` key: the thing's current name in lower case, control
/// characters dropped, blanks, tabs, `/`, `\`, `#` and `@` replaced by `_`.
pub fn player_key_name(name: &str) -> String {
    name.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .map(|c| match c {
            ' ' | '\t' | '/' | '\\' | '#' | '@' => '_',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

impl Key {
    /// The key text, as the dump and the event streams write it: a scene key also counts as keyed now for the
    /// instance numbers of [`dump_instance`].
    pub fn text(&self) -> String {
        if let Key::Scene { stem, instance, .. } = self {
            dump_instance::keyed(stem, *instance);
        }
        self.text_untracked()
    }

    /// The key text without counting it as keyed: for the records that are not run-directory files (the draw,
    /// particle and walker trace records of `neutral dump` §6.7 – §6.9) and for diagnostics.
    pub fn text_untracked(&self) -> String {
        match self {
            Key::Player(n) => format!("player:{n}"),
            Key::Scene {
                stem,
                index,
                instance,
            } if *instance > 1 => format!("scene:{stem}#{index}@{instance}"),
            Key::Scene { stem, index, .. } => format!("scene:{stem}#{index}"),
            Key::Spawn { template, ordinal } => format!("spawn:{template}#{ordinal}"),
        }
    }
}

/// The instance numbers of scene builds as the recording gives them (`neutral dump` §5.3 "Instance numbers as the
/// reference run gives them"): a dump identity only (the restore results are unaffected). Every scene the engine
/// builds is a new instance; it gets its number when it is built, which is the tick its first thing is keyed (a
/// location or scene load, a save-game load that rebuilds the scene: the build's scripts are constructed in that
/// tick): 1, unless a thing of another instance of the same scene file was keyed (in the dump or in any stream) in
/// the same tick or the tick before; then the highest number of those instances plus 1. The number stays with the
/// instance (its things' [`Key::Scene`] `instance`). The engine runs one game per thread, so the record is the
/// thread's; until [`dump_instance::start`] is called (unit tests that build worlds) nothing is counted and every
/// build is instance 1.
pub mod dump_instance {
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Keyed {
        /// The tick written now; `None` before a run starts.
        tick: Option<u64>,
        /// The last tick in which a thing of each instance was keyed: scene file stem → instance number → tick.
        last: HashMap<String, HashMap<u32, u64>>,
    }

    thread_local! {
        static KEYED: RefCell<Keyed> = RefCell::new(Keyed::default());
    }

    /// A run starts at tick `t`: no instance keyed yet.
    pub fn start(t: u64) {
        KEYED.with(|k| {
            *k.borrow_mut() = Keyed {
                tick: Some(t),
                last: HashMap::new(),
            }
        });
    }

    /// The tick from now on (each frame's tick, and the checkpoint tick of the dump records).
    pub fn set_tick(t: u64) {
        KEYED.with(|k| {
            let mut k = k.borrow_mut();
            if k.tick.is_some() {
                k.tick = Some(t);
            }
        });
    }

    /// A thing of instance `n` of the scene file `stem` is keyed now.
    pub(super) fn keyed(stem: &str, n: u32) {
        KEYED.with(|k| {
            let mut k = k.borrow_mut();
            let Some(t) = k.tick else { return };
            match k.last.get_mut(stem) {
                Some(m) => {
                    m.insert(n, t);
                }
                None => {
                    k.last.insert(stem.to_owned(), HashMap::from([(n, t)]));
                }
            }
        });
    }

    /// The number of a new build of the scene file `stem` made now.
    pub fn new_build(stem: &str) -> u32 {
        KEYED.with(|k| {
            let k = k.borrow();
            let Some(t) = k.tick else { return 1 };
            k.last
                .get(stem)
                .and_then(|m| {
                    m.iter()
                        .filter(|&(_, &at)| at == t || at + 1 == t)
                        .map(|(&n, _)| n)
                        .max()
                })
                .map_or(1, |n| n + 1)
        })
    }
}

/// Where a thing came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    LevelScene,
    LocationScene,
    DefaultPlayer,
    BladeTrail,
    /// Created at run time (a script spawn, m5-int).
    Spawned,
}

/// A thing of the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub key: Key,
    /// The scene key of a scene thing whose dump key is another one (a thing of player kind is keyed `player:<name>`,
    /// `neutral dump` rev 17 §5.3): the scene record it was built from stays known by it ([`Thing::scene_key`]).
    pub scene_key: Option<Key>,
    pub origin: Origin,
    /// The thing type (collected id 16), a `THING_TYPE_*` value.
    pub thing_type: i32,
    /// The template name the thing was created from, lower-cased.
    pub tmpl: String,
    /// The collected modifiers in collected order.
    pub modifiers: Vec<Mod>,
    /// Creation tick of a run-time thing.
    pub born: Option<u64>,
    /// The id-1 angles as given, when an id-1 modifier was applied.
    pub euler: Option<[f32; 3]>,
    pub rotation: Matrix,
    pub position: [f32; 3],
    /// The sector index, `None` when in none.
    pub sector: Option<usize>,
    /// The thing flag word (id 7, plus `THING_FLAG_FINALIZED` once brought alive).
    pub flags: u32,
    /// Item flags (id 21).
    pub item_flags: u32,
    /// Stack size (id 22).
    pub count: i32,
    /// Actor flags (id 114).
    pub actor_flags: u32,
    pub health: f32,
    pub max_health: f32,
    /// The team value (id 249).
    pub team: i32,
    /// Base and current stat values, indexed by stat number.
    pub stats: [f32; STAT_COUNT],
    /// The template's base and current soak of the damage types 0 … 9 (ids 148 … 157, real; default 0;
    /// `combat` §8.3 rev 24: every actor built from a template, a spawned one included).
    pub soaks: [f32; SOAK_COUNT],
    /// Actor kind (id 138).
    pub actor_kind: u8,
    /// Model name (id 4) and whether it was found.
    pub model: Option<Vec<u8>>,
    /// Motion set name (id 9; only with a model).
    pub motion_set: Option<Vec<u8>>,
    pub foley: Option<Vec<u8>>,
    pub ai: Option<Vec<u8>>,
    /// Script class (id 11).
    pub class: Option<Vec<u8>>,
    /// Default weapon template (id 93).
    pub default_weapon: Option<Vec<u8>>,
    /// The default weapon taken when brought alive: its template, lower-cased (not a thing of the world).
    pub wielded: Option<String>,
    /// A new game's starting character: the weapon its character file wears (`npc` §4 `item … equip`, read while
    /// the template is built), whose item is made when the party first enters a world; until then its weapon type
    /// is the one the standard motion counts.
    pub start_weapon: Option<String>,
    /// Active effects: (effect name, level).
    pub effects: Vec<(String, i32)>,
    /// Region sector list of a region thing.
    pub region_sectors: Vec<u32>,
    /// The baked vertex colours of a scene thing, one per vertex of its model, in group order;
    /// empty when the scene gives none.
    pub colours: Vec<u32>,
    /// The pose (rotation rows, position) the thing had when it was brought alive: saved as
    /// the second pose of its record and restored with it; `None` until it is recorded.
    pub birth_pose: Option<([[f32; 3]; 3], [f32; 3])>,
    /// A scene thing restored from a world file: its record
    /// is written again with the pair 0, 0 (the reading applied the colour values but did not keep the pair).
    pub restored_from_save: bool,
}

/// The thing type of an explosion (template id 16 = 10; no `Codex.THING_TYPE_*` constant names it).
pub const EXPLOSION_TYPE: i32 = 10;

impl Thing {
    /// A thing of a type with the defaults of §4.3.
    pub fn new(key: Key, origin: Origin, thing_type: i32, tmpl: String, codex: &Codex) -> Thing {
        Thing {
            key,
            scene_key: None,
            origin,
            thing_type,
            tmpl,
            modifiers: Vec::new(),
            born: None,
            euler: None,
            rotation: orient::IDENTITY,
            position: [0.0; 3],
            sector: None,
            flags: 0,
            item_flags: 0,
            count: 0,
            actor_flags: 0,
            health: HEALTH_DEFAULT,
            max_health: HEALTH_DEFAULT,
            team: codex.team_value("NONE").unwrap_or(8),
            stats: [STAT_DEFAULT; STAT_COUNT],
            soaks: [0.0; SOAK_COUNT],
            actor_kind: 0,
            model: None,
            motion_set: None,
            foley: None,
            ai: None,
            class: None,
            default_weapon: None,
            wielded: None,
            start_weapon: None,
            effects: Vec::new(),
            region_sectors: Vec::new(),
            colours: Vec::new(),
            birth_pose: None,
            restored_from_save: false,
        }
    }

    /// The key that names the thing's scene record (`scene:<stem>#<index>`) for a scene thing, else its key.
    pub fn scene_key(&self) -> &Key {
        self.scene_key.as_ref().unwrap_or(&self.key)
    }

    /// The dump category (lower-case `THING_TYPE_*` suffix).
    pub fn category(&self, codex: &Codex) -> String {
        codex.category(self.thing_type).unwrap_or_else(|| {
            // Thing type 10 (template id 16) is an explosion, which has no Codex constant (`neutral dump` §5.3,
            // `combat` §11.1).
            if self.thing_type == EXPLOSION_TYPE {
                "explosion".to_string()
            } else {
                format!("type{}", self.thing_type)
            }
        })
    }

    /// True for actors and players.
    pub fn is_living(&self, codex: &Codex) -> bool {
        Some(self.thing_type) == codex.type_value("ACTOR")
            || Some(self.thing_type) == codex.type_value("PLAYER")
    }

    /// True for items, weapons and armour.
    pub fn is_itemish(&self, codex: &Codex) -> bool {
        ["ITEM", "WEAPON", "ARMOR"]
            .iter()
            .any(|s| codex.type_value(s) == Some(self.thing_type))
    }

    /// True for region things.
    pub fn is_region(&self, codex: &Codex) -> bool {
        codex.type_value("REGION") == Some(self.thing_type)
    }

    /// The reported orientation (pitch, roll, yaw) of the thing's rotation.
    pub fn reported_orientation(&self) -> [f64; 3] {
        orient::reported(&self.rotation)
    }

    /// Applies the collected modifiers in their collected order. `sector_count` is the
    /// level's number of sectors (id 3 values at or above it are ignored).
    pub fn apply(&mut self, mods: Vec<Mod>, sector_count: usize, codex: &Codex) {
        let living = self.is_living(codex);
        let itemish = self.is_itemish(codex);
        for m in &mods {
            match m.id {
                id::ORIENTATION => {
                    let a = m.vec3();
                    self.euler = Some(a);
                    self.rotation = orient::matrix_of_euler(a);
                    // The orientation clears the position.
                    self.position = [0.0; 3];
                }
                id::POSITION => self.position = m.vec3(),
                id::SECTOR => {
                    let s = m.word() as usize;
                    self.sector = (s < sector_count).then_some(s);
                }
                id::MODEL => self.model = non_empty(m.name()),
                id::FOLEY => self.foley = non_empty(m.name()),
                id::FLAGS => self.flags = m.word(),
                id::MOTION_SET => self.motion_set = non_empty(m.name()),
                id::CLASS => self.class = non_empty(m.name()),
                id::ITEM_FLAGS if itemish => self.item_flags = m.word(),
                id::COUNT if itemish => self.count = m.int(),
                id::HEALTH if living => self.health = m.int() as f32,
                id::MAX_HEALTH if living => self.max_health = m.int() as f32,
                id::AI => self.ai = non_empty(m.name()),
                id::DEFAULT_WEAPON if living => self.default_weapon = non_empty(m.name()),
                id::ACTOR_FLAGS if living => self.actor_flags = m.word(),
                id::ACTOR_KIND if living => self.actor_kind = m.byte(),
                id::TEAM if living => self.team = m.int().clamp(0, TEAM_MAX),
                other if living => {
                    if let Some(k) = stat_of_id(other) {
                        self.stats[k as usize] = m.real();
                    } else if (SOAK_FIRST_ID..SOAK_FIRST_ID + SOAK_COUNT as u32).contains(&other) {
                        self.soaks[(other - SOAK_FIRST_ID) as usize] = m.real();
                    }
                }
                _ => {}
            }
        }
        // `load` §9 "Lights": a thing whose template gives it a dynamic light (modifier 121,
        // `world` §9.3) carries `THING_FLAG_DYNALIGHT` (O: `torchflame`, whose id-7 word is 32).
        if find(&mods, LIGHT_ID).is_some() {
            self.flags |= codex.flag("DYNALIGHT");
        }
        self.modifiers = mods;
    }

    /// A collected modifier by id.
    pub fn modifier(&self, id: u32) -> Option<&Mod> {
        find(&self.modifiers, id)
    }
}

/// The template light modifier.
const LIGHT_ID: u32 = 121;

fn non_empty(name: &[u8]) -> Option<Vec<u8>> {
    (!name.is_empty()).then(|| name.to_vec())
}
