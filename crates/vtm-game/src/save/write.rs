//! Writing a save.
//!
//! The engine hands over what it holds as format records ([`WorldSnapshot`], [`MainSnapshot`]); this module applies
//! the rules of what is written (save §6.6 exclusions, effects that are not saved, captures of written things
//! only, the 16 teleporter records, the head words), runs the scripts' `save` callbacks to fill the script bytes
//! (contract §7.4: `save(0)` for thing, effect and item scripts, `save(1)` for chronicle scripts) and writes the files
//! in the order of fs §10.5.

use vtm_formats::save::{
    CLOCK_WORDS, CaptureRecord, ChronicleSection, InstanceScript, MainFile, Name32, Name120, Part,
    PartyRecord, Place, QuestRecord, SceneRecord, ScriptArg, ScriptBlock, SectorRecord, ShopRecord,
    TELEPORTERS, Teleporter, ThingRecord, TimerRecord, VERSION, Volume, WorldFile, thing_type,
};

use super::store::{SaveStore, current_location, join, location_file, slot_folder, slot_main};
use crate::rpg::quest::location::Locations;
use crate::world::codex::Codex;
use vtm_formats::chronicle::{Chronicle, EXIT_CLOSED};
use vtm_formats::save::{ExitRecord, LocationRecord};

/// The flag bits the save rules test (Codex constants, read from `Codex.nob`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveRules {
    /// `THING_FLAG_SAVENEVER`.
    pub thing_savenever: u32,
    /// `THING_AF_PARTY`.
    pub actor_party: u32,
    /// `ITEM_FLAG_BEINGWORN`.
    pub item_beingworn: u32,
}

impl SaveRules {
    pub fn from_codex(c: &Codex) -> SaveRules {
        SaveRules {
            thing_savenever: c.flag("SAVENEVER"),
            actor_party: c.actor_flag("PARTY"),
            item_beingworn: c.item_flag.value_of("ITEM_FLAG_BEINGWORN").unwrap_or(0) as u32,
        }
    }

    /// Whether a world thing is written: a non-zero id, no `THING_FLAG_SAVENEVER`, no projectile or
    /// explosion, no party member, no worn item.
    pub fn writes(&self, t: &WorldThing) -> bool {
        let r = &t.record;
        if r.id == 0 || t.projectile || t.explosion || r.thing_type == thing_type::PROJECTILE {
            return false;
        }
        if r.flags & self.thing_savenever != 0 {
            return false;
        }
        let in_party = match &r.part {
            Part::Player(a, _) => a.flags & self.actor_party != 0,
            _ => false,
        };
        let worn_item = r.item().map_or(0, |i| i.flags) & self.item_beingworn != 0;
        !in_party && !worn_item
    }
}

/// The script side of writing a save.
pub trait ScriptSaver {
    /// Runs `save(param)` on the instance with a write stream open (natives_seq §7.1) and returns the bytes the
    /// script wrote. An instance that does not exist writes nothing.
    fn save(&mut self, instance: u32, param: u32) -> Vec<u8>;
}

/// The effect table as the save needs it.
pub trait EffectTable {
    /// Whether instances of this effect are written: not flagged `0x100` "this effect is not saved".
    fn saved(&self, name: &[u8]) -> bool;
}

/// Every effect is saved (tests, tools).
pub struct AllEffectsSaved;

impl EffectTable for AllEffectsSaved {
    fn saved(&self, _name: &[u8]) -> bool {
        true
    }
}

/// A thing of the location's world as the engine holds it. The script bytes of its blocks are ignored: the `save`
/// callbacks fill them. The engine writes `THING_AF2_RESTRAINED` cleared while the actor is the victim of a feed
/// and an item's holder 0 while it is worn.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldThing {
    pub record: ThingRecord,
    pub projectile: bool,
    pub explosion: bool,
}

