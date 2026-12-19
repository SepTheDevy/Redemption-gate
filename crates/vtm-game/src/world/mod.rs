//! World state: the loaded location (level, scenes, things, sectors) and its neutral-dump view.
//!
//! * [`codex`]: the Codex constants (thing types and flags, teams, stats) read from `Codex.nob`.
//! * [`modifiers`]: modifier records and the collection rule.
//! * [`thing`]: things and the properties their modifiers set.
//! * [`orient`]: table trigonometry, the id-1 matrix and the reported angles.
//! * [`sectors`]: sectors, portal links, containment and the visibility walk.
//! * [`load`]: the level-start sequence.
//! * [`dump`]: the `level_loaded` neutral-dump records.

pub mod codex;
pub mod dump;
pub mod load;
pub mod modifiers;
pub mod orient;
pub mod sectors;
pub mod thing;

use std::path::Path;

use vtm_formats::archive::Resources;
use vtm_formats::ent::npc::Character;
use vtm_formats::ent::{InstallAssets, Tables};
use vtm_formats::world::{nil, nsd};
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::DataRoots;

pub use load::{Context, LoadError, Location, load_location};
pub use sectors::Sector;
pub use thing::{Key, Origin, Thing, player_key_name};

/// Far clip used when the scene's field is 0.
pub const DEFAULT_FAR_CLIP: f32 = 10_000.0;

/// The scene settings applied when the scene begins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneSettings {
    pub fog_mode: u32,
    pub fog_colour: [f32; 3],
    pub fog_near: f32,
    pub fog_far: f32,
    pub far_clip: f32,
    pub sky_model: Vec<u8>,
    pub sky_anim: Vec<u8>,
    pub music: Vec<u8>,
    pub music_volume: u32,
    pub ambient: Vec<u8>,
    pub ambient_volume: u32,
    pub room_type: u32,
}

impl SceneSettings {
    /// Fog, far clip, sky, music and ambient from the location scene (the level scene when there is none); the room
    /// type from the level scene (the location scene when there is none; 0 when neither exists).
    pub fn choose(scenes: &[Option<nsd::Scene>; 2]) -> SceneSettings {
        let mut s = SceneSettings::default();
        if let Some(sc) = scenes[1].as_ref().or(scenes[0].as_ref()) {
            let t = &sc.trailer;
            s.fog_mode = t.fog_mode;
            s.fog_colour = t.fog_colour;
            s.fog_near = t.fog_near;
            s.fog_far = t.fog_far;
            s.far_clip = if t.far_clip == 0.0 {
                DEFAULT_FAR_CLIP
            } else {
                t.far_clip
            };
            s.sky_model = t.sky_model.clone();
            s.sky_anim = t.sky_anim.clone();
            s.music = t.music.clone();
            s.music_volume = t.music_volume;
            s.ambient = t.ambient.clone();
            s.ambient_volume = t.ambient_volume;
        } else {
            s.far_clip = DEFAULT_FAR_CLIP;
        }
        s.room_type = scenes[0]
            .as_ref()
            .or(scenes[1].as_ref())
            .map_or(0, |sc| sc.trailer.room_type);
        s
    }
}

/// One light of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightRef {
    /// Light `index` of sector `sector`'s light records.
    Sector { sector: usize, index: usize },
    /// The level light (lights things in sectors with flag 0x10000).
    Level,
    /// The dynamic light of a thing with `THING_FLAG_DYNALIGHT` (index into the thing list).
    Thing(usize),
}

