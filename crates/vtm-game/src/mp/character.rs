//! The multiplayer character: a player thing record of
//! `save` §4 made from a template of the model list, with the typed name, the chosen clan and type, completed for
//! play at Create, written as and read from a `Crypt\npf######.npf` file, and the values the screens show.
//!
//! The record is built from the template's collected modifiers and its character file
//! as `mp files` §2.2 describes the original's file: no location, scene or sector,
//! identity poses, the template's description key, model, foley set, head model, speeds, collision shape and stats,
//! the unarmed weapon nested as a record of its own. Where neither spec states a value the engine takes the value the
//! vector shows, named below (questions Q2680 onward of `m11-lobby`).

use vtm_formats::ent::Loader;
use vtm_formats::ent::npc;
use vtm_formats::save::{
    ActorPart, Collision, Discipline, EffectInstance, Inventory, ItemPart, ItemSlot, Matrix, Model,
    Movement, Name32, NpfError, NpfFile, NpfHeader, Part, PlayerPart, SCENE_NONE, ThingRecord,
    WeaponPart, thing_type,
};

use crate::rpg::combat::data::WeaponData;
use crate::rpg::items::data::ItemTemplate;
use crate::rpg::party::cost::{WEAKNESS_NO_SOCIALS, stat};
use crate::rpg::party::file::{StatLine, file_stats};
use crate::rpg::party::rank::{self, ActorType};
use crate::sim::walk::stub::{MoveKind, MoveThing, ShapeKind};
use crate::world::modifiers::{self, Mod, collect_template, id};
use crate::world::thing::{Key, Origin, SOAK_COUNT, Thing};
use crate::world::{Install, load};

/// The type of a character (`ACTOR_TYPE_*`): Kindred 0, ghoul 1, human 2.
pub type CharacterKind = ActorType;

/// Q2680 (named default): the thing id written for the character. `mp files` §2.2: "the id the character had in
/// the menus; a reader MUST NOT rely on it"; the engine writes the id of the vector.
pub const CHARACTER_THING_ID: u32 = 0x4000_0009;
/// Q2680 (named default): the thing id of the nested unarmed weapon, as in the vector (O 3).
pub const UNARMED_THING_ID: u32 = 3;
/// The actor word after the treasure class that Create sets.
pub const CREATE_WORD: u32 = 200;
/// Q2682 (named default): word 1 of an effect a new character starts with (the game time of its next tick; O 1 for
/// `ef_decreasefrenzy` of the vector).
pub const EFFECT_NEXT_TICK_WORD: u32 = 1;
/// Word 2 of a new effect instance: the icon pulse, 200.0 at the start.
const EFFECT_PULSE: f32 = 200.0;
/// The selected-discipline name of no selection.
const NO_DISCIPLINE: &[u8] = b"...";
/// The clan a human gets.
pub const HUMAN_CLAN: &[u8] = b"human";
/// Clan advantage bit: every discipline group.
pub const ADVANTAGE_ALL_GROUPS: u32 = 0x1;
/// The `game.ndg` group flag of the groups "all groups" leaves out.
pub const GROUP_FLAG_EXCLUDED: u32 = 0x1;
/// Blood ratings of `mp files` §2.4.
pub const VENTRUE_BLOOD_RATING: f32 = 0.6;
pub const GIOVANNI_BLOOD_RATING: f32 = 0.75;
/// Codex stat number of `bloodrating`.
const BLOODRATING: usize = 15;
/// The longest character name (Name32: 31 bytes).
pub const NAME_MAX: usize = 31;

/// Why a character cannot be made or loaded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MpError {
    #[error("no template {0:?}")]
    NoTemplate(String),
    #[error("template {0:?} does not make a player character")]
    NotPlayer(String),
    #[error("character file: {0}")]
    File(#[from] NpfError),
}

/// The six detail texts of the select and create screens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub name: Vec<u8>,
    pub kind: Vec<u8>,
    pub clan: Vec<u8>,
    pub generation: Vec<u8>,
    pub status: Vec<u8>,
    pub experience: Vec<u8>,
}

/// The fields of the join request `0x3b` the character gives.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinFields {
    /// The template the character was made from.
    pub template: Vec<u8>,
    /// The player (character) name.
    pub name: Vec<u8>,
    /// The clan name as stored (lower case; empty without a clan).
    pub clan: Vec<u8>,
    pub flags: u32,
    pub flags2: u32,
    /// The 19 base stat values in the wire order of §3 ([`WIRE_STAT_ORDER`]).
    pub base_stats_wire: [f32; 19],
    pub max_health: f32,
    pub health: f32,
    pub money: u32,
    pub experience: u32,
    pub total_experience: u32,
    pub actor_type: u8,
}