impl WorldThing {
    pub fn new(record: ThingRecord) -> WorldThing {
        WorldThing {
            record,
            projectile: false,
            explosion: false,
        }
    }
}

/// The current location's world as the engine holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldSnapshot {
    pub sectors: Vec<SectorRecord>,
    pub entrances: Vec<Place>,
    pub conversation_places: Vec<Place>,
    pub volumes: Vec<Volume>,
    pub level_scene: Option<SceneRecord>,
    pub location_scene: Option<SceneRecord>,
    /// The location's thing list in its order.
    pub things: Vec<WorldThing>,
    /// Every pending script timer of the game.
    pub timers: Vec<TimerRecord>,
    /// Every script capture (only those of written things are kept).
    pub captures: Vec<CaptureRecord>,
}

/// A chronicle script instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChronicleInstance {
    pub class: Name32,
    pub instance: u32,
    pub args: Vec<ScriptArg>,
}

/// The party as the engine holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct PartySnapshot {
    pub gold: i32,
    /// The four words of §3.10 (1, 1, 1, 1 for a party the engine made; the read values after a load).
    pub words: [u32; 4],
    pub current_member: u32,
    /// The members in party slot order.
    pub members: Vec<ThingRecord>,
}

/// The game state of the main file as the engine holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct MainSnapshot {
    /// The chronicle section; chronicle bit 1024 goes in its empty name field
    ///
    pub chronicle: ChronicleSection,
    /// The 1,024 chronicle flags 0 … 1023 (bit 1024 is not one of these words).
    pub flag_bits: [u32; 32],
    pub quests: Vec<QuestRecord>,
    pub chronicle_scripts: Vec<ChronicleInstance>,
    /// At most 16 (the rest of the 16 records is written as zeros).
    pub teleporters: Vec<Teleporter>,
    pub clock: [u32; CLOCK_WORDS],
    pub next_thing_id: u32,
    pub next_script_id: u32,
    pub next_treasure_serial: u32,
    pub next_effect_id: u32,
    pub shops: Vec<ShopRecord>,
    /// `None` in network play.
    pub party: Option<PartySnapshot>,
}

/// Fills the script bytes of a script by its `save` callback.
fn fill_script(s: &mut InstanceScript, scripts: &mut dyn ScriptSaver) {
    s.block.data = scripts.save(s.instance, s.block.flags);
}

/// Prepares a record for writing: drops the effects that are not saved and fills every script's bytes (the thing's
/// script, its effects' scripts, then its items, in the order they are written).
pub fn prepare_record(
    r: &mut ThingRecord,
    effects: &dyn EffectTable,
    scripts: &mut dyn ScriptSaver,
) {
    if let Some(s) = &mut r.script {
        fill_script(s, scripts);
    }
    if let Part::Actor(a) | Part::Player(a, _) = &mut r.part {
        a.effects.retain(|e| effects.saved(e.name.text()));
        for e in &mut a.effects {
            if let Some(s) = &mut e.script {
                fill_script(s, scripts);
            }
        }
        let inv = &mut a.inventory;
        for item in inv.items.iter_mut().chain(
            [&mut inv.held, &mut inv.unarmed, &mut inv.override_weapon]
                .into_iter()
                .filter_map(|s| s.record.as_deref_mut()),
        ) {
            prepare_record(item, effects, scripts);
        }
    }
}

/// The world file of the current location.
pub fn build_world_file(
    snap: WorldSnapshot,
    rules: &SaveRules,
    effects: &dyn EffectTable,
    scripts: &mut dyn ScriptSaver,
) -> WorldFile {
    let mut things = Vec::new();
    for t in snap.things {
        if rules.writes(&t) {
            let mut r = t.record;
            prepare_record(&mut r, effects, scripts);
            things.push(r);
        }
    }
    let written: std::collections::HashSet<u32> = things
        .iter()
        .flat_map(|t| std::iter::once(t.id).chain(t.nested().into_iter().map(|n| n.id)))
        .collect();
    let captures = snap
        .captures
        .into_iter()
        .filter(|c| written.contains(&c.thing))
        .collect();
    WorldFile {
        sectors: snap.sectors,
        entrances: snap.entrances,
        conversation_places: snap.conversation_places,
        volumes: snap.volumes,
        level_scene: snap.level_scene,
        location_scene: snap.location_scene,
        things,
        timers: snap.timers,
        captures,
    }
}

