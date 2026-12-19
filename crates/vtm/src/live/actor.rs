//! The services behind the `CodexActor` natives over the live state (`vtm_game::services::actor`,
//! `natives actor`). Systems of M6 (combat, AI, disciplines, items) keep only the state the natives
//! read back here.

use std::collections::HashMap;
use std::rc::Rc;

use vtm_game::services::actor::*;
use vtm_script::bridge::Guid;

use super::Handle;

/// One active effect.
#[derive(Clone, Debug)]
pub struct Effect {
    pub id: i32,
    pub name: String,
    pub level: i32,
    pub value: f32,
    pub expiry_ms: i64,
    pub iparam: i32,
    pub fparam: f32,
}

/// Actor-record values the world layer does not keep.
#[derive(Clone, Debug, Default)]
pub struct ActorExt {
    pub flags2: Option<i32>,
    pub ori_team: Option<i32>,
    /// The XP value as set by `SetActorXPValue` (`None`: the template's, data id 53, default 100).
    pub xp_value: Option<i32>,
    pub base: Option<[f32; 19]>,
    pub soak: [f32; 10],
    pub soak_base: [f32; 10],
    /// Whether `soak` and `soak_base` hold the actor's values: filled from the template's (`Thing::soaks`) at their
    /// first use, or by a save's restore.
    pub soak_set: bool,
    pub ai_target: Guid,
    pub ai_locked: bool,
    /// The clan as set by `SetActorClan` (`None`: the clan the actor was made with, §5).
    pub clan: Option<Option<Vec<u8>>>,
    /// The aura as set (`None`: the value it was made with, data id 27, §5).
    pub aura: Option<i32>,
    /// The actor's own aura text (`SetActorAura`).
    pub aura_text: Option<String>,
    pub weapon_override: bool,
    /// The actor's spoken line.
    pub spoken: SpokenLine,
}

/// An actor's or player's spoken line: one end time on the game
/// clock (ms), 0 when the actor is made. A start of a spoken line (a foley sound with the `voice` flag on the actor, a
/// conversation line it speaks with a sound, `PlayVoice` for it, a `CodexSound` start on it with flag 0x100) sets it to
/// the start's game time + the sound's duration; nothing else changes it (a sound stopped earlier leaves it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpokenLine {
    pub end_ms: i64,
}

impl SpokenLine {
    /// The line "is playing" (the "can bark" test) while the game time is not past the end time.
    pub fn playing(self, now_ms: i64) -> bool {
        now_ms <= self.end_ms
    }

    /// A further foley `voice` sound or flag-0x100 `CodexSound` start on the actor does not start while the game time
    /// is before the end time; at the end time itself it starts.
    pub fn refuses_voice(self, now_ms: i64) -> bool {
        now_ms < self.end_ms
    }

    /// A spoken line of `duration_ms` starts at game time `now_ms`.
    pub fn start(&mut self, now_ms: i64, duration_ms: u64) {
        self.end_ms = now_ms + i64::try_from(duration_ms).unwrap_or(i64::MAX / 2);
    }
}

/// The screens that leave the game mode and its paused form (lower-case pane stems; `natives actor` rev 15 §4.3
/// "play or map mode", `load` rev 17 §10, Q408): the main menu and the loading screen (videos run no game
/// update). The in-game save and load screens keep the game mode; the options hub and its pages, the map, the trade
/// and the advancement screen are the paused form.
const MENU_SCREENS: [&str; 2] = ["mainmenu", "loadscreen"];

/// `Codex.ACTOR_SHAPESHIFT_*`.
pub mod shapeshift {
    /// Keep the own weapon.
    pub const NOWEAPON: i32 = 1;
    /// Keep the head.
    pub const NOHEAD: i32 = 2;
    /// Keep the foley set.
    pub const NOFOLEY: i32 = 4;
    /// No weapon at all.
    pub const WEAPONLESS: i32 = 8;
}

/// What a shape change replaces: the parts the template defines, as the flags allow. Names as the template
/// gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapePlan {
    pub model: Option<Vec<u8>>,
    pub motion_set: Option<Vec<u8>>,
    pub foley: Option<Vec<u8>>,
    pub weapon: WeaponPlan,
    /// A player's head model, replaced on its own (the head motions stay the own head's).
    pub head_model: Option<Vec<u8>>,
    /// A player's head motion set, replaced on its own (the head model stays the own head's).
    pub head_set: Option<Vec<u8>>,
}

/// The weapon during a shape change.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum WeaponPlan {
    /// The own weapon stays (`NOWEAPON`, or a template without a weapon).
    #[default]
    Own,
    /// No weapon at all (`WEAPONLESS`).
    None,
    /// The template's weapon (its default weapon, `load` §4.4 id 93).
    Template(Vec<u8>),
}

impl ShapePlan {
    /// The plan of a template's collected modifiers for an actor (`player`: the receiver is a player character).
    pub fn of(mods: &[vtm_game::world::modifiers::Mod], flags: i32, player: bool) -> ShapePlan {
        use vtm_game::world::modifiers::{find, id};
        let name = |k: u32| {
            find(mods, k)
                .map(|m| m.name().to_vec())
                .filter(|n| !n.is_empty())
        };
        let weapon = if flags & shapeshift::WEAPONLESS != 0 {
            WeaponPlan::None
        } else if flags & shapeshift::NOWEAPON != 0 {
            WeaponPlan::Own
        } else {
            name(id::DEFAULT_WEAPON).map_or(WeaponPlan::Own, WeaponPlan::Template)
        };
        // §7.4 lists the head model and the head motions as two parts: each the template defines replaces the own one.
        let head = |k: u32| name(k).filter(|_| player && flags & shapeshift::NOHEAD == 0);
        ShapePlan {
            model: name(id::MODEL),
            motion_set: name(id::MOTION_SET),
            foley: name(id::FOLEY).filter(|_| flags & shapeshift::NOFOLEY == 0),
            weapon,
            head_model: head(id::HEAD_MODEL),
            head_set: head(id::HEAD_MOTION_SET),
        }
    }
}

/// The file of the no-item armour variant `name` of a model: the model's base name, `_`,
/// `name`, `.nod` (`christof.nod`, `Chain` → `christof_Chain.nod`).
pub fn armour_variant(model: &[u8], name: &str) -> Vec<u8> {
    let mut file = vtm_formats::archive::ext::strip(model);
    file.push(b'_');
    file.extend_from_slice(name.as_bytes());
    file.extend_from_slice(b".nod");
    file
}

/// The result of `PlayActorFoleyMode` for an actor with a foley set: the voice tag, or 1 (nonzero, I) when the
/// set has no sound for the event.
pub fn foley_result(tag: i32) -> i32 {
    if tag == 0 { 1 } else { tag }
}

/// The parts an actor's shape change replaced, kept for the return. `None` in a field: the
/// template did not replace that part.
pub struct KeptShape {
    /// The template changed into.
    pub template: String,
    pub flags: i32,
    /// The model file name and the animation state (model, motion set, player).
    pub model: Option<(Option<Vec<u8>>, Option<crate::game::Animated>)>,
    /// The motion set alone (a template with a motion set and no model).
    pub set: Option<Option<std::rc::Rc<vtm_formats::nms::MotionSet>>>,
    /// The script foley set of the thing (`None` inside: its template's).
    pub foley: Option<Option<String>>,
    /// The wielded weapon template.
    pub weapon: Option<Option<String>>,
    /// The thing id of the weapon the change gave (`natives actor` §7.4 rev 18, `save` §4.2 rev 16,
    /// Q1152): the next thing id at the change, 0 when the change was applied again while a save's main file or a
    /// world file was read, or when it gave no weapon.
    pub weapon_id: u32,
    /// A player's portrait head was replaced: the own head (`None` inside: there was none yet).
    pub head: Option<Option<crate::game::HeadAnim>>,
}

/// Script-only state of this group's systems.
#[derive(Default)]
pub struct ActorState {
    pub ext: HashMap<Guid, ActorExt>,
    /// The actors that are shape-changed, with their kept parts.
    pub shapes: HashMap<Guid, KeptShape>,
    /// A save's main file or a world file is being read: a shape change applied again makes its weapon without a
    /// thing id.
    pub shape_reading: bool,
    /// Active effects per actor, oldest first (ids from the game-wide counter).
    pub effects: HashMap<Guid, Vec<Effect>>,
    pub next_effect: i32,
    /// The `ACTOR_AURA_*` constants of `Codex` (name suffix, value), read once.
    pub aura_names: Option<Vec<(String, i32)>>,
}

