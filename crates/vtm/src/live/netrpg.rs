//! A network game's rules of play in the live world (`messages rpg`, `messages thing` §5, §6.2,
//! `sync model` §2, §3): what the host's world sends when an effect starts or ends, an actor takes damage,
//! dies or is revived, acts (frenzy, feeding), and when a client player's sheet changes; and how a client's world takes
//! the host's messages (the receivers are in [`crate::game`]'s network client).
//!
//! Every send goes through [`Handle::net_send`], which does nothing unless the game hosts a network game in play: single
//! player and a client never send from here.

use vtm_mpnet::msg::{EffectEnd, EffectStart};
use vtm_mpnet::packet::Msg;
use vtm_mpnet::play_msg::{
    Action, Advancement, Create, Damage, Death, Revival, SHEET_IN_STATS, SheetIn,
};
use vtm_mpnet::session::{Out, To};
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::Layer;

use super::Handle;
use vtm_game::services::actor::ActorStats;

/// The effect definition flag "synced only for the owner of the effect" (`effects.ned` header).
pub const EFFECT_OWNER_ONLY: u32 = 0x40;
/// The effect definition flag "not synced to any clients".
pub const EFFECT_NOT_SYNCED: u32 = 0x80;
/// Attack swing `0x0c`.
pub const SWING: u8 = 0x0c;
/// Ranged shot `0x50`.
pub const SHOT: u8 = 0x50;
/// The thing type of a player (`THING_TYPE_PLAYER`).
pub const PLAYER_TYPE: i32 = 7;
/// A prop's second save word as the engine holds it.
pub const PROP_SECOND_WORD: u32 = 0;
/// The thing type of a weapon (`THING_TYPE_WEAPON`).
const THING_WEAPON: i32 = vtm_game::rpg::items::data::thing_type::WEAPON;
/// The thing type of a container (`THING_TYPE_CONTAINER`, `messages rpg` §7.1, §7.2).
const THING_CONTAINER: i32 = vtm_game::rpg::items::data::thing_type::CONTAINER;

/// `messages rpg` §8.2: whether a kill's humanity loss is made on this side: only on the host (or in single
/// player), and in a network game only with the "track humanity" option bit `0x200`.
pub fn humanity_loss_here(client: bool, hosting: bool, options: u32) -> bool {
    !client && (!hosting || options & vtm_game::ui::mp::option::TRACK_HUMANITY != 0)
}

/// The mode effect types (`effects.ned` header: mesmerised, afraid, dazed, pet, possessing, majesty;
/// `messages rpg` §8.3).
pub const MODE_EFFECT_TYPES: [u32; 6] = [23, 25, 26, 27, 28, 32];

/// `messages rpg` §8.3, `storyteller` §5.3, `messages thing` §5.3: whether an effect start of
/// type `kind` on actor `a` is withheld from the clients: a mode effect on the actor the host's user controls while
/// that actor is not the host's own player.
pub fn mode_effect_withheld(
    kind: u32,
    a: Guid,
    controlled: Option<Guid>,
    own: Option<Guid>,
) -> bool {
    MODE_EFFECT_TYPES.contains(&kind) && controlled == Some(a) && own != Some(a)
}

/// `messages rpg` §7.1 on a client: whether a swing's weapon id makes the attacker wield it: not 0 and not the
/// attacker's wielded weapon.
pub fn swing_wields(sent: Guid, wielded: Guid) -> bool {
    sent != 0 && sent != wielded
}

/// The action numbers of `0x1f` the host sends.
pub mod act {
    pub const STOP: u32 = 0;
    pub const FEED: u32 = 8;
    pub const END_FEED: u32 = 21;
    pub const FRENZY_ON: u32 = 23;
    pub const FRENZY_OFF: u32 = 24;
    pub const REFUSED: u32 = 29;
}

impl Handle {
    /// Whether the game hosts a network game in play (the host's world in a location of it).
    pub fn net_hosting(&self) -> bool {
        self.0.net_host.get()
            && self
                .0
                .ui
                .try_borrow()
                .is_ok_and(|u| u.net.try_borrow().is_ok_and(|n| n.hosting()))
    }

    /// Queues a message of the host's world for the session's recipient set: nothing unless
    /// the game hosts a network game in play.
    pub fn net_send(&self, to: To, m: Msg, guaranteed: bool) {
        if !self.0.net_host.get() {
            return;
        }
        let Ok(ui) = self.0.ui.try_borrow() else {
            log::warn!(target: "vtm::net", "host: message {:#04x} lost (the interface is busy)", m.ty);
            return;
        };
        let Ok(mut link) = ui.net.try_borrow_mut() else {
            log::warn!(target: "vtm::net", "host: message {:#04x} lost (the link is busy)", m.ty);
            return;
        };
        if !link.hosting() {
            return;
        }
        log::debug!(target: "vtm::net", "host: send {:#04x} to {to:?}", m.ty);
        link.host.out.push(Out::new(to, m, guaranteed));
    }

    /// `messages rpg` §7.1 on a client: a swing's weapon id other than 0 and other than the attacker's wielded
    /// weapon (its worn right-weapon item) is wielded: the attacker's weapon becomes that weapon's template.
    fn net_wield_sent(&self, a: Guid, weapon: Guid) {
        if !swing_wields(weapon, self.worn_weapon_item(a)) {
            return;
        }
        let template = self
            .rpg()
            .and_then(|r| r.items.item(weapon))
            .filter(|i| i.template.thing_type == Some(THING_WEAPON))
            .and_then(|_| self.on_record(weapon, |r, ti, _| r.world.things[ti].tmpl.clone()))
            .or_else(|| {
                self.run(|r, _| {
                    r.index_of(weapon)
                        .filter(|&ti| r.world.things[ti].thing_type == THING_WEAPON)
                        .map(|ti| r.world.things[ti].tmpl.clone())
                })
                .flatten()
            });
        if let Some(t) = template {
            self.set_wielded(a, Some(t));
        }
    }

    /// The hosted game's options word (0 when not hosting).
    pub fn net_options(&self) -> u32 {
        if !self.0.net_host.get() {
            return 0;
        }
        self.0
            .ui
            .try_borrow()
            .ok()
            .and_then(|u| u.net.try_borrow().ok().map(|l| l.host.options))
            .unwrap_or(0)
    }

    /// The client slot (1 … 7) whose player is thing `g`, on the host.
    pub fn net_client_slot(&self, g: Guid) -> Option<u8> {
        let ui = self.0.ui.try_borrow().ok()?;
        let link = ui.net.try_borrow().ok()?;
        link.host
            .players
            .get(&(g as u32))
            .map(|p| p.slot)
            .filter(|&k| k >= 1)
    }

    /// Whether thing `g` is a player (`THING_TYPE_PLAYER`).
    pub fn net_is_player(&self, g: Guid) -> bool {
        self.run(|r, _| {
            r.index_of(g)
                .is_some_and(|ti| r.world.things[ti].thing_type == PLAYER_TYPE)
        })
        .unwrap_or(false)
    }

    /// The location thing `g` stands in (`None`: in no location, e.g. held, or out of the world).
    pub fn net_location_of(&self, g: Guid) -> Option<u32> {
        let st = self.0.st.borrow();
        let c = st.chron.as_ref()?;
        if let (Some(l), Some(r)) = (c.live_loc, st.running.as_ref())
            && let Some(ti) = r.index_of(g)
        {
            return (!r.gone[ti] && r.world.things[ti].sector.is_some()).then_some(l as u32);
        }
        for (&l, r) in &c.parked {
            if let Some(ti) = r.index_of(g) {
                return (!r.gone[ti] && r.world.things[ti].sector.is_some()).then_some(l as u32);
            }
        }
        None
    }

