//! The developer console in the live engine (m6-int-scn; `console`): `impl ConsoleGame for Handle`, the
//! console of the run ([`vtm_game::ui::console::Console`], kept in [`super::Live`]), and the entry points of the UI
//! (`Request::ConsoleCommand`, the pane's history and completion hooks) and of `CodexConsole.Execute`.

use std::collections::HashMap;
use vtm_game::services::actor::ActorRecord;
use vtm_game::services::actor::IntField;
use vtm_game::services::misc::Party;
use vtm_game::services::seq::Chronicle;
use vtm_game::services::thing::{Movement, ThingRegistry};

use vtm_game::rpg::disciplines::world::Flag;
use vtm_game::services::actor::{ActorDisciplines, ActorEffects, ActorStats};
use vtm_game::services::misc::MusicAmbient;
use vtm_game::services::seq::LocationSequence;
use vtm_game::ui::console::{
    ClsInfo, ConsoleGame, Effect, EmitError, Setting, StreamKind, Switch, Totals,
};
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::{EffectStart, Layer, Magnitude};
use vtm_script::natives::misc::Loop;

/// `Codex.AIMAIN_FLAG_PAUSED` (natives_codex §14): no AI thinks while it is set.
pub(crate) const AI_PAUSED: i32 = 1;
/// The effect of `speed`.
const SPEED_CHEAT: &str = "ef_speedcheat";
/// The template of `emit`.
const TEST_EMITTER: &[u8] = b"testemitter";
/// The sound cache size at program start.
pub(crate) const SOUND_CACHE_START: u32 = 8_000_000;
/// The effect types of the detection and hiding levels.
pub const DETECT_KIND: u32 = 20;
pub const HIDE_KIND: u32 = 19;
/// The `detailFlags` values of `vertexlight`, `lightblobs` and `sky`.
const DETAIL_VERTEX_LIGHT: u32 = 1;
const DETAIL_NO_LIGHT_BLOBS: u32 = 4;
const DETAIL_NO_SKY: u32 = 8;

/// The loop of a console stream command.
fn loop_of(kind: StreamKind) -> Loop {
    match kind {
        StreamKind::Ambient => Loop::Ambient,
        StreamKind::Music => Loop::Music,
    }
}

use super::Handle;

/// `ambientvolume n` (rev 5, Q254): the percent law L of `natives misc` §4.5 (the single-precision number nearest to
/// p × f32(0.01)) for p = n read as an unsigned 32-bit number, without the native's limit of 100.
fn unlimited_level(n: i32) -> f32 {
    (f64::from(n as u32) * f64::from(0.01f32)) as f32
}

/// The console's settings in force for the run, with the values of the goldens' set-up.
pub struct Settings {
    values: HashMap<Setting, f64>,
    /// The §7 switches that are on (`freeammo`, `freecasting`, `noitemstatchecks`, `combatmessages`, …); every switch
    /// is off at program start.
    switches: std::collections::HashSet<Switch>,
    /// The game's paused state of `pause` / `resume`.
    pub paused: bool,
    /// The aura text of the game's player character (`aura`, rev 3; no other single-player effect).
    pub aura: Option<Vec<u8>>,
    /// The frame-rate cap in ms per frame (`maxfps`); `None` and `Some(0)` both mean no cap.
    pub frame_cap: Option<i32>,
    /// The 3-D audio room type of `roomtype` (rev 5, Q254: below 26; no audible effect, `mixer` §9).
    pub room_type: Option<i32>,
    /// The detection (effect type 20) and hiding (19) levels `setdetect` / `sethide` set (rev 5, Q253), by (thing,
    /// type): in force until the next recompute of that type from the thing's effects
    /// ([`Settings::effects_recomputed`]).
    levels: HashMap<(Guid, u32), f32>,
    /// `maxThingShadows` and `maxDecals` of the render configuration.
    pub max_thing_shadows: u32,
    pub max_decals: u32,
    /// `maxThingLights` of the render configuration, changed by `thinglights`.
    pub max_thing_lights: u32,
    /// `modelLODScale`, `modelLODMinDist`, `modelLODMin`, `modelLODMax` of the render configuration.
    pub lod: render::world3d::lod::Settings,
}

