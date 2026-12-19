//! Loading a save (`saveload` §4, §5; `save` §3.2–§3.10, §4, §6, §7; contract §7.5,
//! §8.5; `quests chronicle` §6.4, §7).
//!
//! A load runs in three parts:
//! 1. [`prepare_load`]: the slot folder's existence test and the read of `!main.nsg` (one read open). A missing slot
//!    or a main file that does not fit the layout refuses the load before anything changes (implementation-defined,
//!    save §7; the recommended course).
//! 2. [`apply_load`]: the running game is left ([`GameRestore::leave_for_load`]), the current save folder takes the
//!    slot's location files, and the state of the main file is restored (chronicle, flags, quests, chronicle scripts,
//!    teleporters, clock, id counters, shops, party). It returns the chronicle's locations with the saved current
//!    location.
//! 3. The caller enters the saved current location with [`Locations::load_saved`]: its `LocationEngine` reads the
//!    location file with [`read_location`] and restores the world with [`restore_world`]; the scene begins without
//!    the automatic save. Other locations are restored from their files when they are entered next.
//!
//! What is not saved is not restored: the camera restarts in follow mode on the current member, base
//! animations restart from frame 0 (only an overlay animation is in the files), the AI starts fresh, sounds stop and
//! the scene's music and ambient start anew, the message log is emptied. These belong to the engine's
//! `leave_for_load` and scene begin.

use vtm_formats::save::{
    CaptureRecord, ChronicleSection, InstanceScript, LOCATION_RESIDENT, MainFile, Part,
    QuestRecord, SaveError, ScanForEnd, ScriptDataLen, ShopGoods, ShopRecord, Teleporter,
    ThingRecord, TimerRecord, WorldFile,
};

use super::store::{
    CURRENT_DIR, SaveStore, current_location, join, location_file, slot_folder, slot_main,
};
use crate::rpg::quest::location::{ExitState, LocationState, Locations, SavedLocations};

/// Why a load was refused; the running game is unchanged.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    #[error("save slot {0} does not exist")]
    Missing(u32),
    #[error("the main file of slot {0} cannot be read")]
    Unreadable(u32),
    #[error("the main file of slot {slot} is damaged: {error}")]
    Damaged { slot: u32, error: SaveError },
}

/// The id counters of the main file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub next_thing_id: u32,
    pub next_script_id: u32,
    pub next_treasure_serial: u32,
    pub next_effect_id: u32,
}

/// The game side of a load: the engine's world, party, chronicle and quest state.
pub trait GameRestore {
    /// Whether a thing template of this name exists (a thing or shop entry of an unknown template is dropped).
    fn template_known(&self, name: &[u8]) -> bool;
    /// Whether an effect of this name exists in the effect table (an unknown effect instance is dropped).
    fn effect_known(&self, name: &[u8]) -> bool;

    /// Leave the running game for the load: sounds stopped, open panes closed, the running scene ended, the
    /// chronicle's resident worlds, the party and the chronicle scripts gone.
    fn leave_for_load(&mut self);
    /// The chronicle: file name, flag word, portal and revive places, location names and map names;
    /// the manifest is read again; chronicle bit 1024 is restored from [`ChronicleSection::bit_1024`] (revision 4,
    /// D). The locations themselves are returned by [`apply_load`].
    fn set_chronicle(&mut self, c: &ChronicleSection);
    /// The 1,024 chronicle flags 0 … 1023 (bit 1024 comes with [`GameRestore::set_chronicle`]).
    fn set_chronicle_flags(&mut self, bits: &[u32; 32]);
    /// The quest log: texts and icons looked up again from the keys, nothing announced.
    fn set_quests(&mut self, quests: &[QuestRecord]);
    /// The 16 teleporter records.
    fn set_teleporters(&mut self, t: &[Teleporter]);
    /// The clock: game time continues from word 11 ([`game_ms_after_load`]).
    fn set_clock(&mut self, words: &[u32; 18]);
    /// The id counters; ids handed out after the load continue from them.
    fn set_counters(&mut self, c: Counters);
    /// Make the next effect instance id at least `above`.
    fn raise_next_effect_id(&mut self, above: u32);
    /// The shops (entries of unknown templates already dropped).
    fn set_shops(&mut self, shops: Vec<ShopRecord>);
    /// Replace the party by the saved members (slot order, effects of unknown names already dropped); `current` is
    /// the member to make current when one of them has that id; `words` the four words of §3.10.
    fn set_party(
        &mut self,
        gold: i32,
        words: [u32; 4],
        members: Vec<ThingRecord>,
        current: Option<u32>,
    );

