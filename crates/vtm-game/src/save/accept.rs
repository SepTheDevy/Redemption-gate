//! Writer acceptance: what a save file
//! must hold for the original to load it, checked on a file against the location's level, scene and template files.
//!
//! [`check_tree`] reads a save tree (`__current__` and the `sp<n>` slot folders) and gives, per file, the rows of the
//! vector's part `input`: the field, its value in the file and the value the rules require. The head fields of a
//! world file (sector records, places, volumes, scene parts) are listed for every world file; a thing category and
//! the location scene reference only when the file has records of it; the head rule "byte for byte" is
//! [`HeadRules`]. A file that follows the rules has `clean == accepted` in every row and no thing category.
//!
//! The thing categories count records (nested item records included) that leave out a value their thing has:
//! `desc_empty` (an empty description key where the thing has one), `foley_missing`, `model_kind_0` (model kind 0
//! where the thing has a model named by its modifiers), `shape_none` (such a record also without a collision shape),
//! `actor_move_0` (an actor or player with move kind 0 where it is a walker), `actor_walk_0` (an actor
//! or player with walk speed 0 where it has one), `script_missing` (no script part where the thing names a script
//! class), `dead_no_overlay` (an actor with `THING_AF_DEAD` whose model part has no overlay animation); and two
//! stricter categories the vector does not list: `scene_model_kind_0` (model kind 0 where the thing's model is the
//! inline mesh of its scene record, kind 1) and `shape_kind_0` (collision kind 0 where the thing has a shape).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use vtm_formats::save::{MainFile, Model, SCENE_LEVEL, SCENE_NONE, ThingRecord, WorldFile};
use vtm_formats::world::nsd;

use super::head::{self, Head, SceneFile};
use crate::world::modifiers::id;
use crate::world::{Install, Key, Origin, Thing, World};

/// `THING_AF_DEAD`.
pub const AF_DEAD: u32 = 0x1000_0000;
/// The script argument type of a thing.
pub const ARG_THING: u32 = 3;
/// Modifier ids of `movement` §2: move kind, collision shape, walk speed, run speed.
const MOD_MOVE_KIND: u32 = 78;
const MOD_SHAPE: u32 = 12;
const MOD_WALK: u32 = 54;
const MOD_RUN: u32 = 55;

/// The row of the head rules met byte for byte.
pub const HEAD_RULES_ROW: &str = "head rules met";

/// One row of the vector's part `input`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    /// `<folder>/<file>`, the folder in lower case.
    pub file: String,
    pub field: String,
    pub clean: String,
    pub accepted: String,
}

/// The template look-ups of a check (what each template's thing has), kept across files.
#[derive(Default)]
pub struct Templates(HashMap<Vec<u8>, Option<Expect>>);

/// What a record's thing has, by its templates and scene record.
#[derive(Clone, Debug, Default)]
struct Expect {
    desc: bool,
    foley: bool,
    /// A model named by its templates or scene modifiers (id 4): model kind 2.
    model: bool,
    /// An inline mesh of its scene record and no named model: model kind 1.
    scene_model: bool,
    shape: bool,
    walker: bool,
    speed: bool,
    class: Option<Vec<u8>>,
}

impl Expect {
    fn of(t: &Thing, inline_mesh: bool) -> Expect {
        Expect {
            desc: t
                .modifier(id::DESCRIPTION)
                .is_some_and(|m| !m.name().is_empty()),
            foley: t.foley.is_some(),
            model: t.model.is_some(),
            scene_model: t.model.is_none() && inline_mesh,
            shape: t.modifier(MOD_SHAPE).is_some_and(|m| m.int() != 0),
            walker: t.modifier(MOD_MOVE_KIND).is_some_and(|m| m.int() == 1),
            speed: [MOD_WALK, MOD_RUN]
                .iter()
                .any(|&i| t.modifier(i).is_some_and(|m| m.real() != 0.0)),
            class: t.class.clone(),
        }
    }
}

/// The location's files: its world as a developer start builds it (level, scenes, scene things) and the names.
pub struct LocationData {
    pub level_name: Vec<u8>,
    pub scene_name: Option<Vec<u8>>,
    pub world: World,
}