/// Data id 27: the aura an actor is made with.
const AURA_ID: u32 = 27;
/// `ACTOR_AURA_USERDEFINED`.
const AURA_USERDEFINED: i32 = 34;
/// `ACTOR_CLAN_USERDEFINED`: any clan of `game.ncd` that is not predefined.
const CLAN_USERDEFINED: i32 = 16;

/// The `ACTOR_AURA_*` constants of the class `Codex` (the archive `Codex.nob`), as (suffix, value).
fn read_aura_names(i: &vtm_game::world::Install) -> Vec<(String, i32)> {
    for (_, m) in i.res.all_archives() {
        if !m.file_name.eq_ignore_ascii_case(b"Codex.nob") {
            continue;
        }
        let entries = m.archive.entries();
        let Some(k) = entries
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(b"Codex.class"))
        else {
            continue;
        };
        let Ok(bytes) = m.archive.member_bytes(k) else {
            continue;
        };
        let Ok(info) = vtm_script::host::classfile::parse(&bytes) else {
            continue;
        };
        return info
            .fields
            .into_iter()
            .filter_map(|f| match f.constant {
                Some(vtm_script::host::classfile::ConstValue::Int(v)) => f
                    .name
                    .strip_prefix("ACTOR_AURA_")
                    .map(|n| (n.to_owned(), v)),
                _ => None,
            })
            .collect();
    }
    Vec::new()
}

impl Handle {
    pub(crate) fn aext<T>(&self, g: Guid, f: impl FnOnce(&mut ActorExt) -> T) -> T {
        let mut st = self.st();
        f(st.sys.actor.ext.entry(g).or_default())
    }

    /// [`Handle::aext`] with the soaks filled: an actor's soak values are its template's (ids 148 … 157) from its
    /// creation, a scene actor's and a spawned one's alike, until set.
    pub(crate) fn soak_ext<T>(&self, g: Guid, f: impl FnOnce(&mut ActorExt) -> T) -> T {
        let set = self.st().sys.actor.ext.get(&g).is_some_and(|e| e.soak_set);
        let tmpl = if set {
            None
        } else {
            self.on(g, |r, ti, _| r.world.things[ti].soaks)
        };
        self.aext(g, |e| {
            if let Some(s) = tmpl {
                e.soak = s;
                e.soak_base = s;
                e.soak_set = true;
            }
            f(e)
        })
    }
}

impl ThingLookup for Handle {
    fn thing_category(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |r, ti, _| r.world.things[ti].thing_type)
            .or_else(|| self.on_held(thing, |r, ti, _| r.world.things[ti].thing_type))
    }
}

impl ActorRecord for Handle {
    fn int_field(&self, a: Guid, field: IntField) -> i32 {
        match field {
            IntField::Type => self
                .on(a, |r, ti, _| i32::from(r.world.things[ti].actor_kind))
                .unwrap_or(-1),
            IntField::Flags => self
                .on(a, |r, ti, _| r.world.things[ti].actor_flags as i32)
                .unwrap_or(0),
            IntField::Flags2 => self.aext(a, |e| e.flags2.unwrap_or(0)),
            IntField::Team => self.on(a, |r, ti, _| r.world.things[ti].team).unwrap_or(-1),
            IntField::OriTeam => {
                let team = self.on(a, |r, ti, _| r.world.things[ti].team).unwrap_or(-1);
                self.aext(a, |e| e.ori_team.unwrap_or(team))
            }
            IntField::XpValue => self.xp_value(a),
        }
    }

    fn set_int_field(&self, a: Guid, field: IntField, value: i32) {
        match field {
            IntField::Type => {
                self.on(a, |r, ti, _| r.world.things[ti].actor_kind = value as u8);
            }
            IntField::Flags => {
                self.on(a, |r, ti, i| {
                    r.world.things[ti].actor_flags = value as u32;
                    r.sim.things[ti].dead = value as u32 & i.codex.actor_flag("DEAD") != 0;
                });
            }
            IntField::Flags2 => self.aext(a, |e| e.flags2 = Some(value)),
            IntField::Team => {
                let old = self.on(a, |r, ti, _| r.world.things[ti].team).unwrap_or(0);
                self.aext(a, |e| {
                    e.ori_team.get_or_insert(old);
                });
                self.on(a, |r, ti, _| r.world.things[ti].team = value);
                // `save` rev 18: `SetActorTeam` and the console's `team` command set the pair.
                self.mark_modified(a);
            }
            IntField::OriTeam => {
                self.aext(a, |e| e.ori_team = Some(value));
                // `save` rev 18: `SetActorOriTeam` sets the pair.
                self.mark_modified(a);
            }
            IntField::XpValue => self.aext(a, |e| e.xp_value = Some(value)),
        }
    }

    fn speed(&self, a: Guid, which: Speed) -> f32 {
        self.on(a, |r, ti, _| {
            let m = &r.sim.things[ti];
            (match which {
                Speed::Walk => m.walk_speed,
                Speed::Run => m.run_speed,
            }) as f32
        })
        .unwrap_or(-1.0)
    }

    fn set_speed(&self, a: Guid, which: Speed, value: f32) {
        self.on(a, |r, ti, _| match which {
            Speed::Walk => r.sim.set_walk_speed(ti, f64::from(value)),
            Speed::Run => r.sim.set_run_speed(ti, f64::from(value)),
        });
    }
}

impl ActorStats for Handle {
    fn stat(&self, a: Guid, layer: Layer, stat: i32) -> f32 {
        let k = stat as usize;
        let cur = self
            .on(a, |r, ti, _| r.world.things[ti].stats.get(k).copied())
            .flatten();
        let Some(cur) = cur else { return -1.0 };
        match layer {
            Layer::Current => cur,
            Layer::Base => {
                let stats = self
                    .on(a, |r, ti, _| r.world.things[ti].stats)
                    .unwrap_or([0.0; 19]);
                self.aext(a, |e| e.base.unwrap_or(stats)[k])
            }
        }
    }

    fn set_stat(&self, a: Guid, layer: Layer, stat: i32, v: f32) {
        self.set_stat_with(a, layer, stat, v, true);
    }

    fn soak(&self, a: Guid, layer: Layer, damage_type: i32) -> f32 {
        let k = damage_type.clamp(0, 9) as usize;
        self.soak_ext(a, |e| match layer {
            Layer::Current => e.soak[k],
            Layer::Base => e.soak_base[k],
        })
    }

    fn set_soak(&self, a: Guid, layer: Layer, damage_type: i32, v: f32) {
        let k = damage_type.clamp(0, 9) as usize;
        self.soak_ext(a, |e| match layer {
            Layer::Current => e.soak[k] = v,
            Layer::Base => e.soak_base[k] = v,
        });
    }

    fn health(&self, a: Guid) -> f32 {
        self.on(a, |r, ti, _| r.world.things[ti].health)
            .unwrap_or(0.0)
    }

    fn max_health(&self, a: Guid) -> f32 {
        self.on(a, |r, ti, _| r.world.things[ti].max_health)
            .unwrap_or(0.0)
    }

    fn store_health(&self, a: Guid, h: f32) {
        self.on(a, |r, ti, _| {
            r.world.things[ti].health = h;
            r.sim.things[ti].health = f64::from(h);
        });
    }

    fn store_max_health(&self, a: Guid, m: f32) {
        self.on(a, |r, ti, _| r.world.things[ti].max_health = m);
    }
}

impl Handle {
    /// The actor's clan name (folded) as the clan table knows it, `None` without a clan.
    pub(crate) fn clan_of(&self, a: Guid) -> Option<Vec<u8>> {
        if let Some(c) = self.aext(a, |e| e.clan.clone()) {
            return c;
        }
        self.on(a, |r, ti, i| {
            let t = &r.world.things[ti];
            let from_character = match &t.key {
                vtm_game::world::Key::Player(n) => r
                    .world
                    .character
                    .as_ref()
                    .filter(|c| String::from_utf8_lossy(&c.name).eq_ignore_ascii_case(n))
                    .and_then(|c| c.clan.clone()),
                _ => None,
            };
            let name = from_character.or_else(|| {
                vtm_game::world::modifiers::find(&t.modifiers, vtm_game::world::modifiers::id::CLAN)
                    .map(|m| m.name().to_vec())
            })?;
            i.tables.clans.get(&name).map(|c| c.name.clone())
        })
        .flatten()
    }

