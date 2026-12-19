//! The level-start sequence: the location makeup (level, level scene, location scene),
//! the things of the scene records, the default player at the entrance place, bringing the things alive (default
//! weapons, start effects, blade trails), sector assignment and the region and sound lists of the sectors.

use std::collections::HashMap;

use vtm_formats::archive::Resources;
use vtm_formats::archive::ext::{replace, strip};
use vtm_formats::archive::request::Resource;
use vtm_formats::ent::npc::{self, Character};
use vtm_formats::ent::{Assets, Loader, Tables, read_resource};
use vtm_formats::nms::{self, MotionSet};
use vtm_formats::text::member_lines;
use vtm_formats::world::{nil, nsd};
use vtm_platform::fs::GameFs;

use super::codex::Codex;
use super::modifiers::{self, Mod, collect, collect_template, id};
use super::orient;
use super::sectors::{self, MAX_REGIONS_PER_SECTOR};
use super::thing::{self, Key, Origin, Thing, player_key_name};
use super::{SceneSettings, World};

/// The template of the default player character.
pub const PLAYER_TEMPLATE: &[u8] = b"player";
/// Weapon flag: the weapon has a blade trail.
pub const WEAPON_FLAG_TRAIL: u32 = 0x200;
/// The scene name the chronicles use for "no location scene".
pub const NO_SCENE: &[u8] = b"null";
/// Start effects by actor kind.
pub const KIND0_EFFECTS: [&str; 1] = ["ef_decreasefrenzy"];
pub const KIND2_EFFECTS: [&str; 2] = ["ef_increasemanaot", "ef_increasebloodot"];

/// Why a location could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    /// The level file was not found.
    #[error("level {0} not found")]
    LevelMissing(String),
    /// The level file was refused or malformed.
    #[error("level {0}: {1}")]
    LevelRefused(String, String),
}

/// What a location load needs from the running game.
pub struct Context<'a> {
    pub fs: &'a GameFs,
    pub res: &'a Resources,
    pub assets: &'a dyn Assets,
    pub codex: &'a Codex,
}

/// A location to load: the level name as the location names it, the location scene (or none), the entrance
/// key the party starts at, and the start tick (`born` of the things created during the start).
#[derive(Clone, Debug)]
pub struct Location {
    pub level: Vec<u8>,
    pub scene: Option<Vec<u8>>,
    pub entrance: i32,
    pub start_tick: u64,
    /// The template of the starting character: `player` in the developer start, `christof` (the manifest's
    /// `PLAYER`) in a new game. `None`: `player`.
    pub player: Option<Vec<u8>>,
    /// Whether the starting character's file is read (§5 rev 22: only the developer start and a chronicle load that
    /// is not a save load, each with an empty party, make a default player; `npc` §1 rev 3). Otherwise the engine's
    /// party slot is built from `known_character` (the values of an earlier read of the same template's file), else
    /// from no file, and no character file is read.
    pub read_character: bool,
    /// See `read_character`.
    pub known_character: Option<Character>,
}

/// The file stem of a name, lower-cased.
pub fn stem_of(name: &[u8]) -> String {
    let last = name
        .rsplit(|&b| b == b'/' || b == b'\\')
        .next()
        .unwrap_or(name);
    String::from_utf8_lossy(&strip(last)).to_ascii_lowercase()
}

fn read_scene(ctx: &Context<'_>, r: &Resource<'_>) -> Option<nsd::Scene> {
    let f = read_resource(ctx.fs, ctx.res, r)?;
    nsd::parse(&f.content).ok()
}

/// The files of a location: the level, its level scene and the location scene.
#[derive(Clone, Debug)]
pub struct LocationFiles {
    pub level: nil::Level,
    /// The level scene and the location scene (each `None` when its file is missing or refused).
    pub scenes: [Option<nsd::Scene>; 2],
    /// The location scene's name as given (`None` for no scene or [`NO_SCENE`]).
    pub scene_name: Option<Vec<u8>>,
}

