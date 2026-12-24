//! The orders of the player's world input in the live engine (the decisions are [`vtm_game::ui::world_input`], the
//! clicks are read by the menu runtime, `crate::menus`):
//!
//! * presses reach the world only in the running game view with no pane holding the cursor and the world camera in
//!   follow mode, at the start of the game frame on the target of the previous UI update;
//!   presses are handled left, right, middle, and the last one handled decides the negative flash (250 ms and the UI
//!   sound `NEGATIVE`, `items` §11); a press of SPACE ends the controlled character's action and walk;
//! * a walk order (`movement` rev 5 §3.6, §3.1: speed by SHIFT or the middle button, else the 300-unit rule,
//!   times the movement-speed factor; refused on an occupied destination; CTRL stops the party first; SPACE only turns;
//!   the walk-target marker of `world` §13.5 item 1) and the repeats of the held left button on a 200 ms
//!   lattice of game time;
//! * a pick-up (`items` rev 9 §3.4: reach 50, tested at once and every 150 ms while walking to the approach
//!   point), a use, an unstake (`combat`
//!   §10.2, `natives actor` §7.2: reach 60 − the helper's radius), an attack (`combat` rev 10 §3.5, a
//!   temporary weapon from the cursor §3.7), a drop on the floor (`items` §3.5: at once within 50 units or 50
//!   units towards the point, else a walk with distance tests every 500 ms; the item at exactly the point, no rotation);
//! * the use button: a scroll's discipline, the item back into the inventory, the
//!   current discipline; the dismissable effect icon; the developer placement.

use vtm_formats::config::Action;
use vtm_game::rpg::combat::rules::in_reach;
use vtm_game::rpg::combat::system::Aim;
use vtm_game::rpg::combat::types::EffectType;
use vtm_game::rpg::disciplines::data::Aiming;
use vtm_game::rpg::disciplines::world::{DisciplineWorld, EndReason, Flag};
use vtm_game::sim::path::PolyRef;
use vtm_game::sim::walk::OrderSpeed;
use vtm_game::ui::world_input::{
    self as wi, AttackAim, CastAim, Click, CurrentDiscipline, Held, Interaction, Keys, Order,
    RepeatInputs, RepeatStep, WalkRepeat,
};
use vtm_platform::input::{Input, MouseButton, MouseEventKind};
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::CastTarget;

use super::Handle;

/// The reach of a click's pick-up and the
/// interval of its tests.
pub const PICKUP_REACH: f32 = 50.0;
pub const PICKUP_TEST_MS: u64 = 150;
/// The reach of a click's use order and the interval of its tests.
pub const USE_REACH: f32 = 75.0;
pub const USE_TEST_MS: u64 = 250;
/// The unstake reach: 60 − the helper's own radius, and the place of the helper in front of the
/// staked actor. The interval of its tests is the feeding approach's (D).
pub const UNSTAKE_REACH: f32 = 60.0;

pub const UNSTAKE_TEST_MS: u64 = 250;
/// The `unstake` motion.
const UNSTAKE_MOTION: i32 = 150;

/// What a click's order under way waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionKind {
    PickUp(Guid),
    Use(Guid),
    Unstake(Guid),
    /// A walk to drop the carried item at the point.
    Drop {
        item: Guid,
        point: [f64; 3],
    },
}

/// A click's order under way: the character, what it waits for and the game time of its next test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClickAction {
    pub a: Guid,
    pub kind: ActionKind,
    pub next_ms: u64,
}

/// The world input's state in the live engine.
#[derive(Default)]
pub struct InputState {
    /// The attack the held attack button asks for at the end of a swing: the controlled
    /// character, the aim, the mode and the flags; set in every game frame.
    pub attack_held: Option<(Guid, Aim, i32, i32)>,
    /// The orders of clicks under way (pick-ups, uses, unstakes, walks to drop).
    pub actions: Vec<ClickAction>,
    /// What the last UI update left for the presses of the next game frame; `None` while presses do not reach the
    /// world (a pane holds the cursor, a screen covers the game view).
    pub context: Option<ClickContext>,
    /// The repeats of a click's walk order while the left button stays held.
    pub walk_repeat: WalkRepeat,
    /// The character and the destination of the click walk the repeats belong to.
    pub repeat_walk: Option<(Guid, [f64; 3])>,
}

/// The state of the UI that the player's presses act on (published by the menu runtime after its update).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClickContext {
    /// The world rollover's target and its interaction.
    pub target: Option<(Guid, Interaction)>,
    /// The rollover's search was ended by a blocking thing that does not qualify.
    pub blocked: bool,
    /// The dismissable effect whose icon is under the cursor.
    pub effect_icon: Option<i32>,
    /// The cursor in the virtual screen, the game size and the world view of the frame (its rectangle and φ,
    /// `world` §2, §3.1, §3.2).
    pub cursor: (f32, f32),
    pub size: (u32, u32),
    pub view: render::world3d::projection::View,
    /// The gameplay option `RepeatAttack`.
    pub repeat_attack: bool,
    /// Developer keys enabled (`-devmode`).
    pub devmode: bool,
}

/// How a press ended for the negative flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// The order started.
    Started,
    /// Nothing to do, the same order already runs, or the character cannot act now: no flash.
    Quiet,
    /// Refused: the negative cursor flashes.
    Refused,
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    wi::dist(a, b)
}

/// `ai` rev 34 §8.5: (the bar of the mouse orders, the bar of the held-button repeats) of an order taker
/// whose own input bar is `actor_barred`; `possessed`: it is the actor a possession passed control to, not the
/// party's controlled character, so its mouse orders are never barred while its repeats are.
fn input_bars(actor_barred: bool, possessed: bool) -> (bool, bool) {
    (actor_barred && !possessed, actor_barred)
}