/// The main file with the given title. No location change is pending when a save is written, so the
/// requested location, entry and scene are −1, −1 and empty.
pub fn build_main_file(
    snap: MainSnapshot,
    title: Name120,
    effects: &dyn EffectTable,
    scripts: &mut dyn ScriptSaver,
) -> MainFile {
    let chronicle_scripts = snap
        .chronicle_scripts
        .into_iter()
        .map(|c| {
            let mut s = InstanceScript {
                class: c.class,
                instance: c.instance,
                block: ScriptBlock {
                    flags: 1,
                    args: c.args,
                    data: Vec::new(),
                },
            };
            fill_script(&mut s, scripts);
            vtm_formats::save::ChronicleScript {
                class: s.class,
                block: s.block,
            }
        })
        .collect();
    let mut teleporters = snap.teleporters;
    teleporters.resize(TELEPORTERS as usize, [0; 7]);
    let party = snap.party.map(|p| PartyRecord {
        gold: p.gold,
        unread: PartyRecord::UNREAD,
        words: p.words,
        current_member: p.current_member,
        members: p
            .members
            .into_iter()
            .map(|mut m| {
                prepare_record(&mut m, effects, scripts);
                m
            })
            .collect(),
    });
    MainFile {
        title,
        version: VERSION,
        requested_location: -1,
        requested_entry: -1,
        requested_scene: Name32::default(),
        chronicle: snap.chronicle,
        flag_bits: snap.flag_bits,
        quests: snap.quests,
        chronicle_scripts,
        teleporters,
        clock: snap.clock,
        next_thing_id: snap.next_thing_id,
        next_script_id: snap.next_script_id,
        next_treasure_serial: snap.next_treasure_serial,
        next_effect_id: snap.next_effect_id,
        shops: snap.shops,
        party,
    }
}

/// Writes a location's world to the current save folder as `location_<loc>.nsw` (when the location is left, at a
/// location start and as part of a save).
pub fn write_location(store: &mut dyn SaveStore, loc: u32, world: &WorldFile) -> bool {
    store.write(&current_location(loc), &world.to_bytes())
}

/// Why a save was abandoned.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SaveFailure {
    #[error("the slot folder {0} cannot be removed or created")]
    SlotFolder(String),
    #[error("{0} cannot be written")]
    Write(String),
}

/// The repair of world files a slot write makes.
pub trait WorldRepair {
    /// The repaired bytes of the current save folder's world file of location `location`, `None` when the file is
    /// kept as it is.
    fn repair(&mut self, location: u32, bytes: &[u8]) -> Option<Vec<u8>>;
}

/// Writes slot `slot`: the slot folder is removed and created again (a failure
/// abandons the save), `!main.nsg` is written, then the current location's world into the current save folder, and
/// every `location_<i>.nsw` of the current save folder is copied into the slot (overwrite allowed, failures
/// ignored). Slot 0 is the autosave.
pub fn write_slot(
    store: &mut dyn SaveStore,
    slot: u32,
    main: &MainFile,
    current: u32,
    world: &WorldFile,
) -> Result<(), SaveFailure> {
    write_slot_repaired(store, slot, main, current, world, None)
}

