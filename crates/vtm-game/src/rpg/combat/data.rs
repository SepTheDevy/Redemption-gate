//! Combat data of templates: weapons, projectiles and explosions, read from a thing's collected
//! modifiers.

use crate::world::modifiers::{Mod, find};

fn int(mods: &[Mod], id: u32) -> Option<i32> {
    find(mods, id).map(Mod::int)
}

fn word(mods: &[Mod], id: u32) -> Option<u32> {
    find(mods, id).map(Mod::word)
}

fn real(mods: &[Mod], id: u32) -> Option<f32> {
    find(mods, id).map(Mod::real)
}

fn name(mods: &[Mod], id: u32) -> Option<String> {
    find(mods, id)
        .map(|m| String::from_utf8_lossy(m.name()).into_owned())
        .filter(|n| !n.is_empty())
}

/// Weapon flag bits.
pub mod weapon_flag {
    pub const RANGED: u32 = 0x1;
    pub const AIMED: u32 = 0x4;
    pub const STAKING: u32 = 0x8;
    pub const SILVER: u32 = 0x10;
    pub const CONSUMED: u32 = 0x20;
    pub const BEHEAD: u32 = 0x40;
    pub const ALTERNATE: u32 = 0x80;
    pub const MODE2_ALTERNATE: u32 = 0x100;
    pub const TRAIL: u32 = 0x200;
    pub const GRAB_THROW: u32 = 0x1000;
    pub const PER_ACTOR_MODEL: u32 = 0x4000;
    pub const NO_STRENGTH: u32 = 0x10000;
}

/// Modifier ids of weapon templates: (mode 1, mode 2).
mod wid {
    pub const FLAGS_BOTH: u32 = 39;
    pub const FLAGS: (u32, u32) = (238, 239);
    pub const CLASS: u32 = 40;
    pub const ATTACK_TYPE: (u32, u32) = (41, 226);
    pub const DEFENCE_CLASS: u32 = 42;
    pub const DAMAGE: (u32, u32) = (43, 44);
    pub const DAMAGE_TYPE: (u32, u32) = (131, 132);
    pub const STRIKE: (u32, u32) = (45, 46);
    pub const RELOAD: (u32, u32) = (47, 162);
    pub const MIN_DISTANCE: (u32, u32) = (48, 164);
    pub const MAX_DISTANCE: (u32, u32) = (49, 165);
    pub const ACCURACY: (u32, u32) = (236, 237);
    pub const PROJECTILE: (u32, u32) = (50, 163);
    pub const MUZZLE: (u32, u32) = (133, 134);
    pub const AMMO_TYPE: (u32, u32) = (158, 159);
    pub const MAGAZINE: (u32, u32) = (160, 161);
    pub const AMMO_USE: (u32, u32) = (227, 228);
    pub const FIRE_POSITION: u32 = 95;
    pub const THROW_TYPE: u32 = 245;
    pub const THROW_DISTANCE: u32 = 247;
    pub const THROW_CHANCE: u32 = 248;
    /// The mode-2 ids whose presence makes a second mode.
    pub const MODE2: [u32; 14] = [
        44, 46, 132, 134, 159, 161, 162, 163, 164, 165, 226, 228, 237, 239,
    ];
}

/// One attack mode of a weapon.
#[derive(Clone, Debug, PartialEq)]
pub struct AttackMode {
    /// Attack motion = motion key 65 + this value.
    pub attack_type: u32,
    pub damage: i32,
    pub damage_type: u32,
    /// Seconds the attack clip lasts.
    pub strike_time: f32,
    /// Milliseconds: ⌊1000 · the template's seconds⌋.
    pub reload_ms: i32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub accuracy: f32,
    pub projectile: Option<String>,
    pub muzzle_flash: Option<String>,
    pub ammo_type: u32,
    pub magazine: i32,
    pub ammo_per_shot: i32,
    /// The mode's flags: id 39 | its own id (238 / 239), mode 2 also 0x80 when id 39 has 0x100.
    pub flags: u32,
}

impl AttackMode {
    pub fn is_ranged(&self) -> bool {
        self.flags & weapon_flag::RANGED != 0
    }

    pub fn has(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }
}

/// The grab-throw data of a weapon as used: the template's values limited when the modifier is applied
/// (rev 4; `weapons.tsv` lists these values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrabThrow {
    /// 0 … 3.
    pub kind: i32,
    /// Units in front of the thrower (a distance that is not above 0 becomes 0).
    pub distance: f32,
    /// [0, 1] (a chance that is not a number counts as 0).
    pub chance: f32,
}

impl GrabThrow {
    /// The values as used: the type limited to 0 … 3, a distance that is not above 0 becomes 0, the
    /// chance limited to [0, 1] with a chance that is not a number counting as 0.
    pub fn limited(kind: i32, distance: f32, chance: f32) -> GrabThrow {
        GrabThrow {
            kind: kind.clamp(0, 3),
            distance: if distance > 0.0 { distance } else { 0.0 },
            chance: if chance.is_nan() {
                0.0
            } else {
                chance.clamp(0.0, 1.0)
            },
        }
    }
}