    /// The aura value a network game's client takes from the host's state.
    pub(crate) fn set_aura_value(&self, a: Guid, aura: i32) {
        self.aext(a, |e| e.aura = Some(aura));
    }

    /// The actor's aura value 0..34, for the network state.
    pub(crate) fn aura_value(&self, a: Guid) -> i32 {
        self.aura_of(a)
    }

    /// The actor's aura value 0..34.
    fn aura_of(&self, a: Guid) -> i32 {
        if let Some(v) = self.aext(a, |e| e.aura) {
            return v;
        }
        self.on(a, |r, ti, _| {
            vtm_game::world::modifiers::find(&r.world.things[ti].modifiers, AURA_ID)
                .map_or(0, |m| i32::from(m.byte()))
        })
        .unwrap_or(0)
    }

    fn text_or(&self, key: &str, or: String) -> String {
        self.string_table(key.as_bytes())
            .map(|t| String::from_utf8_lossy(&t).into_owned())
            .unwrap_or(or)
    }
}

impl ActorClans for Handle {
    fn clan_id(&self, a: Guid) -> i32 {
        let Some(c) = self.clan_of(a) else { return -1 };
        vtm_formats::ent::clans::PREDEFINED
            .iter()
            .position(|p| p.as_bytes() == c.as_slice())
            .map_or(CLAN_USERDEFINED, |k| k as i32 + 1)
    }

    fn clan_text(&self, a: Guid) -> String {
        match self.clan_of(a) {
            Some(c) => {
                let name = String::from_utf8_lossy(&c).to_ascii_lowercase();
                self.text_or(&name, name.clone())
            }
            None => "None".to_owned(),
        }
    }

    fn set_clan(&self, a: Guid, name: &str) {
        let found = self
            .run(|_, i| i.tables.clans.get(name.as_bytes()).map(|c| c.name.clone()))
            .flatten();
        if let Some(c) = found {
            self.aext(a, |e| e.clan = Some(Some(c)));
        }
        // `party` rev 10 §6.3: `SetActorClan` on the controlled character fills the character pane for it.
        if self.rpg().is_some_and(|r| r.party.current() == a) {
            self.fill_character_pane(a);
        }
    }

    fn clan_template(&self, a: Guid, which: ClanTemplate) -> Result<String, ClanTemplateError> {
        let c = self.clan_of(a).ok_or(ClanTemplateError::NoClan)?;
        self.run(|_, i| {
            let clan = i.tables.clans.get(&c)?;
            let (t, found) = match which {
                ClanTemplate::Beckoning => (clan.beckon.clone(), clan.beckon_found),
                ClanTemplate::Shape => (clan.shape.clone(), clan.shape_found),
            };
            t.filter(|_| found)
                .map(|t| String::from_utf8_lossy(&t).into_owned())
        })
        .flatten()
        .ok_or(ClanTemplateError::NoTemplate)
    }

    fn aura_text(&self, a: Guid) -> String {
        let aura = self.aura_of(a);
        if aura == AURA_USERDEFINED
            && let Some(t) = self.aext(a, |e| e.aura_text.clone())
        {
            return t;
        }
        let names = {
            let cached = self.st().sys.actor.aura_names.clone();
            match cached {
                Some(n) => n,
                None => {
                    let n = self.run(|_, i| read_aura_names(i)).unwrap_or_default();
                    self.st().sys.actor.aura_names = Some(n.clone());
                    n
                }
            }
        };
        let Some((name, _)) = names.iter().find(|(_, v)| *v == aura) else {
            return String::new();
        };
        let key = format!("ACTOR_AURA_{name}");
        self.text_or(&key, key.clone())
    }

    fn set_aura(&self, a: Guid, aura: i32) {
        self.aext(a, |e| e.aura = Some(aura));
    }

    // `save` rev 18 "Dead actors": a change of the aura by `SetActorPredefinedAura` sets the pair.
    fn set_predefined_aura(&self, a: Guid, aura: i32) {
        self.set_aura(a, aura);
        self.mark_modified(a);
    }

    fn set_aura_text(&self, a: Guid, text: &str) {
        self.aext(a, |e| {
            e.aura_text = Some(text.to_owned());
            e.aura = Some(AURA_USERDEFINED);
        });
    }
}

impl ActorEffects for Handle {
    fn add_effect(&self, a: Guid, start: &EffectStart) -> i32 {
        // `scripts` §6.2, `sync model` §3 point 3: on a network game's client an effect starts only by the
        // host's message; the script's start fails.
        if self.net_client() {
            return 0;
        }
        self.rpg().map_or(0, |r| r.disc.add_effect(self, a, start))
    }

    fn find_effect(&self, a: Guid, key: &EffectKey) -> i32 {
        self.rpg().map_or(0, |r| r.disc.find_effect(a, key))
    }

    fn remove_effect(&self, a: Guid, key: &EffectKey) -> bool {
        // `scripts` §6.2 rev 4: false on a client; the effect goes on until the host's end.
        if self.net_client() {
            return false;
        }
        self.rpg()
            .is_some_and(|r| r.disc.remove_effect(self, a, key))
    }

    fn effect_info(&self, a: Guid, key: &EffectKey) -> Option<EffectInfo> {
        self.rpg()?.disc.effect_info(a, key)
    }

    fn expand_effect(&self, a: Guid, key: &EffectKey, duration_ms: i32, extend: bool) -> bool {
        self.rpg()
            .is_some_and(|r| r.disc.expand_effect(self, a, key, duration_ms, extend))
    }

    fn effects_value(&self, a: Guid, kind: i32, subtype: i32) -> f32 {
        let Some(r) = self.rpg() else { return 0.0 };
        match (u32::try_from(kind), u32::try_from(subtype)) {
            (Ok(k), Ok(s)) => r.disc.effects_value(a, k, s),
            (Ok(k), Err(_)) => vtm_game::rpg::disciplines::rules::kind::start_value(k) as f32,
            _ => 0.0,
        }
    }

    fn restrain(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.disc.restrain(self, a, 0);
        }
    }

    fn unrestrain(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.disc.unrestrain(self, a);
        }
    }
}

impl ActorDisciplines for Handle {
    fn discipline_level(&self, a: Guid, name: &str) -> i32 {
        self.rpg().map_or(-2, |r| r.disc.discipline_level(a, name))
    }

    fn set_discipline_level(&self, a: Guid, name: &str, level: i32) -> bool {
        // `scripts` §5.2, §6.2: refused on a network game's client.
        if self.net_client() {
            return false;
        }
        let Some(r) = self.rpg() else { return false };
        // `hud` §15.2 rev 3: an instance created at level −1 is new until the discipline pane lists it.
        let created = r.disc.discipline_level(a, name) == -2;
        let ok = r.disc.set_discipline_level(a, name, level);
        if ok && created && level == -1 {
            let n = r
                .disc
                .catalogue
                .find(name)
                .map(|d| r.disc.catalogue.get(d).name.to_ascii_lowercase())
                .unwrap_or_else(|| name.to_ascii_lowercase());
            self.st().sys.misc.new_disc.push((a, n));
        }
        ok
    }

    fn set_discipline_slot(&self, a: Guid, name: &str, slot: i32) -> bool {
        if self.net_client() {
            return false;
        }
        self.rpg()
            .is_some_and(|r| r.disc.set_discipline_slot(a, name, slot))
    }

    /// The natives' cast: an out-of-range target is not walked to; a refusal is silent.
    fn cast(&self, a: Guid, name: &str, target: CastTarget) {
        if let Some(r) = self.rpg() {
            let res = r.disc.request_cast(
                self,
                a,
                name,
                target,
                vtm_game::rpg::disciplines::CastOptions::default(),
            );
            log::debug!("cast {name} by {a} at {target:?}: {res:?}");
        }
    }

    fn feed(&self, a: Guid, victim: Guid) -> bool {
        self.rpg().is_some_and(|r| r.disc.feed(self, a, victim))
    }