impl Default for Settings {
    fn default() -> Settings {
        let mut values = HashMap::new();
        // O (`m36`): `LODFactor = 0.010000.` at the developer start.
        values.insert(Setting::LodFactor, f64::from(0.01f32));
        // Rev 3 (O, `m6/console_probe7` p01, p09): shadow 3 0.15 3 1600 3000; 6 opened locations.
        values.insert(Setting::ShadowType, 3.0);
        for (i, p) in [0.15f32, 3.0, 1600.0, 3000.0].iter().enumerate() {
            values.insert(Setting::ShadowParam(i as u8), f64::from(*p));
        }
        values.insert(Setting::MaxOpenedLocations, 6.0);
        // The engine draws head models and particles.
        values.insert(Setting::Heads, 1.0);
        values.insert(Setting::Particles, 1.0);
        // Rev 5: the sound cache size at program start.
        values.insert(Setting::SoundCache, f64::from(SOUND_CACHE_START));
        Settings {
            values,
            switches: std::collections::HashSet::new(),
            paused: false,
            aura: None,
            frame_cap: None,
            room_type: None,
            levels: HashMap::new(),
            max_thing_shadows: 1,
            max_decals: 500,
            max_thing_lights: 4,
            lod: render::world3d::lod::Settings::default(),
        }
    }
}

impl Settings {
    fn get(&self, s: Setting) -> f64 {
        match s {
            // `numshadows` and `thinglights` read the render values in force.
            Setting::NumShadows => f64::from(self.max_thing_shadows),
            Setting::ThingLights => f64::from(self.max_thing_lights),
            _ => self.values.get(&s).copied().unwrap_or(0.0),
        }
    }

    fn set(&mut self, s: Setting, v: f64) {
        match s {
            // `numshadows n` (n at most 10, a negative n stores 0) and `thinglights n` (0 … 8) change the limits the
            // scene uses.
            Setting::NumShadows => self.max_thing_shadows = v.max(0.0) as u32,
            Setting::ThingLights => self.max_thing_lights = v.max(0.0) as u32,
            _ => {
                self.values.insert(s, v);
            }
        }
    }

    /// The detection (`kind` 20) or hiding (19) level `setdetect` / `sethide` set on the thing and still in force
    /// (rev 5, Q253), `None` when the thing's effects give the level.
    pub fn level_override(&self, thing: Guid, kind: u32) -> Option<f32> {
        self.levels.get(&(thing, kind)).copied()
    }

    /// An effect of type `kind` started or ended on the thing and its combined value was recomputed (rev 5, Q253):
    /// a level `setdetect` / `sethide` set is replaced by it.
    pub fn effects_recomputed(&mut self, thing: Guid, kind: u32) {
        self.levels.remove(&(thing, kind));
    }

    /// Whether a §7 switch is on.
    pub fn switch(&self, s: Switch) -> bool {
        self.switches.contains(&s)
    }

    fn set_switch(&mut self, s: Switch, on: bool) {
        if on {
            self.switches.insert(s);
        } else {
            self.switches.remove(&s);
        }
    }

    /// The shadow values of the render configuration read at start-up (`world` §13.1 "Shadow settings",
    /// rev 7): `shadowMode`, `shadowDetail`, `shadowHeight`, `shadowFullDist`, `shadowMaxDist` (the console `shadow`
    /// command changes them for the session), `maxThingShadows`, and `maxDecals`.
    pub fn configure_render(&mut self, r: &vtm_formats::config::RenderValues) {
        self.set(Setting::ShadowType, f64::from(r.shadow_mode));
        for (i, v) in [
            r.shadow_detail,
            r.shadow_height,
            r.shadow_full_dist,
            r.shadow_max_dist,
        ]
        .iter()
        .enumerate()
        {
            self.set(Setting::ShadowParam(i as u8), f64::from(*v));
        }
        self.max_thing_shadows = r.max_thing_shadows;
        self.max_decals = r.max_decals;
        self.max_thing_lights = r.max_thing_lights;
        self.lod = render::world3d::lod::Settings {
            scale: r.model_lod_scale,
            min_dist: r.model_lod_min_dist,
            min: r.model_lod_min,
            max: r.model_lod_max,
        };
    }

    /// The shadow settings in force: the five values of the configuration or of the last `shadow` command.
    pub fn shadow(&self) -> render::world3d::shadow::Settings {
        let p = |i: u8| self.get(Setting::ShadowParam(i)) as f32;
        render::world3d::shadow::Settings {
            max_shadows: self.max_thing_shadows,
            ..render::world3d::shadow::Settings::default()
        }
        .with_five(
            self.get(Setting::ShadowType).max(0.0) as u32,
            p(0),
            p(1),
            p(2),
            p(3),
        )
    }
}

impl Handle {
    /// A line confirmed in the console pane or given to `CodexConsole.Execute` (natives_codex §17.4): it enters
    /// the history and is interpreted. Whether it named a known command.
    pub fn console_line(&self, line: &[u8]) -> bool {
        let mut console = std::mem::replace(
            &mut *self.0.console.borrow_mut(),
            vtm_game::ui::console::Console::new(),
        );
        let mut game = self.clone();
        let known = console.execute(line, &mut game);
        *self.0.console.borrow_mut() = console;
        known
    }