/// Reads the files of a location without building anything: the level file (the level name with its
/// extension replaced by `nil`), the level scene, and the location scene unless it is [`NO_SCENE`].
pub fn location_files(
    ctx: &Context<'_>,
    level_name: &[u8],
    scene: Option<&[u8]>,
) -> Result<LocationFiles, LoadError> {
    let level_text = String::from_utf8_lossy(level_name).into_owned();
    // §2 item 2: the level file is the level name with its extension replaced by `nil`.
    let level_file = replace(level_name, b"nil");
    let f = read_resource(ctx.fs, ctx.res, &Resource::Level(&level_file))
        .ok_or_else(|| LoadError::LevelMissing(level_text.clone()))?;
    let level =
        nil::parse(&f.content).map_err(|e| LoadError::LevelRefused(level_text, e.to_string()))?;

    // §2 items 2–4: the level scene, then the location scene as a separate instance.
    let level_scene = read_scene(ctx, &Resource::SceneOfLevel(level_name));
    let scene_name = scene
        .map(<[u8]>::to_vec)
        .filter(|s| !strip(s).eq_ignore_ascii_case(NO_SCENE));
    let location_scene = scene_name
        .as_ref()
        .and_then(|s| read_scene(ctx, &Resource::Scene(s)));
    Ok(LocationFiles {
        level,
        scenes: [level_scene, location_scene],
        scene_name,
    })
}

/// A location scene file read without building anything or changing the tables: `None` for no name,
/// [`NO_SCENE`], or a file that is missing or refused.
pub fn scene_file(ctx: &Context<'_>, name: &[u8]) -> Option<nsd::Scene> {
    if name.is_empty() || strip(name).eq_ignore_ascii_case(NO_SCENE) {
        return None;
    }
    read_scene(ctx, &Resource::Scene(name))
}