    /// The world's tables of a location file (sectors with their region lists, places, volumes, scene records);
    /// `world.things` is empty here, the things follow through [`GameRestore::restore_thing`].
    fn set_world(&mut self, loc: u32, world: &WorldFile);
    /// Build a thing from its template and give it the saved values: pose, sector, flags, model with
    /// its overlay animation, inventory equipped as saved, effects, disciplines … `false` when it cannot be built
    /// (the thing is dropped).
    fn restore_thing(&mut self, loc: u32, t: &ThingRecord) -> bool;
    /// Whether a thing with this id exists.
    fn thing_exists(&self, id: u32) -> bool;
    /// Attach thing `a.thing` to `holder` as saved (after every thing of the world exists).
    fn attach(&mut self, holder: u32, a: &vtm_formats::save::Attachment);
}

/// The script host side of a load (contract §7.5, §8.5).
pub trait ScriptRestore {
    /// Create an instance of `class` taking over `instance` (an id in use is taken over, contract §4.1; `None` = a
    /// fresh id) and run its constructor with the stored arguments (thing arguments are thing ids); `thing` is the
    /// bound thing. Returns the instance id, `None` when no instance could be made (missing class).
    fn construct(
        &mut self,
        class: &[u8],
        instance: Option<u32>,
        args: &[vtm_formats::save::ScriptArg],
        thing: Option<u32>,
    ) -> Option<u32>;
    /// Run `restore(param)` with a read stream over `data`; returns how many bytes the script read.
    fn restore(&mut self, instance: u32, param: u32, data: &[u8]) -> usize;
    /// Send `restored(param)`.
    fn restored(&mut self, instance: u32, param: i32);
    /// Whether the instance exists.
    fn instance_exists(&self, instance: u32) -> bool;
    /// Queue a saved timer again (the queue's order rule applies, contract §8.2).
    fn queue_timer(&mut self, t: &TimerRecord);
    /// Make a saved capture again.
    fn capture(&mut self, c: &CaptureRecord);
}

/// The game time at tick point `t` after a load carried out in frame `load_frame`: the saved game
/// time S, then `frame_ms` per tick point from `load_frame + 1` on (O: S + 33 × (t − 152) for a load in frame 151).
pub fn game_ms_after_load(saved_ms: u32, load_frame: u64, t: u64, frame_ms: u32) -> u32 {
    let ticks = t.saturating_sub(load_frame + 1);
    saved_ms.wrapping_add((ticks as u32).wrapping_mul(frame_ms))
}

/// Part 1: the slot folder's existence test and the main file (one read open). Script ends are found with
/// `scripts` ([`ScanForEnd`] when the caller has nothing better).
pub fn prepare_load(
    store: &mut dyn SaveStore,
    slot: u32,
    scripts: &mut dyn ScriptDataLen,
) -> Result<MainFile, LoadError> {
    if !store.dir_exists(&slot_folder(slot)) {
        return Err(LoadError::Missing(slot));
    }
    let bytes = store
        .read(&slot_main(slot))
        .ok_or(LoadError::Unreadable(slot))?;
    MainFile::parse_with(&bytes, scripts).map_err(|error| LoadError::Damaged { slot, error })
}

/// The chronicle's locations as a save holds them: flags with the resident bit cleared, scene names,
/// exits; none resident.
pub fn saved_locations(c: &ChronicleSection) -> (Locations, SavedLocations) {
    let mut states = Vec::with_capacity(c.locations.len());
    let mut saved = Vec::with_capacity(c.locations.len());
    for l in &c.locations {
        let flags = (l.flags & !LOCATION_RESIDENT) as i32;
        let exits: Vec<ExitState> = l
            .exits
            .iter()
            .map(|e| ExitState {
                to: (e.target >= 0).then_some((e.target as usize, e.entry)),
                closed: e.flags & 1 != 0,
            })
            .collect();
        let mut s: LocationState =
            Locations::location(l.name.text(), l.level.text(), l.scene.text(), flags);
        s.exits = exits.clone();
        states.push(s);
        saved.push((l.scene.text().to_vec(), flags, exits));
    }
    let current = usize::try_from(c.current)
        .ok()
        .filter(|&i| i < c.locations.len());
    (
        Locations::from_states(states),
        SavedLocations {
            locations: saved,
            current,
        },
    )
}