    /// The history key `[` / `]`: the line to show, `None` with an empty history.
    pub fn console_recall(&self, ch: u8) -> Option<Vec<u8>> {
        self.0.console.borrow_mut().recall(ch)
    }

    /// Sets a discipline of the thing to a **stored** level (`adddiscipline` 1, `addalldisciplines` n, §7 rev 5,
    /// Q246), as the engine's own level setting (`disciplines` §2.1: −1 … 4; a discipline the thing has keeps
    /// its instance). The status bar's discipline slots are redrawn.
    fn learn_discipline(&self, thing: Guid, name: &str, stored: i32) -> bool {
        let ok = ActorDisciplines::set_discipline_level(self, thing, name, stored.clamp(-1, 4));
        if ok {
            let mut ui = self.0.ui.borrow_mut();
            ui.hud_slots_dirty = true;
            ui.panes_changed = true;
        }
        ok
    }

    /// `addalldisciplines n`: every discipline of every group (`game.ndd` order) at the stored level n.
    fn add_all_disciplines(&self, thing: Guid, n: i32) {
        let Some(r) = self.rpg() else { return };
        let names: Vec<String> = r
            .disc
            .catalogue
            .disciplines
            .iter()
            .filter(|d| {
                r.disc
                    .catalogue
                    .groups
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&d.group))
            })
            .map(|d| d.name.clone())
            .collect();
        drop(r);
        for name in names {
            self.learn_discipline(thing, &name, n);
        }
    }

    /// `revive`: when the controlled character is a player character in the party, the end notice
    /// that stands is removed (only that screen message), so a later party-dead notice can be
    /// made again; then, for any controlled character, `ReviveActor(1, 1)` (natives_actor §4.5, also when alive): the
    /// one revival path of the native ([`Handle::revive_actor`]: the combat system's part, the AI's, §3.6, and the rest).
    fn console_revive(&self, p: Guid) {
        let party_player = vtm_game::services::misc::Party::in_party(self, p)
            && ConsoleGame::thing_type(self, p) == vtm_game::services::codex::thing_type::PLAYER;
        if party_player && std::mem::take(&mut self.st().sys.misc.end_notice) {
            self.0
                .ui
                .borrow_mut()
                .commands
                .push(super::UiCommand::RemoveEndNotice);
        }
        self.revive_actor(p, 1.0, 1.0);
    }

    /// `say <sound>`: the sound played at the controlled character as a script sound on a thing,
    /// full volume, once.
    fn say(&self, p: Guid, name: &[u8]) {
        use vtm_game::services::misc::{Placement, VoiceStart};
        let name = String::from_utf8_lossy(name).into_owned();
        if name.is_empty() || !self.sound_exists(&name) {
            return;
        }
        self.st().sys.misc.pending_name = name;
        self.start_script_sound(&VoiceStart {
            placement: Placement::AtThing {
                thing: p,
                min_dist: 0.0,
                max_dist: 0.0,
            },
            level: 1.0,
            flags: 0,
        });
    }

    /// `speed n`: every party member's `ef_speedcheat` ends, and with n > 0 starts again at level n − 1
    /// (permanent).
    fn speed_cheat(&self, n: i32) {
        use vtm_script::natives::actor::EffectKey;
        let key = EffectKey::Name(SPEED_CHEAT.to_owned());
        for m in vtm_game::services::misc::Party::party(self) {
            while ActorEffects::remove_effect(self, m, &key) {}
            if n > 0 {
                ActorEffects::add_effect(
                    self,
                    m,
                    &EffectStart {
                        name: SPEED_CHEAT.to_owned(),
                        duration_ms: 0,
                        magnitude: Magnitude::Level(n - 1),
                        creator: 0,
                        flags: 0,
                        iparam: 0,
                        fparam: 0.0,
                    },
                );
            }
        }
    }

    /// `setdetect` / `sethide` (rev 5, Q253): the level (the low byte, already cut) is in force at once and stays
    /// until the next recompute of the effects of that type on the thing.
    fn set_level(&self, p: Guid, kind: u32, n: i32) {
        self.0
            .console_settings
            .borrow_mut()
            .levels
            .insert((p, kind), n as f32);
    }

    /// `sky`, `lightblobs`, `vertexlight` (rev 5 §7.1): a `detailFlags` value of the render settings in force.
    fn detail_flag(&self, value: u32, set: bool) {
        self.0
            .ui
            .borrow_mut()
            .commands
            .push(super::UiCommand::DetailFlag { value, set });
    }

    /// `soundcache n` (rev 5, Q254): every playing sound stops (Q402 default: as the engine's stop of every sound,
    /// the music and ambient streams included).
    fn stop_every_sound(&self) {
        let Some(snd) = self.0.sound.borrow().clone() else {
            return;
        };
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut().stop_all(&mut log, t);
        self.st().streams.extend(log.events);
    }

    pub(crate) fn controlled_guid(&self) -> Option<Guid> {
        let g = self
            .run(|r, _| r.world.party.first().map(|&p| r.guid(p)))
            .flatten()?;
        (g != 0).then_some(g)
    }
}