impl Handle {
    /// The player's world input of a game frame, before the thing updates (`hud` §13.6; O
    /// `m6/walkmark_probe11`: the player has made the first step of the walk in the frame of the click).
    pub fn world_input(&self, input: &Input, now_ms: u64) {
        let Some(a) = self.order_taker() else {
            let mut st = self.st();
            st.sys.input.walk_repeat.stop();
            st.sys.input.repeat_walk = None;
            st.sys.input.attack_held = None;
            return;
        };
        let context = self.st().sys.input.context;
        let follow = self
            .run(|r, _| r.camera.mode() == vtm_game::camera::CameraMode::Follow)
            .unwrap_or(false);
        let reach = context.filter(|_| follow);
        let bindings = self.0.ui.borrow().bindings;
        let pressed = |b: MouseButton| {
            input
                .mouse_events()
                .any(|e| e.kind == MouseEventKind::Button(b, true))
        };
        let (left, right, middle) = (
            pressed(MouseButton::Left),
            pressed(MouseButton::Right),
            bindings.pressed(input, Action::AltClick),
        );
        let keys = Keys::held(|a| bindings.down(input, a));
        // `storyteller` §2 point 4: in storyteller mode a left click selects a thing or places the viewer (ALT:
        // puts the selected thing there); no click gives an order.
        if self.st_mode_on() && self.st_allowed() {
            if left && let Some(c) = reach {
                let target = c.target.map(|(t, _)| t);
                let ground = crate::menus::rollover::ground_face_under_cursor(
                    self, c.cursor, c.size, c.view,
                )
                .map(|(g, s, _)| (g.point, s));
                self.st_world_click(target, ground, keys.alt, keys.space);
            }
            let mut st = self.st();
            st.sys.input.walk_repeat.stop();
            st.sys.input.repeat_walk = None;
            st.sys.input.attack_held = None;
            return;
        }
        // `ai` rev 34 §8.5: the bar on the player's input (frenzied, mesmerised, dazed, afraid, dominated,
        // a pet) is tested for the mouse orders only when their receiver is the party's controlled character, so the
        // possessed actor's orders are barred by none of them; the held-button repeats (the walk and the attack
        // repeat) test it on the actor itself, so the possessed actor, dominated for the whole possession, gets none.
        let (barred, repeats_barred) = input_bars(
            self.input_barred(a),
            self.possessed().is_some_and(|p| p == a),
        );
        // `combat` §3.5 rev 10: the attack the held button asks for when a swing's reload has run out.
        let attack_held = reach
            .filter(|c| c.repeat_attack && !repeats_barred)
            .and_then(|c| c.target)
            .filter(|(_, i)| i.attacks())
            .and_then(|(t, _)| {
                wi::held_attack(
                    input.button_down(MouseButton::Left),
                    bindings.down(input, Action::AltClick),
                    keys.space,
                )
                .map(|(mode, flags)| (a, Aim::Thing(t), mode, flags))
            });
        self.st().sys.input.attack_held = attack_held;
        self.end_repeats_with_walk(a);
        if let Some(c) = reach {
            // §13.6: a press of the stop key (SPACE) ends the controlled character's current action and walk.
            if bindings.pressed(input, Action::Stop) {
                self.cancel_click_actions(a);
                Self::end_action_and_walk(self, a);
            }
            let mut flash = None;
            for (b, button) in [
                (left, wi::Button::Left),
                (right, wi::Button::Right),
                (middle, wi::Button::Middle),
            ] {
                if !b {
                    continue;
                }
                let click = self.click_of(a, &c, button, keys, barred);
                let order = wi::order(&click);
                // `sync model` §3: a network game's client sends its action as a request and does nothing
                // else; the host's walk and action messages come back.
                if self.net_client() {
                    self.net_order(order, &c);
                    continue;
                }
                let outcome = self.player_order(a, order, now_ms);
                log::debug!(target: "vtm::clicks", "t={} {button:?} {order:?} by {a}: {outcome:?}", self.st().t);
                flash = Some(outcome == Outcome::Refused);
            }
            if flash == Some(true) {
                self.negative_flash();
            }
        }
        // `movement` §3.6: the check of the held left button's repeats (none on a network game's client: its
        // walks are the host's).
        if self.net_client() {
            return;
        }
        let mut repeat = self.st().sys.input.walk_repeat;
        if repeat.active() {
            let ground = reach.and_then(|c| {
                crate::menus::rollover::ground_under_cursor(self, c.cursor, c.size, c.view)
            });
            let distance = ground
                .and_then(|g| self.distance_to(a, g.point))
                .unwrap_or(0.0);
            let i = RepeatInputs {
                barred: repeats_barred,
                left_held: input.button_down(MouseButton::Left),
                fresh_press: left,
                pane_holds_cursor: reach.is_none(),
                ground,
                distance,
                shift: keys.shift,
            };
            let step = repeat.step(now_ms, &i);
            self.st().sys.input.walk_repeat = repeat;
            if let RepeatStep::Repeat { point, run } = step {
                // A repeat: a new walk order, no party stop, no marker, a refusal shows nothing.
                if let Ok(dest) = self.click_walk(a, point, run, false) {
                    self.st().sys.input.repeat_walk = Some((a, dest));
                }
            }
        }
    }

    /// A network game's host: a client's move request `0x1e` action 1 walks actor `a`
    /// to the point as a click on the floor does (no marker, no run key: the 300-unit rule). Whether a walk started.
    pub(crate) fn net_move(&self, a: Guid, point: [f64; 3]) -> bool {
        self.click_walk(a, point, false, false).is_ok()
    }

    /// A network game's host: whether a request's face key names a face in the
    /// actor's location: sector number = key ÷ 4,194,304, face number = key mod 4,194,304; no face when the actor is
    /// in no location, the sector number is not below that level's sector count or the face number not below that
    /// sector's face count (a key of 0 names face 0 of sector 0).
    pub(crate) fn net_face(&self, a: Guid, key: u32) -> bool {
        let (sector, face) = (
            (key / vtm_mpnet::play_msg::FACE_KEY_SECTOR) as usize,
            (key % vtm_mpnet::play_msg::FACE_KEY_SECTOR) as usize,
        );
        let st = self.0.st.borrow();
        let in_run = |r: &crate::game::Running| -> Option<bool> {
            let ti = r.index_of(a)?;
            if r.gone[ti] || r.world.things[ti].sector.is_none() {
                return Some(false);
            }
            Some(
                r.geo
                    .sectors
                    .get(sector)
                    .is_some_and(|s| face < s.surfaces.len()),
            )
        };
        if let Some(v) = st.running.as_ref().and_then(in_run) {
            return v;
        }
        st.chron
            .as_ref()
            .and_then(|c| c.parked.values().find_map(in_run))
            .unwrap_or(false)
    }

    /// A network game's host: a client's use request (action 4) as the click's use order.
    pub(crate) fn net_use(&self, a: Guid, target: Guid) {
        let now_ms = self.st().game_ms.max(0) as u64;
        let _ = self.click_use(a, target, false, now_ms);
    }

    /// A network game's host: a client's pickup request (action 3) as the click's pickup order.
    pub(crate) fn net_pick_up(&self, a: Guid, item: Guid) {
        let now_ms = self.st().game_ms.max(0) as u64;
        let _ = self.click_pickup(a, item, false, now_ms);
    }

    /// A network game's host: a client's attack request (action 2, `messages thing` §6.1): a weapon id that
    /// names a weapon of the actor other than its current one is wielded first; then target 0 attacks the point, an
    /// actor, player or container is attacked. Whether the attack started.
    pub(crate) fn net_attack(
        &self,
        a: Guid,
        target: Guid,
        point: [f32; 3],
        mode: i32,
        weapon: Guid,
        flags: i32,
    ) -> bool {
        let Some(rpg) = self.rpg() else { return false };
        if weapon != 0 && rpg.items.is_item(weapon) && rpg.items.inventory(a).contains(&weapon) {
            rpg.items.switch_weapon(a, weapon);
        }
        let aim = if target == 0 {
            Aim::Point(point)
        } else {
            Aim::Thing(target)
        };
        self.player_attack(a, aim, mode, flags, None) == Outcome::Started
    }

    /// A network game's host: a client's cast request `0x18`: a scroll the caster holds
    /// casts from the scroll; otherwise the named discipline (the current one when no name) must be the caster's, it
    /// becomes current, and the cast follows the single-player rules (bit 8 of the flags: at once, no approach).
    pub(crate) fn net_cast(
        &self,
        a: Guid,
        discipline: &str,
        target: Guid,
        point: [f32; 3],
        scroll: Guid,
        flags: i32,
    ) -> bool {
        let Some(rpg) = self.rpg() else { return false };
        let aim = if target != 0 {
            CastAim::Thing(target)
        } else if point != [0.0; 3] {
            CastAim::Point(point.map(f64::from))
        } else {
            CastAim::None
        };
        let walk = flags & 8 == 0;
        if scroll != 0
            && rpg.items.inventory(a).contains(&scroll)
            && rpg
                .items
                .item(scroll)
                .is_some_and(|i| i.template.scroll.is_some())
        {
            return self.player_cast_with(a, aim, Some(scroll), flags, walk) == Outcome::Started;
        }
        if !discipline.is_empty() && !rpg.disc.select_named(self, a, discipline) {
            return false;
        }
        self.player_cast_with(a, aim, None, flags, walk) == Outcome::Started
    }

    /// A network game's host: a client's feeding request (action 7): `Feed` on an actor or player.
    pub(crate) fn net_feed(&self, a: Guid, victim: Guid) -> bool {
        DisciplineWorld::is_actor(self, victim)
            && self.rpg().is_some_and(|r| r.disc.feed(self, a, victim))
    }

    /// A network game's host: a client's end of its feeding (action 21).
    pub(crate) fn net_stop_feeding(&self, a: Guid) {
        if let Some(r) = self.rpg() {
            r.disc.stop_feeding(self, a);
        }
    }

    /// Whether the game is a client of a network game (`crate::netplay`).
    pub fn net_client(&self) -> bool {
        self.0.net_client.get()
    }