    fn stop_feeding(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.disc.stop_feeding(self, a);
        }
    }

    fn unstake(&self, a: Guid, target: Guid) -> bool {
        use vtm_game::rpg::disciplines::world::{DisciplineWorld, Flag};
        // `combat` rev 12 §10.2 "The unstake approach" (V40): refused for an ethereal helper, the target
        // itself, a target that is no actor or player or is not staked, and a helper that cannot act.
        if target == a
            || self.rpg_flag(a, Flag::Ethereal)
            || !DisciplineWorld::is_actor(self, target)
            || !self.rpg_flag(target, Flag::Staked)
        {
            return false;
        }
        if DisciplineWorld::now_ms(self) < DisciplineWorld::action_time(self, a)
            || self.rpg_flag(a, Flag::Dead)
            || self.rpg_flag(a, Flag::Restrained)
        {
            return false;
        }
        // Started: the same unstake action as a click's order.
        let now = DisciplineWorld::now_ms(self);
        self.start_unstake(a, target, now)
    }

    /// §7.4: false for an unknown template or an actor that is already shape-changed; otherwise the parts the
    /// template defines replace the actor's own (kept for the return), true.
    fn shape_shift(&self, a: Guid, template: &str, flags: i32) -> bool {
        if self.shape_changed(a) {
            return false;
        }
        let Some(mods) = self
            .run(|_, i| {
                vtm_game::world::modifiers::collect_template(
                    template.to_ascii_lowercase().as_bytes(),
                    &i.tables.templates,
                )
                .ok()
            })
            .flatten()
        else {
            return false;
        };
        self.begin_shape(a, template, flags, &mods);
        true
    }
    /// §7.4: false when not shape-changed; otherwise the kept parts come back and the template's weapon goes.
    fn end_shape_shift(&self, a: Guid) -> bool {
        let Some(kept) = self.st().sys.actor.shapes.remove(&a) else {
            return false;
        };
        self.end_shape(a, kept);
        true
    }
    fn is_shape_shifted(&self, a: Guid) -> bool {
        self.shape_changed(a)
    }
}

impl ActorAi for Handle {
    // `natives actor` §8: the AI natives read and change the actor's brain.
    fn ai(&self, a: Guid) -> Option<AiState> {
        if let Some(rpg) = self.rpg()
            && let Some(mut s) = rpg.ai.ai.state(self, a)
        {
            // The target an `AISetTarget` left on the native's record (above) while the brain has none.
            if s.target == 0 {
                s.target = self.aext(a, |e| e.ai_target);
            }
            return Some(s);
        }
        let has = self
            .on(a, |r, ti, _| r.world.things[ti].ai.is_some())
            .unwrap_or(false);
        if !has {
            return None;
        }
        let (target, locked) = self.aext(a, |e| (e.ai_target, e.ai_locked));
        Some(AiState {
            mode: 0,
            target,
            locked,
            master: 0,
            pets: 0,
            mind_flags: 0,
        })
    }

    // `AISetTarget`: on the brain, the target with
    // its timers, pets and the first target's wake-up (its standard motion, not the idle motion), then the enemy
    // mode. Without a brain the target stays on the native's own record.
    fn ai_set_target(&self, a: Guid, target: Guid) {
        if let Some(rpg) = self.rpg()
            && rpg.ai.ai.has_brain(a)
        {
            rpg.ai.ai.native_set_target(self, a, target);
            return;
        }
        self.aext(a, |e| e.ai_target = target);
    }

    fn ai_set_locked(&self, a: Guid, locked: bool) {
        if let Some(rpg) = self.rpg() {
            rpg.ai.ai.set_locked(a, locked);
            return;
        }
        self.aext(a, |e| e.ai_locked = locked);
    }
}

impl ActorCombat for Handle {
    fn kill(&self, a: Guid, killer: Guid) {
        self.native_kill(a, killer);
    }

    fn damage(&self, a: Guid, amount: f32, damage_type: i32, attacker: Guid) {
        // `scripts` §6.2: no damage on a network game's client.
        if self.net_client() {
            return;
        }
        self.native_damage(a, amount, damage_type, attacker);
    }

    fn heal(&self, a: Guid, amount: f32) {
        self.native_heal(a, amount);
    }

    fn revive(&self, a: Guid, hp_share: f32, blood_share: f32) {
        // `scripts` §6.2: the actor stays dead on a network game's client (a revival comes by the host's `0x20`).
        if self.net_client() {
            return;
        }
        self.revive_actor(a, hp_share, blood_share);
    }
    fn cancel_action(&self, a: Guid) {
        use vtm_game::rpg::disciplines::world::{DisciplineWorld, Flag};
        if DisciplineWorld::now_ms(self) < DisciplineWorld::action_time(self, a)
            || self.rpg_flag(a, Flag::Dead)
            || self.rpg_flag(a, Flag::Restrained)
        {
            return;
        }
        self.combat_cancel(a);
        if let Some(r) = self.rpg() {
            r.disc.cancel_cast(a);
        }
        // `natives actor` §9.2: feeding ends as `StopFeeding`; an actor being fed is freed and its feeder's
        // feeding ends; an approach to feed ends (VERIFICATION Q230).
        self.cancel_feeding(a);
    }

    fn still(&self, a: Guid) {
        self.combat_cancel(a);
        vtm_game::services::thing::Movement::stop_move(self, a);
    }

    fn attack(&self, a: Guid, target: Guid, mode: i32, flags: i32) -> bool {
        self.native_attack(a, target, mode, flags)
    }

    fn activate(&self, a: Guid, target: Guid, flags: i32) -> bool {
        self.native_activate(a, target, flags)
    }
}

impl ActorItems for Handle {
    fn pickup(&self, a: Guid, item: Guid, flags: i32) -> bool {
        self.rpg().is_some_and(|r| r.items.pickup(a, item, flags))
    }
    fn add_to_inventory(&self, a: Guid, item: Guid) -> bool {
        // `scripts` §6.2: refused on a network game's client (its items come from the host).
        if self.net_client() {
            return false;
        }
        self.rpg()
            .is_some_and(|r| r.items.add_to_inventory(a, item))
    }
    fn first_inventory_item(&self, a: Guid) -> Guid {
        self.rpg()
            .and_then(|r| r.items.inventory(a).first().copied())
            .unwrap_or(0)
    }
    fn held_item(&self, a: Guid) -> Guid {
        self.rpg().and_then(|r| r.items.hand(a)).unwrap_or(0)
    }
    fn destroy_held_item(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.items.destroy_held_item(a);
        }
    }
    fn override_weapon(
        &self,
        a: Guid,
        template: &str,
        armour_off: bool,
        fist_meshes: bool,
    ) -> bool {
        self.rpg().is_some_and(|r| {
            r.items
                .override_weapon(a, template, armour_off, fist_meshes)
        })
    }

    fn cancel_weapon_override(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.items.cancel_weapon_override(a);
        }
    }
}

impl ActorAnimation for Handle {
    fn play_motion(&self, a: Guid, motion: i32, base: bool, speed: f32) -> i32 {
        // The natives' actor port: a script's motion.
        vtm_game::services::thing::Animation::play_script_motion(self, a, motion, base, speed)
    }

    fn stop_motion(&self, a: Guid) {
        vtm_game::services::thing::Animation::stop_motion(self, a);
    }

    fn stop_action_layer(&self, a: Guid) {
        vtm_game::services::thing::Animation::stop_action(self, a);
    }