impl LocationData {
    /// Builds location `level` / `scene` from the install (`None` when the level cannot be loaded).
    pub fn load(install: &mut Install, level: &[u8], scene: Option<&[u8]>) -> Option<LocationData> {
        let world = install.developer_start(level, scene, 0).ok()?;
        let scene_name = world.scenes[1].as_ref().and(scene).map(<[u8]>::to_vec);
        Some(LocationData {
            level_name: level.to_vec(),
            scene_name,
            world,
        })
    }

    fn level_scene_name(&self) -> Vec<u8> {
        head::level_scene_name(&self.level_name)
    }

    /// The scene file of a scene reference (save §4.1: −2 the level scene, any other value but −1 the location
    /// scene).
    fn scene_of(&self, scene_ref: i32) -> Option<&nsd::Scene> {
        match scene_ref {
            SCENE_NONE => None,
            SCENE_LEVEL => self.world.scenes[0].as_ref(),
            _ => self.world.scenes[1].as_ref(),
        }
    }

    fn scene_thing(&self, scene_ref: i32, index: i32) -> Option<(&Thing, &nsd::Thing)> {
        let rec = self
            .scene_of(scene_ref)?
            .things
            .get(usize::try_from(index).ok()?)?;
        let origin = if scene_ref == SCENE_LEVEL {
            Origin::LevelScene
        } else {
            Origin::LocationScene
        };
        let t = self.world.things.iter().find(|t| {
            t.origin == origin
                && matches!(t.scene_key(), Key::Scene { index: i, .. } if *i as i32 == index)
        })?;
        Some((t, rec))
    }

    /// The head the rules give for a world file of this location holding `things` (save §6.2–§6.5 rev 10; the
    /// level's sector flag words).
    pub fn head(&self, location: u32, things: &[ThingRecord]) -> Head {
        let lsn = self.level_scene_name();
        head::file_head(
            location,
            &self.world.level,
            self.world.scenes[0]
                .as_ref()
                .map(|scene| SceneFile { name: &lsn, scene }),
            self.world.scenes[1]
                .as_ref()
                .zip(self.scene_name.as_deref())
                .map(|(scene, name)| SceneFile { name, scene }),
            things,
            &|_| None,
        )
    }
}

/// Which head rules of save §6.2–§6.5 a world file meets byte for byte (the vector's part `rule`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadRules {
    pub sectors: bool,
    pub entrances: bool,
    pub conversation: bool,
    pub volumes: bool,
    /// Both scene parts present as the location's files require, both scene ids 0, every thing's scene reference
    /// −2, −1 or 0.
    pub scene_ids_and_refs: bool,
}

impl HeadRules {
    pub fn all(&self) -> bool {
        self.sectors
            && self.entrances
            && self.conversation
            && self.volumes
            && self.scene_ids_and_refs
    }
}

/// The head rules a world file meets.
pub fn head_rules(file: &WorldFile, want: &Head) -> HeadRules {
    let ids_ok = [&file.level_scene, &file.location_scene]
        .into_iter()
        .flatten()
        .all(|s| s.scene_id == head::SCENE_ID);
    let refs_ok = file
        .all_things()
        .iter()
        .all(|t| [SCENE_LEVEL, SCENE_NONE, head::SCENE_ID as i32].contains(&t.scene_ref));
    HeadRules {
        sectors: file.sectors == want.sectors,
        entrances: file.entrances == want.entrances,
        conversation: file.conversation_places == want.conversation_places,
        volumes: file.volumes == want.volumes,
        scene_ids_and_refs: ids_ok
            && refs_ok
            && file.level_scene.is_some() == want.level_scene.is_some()
            && file.location_scene.is_some() == want.location_scene.is_some(),
    }
}