/// Loads a location and begins its scene with the developer start's party: the default player character as
/// the only party member. `tables` are the start-up tables; template files a scene names are added to them.
pub fn load_location(
    ctx: &Context<'_>,
    tables: &mut Tables,
    loc: &Location,
) -> Result<World, LoadError> {
    let LocationFiles {
        level,
        scenes: [level_scene, location_scene],
        scene_name,
    } = location_files(ctx, &loc.level, loc.scene.as_deref())?;

    // Template files the scenes name.
    for scene in [&level_scene, &location_scene].into_iter().flatten() {
        for t in &scene.template_files {
            tables.load_template_file(ctx.fs, ctx.res, ctx.assets, t);
        }
    }

    let level_stem = stem_of(&loc.level);
    let scene_stem = scene_name.as_deref().map(stem_of);
    let mut world = World {
        level_stem: level_stem.clone(),
        scene_stem: scene_stem.clone(),
        scene_file: scene_name.clone().filter(|_| location_scene.is_some()),
        sectors: sectors::sectors_of(&level),
        level,
        scenes: [level_scene, location_scene],
        things: Vec::new(),
        party: Vec::new(),
        gold: 0,
        character: None,
        character_limits: false,
        settings: SceneSettings::default(),
        start_tick: loc.start_tick,
        sector_words: Default::default(),
    };
    world.settings = SceneSettings::choose(&world.scenes);

    let mut b = Builder {
        ctx,
        tables,
        motion_sets: HashMap::new(),
        models: HashMap::new(),
    };

    // §4: one thing per buildable scene record, level scene first.
    let sector_count = world.sectors.len();
    let mut level_instance = 1;
    for slot in 0..2 {
        let Some(scene) = &world.scenes[slot] else {
            continue;
        };
        let (stem, origin) = if slot == 0 {
            (level_stem.clone(), Origin::LevelScene)
        } else {
            (
                scene_stem.clone().unwrap_or_default(),
                Origin::LocationScene,
            )
        };
        // `neutral dump` §5.3: the build's instance number (1 unless an earlier instance of the scene file was
        // keyed in this tick or the tick before, as after a save-game load that rebuilds the scene); §2 item 4: a
        // scene file loaded twice gives its things twice, the later with the next number (`@2` at a start).
        let instance = if slot == 1 && world.scenes[0].is_some() && stem == level_stem {
            level_instance + 1
        } else {
            thing::dump_instance::new_build(&stem)
        };
        if slot == 0 {
            level_instance = instance;
        }
        let mut built = Vec::new();
        for (i, rec) in scene.things.iter().enumerate() {
            let key = Key::Scene {
                stem: stem.clone(),
                index: i as u32,
                instance,
            };
            if let Some(mut t) = b.scene_thing(key, origin, rec, sector_count) {
                // `neutral dump` rev 17 §5.3: a thing of player kind is keyed by its name (its character file's
                // `name`, else its template), whoever placed it; its scene record stays known by `scene_key`.
                if Some(t.thing_type) == b.ctx.codex.type_value("PLAYER") {
                    let name = b.character_name(&t);
                    let scene = std::mem::replace(&mut t.key, Key::Player(player_key_name(&name)));
                    t.scene_key = Some(scene);
                }
                built.push(t);
            }
        }
        world.things.extend(built);
    }

    // §5: the default player character, the only party member, at the entrance place.
    let player_template = loc.player.as_deref().unwrap_or(PLAYER_TEMPLATE);
    let known = (!loc.read_character).then(|| loc.known_character.clone().unwrap_or_default());
    if let Some((mut player, character)) = b.default_player(player_template, sector_count, known) {
        // `animation` §8.5 rev 20 (C1 cause M12): a new game's starting character (the manifest's `PLAYER`) wears
        // the weapon of its character file's `equip` lines before it comes alive.
        if loc.player.is_some() {
            player.start_weapon = b.equipped_weapon(&character);
        }
        world.gold = character.cash_added;
        world.character = Some(character);
        world.character_limits = true;
        // `save` rev 7 §4.1: the starting character is brought alive with the identity rotation at the origin
        // (its home pose), before the entrance place puts it there.
        player.birth_pose = Some((crate::world::orient::IDENTITY, [0.0; 3]));
        world.things.push(player);
        let p = world.things.len() - 1;
        world.party.push(p);
    }
    let places = world.entrance_places().to_vec();
    for (n, &ti) in world.party.iter().enumerate() {
        let t = &mut world.things[ti];
        match find_place(&places, loc.entrance, n as u32 + 1) {
            Some(pl) => {
                t.position = pl.position;
                t.rotation = orient::matrix_of_rows(pl.rotation);
                t.euler = None;
                t.sector = Some(pl.sector as usize);
            }
            None => {
                t.position = [0.0; 3];
                t.rotation = orient::IDENTITY;
                t.euler = None;
                t.sector = Some(0);
            }
        }
    }

    // §4.4: bring every scene thing and the player alive.
    let finalized = ctx.codex.flag("FINALIZED");
    let mut trails = Vec::new();
    for ti in 0..world.things.len() {
        world.things[ti].flags |= finalized;
        if world.things[ti].is_living(ctx.codex) {
            b.take_default_weapon(&mut world.things[ti], &mut trails, &world.sectors);
            start_effects(&mut world.things[ti]);
        }
    }
    // §5.3 spawn ordinals: by creation tick, then position, then creation order.
    for t in &mut trails {
        t.born = Some(loc.start_tick);
    }
    assign_spawn_ordinals(&mut trails);
    world.things.extend(trails);

    // §4.5, §7.1: region lists and scene sounds of the sectors.
    world.enter_regions(ctx.codex);
    world.enter_sounds();
    Ok(world)
}

/// The thing ids a new game gives out while it builds the default player, before any location (§4.6 "New game",
/// rev 4): the character file's item things in file order (a worn weapon with the blade-trail flag followed at once by
/// its blade trail when the wearer's motion set, applied before the character file, has the `Weapon` point), then the
/// default weapon, then the player. Ids are numbered from `first`; `next` is the first id after the player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGamePlayerIds {
    /// (template, slot word, id) per item line whose template exists, in file order.
    pub items: Vec<(String, String, i32)>,
    /// (trail template, id of its weapon item, id) of the worn weapon's blade trail.
    pub trail: Option<(String, i32, i32)>,
    /// (template, id) of the default weapon.
    pub default_weapon: Option<(String, i32)>,
    pub player: i32,
    pub next: i32,
}

