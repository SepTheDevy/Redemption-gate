//! The state of one brain.

use std::rc::Rc;

use super::config::AiConfig;
use super::consts::Mode;
use super::world::{Floor, Id};

/// The discipline and item timers of §7.2 and §7.3: the time from which each kind may be used again (0 = due).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    pub heal: u64,
    pub buff: u64,
    pub damage: u64,
    pub feed: u64,
    pub hide: u64,
    pub summon: u64,
    pub sense: u64,
    pub heal_item: u64,
    pub blood_item: u64,
}

impl Timers {
    /// Whether any of the seven discipline timers is due.
    pub fn any_discipline_due(&self, now: u64) -> bool {
        [
            self.heal,
            self.buff,
            self.damage,
            self.feed,
            self.hide,
            self.summon,
            self.sense,
        ]
        .iter()
        .any(|&t| t <= now)
    }
}

/// One actor's brain.
#[derive(Clone, Debug)]
pub struct Brain {
    pub config: Rc<AiConfig>,
    /// Created for a player character.
    pub player: bool,
    pub mode: Mode,
    /// The mode the brain returns to.
    pub base: Mode,
    pub target: Id,
    /// When the target was last set.
    pub target_set_ms: u64,
    /// The last attack the brain made.
    pub last_attack_ms: Option<u64>,
    /// The time of the next think step.
    pub next_ms: u64,
    pub locked: bool,
    /// The master of a pet, 0 otherwise.
    pub master: Id,
    /// The pets of this actor (at most 4).
    pub pets: Vec<Id>,
    /// The actor dominating this one, 0 for none.
    pub dominated_by: Id,
    /// The brain woke.
    pub woken: bool,
    /// The end of the wake-up hold,
    /// 0 when none was set.
    pub hold_until: u64,
    /// The home position once a floor was found below it.
    pub home: Option<[f32; 3]>,
    /// The home polygon (`movement` §3.1 rev 11: the destination search with e = 20, made once, at the first
    /// think step that finds one, and kept): the goal polygon of the walk home.
    pub home_floor: Option<Floor>,
    /// The interest points of a pedestrian, positions in run order.
    pub interest: Vec<[f32; 3]>,
    /// A flyer without points flies to this (the first record of the world's table, §10.2 quirk).
    pub fly_fallback: Option<[f32; 3]>,
    /// The end of a pursuit.
    pub pursuit_until: u64,
    pub timers: Timers,
    /// The next idle-fidget check; `None` before the first update.
    pub fidget_next: Option<u64>,
    /// Afraid mode: the next fear-bark check.
    pub fear_check_ms: u64,
    /// Afraid mode: the last fear alarm.
    pub fear_alarm_ms: Option<u64>,
    /// Frenzied mode: the last frenzy alarm.
    pub frenzy_alarm_ms: Option<u64>,
    /// A step-aside asked by this party character.
    pub step_aside_from: Option<Id>,
    /// Party own search: the next time it may look.
    pub own_search_ms: u64,
    /// The next out-of-ammo time: no `RPG_OUTOFAMMO` line while it lies after the game
    /// time; 0 when the brain is made and after every attack step that passes the weapon test.
    pub next_out_of_ammo_ms: u64,
    /// The threat category of the brain's last computation (§7.1 rev 10: only the steps of §4.3 and §11.1 compute
    /// it; a pet's casts use this one; 0 before the first).
    pub threat: u8,
    /// A `THING_AF_SUMMONED` pet released by §9.3: it stays a pet for the threat sums of others until it expires.
    pub released_pet: bool,
    /// The position the actor had when it was brought alive (§4.6, §10.1 rev 10: the home and the `wanderRadius`
    /// distance are measured from it).
    pub birth_pos: [f32; 3],
    /// The reported angles of the rotation the actor had when it was brought alive (§4.6 rev 10, `load` §8.3:
    /// their composition is R_rt).
    pub birth_angles: [f32; 3],
}

impl Brain {
    /// A new brain in its start mode, its first step due at once.
    pub fn new(config: Rc<AiConfig>, player: bool, now: u64) -> Brain {
        let start = config.start_mode_for(player);
        Brain {
            config,
            player,
            mode: start,
            base: start,
            target: 0,
            target_set_ms: now,
            last_attack_ms: None,
            next_ms: now,
            locked: false,
            master: 0,
            pets: Vec::new(),
            dominated_by: 0,
            woken: false,
            hold_until: 0,
            home: None,
            home_floor: None,
            interest: Vec::new(),
            fly_fallback: None,
            pursuit_until: 0,
            timers: Timers::default(),
            fidget_next: None,
            fear_check_ms: 0,
            fear_alarm_ms: None,
            frenzy_alarm_ms: None,
            step_aside_from: None,
            own_search_ms: 0,
            next_out_of_ammo_ms: 0,
            threat: 0,
            released_pet: false,
            birth_pos: [0.0; 3],
            birth_angles: [0.0; 3],
        }
    }

    /// A new target (0: none): the next step is due at `now` and the target timers count from it.
    pub fn aim_at(&mut self, target: Id, now: u64) {
        self.next_ms = now;
        self.target_set_ms = now;
        self.target = target;
    }

    /// The mode "back to base" returns to: `AI_MODE_PET` for a pet, else the base mode.
    pub fn return_mode(&self) -> Mode {
        if self.master != 0 {
            Mode::Pet
        } else {
            self.base
        }
    }
}