/// The combat data of a weapon template.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponData {
    pub modes: [AttackMode; 2],
    /// 2 when the template has any mode-2 id, else 1.
    pub mode_count: usize,
    /// Weapon class (idle, walk, hurt motion group).
    pub class: u32,
    pub defence_class: u32,
    /// Fire position in the weapon's axes (id 95).
    pub fire_position: [f32; 3],
    pub has_fire_position: bool,
    pub grab_throw: GrabThrow,
    /// Whether any of the grab-throw ids is present (`weapons.tsv` leaves the three cells empty otherwise).
    pub has_grab_throw: bool,
    /// Whether id 226 (mode-2 attack type) is present.
    pub has_attack2: bool,
    /// The flags of id 39.
    pub flags_both: u32,
    /// The flags of id 238 alone (the first mode's own word; `hud` rev 6 §13.5, the offer form).
    pub flags_first_own: u32,
    /// The first mode's magazine size as the template gives it (id 160; `None` when absent).
    pub magazine_given: Option<i32>,
}

impl WeaponData {
    /// The weapon data of a collected modifier list, with the stated defaults.
    pub fn from_mods(mods: &[Mod]) -> WeaponData {
        let both = word(mods, wid::FLAGS_BOTH).unwrap_or(0);
        let mode = |m: usize| {
            let pick = |ids: (u32, u32)| if m == 0 { ids.0 } else { ids.1 };
            let own = word(mods, pick(wid::FLAGS)).unwrap_or(0);
            let mut flags = both | own;
            if m == 1 && both & weapon_flag::MODE2_ALTERNATE != 0 {
                flags |= weapon_flag::ALTERNATE;
            }
            let reload = real(mods, pick(wid::RELOAD)).unwrap_or(0.0);
            AttackMode {
                attack_type: word(mods, pick(wid::ATTACK_TYPE)).unwrap_or(0),
                damage: int(mods, pick(wid::DAMAGE)).unwrap_or(0),
                damage_type: word(mods, pick(wid::DAMAGE_TYPE)).unwrap_or(0),
                strike_time: real(mods, pick(wid::STRIKE)).unwrap_or(0.0),
                reload_ms: (1000.0 * f64::from(reload)).floor() as i32,
                min_distance: real(mods, pick(wid::MIN_DISTANCE)).unwrap_or(20.0),
                max_distance: real(mods, pick(wid::MAX_DISTANCE)).unwrap_or(50.0),
                accuracy: real(mods, pick(wid::ACCURACY)).unwrap_or(0.0),
                projectile: name(mods, pick(wid::PROJECTILE)),
                muzzle_flash: name(mods, pick(wid::MUZZLE)),
                ammo_type: word(mods, pick(wid::AMMO_TYPE)).unwrap_or(0),
                magazine: int(mods, pick(wid::MAGAZINE)).unwrap_or(20),
                ammo_per_shot: int(mods, pick(wid::AMMO_USE)).unwrap_or(1),
                flags,
            }
        };
        let fire = find(mods, wid::FIRE_POSITION).map(Mod::vec3);
        let throw_ids = [wid::THROW_TYPE, wid::THROW_DISTANCE, wid::THROW_CHANCE];
        WeaponData {
            modes: [mode(0), mode(1)],
            mode_count: if wid::MODE2.iter().any(|&i| find(mods, i).is_some()) {
                2
            } else {
                1
            },
            class: word(mods, wid::CLASS).unwrap_or(1),
            defence_class: word(mods, wid::DEFENCE_CLASS).unwrap_or(6),
            fire_position: fire.unwrap_or([0.0; 3]),
            has_fire_position: fire.is_some(),
            grab_throw: GrabThrow::limited(
                int(mods, wid::THROW_TYPE).unwrap_or(0),
                real(mods, wid::THROW_DISTANCE).unwrap_or(200.0),
                real(mods, wid::THROW_CHANCE).unwrap_or(0.5),
            ),
            has_grab_throw: throw_ids.iter().any(|&i| find(mods, i).is_some()),
            has_attack2: find(mods, wid::ATTACK_TYPE.1).is_some(),
            flags_both: both,
            flags_first_own: word(mods, wid::FLAGS.0).unwrap_or(0),
            magazine_given: int(mods, wid::MAGAZINE.0),
        }
    }

    /// The mode a request selects: a mode below the mode count becomes current, any other keeps `current`.
    pub fn select_mode(&self, current: usize, requested: i32) -> usize {
        match usize::try_from(requested) {
            Ok(m) if m < self.mode_count => m,
            _ => current,
        }
    }
}

