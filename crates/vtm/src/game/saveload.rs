//! A save-game load in the live engine.
//!
//! The engine has already left the running location (scene end, `endscene` in the load tick, no location save). The
//! load reads the slot's main file, gives the current save folder the slot's location files and reads the saved
//! current location's world file from there; then the location is built from its level and scene files as at a
//! developer start, and the saved state is put on it:
//! * scene things are matched to their saved records by scene and record index: a scene thing without a record is
//!   gone (it was removed before the save), a matched one takes the saved id, pose, sector, flag word and health;
//! * every restored thing whose model record holds an overlay animation (a killed actor's held death clip) plays it
//!   on its action layer at the clip's last frame, before its base clip is chosen;
//! * the default player takes the first party member's record; further members and the things created at run time
//!   are created again from their templates with their saved ids (and, for a save of this run, their dump keys);
//! * gold and the clock (game time continues from the saved one, `saveload` §5.2) come from the main file;
//! * the scripts of the saved things are constructed with their stored ids and arguments and get `restore(0)` over
//!   their saved bytes, then `restored(1)`; the saved timers and captures come back; the scene begins without the
//!   autosave.
//!
//! Not restored, as §3 says: the camera (follow mode anew), base animations (restart at frame 0), the AI (fresh
//! brains), sounds (stopped; the scene's loops start anew), open panes, things with `THING_FLAG_SAVENEVER`.

use std::collections::HashMap;

use vtm_formats::save::{MainFile, ThingRecord, WorldFile};
use vtm_game::world::{Key, Origin};
use vtm_script::events::{SavedInstance, SavedScripts, SavedTimer};
use vtm_trace::dump::Src;

use super::{View, WorldGame, build_running, level_start_motions_in, move_thing};
use crate::hooks::Ctx;
use crate::live::State;
use crate::live::save::{clock_state, stored_args};

/// VERIFICATION Q145 (m8-render5), named default: the creation time of the things a save-game load makes (the start
/// of their emitters' clocks, `particles` rev 13 §2.1: E of a `magic`, `shock` or `ring` emitter, a `beam`
/// emitter's `delay`). Rev 13 gives the things of a location's scene files the game time of the location's start tick
/// point; a load replaces the game time by the saved one only after the world is built (`startup loop` §5.4 item
/// 6). The default takes the restored game time, the clock the loaded location's frames run on (false: the game time
/// of the tick point before the restore).
pub const RESTORED_THINGS_MADE_AT_SAVED_TIME: bool = true;

/// `save` rev 11 §4.1, `saveload` rev 9 §4.2 "Scripts": a load makes a thing's
/// script only from its record's script part; a record without one gives a thing without script, also when its
/// template names a script class, and a later save writes it without script again. Making the template's script at
/// the load ([`WorldGame::make_missing_scripts`], the earlier default) would extend the original, so it is off.
pub const MISSING_TEMPLATE_SCRIPT_MADE_AT_LOAD: bool = false;

/// The key of the location scene's records in [`SceneRecords`].
const LOCATION_SCENE: i32 = 0;

/// Saved records of the scene things by (scene reference, record index).
type SceneRecords = HashMap<(i32, i32), ThingRecord>;

/// Puts a saved record's state on thing `ti`: pose, sector, flags, health and item state.
fn apply_record(
    run: &mut super::Running,
    install: &vtm_game::world::Install,
    ti: usize,
    r: &ThingRecord,
) {
    {
        let t = &mut run.world.things[ti];
        t.position = r.pose.pos;
        t.rotation = r.pose.axes;
        // `ai` §3.8 rev 11: the second pose is the pose of the bring-alive; a restored thing is not brought alive
        // again (its home after the load comes from it).
        t.birth_pose = Some((r.home_pose.axes, r.home_pose.pos));
        t.euler = None;
        t.sector = usize::try_from(r.sector).ok();
        t.flags = r.flags;
        // Save rev 11 §4.1: the draw flag word is the render-flag word; reading replaces the template's.
        set_render_word(t, r.draw_flags);
        if let Some(a) = r.actor() {
            t.health = a.health;
            t.max_health = a.max_health;
            t.actor_flags = a.flags;
            t.actor_kind = a.actor_type;
            t.team = i32::from(a.team);
            // The saved effects started by level (save §4.2 rev 5: word 6 is the level, −1 for a start by value;
            // word 4 is the source thing).
            t.effects = a
                .effects
                .iter()
                .filter_map(|e| {
                    let level = e.level();
                    (level >= 0).then(|| {
                        (
                            String::from_utf8_lossy(e.name.text()).to_ascii_lowercase(),
                            level,
                        )
                    })
                })
                .collect();
        }
        if let Some(i) = r.item() {
            t.item_flags = i.flags;
            t.count = i.amount;
        }
    }
    // save rev 10 §4.1: a named model re-binds the thing to the model the record names (a `SetModel` before the
    // save); §4.3 with `saveload` §3: a player's saved head model is restored (a `SetPlayerHeadModel`).
    if let vtm_formats::save::Model::Named { name, .. } = &r.model {
        super::rebind_model(install, run, ti, name.text());
    }
    if let vtm_formats::save::Part::Player(_, p) = &r.part
        && let Some(head) = p.head.as_ref().map(|h| h.text().to_vec())
        && !head.is_empty()
        && super::head_model_name(&run.world.things[ti])
            .is_some_and(|cur| !cur.eq_ignore_ascii_case(&head))
        && let Some(model) = run.assets.model(install, &head)
    {
        super::replace_head_model(install, run, ti, &head, model);
    }
    // `movement` §9.2: the rebuilt walker stands on the floor at its saved place (O `m6/saveload_corpse_probe25s`:
    // the szlachta `cnvt_3_1#6`, saved at (306, 136), walks home after the load by the path from that floor's region).
    // `saveload` rev 11 §4.2 "Standing polygons": every restored thing placed in a sector finds its standing
    // polygon anew from its restored position by the downward ray of `movement` §9.2 (the polygon is not part of
    // the record); a thing in no sector has none.
    let mut m = move_thing(install, &run.world, ti, &mut run.assets);
    m.standing = m
        .sector
        .and_then(|_| run.sim.nav.ray_floor(m.pos, m.sector, m.ray_shape()));
    run.sim.replace(ti, m);
    run.yaws[ti] = run.sim.things[ti].yaw;
    run.angles[ti] = run.sim.things[ti].angles;
}