/// The stat numbers in the order the join request carries them.
pub const WIRE_STAT_ORDER: [usize; 19] = [
    13, 16, 6, 15, 11, 1, 10, 8, 14, 9, 7, 4, 18, 17, 12, 3, 2, 0, 5,
];

/// Q2686 (named default): the money a character carries into a game (the join request's money field). The capture
/// shows 200 for a new character; no character-file field holds money.
pub const START_MONEY: u32 = 200;

/// A multiplayer character.
#[derive(Clone, Debug, PartialEq)]
pub struct MpCharacter {
    /// The file name (`npf000000`); empty until the character has a file.
    pub file_name: Vec<u8>,
    /// The player's thing record (type 7) as the character holds it; [`MpCharacter::to_file`] writes it with
    /// `THING_AF_TALKTO` and `THING_AF_NEUTRAL` cleared.
    pub record: ThingRecord,
    /// The next instance id handed to a new discipline or effect instance.
    next_instance: u32,
    /// The actor flag bits cleared in what is written, not in the character (`mp files` §2.2: `THING_AF_TALKTO`,
    /// `THING_AF_NEUTRAL`).
    unwritten: u32,
}

/// The actor flag bits a character file is written without; the character keeps its own values.
fn unwritten_actor_flags(install: &Install) -> u32 {
    install.codex.actor_flag("TALKTO") | install.codex.actor_flag("NEUTRAL")
}

fn lower(b: &[u8]) -> Vec<u8> {
    b.to_ascii_lowercase()
}

fn cut(b: &[u8], n: usize) -> &[u8] {
    &b[..b.len().min(n)]
}

fn identity() -> Matrix {
    Matrix::at([0.0; 3])
}

fn zero_matrix() -> Matrix {
    Matrix {
        axes: [[0.0; 3]; 3],
        pos: [0.0; 3],
    }
}

fn name_mod(mods: &[Mod], i: u32) -> Option<Vec<u8>> {
    modifiers::find(mods, i)
        .map(|m| m.name().to_vec())
        .filter(|n| !n.is_empty())
}

/// What the character view of `mp screens` §4.3 draws of a character template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewModels {
    /// The body model (template id 4).
    pub model: Vec<u8>,
    /// The motion set (template id 9).
    pub motion_set: Option<Vec<u8>>,
    /// The animation type of the template's default weapon (template id 93; weapon-template modifier 40, 0 without
    /// one): the made character wields it, and its standard motion is chosen with it.
    pub weapon_type: Option<i32>,
}

/// The animation type of a weapon template.
const WEAPON_ANIM_TYPE: u32 = 40;

/// The models and motion set the character view draws of a character template (`mp screens` §4.3 rev 4 view
/// items 4, 5); `None` when the template is unknown or has no model.
pub fn view_models(install: &Install, template: &[u8]) -> Option<ViewModels> {
    let mods = collect_template(template, &install.tables.templates).ok()?;
    let model = name_mod(&mods, id::MODEL)?;
    let weapon_type = name_mod(&mods, id::DEFAULT_WEAPON).map(|w| {
        collect_template(&w, &install.tables.templates)
            .ok()
            .and_then(|wm| modifiers::find(&wm, WEAPON_ANIM_TYPE).map(Mod::int))
            .unwrap_or(0)
    });
    Some(ViewModels {
        model,
        motion_set: name_mod(&mods, id::MOTION_SET),
        weapon_type,
    })
}

fn moves(mods: &[Mod]) -> MoveThing {
    let mut m = MoveThing::default();
    for x in mods {
        m.apply_modifier(x.id, &x.payload);
    }
    m
}

fn collision_of(m: &MoveThing) -> Collision {
    Collision {
        kind: match m.shape {
            ShapeKind::None => 0,
            ShapeKind::Sphere => 1,
            ShapeKind::Cylinder => 2,
            ShapeKind::Box => Collision::BOX,
        },
        radius: m.radius as f32,
        proximity: 0.0,
        height: m.height as f32,
        // Q2683: the bytes of a shape that is not a box are unspecified; the engine writes zeros.
        bounds: [0; 6],
    }
}

fn movement_of(m: &MoveThing) -> Movement {
    Movement::Plain(match m.move_kind {
        MoveKind::None => 0,
        MoveKind::Walker => 1,
        MoveKind::Tracker => 2,
        MoveKind::Physics => 3,
    })
}

fn named_model(name: Option<Vec<u8>>) -> Model {
    match name {
        Some(n) => Model::Named {
            flags: 0,
            lod: None,
            name: Name32::new(n),
            overlay: None,
        },
        None => Model::None,
    }
}