    /// §10 `PlayActorFoleyMode` (event 0..150, checked by the native): 0 for an actor without a foley set (none named,
    /// or the file cannot be read); otherwise the event plays at the actor as the game's own foley does and the result
    /// is the voice tag, or 1 when the set has no sound for the event (I: the original returns an unrelated nonzero
    /// value then).
    fn play_foley(&self, a: Guid, event: i32) -> i32 {
        let Some(file) = self.thing_foley_file(a) else {
            return 0;
        };
        if self.foley_set(&file).is_none() {
            return 0;
        }
        let r = foley_result(self.play_foley_of(&file, event, a));
        self.net_send_foley(a, a, event);
        r
    }
    /// §10 `EnableActorArmor`, `EnableActorWeapon`, `EnableActorShield`: hides or shows the part's model; nothing when
    /// the actor has no model or no model in that place. `EnableActorShield` (rev 9) switches the model of the worn
    /// shield (the left weapon slot), the part a conversation hides with the weapon: its
    /// sub-model of `animation` rev 10 §6.2. `EnableActorArmor` switches the armour variants (rev 10 §10).
    fn show_part(&self, a: Guid, part: Part, show: bool) {
        if !vtm_game::services::thing::RenderModel::has_model(self, a) {
            return;
        }
        match part {
            Part::Weapon => {
                if self.wield_model(a).is_some() {
                    self.ext(a, |e| e.parts.weapon_hidden = !show);
                }
            }
            // Rev 11: hides or shows the body variant that fills the place, the worn armour's or the
            // no-item one alike; nothing when the place is empty; the head variant is not touched.
            Part::NoItemArmor => self.ext(a, |e| {
                if e.parts.armour.is_some() {
                    e.parts.armour_hidden = !show;
                }
            }),
            Part::Shield => {
                let shield = self.rpg().map_or(0, |r| r.items.worn_shield(a));
                if shield != 0 {
                    self.ext(a, |e| e.parts.shield_hidden = (!show).then_some(shield));
                }
            }
        }
    }
    /// §10 `SetActorNoItemArmor` (name cut to 31 bytes by the native): the model variant `<base model>_<name>.nod`
    /// becomes the no-item armour model (shown), drawn in place of the body's own meshes (rev 10, Q82); for a player
    /// also the head variant `<base model>_<name>H.nod`, drawn in place of the separate head model when the file
    /// exists. The empty name removes them; a name without such a model removes the old one and loads nothing.
    fn set_no_item_armor(&self, a: Guid, name: &str) {
        let (file, head) = if name.is_empty() {
            (None, None)
        } else {
            self.on(a, |r, ti, i| {
                let t = &r.world.things[ti];
                let model = t.model.clone()?;
                let player = Some(t.thing_type) == i.codex.type_value("PLAYER");
                let head = player
                    .then(|| super::worn::head_variant(&model, name.as_bytes()))
                    .filter(|f| r.assets.model(i, f).is_some());
                let file = armour_variant(&model, name);
                Some((r.assets.model(i, &file).map(|_| file), head))
            })
            .flatten()
            .unwrap_or((None, None))
        };
        // Rev 11: the variants fill the one place, replacing a worn armour's (the armour stays worn as an
        // item); the empty name empties it.
        self.ext(a, |e| e.parts.fill_place(file, head));
    }
}

impl Handle {
    /// `ReviveActor` in the live world, the one path of the native (an Awaken cast, any
    /// script) and of the console `revive`. For a dead actor: `THING_AF_DEAD` and
    /// `THING_AF_STAKED` clear with the combat system's part (the stake, the reaction throttle and the attack
    /// forgotten), the removal and the fade are cancelled and a shape change ends.
    /// Then for every actor: permanent frenzy and limping clear (limping's end gives the head `head_idle` again,
    /// `hud` §6), frenzy is left, all effects end and the standing effects start again, frenzy 0, health =
    /// hpShare × maximum in [0, maximum], base and current blood = bloodShare × bloodpool, mana = bloodShare ×
    /// manapool, humanity at least 20; the portrait head's action layer stops last (Q760, rev 17: also a living staked
    /// actor's `head_staked`); every revived actor's body has its animation rate set back to normal and its action
    /// layer stopped first; the idle motion plays, the AI is reset and `death_awaken` plays when
    /// the actor can bark.
    pub(crate) fn revive_actor(&self, a: Guid, hp_share: f32, blood_share: f32) {
        use vtm_game::rpg::disciplines::world::Flag;
        let was_dead = self.rpg_flag(a, Flag::Dead);
        // Rev 19 (audit m9-audit9-1 spec item 2): a dead actor that is not a player character, whose brain's base mode
        // is the pedestrian wander mode or whose AI type has the guard search style, is first put back at the place it
        // was brought alive at, before any other step.
        if was_dead
            && !vtm_game::ai::world::AiWorld::is_player_character(self, a)
            && self
                .rpg()
                .is_some_and(|r| r.ai.ai.returns_home_at_revival(a))
        {
            self.return_to_birth_place(a);
        }
        if was_dead {
            // `combat` rev 26 §12 "Later": a revival before the expiry cancels it and the fade.
            {
                let st = &mut *self.st();
                if let Some(e) = st.sys.thing.ext.get_mut(&a) {
                    e.expire_ms = 0;
                    e.death_fade_ms = 0;
                    e.death_fade_started = false;
                }
            }
            match self.rpg() {
                Some(r) => r.combat.combat.revive(self, a, hp_share),
                None => {
                    self.set_rpg_flag(a, Flag::Dead, false);
                    self.set_rpg_flag(a, Flag::Staked, false);
                }
            }
            let kept = self.st().sys.actor.shapes.remove(&a);
            if let Some(kept) = kept {
                self.end_shape(a, kept);
            }
        }
        self.set_rpg_flag(a, Flag::PermaFrenzy, false);
        self.set_rpg_flag(a, Flag::Limping, false);
        // "Frenzy is left": the state only (the effects end with all the others and the standing ones start again;
        // the AI reset below leaves the frenzied mode).
        // §4.5: "all effects end and the actor's standing effects start again" (O `m5/natives_actor_probe`: the
        // revived szlachta `cnvt_3_1#6` lists `ef_decreasefrenzy` again from `scn_revived` on).
        if let Some(r) = self.rpg() {
            r.disc.clear_frenzy(a);
            r.disc.end_all_effects(self, a, false);
            r.disc.start_standing_effects(self, a);
        }
        self.on(a, |r, ti, _| {
            let t = &mut r.world.things[ti];
            let h = (hp_share * t.max_health).clamp(0.0, t.max_health.max(0.0));
            t.health = h;
            // Base and current blood: bloodShare x bloodpool (stat 16); mana: x manapool (stat 18).
            t.stats[6] = blood_share * t.stats[16];
            t.stats[17] = blood_share * t.stats[18];
            if t.stats[7] < 20.0 {
                t.stats[7] = 20.0;
            }
            t.stats[8] = 0.0;
            r.sim.things[ti].health = f64::from(h);
        });
        let stats = self.on(a, |r, ti, _| r.world.things[ti].stats);
        if let Some(stats) = stats {
            self.aext(a, |e| {
                if let Some(b) = e.base.as_mut() {
                    b[6] = stats[6];
                    b[17] = stats[17];
                    b[7] = b[7].max(20.0);
                }
            });
        }
        // `natives actor` §4.5 rev 17, in this order for every actor revived, dead or not: the body's
        // action layer stops (a death motion held on its last frame no longer covers the base layer, Q761), the idle
        // motion, the AI reset, `death_awaken`, and last the portrait head's action layer stops (Q760: also a living
        // staked actor's `head_staked`; it stays staked). No controlled member or party slot changes. First the
        // model's animation rate is set back to normal (the only rate this engine changes per model is the debris
        // ramp of `items` §7). Rev 19: that step is the model's alpha, set to 1 at once as `SetAlpha(1, 0)`
        // (a running ramp ends; the sub-models take the same value); no motion's playback rate is touched.
        if vtm_game::services::thing::RenderModel::has_model(self, a) {
            vtm_game::services::thing::RenderModel::set_alpha(self, a, 1.0, 0.0);
        }
        vtm_game::services::thing::Animation::stop_action(self, a);
        // §4.5 rev 17: "the idle motion is requested (the standard motion, `animation` §9.3)": the standard
        // motion of §9.1 on the base layer (a standing clip that already is the chosen one runs on), not the idle
        // fidget's 49 + w (O `m5/natives_actor_probe` t 60: the revived szlachta `scene:cnvt_3_1#6` keeps
        // `szlachtastand2.nad`; `szlachtaidle.nad` is never loaded).
        vtm_game::ai::world::AiWorld::request_standard(self, a, false);
        if let Some(r) = self.rpg() {
            r.ai.ai.revived(self, a);
        }
        if self.can_bark(a)
            && let Some(ev) = vtm_formats::ent::foley::event_of(b"death_awaken")
        {
            self.play_foley_event(a, i32::from(ev.index()));
        }
        self.stop_head_action(a);
        // `messages rpg` §7.4: a network game's host sends every revival.
        self.net_revived(a, hp_share, blood_share);
    }

    /// `natives actor` rev 19 §4.5 "The place of a dead actor": the actor is put back at the place it had when it
    /// was brought alive, moved into the
    /// sector that contains that position, and its collision shape becomes the vertical cylinder (shape 2,
    /// `movement` §2). Nothing for an actor without such a place.
    fn return_to_birth_place(&self, a: Guid) {
        self.on(a, |r, ti, _| {
            let Some((rotation, position)) = r.world.things[ti].birth_pose else {
                return;
            };
            r.sim.place(ti, position.map(f64::from));
            r.sim.things[ti].shape = vtm_game::sim::walk::stub::ShapeKind::Cylinder;
            r.sync_from_sim();
            r.keep_rotation(ti, rotation, None);
        });
    }