/// `save` rev 10 §4.1 "fields read over the template": the description key of each saved record (the items
/// its actor carries included) replaces the one the thing's template and scene record gave, so a `SetDescriptionID`
/// made before the save comes back
/// with the thing before any script runs. Before the load kept the template's key until a script
/// set it again. A key equal to the one the thing was built with is left to the build (nothing is stored); an empty
/// key is not applied. Call with the restored
/// location in `st.running`, after `Systems::forget_things`.
pub(super) fn restore_descriptions<'a>(
    st: &mut State,
    records: impl IntoIterator<Item = &'a ThingRecord>,
) {
    use vtm_game::world::modifiers::id;
    let Some(run) = st.running.as_ref() else {
        return;
    };
    let mut set = Vec::new();
    for top in records {
        for r in std::iter::once(top).chain(top.nested()) {
            let key = r.description.text();
            if key.is_empty() {
                continue;
            }
            let Some(ti) = run.index_of(r.id as i32) else {
                continue;
            };
            let built = run.world.things[ti]
                .modifier(id::DESCRIPTION)
                .map(|m| m.name().to_vec());
            if built.as_deref() != Some(key) {
                set.push((r.id as i32, String::from_utf8_lossy(key).into_owned()));
            }
        }
    }
    for (g, key) in set {
        st.sys.thing.ext.entry(g).or_default().description = Some(key);
    }
}

/// The scene and record index of a saved record of a scene thing (`save` §4.1: −2 the level scene, any
/// other value the location scene), `None` for a record of a thing made at run time.
fn record_scene_key(r: &ThingRecord) -> Option<(i32, i32)> {
    if r.scene_ref == vtm_formats::save::SCENE_NONE || r.scene_index < 0 {
        return None;
    }
    let scene = if r.scene_ref == vtm_formats::save::SCENE_LEVEL {
        vtm_formats::save::SCENE_LEVEL
    } else {
        LOCATION_SCENE
    };
    Some((scene, r.scene_index))
}

/// The scene and record index of a thing of a scene file, `None` for any other thing.
fn thing_scene_key(t: &vtm_game::world::Thing) -> Option<(i32, i32)> {
    match (&t.origin, t.scene_key()) {
        (Origin::LevelScene, Key::Scene { index, .. }) => {
            Some((vtm_formats::save::SCENE_LEVEL, *index as i32))
        }
        (Origin::LocationScene, Key::Scene { index, .. }) => Some((LOCATION_SCENE, *index as i32)),
        _ => None,
    }
}

/// The order in which the things of a location built from its level and scene files enter its world when the world
/// is then restored from `file`: the things restored
/// from records enter in the file's order (the location's thing list at the save, newest first), so the frame's
/// update order and the world draw's visits are the reverse of those before the save; the party enters after them
/// (as at a location start). Scene things without a record (gone) and the other things of the build (blade trails)
/// take the places before them here, in build order; the entry order itself is [`super::Running::entry_rank`] (one
/// mechanism, m8-audit8-3 note 7): the restored things rank by their ids, newest first, before every unranked thing,
/// so those trails and gone things enter after the restored things (and before members added later), and the sim's
/// sector lists are put in that entry order once after the load ([`super::Running::order_lists_by_entry`]).
/// `order[k]` is the build index of the thing that takes place k.
pub(super) fn restore_order(things: &[vtm_game::world::Thing], file: &WorldFile) -> Vec<usize> {
    let mut at: HashMap<(i32, i32), usize> = HashMap::new();
    for (k, r) in file.things.iter().enumerate() {
        if let Some(key) = record_scene_key(r) {
            at.entry(key).or_insert(k);
        }
    }
    let mut order: Vec<(u8, usize, usize)> = things
        .iter()
        .enumerate()
        .map(
            |(i, t)| match thing_scene_key(t).and_then(|key| at.get(&key)) {
                Some(&k) => (1, k, i),
                None if t.origin == Origin::DefaultPlayer => (2, i, i),
                None => (0, i, i),
            },
        )
        .collect();
    order.sort_unstable();
    order.into_iter().map(|(_, _, i)| i).collect()
}

/// Replaces a thing's render-flag word with `word`.
fn set_render_word(t: &mut vtm_game::world::Thing, word: u32) {
    let id = crate::live::save::DRAW_FLAGS_FROM_MODIFIER;
    match t.modifiers.iter_mut().find(|m| m.id == id) {
        Some(m) => m.payload[..4].copy_from_slice(&word.to_le_bytes()),
        None if word != 0 => {
            let mut payload = [0u8; 32];
            payload[..4].copy_from_slice(&word.to_le_bytes());
            t.modifiers
                .insert(0, vtm_game::world::modifiers::Mod { id, payload });
        }
        None => {}
    }
}

/// The overlay animation of a saved record: its clip plays
/// on thing `ti`'s action layer at speed 30 starting on its last frame, held there when it was saved at its end (the
/// flag word's bits: Q160 default, `vtm_game::anim::save`). A killed actor so keeps its death clip's last frame over
/// the base clip the load chooses afterwards. Read with the record, before the bring-alive steps that run
/// again after a load.
fn restore_overlay(
    run: &mut super::Running,
    ti: usize,
    r: &ThingRecord,
    clips: Option<&mut vtm_game::anim::clip::ClipLibrary<super::InstallClips>>,
    rand: &mut super::SharedRand,
) {
    let (Some(clips), Some(a)) = (clips, run.anims[ti].as_mut()) else {
        return;
    };
    let saved = match &r.model {
        vtm_formats::save::Model::Named {
            overlay: Some((name, word)),
            ..
        } => vtm_game::anim::save::SavedAction::from_word(name.text(), *word),
        // `save repair` §3: a dead actor whose record holds no overlay animation (a file the engine
        // wrote before save rev 10) gets the death clip its motion set gives, held at its end.
        _ if vtm_game::save::repair::dead_without_clip(r) => {
            match a
                .set
                .as_deref()
                .and_then(vtm_game::anim::save::death_action)
            {
                Some(s) => s,
                None => return,
            }
        }
        _ => return,
    };
    if let Err(e) = vtm_game::anim::save::restore_action(&mut a.player, clips, &saved, rand) {
        log::warn!(
            "load: thing {}: overlay {}: {e}",
            r.id,
            String::from_utf8_lossy(&saved.clip)
        );
    }
}

/// The records of a world file in the order of the load's standard-motion pass of `saveload` rev 13 §4.2:
/// by id, oldest first (the update order after the load), a scene-file thing at its own place among the things
/// made at run time (O `m6/wake_load_probe13` frame 567, the frames of `level_loaded.2`: the scene's `#6`, `#7`, then
/// the spawned `szlachtaconvent` `#1` … `#24`). Taken from the ids, so the order the file holds them in does not
/// matter. The action-layer clips are restored in the reverse of this order ([`apply_saved_world`]).
fn records_in_file_order(world: &WorldFile) -> Vec<&ThingRecord> {
    let mut v: Vec<&ThingRecord> = world.things.iter().collect();
    v.sort_by_key(|r| r.id);
    v
}