/// The thing categories of records (counts by category name).
fn thing_faults(
    records: &[&ThingRecord],
    loc: Option<&LocationData>,
    install: &Install,
    templates: &mut Templates,
) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for r in records {
        let scene = loc.and_then(|l| l.scene_thing(r.scene_ref, r.scene_index));
        let e = match scene {
            Some((t, rec)) => Some(Expect::of(t, rec.mesh.is_some())),
            None => {
                let name = r.template.text().to_ascii_lowercase();
                templates
                    .0
                    .entry(name.clone())
                    .or_insert_with(|| {
                        install
                            .template_thing(
                                &name,
                                Key::Spawn {
                                    template: String::from_utf8_lossy(&name).into_owned(),
                                    ordinal: 0,
                                },
                                Origin::Spawned,
                                &[],
                            )
                            .map(|(t, _)| Expect::of(&t, false))
                    })
                    .clone()
            }
        };
        let Some(e) = e else { continue };
        let mut add = |k: &'static str, bad: bool| {
            if bad {
                *out.entry(k).or_insert(0) += 1;
            }
        };
        add("desc_empty", e.desc && r.description.text().is_empty());
        add("foley_missing", e.foley && r.foley.is_none());
        add("model_kind_0", e.model && r.model.kind() == 0);
        // The vector's `shape_none`: a record of a thing with a named model written with neither its model nor a
        // collision shape (O: equal to `model_kind_0` in every file of the input tree).
        add(
            "shape_none",
            e.model && r.model.kind() == 0 && r.collision.kind == 0,
        );
        // Stricter than the vector (no rows of these in `writer_accept.tsv`): a scene-file model written as kind 0,
        // and any collision shape the thing has written as kind 0.
        add("scene_model_kind_0", e.scene_model && r.model.kind() == 0);
        add("shape_kind_0", e.shape && r.collision.kind == 0);
        add("script_missing", e.class.is_some() && r.script.is_none());
        if let Some(a) = r.actor() {
            add("actor_move_0", e.walker && r.movement.kind() == 0);
            add(
                "actor_walk_0",
                e.speed && a.walk_speed == 0.0 && a.run_speed == 0.0,
            );
            let overlay = matches!(
                &r.model,
                Model::Named {
                    overlay: Some(_),
                    ..
                }
            );
            add("dead_no_overlay", a.flags & AF_DEAD != 0 && !overlay);
        }
    }
    out
}

/// The script arguments of a world file's records written with type 3 (thing) where the scene file's parameter has
/// another type.
fn type3_arguments(file: &WorldFile, loc: &LocationData) -> usize {
    file.things
        .iter()
        .filter_map(|r| {
            let s = r.script.as_ref()?;
            let (_, rec) = loc.scene_thing(r.scene_ref, r.scene_index)?;
            Some(
                s.block
                    .args
                    .iter()
                    .zip(&rec.params)
                    .filter(|(a, p)| a.ty() == ARG_THING && p.ty != ARG_THING)
                    .count(),
            )
        })
        .sum()
}

/// The rows of a world file (location `location`).
pub fn world_rows(
    name: &str,
    location: u32,
    file: &WorldFile,
    loc: &LocationData,
    install: &Install,
    templates: &mut Templates,
) -> Vec<Row> {
    let want = loc.head(location, &file.things);
    let row = |field: &str, clean: String, accepted: String| Row {
        file: name.to_owned(),
        field: field.to_owned(),
        clean,
        accepted,
    };
    let mut rows = vec![
        row(
            "sector records",
            file.sectors.len().to_string(),
            want.sectors.len().to_string(),
        ),
        row(
            "entrance places",
            file.entrances.len().to_string(),
            want.entrances.len().to_string(),
        ),
        row(
            "conversation places",
            file.conversation_places.len().to_string(),
            want.conversation_places.len().to_string(),
        ),
        row(
            "volumes",
            file.volumes.len().to_string(),
            want.volumes.len().to_string(),
        ),
        row(
            "scene parts",
            format!(
                "{}/{}",
                u8::from(file.level_scene.is_some()),
                u8::from(file.location_scene.is_some())
            ),
            format!(
                "{}/{}",
                u8::from(want.level_scene.is_some()),
                u8::from(want.location_scene.is_some())
            ),
        ),
    ];
    // The head rules of save §6.2–§6.5 byte for byte (not a row of the vector, which lists them in part `rule`).
    let met = head_rules(file, &want);
    let n = [
        met.sectors,
        met.entrances,
        met.conversation,
        met.volumes,
        met.scene_ids_and_refs,
    ]
    .iter()
    .filter(|&&b| b)
    .count();
    rows.push(row(HEAD_RULES_ROW, format!("{n}/5"), "5/5".to_owned()));
    let location_refs: Vec<i32> = file
        .things
        .iter()
        .map(|t| t.scene_ref)
        .filter(|&r| r != SCENE_LEVEL && r != SCENE_NONE)
        .collect();
    if let Some(&r) = location_refs.first() {
        let clean = if location_refs.iter().all(|&x| x == r) {
            r.to_string()
        } else {
            "mixed".to_owned()
        };
        rows.push(row(
            "location scene reference",
            clean,
            head::SCENE_ID.to_string(),
        ));
    }
    let all = file.all_things();
    for (k, n) in thing_faults(&all, Some(loc), install, templates) {
        rows.push(row(&format!("things {k}"), n.to_string(), "0".to_owned()));
    }
    let n = type3_arguments(file, loc);
    if n > 0 {
        rows.push(row(
            "thing arguments written as type 3",
            n.to_string(),
            "0".to_owned(),
        ));
    }
    rows
}