    /// Whether the actor is shape-changed.
    pub fn shape_changed(&self, a: Guid) -> bool {
        self.st().sys.actor.shapes.contains_key(&a)
    }

    /// The wielded weapon's model of an actor with a pose (the weapon sub-model, `load` §3.2), if it has one.
    pub(crate) fn wield_model(&self, a: Guid) -> Option<Vec<u8>> {
        self.on(a, |r, ti, i| {
            r.anims[ti].as_ref()?;
            let w = r.world.things[ti].wielded.clone()?;
            let name = crate::scene3d::wield_model_name(i, r, ti, &w)?;
            r.assets.model(i, &name).map(|_| name.to_vec())
        })
        .flatten()
    }

    /// The start of a shape change with the template's collected modifiers: a weapon override ends; the model,
    /// motion set, foley set, weapon and (for a player) head the template defines replace the actor's own, as the flags
    /// allow ([`ShapePlan`]); the replaced parts are kept. Stats, team and AI stay.
    fn begin_shape(
        &self,
        a: Guid,
        template: &str,
        flags: i32,
        mods: &[vtm_game::world::modifiers::Mod],
    ) {
        if self.aext(a, |e| e.weapon_override) {
            ActorItems::cancel_weapon_override(self, a);
        }
        let player = self
            .on(a, |r, ti, i| {
                Some(r.world.things[ti].thing_type) == i.codex.type_value("PLAYER")
            })
            .unwrap_or(false);
        let plan = ShapePlan::of(mods, flags, player);
        let mut kept = KeptShape {
            template: template.to_owned(),
            flags,
            model: None,
            set: None,
            foley: None,
            weapon: None,
            weapon_id: 0,
            head: None,
        };
        // The model and motion set (a new player for a new model; the standard motion starts) and a player's head.
        {
            let mut st = self.st();
            let st = &mut *st;
            let ti = st.running.as_ref().and_then(|r| r.index_of(a));
            if let (Some(run), Some(install), Some(clips), Some(ti)) = (
                st.running.as_mut(),
                st.install.as_ref(),
                st.clips.as_mut(),
                ti,
            ) {
                let new_set = plan
                    .motion_set
                    .as_ref()
                    .and_then(|s| run.assets.motion_set(install, s));
                let new_model = plan
                    .model
                    .as_ref()
                    .and_then(|m| run.assets.model(install, m));
                if let (Some(file), Some(nod)) = (&plan.model, new_model) {
                    let set = match &plan.motion_set {
                        Some(_) => new_set,
                        None => run.anims[ti].as_ref().and_then(|x| x.set.clone()),
                    };
                    let old = run.anims[ti].replace(crate::game::Animated {
                        player: vtm_game::anim::player::Player::new(nod.bones.len()),
                        set,
                        model: nod,
                    });
                    let old_file = run.world.things[ti].model.replace(file.clone());
                    kept.model = Some((old_file, old));
                } else if plan.motion_set.is_some()
                    && let Some(x) = run.anims[ti].as_mut()
                {
                    kept.set = Some(std::mem::replace(&mut x.set, new_set));
                }
                // The head: the template's head model and head motions each replace the own one; the part the
                // template does not define stays the own head's (its set-up head, else its modifiers 57 / 58).
                let new_head = if plan.head_model.is_some() || plan.head_set.is_some() {
                    let new_model = plan
                        .head_model
                        .as_ref()
                        .and_then(|m| run.assets.model(install, m));
                    let new_set = plan
                        .head_set
                        .as_ref()
                        .and_then(|s| run.assets.motion_set(install, s));
                    if new_model.is_some() || new_set.is_some() {
                        let (own_model, own_set) = own_head_parts(run, install, ti);
                        new_model.or(own_model).zip(new_set.or(own_set))
                    } else {
                        None
                    }
                } else {
                    None
                };
                // H3: a player's head model put on by the shape is requested with its
                // bitmap (the id-57 name without its extension).
                if let Some(m) = plan.head_model.as_ref().filter(|m| !m.is_empty()) {
                    let bitmap = vtm_formats::archive::ext::strip(m);
                    let _ = install.res.open_resource(
                        &install.fs,
                        &vtm_formats::archive::Resource::Texture(&bitmap),
                    );
                }
                if let Some((nod, hset)) = new_head {
                    let own = run.heads.insert(
                        ti,
                        crate::game::HeadAnim {
                            anim: crate::game::Animated {
                                player: vtm_game::anim::player::Player::new(nod.bones.len()),
                                set: Some(hset),
                                model: nod,
                            },
                            keys: [None; 2],
                        },
                    );
                    if let Some(mut rng) = st.rand.clone() {
                        crate::game::head_motion(run, clips, ti, b"head_idle", &mut rng);
                    }
                    kept.head = Some(own);
                }
                if (kept.model.is_some() || kept.set.is_some())
                    && let Some(mut rng) = st.rand.clone()
                {
                    crate::game::request_standard(install, run, ti, clips, &mut rng);
                }
            }
        }
        if let Some(f) = &plan.foley {
            // H3: the foley set the shape puts on loads with every sound its entries name.
            self.preload_foley_set(f);
            let f = String::from_utf8_lossy(f).into_owned();
            kept.foley = Some(self.ext(a, |e| e.foley.replace(f)));
        }
        let wielded = self
            .on(a, |r, ti, _| r.world.things[ti].wielded.clone())
            .flatten();
        match &plan.weapon {
            WeaponPlan::Own => {}
            WeaponPlan::None => {
                kept.weapon = Some(wielded);
                self.on(a, |r, ti, _| r.world.things[ti].wielded = None);
            }
            WeaponPlan::Template(w) => {
                kept.weapon = Some(wielded);
                // Rev 18: the shape's weapon is a new thing made from the weapon template: it takes the next
                // thing id, except while a save's file is read (no id is handed out then).
                let mut st = self.st();
                if !st.sys.actor.shape_reading {
                    kept.weapon_id = st.next_guid.max(1) as u32;
                    st.next_guid = st.next_guid.max(1) + 1;
                }
                drop(st);
                self.set_wielded(a, Some(String::from_utf8_lossy(w).to_ascii_lowercase()));
                // H3: the template weapon's foley set loads with its sounds.
                if let Some(n) = self.wielded_foley_file(a) {
                    self.preload_foley_set(&n);
                }
            }
        }
        self.st().sys.actor.shapes.insert(a, kept);
    }

    /// The end of a shape change: the kept parts come back. Rev 18: when the change took a weapon away
    /// (replaced by the shape's, or put away by flag 8) the kept weapon is wielded again and the weapon wielded at the
    /// end is deleted; an actor that wielded nothing at the change gets nothing back and keeps the shape's weapon.
    fn end_shape(&self, a: Guid, kept: KeptShape) {
        if let Some(foley) = kept.foley {
            self.ext(a, |e| e.foley = foley);
        }
        if let Some(Some(w)) = kept.weapon {
            self.set_wielded(a, Some(w));
        }
        let mut st = self.st();
        let st = &mut *st;
        let ti = st.running.as_ref().and_then(|r| r.index_of(a));
        let (Some(run), Some(install), Some(clips), Some(ti)) = (
            st.running.as_mut(),
            st.install.as_ref(),
            st.clips.as_mut(),
            ti,
        ) else {
            return;
        };
        let changed = kept.model.is_some() || kept.set.is_some();
        if let Some((file, anim)) = kept.model {
            run.world.things[ti].model = file;
            run.anims[ti] = anim;
        }
        if let Some(set) = kept.set
            && let Some(x) = run.anims[ti].as_mut()
        {
            x.set = set;
        }
        // The own head comes back (without one, the head update builds it from the actor's modifiers, `hud` §6).
        match kept.head {
            Some(Some(own)) => {
                run.heads.insert(ti, own);
            }
            Some(None) => {
                run.heads.remove(&ti);
            }
            None => {}
        }
        if changed && let Some(mut rng) = st.rand.clone() {
            crate::game::request_standard(install, run, ti, clips, &mut rng);
        }
    }
}