/// Every thing index of the restored location: those with a record of `world` in the file's record order
/// ([`records_in_file_order`]), then the rest in build order.
fn file_order_of_things(run: &super::Running, world: &WorldFile) -> Vec<usize> {
    let n = run.world.things.len();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    // `saveload` rev 14 §4.2: the party's members are read from the main file before the location is
    // built and all their draws come first, member by member in the saved party order, before every draw of the
    // world file's pass.
    for &ti in &run.world.party {
        if ti < n && !seen[ti] {
            seen[ti] = true;
            order.push(ti);
        }
    }
    for r in records_in_file_order(world) {
        if let Some(ti) = run.index_of(r.id as i32)
            && !seen[ti]
        {
            seen[ti] = true;
            order.push(ti);
        }
    }
    order.extend((0..n).filter(|&ti| !seen[ti]));
    order
}

/// VERIFICATION Q362 (m8-follow25a): the things a save-game load restores from a world file enter the world newest
/// first, the original's record order (false: they keep the scene's entry order).
pub(crate) const LOADED_THINGS_ENTER_IN_FILE_ORDER: bool = true;
/// Ranks below every thing index, for the things entered from a world file (minus their ids).
const LOADED_ENTRY_BASE: i64 = 1 << 40;

/// The ids of a restored location and the next thing id after the load: the counter
/// comes from the main file (O `saveload`: the `chrisAwakenSheet` spawned again at t 151 receives id 74, the
/// autosave's next id, as the one spawned at t 6 did). Every restored thing keeps its record's id (the world file's
/// things, the party's members and the items they carry), all below the saved next id; a scene-file thing without a
/// record does not exist after the load, so the ids the scene build gave it are no ids of the location (the clean
/// build reads the scene file and drops those things, which ends the same). A living thing without a record (none in a
/// location restored with its own scene) takes a new id from the restored counter, as the things made after the world
/// file do. Returns the next free id: the saved next id, or above a record's id at or
/// above it (a file that breaks the rule: the counter is not handed out twice).
fn ids_after_load(run: &mut super::Running, main: &MainFile, world: &WorldFile) -> i32 {
    fn ids_of(r: &ThingRecord, out: &mut std::collections::HashSet<i32>) {
        out.insert(r.id as i32);
        if let Some(a) = r.actor() {
            for i in a
                .inventory
                .items
                .iter()
                .chain(a.inventory.held.record.as_deref())
            {
                ids_of(i, out);
            }
        }
    }
    let mut recorded = std::collections::HashSet::new();
    let members = main.party.as_ref().map_or(&[][..], |p| &p.members[..]);
    for r in world.things.iter().chain(members) {
        ids_of(r, &mut recorded);
    }
    let mut next = main.next_thing_id as i32;
    for ti in 0..run.world.things.len() {
        if !run.gone[ti] && !recorded.contains(&run.guids[ti]) {
            log::info!(
                "load: thing {} ({}) has no record: new id {next}",
                run.guids[ti],
                run.world.things[ti].tmpl
            );
            run.guids[ti] = next;
            next += 1;
        }
    }
    let highest = (0..run.world.things.len())
        .filter(|&ti| !run.gone[ti])
        .map(|ti| run.guids[ti])
        .max()
        .unwrap_or(0);
    next.max(highest + 1)
}

/// The guid map of a restored location: a living thing wins over a thing that is gone and holds the same id (a
/// scene-file thing without a record keeps the id the scene build gave it, which may be a record's id).
fn guid_map(run: &super::Running) -> HashMap<i32, usize> {
    let mut m: HashMap<i32, usize> = HashMap::new();
    for pass_living in [false, true] {
        for (ti, &g) in run.guids.iter().enumerate() {
            if run.gone[ti] != pass_living {
                m.insert(g, ti);
            }
        }
    }
    m
}

/// A scene thing (or the default player) takes its saved record: its id, its entry rank, the record's state.
fn restore_scene_thing(
    run: &mut super::Running,
    install: &vtm_game::world::Install,
    file_rank: &HashMap<u32, i64>,
    restored: &mut std::collections::HashSet<usize>,
    ti: usize,
    r: &ThingRecord,
) {
    run.guids[ti] = r.id as i32;
    run.gone[ti] = false;
    restored.insert(ti);
    if LOADED_THINGS_ENTER_IN_FILE_ORDER && let Some(&k) = file_rank.get(&r.id) {
        run.entry_rank.insert(ti, k);
    }
    apply_record(run, install, ti, r);
    // `save` rev 12 §4.1 "Scene-file pair": the colour values of a non-zero pair are read, but the
    // model restored by name is not marked as having baked colours (flag word 0, the pair not kept with it), so the
    // thing is drawn without baked colours from
    // the first load on, and it is written with the pair 0, 0.
    run.world.things[ti].colours.clear();
    run.world.things[ti].restored_from_save = true;
}

/// A thing created at run time or a further party member made again from its template with its saved id (and, for a
/// save of this run, its dump key) at its saved place, its record applied (`apply_saved_world`); the next free guid
/// after it and its thing index, `None` when its template cannot be built.
#[allow(clippy::too_many_arguments)]
fn made_from_record(
    handle: &crate::live::Handle,
    run: &mut super::Running,
    install: &vtm_game::world::Install,
    clips: Option<&mut vtm_game::anim::clip::ClipLibrary<super::InstallClips>>,
    spawned: &mut HashMap<String, u32>,
    rand: &mut super::SharedRand,
    r: &ThingRecord,
    member: bool,
    tick: u64,
    file_rank: &HashMap<u32, i64>,
) -> Option<(i32, usize)> {
    let template = String::from_utf8_lossy(r.template.text()).into_owned();
    // A weapon made current while the world is restored makes no blade trail (`load` rev 10 §6.1,
    // `crate::live::items::makes_trail`): the default weapon's trail of the template is dropped.
    let Some((mut thing, _trails)) = install.template_thing(
        template.as_bytes(),
        Key::Spawn {
            template: template.to_ascii_lowercase(),
            ordinal: 0,
        },
        Origin::Spawned,
        &run.world.sectors,
    ) else {
        log::warn!(
            "load: thing {} of template {template} cannot be built",
            r.id
        );
        return None;
    };
    match handle.saved_key(r.id) {
        Some((key, born)) => {
            thing.key = key;
            thing.born = born;
        }
        None if Some(thing.thing_type) == install.codex.type_value("PLAYER") => {
            thing.key = Key::Player(thing.tmpl.clone());
        }
        None => {
            let n = spawned.entry(thing.tmpl.clone()).or_insert(0);
            *n += 1;
            thing.key = Key::Spawn {
                template: thing.tmpl.clone(),
                ordinal: *n,
            };
            thing.born = Some(tick);
        }
    }
    thing.position = r.pose.pos;
    thing.rotation = r.pose.axes;
    thing.euler = None;
    thing.sector = usize::try_from(r.sector).ok();
    // `saveload` rev 13 §4.2: a thing of the world file made again at its record is a restored thing:
    // the caller gives no clips, so it is not brought alive at its record (no `create` motion, no standard motion
    // there); its action-layer clip is restored in the file's order and its standard motion is chosen in the pass
    // after the file ([`apply_saved_world`]). A further party member is made with the clips.
    let ti = run.add_thing(install, thing, r.id as i32, clips, rand);
    if LOADED_THINGS_ENTER_IN_FILE_ORDER
        && !member
        && let Some(&k) = file_rank.get(&r.id)
    {
        run.entry_rank.insert(ti, k);
    }
    apply_record(run, install, ti, r);
    if member {
        run.world.party.push(ti);
    }
    Some((r.id as i32 + 1, ti))
}