/// The ids of a new game's default player built from `template`; `None` for an unknown template.
pub fn new_game_player_ids(
    ctx: &Context<'_>,
    tables: &Tables,
    template: &[u8],
    first: i32,
) -> Option<NewGamePlayerIds> {
    let mods = collect_template(template, &tables.templates).ok()?;
    let mut b = Builder {
        ctx,
        tables,
        motion_sets: HashMap::new(),
        models: HashMap::new(),
    };
    let pos = |id: u32| mods.iter().position(|m| m.id == id);
    // The motion set counts for a trail only when it is applied before the character file.
    let motion = match (pos(id::MOTION_SET), pos(id::CHARACTER)) {
        (Some(m), Some(c)) if m < c => non_empty(mods[m].name()),
        _ => None,
    };
    let weapon_point = nms::attach_id(b"Weapon").unwrap_or(0);
    let has_point = motion.as_ref().is_some_and(|ms| {
        b.motion_set(ms)
            .is_some_and(|s| s.attach_bone(weapon_point) >= 0)
    });
    let character = modifiers::find(&mods, id::CHARACTER)
        .map(|m| m.name().to_vec())
        .and_then(|f| {
            let mut loader = Loader::new(ctx.fs, ctx.res, ctx.assets, tables);
            loader.character(&f).map(|c| c.character.clone())
        })
        .unwrap_or_default();
    let mut out = NewGamePlayerIds::default();
    let mut next = first;
    for line in character.items.iter().filter(|i| i.template_known) {
        let tmpl = String::from_utf8_lossy(&line.template).to_ascii_lowercase();
        let item = next;
        next += 1;
        out.items.push((
            tmpl,
            String::from_utf8_lossy(&line.slot_word).into_owned(),
            item,
        ));
        if line.slot != Some(npc::Slot::Equip) || !has_point || out.trail.is_some() {
            continue;
        }
        let Ok(wmods) = collect_template(&line.template, &tables.templates) else {
            continue;
        };
        let wflags = modifiers::find(&wmods, id::WEAPON_FLAGS).map_or(0, Mod::word);
        let trail = modifiers::find(&wmods, id::TRAIL_TEMPLATE).and_then(|m| non_empty(m.name()));
        if let Some(trail) = trail.filter(|_| wflags & WEAPON_FLAG_TRAIL != 0) {
            out.trail = Some((
                String::from_utf8_lossy(&trail).to_ascii_lowercase(),
                item,
                next,
            ));
            next += 1;
        }
    }
    if let Some(w) = modifiers::find(&mods, id::DEFAULT_WEAPON).and_then(|m| non_empty(m.name())) {
        out.default_weapon = Some((String::from_utf8_lossy(&w).to_ascii_lowercase(), next));
        next += 1;
    }
    out.player = next;
    out.next = next + 1;
    Some(out)
}

fn non_empty(name: &[u8]) -> Option<Vec<u8>> {
    (!name.is_empty()).then(|| name.to_vec())
}

/// A thing of a template created while a location runs: built from the template's
/// collected modifiers as a scene thing is and brought alive (§4.4: FINALIZED, an actor's default weapon and
/// start effects). The caller places it. `None` for an unknown template or one without a thing type. The blade trail
/// things of its default weapon are returned too (placed at the thing, §6.1).
pub fn template_thing(
    ctx: &Context<'_>,
    tables: &Tables,
    template: &[u8],
    key: Key,
    origin: Origin,
    sectors: &[sectors::Sector],
) -> Option<(Thing, Vec<Thing>)> {
    let mods = collect_template(template, &tables.templates).ok()?;
    let mut b = Builder {
        ctx,
        tables,
        motion_sets: HashMap::new(),
        models: HashMap::new(),
    };
    let tmpl = String::from_utf8_lossy(template).to_ascii_lowercase();
    let mut t = b.build(key, origin, tmpl, mods, sectors.len())?;
    t.flags |= ctx.codex.flag("FINALIZED");
    let mut trails = Vec::new();
    if t.is_living(ctx.codex) {
        b.take_default_weapon(&mut t, &mut trails, sectors);
        start_effects(&mut t);
    }
    Some((t, trails))
}