/// A loaded location.
#[derive(Clone, Debug)]
pub struct World {
    /// `.nil` stem, lower-cased.
    pub level_stem: String,
    /// Location scene stem, lower-cased (`None` without a location scene).
    pub scene_stem: Option<String>,
    /// The location scene file name as it was asked for (`None` without a location scene): the scene the world
    /// holds, which a save names (`quests chronicle` §5.3: a `ChangeScene` to a file that does not exist leaves
    /// the old scene, while the chronicle names the new one).
    pub scene_file: Option<Vec<u8>>,
    pub level: nil::Level,
    /// Level scene (slot 0) and location scene (slot 1).
    pub scenes: [Option<nsd::Scene>; 2],
    pub sectors: Vec<Sector>,
    pub things: Vec<Thing>,
    /// Party members in slot order (indices into `things`).
    pub party: Vec<usize>,
    /// The party's gold.
    pub gold: i64,
    /// The character file values of the default player.
    pub character: Option<Character>,
    /// Whether `character` gives the default player its own stat limits: set
    /// with the character (the file read, or the values of its earlier read that a carried player keeps); cleared
    /// when the default player is restored from a save's record, a player built without reading its file.
    pub character_limits: bool,
    pub settings: SceneSettings,
    /// The tick at which the location was loaded.
    pub start_tick: u64,
    /// The sector flag words that differ from the level file's (as scripts see them, `nil` §6.1), by sector
    /// index: those scripts changed and those read back from the
    /// location's world file. Rev 7 / `save` rev 13 §6.2: they belong to the location's world (kept while
    /// it is resident, written into its world file, restored from it); a world built from its level file starts
    /// without any.
    pub sector_words: std::collections::BTreeMap<usize, u32>,
}

/// The thing ids of a location start: per thing (world order) its id, and the next free id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartIds {
    pub ids: Vec<i32>,
    /// The id of each default weapon taken (wielder's thing index, id): the weapon is not a world thing here.
    pub weapons: Vec<(usize, i32)>,
    /// The next id after the player and the scene records (before the things created while bringing them alive).
    pub after_scene: i32,
    pub next: i32,
}

impl World {
    /// Puts the things into a new order: `order[k]` is the old index of the thing that takes place k (a permutation
    /// of `0..things.len()`; the call does nothing otherwise). The party list and the sectors' region lists follow
    /// the moved things. Used before a location is built up from its saved world, whose things enter the world in
    /// the file's order.
    pub fn reorder_things(&mut self, order: &[usize]) {
        let n = self.things.len();
        let mut new_of = vec![usize::MAX; n];
        for (k, &old) in order.iter().enumerate() {
            match new_of.get_mut(old) {
                Some(x) if *x == usize::MAX => *x = k,
                _ => return,
            }
        }
        if order.len() != n {
            return;
        }
        let mut old: Vec<Option<Thing>> = std::mem::take(&mut self.things)
            .into_iter()
            .map(Some)
            .collect();
        self.things = order.iter().filter_map(|&i| old[i].take()).collect();
        for p in &mut self.party {
            *p = new_of[*p];
        }
        for s in &mut self.sectors {
            for r in &mut s.regions {
                if let Some(&k) = new_of.get(*r) {
                    *r = k;
                }
            }
        }
    }

    /// The ids of the start from `first` on: the default player (its default weapon first), the
    /// level scene's things then the location scene's in record order, a thing with a default weapon after its
    /// weapon; then the things created while the scene is brought alive (blade trails, here in world order).
    /// Things spawned later take the following ids ([`StartIds::next`] on).
    pub fn start_ids(&self, first: i32) -> StartIds {
        let n = self.things.len();
        let rank = |o: Origin| match o {
            Origin::DefaultPlayer => 0,
            Origin::LevelScene => 1,
            Origin::LocationScene => 2,
            Origin::BladeTrail | Origin::Spawned => 3,
        };
        let mut order: Vec<usize> = (0..n).collect();
        // A stable sort keeps the record order inside each group.
        order.sort_by_key(|&i| rank(self.things[i].origin));
        let mut ids = vec![0; n];
        let mut weapons = Vec::new();
        let mut next = first;
        let mut after_scene = first;
        for i in order {
            if rank(self.things[i].origin) == 3 && after_scene == first {
                after_scene = next;
            }
            if self.things[i].wielded.is_some() {
                weapons.push((i, next));
                next += 1;
            }
            ids[i] = next;
            next += 1;
        }
        if after_scene == first {
            after_scene = next;
        }
        StartIds {
            ids,
            weapons,
            after_scene,
            next,
        }
    }