/// Puts a saved world on a location just built from its level and scene files (a save-game load,
/// `saveload` §4.2; a location entered again, `quests chronicle` §5.2): scene things are matched to their
/// saved records by scene and record index (a scene thing without a record is gone), the default player takes the
/// first member's record when `members` names any, further members and the things created at run time are made
/// again from their templates with their saved ids (and, for a save of this run, their dump keys), and the items
/// the saved actors carry get their things, out of the world. Returns the next free guid.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_saved_world(
    handle: &crate::live::Handle,
    run: &mut super::Running,
    install: &vtm_game::world::Install,
    mut clips: Option<&mut vtm_game::anim::clip::ClipLibrary<super::InstallClips>>,
    spawned: &mut HashMap<String, u32>,
    rand: &mut super::SharedRand,
    world: &WorldFile,
    members: &[&ThingRecord],
    tick: u64,
    mut next: i32,
    location: u32,
) -> i32 {
    // `load` rev 20 §10 "Scenes restored from a world file": the sector-sound and point-sound
    // records are read only from a scene file; a scene rebuilt from a world file keeps its music, ambient and other
    // settings but has no sector and no point sounds (a scene replaced afterwards is loaded anew from its file).
    for sc in run.world.scenes.iter_mut().flatten() {
        sc.sounds.sector.clear();
        sc.sounds.point.clear();
    }
    // `save` rev 13 §6.2, `natives seq` rev 7 §10.2: reading replaces each sector's flag word by the
    // file's (its record found under the sector id), so the words scripts changed come back with the world.
    run.world.sector_words.clear();
    for (i, s) in run.world.level.sectors.iter().enumerate() {
        if let Some(w) = vtm_game::save::repair::file_sector_flags(world, location, i)
            && w != vtm_game::save::head::level_sector_flags(s)
        {
            run.world.sector_words.insert(i, w);
        }
    }
    let mut by_scene: SceneRecords = HashMap::new();
    // VERIFICATION Q362 (default): the things of the world file enter the world newest first (the original's record
    // order, `save` §6.6: ids descending; taken from the ids, so a file of another order enters the same
    // way), so they are updated oldest first, after everything that enters later (`ai` §4.3; O `m6/saveload_sp3`
    // t = 152: christof, `#5`, `#6`, `#7`, `#9` after the load).
    let file_rank: HashMap<u32, i64> = world
        .things
        .iter()
        .map(|r| (r.id, -LOADED_ENTRY_BASE - i64::from(r.id)))
        .collect();
    for r in &world.things {
        // save §4.1: −2 the level scene, any other value the location scene (its record's scene id: 0 in the
        // original's files and the engine's since rev 10, 1 in the engine's earlier files).
        if let Some(key) = record_scene_key(r) {
            by_scene.insert(key, r.clone());
        }
    }
    // The scene things of the build by scene key, and the default player.
    let mut scene_things: HashMap<(i32, i32), usize> = HashMap::new();
    let mut default_player = None;
    for (ti, t) in run.world.things.iter().enumerate() {
        match (thing_scene_key(t), &t.origin) {
            (Some(key), _) => {
                scene_things.entry(key).or_insert(ti);
            }
            (None, Origin::DefaultPlayer) => default_player = default_player.or(Some(ti)),
            _ => {}
        }
    }
    // `saveload` rev 13 §4.2: the speed draws of the load are of two kinds. The clip a record restores
    // on the action layer is started while its record is read, in the file's order (newest first, a scene-file thing
    // at its own place); the standard motions are chosen in one pass after the whole file, oldest first (the caller's
    // bring-alive pass and `load_standard_motions`, in [`records_in_file_order`]). So no standard motion is chosen at a
    // record here. The default player takes the first member's record and the further members are made after the
    // world's records.
    enum Step<'a> {
        Scene(usize, &'a ThingRecord),
        Made(&'a ThingRecord, bool),
    }
    let mut steps: Vec<Step<'_>> = Vec::new();
    for r in records_in_file_order(world) {
        match record_scene_key(r) {
            // A scene key given twice: the last record of it is the thing's (as the map above keeps it).
            Some(key) => {
                if let (Some(&ti), Some(last)) = (scene_things.get(&key), by_scene.get(&key))
                    && last.id == r.id
                {
                    steps.push(Step::Scene(ti, last));
                }
            }
            None => steps.push(Step::Made(r, false)),
        }
    }
    let mut party: Vec<Step<'_>> = Vec::new();
    if let (Some(ti), Some(m)) = (default_player, members.first()) {
        party.push(Step::Scene(ti, m));
        // `natives actor` rev 20 §4.2: the starting character restored from its record keeps the defaults.
        run.world.character_limits = false;
    }
    party.extend(members.iter().skip(1).map(|m| Step::Made(m, true)));
    let mut restored = std::collections::HashSet::new();
    // The things built from a record.
    let mut from_records: Vec<usize> = Vec::new();
    // The world's records: no standard motion and no action-layer clip at the record; the action-layer clips after
    // the records, in the file's order.
    let mut action_layer: Vec<(usize, &ThingRecord)> = Vec::new();
    for step in steps {
        match step {
            Step::Scene(ti, r) => {
                restore_scene_thing(run, install, &file_rank, &mut restored, ti, r);
                action_layer.push((ti, r));
                from_records.push(ti);
            }
            // Things created at run time (at their place in the file, `saveload` rev 10 §4.2), from their
            // templates, not brought alive again.
            Step::Made(r, member) => {
                if let Some((n, ti)) = made_from_record(
                    handle, run, install, None, spawned, rand, r, member, tick, &file_rank,
                ) {
                    next = next.max(n);
                    action_layer.push((ti, r));
                    from_records.push(ti);
                }
            }
        }
    }
    // §4.2 rev 13: the action-layer clips of the records (each with the speed draw of a `variable` clip) in the
    // file's record order, newest first, before any standard motion of the load.
    action_layer.sort_by_key(|&(_, r)| std::cmp::Reverse(r.id));
    for (ti, r) in action_layer {
        restore_overlay(run, ti, r, clips.as_deref_mut(), rand);
    }
    // The party after the world's records (Q583: whether and where the load's passes reach the members is not
    // settled): the default player takes the first member's record, its action-layer clip and its standard motion
    // there; the further members are made from their templates (brought alive there) with their action-layer clips.
    for step in party {
        match step {
            Step::Scene(ti, r) => {
                restore_scene_thing(run, install, &file_rank, &mut restored, ti, r);
                from_records.push(ti);
                restore_overlay(run, ti, r, clips.as_deref_mut(), rand);
                if let Some(c) = clips.as_deref_mut() {
                    super::request_standard(install, run, ti, c, rand);
                }
            }
            Step::Made(r, member) => {
                if let Some((n, ti)) = made_from_record(
                    handle,
                    run,
                    install,
                    clips.as_deref_mut(),
                    spawned,
                    rand,
                    r,
                    member,
                    tick,
                    &file_rank,
                ) {
                    next = next.max(n);
                    from_records.push(ti);
                    restore_overlay(run, ti, r, clips.as_deref_mut(), rand);
                }
            }
        }
    }
    // The scene build already placed these things in the simulation. A removed
    // gate without a save record must also leave the collision lists.
    for &ti in scene_things.values() {
        if !restored.contains(&ti) {
            run.discard_thing(ti);
        }
    }
    // `load` rev 10 §6.1, `saveload` rev 7 §4.2: a weapon made current while the world is restored
    // makes no blade trail and trails are never saved, so the trails the scene build gave the restored wielders (and
    // those of wielders that are gone) go with the restore (O `m6/reorient_load_probe12`: no trail after the load).
    let dropped: Vec<usize> = run
        .trails
        .iter()
        .filter(|&&(_, w)| restored.contains(&w) || run.gone[w])
        .map(|&(t, _)| t)
        .collect();
    for t in &dropped {
        run.discard_thing(*t);
    }
    run.trails.retain(|(t, _)| !dropped.contains(t));
    // The items the saved actors carry: their
    // things with the saved ids, out of the world; the item system takes them back after the build.
    let carried: Vec<&ThingRecord> = members
        .iter()
        .copied()
        .chain(world.things.iter())
        .filter_map(|r| r.actor())
        .flat_map(|a| {
            a.inventory
                .items
                .iter()
                .chain(a.inventory.held.record.as_deref())
        })
        .collect();
    for r in carried {
        let template = String::from_utf8_lossy(r.template.text()).into_owned();
        let Some((mut thing, _trails)) = install.template_thing(
            template.as_bytes(),
            Key::Spawn {
                template: template.to_ascii_lowercase(),
                ordinal: 0,
            },
            Origin::Spawned,
            &run.world.sectors,
        ) else {
            log::warn!("load: item {} of template {template} cannot be built", r.id);
            continue;
        };
        match handle.saved_key(r.id) {
            Some((key, born)) => {
                thing.key = key;
                thing.born = born;
            }
            None => {
                let n = spawned.entry(thing.tmpl.clone()).or_insert(0);
                *n += 1;
                thing.key = Key::Spawn {
                    template: thing.tmpl.clone(),
                    ordinal: *n,
                };
                thing.born = Some(tick);
            }
        }
        thing.sector = None;
        let ti = run.add_thing(install, thing, r.id as i32, clips.as_deref_mut(), rand);
        if let Some(i) = r.item() {
            run.world.things[ti].item_flags = i.flags;
            run.world.things[ti].count = i.amount;
        }
        run.gone[ti] = true;
        run.sim.things[ti].sector = None;
        run.sim.things[ti].disable_collide = true;
        next = next.max(r.id as i32 + 1);
    }
    // `natives actor` rev 20 §4.2: a player built from a record reads no character file and keeps the
    // default limits of `npc` §2; no limits an earlier build of the same id or file gave stay with it.
    let player = install.codex.type_value("PLAYER");
    let players: Vec<i32> = from_records
        .into_iter()
        .filter(|&ti| Some(run.world.things[ti].thing_type) == player)
        .map(|ti| run.guid(ti))
        .collect();
    handle.forget_file_limits(&players);
    next
}

impl WorldGame {
    /// Carries out the load of slot `save` (`LocationRequest::LoadSave`). `false` when the slot cannot be loaded.
    pub(super) fn load_game(&mut self, ctx: &mut Ctx, save: &str) -> bool {
        let Ok(slot) = save.trim().parse::<u32>() else {
            return false;
        };
        self.open_install();
        // `ai` §3.8 (rev 7): the AI master flag word is not saved; leaving the running game for the load sets it
        // to 0, as a return to the main menu does.
        self.handle.st().sys.codex.ai_main_flags = 0;
        // §4.2: every sound that was playing stops.
        if let Some(s) = self.sound.as_ref() {
            s.borrow_mut().stop_all(ctx.events, ctx.t);
        }
        let read = self.handle.read_save(slot);
        let opens = self.handle.take_save_opens();
        self.push_opens(ctx, opens);
        let Some((main, world)) = read else {
            return false;
        };
        // `quests chronicle` §7: the message box is emptied by a save-game load (O `m5/quest_chronicle`
        // `scn_e_after_load`).
        vtm_game::services::codex::MessageLog::clear(&self.handle);
        let Some(loc) = usize::try_from(main.chronicle.current)
            .ok()
            .and_then(|c| main.chronicle.locations.get(c))
        else {
            log::warn!("load of slot {slot}: no current location in its main file");
            return false;
        };
        // The file names, with their default extensions when the record holds a stem.
        let with_ext = |n: &[u8], ext: &str| {
            let n = String::from_utf8_lossy(n).into_owned();
            if n.is_empty() || n.contains('.') {
                n
            } else {
                format!("{n}.{ext}")
            }
        };
        let level = with_ext(loc.level.text(), "nil");
        let scene = with_ext(loc.scene.text(), "nsd");
        // `quests chronicle` §5.2 (and the engine extension of `save repair` §5): the location is built under
        // the scene its world file was saved with, then changed to the chronicle's scene when that differs.
        let mut world = world;
        let plan = world
            .as_mut()
            .map(|w| self.scene_plan(w, main.chronicle.current, scene.as_bytes()));
        let built_scene = plan.as_ref().map_or(scene.clone(), |p| {
            String::from_utf8_lossy(&p.build).into_owned()
        });
        let replace = plan.and_then(|p| p.replace.map(|to| (to, p.dropped > 0)));
        let world = world.unwrap_or_default();
        // The scripts and effects of the load already see the saved game time.
        let saved_ms = i64::from(main.clock[11]);
        self.load_clock(ctx, saved_ms);
        // The gameplay systems start afresh (AI, effects, combat). `save` §3.8 (mark 17; Q867, rounds 34-B:
        // the load restores the counters): the effect ids continue from the saved next effect id, not from this
        // run's counter.
        let next_effect = (main.next_effect_id as i32).max(1);
        // `saveload` rev 10 §4.2 "Generators": the load does not touch the shared generator of `items` §8.1
        // (nor the C-library one): it continues from its last draw before the load (O `rand_load.tsv`).
        let shared = self.handle.rpg().map(|r| r.items.rng());
        *self.live.rpg.borrow_mut() = None;
        // A shape change is not carried over a load: the saved shape-shift records apply it again.
        // Nor is any other state kept by thing id: the restored things take the ids of their records, which may be
        // those of things of the run before the load (the enemies of the save, killed and faded
        // out after it, came back at alpha 0).
        self.handle.st().sys.forget_things();
        self.handle.open_rpg();
        if let Some(r) = self.handle.rpg() {
            r.disc.raise_effect_id(next_effect - 1);
            if let Some(g) = shared {
                r.items.set_rng(g);
            }
        }
        let file = main.chronicle.file.text().to_vec();
        let chronicle = !file.is_empty() && !file.eq_ignore_ascii_case(b"AutoChronicle");
        if chronicle {
            if !self.open_saved_chronicle(&main) {
                return false;
            }
            let cur = main.chronicle.current as usize;
            let (player, party) = {
                let st = self.live.st.borrow();
                let c = st.chron.as_ref();
                (
                    c.map(|c| String::from_utf8_lossy(&c.player).to_ascii_lowercase())
                        .unwrap_or_default(),
                    c.map_or(0, |c| c.party),
                )
            };
            if !self.build_loaded(
                ctx,
                &level,
                &built_scene,
                &main,
                &world,
                Some((player, party, cur)),
            ) {
                return false;
            }
            {
                let mut st = self.live.st.borrow_mut();
                let st = &mut *st;
                if let Some(c) = st.chron.as_mut() {
                    c.live_loc = Some(cur);
                    c.party_at = Some(cur);
                    c.party_effects = true;
                    c.locs.mark_resident(cur, true);
                    c.locs.mark_used(cur);
                    c.locs.set_entered(cur);
                }
            }
        } else {
            if !self.build_loaded(ctx, &level, &built_scene, &main, &world, None) {
                return false;
            }
            self.dev_chronicle(&level, &scene);
            // `saveload` rev 11 §5.5 (O `saveload` t 151): the chronicle flags are the loaded main file's also
            // without a chronicle; the autosave of a developer start, written before `beginscene`, so brings back
            // flag 15 as it stood before `CNVT_3_1` set it, and the scene's start sequence plays again.
            self.restore_chronicle_flags(&main);
        }
        // save §3.6 rev 9: the load restores all 16 teleport records as read (after the chronicle was entered,
        // which clears them).
        {
            let mut st = self.live.st.borrow_mut();
            st.sys.seq.teleports.restore(&main.teleporters);
            st.sys.seq.teleport_work = Default::default();
        }
        self.handle.register_start_effects();
        // The items of the location and the party (as at a location start), then the saved state the item,
        // discipline and party systems hold: inventories, disciplines, stats, names, experience and the shops.
        self.handle.register_items();
        self.handle.party_location_start(true);
        self.handle.restore_saved_state(&main, &world);
        self.load_standard_motions(&world);
        self.handle.create_brains();
        self.handle.ai_after_load();
        self.handle.preload_foley();
        self.locations += 1;
        match replace {
            None => {
                self.scene_sound(ctx);
                self.restore_scripts(ctx, &main, &world);
            }
            Some((to, fresh)) => {
                // The saved world first, then the scene change of §5.3 on it (no scene ends or begins), then the
                // scene's sound as the changed world gives it.
                self.restore_scripts(ctx, &main, &world);
                let at = if chronicle {
                    main.chronicle.current as usize
                } else {
                    0
                };
                self.replace_scene_with(ctx, at, &to, fresh);
                self.load_clock(ctx, saved_ms);
                self.scene_sound(ctx);
            }
        }
        self.loaded_clock = Some(clock_state(&main.clock));
        true
    }

    /// The plan for restoring the world file of location `loc` whose chronicle scene is `scene`
    /// (`vtm_game::save::scene::restore_plan`: `quests chronicle` §5.2, `save repair` §5); a file whose
    /// location-scene records are of another scene loses them here.
    pub(super) fn scene_plan(
        &self,
        file: &mut WorldFile,
        loc: i32,
        scene: &[u8],
    ) -> vtm_game::save::scene::RestorePlan {
        use vtm_game::save::scene::{restore_plan, scene_templates};
        let plan = {
            let st = self.live.st.borrow();
            restore_plan(file, scene, &mut || {
                st.install
                    .as_ref()?
                    .scene_file(scene)
                    .map(|s| scene_templates(&s))
            })
        };
        let name = |n: &[u8]| String::from_utf8_lossy(n).into_owned();
        if plan.dropped > 0 {
            log::warn!(
                "location {loc}: its world file names no scene and the records of {} scene things are not of {}; \
                 they are dropped and the scene is made anew",
                plan.dropped,
                name(scene)
            );
        }
        if let Some(to) = &plan.replace {
            log::info!(
                "location {loc}: restored under its saved scene {:?}, then changed to {}",
                name(&plan.build),
                name(to)
            );
        }
        plan
    }

    /// The base clip after a load: once the world and the party are read, every actor and
    /// player chooses its standard motion once from the restored state (the wielded weapon of the restored inventory,
    /// players always and actors without AI; a fresh brain is never in its enemy mode), standing (walks are not saved)
    /// and starts it on the base layer; the saved base clip is not used. `saveload` rev 13 §4.2: in the pass
    /// order of [`records_in_file_order`] (a clip already started in the bring-alive pass makes no new draw), then the things
    /// without a record in their build order.
    fn load_standard_motions(&mut self, world: &WorldFile) {
        let mut st = self.live.st.borrow_mut();
        let State {
            install,
            clips,
            running,
            ..
        } = &mut *st;
        let (Some(install), Some(clips), Some(run)) =
            (install.as_ref(), clips.as_mut(), running.as_mut())
        else {
            return;
        };
        // `saveload` rev 14 §4.2: unlike a world-file actor, a party member's standard
        // motion is not chosen a second time at the end of its turn.
        // Rev 15 (Q873; O `m6/reorient_load_probe12` t 99: `chrisstandbow.nad`, `serenastand1hsword.nad` loaded in the
        // load tick): a world-file actor's standard motion is chosen twice in its turn, first when its worn weapon is
        // applied again, before its fresh brain exists (an actor without a brain counts its weapon's type), then at
        // the end of its turn with the fresh brain (base mode: a non-player actor counts w = 0).
        let members = run.world.party.clone();
        for ti in file_order_of_things(run, world) {
            if run.anims[ti].is_some() && !members.contains(&ti) {
                super::request_standard_as(install, run, ti, clips, &mut self.rand, true);
                super::request_standard(install, run, ti, clips, &mut self.rand);
            }
        }
    }

    /// The chronicle of a save made in a chronicle: the chronicle file
    /// read again (manifest, chronicle scripts), its locations with the saved flags, scene names and exits (none
    /// resident), the chronicle flags and the quest log. `false` when the chronicle file cannot be read.
    fn open_saved_chronicle(&mut self, main: &MainFile) -> bool {
        let name = String::from_utf8_lossy(main.chronicle.file.text()).into_owned();
        let Some(ch) = self.read_chronicle(&name) else {
            log::warn!("load: chronicle {name} cannot be read");
            return false;
        };
        let party = main
            .party
            .as_ref()
            .and_then(|p| p.members.first())
            .map_or(0, |m| m.id as i32);
        // The saved party replaces the running one: the chronicle opens as for a new start (its manifest's `PLAYER`).
        self.live.st.borrow_mut().chron = None;
        self.open_chronicle(&name, &ch);
        let (locs, _) = vtm_game::save::restore::saved_locations(&main.chronicle);
        {
            let mut st = self.live.st.borrow_mut();
            let st = &mut *st;
            if let Some(c) = st.chron.as_mut() {
                c.locs = locs;
                c.party = party;
                c.flag_word = main.chronicle.flags as i32;
            }
            let p = main.chronicle.portal;
            let r = main.chronicle.revive;
            st.sys.seq.portal = p;
            st.sys.seq.revive = r;
        }
        self.restore_chronicle_flags(main);
        let log = crate::live::save::quest_log(&main.quests);
        self.handle.with_quests(|q, host| q.restore(host, &log));
        true
    }

    /// The chronicle flags 0 … 1023 of a loaded main file.
    fn restore_chronicle_flags(&mut self, main: &MainFile) {
        let mut st = self.live.st.borrow_mut();
        for bit in 0..1024usize {
            let on = main.flag_bits[bit / 32] & (1 << (bit % 32)) != 0;
            st.sys.seq.flags.set(bit, on);
        }
    }

    /// Builds the location of a load with the saved things (see the module documentation).
    fn build_loaded(
        &mut self,
        ctx: &mut Ctx,
        level: &str,
        scene: &str,
        main: &MainFile,
        world: &WorldFile,
        chronicle: Option<(String, i32, usize)>,
    ) -> bool {
        let mut st = self.live.st.borrow_mut();
        let base = st.next_guid;
        let styles = st.sys.codex.styles;
        let kept_fade = st.kept_fade;
        let State {
            install,
            clips,
            spawned,
            ..
        } = &mut *st;
        let Some(install) = install.as_mut() else {
            return false;
        };
        let scene_arg = (!scene.is_empty()).then_some(scene.as_bytes());
        // `load` §5 rev 22: the location a save-game load enters makes no default player and reads no
        // character file. The engine's party slot takes the first member's record; it is built from the values of an
        // earlier read of the starting character's file in this run when there was one (open item: a load in a fresh
        // process still reads it for the slot's values).
        let template = match &chronicle {
            Some((player, _, _)) if !player.is_empty() => Some(player.as_bytes()),
            _ => None,
        };
        let known = install.characters.contains_key(
            &template
                .unwrap_or(vtm_game::world::load::PLAYER_TEMPLATE)
                .to_ascii_lowercase(),
        );
        let loaded = match (template, known) {
            (_, true) => install.location_entry(level.as_bytes(), scene_arg, ctx.t, template),
            (Some(p), false) => install.chronicle_location(level.as_bytes(), scene_arg, ctx.t, p),
            (None, false) => install.developer_start(level.as_bytes(), scene_arg, ctx.t),
        };
        let built = match loaded {
            Ok(w) => w,
            Err(e) => {
                log::error!("load: {level} / {scene}: {e}");
                return false;
            }
        };
        let install = &*install;
        // The load's things are made in its start tick point.
        let made_ms = if RESTORED_THINGS_MADE_AT_SAVED_TIME {
            clock_state(&main.clock).game_ms as i64
        } else {
            ctx.clock.game_ms() as i64
        };
        // `saveload` rev 10 §4.2: the restored things enter the world in the file's order.
        let mut built = built;
        let order = restore_order(&built.things, world);
        built.reorder_things(&order);
        let mut run = build_running(install, built, &self.rand, made_ms);
        run.scene.styles = styles;
        let next = match &chronicle {
            Some((_, party, _)) => run.assign_chron_guids(base, *party),
            None => run.assign_guids(base),
        };
        let members: Vec<&ThingRecord> = main
            .party
            .as_ref()
            .map_or(Vec::new(), |p| p.members.iter().collect());
        let mut rand = self.rand.clone();
        // The next thing id this returns is not needed: the restored ids are recounted from the files below.
        apply_saved_world(
            &self.handle,
            &mut run,
            install,
            clips.as_mut(),
            spawned,
            &mut rand,
            world,
            &members,
            ctx.t,
            next,
            chronicle.as_ref().map_or(0, |c| c.2 as u32),
        );
        let next_id = ids_after_load(&mut run, main, world);
        run.by_guid = guid_map(&run);
        if let Some(p) = &main.party {
            run.world.gold = i64::from(p.gold);
        }
        // `movement` rev 8 §9.1: the remembered region states are not saved; every restored thing starts
        // with "outside" for every region (the restore tests none and sends no event).
        // `saveload` rev 13 §4.2: the pass after the file: the restored things' bring-alive motions and
        // standard motions in the order of [`records_in_file_order`] (oldest first), the things without a
        // record (the party members, the trails) after them.
        if let Some(clips) = clips.as_mut() {
            let order = file_order_of_things(&run, world);
            level_start_motions_in(install, &mut run, clips, &mut self.rand, true, &order);
        }
        let mut camera = std::mem::take(&mut run.camera);
        camera.begin_location(&View::of(&run, install));
        // `camera` rev 10 §9.1: the arrival keeps the fade level the game's camera had (the escape menu, from
        // which the load screen is reached, has reset it; a script's load keeps it).
        if let Some(level) = kept_fade {
            camera.keep_fade_level(level);
        }
        run.camera = camera;
        run.selectors = self.kept_selectors.take();
        st.next_guid = next_id;
        st.running = Some(run);
        restore_descriptions(&mut st, members.iter().copied().chain(&world.things));
        st.sys.seq.location_name = level.to_string();
        true
    }

    /// The scripts of a load (contract §7.5): the saved things' instances with their stored ids and arguments,
    /// `restore(0)` over their saved bytes, `restored(1)`, the captures and timers; then the scene begins
    /// without the location save.
    fn restore_scripts(&mut self, ctx: &mut Ctx, main: &MainFile, world: &WorldFile) {
        self.load_clock(ctx, i64::from(main.clock[11]));
        let members = main.party.as_ref().map_or(&[][..], |p| &p.members[..]);
        self.restore_world_scripts(ctx, members, world, main.next_script_id, 1);
    }

    /// The scripts of a saved world (contract §7.5): the saved things' instances with their stored ids and
    /// arguments, `restore(0)` over their saved bytes, `restored(param)` (1 after a save-game load, 0 for a world read
    /// back on re-entering its location), the captures and timers.
    pub(super) fn restore_world_scripts(
        &mut self,
        ctx: &mut Ctx,
        members: &[ThingRecord],
        world: &WorldFile,
        next_script: u32,
        param: i32,
    ) {
        let Some(host) = self.live.host.borrow().clone() else {
            return;
        };
        let mut instances = Vec::new();
        let mut data: HashMap<i32, Vec<u8>> = HashMap::new();
        // Contract §7.5: every saved thing with a script, in save order: a record, then the items it carries
        // (save rev 10 §4.1: a load makes a thing's script only from its script part, items in an inventory
        // included).
        let records: Vec<&ThingRecord> = members
            .iter()
            .chain(world.things.iter())
            .flat_map(|r| std::iter::once(r).chain(r.nested()))
            .collect();
        // Contract rev 7 / 8 §7.5: each instance is made while its thing's record is read; the things of
        // later records do not exist yet. Per top-level record (members, then the world file in file order): its
        // thing and the items it carries; per instance, the record it belongs to.
        let tops: Vec<Vec<i32>> = members
            .iter()
            .chain(world.things.iter())
            .map(|r| {
                std::iter::once(r.id as i32)
                    .chain(r.nested().into_iter().map(|n| n.id as i32))
                    .collect()
            })
            .collect();
        let mut record_of: HashMap<i32, usize> = HashMap::new();
        for (k, ids) in tops.iter().enumerate() {
            for &g in ids {
                record_of.entry(g).or_insert(k);
            }
        }
        let mut instance_record: HashMap<i32, usize> = HashMap::new();
        for r in records.iter().copied() {
            let Some(s) = &r.script else { continue };
            let id = s.instance as i32;
            if id <= 0 {
                continue;
            }
            if let Some(&k) = record_of.get(&(r.id as i32)) {
                instance_record.insert(id, k);
            }
            let class = String::from_utf8_lossy(s.class.text()).into_owned();
            instances.push(SavedInstance {
                id,
                class,
                thing: Some(r.id as i32),
                args: stored_args(&s.block.args),
            });
            data.insert(id, s.block.data.clone());
            let g = r.id as i32;
            // A carried item's thing is out of the world (not in `index_of`), but it exists.
            self.handle.run(|run, _| {
                if let Some(&ti) = run.by_guid.get(&g) {
                    run.scripts[ti] = Some(id);
                }
            });
        }
        let mut captures: Vec<(i32, Vec<(i32, i32)>)> = Vec::new();
        for c in &world.captures {
            let thing = c.thing as i32;
            let entry = (c.instance as i32, c.value as i32);
            match captures.iter_mut().find(|(t, _)| *t == thing) {
                Some((_, list)) => list.push(entry),
                None => captures.push((thing, vec![entry])),
            }
        }
        let timers = world
            .timers
            .iter()
            .map(|t| SavedTimer {
                instance: t.instance as i32,
                key: t.key as i32,
                due_ms: i64::from(t.due),
                params: t.args.map(f32::from_bits),
            })
            .collect();
        let current = host.save_world(&[]).counter;
        let saved = SavedScripts {
            counter: current.max(next_script as i32),
            instances,
            timers,
            captures,
        };
        self.handle.build_cast();
        let handle = self.handle.clone();
        // Contract rev 7 / 8 §7.5: while an instance is constructed and restored the things of the later
        // records are hidden (they do not exist yet: natives on them find no thing); the constructors' thing arguments
        // are wrappers of the stored guids, so they do not throw for want of them.
        let hidden: std::cell::RefCell<Vec<i32>> = Default::default();
        let show_through = |k: Option<usize>| {
            let want: Vec<i32> = match k {
                Some(k) => tops.iter().skip(k + 1).flatten().copied().collect(),
                None => Vec::new(),
            };
            let want_set: std::collections::HashSet<i32> = want.iter().copied().collect();
            self.handle.run(|run, _| {
                let mut h = hidden.borrow_mut();
                h.retain(|g| {
                    if want_set.contains(g) {
                        return true;
                    }
                    if let Some(&ti) = run.by_guid.get(g) {
                        run.gone[ti] = false;
                    }
                    false
                });
                for g in want {
                    if h.contains(&g) {
                        continue;
                    }
                    if let Some(&ti) = run.by_guid.get(&g)
                        && !run.gone[ti]
                    {
                        run.gone[ti] = true;
                        h.push(g);
                    }
                }
            });
        };
        host.load_with_hooks(
            Some(&saved),
            None,
            param,
            &mut |id| {
                show_through(Some(
                    instance_record.get(&id).copied().unwrap_or(usize::MAX - 1),
                ))
            },
            &mut |id| {
                let bytes = data.get(&id).cloned().unwrap_or_default();
                handle.st().sys.seq.stream.open_read(bytes);
            },
            // `quests chronicle` rev 9 §5.2: a world read back on re-entering its location (`param` 0)
            // sends no `beginscene`; its scene begin sends the one, after the members are placed and the automatic
            // save. A save-game load (`param` 1) begins the scene here (contract §7.5).
            param != 0,
        );
        show_through(None);
        let _ = self.handle.st().sys.seq.stream.close();
        if MISSING_TEMPLATE_SCRIPT_MADE_AT_LOAD {
            self.make_missing_scripts(&host, &records);
        }
        self.flush(ctx, Src::Script);
    }

    /// Q172 default: a restored thing whose record has no script part while its templates name a script class (a file
    /// the engine wrote before save rev 10, whose carried items lost their scripts) gets its template's script as a
    /// thing made during play does (contract §3.2: an instance, its object constructed with zero arguments), without
    /// `created` or `restored`.
    fn make_missing_scripts(
        &self,
        host: &vtm_script::events::ScriptHost,
        records: &[&ThingRecord],
    ) {
        let missing: Vec<(i32, String)> = self
            .handle
            .run(|run, _| {
                records
                    .iter()
                    .filter(|r| r.script.is_none())
                    .filter_map(|r| {
                        let g = r.id as i32;
                        let ti = *run.by_guid.get(&g)?;
                        if run.scripts[ti].is_some() {
                            return None;
                        }
                        let class = String::from_utf8_lossy(run.world.things[ti].class.as_ref()?)
                            .into_owned();
                        let class = class
                            .rsplit_once('.')
                            .map_or(class.clone(), |(s, _)| s.to_owned());
                        Some((g, class))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (g, class) in missing {
            if let Some(id) = host.spawned_thing(g, &class) {
                log::info!(
                    "load: thing {g} had no script part; its template's {class} is made again (Q172)"
                );
                self.handle.run(|run, _| {
                    if let Some(&ti) = run.by_guid.get(&g) {
                        run.scripts[ti] = Some(id);
                    }
                });
            }
        }
    }

    /// The time the scripts see during a load: the tick, and the saved game time.
    fn load_clock(&self, ctx: &Ctx, game_ms: i64) {
        {
            let mut st = self.live.st.borrow_mut();
            st.t = ctx.t;
            st.game_ms = game_ms;
        }
        if let Some(h) = self.live.host.borrow().as_ref() {
            h.set_time(game_ms);
        }
    }

    /// The clock of the last load, for the engine's re-base.
    pub(super) fn loaded_clock(&mut self) -> Option<crate::clock::ClockState> {
        self.loaded_clock.take()
    }
}