/// The thing of one scene record as a location start builds it, without bringing it alive: its modifiers
/// collected over its templates (only the template files already loaded), its model and motion set. `None` when the
/// record names no known template or no thing type.
pub fn scene_thing(
    ctx: &Context<'_>,
    tables: &Tables,
    rec: &nsd::Thing,
    key: Key,
    origin: Origin,
    sector_count: usize,
) -> Option<Thing> {
    let mut b = Builder {
        ctx,
        tables,
        motion_sets: HashMap::new(),
        models: HashMap::new(),
    };
    b.scene_thing(key, origin, rec, sector_count)
}

/// The entrance (or conversation) place for (key, order n), n ≥ 1 the party member's number:
/// the first record in file order with that key and order n, wherever it stands; if there is none, the n-th record with
/// that key and order 0 in file order; if the key has at least one but fewer than n records of order 0, the last of
/// them; if it has none, no place.
pub fn find_place(places: &[nsd::Place], key: i32, n: u32) -> Option<&nsd::Place> {
    places
        .iter()
        .find(|p| p.key == key && p.order == n)
        .or_else(|| {
            let defaults: Vec<&nsd::Place> = places
                .iter()
                .filter(|p| p.key == key && p.order == 0)
                .collect();
            let k = (n.max(1) as usize).min(defaults.len());
            k.checked_sub(1).map(|k| defaults[k])
        })
}

/// The modifier id of an actor's aura: a byte, the `ACTOR_AURA_*` value the actor starts
/// with.
pub const AURA_MODIFIER: u32 = 27;

/// The aura an actor starts with: the
/// first payload byte of its collected id-27 modifier, 0 without one (the player has none) and for a thing that is not
/// an actor.
pub fn start_aura(t: &Thing, codex: &Codex) -> u8 {
    if !t.is_living(codex) {
        return 0;
    }
    t.modifier(AURA_MODIFIER).map_or(0, Mod::byte)
}

/// The ambient level before any scene has set it.
pub const AMBIENT_START_LEVEL: f32 = 0.25;

/// The percent law L: for a whole percent p in 0..100 the single-precision number nearest to
/// the exact product p·c (ties to even), c the single-precision number nearest to 1/100. A percent above 100 and any
/// negative percent give L(100) = 1.0. A scene's music and ambient percent take the same law (§4.5,
/// `load` §10).
pub fn percent_level(p: i64) -> f32 {
    if !(0..=100).contains(&p) {
        return 1.0;
    }
    // p (7 bits) times c (24 bits) is exact in f64; `as f32` rounds to nearest, ties to even.
    (p as f64 * f64::from(0.01f32)) as f32
}

/// The getter of a level (`GetMusicVolume`, `GetAmbientVolume`, `natives misc` §4.5): ⌊100·level⌋ with the product
/// taken exactly.
pub fn level_percent(level: f32) -> i32 {
    (100.0 * f64::from(level)).floor() as i32
}

/// The ambient level a scene sets when it begins: L(a), a = the scene's ambient percent.
pub fn scene_ambient_level(settings: &SceneSettings) -> f32 {
    percent_level(i64::from(settings.ambient_volume))
}

/// The gain of a playing ambient loop after a level change: it follows
/// a lower gain but never rises above the gain it started with.
pub fn ambient_gain(start_gain: f32, new_gain: f32) -> f32 {
    new_gain.min(start_gain)
}

fn start_effects(t: &mut Thing) {
    let names: &[&str] = match t.actor_kind {
        0 => &KIND0_EFFECTS,
        2 => &KIND2_EFFECTS,
        _ => &[],
    };
    for n in names {
        if !t.effects.iter().any(|(e, _)| e == n) {
            t.effects.push((n.to_string(), 0));
        }
    }
}