    /// `messages thing` §5.3: an effect instance made on the host, to its recipients by the definition's flags.
    pub(crate) fn net_send_effect_start(
        &self,
        a: Guid,
        e: &vtm_game::rpg::disciplines::effects::ActiveEffect,
        def_flags: u32,
        name: &str,
        duration_ms: i32,
    ) {
        if !self.0.net_host.get() || self.0.net_quiet.get() {
            return;
        }
        // `messages rpg` §8.3, `storyteller` §5.3, `messages thing` §5.3 (agreeing): a mode
        // effect (types 23, 25, 26, 27, 28, 32) started on the actor the host's user controls while that is not the
        // host's own player (the storyteller's possession) is not sent. (Whether it is then ended at once or stays
        // inert: the texts differ, Q3041.)
        if self.net_mind_effect_on_possessed(a, e) {
            return;
        }
        let to = if def_flags & EFFECT_NOT_SYNCED != 0 {
            return;
        } else if def_flags & EFFECT_OWNER_ONLY != 0 {
            match self.net_client_slot(a) {
                Some(k) => To::Slot(k),
                None => return,
            }
        } else if self.net_is_player(a) {
            To::All
        } else {
            To::Location(self.net_location_of(a))
        };
        let m = EffectStart {
            thing: a as u32,
            effect: name.as_bytes().to_vec(),
            level: e.level,
            magnitude: e.magnitude,
            creator: e.creator as u32,
            flags: e.flags as u32,
            duration: duration_ms.max(0) as u32,
            id: e.id as u32,
            iparam: e.iparam,
            fparam: e.fparam,
        }
        .msg();
        self.net_send(to, m, true);
    }

    /// Whether `e` is a mode effect (types 23, 25, 26, 27, 28, 32: mesmerised, afraid, dazed, pet, possessing,
    /// majesty) on the actor the host's user controls while that actor is not the host's own player.
    fn net_mind_effect_on_possessed(
        &self,
        a: Guid,
        e: &vtm_game::rpg::disciplines::effects::ActiveEffect,
    ) -> bool {
        let Some(kind) = self.rpg().map(|r| r.disc.effect_table.get(e.def).kind) else {
            return false;
        };
        mode_effect_withheld(kind, a, self.controlled_guid(), self.net_host_own())
    }

    /// `messages thing` §5.4: an effect's end on the host (hooks 1).
    pub(crate) fn net_send_effect_end(
        &self,
        a: Guid,
        e: &vtm_game::rpg::disciplines::effects::ActiveEffect,
        def_flags: u32,
    ) {
        if !self.0.net_host.get() || self.0.net_quiet.get() {
            return;
        }
        let player = self.net_is_player(a);
        let to = if def_flags & EFFECT_NOT_SYNCED != 0 {
            return;
        } else if def_flags & EFFECT_OWNER_ONLY != 0 {
            if !player {
                return;
            }
            match self.net_client_slot(a) {
                Some(k) => To::Slot(k),
                None => To::World,
            }
        } else if player {
            To::World
        } else {
            To::Location(self.net_location_of(a))
        };
        let m = EffectEnd {
            thing: a as u32,
            id: e.id as u32,
            ai_hooks: 1,
        }
        .msg();
        self.net_send(to, m, true);
    }

    /// The seed of the shared generator a damage message carries: the wall-clock time
    /// within the hour in ms; the host's generator is re-seeded with it.
    fn net_damage_seed(&self) -> u32 {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let seed = (ms % 3_600_000) as u32;
        if let Some(r) = self.rpg() {
            r.items.seed(seed);
        }
        seed
    }

    /// `messages rpg` §7.2: a damage taken on the host that did not kill, to the victim's location (guaranteed
    /// for a player victim).
    pub(crate) fn net_send_damage(
        &self,
        victim: Guid,
        attacker: Guid,
        amount: f32,
        damage_type: u8,
        source: u8,
    ) {
        if !self.net_hosting() {
            return;
        }
        let seed = self.net_damage_seed();
        let m = Damage {
            attacker: attacker as u32,
            victim: victim as u32,
            amount,
            seed,
            damage_type,
            source,
        }
        .msg();
        let player = self.net_is_player(victim);
        self.net_send(To::Location(self.net_location_of(victim)), m, player);
    }