/// The largest effect instance id of a record as read (its own effects and its items', unknown ones included):
/// the next effect id is raised above every read id.
fn max_effect_id(r: &ThingRecord) -> u32 {
    let mut max = 0;
    if let Part::Actor(a) | Part::Player(a, _) = &r.part {
        max = a.effects.iter().map(|e| e.instance_id()).max().unwrap_or(0);
        let inv = &a.inventory;
        for item in inv.items.iter().chain(
            [&inv.held, &inv.unarmed, &inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref()),
        ) {
            max = max.max(max_effect_id(item));
        }
    }
    max
}

/// Drops the effect instances of unknown names in a record and its items; returns the highest effect instance id
/// kept.
fn drop_unknown_effects(r: &mut ThingRecord, game: &dyn GameRestore) -> u32 {
    let mut max = 0;
    if let Part::Actor(a) | Part::Player(a, _) = &mut r.part {
        a.effects.retain(|e| game.effect_known(e.name.text()));
        max = a.effects.iter().map(|e| e.instance_id()).max().unwrap_or(0);
        let inv = &mut a.inventory;
        for item in inv.items.iter_mut().chain(
            [&mut inv.held, &mut inv.unarmed, &mut inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref_mut()),
        ) {
            max = max.max(drop_unknown_effects(item, game));
        }
    }
    max
}

/// Part 2: leave the running game, take the slot's location files into the current save folder and restore the
/// state of the main file. Returns the chronicle's locations and the saved ones for [`Locations::load_saved`].
pub fn apply_load(
    store: &mut dyn SaveStore,
    slot: u32,
    main: MainFile,
    game: &mut dyn GameRestore,
    scripts: &mut dyn ScriptRestore,
) -> (Locations, SavedLocations) {
    game.leave_for_load();

    // The current save folder holds exactly the slot's location files.
    if !store.recreate_dir(CURRENT_DIR) {
        log::error!("load: the current save folder cannot be rebuilt");
    }
    let dir = slot_folder(slot);
    for i in 0..main.chronicle.locations.len() as u32 {
        let _ = store.copy(&join(&dir, &location_file(i)), &current_location(i));
    }

    game.set_counters(Counters {
        next_thing_id: main.next_thing_id,
        next_script_id: main.next_script_id,
        next_treasure_serial: main.next_treasure_serial,
        next_effect_id: main.next_effect_id,
    });
    game.set_chronicle(&main.chronicle);
    game.set_chronicle_flags(&main.flag_bits);
    game.set_quests(&main.quests);
    game.set_teleporters(&main.teleporters);
    game.set_clock(&main.clock);

    let shops = main
        .shops
        .into_iter()
        .map(|mut s| {
            s.entries.retain(|e| match &e.goods {
                ShopGoods::Template(t) => game.template_known(t.text()),
                ShopGoods::Class(_) => true,
            });
            s
        })
        .collect();
    game.set_shops(shops);

    // Contract §7.5: chronicle scripts first (constructed with the stored arguments, `restore(1)`, then `restored(1)`
    // to all), then the party members.
    let mut chron = Vec::new();
    for c in &main.chronicle_scripts {
        let s = InstanceScript {
            class: c.class,
            instance: 0,
            block: c.block.clone(),
        };
        if let Some(id) = construct_and_restore(scripts, &s, None, None) {
            chron.push(id);
        }
    }
    for id in chron {
        scripts.restored(id, 1);
    }

    if let Some(p) = main.party {
        // save §4.2: the next effect id is raised above every effect id read (also those of dropped effects).
        let max_effect = p.members.iter().map(max_effect_id).max().unwrap_or(0);
        let members: Vec<ThingRecord> = p
            .members
            .into_iter()
            .map(|mut m| {
                drop_unknown_effects(&mut m, game);
                m
            })
            .collect();
        let current = members
            .iter()
            .any(|m| m.id == p.current_member)
            .then_some(p.current_member);
        let scripted: Vec<(u32, InstanceScript)> = members.iter().flat_map(thing_scripts).collect();
        game.set_party(p.gold, p.words, members, current);
        if max_effect > 0 {
            game.raise_next_effect_id(max_effect + 1);
        }
        // Contract §7.5: the members' scripts get `restore(0)` while read, then `restored(1)` once each, in party
        // slot order, after all members are read.
        let mut party = Vec::new();
        for (thing, s) in &scripted {
            if let Some(id) = restore_script(scripts, s, Some(*thing)) {
                party.push(id);
            }
        }
        for id in party {
            scripts.restored(id, 1);
        }
    }

    saved_locations(&main.chronicle)
}