/// The rows of a main file: the clock word 17, the player's move kind and speeds, the worn utility item's script and
/// the party members' thing categories (the title is listed by the caller, who knows the slot).
pub fn main_rows(
    name: &str,
    file: &MainFile,
    install: &Install,
    templates: &mut Templates,
) -> Vec<Row> {
    let row = |field: &str, clean: String, accepted: String| Row {
        file: name.to_owned(),
        field: field.to_owned(),
        clean,
        accepted,
    };
    let mut rows = vec![row(
        "clock word 17 (game paused)",
        file.clock[17].to_string(),
        "0".to_owned(),
    )];
    let members = file.party.as_ref().map_or(&[][..], |p| &p.members[..]);
    if let Some(p) = members.first()
        && let Some(a) = p.actor()
    {
        let t = install.template_thing(
            &p.template.text().to_ascii_lowercase(),
            Key::Spawn {
                template: String::new(),
                ordinal: 0,
            },
            Origin::Spawned,
            &[],
        );
        let modi = |i: u32| {
            t.as_ref()
                .and_then(|(t, _)| t.modifier(i).map(|m| m.real()))
                .unwrap_or(0.0)
        };
        let kind = t
            .as_ref()
            .and_then(|(t, _)| t.modifier(MOD_MOVE_KIND).map(|m| m.int()))
            .unwrap_or(0);
        rows.push(row(
            "player move kind",
            p.movement.kind().to_string(),
            kind.to_string(),
        ));
        rows.push(row(
            "player walk / run speed",
            format!("{} / {}", a.walk_speed, a.run_speed),
            format!("{} / {}", modi(MOD_WALK), modi(MOD_RUN)),
        ));
        // The worn utility item (inventory id 6, save §4.2) and its script.
        let util = a.inventory.equipped[5];
        if util != 0
            && let Some(item) = p.nested().into_iter().find(|n| n.id == util)
        {
            let class = install
                .template_thing(
                    &item.template.text().to_ascii_lowercase(),
                    Key::Spawn {
                        template: String::new(),
                        ordinal: 0,
                    },
                    Origin::Spawned,
                    &[],
                )
                .and_then(|(t, _)| t.class);
            if let Some(class) = class {
                let stem = match class.iter().rposition(|&b| b == b'.') {
                    Some(i) => class[..i].to_vec(),
                    None => class.clone(),
                };
                let clean = item.script.as_ref().map_or("-".to_owned(), |s| {
                    String::from_utf8_lossy(s.class.text()).into_owned()
                });
                rows.push(row(
                    "worn utility item script",
                    clean,
                    String::from_utf8_lossy(&stem).into_owned(),
                ));
            }
        }
    }
    let mut all: Vec<&ThingRecord> = Vec::new();
    for m in members {
        all.push(m);
        all.extend(m.nested());
    }
    for (k, n) in thing_faults(&all, None, install, templates) {
        rows.push(row(
            &format!("party member {k}"),
            n.to_string(),
            "0".to_owned(),
        ));
    }
    rows
}

