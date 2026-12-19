//! Modifier records and the collection rule: base-template expansion in place, a later
//! id replacing an earlier one in its earlier place, at most 128 collected modifiers.

use vtm_formats::ent::templates::TemplateTable;
use vtm_formats::world::nsd;

/// At most this many modifiers are collected.
pub const MAX_COLLECTED: usize = 128;

/// Base templates nest at most this deep (a guard against a template that names itself; the shipped templates nest
/// far less).
const MAX_DEPTH: usize = 32;

/// Modifier ids.
pub mod id {
    pub const BASE_TEMPLATE: u32 = 0;
    pub const ORIENTATION: u32 = 1;
    pub const POSITION: u32 = 2;
    pub const SECTOR: u32 = 3;
    pub const MODEL: u32 = 4;
    pub const FOLEY: u32 = 6;
    pub const FLAGS: u32 = 7;
    pub const MOTION_SET: u32 = 9;
    pub const CLASS: u32 = 11;
    pub const THING_TYPE: u32 = 16;
    pub const ICON: u32 = 19;
    pub const ITEM_FLAGS: u32 = 21;
    pub const COUNT: u32 = 22;
    pub const CLAN: u32 = 26;
    pub const WIELD_MODEL: u32 = 51;
    pub const HEALTH: u32 = 52;
    pub const AI: u32 = 56;
    pub const HEAD_MODEL: u32 = 57;
    pub const HEAD_MOTION_SET: u32 = 58;
    pub const CHARACTER: u32 = 59;
    pub const MAX_HEALTH: u32 = 60;
    pub const DESCRIPTION: u32 = 82;
    pub const TREASURE: u32 = 92;
    pub const DEFAULT_WEAPON: u32 = 93;
    pub const ACTOR_FLAGS: u32 = 114;
    pub const SKELETON: u32 = 118;
    pub const PARTICLES: u32 = 119;
    pub const ACTOR_KIND: u32 = 138;
    pub const WEAPON_FLAGS: u32 = 238;
    pub const TRAIL_TEMPLATE: u32 = 242;
    /// The decal material of a projectile or explosion template.
    pub const DECAL: u32 = 244;
    pub const TEAM: u32 = 249;
}

/// The stat number k of a stat modifier id.
pub fn stat_of_id(id: u32) -> Option<i32> {
    match id {
        99..=105 => Some(id as i32 - 99),
        106..=109 => Some(id as i32 - 106 + 7),
        142..=147 => Some(id as i32 - 142 + 11),
        31 => Some(17),
        32 => Some(18),
        _ => None,
    }
}

/// One modifier: an id and its 32 payload bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mod {
    pub id: u32,
    pub payload: [u8; 32],
}

fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Mod {
    /// A modifier with a name payload.
    pub fn with_name(id: u32, name: &[u8]) -> Mod {
        let mut payload = [0u8; 32];
        let n = name.len().min(31);
        payload[..n].copy_from_slice(&name[..n]);
        Mod { id, payload }
    }

    /// A modifier with a 32-bit integer payload.
    pub fn with_int(id: u32, v: u32) -> Mod {
        let mut payload = [0u8; 32];
        payload[..4].copy_from_slice(&v.to_le_bytes());
        Mod { id, payload }
    }

    /// A modifier with three reals.
    pub fn with_vec3(id: u32, v: [f32; 3]) -> Mod {
        let mut payload = [0u8; 32];
        for (k, x) in v.iter().enumerate() {
            payload[4 * k..4 * k + 4].copy_from_slice(&x.to_le_bytes());
        }
        Mod { id, payload }
    }

    /// The payload as a name: the bytes before the first NUL.
    pub fn name(&self) -> &[u8] {
        let n = self.payload.iter().position(|&b| b == 0).unwrap_or(32);
        &self.payload[..n]
    }

    /// The payload as a 32-bit integer.
    pub fn int(&self) -> i32 {
        le_u32(&self.payload) as i32
    }

    /// The payload as an unsigned 32-bit word.
    pub fn word(&self) -> u32 {
        le_u32(&self.payload)
    }

    /// The payload as a real.
    pub fn real(&self) -> f32 {
        f32::from_bits(le_u32(&self.payload))
    }

    /// The payload as three reals.
    pub fn vec3(&self) -> [f32; 3] {
        [0, 4, 8].map(|o| f32::from_bits(le_u32(&self.payload[o..])))
    }

    /// The first payload byte.
    pub fn byte(&self) -> u8 {
        self.payload[0]
    }

    /// A scene modifier as a raw modifier. The parser keeps the interpreted lead of the known ids; the residue bytes
    /// after it carry no meaning and are written as zero.
    pub fn from_scene(m: &nsd::Modifier) -> Mod {
        use nsd::ModifierValue as V;
        match &m.value {
            V::BaseTemplate(n) | V::Class(n) | V::Description(n) => Mod::with_name(m.id, n),
            V::Orientation(v) | V::Position(v) => Mod::with_vec3(m.id, *v),
            V::Sector(s) => Mod::with_int(m.id, *s),
            V::Treasure(t) => Mod::with_int(m.id, *t as u32),
            V::Other(b) => {
                let mut payload = [0u8; 32];
                let n = b.len().min(32);
                payload[..n].copy_from_slice(&b[..n]);
                Mod { id: m.id, payload }
            }
        }
    }

    /// A template modifier as a raw modifier.
    pub fn from_template(m: &vtm_formats::ent::templates::Modifier) -> Mod {
        Mod {
            id: m.id,
            payload: m.payload,
        }
    }
}

/// Why a modifier list could not be collected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectError {
    /// An id-0 modifier names a template that does not exist (the thing is not built, §4.1).
    MissingTemplate(Vec<u8>),
}

/// The collected modifiers of a list: id 0 expands, at its place, to the collected modifiers of the named
/// template (recursively); any other id is appended unless already collected, in which case it replaces the earlier
/// one in its earlier place. At most [`MAX_COLLECTED`] modifiers; further new ids are dropped.
pub fn collect(mods: &[Mod], templates: &TemplateTable) -> Result<Vec<Mod>, CollectError> {
    let mut out = Vec::new();
    collect_into(mods, templates, &mut out, 0)?;
    Ok(out)
}

/// The collected modifiers of a template by name.
pub fn collect_template(name: &[u8], templates: &TemplateTable) -> Result<Vec<Mod>, CollectError> {
    collect(&[Mod::with_name(id::BASE_TEMPLATE, name)], templates)
}

fn merge(out: &mut Vec<Mod>, m: Mod) {
    if let Some(slot) = out.iter_mut().find(|o| o.id == m.id) {
        *slot = m;
    } else if out.len() < MAX_COLLECTED {
        out.push(m);
    }
}

fn collect_into(
    mods: &[Mod],
    templates: &TemplateTable,
    out: &mut Vec<Mod>,
    depth: usize,
) -> Result<(), CollectError> {
    for m in mods {
        if m.id != id::BASE_TEMPLATE {
            merge(out, m.clone());
            continue;
        }
        let name = m.name();
        let t = templates
            .get(name)
            .filter(|_| depth < MAX_DEPTH)
            .ok_or_else(|| CollectError::MissingTemplate(name.to_vec()))?;
        let base: Vec<Mod> = t.modifiers.iter().map(Mod::from_template).collect();
        let mut expanded = Vec::new();
        collect_into(&base, templates, &mut expanded, depth + 1)?;
        for e in expanded {
            merge(out, e);
        }
    }
    Ok(())
}

/// The collected modifier with an id (a collected list holds each id at most once).
pub fn find(mods: &[Mod], id: u32) -> Option<&Mod> {
    mods.iter().find(|m| m.id == id)
}