    /// `messages rpg` §7.1: a swing the host starts, to the attacker's location, not guaranteed (a grab-and-throw
    /// carries 1).
    pub(crate) fn net_send_swing(
        &self,
        a: Guid,
        target: Guid,
        weapon: Guid,
        point: [f32; 3],
        mode: usize,
        grab: bool,
    ) {
        if !self.net_hosting() {
            return;
        }
        // The attacker's wielded weapon: the combat's own weapon id is the actor's (a default weapon has no thing),
        // so the id sent is the worn right-weapon item's, 0 for the default weapon (no change on the receiver).
        let weapon = if weapon > 0 {
            weapon
        } else {
            self.worn_weapon_item(a)
        };
        let mut b = Vec::with_capacity(26);
        for v in [a as u32, target as u32, weapon.max(0) as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in point {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(mode.min(255) as u8);
        b.push(u8::from(grab));
        self.net_send(
            To::Location(self.net_location_of(a)),
            Msg::new(SWING, b),
            false,
        );
    }

    /// `messages rpg` §7.6: a ranged shot that made a projectile, to the shooter's location, guaranteed (no
    /// spread: angles 0).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn net_send_shot(
        &self,
        a: Guid,
        weapon: Guid,
        p: Guid,
        muzzle: [f32; 3],
        aim: [f32; 3],
        angles: [f32; 3],
        mode: usize,
    ) {
        if !self.net_hosting() {
            return;
        }
        let mut b = Vec::with_capacity(49);
        for v in [a as u32, weapon.max(0) as u32, p as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in muzzle.into_iter().chain(aim).chain(angles) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(mode.min(255) as u8);
        self.net_send(
            To::Location(self.net_location_of(a)),
            Msg::new(SHOT, b),
            true,
        );
        // The shot makes the projectile on the clients; each side flies its own (no creation `0x03`, no removal).
        let _ = self.run(|r, _| {
            if let Some(ti) = r.index_of(p) {
                r.world.things[ti].flags |= crate::nethost::NONETSYNC;
            }
        });
    }

    /// `messages rpg` §7.3: a death on the host, after its death steps, to the victim's location.
    pub(crate) fn net_send_death(
        &self,
        victim: Guid,
        killer: Guid,
        amount: f32,
        damage_type: u8,
        source: u8,
    ) {
        if !self.net_hosting() {
            return;
        }
        // §6.1 rev O (`rpg1`): the host's death payload carries the client players' sheets.
        let m = Death {
            victim: victim as u32,
            killer: killer as u32,
            amount,
            damage_type,
            source,
        }
        .msg();
        self.net_send(To::Location(self.net_location_of(victim)), m, true);
    }

    /// `messages rpg` §7.4: a revival on the host: **all** for a player, else the actor's location.
    pub(crate) fn net_revived(&self, a: Guid, hp_share: f32, blood_share: f32) {
        if !self.net_hosting() {
            return;
        }
        let to = if self.net_is_player(a) {
            To::All
        } else {
            To::Location(self.net_location_of(a))
        };
        let m = Revival {
            actor: a as u32,
            health_share: hp_share,
            blood_share,
        }
        .msg();
        self.net_send(to, m, true);
    }

    /// `messages thing` §6.2: an action of an actor the clients must show (frenzy, feeding, a refusal).
    pub(crate) fn net_action(
        &self,
        actor: Guid,
        action: u32,
        target: Guid,
        point: [f32; 3],
        extra: u8,
    ) {
        if !self.net_hosting() {
            return;
        }
        let m = Action {
            actor: actor as u32,
            action,
            target: target as u32,
            point,
            extra,
        }
        .msg();
        let location = self.net_location_of(actor);
        self.net_send(
            To::Action {
                location,
                actor: actor as u32,
            },
            m,
            true,
        );
    }

    /// `messages thing` §7.3: a foley event of `thing`'s set played for `second` on the host (a bark, a script's
    /// `PlayFoleyMode` / `PlayActorFoleyMode`), to the location of the second thing, plain; nothing for a second thing
    /// in no location.
    pub(crate) fn net_send_foley(&self, thing: Guid, second: Guid, event: i32) {
        if !self.net_hosting() || !(0..=150).contains(&event) {
            return;
        }
        let Some(l) = self.net_location_of(second) else {
            return;
        };
        let m = vtm_mpnet::play_msg::Foley {
            thing: thing as u32,
            second: second as u32,
            event: event as u32,
        }
        .msg();
        self.net_send(To::Location(Some(l)), m, false);
    }

    /// Whether thing `g` carries `THING_FLAG_NONETSYNC` (never described to clients).
    fn net_unsynced(&self, g: Guid) -> bool {
        self.on(g, |r, ti, _| {
            r.world.things[ti].flags & crate::nethost::NONETSYNC != 0
        })
        .unwrap_or(true)
    }

    /// `messages thing` §7.1: a motion a script plays on `thing` through `PlayMotionSetMode` on the host, to the
    /// thing's location, plain; the motion number's low 8 bits; nothing for a thing in no location or not described.
    pub(crate) fn net_send_motion(&self, thing: Guid, motion: i32, base: bool, speed: f32) {
        if !self.net_hosting() || self.net_unsynced(thing) {
            return;
        }
        let Some(l) = self.net_location_of(thing) else {
            return;
        };
        let m = vtm_mpnet::play_msg::Motion {
            thing: thing as u32,
            motion: motion as u8,
            base: u8::from(base),
            speed,
        }
        .msg();
        self.net_send(To::Location(Some(l)), m, false);
    }

    /// `messages thing` §7.4: `CodexSound.CreateAtThing` on the host for a described thing, to the thing's
    /// location, plain: the flags with 0x200, the distances, the volume (the percent limited to 0 … 100, over 100),
    /// the word 0xffffffff and the name.
    pub(crate) fn net_send_sound_at(
        &self,
        thing: Guid,
        name: &str,
        min_dist: f32,
        max_dist: f32,
        volume: i32,
        flags: i32,
    ) {
        if !self.net_hosting() || name.is_empty() || self.net_unsynced(thing) {
            return;
        }
        let Some(l) = self.net_location_of(thing) else {
            return;
        };
        let m = vtm_mpnet::play_msg::SoundAt {
            thing: thing as u32,
            flags: flags as u32 | 0x200,
            min_dist,
            max_dist,
            volume: volume.clamp(0, 100) as f32 / 100.0,
            word: 0xffff_ffff,
            name: vtm_mpnet::play_msg::Field::of(name.as_bytes()),
        }
        .msg();
        self.net_send(To::Location(Some(l)), m, false);
    }

    /// A network game's client: the host's sound at a thing plays as `CreateAtThing`
    /// would play it here: the thing must exist in the controlled actor's location and the sound must load; out of
    /// the listener's reach it does not start.
    fn net_play_sound_at(&self, sa: &vtm_mpnet::play_msg::SoundAt) {
        use vtm_game::services::misc::*;
        let name = String::from_utf8_lossy(&sa.name.text()).into_owned();
        let thing = sa.thing as Guid;
        if name.is_empty() || !self.net_exists(thing) {
            return;
        }
        let Some(world) = self.thing_world(thing) else {
            return;
        };
        if self.player_world() != Some(world) {
            return;
        }
        let flags = sa.flags as i32;
        let Some(sound) = self.find_sound(
            &name,
            flags & vtm_script::natives::misc::SOUND_FLAG_STREAM != 0,
        ) else {
            return;
        };
        self.make_room(sound);
        let pos = self.thing_position(thing);
        let l = self.listener_position();
        let d =
            ((pos[0] - l[0]).powi(2) + (pos[1] - l[1]).powi(2) + (pos[2] - l[2]).powi(2)).sqrt();
        // A distance that is not a number (a NaN distance from the host) starts nothing either.
        if d.partial_cmp(&sa.max_dist).is_none_or(|o| o.is_gt()) {
            return;
        }
        let percent = (sa.volume.clamp(0.0, 1.0) * 100.0).round() as i32;
        let start = VoiceStart {
            placement: Placement::AtThing {
                thing,
                min_dist: sa.min_dist,
                max_dist: sa.max_dist,
            },
            level: vtm_script::natives::misc::level_of_percent(percent),
            flags,
        };
        self.start_voice(sound, &start);
    }

    /// The sheet `0x36` of a client slot's player: experience, health, the stats.
    pub fn net_sheet(&self, p: Guid) -> Option<SheetIn> {
        let rpg = self.rpg()?;
        let xp = rpg.party.experience(p);
        let mut stats = [0f32; 16];
        for (i, s) in SHEET_IN_STATS.iter().enumerate() {
            stats[i] = ActorStats::stat(self, p, Layer::Current, i32::from(*s));
        }
        let generation = ActorStats::stat(self, p, Layer::Current, 9).max(0.0) as u8;
        Some(SheetIn {
            id: p as u32,
            experience: xp.available.max(0) as u32,
            total_experience: xp.total.max(0) as u32,
            health: ActorStats::health(self, p),
            max_health: ActorStats::max_health(self, p),
            stats,
            generation,
        })
    }

    /// `messages rpg` §6.1: the sheet to the slot of a client's player (not guaranteed); nothing for any
    /// other thing.
    pub(crate) fn net_send_sheet(&self, p: Guid) {
        if !self.net_hosting() {
            return;
        }
        let Some(k) = self.net_client_slot(p) else {
            return;
        };
        if let Some(s) = self.net_sheet(p) {
            self.net_send(To::Slot(k), s.msg(), false);
        }
    }

    /// `messages rpg` §6.3: the advancement of a client slot's player opens on its side (`0x37` with its
    /// experience to spend; O `rpg2`: the console's `advancement 1` sends it alone). Whether `p` is a client's player.
    pub(crate) fn net_advancement(&self, p: Guid) -> bool {
        if !self.net_hosting() {
            return false;
        }
        let Some(k) = self.net_client_slot(p) else {
            return false;
        };
        let xp = self
            .rpg()
            .map_or(0, |r| r.party.experience(p).available.max(0) as u32);
        let m = Advancement {
            id: p as u32,
            experience: xp,
            zero: 0,
        }
        .msg();
        self.net_send(To::Slot(k), m, true);
        true
    }

    /// The player of client slot `k` on the host (`advancement <slot>` of the host's console).
    pub fn net_slot_player(&self, k: u8) -> Option<Guid> {
        let ui = self.0.ui.try_borrow().ok()?;
        let link = ui.net.try_borrow().ok()?;
        link.host
            .own
            .iter()
            .chain(link.host.players.values())
            .find(|p| p.slot == k)
            .map(|p| p.thing as Guid)
    }

    /// The client players of the host's game, and the host's own (the players a party award reaches,
    /// `scripts` §5.3).
    pub fn net_players(&self) -> Vec<Guid> {
        let Ok(ui) = self.0.ui.try_borrow() else {
            return Vec::new();
        };
        let Ok(link) = ui.net.try_borrow() else {
            return Vec::new();
        };
        let mut v: Vec<Guid> = link.host.own.iter().map(|p| p.thing as Guid).collect();
        v.extend(link.host.players.keys().map(|&t| t as Guid));
        v
    }
}

impl Handle {
    /// The state `0x04` of thing `g` as the host sends it: render flags (bit 0x80
    /// clear), the thing flags word, the collide type and the part of its type; `None` for a thing the engine does not
    /// describe (unknown, a container: its lock word is not kept by the engine).
    pub fn net_state(&self, g: Guid) -> Option<vtm_mpnet::play_msg::State> {
        use vtm_game::services::actor::ActorRecord;
        use vtm_game::services::misc::ItemSystem;
        use vtm_game::services::thing::{Movement, RenderModel};
        use vtm_mpnet::play_msg::{State, StateKind};
        use vtm_script::natives::actor::IntField;
        let (tt, flags, count) = self
            .run(|r, _| {
                let ti = r.index_of(g)?;
                let t = &r.world.things[ti];
                Some((t.thing_type, t.flags, t.count))
            })
            .flatten()?;
        // `messages thing` rev 5 §5.1:
        // both actor flags words are sent as the thing holds them, so the host's own player's row carries
        // `THING_AF_PARTY` (O `rpg1`: 0x31008000); a client's player's row never does. No player's second word carries
        // the follow value 0x1000 of `AddToParty`.
        let party = self.run(|_, i| i.codex.actor_flag("PARTY")).unwrap_or(0);
        let (party, follow) = if tt == PLAYER_TYPE {
            let own = self.net_host_own() == Some(g);
            (if own { 0 } else { party }, PARTY_FOLLOW)
        } else {
            (0, 0)
        };
        let kind = match tt {
            0 | PLAYER_TYPE => StateKind::Actor {
                flags: ActorRecord::int_field(self, g, IntField::Flags) as u32 & !party,
                flags2: ActorRecord::int_field(self, g, IntField::Flags2) as u32
                    & !VITALS_MARK
                    & !follow,
                aura: self.aura_value(g).clamp(0, 255) as u8,
                team: ActorRecord::int_field(self, g, IntField::Team).clamp(0, 255) as u8,
                ori_team: ActorRecord::int_field(self, g, IntField::OriTeam).clamp(0, 255) as u8,
                blood: ActorStats::stat(self, g, Layer::Current, 6),
                mana: ActorStats::stat(self, g, Layer::Current, 17),
                frenzy: ActorStats::stat(self, g, Layer::Current, 8),
                money: self.net_money(g),
            },
            1 | 6 => StateKind::Item {
                stack: self.net_stack(g, count),
                item_flags: ItemSystem::item_flags(self, g) as u32,
            },
            5 => {
                let rounds = self
                    .combat_part()
                    .map_or([0, 0], |r| r.combat.combat.rounds(self, g));
                StateKind::Weapon {
                    shots: rounds.map(|n| n.max(0) as u32),
                    item_flags: ItemSystem::item_flags(self, g) as u32,
                }
            }
            8 => return None,
            _ => StateKind::Other,
        };
        Some(State {
            id: g as u32,
            thing_type: tt.clamp(0, 255) as u8,
            render: RenderModel::render_flags(self, g) as u32 & !0x80,
            flags,
            collide: Movement::collide_type(self, g).clamp(0, 255) as u8,
            kind,
        })
    }

    /// The fifth word of a create `0x03`: an item's, weapon's or armour's stack size
    /// (types 1, 5, 6), a prop's second save word (type 2; `save` §4.6: the engine keeps both prop words
    /// 0, as every original prop record holds them); none for every other type.
    pub fn net_create_extra(&self, g: Guid, thing_type: i32, count: i32) -> Option<u32> {
        Create::extra_for(thing_type, || self.net_stack(g, count), PROP_SECOND_WORD)
    }

    /// The stack size of an item for the network: the item's amount (a money item's
    /// sum), else the thing's count; at least 1.
    pub fn net_stack(&self, g: Guid, count: i32) -> u32 {
        self.rpg()
            .and_then(|r| r.items.item(g))
            .map_or(count, |i| i.amount)
            .max(1) as u32
    }

    /// The host's own player in a game this program hosts.
    pub fn net_host_own(&self) -> Option<Guid> {
        let ui = self.0.ui.try_borrow().ok()?;
        let l = ui.net.try_borrow().ok()?;
        l.host.own.as_ref().map(|p| p.thing as Guid)
    }

    /// The money of a player: a client slot's player its own, the host's
    /// player the party's; 0 for any other actor.
    pub fn net_money(&self, g: Guid) -> u32 {
        let client = {
            let Ok(ui) = self.0.ui.try_borrow() else {
                return 0;
            };
            let Ok(l) = ui.net.try_borrow() else {
                return 0;
            };
            if l.host.players.contains_key(&(g as u32)) {
                Some(l.host.money.get(&(g as u32)).copied().unwrap_or(0))
            } else if l.host.own.as_ref().is_some_and(|p| p.thing == g as u32) {
                None
            } else {
                return 0;
            }
        };
        match client {
            Some(m) => m,
            None => self.rpg().map_or(0, |r| r.items.money().max(0) as u32),
        }
    }

    /// The vitals of actor `g`: blood, mana, frenzy, health.
    pub fn net_vitals(&self, g: Guid) -> [f32; 4] {
        [
            ActorStats::stat(self, g, Layer::Current, 6),
            ActorStats::stat(self, g, Layer::Current, 17),
            ActorStats::stat(self, g, Layer::Current, 8),
            ActorStats::health(self, g),
        ]
    }
}

/// The vitals mark of the second actor flags word: never part of a sent state.
pub const VITALS_MARK: u32 = 0x1000_0000;
/// The follow value a party member carries in its second actor flags word.
pub const PARTY_FOLLOW: u32 = 0x1000;

/// The place bit of an inventory place.
pub fn place_bits(loc: vtm_game::rpg::items::data::Loc) -> u32 {
    use vtm_game::rpg::items::data::Loc;
    match loc {
        Loc::Head => 0x1,
        Loc::Neck => 0x2,
        Loc::Body => 0x4,
        Loc::RightWeapon => 0x8,
        Loc::LeftWeapon => 0x10,
        Loc::RightArm => 0x20,
        Loc::LeftArm => 0x40,
        Loc::RightHand => 0x80,
        Loc::LeftHand => 0x100,
        Loc::Belt => 0x200,
        Loc::Pack => 0x400,
        Loc::Vault => 0x4000,
    }
}

/// The inventory place of a place bit (the lowest bit set; 0: none).
pub fn loc_of_bits(bits: u32) -> Option<vtm_game::rpg::items::data::Loc> {
    use vtm_game::rpg::items::data::Loc;
    [
        Loc::Head,
        Loc::Neck,
        Loc::Body,
        Loc::RightWeapon,
        Loc::LeftWeapon,
        Loc::RightArm,
        Loc::LeftArm,
        Loc::RightHand,
        Loc::LeftHand,
        Loc::Belt,
        Loc::Pack,
        Loc::Vault,
    ]
    .into_iter()
    .find(|&l| bits & place_bits(l) != 0)
}

impl Handle {
    /// The place bits of an item held by an actor (0: in its hand or without a place), and the holder.
    pub fn net_item_place(&self, item: Guid) -> Option<(Guid, u32)> {
        use vtm_game::rpg::items::inventory::Place;
        let it = self.rpg()?.items.item(item)?;
        match it.place {
            Place::Grid { owner, loc, .. } => Some((owner, place_bits(loc))),
            Place::Worn { owner, slot } => Some((owner, place_bits(slot))),
            Place::Unplaced { owner } | Place::Hand { owner } => Some((owner, 0)),
            Place::Loose => None,
        }
    }

    /// The items an actor holds (inventory, worn, hand), item id → place bits (0 for the hand or no place).
    pub fn net_inventory(&self, a: Guid) -> std::collections::BTreeMap<u32, u32> {
        let Some(r) = self.rpg() else {
            return Default::default();
        };
        let mut v: std::collections::BTreeMap<u32, u32> = r
            .items
            .inv_entries(a)
            .into_iter()
            .map(|e| (e.item as u32, e.loc.map_or(0, place_bits)))
            .collect();
        if let Some(h) = r.items.hand(a) {
            v.insert(h as u32, 0);
        }
        v
    }

    /// The template name of an item.
    pub fn net_item_template(&self, item: Guid) -> Option<Vec<u8>> {
        self.run(|r, _| {
            r.index_of(item)
                .map(|ti| r.world.things[ti].tmpl.as_bytes().to_vec())
        })
        .flatten()
    }
}

impl Handle {
    /// Whether thing `g` exists and is an actor or a player (the host's receivers).
    pub fn net_actor_thing(&self, g: Guid) -> bool {
        self.net_actor(g)
    }

    /// Whether thing `g` exists (in the world or held) and is an actor or a player.
    fn net_actor(&self, g: Guid) -> bool {
        g != 0
            && self
                .run(|r, _| {
                    r.index_of(g)
                        .is_some_and(|ti| matches!(r.world.things[ti].thing_type, 0 | PLAYER_TYPE))
                })
                .unwrap_or(false)
    }

    /// Asks the host to describe an id an item message named.
    fn net_describe(&self, id: u32) {
        if let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.out.push(crate::netplay::NetOut::Describe(id));
        }
    }

    /// The own player of a network game's client.
    fn net_own(&self) -> Guid {
        self.0
            .ui
            .try_borrow()
            .ok()
            .and_then(|u| {
                u.net
                    .try_borrow()
                    .ok()
                    .and_then(|l| l.own.as_ref().map(|p| p.thing))
            })
            .unwrap_or(0) as Guid
    }

    /// A network game's client: a message of the host's rules of play carried out on the client's world by its
    /// receiver rule. A missing or wrong-typed thing
    /// is ignored (or described, for the item messages); nothing here decides an outcome of its own.
    pub(crate) fn net_apply_rpg(&self, m: &Msg) {
        use vtm_game::rpg::combat::system::Hit;
        use vtm_game::rpg::combat::types::{DamageType, HitKind};
        use vtm_mpnet::play_msg::ty;
        let u32_at = |i: usize| -> Option<u32> {
            m.body
                .get(i..i + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        match m.ty {
            // `messages seq` §4.1: the host's new quest, made from its file as a single-player `Load` (announced);
            // a quest already in the log is left as it is.
            ty::QUEST_CREATED => {
                let name = vtm_mpnet::play_msg::Field(
                    m.body
                        .get(..32)
                        .and_then(|b| b.try_into().ok())
                        .unwrap_or([0; 32]),
                )
                .text();
                if !name.is_empty() && self.st().sys.misc.quest.log().find(&name).is_none() {
                    self.with_quests(|q, h| q.load(h, &name));
                }
            }
            // §4.2: the quest's new word; bit 1 newly set also sets bit 4 and awards the quest's VALUE to the own party;
            // the change is always announced.
            ty::QUEST_FLAGS => {
                let Some(f) = vtm_mpnet::play_msg::QuestFlags::decode(&m.body) else {
                    return;
                };
                let name = f.name.text().to_ascii_lowercase();
                let Some(slot) = self.st().sys.misc.quest.log().find(&name) else {
                    return;
                };
                let (old, value) = {
                    let st = self.st();
                    let q = st.sys.misc.quest.log().get(slot);
                    (q.map_or(0, |q| q.flags), q.map_or(0, |q| q.value))
                };
                let mut new = f.flags as i32;
                let completed = old & 1 == 0 && new & 1 != 0;
                if completed {
                    new |= 4;
                }
                if let Some(q) = self.st().sys.misc.quest.log_mut().quest_mut(slot) {
                    q.flags = new;
                }
                if completed && value != 0 {
                    let me = self.net_own();
                    if me != 0 {
                        vtm_game::services::misc::Party::award_experience(self, me, value as i32);
                    }
                }
                self.with_quests(|q, h| q.announce(h));
            }
            0x19 => {
                let Some(e) = EffectStart::decode(&m.body) else {
                    return;
                };
                let a = e.thing as Guid;
                let (Some(r), true) = (self.rpg(), self.net_actor(a)) else {
                    return;
                };
                let name = String::from_utf8_lossy(&e.effect).into_owned();
                r.disc.add_effect_from_host(
                    self,
                    a,
                    &name,
                    e.level,
                    e.magnitude,
                    e.creator as Guid,
                    e.flags as i32,
                    e.id as i32,
                    e.iparam,
                    e.fparam,
                );
            }
            0x1a => {
                let Some(e) = EffectEnd::decode(&m.body) else {
                    return;
                };
                let a = e.thing as Guid;
                if let (Some(r), true) = (self.rpg(), self.net_actor(a)) {
                    r.disc
                        .end_effect_from_host(self, a, e.id as i32, e.ai_hooks != 0);
                }
            }
            ty::DAMAGE => {
                let Some(d) = Damage::decode(&m.body) else {
                    return;
                };
                if let Some(r) = self.rpg() {
                    r.items.seed(d.seed);
                }
                let v = d.victim as Guid;
                // §7.2: the victim an actor or a container (thing type 8) in a location.
                let container = self
                    .run(|r, _| {
                        r.index_of(v)
                            .is_some_and(|ti| r.world.things[ti].thing_type == THING_CONTAINER)
                    })
                    .unwrap_or(false);
                if !(self.net_actor(v) || container) || self.net_location_of(v).is_none() {
                    return;
                }
                if container {
                    // A container takes the damage as a breakable thing.
                    if d.amount > 0.0
                        && let Some(r) = self.rpg()
                    {
                        r.items.container_damage(v, d.amount);
                    }
                    return;
                }
                let Some(t) = DamageType::from_i32(i32::from(d.damage_type)) else {
                    return;
                };
                let mut hit = Hit::new(
                    d.amount,
                    t,
                    HitKind::from_net_source(d.source),
                    d.attacker as Guid,
                );
                hit.soak = false;
                if let Some(r) = self.combat_part() {
                    r.combat.combat.damage_from_host(self, v, hit);
                }
            }
            ty::DEATH => {
                let Some(d) = Death::decode(&m.body) else {
                    return;
                };
                let v = d.victim as Guid;
                if !self.net_actor(v) {
                    return;
                }
                let t =
                    DamageType::from_i32(i32::from(d.damage_type)).unwrap_or(DamageType::Normal);
                if let Some(r) = self.combat_part() {
                    r.combat.combat.kill(
                        self,
                        v,
                        d.killer as Guid,
                        d.amount,
                        t,
                        HitKind::from_net_source(d.source),
                    );
                }
            }
            ty::REVIVAL => {
                let Some(r) = Revival::decode(&m.body) else {
                    return;
                };
                if self.net_actor(r.actor as Guid) {
                    self.revive_actor(r.actor as Guid, r.health_share, r.blood_share);
                }
            }
            ty::ACTION => {
                let Some(a) = Action::decode(&m.body) else {
                    return;
                };
                let g = a.actor as Guid;
                if !self.net_actor(g) {
                    return;
                }
                let target = if self.net_actor(a.target as Guid) {
                    a.target as Guid
                } else {
                    0
                };
                match a.action {
                    act::STOP => self.end_other_actions(g),
                    act::FEED if target != 0 => {
                        if let Some(r) = self.rpg() {
                            r.disc.begin_feed(self, g, target);
                        }
                    }
                    act::END_FEED => {
                        if let Some(r) = self.rpg() {
                            r.disc.stop_feeding(self, g);
                        }
                    }
                    act::REFUSED if self.is_controlled(g) => self.net_refusal(),
                    n => log::debug!(target: "vtm::net", "client: action {n} of {g:#x} not shown"),
                }
            }
            ty::SHEET => {
                let Some(s) = SheetIn::decode(&m.body) else {
                    return;
                };
                let p = s.id as Guid;
                if p != self.net_own() || !self.net_actor(p) {
                    return;
                }
                // §6.1: ignored while the client's advancement screen is open.
                if self.rpg().is_some_and(|r| r.party.advancing().is_some()) {
                    return;
                }
                if let Some(r) = self.rpg() {
                    r.party.set_experience(
                        p,
                        vtm_game::rpg::party::system::Experience {
                            available: s.experience.min(i32::MAX as u32) as i32,
                            total: s.total_experience.min(i32::MAX as u32) as i32,
                        },
                    );
                }
                ActorStats::store_max_health(self, p, s.max_health);
                ActorStats::store_health(self, p, s.health.clamp(0.0, s.max_health.max(0.0)));
                for (i, stat) in SHEET_IN_STATS.iter().enumerate() {
                    ActorStats::set_stat(self, p, Layer::Current, i32::from(*stat), s.stats[i]);
                }
                ActorStats::set_stat(self, p, Layer::Current, 9, f32::from(s.generation));
            }
            ty::ADVANCEMENT => {
                let Some(a) = Advancement::decode(&m.body) else {
                    return;
                };
                let p = a.id as Guid;
                if p != self.net_own() || !self.net_actor(p) {
                    return;
                }
                if let Some(r) = self.rpg() {
                    let mut xp = r.party.experience(p);
                    xp.available = a.experience.min(i32::MAX as u32) as i32;
                    r.party.set_experience(p, xp);
                    r.party.open_advancement(p);
                }
            }
            ty::STATE => {
                if let Some(st) = vtm_mpnet::play_msg::State::decode(&m.body) {
                    self.net_apply_state(&st);
                }
            }
            // `messages thing` §7.1: the thing must have a model with a motion set; the motion plays as
            // `PlayMotionSetMode` (a script's motion: no head motion follows it).
            ty::MOTION => {
                if let Some(mo) = vtm_mpnet::play_msg::Motion::decode(&m.body)
                    && self.net_exists(mo.thing as Guid)
                {
                    use vtm_game::services::thing::Animation as _;
                    self.play_script_motion(
                        mo.thing as Guid,
                        i32::from(mo.motion),
                        mo.base == 1,
                        mo.speed,
                    );
                }
            }
            // §7.4: the sound must load and the thing exist in the location of the client's controlled actor; it
            // plays following the thing with the host's distances, volume and flags.
            ty::SOUND_AT => {
                if let Some(sa) = vtm_mpnet::play_msg::SoundAt::decode(&m.body) {
                    self.net_play_sound_at(&sa);
                }
            }
            ty::FOLEY => {
                // `messages thing` §7.3: the first thing must have a foley set, the event at most 150, the second
                // thing must exist; the event plays as on the host.
                let Some(f) = vtm_mpnet::play_msg::Foley::decode(&m.body) else {
                    return;
                };
                if f.event > 150 || !self.net_exists(f.second as Guid) {
                    return;
                }
                if let Some(file) = self.thing_foley_file(f.thing as Guid) {
                    self.play_foley_of(&file, f.event as i32, f.second as Guid);
                }
            }
            // `messages seq` §3.1: a float text for this client's player, shown as `DisplayFloatText` (y
            // truncated back to an integer).
            0x28 => {
                if m.body.len() < 57 {
                    return;
                }
                let key: Vec<u8> = m.body[..32]
                    .iter()
                    .take_while(|&&x| x != 0)
                    .copied()
                    .collect();
                let i32_at = |i: usize| u32_at(i).unwrap_or(0) as i32;
                let text = self.string_table(&key).unwrap_or_else(|| key.clone());
                if text.is_empty() {
                    return;
                }
                vtm_game::services::codex::ScreenMessages::show(
                    self,
                    vtm_game::services::codex::FloatText {
                        text,
                        font: vtm_game::services::codex::float_text_font(i32::from(m.body[56])),
                        max_lines: i32_at(32),
                        x: i32_at(36),
                        y: f32::from_bits(u32_at(52).unwrap_or(0)) as i32,
                        lifetime_ms: i32_at(40),
                        fade_in_ms: i32_at(44),
                        fade_out_ms: i32_at(48),
                    },
                );
            }
            // `messages seq` §5.1, §5.3: a conversation to play, a line heard.
            0x2e => self.net_conversation_from_host(&m.body),
            0x31 => self.net_show_overheard(&m.body),
            // `messages seq` §6: a shop opened for the controlled character, the host's trade answers.
            0x42 => self.net_shop_from_host(&m.body),
            0x43 => self.net_trade_from_host(&m.body),
            // `messages seq` §7: the camera of the controlled character.
            0x2b..=0x2d => self.net_camera_from_host(m.ty, &m.body),
            SWING => {
                // `messages rpg` §7.1: the attacker must be an actor; target 0 a point, an actor or container
                // the target; any other target nothing.
                if m.body.len() < 26 {
                    return;
                }
                let f32_at = |i: usize| f32::from_bits(u32_at(i).unwrap_or(0));
                let a = u32_at(0).unwrap_or(0) as Guid;
                let target = u32_at(4).unwrap_or(0) as Guid;
                if !self.net_actor(a) {
                    return;
                }
                self.net_wield_sent(a, u32_at(8).unwrap_or(0) as Guid);
                let point = [f32_at(12), f32_at(16), f32_at(20)];
                let aim = if target == 0 {
                    vtm_game::rpg::combat::system::Aim::Point(point)
                } else {
                    let tt = self
                        .run(|r, _| r.index_of(target).map(|ti| r.world.things[ti].thing_type))
                        .flatten();
                    if !matches!(tt, Some(0 | 7 | 8)) {
                        return;
                    }
                    vtm_game::rpg::combat::system::Aim::Thing(target)
                };
                if let Some(r) = self.combat_part() {
                    r.combat.combat.swing_from_host(
                        self,
                        a,
                        aim,
                        usize::from(m.body[24]),
                        m.body[25] == 1,
                    );
                }
            }
            SHOT => {
                // `messages rpg` §7.6: the shooter an actor in a location, the weapon a weapon.
                if m.body.len() < 49 {
                    return;
                }
                let f32_at = |i: usize| f32::from_bits(u32_at(i).unwrap_or(0));
                let v3 = |i: usize| [f32_at(i), f32_at(i + 4), f32_at(i + 8)];
                let a = u32_at(0).unwrap_or(0) as Guid;
                let weapon = u32_at(4).unwrap_or(0) as Guid;
                let p = u32_at(8).unwrap_or(0) as Guid;
                if !self.net_actor(a) || self.net_location_of(a).is_none() {
                    return;
                }
                let is_weapon = self
                    .run(|r, _| {
                        r.index_of(weapon)
                            .is_some_and(|ti| r.world.things[ti].thing_type == 5)
                    })
                    .unwrap_or(false);
                let Some(c) = self.combat_part() else { return };
                if !is_weapon && c.combat.combat.current_mode(self, weapon).is_none() {
                    return;
                }
                let template = vtm_game::rpg::combat::world::CombatWorld::weapon_data(self, weapon)
                    .and_then(|d| {
                        let k = c
                            .combat
                            .combat
                            .current_mode(self, weapon)
                            .map_or(0, |x| x.1);
                        d.modes[k].projectile.clone()
                    });
                if let Some(t) = &template {
                    self.net_reserve_id(t, p);
                }
                c.combat.combat.shot_from_host(
                    self,
                    a,
                    weapon,
                    v3(12),
                    v3(24),
                    v3(36),
                    usize::from(m.body[48]),
                );
                if let Some(t) = &template {
                    self.net_release_id(t, p);
                }
            }
            ty::VITALS => {
                let Some(v) = vtm_mpnet::play_msg::Vitals::decode(&m.body) else {
                    return;
                };
                let a = v.id as Guid;
                if !self.net_actor(a) {
                    return;
                }
                ActorStats::set_stat(self, a, Layer::Current, 6, v.blood);
                ActorStats::set_stat(self, a, Layer::Current, 17, v.mana);
                ActorStats::set_stat(self, a, Layer::Current, 8, v.frenzy);
                let max = ActorStats::max_health(self, a);
                ActorStats::store_health(self, a, v.health.clamp(0.0, max.max(0.0)));
            }
            ty::PICK_UP => {
                let (Some(a), Some(item)) = (u32_at(0), u32_at(4)) else {
                    return;
                };
                let Some(r) = self.rpg() else { return };
                if !r.items.is_item(item as Guid) {
                    self.net_describe(item);
                    return;
                }
                if !self.net_actor(a as Guid) {
                    self.net_describe(a);
                    self.remove_thing(item as Guid);
                    return;
                }
                if !r.items.take(a as Guid, item as Guid) {
                    r.items.repack_pack(a as Guid);
                    r.items.take(a as Guid, item as Guid);
                }
            }
            ty::WEAR => {
                let Some(w) = vtm_mpnet::play_msg::Wear::decode(&m.body) else {
                    return;
                };
                let Some(r) = self.rpg() else { return };
                if !r.items.is_item(w.item as Guid) {
                    self.net_describe(w.item);
                    return;
                }
                if !self.net_actor(w.actor as Guid) {
                    self.net_describe(w.actor);
                    return;
                }
                if let Some(loc) = loc_of_bits(w.place & 0x1ff) {
                    r.items.equip(w.actor as Guid, w.item as Guid, loc);
                }
            }
            0x14 => {
                let (Some(a), Some(item)) = (u32_at(0), u32_at(4)) else {
                    return;
                };
                let Some(r) = self.rpg() else { return };
                if !r.items.is_item(item as Guid) || !self.net_actor(a as Guid) {
                    self.net_describe(item);
                    return;
                }
                r.items.host_take_off(a as Guid, item as Guid);
            }
            0x17 => {
                let (Some(a), Some(item)) = (u32_at(0), u32_at(4)) else {
                    return;
                };
                let amount = u32_at(8).unwrap_or(1);
                let Some(r) = self.rpg() else { return };
                if !self.net_actor(a as Guid) || !r.items.is_item(item as Guid) {
                    return;
                }
                for _ in 0..amount.clamp(1, 16) {
                    if !r.items.use_item(a as Guid, item as Guid) {
                        break;
                    }
                }
            }
            0x35 => {
                let Some(p) = vtm_mpnet::msg::PlayerItem::decode(&m.body) else {
                    return;
                };
                // §5.2 rev 2: a place of 0 is ignored.
                if p.place == 0 || !self.net_actor(p.holder as Guid) {
                    return;
                }
                let Some(r) = self.rpg() else { return };
                let g = p.item as Guid;
                if r.items.is_item(g) {
                    return;
                }
                let template = String::from_utf8_lossy(&p.template).to_ascii_lowercase();
                let Some(made) = self.net_make_item(&template, g, p.holder as Guid) else {
                    return;
                };
                if r.items.take(p.holder as Guid, made)
                    && let Some(loc) = loc_of_bits(p.place & 0x1ff)
                {
                    r.items.equip(p.holder as Guid, made, loc);
                }
            }
            _ => {}
        }
    }

    /// Whether thing `g` exists on this side (in the world or held).
    fn net_exists(&self, g: Guid) -> bool {
        g != 0 && self.run(|r, _| r.index_of(g).is_some()).unwrap_or(false)
    }

    /// `messages thing` §5.1 on a client: the thing must exist with the type sent; render flags, the thing flags
    /// word and the collide type are stored as sent, then the fields of its type (blood, mana and frenzy as values
    /// from the host); both actor flags words as sent, the own player's included (rev 5). A player's money: the party
    /// money when its row carries `THING_AF_PARTY`, else its own (rev 5 "Receiver, money").
    fn net_apply_state(&self, s: &vtm_mpnet::play_msg::State) {
        use vtm_game::services::actor::ActorRecord;
        use vtm_game::services::misc::ItemSystem;
        use vtm_game::services::thing::{Movement, RenderModel};
        use vtm_mpnet::play_msg::StateKind;
        use vtm_script::natives::actor::IntField;
        let g = s.id as Guid;
        let tt = self
            .run(|r, _| r.index_of(g).map(|ti| r.world.things[ti].thing_type))
            .flatten();
        if tt != Some(i32::from(s.thing_type)) {
            return;
        }
        if RenderModel::render_flags(self, g) as u32 & !0x80 != s.render {
            RenderModel::set_render_flags(self, g, s.render as i32);
        }
        if Movement::collide_type(self, g) != i32::from(s.collide) {
            Movement::set_collide_type(self, g, i32::from(s.collide));
        }
        let _ = self.run(|r, _| {
            if let Some(ti) = r.index_of(g) {
                r.world.things[ti].flags = s.flags;
            }
        });
        match s.kind {
            StateKind::Actor {
                flags,
                flags2,
                aura,
                team,
                ori_team,
                blood,
                mana,
                frenzy,
                money,
            } => {
                let party = self.run(|_, i| i.codex.actor_flag("PARTY")).unwrap_or(0);
                let own = g == self.net_own();
                // Rev 5 §5.1: the flags words are stored as sent, the
                // own player's too (O: an original client's own player never lists the mark, 20 of 20 dumps).
                ActorRecord::set_int_field(self, g, IntField::Flags, flags as i32);
                ActorRecord::set_int_field(self, g, IntField::Flags2, flags2 as i32);
                ActorRecord::set_int_field(self, g, IntField::Team, i32::from(team));
                ActorRecord::set_int_field(self, g, IntField::OriTeam, i32::from(ori_team));
                self.set_aura_value(g, i32::from(aura));
                ActorStats::set_stat(self, g, Layer::Current, 6, blood);
                ActorStats::set_stat(self, g, Layer::Current, 17, mana);
                ActorStats::set_stat(self, g, Layer::Current, 8, frenzy);
                // §5.1 "Receiver, money": a player whose stored actor flags word has the party mark gives the
                // receiver's party money; any other player's money is its own (the own player's is the money the
                // client pays with).
                let player = i32::from(s.thing_type) == PLAYER_TYPE;
                let marked = player && party != 0 && flags & party != 0;
                if player {
                    let link = self.0.ui.try_borrow().ok().map(|u| u.net.clone());
                    if let Some(link) = link
                        && let Ok(mut l) = link.try_borrow_mut()
                    {
                        if marked {
                            l.party_money = money;
                        } else {
                            l.player_money.insert(s.id, money);
                        }
                    }
                }
                if own
                    && !marked
                    && let Some(r) = self.rpg()
                {
                    r.items.set_money(money.min(i32::MAX as u32) as i32);
                }
            }
            StateKind::Item { stack, item_flags } => {
                let _ = self.run(|r, _| {
                    if let Some(ti) = r.index_of(g) {
                        r.world.things[ti].count = stack.min(i32::MAX as u32) as i32;
                    }
                });
                ItemSystem::set_item_flags(self, g, item_flags as i32);
            }
            StateKind::Weapon { shots, item_flags } => {
                if let Some(r) = self.combat_part() {
                    r.combat
                        .combat
                        .set_rounds(g, shots.map(|n| n.min(i32::MAX as u32) as i32));
                }
                ItemSystem::set_item_flags(self, g, item_flags as i32);
            }
            StateKind::Container { .. } | StateKind::Other => {}
        }
    }

    /// The refusal signal of `0x1f` action 29: the interface's short refusal.
    fn net_refusal(&self) {
        self.ui_nag_sound("NEGATIVE");
    }

    /// An item thing of `template` with the host's id `g` beside `holder` (`sync model` §4.2: a thing of the
    /// client holding the id is renumbered first).
    fn net_make_item(&self, template: &str, g: Guid, holder: Guid) -> Option<Guid> {
        let (pos, sector) = self
            .run(|r, _| {
                let ti = r.index_of(holder)?;
                let t = &r.world.things[ti];
                Some((t.position, t.sector?))
            })
            .flatten()?;
        self.net_reserve_id(template, g);
        let made = self.create_thing(
            template,
            pos,
            vtm_game::world::orient::IDENTITY,
            Some(sector),
        );
        self.net_release_id(template, g);
        (made != 0).then_some(made)
    }

    /// `messages rpg` §5.1 on the host: the carried items a joiner announced for player `p` that the world does
    /// not hold yet, made with their host ids and put into its inventory at their places (a worn place worn, a grid
    /// place its first free spot, else the first place the inventory takes); an item that finds no place is deleted.
    pub(crate) fn net_make_carried(&self, p: Guid) {
        let items = {
            let Ok(ui) = self.0.ui.try_borrow() else {
                return;
            };
            let Ok(l) = ui.net.try_borrow() else {
                return;
            };
            l.host.carried.get(&(p as u32)).cloned().unwrap_or_default()
        };
        let Some(r) = self.rpg() else { return };
        for (id, template, place) in items {
            let g = id as Guid;
            if self.run(|run, _| run.index_of(g).is_some()).unwrap_or(true) {
                continue;
            }
            let template = String::from_utf8_lossy(&template).to_ascii_lowercase();
            let Some(made) = self.net_make_item(&template, g, p) else {
                continue;
            };
            if !r.items.is_item(made) {
                self.remove_thing(made);
                continue;
            }
            let loc = loc_of_bits(place);
            let placed = match loc {
                Some(l) if place & 0x1ff != 0 => r.items.take(p, made) && r.items.equip(p, made, l),
                _ => r.items.take(p, made),
            };
            if !placed && self.net_item_place(made).is_none() {
                self.remove_thing(made);
            }
        }
    }

    /// The next thing made of `template` gets the host's id `g` (`sync model` §4.2: a thing of this side
    /// holding the id is renumbered first). [`Self::net_release_id`] after the creation.
    pub(crate) fn net_reserve_id(&self, template: &str, g: Guid) {
        let template = template.to_ascii_lowercase();
        let mut st = self.st();
        let st = &mut *st;
        if let Some(run) = st.running.as_mut()
            && let Some(&ti) = run.by_guid.get(&g)
        {
            let fresh = st.next_guid;
            st.next_guid += 1;
            run.guids[ti] = fresh;
            run.by_guid.remove(&g);
            run.by_guid.insert(fresh, ti);
        }
        let n = st.spawned.get(&template).copied().unwrap_or(0) + 1;
        st.spawned.insert(template.clone(), n);
        st.reserved.entry(template).or_default().push_back((g, n));
    }

    /// Drops a reservation of [`Self::net_reserve_id`] that a creation did not take.
    pub(crate) fn net_release_id(&self, template: &str, g: Guid) {
        if let Some(q) = self.st().reserved.get_mut(&template.to_ascii_lowercase()) {
            q.retain(|(id, _)| *id != g);
        }
    }
}

impl vtm_game::services::codex::NetGame for Handle {
    fn net_role(&self) -> u8 {
        if self.0.net_host.get() {
            2
        } else if self.net_client() {
            1
        } else {
            0
        }
    }

    fn net_float_text(
        &self,
        thing: i32,
        key: &[u8],
        size: i32,
        max_lines: i32,
        x: i32,
        times: [i32; 3],
        y: i32,
    ) -> bool {
        if !self.net_hosting() {
            return false;
        }
        let Some(k) = self.net_client_slot(thing as Guid) else {
            return false;
        };
        let mut b = vtm_mpnet::play_msg::Field::of(key).0.to_vec();
        for v in [max_lines, x, times[0], times[1], times[2]] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&(y as f32).to_le_bytes());
        b.push(size.clamp(0, 255) as u8);
        self.net_send(To::Slot(k), Msg::new(0x28, b), true);
        true
    }

    fn net_auto_storyteller(&self) -> bool {
        self.net_options() & 0x800 != 0
    }

    fn net_console(
        &self,
        client: i32,
        flags: i32,
        line: &vtm_game::services::codex::NetLine<'_>,
        color: i32,
    ) -> bool {
        // `scripts` §5.4: on a client flags 1 prints nothing, any other flags its own log.
        if self.net_client() {
            return flags != 1;
        }
        if !self.net_hosting() {
            return true;
        }
        self.net_route_console(client, flags, line, color)
    }
}

impl Handle {
    /// The host's routing of a console line: the messages
    /// to the clients; whether the host's log shows it.
    fn net_route_console(
        &self,
        client: i32,
        flags: i32,
        line: &vtm_game::services::codex::NetLine<'_>,
        color: i32,
    ) -> bool {
        use vtm_game::services::codex::NetLine;
        use vtm_mpnet::play_msg::{Field, FormatLine, LINE_MAX_L, TextKey, TextLine};
        if flags == 1 {
            return true;
        }
        // §3: the colour on the wire, alpha FF over the RGB.
        let wire = (color as u32).wrapping_sub(1 << 24);
        let cut_line = |b: &[u8]| -> (u8, Vec<u8>) {
            if b.len() + 1 > LINE_MAX_L {
                (LINE_MAX_L as u8, b[..LINE_MAX_L].to_vec())
            } else {
                let mut v = b.to_vec();
                v.push(0);
                (v.len() as u8, v)
            }
        };
        let msg = match line {
            NetLine::Text(t) => {
                if t.is_empty() {
                    return false;
                }
                let (len, data) = cut_line(t);
                TextLine {
                    len,
                    data,
                    colour: wire,
                }
                .msg()
            }
            NetLine::Key(k) => TextKey {
                key: Field::of(k),
                colour: wire,
            }
            .msg(),
            NetLine::Format { key, tokens } => {
                let (len, data) = cut_line(tokens);
                FormatLine {
                    len,
                    data,
                    key: Field::of(key),
                    colour: wire,
                }
                .msg()
            }
        };
        let own = {
            let Ok(ui) = self.0.ui.try_borrow() else {
                return true;
            };
            let Ok(l) = ui.net.try_borrow() else {
                return true;
            };
            l.host.own.as_ref().map(|p| p.thing as Guid)
        };
        let target = client as Guid;
        let slot_of = self.net_client_slot(target);
        // `PrintNLS`: a client slot's player gets `0x29` alone; anything else the host's log.
        if let NetLine::Key(_) = line {
            return match slot_of {
                Some(k) => {
                    self.net_send(To::Slot(k), msg, true);
                    false
                }
                None => true,
            };
        }
        let format = matches!(line, NetLine::Format { .. });
        match flags {
            2 => {
                self.net_send(To::World, msg, true);
                true
            }
            0 if own == Some(target) => true,
            0 => match slot_of {
                Some(k) if !format => {
                    self.net_send(To::Slot(k), msg, true);
                    false
                }
                Some(k) => {
                    // §3.4: the slot, then every client player near it (the slot a second time).
                    self.net_send(To::Slot(k), msg.clone(), true);
                    self.net_send_near(target, 500.0, &msg)
                }
                None => false,
            },
            _ => {
                let r = match flags {
                    4 => 100.0,
                    16 => 1000.0,
                    _ => 500.0,
                };
                if self.net_location_of(target).is_none() {
                    return format;
                }
                self.net_send_near(target, r, &msg)
            }
        }
    }

    /// Sends `m` to every client player in the location of thing `about` within `r` of it; whether the host's own
    /// player is that near.
    fn net_send_near(&self, about: Guid, r: f32, m: &Msg) -> bool {
        let Some(l) = self.net_location_of(about) else {
            return false;
        };
        let pos = |g: Guid| {
            self.run(|run, _| run.index_of(g).map(|ti| run.world.things[ti].position))
                .flatten()
        };
        let Some(at) = pos(about) else { return false };
        let near = |g: Guid| {
            self.net_location_of(g) == Some(l)
                && pos(g).is_some_and(|p| {
                    let d = [p[0] - at[0], p[1] - at[1], p[2] - at[2]];
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= r
                })
        };
        let (own, clients): (Option<Guid>, Vec<(u8, Guid)>) = {
            let Ok(ui) = self.0.ui.try_borrow() else {
                return false;
            };
            let Ok(link) = ui.net.try_borrow() else {
                return false;
            };
            (
                link.host.own.as_ref().map(|p| p.thing as Guid),
                link.host
                    .players
                    .values()
                    .filter(|p| p.slot >= 1)
                    .map(|p| (p.slot, p.thing as Guid))
                    .collect(),
            )
        };
        for (k, g) in clients {
            if near(g) {
                self.net_send(To::Slot(k), m.clone(), true);
            }
        }
        own.is_some_and(near)
    }
}

impl Handle {
    /// `scripts` §4: the slots of the network game as this side knows them (`None` when not connected): per slot
    /// `None` when free, else its player's id when that player is in a world of this side, 0 otherwise.
    pub fn net_slots(&self) -> Option<[Option<Guid>; 8]> {
        use vtm_game::services::codex::NetGame;
        if self.net_role() == 0 {
            return None;
        }
        let players: Vec<(u8, u32)> = {
            let ui = self.0.ui.try_borrow().ok()?;
            let link = ui.net.try_borrow().ok()?;
            if self.0.net_host.get() {
                link.host
                    .own
                    .iter()
                    .map(|p| (0, p.thing))
                    .chain(link.host.players.values().map(|p| (p.slot, p.thing)))
                    .collect()
            } else {
                link.players.values().map(|p| (p.slot, p.thing)).collect()
            }
        };
        let mut out = [None; 8];
        for (k, thing) in players {
            if let Some(x) = out.get_mut(usize::from(k)) {
                let g = thing as Guid;
                *x = Some(if self.net_location_of(g).is_some() {
                    g
                } else {
                    0
                });
            }
        }
        Some(out)
    }
}

impl Handle {
    /// A slot's player made in the running game takes its character's disciplines (levels as the character holds
    /// them), base and current stats, health and experience (`session` §4.3, §18.3; the join request carries the
    /// same sheet). The effects are not taken (they are the host's).
    pub fn net_apply_character(&self, g: Guid, c: &vtm_game::mp::MpCharacter) {
        let a = c.actor();
        if let Some(r) = self.rpg() {
            for d in &a.disciplines {
                let name = String::from_utf8_lossy(d.name.text()).to_ascii_lowercase();
                r.disc.learn(g, &name, d.level);
                if (1..=5).contains(&d.quick_slot) {
                    r.disc.set_discipline_slot(g, &name, d.quick_slot);
                }
            }
            r.party.set_experience(
                g,
                // `mp save` §7: the player's two counters (the actor part's own word is the experience value
                // an award for killing it gives, `save` §4.2).
                vtm_game::rpg::party::system::Experience {
                    available: c.player().experience_available,
                    total: c.total_experience(),
                },
            );
        }
        for (s, (&base, &cur)) in a.base_stats.iter().zip(a.stats.iter()).enumerate() {
            ActorStats::set_stat(self, g, Layer::Base, s as i32, base);
            ActorStats::set_stat(self, g, Layer::Current, s as i32, cur);
        }
        if a.max_health > 0.0 {
            ActorStats::store_max_health(self, g, a.max_health);
            ActorStats::store_health(self, g, a.health.clamp(0.0, a.max_health));
        }
    }

    /// The character of a slot's player the link holds (`crate::netplay::NetPlay::characters`).
    pub fn net_character(&self, thing: u32) -> Option<vtm_game::mp::MpCharacter> {
        let ui = self.0.ui.try_borrow().ok()?;
        let l = ui.net.try_borrow().ok()?;
        l.characters.get(&thing).cloned()
    }
}