/// The rows of every file of a save tree (`root` holds `__current__` and `sp<n>` in any case): per slot folder its
/// main file and world files, and the world files of the current folder (their chronicle from the slot main file with
/// the latest game time). Unreadable files give a row `parse` with the error.
pub fn check_tree(install: &mut Install, root: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut folders: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().to_ascii_lowercase(),
                        e.path(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    let mains: Vec<(String, MainFile)> = folders
        .iter()
        .filter_map(|(n, p)| {
            let b = std::fs::read(p.join("!main.nsg")).ok()?;
            Some((n.clone(), MainFile::parse(&b).ok()?))
        })
        .collect();
    let latest = mains
        .iter()
        .max_by_key(|(_, m)| m.clock[11])
        .map(|(_, m)| m);
    let mut templates = Templates::default();
    let mut locations: HashMap<(Vec<u8>, Vec<u8>), Option<LocationData>> = HashMap::new();
    for (folder, path) in &folders {
        let main = mains.iter().find(|(n, _)| n == folder).map(|(_, m)| m);
        if let Some(m) = main {
            rows.push(title_row(folder, m));
            rows.extend(main_rows(
                &format!("{folder}/!main.nsg"),
                m,
                install,
                &mut templates,
            ));
        }
        let chronicle = main.or(latest);
        let mut files: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                        let i = n
                            .strip_prefix("location_")?
                            .strip_suffix(".nsw")?
                            .parse()
                            .ok()?;
                        Some((i, e.path()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for (i, p) in files {
            let name = format!("{folder}/location_{i}.nsw");
            let parsed = std::fs::read(&p)
                .map_err(|e| e.to_string())
                .and_then(|b| WorldFile::parse(&b).map_err(|e| e.to_string()));
            let file = match parsed {
                Ok(f) => f,
                Err(e) => {
                    rows.push(Row {
                        file: name,
                        field: "parse".into(),
                        clean: e,
                        accepted: "a file of the layout".into(),
                    });
                    continue;
                }
            };
            let Some(rec) = chronicle.and_then(|m| m.chronicle.locations.get(i as usize)) else {
                continue;
            };
            // The location scene the file's own record names (the scene when it was written), else the chronicle's.
            let scene = file
                .location_scene
                .as_ref()
                .map_or(rec.scene.text(), |s| s.file.text());
            let key = (rec.level.text().to_vec(), scene.to_vec());
            let loc = locations
                .entry(key.clone())
                .or_insert_with(|| LocationData::load(install, &key.0, Some(&key.1)));
            if let Some(loc) = loc.as_ref() {
                rows.extend(world_rows(&name, i, &file, loc, install, &mut templates));
            }
        }
    }
    rows
}

/// The title row of a slot's main file: the autosave (slot 0) is titled
/// `<scene name> (hh:mm:ss)`; a dialog save keeps the player's text.
fn title_row(folder: &str, m: &MainFile) -> Row {
    let clean = String::from_utf8_lossy(m.title.text()).into_owned();
    let autosave_form = clean
        .rsplit_once(" (")
        .and_then(|(_, t)| t.strip_suffix(')'))
        .is_some_and(|t| {
            let p: Vec<&str> = t.split(':').collect();
            p.len() == 3
                && p.iter()
                    .all(|x| x.len() >= 2 && x.bytes().all(|b| b.is_ascii_digit()))
        });
    let accepted = if folder != "sp0" || autosave_form {
        clean.clone()
    } else {
        "autosave: <scene name> (hh:mm:ss)".to_owned()
    };
    Row {
        file: format!("{folder}/!main.nsg"),
        field: "title".into(),
        clean,
        accepted,
    }
}

/// Whether a row shows a fault: a head or main field whose value is not the required one, or a thing category.
pub fn is_fault(r: &Row) -> bool {
    r.clean != r.accepted
}