/// The stat number of a `npc` stat keyword index.
fn stat_number(install: &Install, npc_index: usize) -> Option<i32> {
    let word = npc::STATS.get(npc_index)?;
    (0..stat::COUNT as i32).find(|&k| install.codex.stat_name(k).as_deref() == Some(*word))
}

/// The unarmed (default) weapon's record: a weapon thing made from
/// the template, never in a world: identity pose, a zero home pose (it was never brought alive), no flags.
fn weapon_record(install: &Install, template: &[u8]) -> Option<ThingRecord> {
    let mods = collect_template(template, &install.tables.templates).ok()?;
    let ty = modifiers::find(&mods, id::THING_TYPE)?.int();
    if ty as u32 != thing_type::WEAPON {
        return None;
    }
    let item = ItemTemplate::from_mods(template, &mods);
    let data = WeaponData::from_mods(&mods);
    let m = moves(&mods);
    let ammo = data
        .modes
        .iter()
        .take(data.mode_count)
        .map(|md| md.magazine)
        .collect();
    Some(ThingRecord {
        thing_type: thing_type::WEAPON,
        id: UNARMED_THING_ID,
        template: Name32::new(lower(template)),
        description: Name32::new(item.desc.clone()),
        location: -1,
        scene_ref: SCENE_NONE,
        sector: -1,
        pose: identity(),
        home_pose: zero_matrix(),
        expiry: 0,
        flags: modifiers::find(&mods, id::FLAGS).map_or(0, Mod::word),
        draw_flags: modifiers::find(&mods, DRAW_FLAGS_ID).map_or(0, Mod::word),
        collision: collision_of(&m),
        movement: movement_of(&m),
        frames: Vec::new(),
        foley: name_mod(&mods, id::FOLEY).map(|f| Name32::new(lower(&f))),
        scene_index: 0,
        model: named_model(name_mod(&mods, id::MODEL)),
        holder: 0,
        attached: Vec::new(),
        script: None,
        part: Part::Weapon(
            ItemPart {
                flags: item.flags,
                amount: item.amount,
                base_cost: item.value,
                sell_mask: item.sell_flags as u32,
                min_perception: 0,
                inventory_pos: 0,
                cell: [-1, -1],
                restrictions: item
                    .restrictions
                    .iter()
                    .map(|&(k, v)| (k as u32, v.to_bits()))
                    .collect(),
                effects: Vec::new(),
            },
            WeaponPart {
                ammo,
                current_mode: 0,
            },
        ),
    })
}

/// The render-flag word of a template (collected id 8; `save` §4.1 draw flag word).
const DRAW_FLAGS_ID: u32 = 8;
/// The experience value of an actor (template id 53; O 50).
const EXPERIENCE_VALUE_ID: u32 = 53;
/// The treasure class (template id 92).
const TREASURE_ID: u32 = 92;

impl MpCharacter {
    /// A new character made from `template` (a row of the model list, `mp files` §1) with the character name,
    /// clan and type the create screen holds. Not yet completed for play ([`Self::complete`]).
    pub fn create(
        install: &Install,
        template: &[u8],
        name: &[u8],
        clan: Option<&[u8]>,
        kind: CharacterKind,
    ) -> Result<MpCharacter, MpError> {
        Self::create_with_cash(install, template, name, clan, kind).map(|(c, _)| c)
    }