    /// A network game's client: the order of a click becomes the action request of `messages thing` §6.1 (a
    /// floor click a move with the face under the point, a use, a pickup, an attack); the other orders send nothing.
    fn net_order(&self, order: Order, c: &ClickContext) {
        use crate::netplay::NetOut;
        use vtm_mpnet::play_msg::{action, face_key};
        let out = match order {
            Order::Walk { point, .. } => {
                let face = crate::menus::rollover::ground_face_under_cursor(
                    self, c.cursor, c.size, c.view,
                )
                .map(|(_, sector, surface)| face_key(sector, surface));
                Some(NetOut::Move {
                    point: point.map(|v| v as f32),
                    face,
                    flags: 0,
                })
            }
            Order::Use { target, .. } => Some(NetOut::Action {
                action: action::USE,
                target: target as u32,
                point: [0.0; 3],
                flags: 0,
                attack: None,
            }),
            Order::PickUp { item, .. } => Some(NetOut::Action {
                action: action::PICK_UP,
                target: item as u32,
                point: [0.0; 3],
                flags: 0,
                attack: None,
            }),
            Order::Attack {
                aim, mode, flags, ..
            } => {
                let (target, point) = match aim {
                    AttackAim::Thing(t) => (t as u32, [0.0; 3]),
                    AttackAim::Point(p) => (0, p.map(|v| v as f32)),
                };
                // `messages thing` §6.1: offset 33 is the id of the actor's current weapon (0 = none).
                let weapon = self
                    .controlled_guid()
                    .map_or(0, |a| self.worn_weapon_item(a));
                Some(NetOut::Action {
                    action: action::ATTACK,
                    target,
                    point,
                    flags: flags as u32,
                    attack: Some((mode as u8, weapon.max(0) as u32)),
                })
            }
            // `messages rpg` §7.5: the cast goes to the host as `0x18` with the current discipline's name.
            Order::Cast { aim, scroll, flags } => {
                let discipline = self
                    .rpg()
                    .and_then(|r| {
                        r.disc
                            .current_discipline(self.controlled_guid().unwrap_or(0))
                            .map(|d| r.disc.catalogue.get(d).name.clone())
                    })
                    .unwrap_or_default();
                if discipline.is_empty() && scroll.is_none() {
                    None
                } else {
                    let (target, point) = match aim {
                        CastAim::Thing(t) => (t as u32, [0.0; 3]),
                        CastAim::Point(p) => (0, p.map(|v| v as f32)),
                        CastAim::None => (0, [0.0; 3]),
                    };
                    Some(NetOut::Cast {
                        discipline: discipline.to_ascii_lowercase().into_bytes(),
                        target,
                        point,
                        scroll: scroll.unwrap_or(0) as u32,
                        flags: flags as u32,
                    })
                }
            }
            // `messages rpg` §3.3: a cancellable effect's dismissal is a cancel request.
            Order::Dismiss(id) => Some(NetOut::CancelEffect(id as u32)),
            _ => None,
        };
        if let Some(o) = out {
            self.0.ui.borrow().net.borrow_mut().out.push(o);
        }
    }

    /// The press of a button as [`wi::order`] sees it.
    fn click_of(
        &self,
        a: Guid,
        c: &ClickContext,
        button: wi::Button,
        keys: Keys,
        barred: bool,
    ) -> Click {
        let needs_ground = c.target.is_none();
        let ground = needs_ground
            .then(|| crate::menus::rollover::ground_under_cursor(self, c.cursor, c.size, c.view))
            .flatten();
        let player = self
            .on(a, |r, ti, i| {
                i.codex.type_value("PLAYER") == Some(r.world.things[ti].thing_type)
            })
            .unwrap_or(false);
        let discipline = self
            .rpg()
            .and_then(|r| {
                let d = r.disc.current_discipline(a)?;
                Some(if r.disc.catalogue.get(d).aiming() == Aiming::Point {
                    CurrentDiscipline::TargetArea
                } else {
                    CurrentDiscipline::Other
                })
            })
            .unwrap_or(CurrentDiscipline::None);
        Click {
            button,
            keys,
            target: c.target,
            blocked: c.blocked,
            ground,
            held: self.held_for_click(a),
            barred: barred && player,
            ranged: self.wielded_ranged(a),
            effect_icon: c.effect_icon,
            devmode: c.devmode,
            discipline,
        }
    }

    /// The controlled character, `None` without one.
    pub fn controlled_player(&self) -> Option<Guid> {
        let a = vtm_game::services::misc::Party::current_player(self);
        (a != 0).then_some(a)
    }

    /// The actor control has passed to by a possession, while it exists.
    pub(crate) fn possessed(&self) -> Option<Guid> {
        self.run(|r, _| r.possessed_viewer.filter(|&g| r.index_of(g).is_some()))
            .flatten()
    }

    /// The actor the player's mouse orders, their held-button repeats and the discipline and quick-use keys go to:
    /// the possessed actor while control has passed to it, else
    /// the controlled character.
    pub(crate) fn order_taker(&self) -> Option<Guid> {
        self.possessed().or_else(|| self.controlled_player())
    }

    /// The brain is frenzied, mesmerised, dazed or afraid, dominated or a pet's.
    fn input_barred(&self, a: Guid) -> bool {
        self.ai_part().is_some_and(|r| r.ai.ai.input_barred(a))
    }

    /// The current mode of the character's wielded weapon is ranged (bit 0x1).
    fn wielded_ranged(&self, a: Guid) -> bool {
        use vtm_game::rpg::combat::world::CombatWorld;
        let Some(r) = self.combat_part() else {
            return false;
        };
        let w = CombatWorld::weapon(self, a);
        w != 0
            && r.combat
                .combat
                .current_mode(self, w)
                .is_some_and(|(data, m)| {
                    data.modes[m].has(vtm_game::rpg::combat::data::weapon_flag::RANGED)
                })
    }

    /// What the character carries on the cursor (its hand).
    pub fn held_for_click(&self, a: Guid) -> Held {
        let Some(rpg) = self.rpg() else {
            return Held::Nothing;
        };
        match rpg.items.hand(a) {
            None => Held::Nothing,
            Some(i) if rpg.items.throwable(i) => Held::Throwable(i),
            Some(i) => match rpg.items.item(i) {
                Some(it) if it.template.item_type == Some(11) && it.template.scroll.is_some() => {
                    Held::Scroll(i, rpg.items.can_use(a, i))
                }
                _ => Held::Item(i),
            },
        }
    }

    /// The 3-D distance from the character to a point.
    pub fn distance_to(&self, a: Guid, p: [f64; 3]) -> Option<f64> {
        self.on(a, |r, ti, _| dist(r.sim.things[ti].pos, p))
    }

    /// The "can act now" test of `natives actor` §9.1: the next-action time reached, not dead, not restrained.
    fn can_act_now(&self, a: Guid) -> bool {
        DisciplineWorld::now_ms(self) >= DisciplineWorld::action_time(self, a)
            && !self.rpg_flag(a, Flag::Dead)
            && !self.rpg_flag(a, Flag::Restrained)
    }

    /// The attack the held attack button asks for, `None` when none.
    pub fn set_attack_held(&self, held: Option<(Guid, Aim, i32, i32)>) {
        self.st().sys.input.attack_held = held;
    }

    /// The negative cursor flash and the UI sound `NEGATIVE`.
    fn negative_flash(&self) {
        if let Some(r) = self.rpg() {
            vtm_game::rpg::items::ItemHost::negative(&r.items.host);
        }
    }

    /// The repeats belong to the click's walk: when it ends (arrival, `Stop`, another order), no further check.
    fn end_repeats_with_walk(&self, a: Guid) {
        let walk = self.st().sys.input.repeat_walk;
        let Some((w, dest)) = walk else {
            self.st().sys.input.walk_repeat.stop();
            return;
        };
        let same = w == a
            && self
                .on(a, |r, ti, _| r.sim.walk(ti).map(|x| x.dest()))
                .flatten()
                .is_some_and(|d| d == dest);
        if !same {
            let mut st = self.st();
            st.sys.input.walk_repeat.stop();
            st.sys.input.repeat_walk = None;
        }
    }

    /// The click orders under way of the character end.
    fn cancel_click_actions(&self, a: Guid) {
        let had = {
            let mut st = self.st();
            let n = st.sys.input.actions.len();
            st.sys.input.actions.retain(|x| x.a != a);
            st.sys.input.actions.len() != n
        };
        // `combat` §3.4 rev 19: the cancel of an action other than an attack, a swing, a feed, a cast
        // motion or a script-started action (here: a click order under way) clears the attack target.
        if had {
            self.note_action_target(a, None);
        }
    }