/// The own head of member `ti`: its set-up portrait head's
/// model and motion set, else those its modifiers name (57 head model, 58 head motion set, `hud` §6).
fn own_head_parts(
    run: &mut crate::game::Running,
    install: &vtm_game::world::Install,
    ti: usize,
) -> (
    Option<Rc<vtm_formats::nod::Nod>>,
    Option<Rc<vtm_formats::nms::MotionSet>>,
) {
    if let Some(h) = run.heads.get(&ti) {
        return (Some(Rc::clone(&h.anim.model)), h.anim.set.clone());
    }
    use vtm_game::world::modifiers::{find, id};
    let mods = &run.world.things[ti].modifiers;
    let model = find(mods, id::HEAD_MODEL).map(|m| m.name().to_vec());
    let set = find(mods, id::HEAD_MOTION_SET).map(|m| m.name().to_vec());
    (
        model.and_then(|m| run.assets.model(install, &m)),
        set.and_then(|m| run.assets.motion_set(install, &m)),
    )
}

impl ActorMovement for Handle {
    fn send_to_pos(&self, a: Guid, pos: [f32; 3], speed: f32) -> bool {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return false;
        };
        let Some(ti) = run.index_of(a) else {
            return false;
        };
        let dest = pos.map(f64::from);
        let ok = run.sim.send_actor_to_pos(ti, dest, f64::from(speed));
        if ok {
            // A walk start chooses the standard motion.
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run, ti, clips, &mut rng);
            run.sync_from_sim();
        }
        ok
    }
}

/// What the stat limits of `natives actor` §4.2 read for one actor and stat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StatLimitInputs {
    /// A player character's own minimum and maximum of the stat; `None` for any other actor.
    pub own: Option<(f32, f32)>,
    /// Another actor's cap: its clan's value of the stat when not −1, else 10000.
    pub cap: f32,
    /// The current `bloodpool` (16) and `manapool` (18).
    pub pools: (f32, f32),
}

/// The value a stat setter stores for the requested `v`:
/// a player character's value is limited to its own minimum and maximum (below the minimum → the minimum; above the
/// maximum or NaN → the maximum), another actor's to 0 … cap (NaN or negative → 0). `blood` (6) and `mana` (17) are
/// then stored again from the **requested** v: below the player's own minimum (another actor: below 0) → that
/// minimum, else min(v, the current pool), so a player's own maximum has no effect on them. Rev 19: a NaN v
/// gives the current pool for a player character and 0 for any other actor.
pub(crate) fn stat_limited(k: usize, v: f32, l: StatLimitInputs) -> f32 {
    let limited = match l.own {
        Some((min, max)) => {
            if v < min {
                min
            } else if v.is_nan() || v > max {
                max
            } else {
                v
            }
        }
        None => {
            if v.is_nan() || v < 0.0 {
                0.0
            } else {
                v.min(l.cap)
            }
        }
    };
    let pool = match k {
        6 => l.pools.0,
        17 => l.pools.1,
        _ => return limited,
    };
    let min = l.own.map_or(0.0, |(min, _)| min);
    // `natives actor` rev 19 §4.2: for a player character a NaN is not below its minimum and the pool limit
    // gives the current pool; for any other actor a NaN counts as below 0 and stores 0.
    if v.is_nan() {
        if l.own.is_some() { pool } else { 0.0 }
    } else if v < min {
        min
    } else {
        v.min(pool)
    }
}

impl Handle {
    /// `SetActorStat` / `SetActorBaseStat` (natives_actor §4.2, §4.3): stores the limited value; a current value then
    /// runs the per-stat rules (humanity always; blood only with `native_rules`, the call of a native or another
    /// system that does not run the disciplines' rules itself).
    pub(crate) fn set_stat_with(
        &self,
        a: Guid,
        layer: Layer,
        stat: i32,
        v: f32,
        native_rules: bool,
    ) {
        self.set_stat_compared(a, layer, stat, v, native_rules, Some(v));
    }

    /// The current-value setter of `SetActorStat` without the native's comparison with a requested humanity
    /// (`combat` rev 17 §12 "Humanity" step 2: the limits and the per-stat rules of `natives actor` §4.3,
    /// blood's and frenzy's included).
    pub(crate) fn set_current_stat_rules(&self, a: Guid, stat: i32, v: f32) {
        self.set_stat_compared(a, Layer::Current, stat, v, true, None);
    }

    /// The inputs of the §4.2 limits for actor `a` and stat `k` ([`stat_limited`]); `None` when the actor does not
    /// exist. A player character's own limits are those its character file gave (kept by the party system for the
    /// players it built, the world's character file for the starting character), else the defaults of `npc` §2.
    /// Rev 20: a player built without reading its file (restored from a save or a world file) has the
    /// defaults: the restore forgets the kept limits of its id ([`Handle::forget_file_limits`]) and the world's
    /// character no longer gives the restored starting character any (`World::character_limits`).
    fn stat_limit_inputs(&self, a: Guid, k: usize) -> Option<StatLimitInputs> {
        let (is_player, from_character, pools) = self.on(a, |r, ti, i| {
            let t = &r.world.things[ti];
            let is_player = i.codex.type_value("PLAYER") == Some(t.thing_type);
            let from_character = match &t.key {
                // `natives actor` rev 20 §4.2: not for a starting character restored from a save.
                vtm_game::world::Key::Player(n) if is_player && r.world.character_limits => r
                    .world
                    .character
                    .as_ref()
                    .filter(|c| String::from_utf8_lossy(&c.name).eq_ignore_ascii_case(n))
                    .and_then(|c| {
                        let name = i.codex.stat_name(k as i32)?;
                        let s = vtm_formats::ent::npc::STATS
                            .iter()
                            .position(|&s| s == name)?;
                        Some((c.stats[s].min, c.stats[s].max))
                    }),
                _ => None,
            };
            (is_player, from_character, (t.stats[16], t.stats[18]))
        })?;
        let own =
            if is_player {
                let kept = self.rpg().and_then(|r| r.party.host.stat_limits(a, k));
                Some(kept.or(from_character).unwrap_or_else(|| {
                    (0.0, vtm_game::rpg::party::file::npc_default_max(k as i32))
                }))
            } else {
                None
            };
        let cap = if is_player {
            10000.0
        } else {
            self.clan_of(a)
                .and_then(|c| {
                    self.run(|_, i| i.tables.clans.get(&c).and_then(|c| c.stats.get(k).copied()))
                        .flatten()
                })
                .filter(|&c| c != -1.0)
                .unwrap_or(10000.0)
        };
        Some(StatLimitInputs { own, cap, pools })
    }

    fn set_stat_compared(
        &self,
        a: Guid,
        layer: Layer,
        stat: i32,
        v: f32,
        native_rules: bool,
        requested: Option<f32>,
    ) {
        let k = stat as usize;
        if k >= 19 {
            return;
        }
        // §4.2 limits (rev 16, Q620): a player character's own minimum and maximum, another actor's 0 and cap; blood
        // and mana then stored again from the requested value within the current pools (`stat_limited`).
        let Some(inputs) = self.stat_limit_inputs(a, k) else {
            return;
        };
        let v = stat_limited(k, v, inputs);
        match layer {
            Layer::Current => {
                // `natives actor` §4.2, §4.3: the base value is kept apart from the current one (O: `SetActorStat(0,
                // −5)` on a szlachta stores 0, the base stays 20); the first write of a current value keeps the base it
                // had, so a stat effect's end goes back to it.
                let stats = self
                    .on(a, |r, ti, _| r.world.things[ti].stats)
                    .unwrap_or([0.0; 19]);
                self.aext(a, |e| {
                    e.base.get_or_insert(stats);
                });
                let before = self
                    .on(a, |r, ti, _| {
                        let t = &mut r.world.things[ti];
                        let old = t.stats[k];
                        t.stats[k] = v;
                        old
                    })
                    .unwrap_or(0.0);
                if k == 7 {
                    self.humanity_set(a, before, v, requested);
                }
                // §4.3 `blood` (rev 12 context, `party` §2.4 rev 9): a human without `THING_AF_NOBLEED` whose
                // blood becomes 0 dies; a vampire or ghoul whose blood falls to 20 % of the pool barks `vox_lowblood`
                // when it can bark. The disciplines system runs these rules itself after its own stores.
                // §4.3 `frenzy`: a human or monster gets 0; a vampire or ghoul the frenzy rules of §6.2 (enter at
                // 100 or more unless staked, leave at 25 or less unless permanently frenzied) and `vox_nearfrenzy`
                // when the value crosses 80 upward. Also for the kill's recompute.
                if (k == 6 || k == 8)
                    && native_rules
                    && let Some(r) = self.rpg()
                {
                    r.disc.stat_changed(self, a, stat, before);
                }
                // `items` rev 14 §10: a player's manipulation changed while a shop is open: the trade list is
                // built again for the controlled character with the new prices.
                if k == 12
                    && before != v
                    && let Some(r) = self.rpg()
                {
                    r.items.manipulation_changed(a);
                }
            }
            Layer::Base => {
                let stats = self
                    .on(a, |r, ti, _| r.world.things[ti].stats)
                    .unwrap_or([0.0; 19]);
                self.aext(a, |e| e.base.get_or_insert(stats)[k] = v);
            }
        }
    }