    /// [`Self::create`] with the `cash` lines of the template's character file (template id 59, `npc` `cash`, 0
    /// without a file): making the character reads that file, and its cash adds to the game's money as every
    /// character file read does.
    pub fn create_with_cash(
        install: &Install,
        template: &[u8],
        name: &[u8],
        clan: Option<&[u8]>,
        kind: CharacterKind,
    ) -> Result<(MpCharacter, i64), MpError> {
        let tname = String::from_utf8_lossy(template).into_owned();
        let mods = collect_template(template, &install.tables.templates)
            .map_err(|_| MpError::NoTemplate(tname.clone()))?;
        let ty = modifiers::find(&mods, id::THING_TYPE).map(Mod::int);
        let player = install.codex.type_value("PLAYER").unwrap_or(7);
        if ty != Some(player) {
            return Err(MpError::NotPlayer(tname));
        }
        let codex = &install.codex;
        let mut t = Thing::new(
            Key::Player(String::new()),
            Origin::Spawned,
            player,
            String::from_utf8_lossy(&lower(template)).into_owned(),
            codex,
        );
        t.apply(mods.clone(), 0, codex);
        // The character file (template id 59, `npc`): stats, health, experience.
        let file = name_mod(&mods, id::CHARACTER);
        let character = file.and_then(|f| {
            let assets = vtm_formats::ent::InstallAssets::new(&install.fs, &install.res);
            let mut ld = Loader::new(&install.fs, &install.res, &assets, &install.tables);
            ld.character(&f).cloned()
        });
        let (base, current) = match &character {
            Some(c) => {
                let lines: Vec<StatLine> = c
                    .stat_line_values
                    .iter()
                    .filter_map(|(i, s)| {
                        Some(StatLine {
                            stat: stat_number(install, *i)?,
                            min: s.min,
                            max: s.max,
                            value: s.value,
                        })
                    })
                    .collect();
                let f = file_stats(t.stats, &lines);
                (f.base, f.current)
            }
            None => (t.stats, t.stats),
        };
        let ch = character.as_ref().map(|c| &c.character);
        let health = ch.and_then(|c| c.health).unwrap_or(t.health);
        let max_health = ch.and_then(|c| c.max_health).unwrap_or(t.max_health);
        let xp = ch.and_then(|c| c.experience).unwrap_or(0);
        let total = ch.and_then(|c| c.total_experience).unwrap_or(xp);
        let m = moves(&mods);
        let unarmed = t
            .default_weapon
            .as_deref()
            .and_then(|w| weapon_record(install, w));
        let unarmed_id = unarmed.as_ref().map_or(0, |r| r.id);
        let actor = ActorPart {
            flags: t.actor_flags,
            flags2: 0,
            actor_type: kind.value() as u8,
            aura: load::start_aura(&t, codex),
            treasure_class: modifiers::find(&mods, TREASURE_ID).map_or(0, Mod::int),
            word_a: 0,
            aura_text: Vec::new(),
            clan: clan.map(|c| Name32::new(lower(c))),
            own_description: None,
            team: t.team.clamp(0, 255) as u8,
            original_team: t.team.clamp(0, 255) as u8,
            health,
            max_health,
            walk_speed: m.walk_speed as f32,
            run_speed: m.run_speed as f32,
            scales: [1.0, 1.0],
            experience: modifiers::find(&mods, EXPERIENCE_VALUE_ID).map_or(0, Mod::int),
            base_stats: base,
            base_soak: t.soaks,
            stats: current,
            soak: t.soaks,
            word_b: 0,
            effects: Vec::new(),
            inventory: Inventory {
                items: Vec::new(),
                held: ItemSlot::default(),
                unarmed: ItemSlot {
                    id: unarmed_id,
                    record: unarmed.map(Box::new),
                },
                override_weapon: ItemSlot::default(),
                equipped: [unarmed_id, 0, 0, 0, 0, 0],
            },
            disciplines: Vec::new(),
            selected: Name32::new(NO_DISCIPLINE),
            shape: None,
        };
        let player_part = PlayerPart {
            name: Name32::new(cut(name, NAME_MAX)),
            experience_available: xp,
            experience_total: total,
            head: name_mod(&mods, id::HEAD_MODEL).map(Name32::new),
            reserved: [0; 32],
            bytes: [0; 2],
        };
        let record = ThingRecord {
            thing_type: thing_type::PLAYER,
            id: CHARACTER_THING_ID,
            template: Name32::new(lower(template)),
            description: Name32::new(name_mod(&mods, id::DESCRIPTION).unwrap_or_default()),
            location: -1,
            scene_ref: SCENE_NONE,
            sector: -1,
            pose: identity(),
            home_pose: identity(),
            expiry: 0,
            flags: written_thing_flags(install, t.flags),
            draw_flags: modifiers::find(&mods, DRAW_FLAGS_ID).map_or(0, Mod::word),
            collision: collision_of(&m),
            movement: movement_of(&m),
            frames: Vec::new(),
            foley: name_mod(&mods, id::FOLEY).map(|f| Name32::new(lower(&f))),
            scene_index: 0,
            model: named_model(name_mod(&mods, id::MODEL)),
            holder: 0,
            attached: Vec::new(),
            script: None,
            part: Part::Player(Box::new(actor), Box::new(player_part)),
        };
        let cash = character.as_ref().map_or(0, |c| c.character.cash_added);
        let mut c = MpCharacter {
            file_name: Vec::new(),
            record,
            next_instance: 1,
            unwritten: unwritten_actor_flags(install),
        };
        c.set_kind(kind);
        Ok((c, cash))
    }

    /// The actor part.
    pub fn actor(&self) -> &ActorPart {
        match &self.record.part {
            Part::Player(a, _) | Part::Actor(a) => a,
            _ => unreachable!("a character is a player record"),
        }
    }

    fn actor_mut(&mut self) -> &mut ActorPart {
        match &mut self.record.part {
            Part::Player(a, _) | Part::Actor(a) => a,
            _ => unreachable!("a character is a player record"),
        }
    }