    /// The character's current action and walk end (`natives actor` §9.2 for the action; a feed of the character
    /// or on it ends as a cancelled action, `disciplines` §8.4, VERIFICATION Q230).
    fn end_action_and_walk(h: &Handle, a: Guid) {
        h.combat_cancel(a);
        if let Some(r) = h.rpg() {
            r.disc.cancel_cast(a);
            r.items
                .host
                .pending
                .borrow_mut()
                .retain(|&(x, _, _)| x != a);
        }
        // As `CancelActorAction`: nothing for a character that cannot act now (a restrained victim stays fed).
        if h.can_act_now(a) {
            h.cancel_feeding(a);
        }
        vtm_game::services::thing::Movement::stop_move(h, a);
    }

    /// A new order ends the character's other actions: an attack, a pending cast, an approach of the natives, a feed
    /// (as a cancelled action, `disciplines` §8.4, VERIFICATION Q230), a click order under way.
    pub(crate) fn end_other_actions(&self, a: Guid) {
        self.combat_cancel(a);
        if let Some(r) = self.rpg() {
            r.disc.cancel_cast(a);
            r.items
                .host
                .pending
                .borrow_mut()
                .retain(|&(x, _, _)| x != a);
        }
        self.cancel_feeding(a);
        self.cancel_click_actions(a);
    }

    /// The can-act test of a click order, made after the order's own refusals that do not depend on the
    /// character's action:
    /// true when the order starts nothing in this press and flashes nothing: the character cannot act now (busy, the
    /// first 1,000 ms of its feed and its stop motion included, dead or restrained), or it feeds or is fed and can
    /// act: that feed then ends as `StopFeeding`, the stop motion making the character busy.
    fn order_blocked(&self, a: Guid) -> bool {
        if !self.can_act_now(a) {
            return true;
        }
        let feeding = self
            .rpg()
            .is_some_and(|r| r.disc.feed_of(a).is_some() || r.disc.feeder_of(a).is_some());
        feeding && self.cancel_feeding(a)
    }

    /// Carries out an order of the player's world input for the character.
    fn player_order(&self, a: Guid, order: Order, now_ms: u64) -> Outcome {
        match order {
            Order::Nothing => Outcome::Quiet,
            Order::Refused => Outcome::Refused,
            Order::Walk {
                point,
                run,
                party_stop,
            } => {
                if point.iter().any(|v| !v.is_finite()) {
                    return Outcome::Refused;
                }
                if self.order_blocked(a) {
                    return Outcome::Quiet;
                }
                if party_stop {
                    self.party_stop();
                }
                match self.click_walk(a, point, run, true) {
                    Ok(dest) => {
                        let mut st = self.st();
                        st.sys.input.walk_repeat.start(now_ms);
                        st.sys.input.repeat_walk = Some((a, dest));
                        Outcome::Started
                    }
                    Err(()) => Outcome::Refused,
                }
            }
            Order::Turn(p) => {
                // `movement` §3.6: SPACE turns the character at once to face the point (when it can act).
                if self.can_act_now(a) {
                    self.on(a, |r, ti, _| {
                        r.sim.look_at_pos(ti, p);
                        r.sync_from_sim();
                    });
                }
                Outcome::Quiet
            }
            Order::Drop {
                item,
                point,
                at_once,
                run,
            } => self.click_drop(a, item, point, at_once, run, now_ms),
            Order::PickUp { item, at_once } => self.click_pickup(a, item, at_once, now_ms),
            Order::Use { target, at_once } => self.click_use(a, target, at_once, now_ms),
            Order::Unstake(target) => self.click_unstake(a, target, now_ms),
            Order::Attack {
                aim,
                mode,
                flags,
                temporary,
            } => {
                let aim = match aim {
                    AttackAim::Thing(t) => Aim::Thing(t),
                    AttackAim::Point(p) => Aim::Point(p.map(|v| v as f32)),
                };
                self.player_attack(a, aim, mode, flags, temporary)
            }
            Order::Cast { aim, scroll, flags } => self.player_cast(a, aim, scroll, flags),
            Order::PutBack { item, else_cast } => {
                if self
                    .rpg()
                    .is_some_and(|r| r.items.hand(a) == Some(item) && r.items.put_back(a))
                {
                    return Outcome::Started;
                }
                match else_cast {
                    // `hud` §13.6: the cast goes with the click's flags.
                    Some((t, flags)) => self.player_cast(a, CastAim::Thing(t), None, flags),
                    None => Outcome::Refused,
                }
            }
            Order::Dismiss(id) => {
                if let Some(r) = self.rpg() {
                    r.disc.end_effect(self, a, id, EndReason::Removed);
                }
                Outcome::Quiet
            }
            Order::DevPlace { point, turn_only } => {
                vtm_game::services::thing::Movement::stop_move(self, a);
                self.on(a, |r, ti, _| {
                    if turn_only {
                        r.sim.look_at_pos(ti, point);
                    } else {
                        r.sim.set_position(ti, point);
                    }
                    r.sync_from_sim();
                });
                Outcome::Quiet
            }
        }
    }

    /// CTRL with a ground walk: every party member with the follow flag ends its action
    /// and its walk, and its brain (unless frenzied, mesmerised, dazed, afraid, dominated or a pet's) starts again and
    /// thinks again 100 ms later; a member standing by is left as it is.
    fn party_stop(&self) {
        let Some(rpg) = self.rpg() else { return };
        let members = rpg.party.followers();
        for &m in &members {
            self.cancel_click_actions(m);
            Self::end_action_and_walk(self, m);
        }
        if let Some(r) = self.ai_part() {
            r.ai.ai.members_stopped(self, &members);
        }
    }

    /// The attack order; with a temporary weapon the carried item is wielded for
    /// it, and put back when the attack does not start.
    fn player_attack(
        &self,
        a: Guid,
        aim: Aim,
        mode: i32,
        flags: i32,
        temporary: Option<Guid>,
    ) -> Outcome {
        let Some(rpg) = self.rpg() else {
            return Outcome::Quiet;
        };
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        let started_temp = temporary.is_some_and(|i| rpg.items.start_temporary_weapon(a, i));
        let ok = self
            .combat_part()
            .is_some_and(|r| r.combat.combat.start_attack(self, a, aim, mode, flags));
        if ok {
            rpg.items
                .host
                .pending
                .borrow_mut()
                .retain(|&(x, _, _)| x != a);
            self.cancel_click_actions(a);
            // `ai` §6.3 "party order": the start itself has alerted the party (`CombatWorld::attack_started`).
            Outcome::Started
        } else {
            if started_temp {
                rpg.items.cancel_temporary_weapon(a);
            }
            Outcome::Refused
        }
    }