fn assign_spawn_ordinals(things: &mut [Thing]) {
    let mut order: Vec<usize> = (0..things.len()).collect();
    let r = |v: f32| (f64::from(v) * 1000.0).round() as i64;
    order.sort_by_key(|&i| {
        let t = &things[i];
        (
            t.tmpl.clone(),
            t.born,
            r(t.position[0]),
            r(t.position[1]),
            r(t.position[2]),
            i,
        )
    });
    let mut counts: HashMap<String, u32> = HashMap::new();
    for i in order {
        let n = counts.entry(things[i].tmpl.clone()).or_default();
        *n += 1;
        things[i].key = Key::Spawn {
            template: things[i].tmpl.clone(),
            ordinal: *n,
        };
    }
}

struct Builder<'a, 'b> {
    ctx: &'a Context<'b>,
    tables: &'a Tables,
    motion_sets: HashMap<Vec<u8>, Option<MotionSet>>,
    models: HashMap<Vec<u8>, bool>,
}

impl Builder<'_, '_> {
    /// Whether a model name loads (looked up as a `nod` model, `load` §3.2).
    fn model_loads(&mut self, name: &[u8]) -> bool {
        let key = name.to_ascii_lowercase();
        if let Some(&v) = self.models.get(&key) {
            return v;
        }
        let r = Resource::Model(name);
        let v = r
            .requests()
            .iter()
            .any(|q| self.ctx.res.open(self.ctx.fs, q).is_some());
        self.models.insert(key, v);
        v
    }

    fn motion_set(&mut self, name: &[u8]) -> Option<&MotionSet> {
        let key = nms::cache_key(name);
        if !self.motion_sets.contains_key(&key) {
            let set = read_resource(self.ctx.fs, self.ctx.res, &Resource::MotionSet(name))
                .map(|f| nms::parse(&member_lines(&f.content)));
            self.motion_sets.insert(key.clone(), set);
        }
        self.motion_sets.get(&key)?.as_ref()
    }

    /// Builds a thing from collected modifiers: `None` without a thing type.
    fn build(
        &mut self,
        key: Key,
        origin: Origin,
        tmpl: String,
        mods: Vec<Mod>,
        sector_count: usize,
    ) -> Option<Thing> {
        let ty = modifiers::find(&mods, id::THING_TYPE)?.int();
        let mut t = Thing::new(key, origin, ty, tmpl, self.ctx.codex);
        t.apply(mods, sector_count, self.ctx.codex);
        // §12: a model that does not load leaves the thing without one; a motion set needs a model.
        if let Some(m) = t.model.clone()
            && !self.model_loads(&m)
        {
            t.model = None;
        }
        if t.model.is_none() {
            t.motion_set = None;
        }
        Some(t)
    }

    fn scene_thing(
        &mut self,
        key: Key,
        origin: Origin,
        rec: &nsd::Thing,
        sector_count: usize,
    ) -> Option<Thing> {
        let mods: Vec<Mod> = rec.modifiers.iter().map(Mod::from_scene).collect();
        let collected = collect(&mods, &self.tables.templates).ok()?;
        let tmpl =
            String::from_utf8_lossy(rec.base_template().unwrap_or_default()).to_ascii_lowercase();
        let mut t = self.build(key, origin, tmpl, collected, sector_count)?;
        t.region_sectors = rec.region_sectors.clone();
        // `nsd` §5.6: a thing without a model skips the values.
        if t.model.is_some() {
            t.colours = rec.colours.clone();
        }
        Some(t)
    }