    /// The player part.
    pub fn player(&self) -> &PlayerPart {
        match &self.record.part {
            Part::Player(_, p) => p,
            _ => unreachable!("a character is a player record"),
        }
    }

    fn player_mut(&mut self) -> &mut PlayerPart {
        match &mut self.record.part {
            Part::Player(_, p) => p,
            _ => unreachable!("a character is a player record"),
        }
    }

    /// The character name.
    pub fn name(&self) -> &[u8] {
        self.player().name.text()
    }

    /// Sets the character name (each change of the create screen's name field; cut to 31 bytes, §4.4).
    pub fn set_name(&mut self, name: &[u8]) {
        self.player_mut().name = Name32::new(cut(name, NAME_MAX));
    }

    /// The clan name as stored (lower case), when the character has one.
    pub fn clan(&self) -> Option<&[u8]> {
        self.actor().clan.as_ref().map(Name32::text)
    }

    /// Sets the clan (a clan row of the create screen, §4.4).
    pub fn set_clan(&mut self, clan: Option<&[u8]>) {
        self.actor_mut().clan = clan.map(|c| Name32::new(lower(c)));
    }

    /// The type.
    pub fn kind(&self) -> CharacterKind {
        ActorType::from_value(i32::from(self.actor().actor_type))
    }

    /// Sets the type (the create screen's type check boxes, §4.4).
    pub fn set_kind(&mut self, kind: CharacterKind) {
        self.actor_mut().actor_type = kind.value() as u8;
    }

    /// The template name (lower case).
    pub fn template(&self) -> &[u8] {
        self.record.template.text()
    }

    /// The total experience (the rank's counter, `mp files` §2.2 header offset 104).
    pub fn total_experience(&self) -> i32 {
        self.player().experience_total
    }

    /// Completes a new character for play at Create.
    pub fn complete(&mut self, install: &Install) {
        let codex = &install.codex;
        let kind = self.kind();
        if kind == ActorType::Human {
            self.set_clan(Some(HUMAN_CLAN));
        }
        let clan = self
            .clan()
            .and_then(|c| install.tables.clans.get(c))
            .cloned();
        if let Some(cl) = &clan {
            let a = self.actor_mut();
            if cl.weaknesses & WEAKNESS_NO_SOCIALS != 0 {
                a.base_stats[stat::APPEARANCE as usize] = 0.0;
                a.stats[stat::APPEARANCE as usize] = 0.0;
            }
            // The clan's discipline groups (all groups with advantage bit 0x1), as the advancement rules give a new
            // group: the group's first discipline at −1.
            // "All groups" (advantage 0x1): every group of `game.ndg` whose flags lack 0x1 (Q2689; O
            // `mp_screens_640x480` t 331: a new Caitiff is announced ten new groups, the eleven groups with flags 0x0
            // less `dgrp_common`, whose Feed is learned at level 0 below).
            let groups: Vec<Vec<u8>> = if cl.advantages & ADVANTAGE_ALL_GROUPS != 0 {
                install
                    .tables
                    .groups
                    .groups
                    .iter()
                    .filter(|g| g.flags & GROUP_FLAG_EXCLUDED == 0)
                    .map(|g| g.name.clone())
                    .collect()
            } else {
                cl.groups.iter().flatten().cloned().collect()
            };
            for g in groups {
                if let Some(d) = install
                    .tables
                    .disciplines
                    .disciplines
                    .iter()
                    .find(|d| d.group.eq_ignore_ascii_case(&g))
                {
                    let name = d.name.clone();
                    self.learn(install, &name, -1);
                }
            }
            let a = self.actor_mut();
            match cl.name.as_slice() {
                b"ventrue" => {
                    a.base_stats[BLOODRATING] = VENTRUE_BLOOD_RATING;
                    a.stats[BLOODRATING] = VENTRUE_BLOOD_RATING;
                }
                b"giovanni" => {
                    a.base_stats[BLOODRATING] = GIOVANNI_BLOOD_RATING;
                    a.stats[BLOODRATING] = GIOVANNI_BLOOD_RATING;
                    a.flags |= codex.actor_flag("FASTDRINKER");
                }
                _ => {}
            }
        }
        let a = self.actor_mut();
        a.flags |= codex.actor_flag("HUMANITYTRACK");
        a.effects.retain(|e| {
            !matches!(
                e.name.text(),
                b"ef_increasemanaot" | b"ef_increasebloodot" | b"ef_decreasefrenzy"
            )
        });
        match kind {
            ActorType::Vampire | ActorType::Ghoul => {
                self.learn(install, b"feed", 0);
                self.learn(install, b"bloodhealing", 0);
                self.start_effect(install, b"ef_decreasefrenzy");
            }
            ActorType::Human => {
                self.start_effect(install, b"ef_increasemanaot");
                self.start_effect(install, b"ef_increasebloodot");
            }
            ActorType::Monster => {}
        }
        self.actor_mut().word_a = CREATE_WORD;
    }