    /// A walk order of a click: run speed with `run` (SHIFT or the middle button),
    /// otherwise the 300-unit rule, times the movement-speed factor; refused when the destination is occupied or no
    /// walk can start. An accepted order ends the character's other action (a walk of this kind just gets the new
    /// destination) and, with `marker`, starts the walk-target marker at the pushed point. The walk's destination.
    fn click_walk(
        &self,
        a: Guid,
        point: [f64; 3],
        run: bool,
        marker: bool,
    ) -> Result<[f64; 3], ()> {
        if point.iter().any(|v| !v.is_finite()) || !self.can_act_now(a) {
            return Err(());
        }
        let factor = self.move_factor(a);
        let mut path_refused = false;
        let dest = 'order: {
            let mut st = self.st();
            let st = &mut *st;
            let (Some(run_state), Some(install), Some(clips)) =
                (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
            else {
                return Err(());
            };
            let ti = run_state.index_of(a).ok_or(())?;
            run_state.sim.things[ti].speed_factor = factor;
            let res = run_state
                .sim
                .order_walk(ti, point, OrderSpeed::Auto { run_held: run });
            run_state.sim.things[ti].speed_factor = 1.0;
            if let Err(e) = res {
                log::debug!(target: "vtm::clicks", "walk to {point:?} refused: {e:?}");
                // `movement` rev 17 §6.1: an order the path search refuses has already
                // ended the character's current action when that was not a walk; the end does not stop it (a running
                // approach walk goes on to its point, at the refused order's speed).
                path_refused = matches!(e, vtm_game::sim::walk::Refusal::Path(_));
                break 'order None;
            }
            // A walk start chooses the standard motion.
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run_state, ti, clips, &mut rng);
            run_state.sync_from_sim();
            let dest = run_state.sim.walk(ti).map(|w| w.dest()).ok_or(())?;
            if marker {
                let n = run_state
                    .sim
                    .target_normal(ti, dest)
                    .unwrap_or([0.0, 0.0, 1.0]);
                run_state.scene.queued.start_walk_marker(dest, n);
            }
            Some(dest)
        };
        let already = self.st().sys.input.repeat_walk.is_some_and(|(w, _)| w == a);
        if !already && (dest.is_some() || path_refused) {
            self.end_other_actions(a);
        }
        dest.ok_or(())
    }

    /// The movement-speed factor (effect type 17; 1 without one).
    fn move_factor(&self, a: Guid) -> f64 {
        let f = f64::from(vtm_game::rpg::combat::world::CombatWorld::effect_value(
            self,
            a,
            EffectType::MoveSpeed,
        ));
        if f.is_finite() && f > 0.0 { f } else { 1.0 }
    }

    /// A walk of a click's order to a point without the occupancy test and the border push (a walk to drop, an
    /// approach): run when `run`, else walk; times the movement-speed factor. The marker starts at the point with
    /// `marker`. Whether the walk started.
    fn approach_walk(&self, a: Guid, point: [f64; 3], run: bool, marker: bool) -> bool {
        let factor = self.move_factor(a);
        {
            let mut st = self.st();
            let st = &mut *st;
            let (Some(run_state), Some(install), Some(clips)) =
                (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
            else {
                return false;
            };
            let Some(ti) = run_state.index_of(a) else {
                return false;
            };
            let m = &run_state.sim.things[ti];
            let speed = if run { m.run_speed } else { m.walk_speed } * factor;
            let ok = run_state.sim.send_actor_to_pos(ti, point, speed);
            if ok {
                // The approach of a click's action, no walk action.
                run_state.sim.end_walk_action(ti);
                let mut rng = st.rand.clone().expect("random generator");
                crate::game::request_standard(install, run_state, ti, clips, &mut rng);
                run_state.sync_from_sim();
                if marker {
                    let n = run_state
                        .sim
                        .target_normal(ti, point)
                        .unwrap_or([0.0, 0.0, 1.0]);
                    run_state.scene.queued.start_walk_marker(point, n);
                }
            }
            ok
        }
    }

    /// The reach test of `combat` §3.2 between the character and a thing with range ρ.
    fn click_in_reach(&self, a: Guid, t: Guid, rho: f32) -> bool {
        let (Some(pa), Some(pt)) = (
            self.on(a, |r, ti, _| r.world.things[ti].position),
            self.on(t, |r, ti, _| r.world.things[ti].position),
        ) else {
            return false;
        };
        in_reach(pa, &self.ai_shape(a), pt, &self.ai_shape(t), rho)
    }

    /// The destination and goal polygon of an action's approach to its target thing (`movement` rev 26 / 28
    /// §6.1, §9.2 "Stored, not looked up", Q1824, V62; `items` §3.4): the target's **stored** standing polygon as
    /// it is (a script's `SetPosition` does not change it) with the target's current (x, y) and z on that polygon's
    /// plane. Only a target without a stored polygon gets one, by the ray of §9.2 at its current place (stored); when
    /// that finds none, an actor or player target is not approached (`None`), another thing at the first of A (the
    /// thing's radius short of it on the horizontal line from the character, at the thing's height), A at the
    /// character's height, B ((the character's radius + the thing's radius + 45) short of it), B at the character's
    /// height that has a polygon below it, that polygon stored as the target's standing polygon (a radius 0 for a thing
    /// that does not collide). `None` when none has one.
    pub(crate) fn approach_goal(&self, a: Guid, t: Guid) -> Option<([f64; 3], PolyRef)> {
        let pa = self.on(a, |r, ti, _| {
            (r.sim.things[ti].pos, r.sim.things[ti].path_radius())
        })?;
        self.run(|r, i| {
            let ti = r.index_of(t)?;
            let creature = ["ACTOR", "PLAYER"]
                .iter()
                .any(|k| i.codex.type_value(k) == Some(r.world.things[ti].thing_type));
            let sim = &mut r.sim;
            let m = &sim.things[ti];
            let (pos, sector, shape, radius) = (m.pos, m.sector, m.ray_shape(), m.path_radius());
            let on_floor = |nav: &vtm_game::sim::path::NavLevel, p: [f64; 3], poly: PolyRef| {
                let z = nav.polygon(poly)?.plane_z(p[0], p[1]).unwrap_or(p[2]);
                Some(([p[0], p[1], z], poly))
            };
            if let Some(poly) = m.standing {
                return on_floor(&sim.nav, pos, poly);
            }
            if let Some(poly) = sim.nav.ray_floor(pos, sector, shape) {
                sim.things[ti].standing = Some(poly);
                return on_floor(&sim.nav, pos, poly);
            }
            if creature {
                return None;
            }
            let (dx, dy) = (pa.0[0] - pos[0], pa.0[1] - pos[1]);
            let l = (dx * dx + dy * dy).sqrt();
            let short = |by: f64, z: f64| {
                if l > 0.0 {
                    [pos[0] + by * dx / l, pos[1] + by * dy / l, z]
                } else {
                    [pos[0], pos[1], z]
                }
            };
            let b = pa.1 + radius + 45.0;
            let found = [
                short(radius, pos[2]),
                short(radius, pa.0[2]),
                short(b, pos[2]),
                short(b, pa.0[2]),
            ]
            .into_iter()
            .find_map(|p| {
                let poly = sim.nav.ray_floor(p, sector, shape)?;
                on_floor(&sim.nav, p, poly)
            })?;
            sim.things[ti].standing = Some(found.1);
            Some(found)
        })
        .flatten()
    }

    /// The start of a use of a thing: before
    /// its first approach, the ray of §9.2 at the target's current place, without first keeping the old polygon; the
    /// polygon found is stored (the old one kept when the ray finds none).
    pub(crate) fn use_start_ray(&self, t: Guid) {
        self.run(|r, _| {
            let ti = r.index_of(t)?;
            let m = &r.sim.things[ti];
            let poly = r.sim.nav.ray_floor(m.pos, m.sector, m.ray_shape())?;
            r.sim.things[ti].standing = Some(poly);
            Some(())
        });
    }

    /// Walks the character to a thing's approach point: run when the thing is more than 300 units away (3-D), else
    /// walk (`items` §3.4, `hud` §13.6: the distance to the item or target, not to its approach point).
    fn walk_to_thing(&self, a: Guid, t: Guid) -> bool {
        let Some((p, goal)) = self.approach_goal(a, t) else {
            return false;
        };
        let far = self
            .on(t, |r, ti, _| r.sim.things[ti].pos)
            .and_then(|q| self.distance_to(a, q))
            .is_some_and(|d| d > wi::WALK_DISTANCE);
        self.approach_walk_on(a, p, goal, far)
    }

    /// The walk of an action's approach to its target thing: to the approach point
    /// with the goal polygon given (no §6.1 search, no occupied test, no border push), run when `run`, else walk;
    /// times the movement-speed factor. Whether the walk started.
    pub(crate) fn approach_walk_on(
        &self,
        a: Guid,
        point: [f64; 3],
        goal: PolyRef,
        run: bool,
    ) -> bool {
        let factor = self.move_factor(a);
        let Some(speed) = self.on(a, |r, ti, _| {
            let m = &r.sim.things[ti];
            if run { m.run_speed } else { m.walk_speed }
        }) else {
            return false;
        };
        self.approach_send(a, point, goal, speed * factor)
    }

    /// The approach's walk order at `speed` (`MoveSim::send_actor_to_thing_on`); a started walk chooses the standard
    /// motion. Whether it started.
    pub(crate) fn approach_send(
        &self,
        a: Guid,
        point: [f64; 3],
        goal: PolyRef,
        speed: f64,
    ) -> bool {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run_state), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return false;
        };
        let Some(ti) = run_state.index_of(a) else {
            return false;
        };
        let ok = run_state
            .sim
            .send_actor_to_thing_on(ti, point, goal, speed)
            .is_ok();
        if ok {
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run_state, ti, clips, &mut rng);
            run_state.sync_from_sim();
        }
        ok
    }

    fn same_action(&self, a: Guid, kind: ActionKind) -> bool {
        self.st()
            .sys
            .input
            .actions
            .iter()
            .any(|x| x.a == a && x.kind == kind)
    }

    fn push_action(&self, a: Guid, kind: ActionKind, next_ms: u64) {
        let mut st = self.st();
        st.sys.input.actions.retain(|x| x.a != a);
        st.sys.input.actions.push(ClickAction { a, kind, next_ms });
    }

    /// The pick-up of a click.
    fn click_pickup(&self, a: Guid, item: Guid, at_once: bool, now_ms: u64) -> Outcome {
        let Some(rpg) = self.rpg() else {
            return Outcome::Quiet;
        };
        if self.same_action(a, ActionKind::PickUp(item)) {
            return Outcome::Quiet;
        }
        let loose = rpg
            .items
            .item(item)
            .is_some_and(|it| it.place == vtm_game::rpg::items::Place::Loose);
        if !loose
            || !vtm_game::rpg::items::ItemHost::loose_in_world_of(&rpg.items.host, item, a)
            || self.rpg_flag(a, Flag::Ethereal)
        {
            return Outcome::Refused;
        }
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        let in_reach = self.click_in_reach(a, item, PICKUP_REACH);
        if at_once && !in_reach {
            return Outcome::Quiet;
        }
        if in_reach {
            self.end_other_actions(a);
            self.set_targetted(item);
            self.note_action_target(a, Some(item));
            vtm_game::services::thing::Movement::stop_move(self, a);
            rpg.items.take(a, item);
            return Outcome::Started;
        }
        if !self.walk_to_thing(a, item) {
            return Outcome::Refused;
        }
        self.end_other_actions(a);
        self.set_targetted(item);
        // `combat` §3.4 rev 19: a pick-up sets the attack target to its item.
        self.note_action_target(a, Some(item));
        self.push_action(a, ActionKind::PickUp(item), now_ms + PICKUP_TEST_MS);
        Outcome::Started
    }

    fn set_targetted(&self, t: Guid) {
        self.on(t, |r, ti, i| {
            r.world.things[ti].flags |= i.codex.flag("TARGETTED");
        });
    }

    /// The use order of a click (`hud` §13.6: `ActorActionActivate` with reach 75; a container is broken open,
    /// anything else gets `clicked`).
    fn click_use(&self, a: Guid, target: Guid, at_once: bool, now_ms: u64) -> Outcome {
        if self.same_action(a, ActionKind::Use(target)) {
            return Outcome::Quiet;
        }
        if self.rpg_flag(a, Flag::Ethereal) {
            return Outcome::Refused;
        }
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        // `movement` rev 28 §6.1, §9.2: the start of a use looks the target's polygon up at its place.
        self.use_start_ray(target);
        let in_reach = self.click_in_reach(a, target, USE_REACH);
        if at_once && !in_reach {
            return Outcome::Quiet;
        }
        if in_reach {
            self.end_other_actions(a);
            self.note_action_target(a, Some(target));
            vtm_game::services::thing::Movement::stop_move(self, a);
            self.activate_in_reach(a, target);
            return Outcome::Started;
        }
        if !self.walk_to_thing(a, target) {
            return Outcome::Refused;
        }
        self.end_other_actions(a);
        self.set_targetted(target);
        // `combat` §3.4 rev 19: a use sets the attack target to its target.
        self.note_action_target(a, Some(target));
        self.push_action(a, ActionKind::Use(target), now_ms + USE_TEST_MS);
        Outcome::Started
    }

    /// The use order of `ActorActionActivate`:
    /// the order of a click. The same action on the same target does not start again (false). In
    /// reach (75) the target is activated at once; with flag 8 a target out of reach gives false; otherwise the actor
    /// walks (within 300 units) or runs to the target's approach point and the reach is tested
    /// every 250 ms of game time; false without an approach point or a path. Every start first ends the actor's other
    /// action.
    pub(crate) fn native_use(&self, a: Guid, target: Guid, flags: i32) -> bool {
        if self.same_action(a, ActionKind::Use(target)) {
            return false;
        }
        // `movement` rev 28 §6.1, §9.2: the start of a use looks the target's polygon up at its place.
        self.use_start_ray(target);
        if self.click_in_reach(a, target, USE_REACH) {
            self.end_other_actions(a);
            self.note_action_target(a, Some(target));
            vtm_game::services::thing::Movement::stop_move(self, a);
            self.activate_in_reach(a, target);
            return true;
        }
        if flags & 8 != 0 || !self.walk_to_thing(a, target) {
            return false;
        }
        self.end_other_actions(a);
        self.set_targetted(target);
        self.note_action_target(a, Some(target));
        let now = DisciplineWorld::now_ms(self);
        self.push_action(a, ActionKind::Use(target), now + USE_TEST_MS);
        true
    }

    /// The unstake order of a click.
    fn click_unstake(&self, a: Guid, target: Guid, now_ms: u64) -> Outcome {
        if self.same_action(a, ActionKind::Unstake(target)) {
            return Outcome::Quiet;
        }
        if target == a || !self.rpg_flag(target, Flag::Staked) {
            return Outcome::Refused;
        }
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        if self.start_unstake(a, target, now_ms) {
            Outcome::Started
        } else {
            Outcome::Refused
        }
    }

    /// Starts the unstake action of `a` on the staked `target` (`combat` §10.2; the order of a click and of
    /// `ActorActionUnstake`, `natives actor` §7.2): in reach (60 − the helper's radius, `hud` §13.6) the
    /// stake is pulled at once; else the helper walks to it and the reach is tested every 250 ms. False when no walk
    /// can start.
    pub(crate) fn start_unstake(&self, a: Guid, target: Guid, now_ms: u64) -> bool {
        // `combat` rev 12 §10.2 (V40): the same order on the same target while it runs does nothing.
        if self.same_action(a, ActionKind::Unstake(target)) {
            return true;
        }
        if self.unstake_in_reach(a, target) {
            self.end_other_actions(a);
            // `combat` §3.4 rev 19: an unstake sets the attack target to the staked actor.
            self.note_action_target(a, Some(target));
            vtm_game::services::thing::Movement::stop_move(self, a);
            self.pull_stake(a, target);
            return true;
        }
        if !self.walk_to_thing(a, target) && !self.walk_to_creature(a, target) {
            return false;
        }
        self.end_other_actions(a);
        self.note_action_target(a, Some(target));
        self.push_action(a, ActionKind::Unstake(target), now_ms + UNSTAKE_TEST_MS);
        true
    }

    /// A walk to a creature's position (by the 300-unit rule).
    fn walk_to_creature(&self, a: Guid, t: Guid) -> bool {
        let Some(p) = self.on(t, |r, ti, _| r.sim.things[ti].pos) else {
            return false;
        };
        let far = self
            .distance_to(a, p)
            .is_some_and(|d| d > wi::WALK_DISTANCE);
        self.approach_walk(a, p, far, false)
    }

    fn unstake_in_reach(&self, a: Guid, target: Guid) -> bool {
        let r = self
            .on(a, |r, ti, _| r.sim.things[ti].radius as f32)
            .unwrap_or(0.0);
        self.click_in_reach(a, target, UNSTAKE_REACH - r)
    }

    /// Pulling the stake: the helper turns to
    /// face the staked actor, then the staked actor turns to face the helper (towards its place before it moves; no
    /// turn of either when there is no horizontal distance); the helper is put at the staked actor's place plus 60
    /// units along its forward axis after its turn (rev 17), facing it already. Then the stake comes out (the victim's
    /// `unstaked` motion and foley, busy for the motion), the victim's `unstaked` motion starts once more with the
    /// same busy time, the helper plays `unstake` and the victim's `unstaked` foley plays again. Only the unstaked
    /// actor is busy: the helper's motion sets no busy time.
    fn pull_stake(&self, a: Guid, victim: Guid) {
        use vtm_game::rpg::combat::world::{CombatWorld, Motion};
        let vp = CombatWorld::position(self, victim);
        let hp = CombatWorld::position(self, a);
        if hp[0] != vp[0] || hp[1] != vp[1] {
            CombatWorld::face(self, a, vp);
            CombatWorld::face(self, victim, hp);
        }
        // `combat` rev 17 §10.2 (audit m8-audit8-4 item 3): the victim's forward axis (row r1 of its rotation,
        // `camera` §1.2) as it is after its turn, all three components; the turn is a level look-at, so the axis
        // is horizontal and the helper keeps the victim's height; a victim that does not turn keeps its previous
        // axis, which may carry a vertical part.
        let f = CombatWorld::rows(self, victim)[1];
        let front: [f32; 3] = std::array::from_fn(|k| vp[k] + UNSTAKE_REACH * f[k]);
        CombatWorld::set_position(self, a, front);
        let Some(r) = self.combat_part() else {
            return;
        };
        r.combat.combat.unstake(self, victim);
        if let Some(ms) = CombatWorld::play_motion(self, victim, &Motion::named("unstaked")) {
            CombatWorld::set_action_time(self, victim, CombatWorld::now_ms(self) + u64::from(ms));
        }
        // §10.2 rev 17 (audit item 2): the helper plays `unstake` tagged with the victim: the request sets its
        // pending feeding link to the victim, so the world draw places the helper's model in
        // the victim's pose until its next action-layer request or a type-19 tag ends the link.
        if vtm_game::services::thing::Animation::play_motion(self, a, UNSTAKE_MOTION, false, 30.0)
            >= 0
        {
            self.run(|r, _| {
                if let Some(an) = r.index_of(a).and_then(|ti| r.anims[ti].as_mut()) {
                    an.player.set_link(Some(victim));
                }
            });
        }
        CombatWorld::play_foley(
            self,
            victim,
            vtm_game::rpg::combat::types::event("unstaked"),
            victim,
        );
    }

    /// The drop on the floor of a click.
    fn click_drop(
        &self,
        a: Guid,
        item: Guid,
        point: [f64; 3],
        at_once: bool,
        run: bool,
        now_ms: u64,
    ) -> Outcome {
        let Some(rpg) = self.rpg() else {
            return Outcome::Quiet;
        };
        if rpg.items.hand(a) != Some(item) || self.rpg_flag(a, Flag::Ethereal) {
            return Outcome::Refused;
        }
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        let Some(pos) = self.on(a, |r, ti, _| r.sim.things[ti].pos) else {
            return Outcome::Quiet;
        };
        if at_once {
            let floor = |q: [f64; 3]| {
                self.on(a, |r, ti, _| {
                    let m = &r.sim.things[ti];
                    r.sim.nav.ray_floor(q, m.sector, m.ray_shape()).is_some()
                })
                .unwrap_or(false)
            };
            return match wi::drop_at_once(pos, point, floor) {
                Ok(p) => {
                    self.end_other_actions(a);
                    self.drop_now(a, item, p);
                    Outcome::Started
                }
                Err(_) => Outcome::Refused,
            };
        }
        let runs = wi::drop_runs(run, dist(pos, point));
        // `combat` §3.4 rev 19: a drop order that walks writes the item as the attack target and
        // the drop point as the attack point before the walk is tried (a refused walk keeps them).
        self.note_action_target(a, Some(item));
        self.note_attack_point(a, point.map(|x| x as f32));
        if !self.approach_walk(a, point, runs, true) {
            return Outcome::Refused;
        }
        self.end_other_actions(a);
        self.note_action_target(a, Some(item));
        self.push_action(a, ActionKind::Drop { item, point }, now_ms);
        // The first distance test is made in the frame of the click.
        self.update_click_actions_of(a, now_ms);
        Outcome::Started
    }

    /// The drop itself: in the sector of the point (found from the character's sector), else
    /// nothing is dropped and the item stays on the cursor (no flash); the item becomes a world thing at exactly the
    /// point with no rotation, its `drop` foley sounds; no script is asked.
    fn drop_now(&self, a: Guid, item: Guid, point: [f64; 3]) -> bool {
        self.rpg()
            .is_some_and(|r| r.items.drop_held(a, item, point.map(|v| v as f32)))
    }

    /// The click orders under way (pick-ups, uses, unstakes, walks to drop): each tested at its interval of game time.
    pub fn update_click_actions(&self) {
        let now = DisciplineWorld::now_ms(self);
        let actors: Vec<Guid> = self.st().sys.input.actions.iter().map(|x| x.a).collect();
        for a in actors {
            self.update_click_actions_of(a, now);
        }
    }

    fn update_click_actions_of(&self, a: Guid, now: u64) {
        let Some(act) = self
            .st()
            .sys
            .input
            .actions
            .iter()
            .find(|x| x.a == a)
            .copied()
        else {
            return;
        };
        if now < act.next_ms {
            return;
        }
        let alive = |g: Guid| self.on(g, |_, _, _| ()).is_some();
        let finish = |h: &Handle| h.st().sys.input.actions.retain(|x| x.a != a);
        let reschedule = |h: &Handle, ms: u64| {
            if let Some(x) = h.st().sys.input.actions.iter_mut().find(|x| x.a == a) {
                x.next_ms = now + ms;
            }
        };
        if !alive(a) {
            // A network game's host: the order of a player in another live location goes on in that location's
            // update.
            if !self.net_elsewhere(a) {
                finish(self);
            }
            return;
        }
        match act.kind {
            ActionKind::PickUp(item) => {
                let Some(rpg) = self.rpg() else { return };
                let loose = rpg
                    .items
                    .item(item)
                    .is_some_and(|it| it.place == vtm_game::rpg::items::Place::Loose)
                    && alive(item);
                if !loose {
                    finish(self);
                } else if self.click_in_reach(a, item, PICKUP_REACH) {
                    finish(self);
                    vtm_game::services::thing::Movement::stop_move(self, a);
                    rpg.items.take(a, item);
                } else if self.walk_to_thing(a, item) {
                    // Walking on towards the item at each test.
                    reschedule(self, PICKUP_TEST_MS);
                } else {
                    finish(self);
                }
            }
            ActionKind::Use(target) => {
                if !alive(target) {
                    finish(self);
                } else if self.click_in_reach(a, target, USE_REACH) {
                    finish(self);
                    vtm_game::services::thing::Movement::stop_move(self, a);
                    self.activate_in_reach(a, target);
                } else if self.is_walking(a) || self.walk_to_thing(a, target) {
                    reschedule(self, USE_TEST_MS);
                } else {
                    finish(self);
                }
            }
            ActionKind::Unstake(target) => {
                // `combat` rev 12 §10.2 "The unstake approach" (V40): a target no longer staked, gone or no
                // longer an actor stops the helper's walk and ends the order; within reach the stake is pulled; else
                // the helper walks towards the target and the next test is due 250 ms after this one (drifting).
                if !alive(target)
                    || !DisciplineWorld::is_actor(self, target)
                    || !self.rpg_flag(target, Flag::Staked)
                {
                    finish(self);
                    vtm_game::services::thing::Movement::stop_move(self, a);
                } else if self.unstake_in_reach(a, target) {
                    finish(self);
                    vtm_game::services::thing::Movement::stop_move(self, a);
                    self.pull_stake(a, target);
                } else {
                    // Rev 15 (D; audit m8-audit8-2): every out-of-reach test gives a new walk order to the target's
                    // current place (its standing polygon, with the approach's fallback off the walk mesh), also
                    // while the previous test's walk runs; the new order replaces it.
                    if !self.walk_to_thing(a, target) {
                        self.walk_to_creature(a, target);
                    }
                    reschedule(self, UNSTAKE_TEST_MS);
                }
            }
            ActionKind::Drop { item, point } => {
                let near = self
                    .distance_to(a, point)
                    .is_some_and(|d| d <= wi::DROP_REACH);
                if !near {
                    // A walk that ended farther away leaves the drop waiting until another order replaces it.
                    reschedule(self, wi::DROP_TEST_MS);
                    return;
                }
                finish(self);
                vtm_game::services::thing::Movement::stop_move(self, a);
                let holds = self.rpg().is_some_and(|r| r.items.hand(a) == Some(item));
                if holds {
                    self.drop_now(a, item, point);
                } else {
                    self.negative_flash();
                }
            }
        }
    }

    /// A click on the portrait hotspot of party slot `slot` (`hud` rev 20 §3.4; the rule is
    /// [`vtm_game::ui::hud::portrait::portrait_click`]): the left click makes the member controlled, or with an item on
    /// the cursor hands it over within 400 units (the receiver's pick-up with the `wear` foley, Q500); the right click
    /// casts a TARGET HEAD discipline on the member, from a carried scroll or the current discipline. Only the
    /// rule's refusals and a failed hand-over flash the negative cursor; the cast request's own
    /// outcome never does. The caller takes the click only while the status bar's hotspot is the hover element.
    /// The action taken.
    pub fn portrait_press(
        &self,
        slot: usize,
        right: bool,
    ) -> vtm_game::ui::hud::portrait::PortraitAction {
        use vtm_game::rpg::disciplines::data::flag::TARGET_HEAD;
        use vtm_game::ui::hud::portrait::{
            Carried, PortraitAction as A, PortraitClick, portrait_click,
        };
        let Some(rpg) = self.rpg() else {
            return A::Nothing;
        };
        let member = rpg.party.member(slot);
        if member == 0 {
            return A::Nothing;
        }
        let Some(a) = self.controlled_player() else {
            if right {
                return A::Nothing;
            }
            rpg.party.key_slot(slot);
            return A::Select;
        };
        let head = |name: &[u8]| {
            rpg.disc
                .catalogue
                .find(&String::from_utf8_lossy(name))
                .is_some_and(|d| rpg.disc.catalogue.get(d).flags & TARGET_HEAD != 0)
        };
        let held = self.held_for_click(a);
        let carried = match held {
            Held::Nothing => Carried::Nothing,
            // `hud` rev 20 §3.4: a scroll that carries a discipline; its usability is not tested here.
            Held::Scroll(i, _) => match rpg.items.item(i).and_then(|it| it.template.scroll) {
                Some((name, _)) => Carried::Scroll {
                    target_head: head(&name),
                },
                None => Carried::Item,
            },
            Held::Item(_) | Held::Throwable(_) => Carried::Item,
        };
        let at = |g: Guid| self.on(g, |r, ti, _| r.sim.things[ti].pos);
        let distance = at(member).and_then(|p| self.distance_to(a, p));
        let current_target_head = rpg
            .disc
            .current_discipline(a)
            .is_some_and(|d| rpg.disc.catalogue.get(d).flags & TARGET_HEAD != 0);
        let action = portrait_click(&PortraitClick {
            right,
            own: member == a,
            carried,
            distance,
            shop_open: rpg.items.trade_open(),
            current_target_head,
        });
        let scroll = match held {
            Held::Scroll(i, _) => Some(i),
            _ => None,
        };
        // `hud` rev 20 §3.4: the scroll's request has no flags (a member out of range is walked to); the
        // current discipline's has flag 8 ("at once": not walked to). The outcome of the cast request never flashes
        // the cursor here; only a refusal of the rule and a failed hand-over do.
        let refused = match action {
            A::Nothing => false,
            A::Select => {
                rpg.party.key_slot(slot);
                false
            }
            A::HandOver => !rpg.items.hand_over(a, member),
            A::Refuse => true,
            A::CastScroll => {
                let _ = self.player_cast_with(a, CastAim::Thing(member), scroll, 0, true);
                false
            }
            A::CastCurrent => {
                let _ = self.player_cast_with(a, CastAim::Thing(member), None, 8, false);
                false
            }
        };
        if refused {
            self.negative_flash();
        }
        action
    }

    fn is_walking(&self, a: Guid) -> bool {
        self.on(a, |r, ti, _| r.sim.is_moving(ti)).unwrap_or(false)
    }

    /// The cast that an item icon's right click makes first: a scroll on the
    /// cursor whose discipline is cast on things (`game.ndd` flag 0x04) is cast on the clicked item, then the current
    /// discipline when it is one cast on things (the scroll's walks into range, the current one's never walks).
    /// Whether the click ends there: a cast that started, or one refused because the character is busy; an attempt
    /// that did nothing lets the click go on to use the item.
    pub fn cast_on_item(&self, a: Guid, item: Guid) -> bool {
        use vtm_game::rpg::disciplines::data::flag::TARGET_INVENTORY;
        use vtm_game::rpg::disciplines::{CastOptions, Refusal};
        let Some(rpg) = self.rpg() else {
            return false;
        };
        let on_things = |name: &str| {
            rpg.disc
                .catalogue
                .find(name)
                .is_some_and(|i| rpg.disc.catalogue.get(i).has(TARGET_INVENTORY))
        };
        let ends = |r: Result<vtm_game::rpg::disciplines::Started, Refusal>| {
            matches!(r, Ok(_) | Err(Refusal::Busy))
        };
        if let Some(h) = rpg.items.hand(a)
            && let Some((name, level)) = rpg.items.item(h).and_then(|it| it.template.scroll.clone())
        {
            let name = String::from_utf8_lossy(&name).into_owned();
            if on_things(&name) {
                let r = rpg.disc.request_cast(
                    self,
                    a,
                    &name,
                    CastTarget::Thing(item),
                    CastOptions {
                        walk: true,
                        scroll: Some(level),
                        scroll_item: Some(h),
                        flags: 0,
                    },
                );
                if ends(r) {
                    return true;
                }
            }
        }
        if let Some(d) = rpg.disc.current_discipline(a) {
            let name = rpg.disc.catalogue.get(d).name.clone();
            if on_things(&name) {
                let r = rpg.disc.request_cast(
                    self,
                    a,
                    &name,
                    CastTarget::Thing(item),
                    CastOptions::default(),
                );
                if ends(r) {
                    return true;
                }
            }
        }
        false
    }

    /// The use button's cast: the scroll's discipline at its level (the scroll used
    /// up at the cast point, `DisciplineWorld::use_up_scroll`), else the current discipline (none: nothing); on the
    /// thing, at the point, or without a target; the click's flags go with the request.
    fn player_cast(&self, a: Guid, aim: CastAim, scroll: Option<Guid>, flags: i32) -> Outcome {
        self.player_cast_with(a, aim, scroll, flags, true)
    }

    /// [`Self::player_cast`] with the choice whether a target out of range is walked to (`walk`).
    fn player_cast_with(
        &self,
        a: Guid,
        aim: CastAim,
        scroll: Option<Guid>,
        flags: i32,
        walk: bool,
    ) -> Outcome {
        let Some(rpg) = self.rpg() else {
            return Outcome::Quiet;
        };
        let (name, level) = match scroll {
            Some(i) => {
                let Some((name, level)) =
                    rpg.items.item(i).and_then(|it| it.template.scroll.clone())
                else {
                    return Outcome::Refused;
                };
                (String::from_utf8_lossy(&name).into_owned(), Some(level))
            }
            None => {
                let Some(d) = rpg.disc.current_discipline(a) else {
                    return Outcome::Quiet;
                };
                (rpg.disc.catalogue.get(d).name.clone(), None)
            }
        };
        let target = match aim {
            CastAim::Thing(t) => CastTarget::Thing(t),
            CastAim::Point(p) => CastTarget::Pos(p.map(|v| v as f32)),
            CastAim::None => CastTarget::None,
        };
        if self.order_blocked(a) {
            return Outcome::Quiet;
        }
        let res = rpg.disc.request_cast(
            self,
            a,
            &name,
            target,
            vtm_game::rpg::disciplines::CastOptions {
                walk,
                scroll: level,
                scroll_item: scroll,
                flags,
            },
        );
        let Ok(started) = res else {
            return Outcome::Refused;
        };
        // `ai` §6.3 "party order": a cast of the controlled character with
        // `game.ndd` flag 0x20 at an actor alerts the party at a start that walks it towards a target out of range,
        // forced when the click carries flag 2 (CTRL); a cast in range alerts only at its cast point, unforced.
        if started == vtm_game::rpg::disciplines::Started::Walking
            && let CastTarget::Thing(t) = target
            && self.is_controlled(a)
            && rpg.disc.catalogue.find(&name).is_some_and(|i| {
                rpg.disc
                    .catalogue
                    .get(i)
                    .has(vtm_game::rpg::disciplines::data::flag::OFFENSIVE)
            })
        {
            rpg.ai.ai.party_discipline_order(self, t, flags & 2 != 0);
        }
        Outcome::Started
    }
}