    /// The table of a place kind: from the level scene, replaced by the location scene's when that has a record.
    fn place_table<'a>(
        &'a self,
        f: impl Fn(&'a nsd::Scene) -> &'a [nsd::Place],
    ) -> &'a [nsd::Place] {
        let level = self.scenes[0].as_ref().map_or(&[][..], &f);
        match self.scenes[1].as_ref().map(&f) {
            Some(loc) if !loc.is_empty() => loc,
            _ => level,
        }
    }

    /// The world's entrance places.
    pub fn entrance_places(&self) -> &[nsd::Place] {
        self.place_table(|s| &s.entrance_places)
    }

    /// The world's conversation places.
    pub fn conversation_places(&self) -> &[nsd::Place] {
        self.place_table(|s| &s.conversation_places)
    }

    /// The world's interest points (level scene's, replaced by the location scene's when it has any).
    pub fn interest_points(&self) -> &[nsd::InterestPoint] {
        let level = self.scenes[0]
            .as_ref()
            .map_or(&[][..], |s| &s.interest_points[..]);
        match self.scenes[1].as_ref().map(|s| &s.interest_points[..]) {
            Some(loc) if !loc.is_empty() => loc,
            _ => level,
        }
    }

    /// The things currently in a sector (indices into `things`).
    pub fn things_in(&self, sector: usize) -> Vec<usize> {
        (0..self.things.len())
            .filter(|&i| self.things[i].sector == Some(sector))
            .collect()
    }

    /// The world's lights: the sector light records, the level light when the level has one, and the dynamic
    /// lights of things with `THING_FLAG_DYNALIGHT`.
    pub fn lights(&self, codex: &codex::Codex) -> Vec<LightRef> {
        let mut out = Vec::new();
        for (s, sec) in self.sectors.iter().enumerate() {
            out.extend((0..sec.lights.len()).map(|index| LightRef::Sector { sector: s, index }));
        }
        if self.level.has_level_light {
            out.push(LightRef::Level);
        }
        let dyn_bit = codex.flag("DYNALIGHT");
        if dyn_bit != 0 {
            out.extend(
                (0..self.things.len())
                    .filter(|&i| self.things[i].flags & dyn_bit != 0)
                    .map(LightRef::Thing),
            );
        }
        out
    }

    /// The reported orientation (pitch, roll, yaw) of a thing. The single re-orientation of resting actors
    /// is a write of the AI's facing restore at home, not of the load.
    pub fn reported_orientation(&self, thing: usize) -> [f64; 3] {
        self.things[thing].reported_orientation()
    }
}

/// A game install opened for world loads: the mounted resources, the start-up tables and the Codex constants.
pub struct Install {
    pub fs: GameFs,
    pub res: Resources,
    pub tables: Tables,
    pub codex: codex::Codex,
    /// The starting characters read so far, by template (lower-case): a later location entry builds the engine's
    /// party slot from them without reading the file again.
    pub characters: std::collections::HashMap<Vec<u8>, Character>,
}