    fn take_instance(&mut self) -> u32 {
        let n = self.next_instance;
        self.next_instance += 1;
        n
    }

    /// Learns a discipline at `level` as the party rules give one: a new instance
    /// goes in front of the list (the most recently learned first); a level other than −1 also brings the next
    /// discipline of its group (in `game.ndd` order) at −1 when the character has none of that name.
    fn learn(&mut self, install: &Install, name: &[u8], level: i32) {
        let ds = &install.tables.disciplines;
        let Some(d) = ds.get(name) else {
            return;
        };
        let dname = lower(&d.name);
        let group = d.group.clone();
        if let Some(have) = self
            .actor_mut()
            .disciplines
            .iter_mut()
            .find(|x| x.name.text().eq_ignore_ascii_case(&dname))
        {
            have.level = have.level.max(level);
        } else {
            let instance = self.take_instance();
            self.actor_mut().disciplines.insert(
                0,
                Discipline {
                    name: Name32::new(&dname),
                    flags: 0,
                    level,
                    quick_slot: -1,
                    word: 0,
                    instance,
                },
            );
        }
        if level != -1 {
            let pos = ds
                .disciplines
                .iter()
                .position(|x| x.name.eq_ignore_ascii_case(&dname));
            let next = pos.and_then(|p| {
                ds.disciplines[p + 1..]
                    .iter()
                    .find(|x| x.group.eq_ignore_ascii_case(&group))
            });
            if let Some(n) = next {
                let nn = lower(&n.name);
                let known = self
                    .actor()
                    .disciplines
                    .iter()
                    .any(|x| x.name.text().eq_ignore_ascii_case(&nn));
                if !known {
                    self.learn(install, &nn, -1);
                }
            }
        }
    }

    /// Starts an effect by level 0.
    fn start_effect(&mut self, install: &Install, name: &[u8]) {
        let Some(e) = install
            .tables
            .effects
            .effects
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
        else {
            return;
        };
        let value = e.value_at_level(0);
        let ename = lower(&e.name);
        let id = self.take_instance();
        let mut words = [0u32; 10];
        words[1] = EFFECT_NEXT_TICK_WORD;
        words[2] = EFFECT_PULSE.to_bits();
        words[3] = id;
        words[7] = value.to_bits();
        self.actor_mut().effects.push(EffectInstance {
            name: Name32::new(ename),
            words,
            script: None,
        });
    }

    /// The header of the character's file; `clan_display` is the clan's display name (the
    /// string-table text of the clan's name), empty for no clan.
    pub fn header(&self, clan_display: &[u8]) -> NpfHeader {
        NpfHeader {
            character_name: Name32::new(self.name()),
            file_name: Name32::new(&self.file_name),
            clan_display: Name32::new(clan_display),
            total_experience: self.total_experience(),
        }
    }

    /// The character's file, the clan's display name taken from `text`.
    pub fn to_file(&self, text: &mut dyn FnMut(&str) -> Vec<u8>) -> NpfFile {
        let clan = self
            .clan()
            .map(|c| clan_display(c, text))
            .unwrap_or_default();
        // `mp files` §2.2: the actor flag word is written with `THING_AF_TALKTO` and `THING_AF_NEUTRAL` cleared;
        // the character keeps its own values.
        let mut record = self.record.clone();
        if let Part::Player(a, _) = &mut record.part {
            a.flags &= !self.unwritten;
        }
        NpfFile {
            header: self.header(&clan),
            record,
        }
    }

    /// The character of a file that was read, as the original loads it: the disciplines come
    /// back in the reverse of the file order, each a new instance numbered from 1 in that order (`save` §4.2 rev 8;
    /// O: the vector's file, written after a load, numbers them 1 … 6 in file order); a dead character is revived.
    pub fn from_file(install: &Install, file_name: &[u8], file: NpfFile) -> MpCharacter {
        let mut c = MpCharacter {
            file_name: file_name.to_vec(),
            record: file.record,
            next_instance: 1,
            unwritten: unwritten_actor_flags(install),
        };
        let a = c.actor_mut();
        a.disciplines.reverse();
        let n = a.disciplines.len() as u32;
        for (i, d) in a.disciplines.iter_mut().enumerate() {
            d.instance = i as u32 + 1;
        }
        let top_effect = a.effects.iter().map(|e| e.words[3]).max().unwrap_or(0);
        let dead = install.codex.actor_flag("DEAD");
        if dead != 0 && a.flags & dead != 0 {
            a.flags &= !dead;
            a.health = a.max_health;
        }
        c.next_instance = n.max(top_effect) + 1;
        c
    }

