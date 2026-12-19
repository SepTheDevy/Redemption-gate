//! A minimal local stand-in for the world's thing type, holding only what movement reads and writes, and small
//! vector helpers.
//!
//! The world module (`crate::world`) owns the real thing and sector types; until it is merged the
//! movement code builds against this stub. Fields map one to one to the modifier ids of movement §2 and to the thing
//! flags movement reads; the world module is expected to fill a [`MoveThing`] per thing (or to implement the
//! same fields) when the two are joined.

pub type Vec3 = [f64; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, k: f64) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn len(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

pub fn dist(a: Vec3, b: Vec3) -> f64 {
    len(sub(a, b))
}

/// Horizontal distance (movement §1).
pub fn hdist(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// The unit vector of a (the zero vector stays zero).
pub fn norm(a: Vec3) -> Vec3 {
    let l = len(a);
    if l == 0.0 { a } else { scale(a, 1.0 / l) }
}

/// Index of a thing in the movement simulation.
pub type ThingId = usize;

/// Thing types (Codex `THING_TYPE_*`, load §4.2) as far as movement distinguishes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThingType {
    Actor,
    Player,
    Item,
    Prop,
    Region,
    Weapon,
    Armor,
    Container,
    Projectile,
    Explosion,
    /// The type "none" of movement §4.2 (takes part in collision).
    None,
    /// A type code load §4.2 does not name (its Codex constant is not in the approved specs); never blocks.
    Other(i32),
}

impl ThingType {
    /// The type of a template's modifier id 16 (load §4.2, §5: 0 actor, 1 item, 2 prop, 3 region, 5 weapon,
    /// 6 armor, 7 player, 8 container). The codes of projectiles, explosions and "none" are not in the approved
    /// specs: other values give [`ThingType::Other`].
    pub fn from_code(code: i32) -> ThingType {
        match code {
            0 => ThingType::Actor,
            1 => ThingType::Item,
            2 => ThingType::Prop,
            3 => ThingType::Region,
            5 => ThingType::Weapon,
            6 => ThingType::Armor,
            7 => ThingType::Player,
            8 => ThingType::Container,
            c => ThingType::Other(c),
        }
    }

    /// Movement §4.2: types that can block a walker.
    pub fn blocks_walkers(self) -> bool {
        matches!(
            self,
            ThingType::Actor
                | ThingType::Player
                | ThingType::Prop
                | ThingType::Region
                | ThingType::Container
                | ThingType::None
        )
    }

    /// Actor or player (the 300 ms pause of movement §4.3).
    pub fn is_actor_like(self) -> bool {
        matches!(self, ThingType::Actor | ThingType::Player)
    }
}

/// Modifier 78 (movement §2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveKind {
    #[default]
    None,
    Walker,
    Tracker,
    Physics,
}

impl MoveKind {
    /// The modifier value; other values are rejected (`None` here: the modifier has no effect).
    pub fn from_code(code: i32) -> Option<MoveKind> {
        Some(match code {
            0 => MoveKind::None,
            1 => MoveKind::Walker,
            2 => MoveKind::Tracker,
            3 => MoveKind::Physics,
            _ => return None,
        })
    }
}

/// Modifier 12 (movement §2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShapeKind {
    #[default]
    None,
    Sphere,
    Cylinder,
    Box,
}

impl ShapeKind {
    /// The modifier value; values outside 0..3 are rejected.
    pub fn from_code(code: i32) -> Option<ShapeKind> {
        Some(match code {
            0 => ShapeKind::None,
            1 => ShapeKind::Sphere,
            2 => ShapeKind::Cylinder,
            3 => ShapeKind::Box,
            _ => return None,
        })
    }
}

/// A track frame (nsd §5.2): Euler angles and position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrackFrame {
    pub angles: Vec3,
    pub pos: Vec3,
}

/// Physics data (movement §2 ids 87..89, 232, 243).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    pub gravity_applies: bool,
    pub frozen: bool,
    /// The other bits of modifier 87 (kept for `CodexThing.GetPhysicsFlags`; bit 2 is set in `phystest`, its
    /// meaning is not in the approved specs).
    pub other_flags: u32,
    pub velocity: Vec3,
    pub rot_velocity: Vec3,
    pub gravity: f64,
    pub restitution: f64,
}

impl Default for Physics {
    fn default() -> Physics {
        Physics {
            gravity_applies: false,
            frozen: false,
            other_flags: 0,
            velocity: [0.0; 3],
            rot_velocity: [0.0; 3],
            gravity: 200.0,
            restitution: 1.0,
        }
    }
}

impl Physics {
    /// Modifier 87 (bit 0 gravity, bit 3 frozen).
    pub fn set_flags(&mut self, flags: u32) {
        self.gravity_applies = flags & 1 != 0;
        self.frozen = flags & 8 != 0;
        self.other_flags = flags & !9;
    }

    /// `CodexThing.GetPhysicsFlags`.
    pub fn flags(&self) -> u32 {
        u32::from(self.gravity_applies) | (u32::from(self.frozen) << 3) | self.other_flags
    }
}