    /// "Can bark": the actor is not in a conversation (`THING_AF2_CONVERSATION`
    /// clear), no spoken line of it is playing ([`SpokenLine::playing`] on the game clock), and the game is in play or
    /// map mode ([`Handle::play_or_map_mode`]).
    pub(crate) fn can_bark(&self, a: Guid) -> bool {
        !self.af2(a, "CONVERSATION") && !self.spoken_line_playing(a) && self.play_or_map_mode()
    }

    /// The actor's spoken line.
    fn spoken_line(&self, a: Guid) -> SpokenLine {
        self.st()
            .sys
            .actor
            .ext
            .get(&a)
            .map(|e| e.spoken)
            .unwrap_or_default()
    }

    /// A spoken line of the actor is playing at the current game time.
    pub(crate) fn spoken_line_playing(&self, a: Guid) -> bool {
        let now = self.st().game_ms;
        self.spoken_line(a).playing(now)
    }

    /// A voice start on `a` (a foley `voice` sound played on it, a `CodexSound` start with flag 0x100) does not start
    /// now: `a` is an actor or player whose spoken line plays and the game time is before its end.
    pub(crate) fn spoken_line_refuses(&self, a: Guid) -> bool {
        let now = self.st().game_ms;
        self.is_living(a) && self.spoken_line(a).refuses_voice(now)
    }

    /// A spoken line of `duration_ms` starts on `a` now (nothing for a thing that is not an actor or player).
    pub(crate) fn start_spoken_line(&self, a: Guid, duration_ms: u64) {
        if !self.is_living(a) {
            return;
        }
        let now = self.st().game_ms;
        self.st()
            .sys
            .actor
            .ext
            .entry(a)
            .or_default()
            .spoken
            .start(now, duration_ms);
    }

    /// An actor or player thing.
    fn is_living(&self, a: Guid) -> bool {
        self.on(a, |r, ti, i| {
            let ty = Some(r.world.things[ti].thing_type);
            ty == i.codex.type_value("ACTOR") || ty == i.codex.type_value("PLAYER")
        })
        .unwrap_or(false)
    }

    /// The character pane is filled for `p`: queued for the UI,
    /// which applies it whether the pane is open or closed.
    pub(crate) fn fill_character_pane(&self, p: Guid) {
        if p != 0 {
            self.0.ui.borrow_mut().char_fills.push(p);
        }
    }

    /// "Play or map mode": the game mode (the world view, also under the escape
    /// menu and the save and load screens) or its paused form (the city map, the trade screen, the advancement
    /// screen, the options hub and its pages, a left-half and a right-half pane together), not the main menu or the
    /// loading screen (a video runs no game update).
    pub(crate) fn play_or_map_mode(&self) -> bool {
        let ui = self.0.ui.borrow();
        !ui.open.iter().any(|p| MENU_SCREENS.contains(&p.as_str()))
    }

    /// "Play or map mode" as `party` rev 12 §6.3 reads it for the character pane's fill at a change of the
    /// controlled character: the same test as the bark test's (`natives actor` §4.3,
    /// [`Handle::play_or_map_mode`]), the game mode and its paused form, the advancement screen and the option pages
    /// included.
    pub(crate) fn party_fill_mode(&self) -> bool {
        self.play_or_map_mode()
    }

    /// `SetActorStat(humanity)` (natives_actor §4.3): an actor with `THING_AF_HUMANITYTRACK` whose humanity becomes
    /// exactly 0 has its action cancelled, a vampire or ghoul plays the humanity-loss motion and
    /// `vox_lostallhumanity`, and the humanity end request is made. Then the value before
    /// the call is compared with the requested one: a gain barks `vox_gainhumanity`; a loss writes `RPG_HUMANITYLOST`
    /// for the controlled character (box colour, `hud` §15.1) and barks `vox_lowhumanity` (below 20) or
    /// `vox_losthumanity`.
    fn humanity_set(&self, a: Guid, before: f32, stored: f32, requested: Option<f32>) {
        let (track, kind) = self
            .on(a, |r, ti, i| {
                let t = &r.world.things[ti];
                (
                    t.actor_flags & i.codex.actor_flag("HUMANITYTRACK") != 0,
                    t.actor_kind,
                )
            })
            .unwrap_or((false, 2));
        let in_conv = self.af2(a, "CONVERSATION");
        let vampire_or_ghoul = matches!(kind, 0 | 1);
        let bark = |word: &str| {
            if !in_conv && let Some(ev) = vtm_formats::ent::foley::event_of(word.as_bytes()) {
                self.play_foley_event(a, i32::from(ev.index()));
            }
        };
        // "Can bark": no spoken line of the actor is playing, so the loss bark is not made over the scream.
        let mut screaming = false;
        if track && stored == 0.0 && before != 0.0 {
            self.combat_cancel(a);
            if vampire_or_ghoul {
                if let Some((m, _)) = vtm_formats::nms::motion_id(b"humanitylost") {
                    vtm_game::services::thing::Animation::play_motion(
                        self,
                        a,
                        i32::from(m),
                        false,
                        30.0,
                    );
                }
                bark("vox_lostallhumanity");
                screaming = true;
            }
            self.st().sys.misc.humanity_end = true;
        }
        // The comparison belongs to the native (none for the kill's recompute, `combat` §12).
        let Some(requested) = requested else {
            return;
        };
        if requested == before {
            return;
        }
        if requested > before {
            bark("vox_gainhumanity");
            return;
        }
        let controlled = self
            .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
            .flatten();
        if controlled == Some(a) {
            let name = self
                .rpg()
                .map(|r| vtm_game::rpg::party::PartyHost::name(&r.party.host, a))
                .unwrap_or_default();
            if let Some(text) = self.string_table(b"RPG_HUMANITYLOST") {
                let line = String::from_utf8_lossy(&text).replacen("%P", &name, 1);
                self.log_print(line.as_bytes(), None);
            }
        }
        if screaming {
            return;
        }
        bark(if requested < 20.0 {
            "vox_lowhumanity"
        } else {
            "vox_losthumanity"
        });
    }

    /// The end of a frame with a humanity end request: every member gets
    /// `THING_AF_DEAD` (only the flag), the members at humanity exactly 0 are named (slot order) by the notice.
    pub fn humanity_end_step(&self) {
        if !std::mem::take(&mut self.st().sys.misc.humanity_end) {
            return;
        }
        let Some(rpg) = self.rpg() else { return };
        let members = rpg.party.members();
        let mut at_zero = Vec::new();
        for &m in &members {
            let zero = self
                .on(m, |r, ti, i| {
                    let t = &mut r.world.things[ti];
                    t.actor_flags |= i.codex.actor_flag("DEAD");
                    t.stats[7] == 0.0
                })
                .unwrap_or(false);
            if zero {
                at_zero.push(m);
            }
        }
        rpg.party.humanity_lost(&at_zero);
    }
}

impl Handle {
    /// `save` rev 18 "Dead actors" (record maintenance item 2): `THING_FLAG_MODIFIED` and
    /// `THING_FLAG_EVERMODIFIED` set together on a live thing, in single play only by the killing of an actor (before the
    /// scripts are told of the death), an aura change by `SetActorPredefinedAura`, a team or original-team change by
    /// `SetActorTeam` / `SetActorOriTeam` and the console's `team` command. Nothing clears them.
    pub(crate) fn mark_modified(&self, a: Guid) {
        self.on(a, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("MODIFIED") | i.codex.flag("EVERMODIFIED");
        });
    }
}