    /// The character as it leaves a session, from `live`, the record of its player as the game
    /// held it at the leave (written as a save writes a thing record). Taken from the game: the thing id, the pose
    /// (where it last stood; the home pose is kept), the thing flag word (`THING_FLAG_REMOVE` cleared, §2.2 of
    /// `mp files`), the actor flag word (the dead state cleared by the revival; `THING_AF_TALKTO` and
    /// `THING_AF_NEUTRAL` are kept and cleared only in what is written, §2.2), both experience counters; the stats and
    /// soaks, the disciplines and the inventory when the game changed them (an advancement, items taken or given). Then
    /// the restoration of §6.3: health = maximum health, blood = blood pool, mana = mana pool, frenzy 0, humanity at
    /// least 20, an item in the hand back into the inventory. Everything the game does not hold of a character (clan,
    /// the Create word, the model, the scene, location and sector references −1, the standing effects) stays as the
    /// file had it (VERIFICATION Q2931). `hosted`: the program hosted the game; a client's player is written without
    /// `THING_AF_PARTY` (§6.3, O: a client's file after a game has the actor flag word of Create, the host's has the
    /// party flag).
    pub fn after_game(&mut self, install: &Install, live: &ThingRecord, hosted: bool) {
        let codex = &install.codex;
        let remove = codex.flag("REMOVE");
        // `THING_AF_TALKTO` and `THING_AF_NEUTRAL` are kept here and cleared in what is written (`to_file`).
        let mut cleared = codex.actor_flag("DEAD");
        if !hosted {
            cleared |= codex.actor_flag("PARTY");
        }
        self.record.id = live.id;
        self.record.pose = live.pose;
        self.record.flags = live.flags & !remove;
        let (Some(la), Some(lp)) = (live.actor(), live.player()) else {
            return;
        };
        let (la, lp) = (la.clone(), lp.clone());
        if let Part::Player(_, p) = &mut self.record.part {
            p.experience_available = lp.experience_available;
            p.experience_total = lp.experience_total;
        }
        let a = self.actor_mut();
        a.flags = la.flags & !cleared;
        // The stats an advancement changes; blood, mana and frenzy go and come in play and are restored below.
        let volatile = [stat::BLOOD, stat::MANA, stat::FRENZY].map(|s| s as usize);
        let lasting = |v: &[f32]| -> Vec<f32> {
            v.iter()
                .enumerate()
                .filter(|(i, _)| !volatile.contains(i))
                .map(|(_, &x)| x)
                .collect()
        };
        if lasting(&la.base_stats) != lasting(&a.base_stats) || la.base_soak != a.base_soak {
            a.base_stats = la.base_stats;
            a.stats = la.stats;
            a.base_soak = la.base_soak;
            a.soak = la.soak;
            a.max_health = la.max_health;
        }
        let levels = |d: &[Discipline]| {
            let mut v: Vec<(Vec<u8>, i32)> = d
                .iter()
                .map(|d| (d.name.text().to_ascii_lowercase(), d.level))
                .collect();
            v.sort();
            v
        };
        if levels(&la.disciplines) != levels(&a.disciplines) {
            a.disciplines = la.disciplines.clone();
        }
        let carried = |inv: &Inventory| {
            let mut v: Vec<Vec<u8>> = inv
                .items
                .iter()
                .chain(inv.held.record.as_deref())
                .map(|r| r.template.text().to_ascii_lowercase())
                .collect();
            v.sort();
            v
        };
        if carried(&la.inventory) != carried(&a.inventory) {
            a.inventory = la.inventory.clone();
        }
        // §6.3: an item in the hand goes back into the inventory.
        if let Some(held) = a.inventory.held.record.take() {
            a.inventory.items.push(*held);
            a.inventory.held.id = 0;
        }
        // §6.3: restored as by `ReviveActor(1, 1)`.
        a.health = a.max_health;
        for st in [&mut a.base_stats, &mut a.stats] {
            st[stat::BLOOD as usize] = st[stat::BLOODPOOL as usize];
            st[stat::MANA as usize] = st[stat::MANAPOOL as usize];
            st[stat::FRENZY as usize] = 0.0;
            st[stat::HUMANITY as usize] = st[stat::HUMANITY as usize].max(20.0);
        }
    }