impl ConsoleGame for Handle {
    fn print(&mut self, line: &[u8]) {
        self.log_print(line, None);
    }

    fn clear_log(&mut self) {
        self.st().sys.codex.log.clear();
    }

    fn clipboard_text(&self) -> Option<Vec<u8>> {
        None
    }

    /// The current player of natives_misc §3.1 (the party member the user controls).
    fn controlled(&self) -> Option<Guid> {
        self.controlled_player().or_else(|| self.controlled_guid())
    }

    fn first_party_member(&self) -> Option<Guid> {
        self.controlled_guid()
    }

    fn party_current_member(&self) -> Option<Guid> {
        self.controlled_player()
    }

    fn thing_exists(&self, thing: Guid) -> bool {
        self.on(thing, |r, ti, _| !r.gone[ti]).unwrap_or(false)
    }

    fn thing_type(&self, thing: Guid) -> i32 {
        self.on(thing, |r, ti, _| r.world.things[ti].thing_type)
            .unwrap_or(-1)
    }

    /// The display name (the dump's `name`): a player's name as the party system gives it,
    /// else the key name or the template.
    fn display_name(&self, thing: Guid) -> Vec<u8> {
        if let Some(r) = self.rpg() {
            let n = vtm_game::rpg::party::host::PartyHost::name(&r.party.host, thing);
            if !n.is_empty() {
                return n.into_bytes();
            }
        }
        self.on(thing, |r, ti, _| match &r.world.things[ti].key {
            vtm_game::world::Key::Player(n) => n.clone().into_bytes(),
            _ => r.world.things[ti].tmpl.clone().into_bytes(),
        })
        .unwrap_or_default()
    }

    fn template_name(&self, thing: Guid) -> Vec<u8> {
        self.on(thing, |r, ti, _| {
            r.world.things[ti].tmpl.clone().into_bytes()
        })
        .unwrap_or_default()
    }

    fn position(&self, thing: Guid) -> [f32; 3] {
        Movement::position(self, thing)
    }