    /// The name of a player-kind thing: the `name` of its character file (template modifier `CHARACTER`, `npc`), or
    /// its template when it has none.
    fn character_name(&mut self, t: &Thing) -> String {
        modifiers::find(&t.modifiers, id::CHARACTER)
            .map(|m| m.name().to_vec())
            .and_then(|f| {
                let mut loader =
                    Loader::new(self.ctx.fs, self.ctx.res, self.ctx.assets, self.tables);
                loader
                    .character(&f)
                    .map(|c| String::from_utf8_lossy(&c.character.name).into_owned())
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| t.tmpl.clone())
    }

    /// The first weapon (a template with a weapon animation type, modifier 40) of a character file's `equip` lines,
    /// lower-cased.
    fn equipped_weapon(&self, character: &Character) -> Option<String> {
        equipped_weapon(character, self.tables)
    }

    /// The starting character from `template` (`player` in the developer start) and its character file.
    /// `known`: the character to use instead of reading its file.
    fn default_player(
        &mut self,
        template: &[u8],
        sector_count: usize,
        known: Option<Character>,
    ) -> Option<(Thing, Character)> {
        let mods = collect_template(template, &self.tables.templates).ok()?;
        let file = modifiers::find(&mods, id::CHARACTER).map(|m| m.name().to_vec());
        let character = match (&file, known) {
            (_, Some(c)) => c,
            (Some(f), None) => {
                let mut loader =
                    Loader::new(self.ctx.fs, self.ctx.res, self.ctx.assets, self.tables);
                loader
                    .character(f)
                    .map(|c| c.character.clone())
                    .unwrap_or_default()
            }
            (None, None) => Character::default(),
        };
        let name = String::from_utf8_lossy(&character.name).into_owned();
        let tmpl = String::from_utf8_lossy(template).to_ascii_lowercase();
        let mut t = self.build(
            Key::Player(player_key_name(&name)),
            Origin::DefaultPlayer,
            tmpl,
            mods,
            sector_count,
        )?;
        // The player's stats come from its character file.
        for (i, s) in npc::STATS.iter().enumerate() {
            if let Some(k) = (0..t.stats.len() as i32)
                .find(|&k| self.ctx.codex.stat_name(k).as_deref() == Some(s))
            {
                t.stats[k as usize] = character.stats[i].value;
            }
        }
        if let Some(h) = character.health {
            t.health = h;
        }
        if let Some(h) = character.max_health {
            t.max_health = h;
        }
        t.actor_flags |= self.ctx.codex.actor_flag("PARTY");
        Some((t, character))
    }

    /// An actor or player that holds no weapon takes its default weapon; a weapon with a blade trail and a
    /// motion set with the `Weapon` attachment point give a trail thing.
    fn take_default_weapon(
        &mut self,
        actor: &mut Thing,
        trails: &mut Vec<Thing>,
        sectors: &[sectors::Sector],
    ) {
        if actor.wielded.is_some() {
            return;
        }
        let Some(wname) = actor.default_weapon.clone() else {
            return;
        };
        let Ok(wmods) = collect_template(&wname, &self.tables.templates) else {
            return;
        };
        actor.wielded = Some(String::from_utf8_lossy(&wname).to_ascii_lowercase());
        let wflags = modifiers::find(&wmods, id::WEAPON_FLAGS).map_or(0, Mod::word);
        let Some(trail_name) = modifiers::find(&wmods, id::TRAIL_TEMPLATE)
            .map(|m| m.name().to_vec())
            .filter(|n| !n.is_empty())
        else {
            return;
        };
        if wflags & WEAPON_FLAG_TRAIL == 0 {
            return;
        }
        let Some(ms) = actor.motion_set.clone() else {
            return;
        };
        let weapon_point = nms::attach_id(b"Weapon").unwrap_or(0);
        if self
            .motion_set(&ms)
            .is_none_or(|s| s.attach_bone(weapon_point) < 0)
        {
            return;
        }
        let Ok(tmods) = collect_template(&trail_name, &self.tables.templates) else {
            return;
        };
        // A trail thing without a particle emitter is removed at once.
        let emits = modifiers::find(&tmods, id::PARTICLES)
            .is_some_and(|m| self.tables.particles.get(m.name()).is_some());
        if !emits {
            return;
        }
        let tmpl = String::from_utf8_lossy(&trail_name).to_ascii_lowercase();
        let key = Key::Spawn {
            template: tmpl.clone(),
            ordinal: 0,
        };
        let Some(mut t) = self.build(key, Origin::BladeTrail, tmpl, tmods, sectors.len()) else {
            return;
        };
        // The trail follows the animated weapon bone (animation spec). Without animation it is placed at the
        // wielder's position; its sector is the first sector containing that position.
        t.position = actor.position;
        t.rotation = orient::IDENTITY;
        t.euler = None;
        t.sector = sectors::containing_sector(sectors, t.position, actor.sector);
        trails.push(t);
    }
}

impl World {
    /// Enters every region thing into the region list of each sector of its region sector list.
    fn enter_regions(&mut self, codex: &Codex) {
        self.enter_region_things(codex, 0..self.things.len());
    }