/// The scripts of a record (its own, its effects', its items'), with the thing each belongs to, in write order.
fn thing_scripts(r: &ThingRecord) -> Vec<(u32, InstanceScript)> {
    let mut out = Vec::new();
    if let Some(s) = &r.script {
        out.push((r.id, s.clone()));
    }
    if let Some(a) = r.actor() {
        for e in &a.effects {
            if let Some(s) = &e.script {
                out.push((r.id, s.clone()));
            }
        }
        let inv = &a.inventory;
        for item in inv.items.iter().chain(
            [&inv.held, &inv.unarmed, &inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref()),
        ) {
            out.extend(thing_scripts(item));
        }
    }
    out
}

fn construct_and_restore(
    scripts: &mut dyn ScriptRestore,
    s: &InstanceScript,
    id: Option<u32>,
    thing: Option<u32>,
) -> Option<u32> {
    let Some(inst) = scripts.construct(s.class.text(), id, &s.block.args, thing) else {
        log::warn!(
            "load: script class {} cannot be instantiated",
            s.class.to_str_lossy()
        );
        return None;
    };
    let read = scripts.restore(inst, s.block.flags, &s.block.data);
    if read != s.block.data.len() {
        log::warn!(
            "load: {} read {read} of its {} saved bytes",
            s.class.to_str_lossy(),
            s.block.data.len()
        );
    }
    Some(inst)
}

fn restore_script(
    scripts: &mut dyn ScriptRestore,
    s: &InstanceScript,
    thing: Option<u32>,
) -> Option<u32> {
    construct_and_restore(scripts, s, Some(s.instance), thing)
}

/// Reads `location_<loc>.nsw` of the current save folder the way the game does (O: two read opens when the file
/// exists, one failed open when it does not; saveload `save_files_events.tsv`). `None` when there is no file.
pub fn read_location(store: &mut dyn SaveStore, loc: u32) -> Option<Result<WorldFile, SaveError>> {
    let path = current_location(loc);
    store.read(&path)?;
    let bytes = store.read(&path)?;
    Some(WorldFile::parse_with(&bytes, &mut ScanForEnd))
}

/// Restores a location's world from its file: the tables, every thing (unknown
/// templates and effects dropped, the next effect id raised above every read one), the attachments once every thing
/// exists, the thing scripts in save order (constructor with the stored id and arguments, then `restore(0)`), then
/// `restored(load_param)` to them in the same order, the saved timers of existing instances and the captures whose
/// thing and instance exist.
pub fn restore_world(
    loc: u32,
    mut world: WorldFile,
    game: &mut dyn GameRestore,
    scripts: &mut dyn ScriptRestore,
    load_param: i32,
) {
    let things = std::mem::take(&mut world.things);
    let timers = std::mem::take(&mut world.timers);
    let captures = std::mem::take(&mut world.captures);
    game.set_world(loc, &world);

    let mut kept = Vec::with_capacity(things.len());
    // save §4.2: the next effect id is raised above every read id (dropped effects included).
    let max_effect = things.iter().map(max_effect_id).max().unwrap_or(0);
    for mut t in things {
        drop_unknown_effects(&mut t, game);
        if game.restore_thing(loc, &t) {
            kept.push(t);
        }
    }
    if max_effect > 0 {
        game.raise_next_effect_id(max_effect + 1);
    }
    for t in &kept {
        for a in &t.attached {
            if game.thing_exists(a.thing) {
                game.attach(t.id, a);
            }
        }
    }
    let mut instances = Vec::new();
    for t in &kept {
        for (thing, s) in thing_scripts(t) {
            if let Some(id) = restore_script(scripts, &s, Some(thing)) {
                instances.push(id);
            }
        }
    }
    for id in instances {
        scripts.restored(id, load_param);
    }
    for t in &timers {
        if scripts.instance_exists(t.instance) {
            scripts.queue_timer(t);
        }
    }
    for c in &captures {
        if game.thing_exists(c.thing) && scripts.instance_exists(c.instance) {
            scripts.capture(c);
        }
    }
}