/// What movement knows of a thing.
#[derive(Clone, Debug)]
pub struct MoveThing {
    pub ttype: ThingType,
    pub pos: Vec3,
    /// Facing yaw in degrees (movement §1: atan2(dy, dx) − 90°, in [0, 360)).
    pub yaw: f64,
    /// Euler angles of a tracker or physics thing (degrees; trackers interpolate them, movement §7).
    pub angles: Vec3,
    /// The thing's sector (`.nil` index), `None` when in no sector.
    pub sector: Option<u32>,
    /// The standing polygon (movement §9.2).
    pub standing: Option<super::super::path::PolyRef>,
    pub move_kind: MoveKind,
    pub shape: ShapeKind,
    pub radius: f64,
    pub height: f64,
    /// The model's bounding box in the thing's own axes (shape 3): min and max corners.
    pub bbox: Option<(Vec3, Vec3)>,
    /// The thing's own axes (rows of its rotation; r0, r1, r2) for the box tests; the engine writes them again whenever
    /// it writes the thing's rotation back from the movement state (a turned tracker's box turns with it, `movement`
    /// §2).
    pub axes: [Vec3; 3],
    pub walk_speed: f64,
    pub run_speed: f64,
    /// Movement-speed factor of an active effect of type 17 (1 normally, movement §3.1).
    pub speed_factor: f64,
    /// `THING_FLAG_DISABLECOLLIDE`.
    pub disable_collide: bool,
    /// `THING_FLAG_NOBLOCK`: found by the overlap test but never blocks a walker (movement §4.2).
    pub no_block: bool,
    /// `THING_FLAG_CAMERABLOCK`: a prop that stops the follow camera's sweep (movement §5.4).
    pub camera_block: bool,
    /// `THING_FLAG_NOREGIONTRIGGER`.
    pub no_region_trigger: bool,
    /// `THING_AF_DEAD`.
    pub dead: bool,
    pub health: f64,
    pub physics: Physics,
    pub track: Vec<TrackFrame>,
    /// A physics thing whose steps another system makes (a flying projectile, `combat` §6.3): the frame skips it.
    pub driven: bool,
}

impl Default for MoveThing {
    fn default() -> MoveThing {
        MoveThing {
            ttype: ThingType::Prop,
            pos: [0.0; 3],
            yaw: 0.0,
            angles: [0.0; 3],
            sector: None,
            standing: None,
            move_kind: MoveKind::None,
            shape: ShapeKind::None,
            radius: 0.0,
            height: 0.0,
            bbox: None,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            walk_speed: 0.0,
            run_speed: 0.0,
            speed_factor: 1.0,
            disable_collide: false,
            no_block: false,
            camera_block: false,
            no_region_trigger: false,
            dead: false,
            health: 100.0,
            physics: Physics::default(),
            track: Vec::new(),
            driven: false,
        }
    }
}

impl MoveThing {
    /// The radius used by the path search, sidestep and pushes: 0 for collision shape 0.
    pub fn path_radius(&self) -> f64 {
        if self.shape == ShapeKind::None {
            0.0
        } else {
            self.radius
        }
    }

    /// The ray of the standing polygon search for this thing's shape (movement §9.2).
    pub fn ray_shape(&self) -> super::super::path::RayShape {
        use super::super::path::RayShape;
        match self.shape {
            ShapeKind::Sphere => RayShape::Sphere(self.radius),
            ShapeKind::Box => RayShape::Box(self.bbox.map_or(0.0, |(lo, _)| lo[2])),
            _ => RayShape::Plain,
        }
    }

    /// Applies one template or scene modifier of movement §2 (later modifiers replace earlier ones). Returns false
    /// when the modifier is rejected or not a movement id. `payload` is the modifier's 32 payload bytes.
    pub fn apply_modifier(&mut self, id: u32, payload: &[u8; 32]) -> bool {
        let i = |k: usize| {
            i32::from_le_bytes([payload[k], payload[k + 1], payload[k + 2], payload[k + 3]])
        };
        let f = |k: usize| {
            f64::from(f32::from_le_bytes([
                payload[k],
                payload[k + 1],
                payload[k + 2],
                payload[k + 3],
            ]))
        };
        let v = || [f(0), f(4), f(8)];
        match id {
            78 => match MoveKind::from_code(i(0)) {
                Some(k) => self.move_kind = k,
                None => return false,
            },
            12 => match ShapeKind::from_code(i(0)) {
                Some(s) => self.shape = s,
                None => return false,
            },
            13 if f(0) >= 0.0 => self.radius = f(0),
            14 if f(0) >= 0.0 => self.height = f(0),
            54 => self.walk_speed = f(0),
            55 => self.run_speed = f(0),
            16 => self.ttype = ThingType::from_code(i(0)),
            87 | 88 | 89 | 243 | 232 if self.move_kind != MoveKind::Physics => return false,
            87 => self.physics.set_flags(i(0) as u32),
            88 => self.physics.velocity = v(),
            89 => self.physics.rot_velocity = v(),
            243 => self.physics.gravity = f(0),
            232 => self.physics.restitution = f(0),
            _ => return false,
        }
        true
    }
}