    /// Enters the region things among `things` (thing indices, in this order) into the region list of each sector of
    /// their region sector list, after the regions the list already holds, while it holds fewer than 32 (§4.5,
    /// `nsd` §5.5).
    fn enter_region_things(&mut self, codex: &Codex, things: impl IntoIterator<Item = usize>) {
        for ti in things {
            let Some(t) = self.things.get(ti) else {
                continue;
            };
            if !t.is_region(codex) {
                continue;
            }
            for &s in &t.region_sectors {
                if let Some(sec) = self.sectors.get_mut(s as usize)
                    && sec.regions.len() < MAX_REGIONS_PER_SECTOR
                    && !sec.regions.contains(&ti)
                {
                    sec.regions.push(ti);
                }
            }
        }
    }

    /// Lists the sector and point sounds of both scenes with the sectors they name.
    fn enter_sounds(&mut self) {
        for slot in 0..2 {
            self.enter_scene_sounds(slot);
        }
    }

    /// The scene change of a resident location (`quests chronicle` rev 4 §5.3 "The replacement in detail", Q215
    /// answered), first half: in every sector the region list keeps its first k places, k the number of level-scene
    /// regions in it, and its later places are emptied (the list is not re-sorted: a list in another order keeps
    /// whatever its first k places hold); the sector and point sounds of the old location scene (slot 1) leave the
    /// sound lists. The regions taken out of the lists, for the things to forget their states (movement §9.1). Call
    /// it before the new scene file takes slot 1.
    pub fn leave_location_scene(&mut self) -> Vec<usize> {
        let mut out = Vec::new();
        for sec in &mut self.sectors {
            let k = sec
                .regions
                .iter()
                .filter(|&&r| {
                    self.things
                        .get(r)
                        .is_some_and(|t| t.origin == Origin::LevelScene)
                })
                .count();
            out.extend(sec.regions.drain(k.min(sec.regions.len())..));
            sec.sector_sounds.retain(|&(slot, _)| slot != 1);
            sec.point_sounds.retain(|&(slot, _)| slot != 1);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The scene change's second half: the region things
    /// among `added` (the new location scene's things, in world order) are entered by the rule of §4.5 after the
    /// regions the lists still hold, and the sector and point sounds of the location scene now in slot 1 are
    /// listed with the sectors they name.
    pub fn enter_location_scene(&mut self, codex: &Codex, added: &[usize]) {
        self.enter_region_things(codex, added.iter().copied());
        self.enter_scene_sounds(1);
    }

    /// Lists the sector and point sounds of the scene in `slot` with the sectors they name.
    fn enter_scene_sounds(&mut self, slot: usize) {
        let Some(scene) = &self.scenes[slot] else {
            return;
        };
        for (i, s) in scene.sounds.sector.iter().enumerate() {
            for &sec in &s.sectors {
                if let Some(x) = self.sectors.get_mut(sec as usize) {
                    x.sector_sounds.push((slot, i));
                }
            }
        }
        for (i, s) in scene.sounds.point.iter().enumerate() {
            for &sec in &s.sectors {
                if let Some(x) = self.sectors.get_mut(sec as usize) {
                    x.point_sounds.push((slot, i));
                }
            }
        }
    }
}

/// The first weapon (a template with a weapon animation type, modifier 40) of a character file's `equip` lines,
/// lower-cased: the weapon a thing made with that file wears from its template's application on (`animation`
/// §8.5 rev 20, §9.3 rev 23).
pub fn equipped_weapon(character: &Character, tables: &Tables) -> Option<String> {
    character.items.iter().find_map(|line| {
        if line.slot != Some(npc::Slot::Equip) || !line.template_known {
            return None;
        }
        let mods = collect_template(&line.template, &tables.templates).ok()?;
        modifiers::find(&mods, 40)?;
        Some(String::from_utf8_lossy(&line.template).to_ascii_lowercase())
    })
}