impl Install {
    /// Opens an install directory: mounts its archives, reads the start-up tables and the Codex
    /// constants.
    pub fn open(dir: &Path) -> Result<Install, String> {
        let fs = GameFs::new(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let res = Resources::mount(&fs, DataRoots::configure(&fs, None, None));
        let tables = {
            let assets = InstallAssets::new(&fs, &res);
            Tables::load(&fs, &res, &assets)
        };
        let codex = codex::Codex::load(&fs, &res).map_err(|e| e.to_string())?;
        Ok(Install {
            fs,
            res,
            tables,
            codex,
            characters: Default::default(),
        })
    }

    /// A thing of a template made while a location runs ([`load::template_thing`]).
    pub fn template_thing(
        &self,
        template: &[u8],
        key: thing::Key,
        origin: thing::Origin,
        sectors: &[Sector],
    ) -> Option<(Thing, Vec<Thing>)> {
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        load::template_thing(&ctx, &self.tables, template, key, origin, sectors)
    }

    /// The weapon of the `equip` lines of the character file of a thing's template (modifier 59), when it has one
    /// ([`load::equipped_weapon`]): a thing made with a character file wears it from its template's application on, so
    /// its first standard-motion request is made with it.
    pub fn character_weapon(&self, t: &Thing) -> Option<String> {
        let file = modifiers::find(&t.modifiers, modifiers::id::CHARACTER)?
            .name()
            .to_vec();
        let assets = InstallAssets::new(&self.fs, &self.res);
        let mut ld = vtm_formats::ent::Loader::new(&self.fs, &self.res, &assets, &self.tables);
        let cf = ld.character(&file)?;
        load::equipped_weapon(&cf.character, &self.tables)
    }

    /// The level and scene files of a location, read without building it or changing the tables
    /// ([`load::location_files`]).
    pub fn location_files(
        &self,
        level: &[u8],
        scene: Option<&[u8]>,
    ) -> Result<load::LocationFiles, LoadError> {
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        load::location_files(&ctx, level, scene)
    }

    /// A location scene file, read without building anything or changing the tables ([`load::scene_file`]).
    pub fn scene_file(&self, name: &[u8]) -> Option<nsd::Scene> {
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        load::scene_file(&ctx, name)
    }

    /// The thing of a scene record as a location start builds it, not brought alive ([`load::scene_thing`]); the
    /// tables are not changed.
    pub fn scene_thing(
        &self,
        rec: &nsd::Thing,
        key: thing::Key,
        origin: thing::Origin,
        sector_count: usize,
    ) -> Option<Thing> {
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        load::scene_thing(&ctx, &self.tables, rec, key, origin, sector_count)
    }

    /// The developer start: a one-location chronicle of the given level and scene files, the default player at
    /// entrance key 0, loaded at `start_tick`.
    pub fn developer_start(
        &mut self,
        level: &[u8],
        scene: Option<&[u8]>,
        start_tick: u64,
    ) -> Result<World, LoadError> {
        self.load(level, scene, start_tick, None, true)
    }

    /// The ids a new game gives out while it builds the default player from `player`,
    /// numbered from `first`.
    pub fn new_game_player_ids(&self, player: &[u8], first: i32) -> Option<load::NewGamePlayerIds> {
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        load::new_game_player_ids(&ctx, &self.tables, player, first)
    }

    /// A location of a chronicle: as [`Install::developer_start`], with the starting
    /// character built from template `player` (the manifest's `PLAYER`, `party` §2.2).
    pub fn chronicle_location(
        &mut self,
        level: &[u8],
        scene: Option<&[u8]>,
        start_tick: u64,
        player: &[u8],
    ) -> Result<World, LoadError> {
        self.load(level, scene, start_tick, Some(player), true)
    }

    /// A location entered in any other way than the developer start or a chronicle load with an empty party (a
    /// `Jump` or scene request, an exit, a teleport, a return, a scene change, a save-game load; `load` §5 rev 22,
    /// `npc` §1 rev 3): no character file is read. The engine still builds its party slot (which the party's
    /// player takes) from the values of an earlier read of the template's file, if any.
    pub fn location_entry(
        &mut self,
        level: &[u8],
        scene: Option<&[u8]>,
        start_tick: u64,
        player: Option<&[u8]>,
    ) -> Result<World, LoadError> {
        self.load(level, scene, start_tick, player, false)
    }

    fn load(
        &mut self,
        level: &[u8],
        scene: Option<&[u8]>,
        start_tick: u64,
        player: Option<&[u8]>,
        read_character: bool,
    ) -> Result<World, LoadError> {
        let template = player.unwrap_or(load::PLAYER_TEMPLATE).to_ascii_lowercase();
        let assets = InstallAssets::new(&self.fs, &self.res);
        let ctx = Context {
            fs: &self.fs,
            res: &self.res,
            assets: &assets,
            codex: &self.codex,
        };
        let world = load_location(
            &ctx,
            &mut self.tables,
            &Location {
                level: level.to_vec(),
                scene: scene.map(<[u8]>::to_vec),
                entrance: 0,
                start_tick,
                player: player.map(<[u8]>::to_vec),
                read_character,
                known_character: self.characters.get(&template).cloned(),
            },
        )?;
        if read_character && let Some(c) = &world.character {
            self.characters.insert(template, c.clone());
        }
        Ok(world)
    }
}