/// [`write_slot`] with the repair of `save repair` §2: every world file of the current save folder but
/// the current location's (just written) is looked at without a file open; one that `repair` changes is written
/// with the repaired bytes into the current save folder and into the slot (two write opens), every other one is
/// copied as [`write_slot`] does.
pub fn write_slot_repaired(
    store: &mut dyn SaveStore,
    slot: u32,
    main: &MainFile,
    current: u32,
    world: &WorldFile,
    mut repair: Option<&mut dyn WorldRepair>,
) -> Result<(), SaveFailure> {
    let dir = slot_folder(slot);
    if !store.recreate_dir(&dir) {
        return Err(SaveFailure::SlotFolder(dir));
    }
    let main_path = slot_main(slot);
    if !store.write(&main_path, &main.to_bytes()) {
        return Err(SaveFailure::Write(main_path));
    }
    if !write_location(store, current, world) {
        return Err(SaveFailure::Write(current_location(current)));
    }
    for i in 0..main.chronicle.locations.len() as u32 {
        let (from, to) = (current_location(i), join(&dir, &location_file(i)));
        let fixed = match repair.as_deref_mut() {
            Some(r) if i != current => store.peek(&from).and_then(|b| r.repair(i, &b)),
            _ => None,
        };
        match fixed {
            Some(b) => {
                let _ = store.write(&from, &b);
                let _ = store.write(&to, &b);
            }
            None => {
                let _ = store.copy(&from, &to);
            }
        }
    }
    Ok(())
}

/// The chronicle section of a chronicle as read from its file `file`: the developer start's
/// one-location chronicle is named `AutoChronicle` by the caller. Location flags, scene names and exits are the
/// file's; [`chronicle_section`] brings them up to date.
pub fn section_from_chronicle(file: &[u8], ch: &Chronicle) -> ChronicleSection {
    let portal = ch.portal_place();
    let revive = ch.revive_place();
    ChronicleSection {
        file: Name32::new(file),
        active: 1,
        flags: ch.flag_word(),
        current: -1,
        portal: (portal.location as i32, portal.entry),
        revive: (revive.location as i32, revive.entry),
        bit_1024_field: Name32::default(),
        locations: ch
            .locations
            .iter()
            .enumerate()
            .map(|(i, l)| LocationRecord {
                flags: l.flags,
                name: vtm_formats::save::Name128::new(&l.name),
                level: Name32::new(&l.level),
                scene: Name32::new(&l.scene),
                map_pane: Name32::new(&l.map_pane),
                map_marker: Name32::new(&l.map_marker),
                word: 0,
                exits: ch
                    .exits
                    .get(i)
                    .map(|v| {
                        v.iter()
                            .map(|e| ExitRecord {
                                flags: e.closed as u32 * EXIT_CLOSED,
                                target: e.to.map_or(-1, |(d, _)| d as i32),
                                entry: e.to.map_or(0, |(_, n)| n as i32),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect(),
        manifest: Name32::new(ch.metafile.as_deref().unwrap_or_default()),
    }
}

/// The chronicle section of a save: `base` (file name, flag word, portal and revive places, location and map names,
/// manifest) with the running chronicle's location flags (written as they are, the resident bit included, save
/// §3.2), scene names, exit states and current location.
pub fn chronicle_section(base: &ChronicleSection, locs: &Locations) -> ChronicleSection {
    let mut c = base.clone();
    c.current = locs.current().map_or(-1, |i| i as i32);
    for (i, l) in c.locations.iter_mut().enumerate() {
        let Some(s) = locs.get(i) else { continue };
        l.flags = s.flags as u32;
        l.scene = Name32::new(&s.scene);
        l.exits = s
            .exits
            .iter()
            .enumerate()
            .map(|(k, e)| {
                let old = l.exits.get(k).copied().unwrap_or_default();
                ExitRecord {
                    flags: (old.flags & !EXIT_CLOSED) | (e.closed as u32 * EXIT_CLOSED),
                    target: e.to.map_or(-1, |(d, _)| d as i32),
                    entry: e.to.map_or(old.entry, |(_, n)| n),
                }
            })
            .collect();
    }
    c
}
