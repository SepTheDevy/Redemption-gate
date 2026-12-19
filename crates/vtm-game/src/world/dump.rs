//! The `level_loaded` neutral-dump view of a world.
//!
//! Without scripts, movement, animation and running effects the records show the state the start produces before
//! the 30 frames of play: positions and flags as loaded, the start effects, the base stats.

use std::collections::BTreeMap;

use vtm_trace::dump::{
    Category, Checkpoint, Effect, Money, Ori, Party, Profile, Stats, Thing as DumpThing, ThingKey,
};

use super::World;
use super::codex::Codex;
use super::thing::{Key, Thing};

/// The thing flag whose name the dump leaves out.
pub const UNREPORTED_FLAGS: [&str; 1] = ["THING_FLAG_NOBLOCK"];

fn category_of(name: &str) -> Option<Category> {
    use Category::*;
    Some(match name {
        "actor" => Actor,
        "armor" => Armor,
        "container" => Container,
        "explosion" => Explosion,
        "item" => Item,
        "player" => Player,
        "projectile" => Projectile,
        "prop" => Prop,
        "region" => Region,
        "weapon" => Weapon,
        _ => return None,
    })
}

/// The dump key of a thing.
pub fn key_of(k: &Key) -> ThingKey {
    ThingKey(k.text())
}

fn stats_of(t: &Thing, codex: &Codex) -> Stats {
    let mut by_name: BTreeMap<String, f64> = BTreeMap::new();
    for (k, &v) in t.stats.iter().enumerate() {
        if let Some(n) = codex.stat_name(k as i32) {
            by_name.insert(n, f64::from(v));
        }
    }
    let g = |n: &str| by_name.get(n).copied().unwrap_or(0.0);
    Stats {
        strength: g("strength"),
        dexterity: g("dexterity"),
        stamina: g("stamina"),
        perception: g("perception"),
        intelligence: g("intelligence"),
        wits: g("wits"),
        bloodpool: g("bloodpool"),
        blood: g("blood"),
        humanity: g("humanity"),
        charisma: g("charisma"),
        manipulation: g("manipulation"),
        appearance: g("appearance"),
        frenzy: g("frenzy"),
        faith: g("faith"),
        generation: g("generation"),
        frenzyrating: g("frenzyrating"),
        bloodrating: g("bloodrating"),
        manapool: g("manapool"),
        mana: g("mana"),
    }
}

impl World {
    /// The `thing` record of one thing, or `None` for a thing whose type has no dump category.
    pub fn dump_thing(&self, ti: usize, codex: &Codex) -> Option<DumpThing> {
        let t = &self.things[ti];
        let cat = category_of(&t.category(codex))?;
        let [pitch, roll, yaw] = t.reported_orientation();
        let living = t.is_living(codex);
        let itemish = t.is_itemish(codex);
        let player = matches!(t.key, Key::Player(_));
        let character = if player {
            self.character.as_ref()
        } else {
            None
        };
        Some(DumpThing {
            cp: None,
            key: key_of(&t.key),
            cat,
            tmpl: t.tmpl.clone(),
            born: t.born,
            pos: t.position.map(f64::from),
            ori: Ori { pitch, roll, yaw },
            sector: t.sector.map(|s| s as u32),
            tflags: codex.thing_flag.bit_names(t.flags, &UNREPORTED_FLAGS),
            anim: None,
            hp: living.then_some(f64::from(t.health)),
            hp_max: living.then_some(f64::from(t.max_health)),
            stats: living.then(|| stats_of(t, codex)),
            team: living.then(|| {
                codex
                    .team_name(t.team)
                    .unwrap_or_else(|| t.team.to_string())
            }),
            aflags: living.then(|| codex.actor_flag.bit_names(t.actor_flags, &[])),
            effects: living.then(|| {
                t.effects
                    .iter()
                    .map(|(name, level)| Effect {
                        name: name.clone(),
                        level: i64::from(*level),
                    })
                    .collect()
            }),
            disc: living.then(|| {
                character
                    .map(|c| {
                        c.disciplines
                            .iter()
                            .filter(|d| d.known && d.level > 0)
                            .map(|d| {
                                (
                                    String::from_utf8_lossy(&d.name).to_ascii_lowercase(),
                                    i64::from(d.level),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }),
            inv: (living || cat == Category::Container).then(Vec::new),
            name: character.map(|c| String::from_utf8_lossy(&c.name).into_owned()),
            xp: character.map(|c| i64::from(c.total_experience.unwrap_or(0))),
            count: itemish.then(|| t.count.max(0) as u64),
            iflags: itemish.then(|| codex.item_flag.bit_names(t.item_flags, &[])),
        })
    }

    /// Every `thing` record, in key order.
    pub fn dump_things(&self, codex: &Codex) -> Vec<DumpThing> {
        let mut v: Vec<DumpThing> = (0..self.things.len())
            .filter_map(|i| self.dump_thing(i, codex))
            .collect();
        for t in &mut v {
            t.canonicalise();
        }
        v.sort_by(|a, b| a.key.cmp(&b.key));
        v
    }

    /// The `checkpoint` record of a direct level start (`chronicle` null).
    pub fn dump_checkpoint(
        &self,
        cp: &str,
        t: u64,
        lt: u64,
        game_ms: u64,
        codex: &Codex,
    ) -> Checkpoint {
        let mut counts: BTreeMap<Category, u64> = BTreeMap::new();
        for th in &self.things {
            if let Some(c) = category_of(&th.category(codex)) {
                *counts.entry(c).or_default() += 1;
            }
        }
        Checkpoint {
            cp: cp.to_string(),
            t,
            lt: Some(lt),
            game_ms,
            chronicle: None,
            level: Some(self.level_stem.clone()),
            scene: self.scene_stem.clone(),
            profile: Profile::Exact,
            end: false,
            counts,
        }
    }

    /// The `party` record.
    pub fn dump_party(&self, cp: &str) -> Party {
        let mut slots: [Option<ThingKey>; 4] = Default::default();
        for (slot, &ti) in self.party.iter().take(4).enumerate() {
            slots[slot] = Some(key_of(&self.things[ti].key));
        }
        Party {
            cp: cp.to_string(),
            slots,
            members: Vec::new(),
        }
    }

    /// The `money` record.
    pub fn dump_money(&self, cp: &str) -> Money {
        Money {
            cp: cp.to_string(),
            gold: self.gold,
        }
    }
}