    /// The sheet a join request carries stored over the character the host built from
    /// the template: the 19 base stats (`stats_wire` in the wire order [`WIRE_STAT_ORDER`]; each current value the
    /// base value, blood and mana limited by their pools), the maximum health limited to 50 … 500, the health as sent,
    /// both experience counters as sent.
    pub fn take_join_sheet(
        &mut self,
        stats_wire: &[f32; 19],
        max_health: f32,
        health: f32,
        experience: u32,
        total: u32,
    ) {
        let a = self.actor_mut();
        for (i, &v) in stats_wire.iter().enumerate() {
            a.base_stats[WIRE_STAT_ORDER[i]] = v;
            a.stats[WIRE_STAT_ORDER[i]] = v;
        }
        let st = &mut a.stats;
        st[stat::BLOOD as usize] = st[stat::BLOOD as usize].min(st[stat::BLOODPOOL as usize]);
        st[stat::MANA as usize] = st[stat::MANA as usize].min(st[stat::MANAPOOL as usize]);
        a.max_health = max_health.clamp(50.0, 500.0);
        a.health = health;
        if let Part::Player(_, p) = &mut self.record.part {
            p.experience_available = experience.min(i32::MAX as u32) as i32;
            p.experience_total = total.min(i32::MAX as u32) as i32;
        }
    }

    /// The detail texts with the string-table texts of `text`.
    pub fn details(&self, text: &mut dyn FnMut(&str) -> Vec<u8>) -> Details {
        let kind = self.kind();
        let human = kind == ActorType::Human;
        let na = || "UI_GENERAL_NOTAPPLICABLE";
        let kind_key = match kind {
            ActorType::Vampire => "UI_GENERAL_VAMPIRE",
            ActorType::Ghoul => "UI_GENERAL_GHOUL",
            ActorType::Human => "UI_GENERAL_HUMAN",
            // Q2684 (named default): a monster type has no text of its own; it shows as Kindred.
            ActorType::Monster => "UI_GENERAL_VAMPIRE",
        };
        let clan = if human {
            text(na())
        } else {
            self.clan()
                .map(|c| clan_display(c, text))
                .unwrap_or_default()
        };
        let generation = if human {
            text(na())
        } else {
            let g = self.actor().stats[stat::GENERATION as usize];
            format!("{}", g.trunc() as i64).into_bytes()
        };
        let total = self.total_experience();
        let status = rank::title_key(kind, rank::rank_of(kind, total))
            .map(|k| if k.is_empty() { Vec::new() } else { text(k) })
            .unwrap_or_default();
        Details {
            name: self.name().to_vec(),
            kind: text(kind_key),
            clan,
            generation,
            status,
            experience: total.to_string().into_bytes(),
        }
    }

    /// The join request's fields.
    pub fn join_fields(&self, chronicle_money: Option<u32>) -> JoinFields {
        let a = self.actor();
        let p = self.player();
        JoinFields {
            template: self.template().to_vec(),
            name: self.name().to_vec(),
            clan: self.clan().unwrap_or_default().to_vec(),
            flags: a.flags,
            flags2: a.flags2,
            base_stats_wire: std::array::from_fn(|i| a.base_stats[WIRE_STAT_ORDER[i]]),
            max_health: a.max_health,
            health: a.health,
            money: chronicle_money.unwrap_or(START_MONEY),
            experience: p.experience_available as u32,
            total_experience: p.experience_total as u32,
            actor_type: a.actor_type,
        }
    }

    /// The soak values (base, current) of the record.
    pub fn soaks(&self) -> ([f32; SOAK_COUNT], [f32; SOAK_COUNT]) {
        (self.actor().base_soak, self.actor().soak)
    }
}

/// The written thing flag word: `THING_FLAG_REMOVE` clear; Q2685 (named default): the flags
/// FINALIZED, MODIFIED and EVERMODIFIED are set, as the vector shows (O `0xB0000000`).
fn written_thing_flags(install: &Install, template_flags: u32) -> u32 {
    let c = &install.codex;
    (template_flags | c.flag("FINALIZED") | c.flag("MODIFIED") | c.flag("EVERMODIFIED"))
        & !c.flag("REMOVE")
}

/// The display name of a clan: the string-table text whose key is the
/// clan's name (keys are looked up in upper case, `Tremere` for `tremere`).
pub fn clan_display(clan: &[u8], text: &mut dyn FnMut(&str) -> Vec<u8>) -> Vec<u8> {
    let key = String::from_utf8_lossy(clan).to_ascii_uppercase();
    text(&key)
}

/// The character select's row text `<n>. <character name> (<clan>)`, n from 1.
pub fn row_text(n: usize, header: &NpfHeader) -> Vec<u8> {
    let mut t = format!("{n}. ").into_bytes();
    t.extend_from_slice(header.character_name.text());
    t.extend_from_slice(b" (");
    t.extend_from_slice(header.clan_display.text());
    t.push(b')');
    t
}