    fn sector(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |r, ti, _| {
            r.world.things[ti].sector.map(|s| s as i32)
        })
        .flatten()
    }

    /// The standing polygon of movement §9.2 as the walker keeps it: (sector, index in the sector's surface list).
    fn standing_polygon(&self, thing: Guid) -> Option<(i32, i32)> {
        self.on(thing, |r, ti, _| {
            r.sim.things[ti]
                .standing
                .map(|p| (p.sector as i32, p.surface as i32))
        })
        .flatten()
    }

    fn set_invulnerable(&mut self, thing: Guid, on: bool) {
        let bit = self
            .run(|_, i| i.codex.actor_flag("INVUL") as i32)
            .unwrap_or(0);
        let w = self.int_field(thing, IntField::Flags);
        self.set_int_field(thing, IntField::Flags, if on { w | bit } else { w & !bit });
    }

    fn award_experience(&mut self, player: Guid, xp: i32) {
        Party::award_experience(self, player, xp);
    }

    fn net_slot_player(&self, slot: i64) -> Option<Option<(Guid, Vec<u8>)>> {
        let ui = self.0.ui.borrow();
        let net = ui.net.borrow();
        if !net.hosting() || !self.0.net_host.get() {
            return None;
        }
        let h = &net.host;
        let found = h
            .own
            .iter()
            .chain(h.players.values())
            .find(|p| i64::from(p.slot) == slot && (0..8).contains(&slot))
            .map(|p| (p.thing as Guid, p.name.clone()));
        Some(found)
    }

    fn add_experience_to_spend(&mut self, player: Guid, xp: i32) {
        if let Some(r) = self.rpg() {
            let mut e = r.party.experience(player);
            e.available = e.available.wrapping_add(xp);
            r.party.set_experience(player, e);
        }
    }

    fn money(&self, _thing: Guid) -> i32 {
        match self.rpg() {
            Some(r) => r.items.money(),
            None => self.run(|r, _| r.world.gold as i32).unwrap_or(0),
        }
    }

    fn set_money(&mut self, _thing: Guid, money: i32) {
        match self.rpg() {
            Some(r) => r.items.set_money(money),
            None => {
                self.run(|r, _| r.world.gold = money.into());
            }
        }
    }

    fn template_exists(&self, name: &[u8]) -> bool {
        self.run(|_, i| i.tables.templates.get(&name.to_ascii_lowercase()).is_some())
            .unwrap_or(false)
    }

    fn spawn_at(&mut self, at: Guid, template: &[u8]) -> Guid {
        ThingRegistry::spawn(self, at, &String::from_utf8_lossy(template))
    }

    fn chronicle_flag(&self, bit: usize) -> bool {
        Chronicle::chronicle_flag(self, bit)
    }

    fn set_chronicle_flag(&mut self, bit: usize, on: bool) {
        Chronicle::set_chronicle_flag(self, bit, on);
    }

    fn num_locations(&self) -> i32 {
        Chronicle::num_locations(self)
    }

    fn location_name(&self, loc: i32) -> Vec<u8> {
        Chronicle::location_name(self, loc).into_bytes()
    }

    fn change_scene(&mut self, loc: i32, scene: &[u8]) {
        Chronicle::change_scene(self, loc, scene);
    }

    /// `changechronicle`: as `ChangeChronicle(file)` (natives_seq §6.2) when the chronicle file exists.
    fn change_chronicle(&mut self, file: &[u8]) -> bool {
        let name = vtm_formats::story_text::cut(file, vtm_formats::story_text::NAME_MAX).to_vec();
        let exists = !name.is_empty()
            && self
                .run(|_, i| {
                    i.res
                        .open_resource(
                            &i.fs,
                            &vtm_formats::archive::Resource::ChronicleExists(&name),
                        )
                        .is_some()
                })
                .unwrap_or(false);
        if exists {
            LocationSequence::request_change_chronicle(self, &name);
        }
        exists
    }

    fn cls_info(&self) -> ClsInfo {
        ClsInfo::default()
    }

    /// `adddiscipline`: the stored level 1 (the message's "level 2" counts from 1).
    fn add_discipline(&mut self, thing: Guid, name: &[u8]) -> Option<Vec<u8>> {
        let r = self.rpg()?;
        let n = String::from_utf8_lossy(name).into_owned();
        let def = r.disc.catalogue.find(&n)?;
        let shown = r.disc.catalogue.get(def).name.clone();
        drop(r);
        self.learn_discipline(thing, &shown, 1)
            .then(|| shown.into_bytes())
    }

    fn cast_discipline(&mut self, thing: Guid, name: &[u8]) -> Option<Vec<u8>> {
        let r = self.rpg()?;
        let n = String::from_utf8_lossy(name).into_owned();
        if r.disc.discipline_level(thing, &n) < -1 {
            return None;
        }
        vtm_game::services::actor::ActorDisciplines::cast(
            self,
            thing,
            &n,
            vtm_script::natives::actor::CastTarget::None,
        );
        Some(n.into_bytes())
    }

    /// `autoswitchtest`: the first carried weapon (inventory order) that is not worn is wielded as the weapon
    /// switch of `items` §4.1 wields it; `None` without such a weapon.
    fn switch_weapon(&mut self, thing: Guid) -> Option<bool> {
        use vtm_game::rpg::items::Place;
        use vtm_game::rpg::items::data::thing_type::WEAPON;
        let r = self.rpg()?;
        let item = r.items.inventory(thing).into_iter().find(|&i| {
            r.items.item(i).is_some_and(|it| {
                it.template.thing_type == Some(WEAPON) && !matches!(it.place, Place::Worn { .. })
            })
        })?;
        Some(r.items.switch_weapon(thing, item))
    }

    /// `emit`: the template `testemitter` created at the thing as `SpawnThing` does. A particle name would be
    /// written into the template for this and later lines; the engine's templates are read-only data, so a given
    /// name is reported as missing from the template (engine gap, VERIFICATION §3).
    fn emit(&mut self, thing: Guid, particle: Option<&[u8]>) -> Result<(), EmitError> {
        if !self.template_exists(TEST_EMITTER) {
            return Err(EmitError::NoTemplate);
        }
        if particle.is_some() {
            return Err(EmitError::NoParticle);
        }
        if ThingRegistry::spawn(self, thing, std::str::from_utf8(TEST_EMITTER).unwrap_or("")) == 0 {
            return Err(EmitError::NoTemplate);
        }
        Ok(())
    }

    /// `playambient` / `playmusic`: the stream starts as the scene's ambient loop or music.
    fn play_stream(&mut self, kind: StreamKind, name: &[u8]) -> bool {
        let name = String::from_utf8_lossy(name).into_owned();
        MusicAmbient::start_loop(self, loop_of(kind), &name)
    }

    fn string_text(&self, key: &[u8]) -> Vec<u8> {
        self.string_table(key).unwrap_or_default()
    }

    fn team(&self, thing: Guid) -> (i32, i32) {
        (
            self.int_field(thing, IntField::Team),
            self.int_field(thing, IntField::OriTeam),
        )
    }

    /// `totals`: over every thing of the world the user is in (world order), an actor or player that
    /// is not invulnerable and not a friend of the controlled character adds its experience value to
    /// XP, dead ones included, and its drop is made as at a kill
    /// and removed at once; a money item adds its amount to $$, another item, weapon or armour its owned worth
    /// to item val; an item, weapon or armour lying in the world adds the same way. Each sum is a 32-bit integer.
    fn totals(&self) -> Totals {
        use vtm_game::services::codex::thing_type::{ACTOR, ARMOR, ITEM, PLAYER, WEAPON};
        let Some(ctl) = ConsoleGame::controlled(self) else {
            return Totals::default();
        };
        let things: Vec<(Guid, i32, bool)> = self
            .run(|r, i| {
                let invul = i.codex.actor_flag("INVUL");
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti])
                    .map(|ti| {
                        let t = &r.world.things[ti];
                        (r.guid(ti), t.thing_type, t.actor_flags & invul != 0)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(rpg) = self.rpg() else {
            return Totals::default();
        };
        let (mut xp, mut money, mut items) = (0i32, 0i32, 0i32);
        let mut add = |value: Option<(bool, i32)>| match value {
            Some((true, n)) => money = money.wrapping_add(n),
            Some((false, n)) => items = items.wrapping_add(n),
            None => {}
        };
        for (g, ty, invul) in things {
            match ty {
                ACTOR | PLAYER => {
                    if invul || vtm_game::ai::perception::is_friend(self, ctl, g) {
                        continue;
                    }
                    xp = xp.wrapping_add(self.int_field(g, IntField::XpValue));
                    if let Some(d) = rpg.items.actor_drop(g) {
                        add(rpg.items.totals_value(d));
                        rpg.items.remove_made(d);
                    }
                }
                ITEM | WEAPON | ARMOR => {
                    let loose = rpg
                        .items
                        .item(g)
                        .is_some_and(|it| it.place == vtm_game::rpg::items::Place::Loose);
                    if loose {
                        add(rpg.items.totals_value(g));
                    }
                }
                _ => {}
            }
        }
        Totals {
            xp: i64::from(xp),
            money: i64::from(money),
            items: i64::from(items),
        }
    }

    fn setting(&self, setting: Setting) -> f64 {
        self.0.console_settings.borrow().get(setting)
    }

    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::Advance(a, b) => {
                self.deliver_now(&vtm_script::events::Event::advance(a, b));
            }
            Effect::DamageSelf(g, amount, t) => self.native_damage(g, amount, t, g),
            Effect::SetActorType(g, t) => self.set_int_field(g, IntField::Type, t),
            Effect::AddAllDisciplines(p, n) => self.add_all_disciplines(p, n),
            // `party` §5.1: the advancement screen for the player, as `Advance` opens it.
            Effect::NetAdvancement(k, ctl) => {
                if self.net_hosting() {
                    if let Some(p) = u8::try_from(k).ok().and_then(|k| self.net_slot_player(k)) {
                        self.net_advancement(p);
                    }
                } else if ctl != 0
                    && let Some(r) = self.rpg()
                {
                    r.party.open_advancement(ctl);
                }
            }
            Effect::OpenAdvancement(p) => {
                if let Some(r) = self.rpg() {
                    r.party.open_advancement(p);
                }
            }
            Effect::Switch(Switch::Ai, on) => {
                // natives_codex §14: `ai` sets (off) or clears (on) the AI master pause bit `AIMAIN_FLAG_PAUSED`.
                let mut st = self.st();
                let w = &mut st.sys.codex.ai_main_flags;
                *w = if on { *w & !AI_PAUSED } else { *w | AI_PAUSED };
            }
            Effect::Switch(
                sw @ (Switch::FreeAmmo
                | Switch::FreeCasting
                | Switch::NoItemStatChecks
                | Switch::CombatMessages),
                on,
            ) => self.0.console_settings.borrow_mut().set_switch(sw, on),
            Effect::StartEffect(p, name, seconds, level) => {
                let start = EffectStart {
                    name: name.to_owned(),
                    duration_ms: (seconds * 1000.0) as i32,
                    magnitude: Magnitude::Level(level),
                    creator: 0,
                    flags: 0,
                    iparam: 0,
                    fparam: 0.0,
                };
                ActorEffects::add_effect(self, p, &start);
            }
            Effect::DropCash(p, amount) => {
                if let Some(r) = self.rpg() {
                    r.items.create_money_near(p, amount);
                }
            }
            Effect::Fog([mode, red, green, blue, near, far]) => {
                self.run(|r, _| {
                    let s = &mut r.world.settings;
                    s.fog_mode = mode.max(0.0) as u32;
                    s.fog_colour = [red, green, blue];
                    s.fog_near = near;
                    s.fog_far = far;
                });
            }
            Effect::ZClip(z) => {
                self.run(|r, _| r.world.settings.far_clip = z);
            }
            Effect::Freeze(p, on) => vtm_game::services::thing::Animation::set_frozen(self, p, on),
            Effect::Frenzy(p) => {
                let mesmerized = self.ai_part().is_some_and(|r| {
                    r.ai.ai.mode(p) == Some(vtm_game::ai::consts::Mode::Mesmerized)
                });
                if !mesmerized {
                    let start = EffectStart {
                        name: vtm_script::natives::actor::FRENZY_EFFECT.to_owned(),
                        duration_ms: 0,
                        magnitude: Magnitude::Value(100.0),
                        creator: 0,
                        flags: 0,
                        iparam: 0,
                        fparam: 0.0,
                    };
                    ActorEffects::add_effect(self, p, &start);
                }
            }
            Effect::Jump(loc, entry) => LocationSequence::request_jump(self, loc, entry),
            Effect::Kill(p) => self.native_kill(p, p),
            Effect::Revive(p) => self.console_revive(p),
            Effect::Pack(p) => {
                if let Some(r) = self.rpg() {
                    r.items.repack_pack(p);
                }
            }
            Effect::Paused(on) => self.0.console_settings.borrow_mut().paused = on,
            Effect::Read(p, text) => {
                self.open_reading(None, p, &text);
            }
            Effect::Say(p, name) => self.say(p, &name),
            Effect::Scale(p, ms, xyz) => {
                vtm_game::services::thing::RenderModel::set_scale(self, p, xyz, ms / 1000.0);
            }
            Effect::SetSoak(p, index, value) => {
                // Rev 5: as `SetActorSoak` — the current soak only, until the next recompute of that soak type
                // from its effects (base + effects).
                ActorStats::set_soak(self, p, Layer::Current, index, value);
            }
            Effect::SetTeam(p, team) => self.set_int_field(p, IntField::Team, team),
            Effect::Shell(p, material) => match material {
                // Rev 5: `SetShell(material, 0, 1, 1, 0, 1)` — flags 0, level 1 from the start, no ramp; no
                // argument: `EndShell()`.
                Some(m) => vtm_game::services::thing::RenderModel::set_shell(
                    self,
                    p,
                    &String::from_utf8_lossy(&m),
                    0,
                    1.0,
                    1.0,
                    0.0,
                ),
                None => vtm_game::services::thing::RenderModel::end_shell(self, p),
            },
            Effect::SpeedCheat(n) => self.speed_cheat(n),
            Effect::Stake(p) => {
                if let Some(r) = self.rpg() {
                    if self.rpg_flag(p, Flag::Staked) {
                        r.combat.combat.unstake(self, p);
                    } else {
                        r.combat.combat.stake(self, p, 0);
                    }
                }
            }
            Effect::StopStream(kind) => MusicAmbient::stop_loop(self, loop_of(kind)),
            Effect::TimeScale(scale) => {
                // As `SetTimeScale` (natives_codex §16.1): ≤ 0 and NaN store 0.
                vtm_game::services::codex::Clock::set_time_scale(
                    self,
                    if scale > 0.0 { scale } else { 0.0 },
                );
            }
            // `stcmd2`: the second storyteller callback, which no class of the shipped `Codex.nob` declares.
            Effect::StorytellerText(..) => {}
            Effect::Set(Setting::SoundCache, v) => {
                // Rev 5: every playing sound stops, then the cache size becomes n bytes.
                self.stop_every_sound();
                if let Some(s) = self.0.sound.borrow().clone() {
                    s.borrow_mut().set_cache_size(v.max(0.0) as u64);
                }
                self.0
                    .console_settings
                    .borrow_mut()
                    .set(Setting::SoundCache, v);
            }
            Effect::Set(setting, v) => self.0.console_settings.borrow_mut().set(setting, v),
            Effect::Shadow(t, p) => {
                let mut c = self.0.console_settings.borrow_mut();
                c.set(Setting::ShadowType, f64::from(t));
                for (i, v) in p.iter().enumerate() {
                    c.set(Setting::ShadowParam(i as u8), f64::from(*v));
                }
            }
            Effect::Switch(sw @ (Switch::Heads | Switch::Particles | Switch::Prelights), on) => {
                let setting = match sw {
                    Switch::Heads => Setting::Heads,
                    Switch::Particles => Setting::Particles,
                    _ => Setting::Prelights,
                };
                self.0
                    .console_settings
                    .borrow_mut()
                    .set(setting, f64::from(u8::from(on)));
            }
            // Aimed at the game's player character, not the controlled one (rev 3).
            Effect::AuraText(text) => self.0.console_settings.borrow_mut().aura = Some(text),
            // A 0 ms cap is the same as none.
            Effect::FrameCap(cap) => {
                self.0.console_settings.borrow_mut().frame_cap = cap.filter(|&ms| ms > 0);
            }
            // The storyteller callback: no class of the shipped `Codex.nob` declares it (contract §5.2), so no
            // script receives it.
            Effect::Storyteller { .. } => {}
            // `hands` / `hands off`: the controlled character's hands variant.
            Effect::Hands(p, on) => self.set_hands(p, on),
            // `shapeshift [template]`: the controlled character's shape change (`natives actor`
            // §7.4, flags 0); no argument ends it.
            Effect::ShapeShift(p, template) => {
                use vtm_game::services::actor::ActorDisciplines;
                let _ = match template {
                    Some(t) => self.shape_shift(p, &String::from_utf8_lossy(&t), 0),
                    None => self.end_shape_shift(p),
                };
            }
            // `endgame` and `vault` act as the natives.
            Effect::EndGame => vtm_game::services::seq::LocationSequence::request_end_game(self),
            Effect::Vault(p) => {
                let modern_day = vtm_game::services::seq::Chronicle::info_flags(self)
                    & vtm_script::natives::seq::CHRON_FLAG_MODERNDAY
                    != 0;
                vtm_game::services::seq::LocationSequence::open_vault(self, p, modern_day);
            }
            // Rev 5: `SetAmbientVolume(n)` without the native's limit of 100, n read as an unsigned number (a
            // negative n gives a very large level); a playing ambient voice follows within its ceiling.
            Effect::AmbientVolume(n) => {
                MusicAmbient::set_loop_level(self, Loop::Ambient, unlimited_level(n));
            }
            // Rev 5: exactly `SetMusicVolume(n)`: n outside 0 … 100 (a negative one
            // read as unsigned) gives 100.
            Effect::MusicVolume(n) => {
                let p = if (0..=100).contains(&n) { n } else { 100 };
                MusicAmbient::set_loop_level(
                    self,
                    Loop::Music,
                    vtm_script::natives::misc::level_of_percent(p),
                );
            }
            // Rev 5: stored; the game's reverb is never heard, so nothing reads it.
            Effect::RoomType(n) => self.0.console_settings.borrow_mut().room_type = Some(n),
            // Rev 5: the level at once, until the next recompute of its effect type.
            Effect::SetDetect(p, n) => self.set_level(p, DETECT_KIND, n),
            Effect::SetHide(p, n) => self.set_level(p, HIDE_KIND, n),
            // Rev 5 §7.1: values 8, 4 and 1 of the render settings' `detailFlags` in force.
            Effect::Switch(Switch::Sky, on) => self.detail_flag(DETAIL_NO_SKY, !on),
            Effect::Switch(Switch::LightBlobs, on) => self.detail_flag(DETAIL_NO_LIGHT_BLOBS, !on),
            Effect::Switch(Switch::VertexLight, on) => self.detail_flag(DETAIL_VERTEX_LIGHT, on),
            // Rev 5 §7.1: hidden at program start; the engine draws no frame-rate line (engine gap, VERIFICATION
            // §3), so only the switch is kept.
            Effect::Switch(Switch::FrameRate, on) => self
                .0
                .console_settings
                .borrow_mut()
                .set_switch(Switch::FrameRate, on),
            // Engine gaps: the engine has no system these act on.
            Effect::Gamma(_) => self.todo("ConsoleGame::apply gamma"),
            Effect::ThrowGib(..) => self.todo("ConsoleGame::apply throwgib"),
            // Developer tools (§7: a camera test shot, camera path files, report files, the status bar's
            // storyteller form): their lines are printed by the command; the tools themselves are not part of
            // the engine.
            Effect::CameraTest(..)
            | Effect::CameraPath(..)
            | Effect::DumpEnemyCounts(..)
            | Effect::TotalsReport(..)
            | Effect::StatusTest => self.todo("ConsoleGame::apply developer tool"),
        }
    }
}