/// `PROJ_*` flags.
pub mod proj_flag {
    pub const EXPLODE_ONTIMER: u32 = 1;
    pub const EXPLODE_ONTHING: u32 = 2;
    pub const EXPLODE_ONWALL: u32 = 4;
    pub const EXPLODE_ONFLOOR: u32 = 8;
    pub const EXPLODE_ONDAMAGE: u32 = 16;
    pub const INSTANT_FIRE: u32 = 32;
    pub const SILVER: u32 = 64;
    pub const STAKING: u32 = 128;
    pub const CANDODGE: u32 = 256;
    pub const BULLET: u32 = 512;
}

/// The combat and physics data of a projectile template.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectileData {
    /// Expires this many ms after creation (id 83).
    pub timer_ms: Option<i32>,
    pub flags: u32,
    pub damage: i32,
    pub damage_type: u32,
    pub explosion: Option<String>,
    /// Sweep range of an instant-fire projectile (id 136, ≥ 0, default 100).
    pub sweep_range: f32,
    pub decal: Option<String>,
    pub move_kind: Option<i32>,
    pub physics_flags: u32,
    pub velocity: [f32; 3],
    pub rotation_velocity: [f32; 3],
    /// Gravity (id 243) when the template sets it (default 200 for the physics step).
    pub gravity: Option<f32>,
    pub restitution: f32,
    pub shape: Option<i32>,
    pub radius: Option<f32>,
    pub height: Option<f32>,
    pub foley: Option<String>,
}

impl ProjectileData {
    pub fn from_mods(mods: &[Mod]) -> ProjectileData {
        ProjectileData {
            timer_ms: int(mods, 83),
            flags: word(mods, 84).unwrap_or(0),
            damage: int(mods, 85).unwrap_or(10),
            damage_type: word(mods, 86).unwrap_or(0),
            explosion: name(mods, 128),
            sweep_range: real(mods, 136).unwrap_or(100.0).max(0.0),
            decal: name(mods, 244),
            move_kind: int(mods, 78),
            physics_flags: word(mods, 87).unwrap_or(0),
            velocity: find(mods, 88).map_or([0.0; 3], Mod::vec3),
            rotation_velocity: find(mods, 89).map_or([0.0; 3], Mod::vec3),
            gravity: real(mods, 243),
            restitution: real(mods, 232).unwrap_or(1.0),
            shape: int(mods, 12),
            radius: real(mods, 13),
            height: real(mods, 14),
            foley: name(mods, 6),
        }
    }

    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

/// Explosion flag bits (id 130): things exempt from the area damage, and bit 128.
pub mod blast_flag {
    pub const OWNER: u32 = 1;
    pub const FRIENDS: u32 = 2;
    pub const PLAYERS: u32 = 4;
    pub const ACTORS: u32 = 8;
    pub const CONTAINERS: u32 = 16;
    pub const PROJECTILES: u32 = 32;
    pub const PROPS: u32 = 64;
    /// The explosion takes the world axes when it comes alive; it exempts nothing from the damage.
    pub const WORLD_AXES: u32 = 128;
}

/// The data of an explosion template.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionData {
    /// The `.nex` script (id 129).
    pub script: Option<String>,
    /// Exemption flags (id 130).
    pub flags: u32,
    /// Decal material (id 244).
    pub decal: Option<String>,
    pub foley: Option<String>,
}

impl ExplosionData {
    pub fn from_mods(mods: &[Mod]) -> ExplosionData {
        ExplosionData {
            script: name(mods, 129),
            flags: word(mods, 130).unwrap_or(0),
            decal: name(mods, 244),
            foley: name(mods, 6),
        }
    }
}

/// Actor data of a template that combat reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorCombatData {
    /// Material sound type (id 110, default 0).
    pub material: i32,
    /// Actor flags word (id 114); bit 0x8000000 = cannot gib.
    pub actor_flags: u32,
    /// Gib class (id 246).
    pub gib_variant: Option<i32>,
    /// Drop template (id 115).
    pub drop: Option<String>,
    /// Treasure class (id 92).
    pub treasure: Option<i32>,
    /// XP value (id 53, default 100).
    pub xp: i32,
    /// Skeleton number (id 118).
    pub skeleton: Option<i32>,
}

/// Bit 0x8000000 of the actor flags word: the actor never gibs.
pub const NO_GIB_BIT: u32 = 0x800_0000;

impl ActorCombatData {
    pub fn from_mods(mods: &[Mod]) -> ActorCombatData {
        ActorCombatData {
            material: int(mods, 110).unwrap_or(0),
            actor_flags: word(mods, 114).unwrap_or(0),
            gib_variant: int(mods, 246),
            drop: name(mods, 115),
            treasure: int(mods, 92),
            xp: int(mods, 53).unwrap_or(100),
            skeleton: int(mods, 118),
        }
    }
}
